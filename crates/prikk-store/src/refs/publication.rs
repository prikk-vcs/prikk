//! Pointer-first ref publication and bounded retry state classification.

use prikk_error::{PrikkError, Result};
use prikk_object::{ObjectId, RefKind, RefStatePayload, RefUpdatePayload, ascii_fold};

use super::pointer_index::{PointerIndexEntry, append_ref_pointer_entry};
use super::{
    RefPublication, RefStore, container, validate_local_branch_ref, validate_local_tag_ref,
    validate_publication,
};
use crate::foundation::layout::{LockableContainer, RepositoryFormat, ref_name_key_bytes};
use crate::lock::{ContainerLockGuard, RefLock, acquire_container_locks};
use crate::object_store::{FileObjectStore, ObjectReader, ObjectWriter};
use crate::wal::WalRecord;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::refs) enum PublicationState {
    Ready,
    PointerLeading,
    Complete,
}

pub(super) fn publish(
    store: &RefStore,
    object_store: &mut impl ObjectWriter,
    publication: &RefPublication,
) -> Result<ObjectId> {
    publish_locked(store, object_store, publication)
}

/// The retry of a publication a stopped command left (a pointer one transition ahead of the log). It is the same write as [`publish`]: the rule about an
/// incomplete end of the ref log is one rule, in `publish_body`, and does not depend on which command asks.
pub(super) fn finish_interrupted(
    store: &RefStore,
    object_store: &mut impl ObjectWriter,
    publication: &RefPublication,
) -> Result<ObjectId> {
    publish_locked(store, object_store, publication)
}

/// As [`publish`], for a caller that **already holds the ref's `RefLock`** and has written an object this publication names under it (0.59.0 RS2d:
/// `create_local_tag` takes the lock before it writes the Tag, so a reader that finds a Tag no ref targets can ask the lock whether it is being
/// published). The lock is consumed and released when the publication ends, exactly as [`publish`]'s own is. The lock order is the one
/// [`publish_locked`] already has: the ref's lock, then the object store and the containers.
pub(super) fn publish_under_ref_lock(
    store: &RefStore,
    object_store: &mut impl ObjectWriter,
    publication: &RefPublication,
    ref_lock: RefLock,
) -> Result<ObjectId> {
    if ref_lock.path() != store.layout.ref_lock_path(&publication.ref_name) {
        return Err(PrikkError::lock_conflict(format!(
            "publish_under_ref_lock was called with the lock of another ref than {} -- refusing rather than publishing unsynchronized",
            publication.ref_name
        )));
    }
    publish_locked_with(store, object_store, publication, ref_lock)
}

fn publish_locked(
    store: &RefStore,
    object_store: &mut impl ObjectWriter,
    publication: &RefPublication,
) -> Result<ObjectId> {
    let ref_lock = RefLock::acquire(&store.layout, &publication.ref_name)?;
    publish_locked_with(store, object_store, publication, ref_lock)
}

fn publish_locked_with(
    store: &RefStore,
    object_store: &mut impl ObjectWriter,
    publication: &RefPublication,
    ref_lock: RefLock,
) -> Result<ObjectId> {
    // RFC 102 Stage 6 Step 2, design-v1.md §15.8 (ruled wide): both containers this function writes
    // -- the pointer index and the ref log -- are locked together, for the whole critical section
    // below, before either is read or written. Acquired here, not per-write, so `classify_state`'s
    // own reads (right below) are also excluded from a concurrent compactor, not just the appends --
    // belt and suspenders alongside the readers' own generation-recheck-and-retry (`generation.rs`).
    // `acquire_container_locks` sorts the set itself; this call's own argument order carries no
    // meaning and must not be read as the write order below, which is unchanged and load-bearing
    // (see the `PublicationState::Ready` arm's own comment on why pointer-then-log is not
    // reorderable).
    let container_locks = acquire_container_locks(
        &store.layout,
        &[
            LockableContainer::RefPointerIndex,
            LockableContainer::RefLog,
        ],
    )?;
    let result = publish_body(store, object_store, publication);
    drop(container_locks);
    drop(ref_lock);
    result
}

/// As [`publish_locked`], but for a caller that already holds `RefPointerIndex` and `RefLog`
/// itself, across many publications -- RFC 155 Part I-B2's own fix (review `rfc155-impl-IB-review-v1`,
/// finding IB1(a)): `archive::import`'s stage 3 holds these two container locks from the journal to
/// the commit point, so taking them again here, per publish, would be that same process conflicting
/// with its own continuous hold (the identical class of bug Part I-A2 already fixed for
/// `ObjectStore` via `write_object_under_held_lock`). `guard` is checked, not assumed, to actually
/// hold both containers ([`ContainerLockGuard::holds`]) -- a caller cannot reach the publish
/// primitive while believing it holds locks it does not. The ref-specific [`RefLock`] is still
/// acquired here, per call: it is not one of the four `LockableContainer` kinds import holds
/// continuously, and nothing about it conflicts with a continuous container-lock hold. Never used
/// for an interrupted-publication repair -- import's own chain replay only ever publishes a ref from a
/// clean, freshly-computed state, never resumes one left mid-write by a different writer.
pub(super) fn publish_under_held_lock(
    store: &RefStore,
    object_store: &mut impl ObjectWriter,
    publication: &RefPublication,
    guard: &ContainerLockGuard,
) -> Result<ObjectId> {
    if !guard.holds(LockableContainer::RefPointerIndex) || !guard.holds(LockableContainer::RefLog) {
        return Err(PrikkError::lock_conflict(
            "publish_under_held_lock was called without both the ref-pointer-index and ref-log \
             locks actually held -- refusing rather than publishing unsynchronized"
                .to_string(),
        ));
    }
    let ref_lock = RefLock::acquire(&store.layout, &publication.ref_name)?;
    let result = publish_body(store, object_store, publication);
    drop(ref_lock);
    result
}

fn publish_body(
    store: &RefStore,
    object_store: &mut impl ObjectWriter,
    publication: &RefPublication,
) -> Result<ObjectId> {
    let update = validate_coherent_publication(publication)?;
    // DC-72: `expected_previous_ref_state_id: None` is this publication's own CAS signal for "no
    // current state" — the same signal `branch create`/`tag create`/first `seal` already use to mean
    // "this ref does not exist yet" (branch.rs, tag.rs, seal.rs). Checked only here, not on every
    // ordinary pointer-update publication, so an existing ref's routine seal never re-scans every ref.
    if publication.expected_previous_ref_state_id.is_none() {
        validate_no_ref_name_collision(store, &publication.ref_name)?;
    }
    let ref_state_id = publication.ref_state.object_id();
    let ref_name_key = ref_name_key_bytes(&publication.ref_name);
    // RFC 164 Rule D: the pointer index's own tail/damage check, run again here -- before the
    // RefState object write just below -- from its own prior position inside `classify_state`'s
    // read (damage, via `lookup_ref_pointer`'s own refusal on `has_item_failure()`) and
    // `ensure_current_matches` (the tail check, `Ready` branch only). Checked unconditionally here,
    // for every publication state (`Ready`, `PointerLeading`, `Complete`), under the same container
    // locks held for the rest of this function. `seal`, `tag create` (and `sync adopt-tag`), `merge`,
    // and `sync seal` each write a content object of their own (a Patch, a Block) before ever
    // reaching this function, so each of them also calls `RefStore::ensure_pointer_index_has_no_tail`
    // at the very top of their own command, before that earlier write -- this call is their second,
    // cheap, redundant-but-harmless re-check under the lock, not the only one. `branch create` writes
    // no content object of its own at all (its RefState, written just below, is the first object this
    // publication produces), so this one call is already its only and sufficient check -- it carries
    // no separate early call of its own.
    store.ensure_pointer_index_has_no_tail(&publication.ref_name)?;

    // Step 0 §13.3, ruled in design-v1.md §13.3: the candidate-write-then-promote mechanism
    // (`refs/pointer.rs`'s old `write_ref_pointer_candidate`/`promote_ref_pointer_candidate`,
    // `remove_candidate_write_temps` here) has no equivalent under an append-only pointer index --
    // an append-only record has no candidate value to stage, the append *is* the publish. `refs/tmp/`
    // is never written by this function again.
    match store.layout.format() {
        RepositoryFormat::CurrentV6
        | RepositoryFormat::V7
        | RepositoryFormat::V8
        | RepositoryFormat::V9
        | RepositoryFormat::V10
        | RepositoryFormat::V11
        | RepositoryFormat::V12 => {
            object_store.write_object(&publication.ref_state)?;
        }
    }

    // RFC 165 R1 (F1): one whole-container read of the ref log per publication, not three.
    // `classify_state`'s own replay is reused below for the append's idempotency check
    // (`append_ref_container_record_with_replay`) and for the post-write agreement check
    // (`ensure_agreement`, below) -- safe because the pointer-index and ref-log container locks
    // acquired above are held for this function's entire remaining body, so nothing else can write
    // to either container in between (proved by `a_second_writer_between_the_reads_is_excluded_by_the_lock`,
    // which bypasses the lock on purpose to show the assumption is load-bearing, not free).
    let (state, replay, end) = classify_state_with_end(store, publication, &update)?;
    // 0.58.0 P2b: the first pointer or log write below is what makes the work visible; every directory this command's hold kept open
    // is checked against its path first, so a directory moved while the command ran refuses here, with nothing published.
    store
        .layout
        .repository_mutation_root()
        .check_held_directories()?;
    // Part 7: **the end of the ref log is one end, whoever left it.** An incomplete record at the end is either the leftover of the very publication
    // this one finishes (this ref's pointer leads the log): what follows the last sound record is saved in the recovery log, cut, and the whole record
    // is written; or it is somebody's, and nothing is written behind it. (A leftover is worth nothing as bytes: whoever finishes writes the record
    // anew.) The object containers are not in this rule: a later record may stand behind an incomplete one there, and the reader steps over it.
    if end.len != 0 {
        match state {
            PublicationState::PointerLeading => {
                container::cut_incomplete_end_saving(&store.layout)?;
            }
            PublicationState::Ready => return Err(refuse_behind_incomplete_end(&end)),
            // Already published: this writes nothing, so there is nothing it could write behind the end.
            PublicationState::Complete => {}
        }
    }
    let outcome = match state {
        PublicationState::Ready => {
            // Design-v1.md §13.6: no candidate/promote dance, and the write order is otherwise
            // unchanged from today's pointer-first publication -- the CAS check happens immediately
            // before the pointer-index append, both still inside the same `RefLock` this function
            // already holds for its whole duration, so no other writer for this exact ref name can
            // observe or race between the check and the append.
            //
            // Stage 4 acceptance criterion 4 (handoff §4), probed in a detached worktree and
            // reverted, not left as a toggle: this pointer-then-log order is *why* DC-38's invariant
            // ("format publication never permits an ahead log") holds, not incidental to it.
            // Reversing it (log append first, pointer second) and interrupting between the two with
            // a failpoint left a real log record with no corresponding pointer -- a genuine ahead-log
            // state. `verify_repository` correctly classified it as blocking `PRIKK-VERIFY-REF-
            // DIVERGENCE` ("format-2 ref pointer is missing while committed log history exists"),
            // but `finish_interrupted_publication` refused to recover it (unlike an ordinary
            // `PointerLeading` retry, which completes cleanly) -- confirming this is the one state
            // DC-38's design treats as unrecoverable, not merely diagnosed. The pointer-first order
            // below is what prevents a crash from ever producing it through normal publish.
            #[cfg(feature = "test-support")]
            crate::foundation::test_hooks::pause_for_test("PRIKK_TEST_PAUSE_BEFORE_POINTER");
            // 0.65.0 Series 3 (A2): a closed ref stays closed whatever wrote the successor -- the backstop for a writer that forgot to ask.
            crate::ref_extension::ensure_closed_stays_closed(
                &store.layout,
                &publication.ref_name,
                publication.expected_previous_ref_state_id,
                &publication.ref_state,
            )?;
            store.ensure_current_matches(
                &publication.ref_name,
                publication.expected_previous_ref_state_id,
            )?;
            append_ref_pointer_entry(
                &store.layout,
                &PointerIndexEntry {
                    ref_name_key,
                    ref_name: publication.ref_name.clone(),
                    ref_state_id,
                },
            )?;
            #[cfg(feature = "test-support")]
            crate::foundation::test_hooks::pause_for_test("PRIKK_TEST_PAUSE_AFTER_POINTER");
            container::append_ref_container_record_with_replay(
                &store.layout,
                ref_name_key,
                &publication.ref_update,
                &replay,
            )?
        }
        PublicationState::PointerLeading | PublicationState::Complete => {
            container::append_ref_container_record_with_replay(
                &store.layout,
                ref_name_key,
                &publication.ref_update,
                &replay,
            )?
        }
    };
    ensure_agreement(store, publication, &update, &replay, &outcome)?;
    Ok(ref_state_id)
}

/// The refusal of a publication that finds an incomplete record at the end of the ref log and has no lead of its own to finish: nothing is written behind
/// it. The way out is the one every other writer's refusal over a file's end names; it is the same words as the precondition's.
fn refuse_behind_incomplete_end(end: &LogEnd) -> PrikkError {
    match crate::foundation::tail_guard::require_no_unclean_tail(
        "the ref log",
        end.len,
        end.offset,
        "`prikk doctor --repair-tails` truncates it",
    ) {
        Err(error) => error,
        Ok(()) => PrikkError::Integrity("the ref log has an incomplete end".to_string()),
    }
}

/// Reject a new ref whose ASCII-folded name collides with an existing ref other than itself
/// (DC-72). Branch and tag namespaces never collide with each other here: every valid ref name
/// begins with the exact literal `heads/` or `tags/` (`validate_local_branch_ref`/
/// `validate_local_tag_ref` require the case-sensitive prefix), so folding the full name keeps the
/// two prefixes apart. Folds through `prikk_object::ascii_fold`, the one shared folding definition
/// (DC-72 design ruling, `rfcs/accepted/DC-72-PATH-SAFETY-CONFORMANCE.md` §3.5) — see its doc comment
/// for the recorded NFC/NFD limitation this inherits.
fn validate_no_ref_name_collision(store: &RefStore, ref_name: &str) -> Result<()> {
    let folded = ascii_fold(ref_name);
    for existing in store.list_ref_pointers()? {
        if existing.ref_name != ref_name && ascii_fold(&existing.ref_name) == folded {
            return Err(PrikkError::InvalidName(format!(
                "case-insensitive ref-name collision involving: {}",
                existing.ref_name
            )));
        }
    }
    Ok(())
}

fn validate_coherent_publication(publication: &RefPublication) -> Result<RefUpdatePayload> {
    validate_publication(publication)?;
    let ref_state = RefStatePayload::decode_canonical(
        &publication.ref_state.canonical_payload,
        publication.ref_state.schema_version,
    )?;
    let update = RefUpdatePayload::decode_canonical(&publication.ref_update.canonical_payload)?;
    let ref_state_id = publication.ref_state.object_id();
    if ref_state.ref_name != publication.ref_name || update.ref_name != publication.ref_name {
        return Err(PrikkError::Integrity(
            "publication ref names do not agree".to_string(),
        ));
    }
    // Kind-aware, now that the ref-state payload is decoded and its name is confirmed to agree
    // with the publication. Makes namespace and kind mutually enforcing: a Tag-kind publication
    // for `heads/...` and a Branch-kind publication for `tags/...` are both rejected here, neither
    // of which the name-only check below did on its own.
    match ref_state.kind {
        RefKind::Branch => {
            validate_local_branch_ref(&publication.ref_name)?;
        }
        RefKind::Tag => {
            validate_local_tag_ref(&publication.ref_name)?;
        }
    }
    if ref_state.previous_ref_state_id != publication.expected_previous_ref_state_id
        || update.old_ref_state_id != publication.expected_previous_ref_state_id
        || update.new_ref_state_id != ref_state_id
        || update.new_target_object_id != ref_state.target_object_id
        || update.update_seq != ref_state.update_seq
    {
        return Err(PrikkError::Integrity(
            "RefState and RefUpdate publication fields do not agree".to_string(),
        ));
    }
    if update.created_at != 0 {
        return Err(PrikkError::Integrity(
            "schema-1 RefUpdate mutation requires created_at == 0".to_string(),
        ));
    }
    Ok(update)
}

/// Classify this publication's state against the ref's current pointer and ref-log tip, **returning
/// the [`super::RefLogReplay`] it read** (RFC 165 R1/F1) -- the one whole-container read a
/// publication now pays, reused by the append's own idempotency check and by [`ensure_agreement`]'s
/// post-write check, instead of either reading the container again.
#[cfg(test)]
pub(in crate::refs) fn classify_state(
    store: &RefStore,
    publication: &RefPublication,
    update: &RefUpdatePayload,
) -> Result<(PublicationState, super::RefLogReplay)> {
    let (state, replay, _end) = classify_state_with_end(store, publication, update)?;
    Ok((state, replay))
}

/// The end of the ref log as the read found it: how many bytes follow the last sound record, and where that record ends. **Not attributed to a ref:**
/// the file has one end.
pub(in crate::refs) struct LogEnd {
    pub(in crate::refs) len: usize,
    pub(in crate::refs) offset: usize,
}

/// [`classify_state`] and the end of the ref log the same read found (Part 7), so that the publication reads the log once.
pub(in crate::refs) fn classify_state_with_end(
    store: &RefStore,
    publication: &RefPublication,
    update: &RefUpdatePayload,
) -> Result<(PublicationState, super::RefLogReplay, LogEnd)> {
    let current = store.read_current_ref_state_id(&publication.ref_name)?;
    let (replay, summarised, end) = read_ref_log_for_publication(store, publication)?;
    // RFC 102 Stage 2: a damaged record silently missing from `replay.records` could make
    // `log_position` below classify a corrupted log as a shorter, sound one -- refuse explicitly
    // rather than let a publication proceed against a chain that isn't what it appears to be.
    if replay.has_item_failure() {
        return Err(PrikkError::Integrity(format!(
            "ref log for {} has a damaged record; run doctor before publishing",
            publication.ref_name
        )));
    }
    let (log_tip, exact_last, previous_log_tip) = match summarised {
        Some(position) => position,
        None => log_position(&replay, publication)?,
    };
    let expected = publication.expected_previous_ref_state_id;
    let proposed = Some(update.new_ref_state_id);
    let state = match (current, log_tip, exact_last, previous_log_tip) {
        (current, tip, false, _) if current == expected && tip == expected => {
            PublicationState::Ready
        }
        (current, tip, false, _) if current == proposed && tip == expected => {
            PublicationState::PointerLeading
        }
        (current, tip, true, previous)
            if current == proposed && tip == proposed && previous == expected =>
        {
            PublicationState::Complete
        }
        _ => {
            return Err(PrikkError::Integrity(format!(
                "ref {} pointer/log state does not match the expected publication transition",
                publication.ref_name
            )));
        }
    };
    Ok((state, replay, end))
}

/// The log position a summary gives a publication: (the log's tip for the ref, whether its last record is exactly the publication's `RefUpdate`,
/// the tip before it).
type LogPosition = (Option<ObjectId>, bool, Option<ObjectId>);

/// What `classify_state` reads of the ref log for this publication's ref, and, when the hold's summary answered, the position it gives
/// (0.59.0 P5a2). **The summary answers only a sound chain for this publication's own ref name**: then the replay returned is the ref's **last
/// record alone** (what the append's idempotency check and the post-write agreement check read of it: `records.last()`, `trailing_partial_bytes`,
/// `has_item_failure`), the log is clean by construction, and the position is the chain's tip, its envelope against the publication's and the tip
/// before it -- `log_position`'s three answers over a chain it has already checked record by record. Every other case (no summary kept, an unsound
/// chain, another name, a log that is not clean) is the whole subsequence, exactly as before, and `log_position` walks it and refuses as it always did.
fn read_ref_log_for_publication(
    store: &RefStore,
    publication: &RefPublication,
) -> Result<(super::RefLogReplay, Option<LogPosition>, LogEnd)> {
    use super::kept_ref_log::{RefLogView, load_ref_log_view};
    use super::ref_log_summary::{Fallback, count_fallback};
    let key = ref_name_key_bytes(&publication.ref_name);
    match load_ref_log_view(&store.layout)? {
        None => Ok((
            super::RefLogReplay {
                records: Vec::new(),
                trailing_partial_bytes: 0,
                record_outcomes: Vec::new(),
            },
            None,
            LogEnd { len: 0, offset: 0 },
        )),
        Some(RefLogView::Whole(loaded)) => {
            // The end of the file is the container's, not this ref's: its length is taken from the whole decode, whoever the leftover names.
            let end = LogEnd {
                len: loaded.replay.trailing_partial_bytes,
                offset: loaded
                    .bytes
                    .len()
                    .saturating_sub(loaded.replay.trailing_partial_bytes),
            };
            Ok((
                container::ref_subsequence_of_parts(&loaded.replay, &loaded.bytes, key)?,
                None,
                end,
            ))
        }
        Some(RefLogView::Summary(summary)) => match summary.chain(&key) {
            None => Ok((
                super::RefLogReplay {
                    records: Vec::new(),
                    trailing_partial_bytes: 0,
                    record_outcomes: Vec::new(),
                },
                Some((None, false, None)),
                LogEnd { len: 0, offset: 0 },
            )),
            Some(chain) if chain.sound && chain.name == publication.ref_name => Ok((
                super::RefLogReplay {
                    records: vec![super::RefLogRecord {
                        envelope: chain.last.clone(),
                    }],
                    trailing_partial_bytes: 0,
                    record_outcomes: Vec::new(),
                },
                Some((
                    Some(chain.tip),
                    chain.last == publication.ref_update,
                    chain.before_last,
                )),
                // A summary is kept only of a clean log: its end is complete.
                LogEnd { len: 0, offset: 0 },
            )),
            Some(chain) => {
                count_fallback(if chain.sound {
                    Fallback::NameMismatch
                } else {
                    Fallback::ChainUnsound
                });
                Ok((
                    store.replay_log(&publication.ref_name)?,
                    None,
                    LogEnd { len: 0, offset: 0 },
                ))
            }
        },
    }
}

fn log_position(
    replay: &super::RefLogReplay,
    publication: &RefPublication,
) -> Result<(Option<ObjectId>, bool, Option<ObjectId>)> {
    let mut previous = None;
    let mut before_last = None;
    for (index, record) in replay.records.iter().enumerate() {
        let update = RefUpdatePayload::decode_canonical(&record.envelope.canonical_payload)?;
        let expected_sequence = u64::try_from(index)
            .ok()
            .and_then(|value| value.checked_add(1))
            .ok_or_else(|| PrikkError::Integrity("ref-log sequence overflow".to_string()))?;
        if update.ref_name != publication.ref_name
            || update.old_ref_state_id != previous
            || update.update_seq != expected_sequence
            || update.created_at != 0
        {
            return Err(PrikkError::Integrity(format!(
                "ref-log chain diverges for {}",
                publication.ref_name
            )));
        }
        before_last = previous;
        previous = Some(update.new_ref_state_id);
    }
    let exact_last = replay
        .records
        .last()
        .is_some_and(|record| record.envelope == publication.ref_update);
    Ok((previous, exact_last, before_last))
}

/// Confirm the publication landed, **without re-reading the whole ref log** (RFC 165 R1/F1).
///
/// Two facts stay true from before the write, because the pointer-index and ref-log container locks
/// `publish_locked` holds were never released between `classify_state`'s own read and this check:
/// `pre_write_replay.has_item_failure()` (no damage existed before this write, and nothing else could
/// have written in between) and `pre_write_replay.trailing_partial_bytes == 0` or the tail this
/// function's own truncate step already resolved. Review v2 §2 item 2 rejected trusting the append's
/// own success outright: what's checked instead is a **ranged read-back** of exactly the bytes
/// [`container::AppendOutcome::Wrote`] reported, compared byte for byte with what was written --
/// `append_file_reporting_offset_required`'s own fsync-before-return contract makes the write durable
/// before this read runs, but a corrupted read path, a torn write the durability contract missed, or
/// a bug in `encode_ref_container_record` producing the wrong bytes would all still be caught here,
/// which trusting the `Ok` return alone would not have caught.
pub(in crate::refs) fn ensure_agreement(
    store: &RefStore,
    publication: &RefPublication,
    update: &RefUpdatePayload,
    pre_write_replay: &super::RefLogReplay,
    outcome: &container::AppendOutcome,
) -> Result<()> {
    let current = store.read_current_ref_state_id(&publication.ref_name)?;
    if pre_write_replay.has_item_failure() || current != Some(update.new_ref_state_id) {
        return Err(PrikkError::Integrity(format!(
            "ref {} pointer/log agreement was not established",
            publication.ref_name
        )));
    }
    match outcome {
        container::AppendOutcome::AlreadyPresent => {
            // Nothing new was written: the pre-write replay's own idempotency check already
            // confirmed `publication.ref_update` is this ref's current tip, verbatim. Nothing to
            // range-read.
        }
        container::AppendOutcome::Wrote { offset, bytes } => {
            let read_back =
                container::read_back_ref_container_bytes(&store.layout, *offset, bytes.len())?;
            if read_back.as_deref() != Some(bytes.as_slice()) {
                return Err(PrikkError::Integrity(format!(
                    "ref {} pointer/log agreement was not established: the bytes read back at \
                     offset {offset} do not match what was written",
                    publication.ref_name
                )));
            }
        }
    }
    Ok(())
}

/// A `seal` that published its Block and was stopped before it cleaned the queue leaves **a queue that is exactly the patches of
/// the Block its ref points at** (0.58.0 step 0b; `verify` calls this to report `PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING`, and
/// `status --format json` calls it to say the queued patches are already sealed). One definition, so the two cannot disagree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct QueueAlreadySealed {
    /// The Block the ref points at, whose patches are the queue.
    pub(crate) block: ObjectId,
    /// That Block's one parent, which is what the queue was authored against; `None` for a root Block. (Only a Block with at
    /// most one parent is reported: a seal publishes a Normal or Root Block.)
    pub(crate) parent: Option<ObjectId>,
}

/// The state above for `ref_name` and the active WAL's `records`, or `None` when the queue is empty, the ref has no published
/// state, or the ref's Block holds different patches.
///
/// # Errors
///
/// A missing RefState or Block object the ref names, or an undecodable payload.
pub(crate) fn queue_already_sealed(
    layout: &crate::foundation::layout::RepositoryLayout,
    ref_name: &str,
    records: &[WalRecord],
) -> Result<Option<QueueAlreadySealed>> {
    if records.is_empty() {
        return Ok(None);
    }
    let Some(state_id) = RefStore::new(layout.clone()).read_current_ref_state_id(ref_name)? else {
        return Ok(None);
    };
    let objects = FileObjectStore::new(layout.clone());
    let state = objects
        .read_typed(state_id, prikk_object::ObjectType::RefState)?
        .ok_or_else(|| crate::refs::missing_ref_state(layout, None, state_id))?;
    let target = RefStatePayload::decode_canonical(&state.canonical_payload, state.schema_version)?
        .target_object_id;
    let block = objects
        .read_typed(target, prikk_object::ObjectType::Block)?
        .ok_or_else(|| PrikkError::Integrity(format!("missing Block object: {target}")))?;
    let payload = prikk_object::BlockPayload::decode_canonical(&block.canonical_payload)?;
    let holds_the_queue = payload
        .patch_ids
        .iter()
        .copied()
        .eq(records.iter().map(|record| record.envelope.object_id()));
    if !holds_the_queue || payload.parent_block_ids.len() > 1 {
        return Ok(None);
    }
    Ok(Some(QueueAlreadySealed {
        block: target,
        parent: payload.parent_block_ids.first().copied(),
    }))
}

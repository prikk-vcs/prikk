//! Ref-state pointer and ref-log publication primitives.
//!
//! PR-007 introduced the storage mechanics needed before a full seal command exists: a RefState is
//! stored as a normal content-addressed object, the ref file is a durable pointer to that object,
//! and RefUpdate entries are stored inline in an append-only log. The module does not yet perform
//! publication-policy evaluation or patch/block sealing.

mod blocked;
mod container;
mod evidence;
pub use blocked::missing_ref_state_sentence;
pub(crate) use blocked::{
    PublicationBlock, RefTmpEntryKind, SOUND_COPY, candidate_in_flight, classify_publication_block,
    decode_legacy_pointer_candidate, missing_received_ref_state, missing_ref_state,
    ref_tmp_finding, ref_tmp_non_files,
};
pub(crate) mod in_flight;
mod kept_pointer_index;
mod kept_ref_log;
mod pointer_index;
pub(crate) mod publication;
mod rebuild_discovery;
pub(crate) mod ref_log_summary;
pub(crate) mod verify;

// `append_ref_container_record`'s own sole consumer via this re-export is `refs::tests`
// (DC-71-gated to `target_os = "linux"`, real repository mutation) -- gated to match it exactly,
// not the broader `#[cfg(test)]` the other two names here still need for their own cross-platform
// consumers in `verify::tests::ref_cluster`. A cross-target clippy run caught this as unused on
// Windows before it shipped; see `EXECUTION-ORDER.md` §6 rule 9's own cross-target amendment.
// RFC 131 §3/§5: `pub(in crate::refs)`, not `pub(crate)` -- the sole consumer named above is
// inside `refs` itself, and the function's own declaration is `pub(in crate::refs)` now too.
#[cfg(test)]
pub(in crate::refs) use container::append_ref_container_record;
#[cfg(test)]
pub(crate) use container::{
    append_torn_ref_log_tail_for_test, encode_ref_container_record_for_test,
};
// 0.52.0 step 0, Part C1 round 3: unconditional (not `#[cfg(test)]`) -- `archive::verify`'s own
// production code needs this to decode its own carried `RefLog` section's bytes into a real
// `RefContainerReplay`/`DecodedRefLog`, the same decoder a live repository's container read already
// uses, not a second one.
pub(crate) use container::decode_ref_container_records;
#[cfg(feature = "test-support")]
pub use pointer_index::{
    force_ref_pointer_to_arbitrary_state_for_test_support,
    remove_ref_pointer_entry_for_test_support,
};
#[cfg(test)]
pub(crate) use pointer_index::{
    remove_pointer_entries_for_test, write_ref_pointer_candidate_for_test,
    write_ref_pointer_entry_with_explicit_key_for_test,
};
// RFC 102 Stage 6 Step 2, design-v1.md §15.6-§15.9: `compact.rs`'s ref-pointer-index compactor is
// outside `refs`, so these need re-exporting here the same way `verify_refs` already is below --
// `pointer_index` itself stays a private submodule; only the specific items a caller outside `refs`
// needs are widened.
pub use pointer_index::PointerIndexRepair;
// 0.51.0 step 1 Part B item 4: `verify`'s own retired-slot tail check needs the raw decoder too,
// so this is no longer test-only.
mod pointed;
mod pointer_fresh;
pub(crate) use kept_pointer_index::pointer_summaries_of;
pub(crate) use pointed::branch_is_closed;
pub use pointed::{closed_current_branch, ensure_ref_not_closed};
#[cfg(any(test, feature = "test-support"))]
pub(crate) use pointer_fresh::read_current_ref_tip_block;
pub(crate) use pointer_fresh::{
    PointerFreshReader, open_at_ref_tip, read_pointer_named, ref_tip_block_of,
};
pub(crate) use pointer_index::decode_pointer_index_records;
pub(crate) use pointer_index::{
    PointerIndexEntry, PointerIndexReplay, decode_pointer_index_entries_for_resolver,
    empty_pointer_index_replay, encode_pointer_index_record, fold_one_pointer_index_entry,
    pointer_index_interior_damage, reduce_pointer_index_entries, replay_pointer_index,
    truncate_pointer_index_trailing_partial,
};

use prikk_error::{PrikkError, Result};
use prikk_object::{
    ObjectEnvelope, ObjectId, ObjectType, RefKind, RefStatePayload, RefUpdatePayload, TagPayload,
};

use crate::foundation::layout::RepositoryLayout;
use crate::lock::ActiveLock;
use crate::object_store::{FileObjectStore, ObjectReadSnapshot, ObjectReader, ObjectWriter};

/// Test-only convenience matching the retired `refs/log.rs::append_log_record`'s own 3-argument
/// call shape exactly, for fixtures that need to plant a specific log record directly without going
/// through a real publish. Computes `ref_name_key` itself.
#[cfg(test)]
pub(crate) fn append_log_record_for_signature_test(
    layout: &RepositoryLayout,
    ref_name: &str,
    envelope: &ObjectEnvelope,
) -> Result<()> {
    container::append_ref_container_record(
        layout,
        crate::foundation::layout::ref_name_key_bytes(ref_name),
        envelope,
    )
}

/// Test-only convenience matching the retired `refs/log.rs::encode_log_record_for_test`'s own
/// single-argument call shape: derives `ref_name_key` from the envelope's own decoded
/// `RefUpdatePayload.ref_name` rather than taking it as a separate parameter, since every caller
/// already has an envelope whose payload names its own ref.
#[cfg(test)]
pub(crate) fn encode_log_record_for_test(envelope: &ObjectEnvelope) -> Result<Vec<u8>> {
    let update = RefUpdatePayload::decode_canonical(&envelope.canonical_payload)?;
    container::encode_ref_container_record_for_test(
        crate::foundation::layout::ref_name_key_bytes(&update.ref_name),
        envelope,
    )
}

pub(crate) use container::{
    DecodedRefLog, decode_ref_log_records_from_bytes, read_and_decode_ref_log,
};
pub use container::{RefLogRecord, RefLogReplay};
pub use verify::{
    RefFileOutcome, RefFileStatus, RefItemOutcome, RefItemStatus, RefPublicationIssue,
};
pub(crate) use verify::{
    ensure_ref_target_valid, ensure_required_attestations_present, verify_refs_with_pointers,
};

/// The two-hop ref-tip resolution `bundle.rs`, `patch_set_digest.rs`, and `patch_exchange.rs` each
/// need: `Branch` names a Block directly; `Tag` names a Tag object one hop away, whose own
/// `target_block_id` is the actual tip. Consolidated here (ref-tip-resolver-consolidation handoff)
/// after the same "just a two-hop resolve" analysis had been re-derived three times across separate
/// handoffs. Returns the Tag envelope too, whenever one was read -- every caller already decodes it
/// to reach `target_block_id`, so returning it costs nothing, and `bundle.rs`'s own accumulator (which
/// needs the envelope itself) can use it instead of re-reading.
///
/// **Not `ensure_ref_target_valid`'s replacement -- see that function's own doc for why they stay
/// separate.** This resolves; it never validates (a `Branch`'s target block existence is never
/// checked here, unlike that function's own `ensure_block_exists`), and it carries no `owner` id for
/// a diagnostic-quality error, because a resolver is never given one to carry.
///
/// **Exhaustive match, no wildcard**: a future `RefKind` variant must fail to compile here rather
/// than silently resolve to nothing and surface as a misleading "missing Block" error the way
/// `export_bundle`'s own pre-consolidation defect did (`bundle-export-tag-ref-gap-v1.md`).
/// **`pub` since RFC 147 §3d**, so `prikk branch create --from tags/<t>` can dereference a tag ref
/// through this function rather than becoming a seventh hand-rolled copy of the same two hops in
/// `prikk-cli`. That is the whole reason the visibility widened: the alternative was another copy,
/// and copies of this exact walk are what §3b and §3c spent two rounds repairing.
pub fn resolve_ref_tip_block(
    object_store: &impl ObjectReader,
    ref_state_payload: &RefStatePayload,
) -> Result<(ObjectId, Option<ObjectEnvelope>)> {
    match ref_state_payload.kind {
        RefKind::Branch => Ok((ref_state_payload.target_object_id, None)),
        RefKind::Tag => {
            let tag_id = ref_state_payload.target_object_id;
            let tag_envelope = object_store
                .read_typed(tag_id, ObjectType::Tag)?
                .ok_or_else(|| PrikkError::Integrity(format!("missing Tag object: {tag_id}")))?;
            let tag_payload = TagPayload::decode_canonical(&tag_envelope.canonical_payload)?;
            Ok((tag_payload.target_block_id, Some(tag_envelope)))
        }
    }
}

/// Read a published ref by name and resolve it to the Block its tip names.
///
/// Refuse to proceed while any ref is mid-publication or fails its own verification.
///
/// The precondition every write path checks before touching refs: a publication interrupted between
/// its pointer write and its ref-state write leaves a ref that reads as neither old nor new, and a
/// second writer stepping onto it would make the damage permanent rather than resumable.
///
/// RFC 165 R2 (M8): answers exactly this question, in one pass over the pointer index and one over
/// the ref log container, instead of `verify_refs`'s full per-ref `replay_ref_subsequence` loop
/// (refs × log size) -- `verify_refs` is no longer called from here at all. `verify` and `doctor`
/// keep the fuller check this precondition never needs (chain continuity, signature-envelope
/// structure, missing-object detection): those answer "is this repository's ref state fully sound,"
/// a broader question than "is a write safe to proceed." But two of `verify_refs`'s checks are kept,
/// explicit and separate, because the existing test suite ties them to this precondition specifically
/// -- removing them during this round's own implementation turned six tests red, each naming a
/// mutation entry point (`append_patch`, `add_trusted_maintainer`, `repair_repository`) that depends
/// on this exact gate catching it, not `verify`/`doctor` catching it later:
/// - **candidate debris** (`candidate_issues`, below) -- a `refs/tmp/` leftover from an era before
///   RFC 102 Stage 4's append-only pointer index, kept reachable for an older-format repository and
///   for any writer outside `prikk` that still produces one; a cheap directory listing, not a
///   refs-or-log-sized read.
/// - **a legacy (`created_at != 0`) ref-log record** -- free to check here: this function's own log
///   scan already decodes every record's `RefUpdatePayload` to read `new_ref_state_id`; checking
///   `created_at` costs nothing further.
///   `has_incomplete_active_cleanup` stays for the same reason, and because review v2 §2 item 1
///   already named it explicitly: not incidental coverage, half of what this precondition protects
///   (a settled publication whose queue has not drained).
///
/// **A fourth check, beyond R2's own literal "two passes," found the same way**: a ref whose pointer
/// and log agree on a `RefState` id, but whose `RefState` object is itself missing or unreadable, is
/// still an unsafe state for a second writer to build on -- `add_trusted_maintainer` and
/// `repair_repository` do not always read the ref content their own write touches, so this is not
/// always caught downstream the way a content-reading command like `commit` or `seal` mostly would
/// be. One `ObjectReadSnapshot::open` (one object-index decode, the same cost shape `verify`'s own
/// object stage already pays once) followed by an O(1) `contains_object` lookup per distinct
/// `RefState` id the pointer index names keeps this a bounded, one-more-read cost, not a return to
/// refs × anything -- measured alongside R2's own release timing, not assumed.
pub(crate) fn ensure_no_incomplete_publication(layout: &RepositoryLayout) -> Result<()> {
    ensure_no_incomplete_publication_except(layout, None)
}

/// RFC 165 R3 (C3): the same precondition, but blind to one ref's own pointer/log disagreement and
/// missing-object state -- `exclude_ref_name`. `commit` and every other non-publishing writer call
/// this (unexcluded, via `ensure_no_incomplete_publication`); the six publications call
/// [`ensure_may_publish`] instead, which adds the ref-log tail check below -- this function alone never
/// refuses merely because the ref log container has a lead-free tail (RFC 165 Addendum 1 §1): `commit`
/// never appends to the ref log, so Rule D does not apply to it. `exclude_ref_name: None` is
/// `ensure_no_incomplete_publication` itself: every other check here (damaged records anywhere,
/// a legacy record anywhere, candidate debris, pending active cleanup) stays global regardless of
/// which ref is excluded -- none of them are attributed to one ref in the first place (candidate
/// debris carries no ref name at all; a crash cannot produce a legacy record under current write-time
/// enforcement, so one found anywhere is already an anomaly, not this ref's own business).
///
/// **Known interim state (R3, not R4): excluding a ref from this check does not give it a way to
/// *finish* an interrupted publication** -- only `seal`'s own pre-existing DC-38 retry mechanism
/// actually completes one. `branch create`/`branch close`/`tag create`/`sync adopt-tag`/`merge`
/// still answer "already exists"/"not confluent" once past this check, exactly as before R3; `sync
/// seal` is deliberately **not** changed to call this excluding form at all (its own two existing,
/// unscoped `ensure_no_incomplete_publication` calls stay as they are) -- review v2 and the round 1
/// handoff both name `sync seal`'s self-lockout as a known gap this round does not work around.
pub fn ensure_no_incomplete_publication_except(
    layout: &RepositoryLayout,
    exclude_ref_name: Option<&str>,
) -> Result<()> {
    ensure_publication_precondition_with_replay(layout, exclude_ref_name, false, None)
}

/// RFC 165 Addendum 1 §1: [`ensure_no_incomplete_publication_except`], plus RFC 164 Rule D's "a writer
/// refuses over a tail in a file it appends to," applied to the ref log container specifically -- every
/// publication appends to it; `commit` and every other caller of the function above never does. One
/// read of the ref log container total: the tail check reuses the same `discovery`/bytes the
/// precondition above already read, not a second whole read.
///
/// **Why this is not the same question as an incomplete publication**: `publish_locked` writes the pointer before the log, so
/// a genuine crash mid-publication always leaves a pointer lead, which the precondition's own agreement check (above) catches
/// regardless of whether the ref log also has a tail -- enforced by the order the checks below run in (0.51.0 step 1 Part A,
/// 020's grade): the agreement check, the object-index lookup, candidate debris and pending active cleanup all run before
/// this tail is ever turned into a refusal, so a non-excluded ref's own lead is named `IncompletePublication` (and so `ref
/// complete <ref>`) before the tail guard gets a chance to answer `--repair-tails` for the very same crash. A tail with **no**
/// pointer lead -- zeros, random bytes, or a torn prefix the crash left behind for reasons unrelated to any pending write --
/// is not an interrupted publication at all (RFC 165 R5 names exactly this shape), and must not block `commit` or any other
/// writer that does not append to the ref log; `ensure_no_incomplete_publication_except` alone (no tail check) is what those
/// callers use. But a *publishing* command is about to append past that tail, which Rule D forbids regardless of why the tail
/// is there -- hence this separate, additive check, named and worded differently (the tail's own offset and byte count, and
/// that its repair arrives with R5 -- never "incomplete publication," never "seal retry," since neither applies to a
/// lead-free tail). `ref_name`'s own attributable tail is let through, the same as the precondition's own exclusion: a retry
/// of `ref_name` itself is DC-38's business, not Rule D's.
pub fn ensure_may_publish(layout: &RepositoryLayout, ref_name: &str) -> Result<()> {
    ensure_publication_precondition_with_replay(layout, Some(ref_name), true, None)
}

#[cfg(test)]
pub(crate) mod view_hooks;

/// The publication precondition. `replay_out`, when `Some`, receives the active-WAL decode this
/// function takes internally at its own fifth and final check (0.54.0 step 1 round 2: kept exactly
/// where it was pre-0.54.0 -- after the ref-log-damage, agreement, object-index and candidate-debris
/// checks -- so a decode failure never outruns an earlier, more specific refusal). `author_inner`
/// passes `Some(&mut slot)` and reuses the decode; every other caller passes `None`, discarded here.
pub(crate) fn ensure_publication_precondition_with_replay(
    layout: &RepositoryLayout,
    exclude_ref_name: Option<&str>,
    check_ref_log_tail: bool,
    replay_out: Option<&mut Option<crate::wal::WalReplay>>,
) -> Result<()> {
    // 0.59.0 P5b3b: a writer that meets a publication in flight waits for it, for a bounded time.
    in_flight::wait_while_in_flight(layout, exclude_ref_name, check_ref_log_tail, replay_out)
}

/// One pass of the precondition: the whole of it, with no waiting.
pub(crate) fn ensure_publication_precondition_once(
    layout: &RepositoryLayout,
    exclude_ref_name: Option<&str>,
    check_ref_log_tail: bool,
    replay_out: Option<&mut Option<crate::wal::WalReplay>>,
) -> Result<()> {
    use std::collections::{BTreeMap, BTreeSet};

    let excluded_key = exclude_ref_name.map(crate::foundation::layout::ref_name_key_bytes);

    // 0.59.0 RS2a: **the log, then the pointer index, then (below) the object index** -- the reverse of the order a publication writes them
    // (RefState object, pointer, log record), so each read is at least as new as the one before it. A log record this function sees therefore
    // has its pointer entry in the pointer read that follows it; reading the pointer first let a first-ever publication land between the two
    // reads and read as a log record with no pointer (`in_flight::refusal_for_mismatch`). The two reads are made here and judged below in the
    // order this function has always judged them (a damaged pointer index first), so every genuine state is refused exactly as before.
    let loaded_ref_log = kept_ref_log::load_ref_log_view(layout);
    #[cfg(test)]
    view_hooks::run("precondition-between-log-and-pointer");
    let pointer_replay = kept_pointer_index::replay_pointer_index_shared(layout)?;
    if pointer_replay.has_item_failure() {
        return Err(incomplete_publication_refusal());
    }
    let mut newest_pointer: BTreeMap<[u8; 32], ObjectId> = BTreeMap::new();
    for entry in &pointer_replay.entries {
        newest_pointer.insert(entry.ref_name_key, entry.ref_state_id);
    }

    // RFC 165 R2: this is the one whole-container read this precondition now does, in total (`ref-log-replay`, once per check, not
    // once per ref) -- or, under a hold that kept a decode of the log, its tail (0.58.0 S5: `kept_ref_log.rs`).
    let mut newest_log: BTreeMap<[u8; 32], ObjectId> = BTreeMap::new();
    let mut log_names: BTreeMap<[u8; 32], String> = BTreeMap::new();
    let mut pending_tail_refusal: Option<(usize, usize)> = None;
    // 0.59.0 P5a2: under a hold that kept a summary of a clean log, the loop below is the summary's answer (its newest record per ref, and whether any
    // record carries `created_at != 0`): the same two facts, the same refusal, without decoding every record again. Anything else is the whole read.
    let loaded_ref_log = match loaded_ref_log? {
        Some(kept_ref_log::RefLogView::Summary(summary)) => {
            if summary.created_at_bad() {
                return Err(incomplete_publication_refusal());
            }
            for (key, chain) in summary.chains() {
                newest_log.insert(*key, chain.tip);
                log_names.insert(*key, chain.last_name.clone());
            }
            None
        }
        Some(kept_ref_log::RefLogView::Whole(loaded)) => Some(loaded),
        None => None,
    };
    if let Some(loaded) = loaded_ref_log {
        let (bytes, discovery) = (&loaded.bytes, &loaded.replay);
        // RFC 165 R5 (§9.2): `has_damage()` is true for a complete, fully-written record whose later
        // validation failed (damage, wherever it sits) or a `Failed` frame with something sound or
        // failed after it (interior damage) -- never for the container's own genuine, lead-free tail
        // (represented purely by `trailing_partial_bytes`, checked separately by `ensure_may_publish`
        // for the publications that append to this container; see its own doc for why a lead-free
        // tail is a different question from this one). Not attributable to one ref until it decodes,
        // so this refuses for the whole repository rather than naming which ref, unlike `verify`'s own
        // per-ref attribution.
        if discovery.has_damage() {
            return Err(ref_log_damage_refusal(discovery));
        }
        for record in &discovery.records {
            let update = RefUpdatePayload::decode_canonical(&record.envelope.canonical_payload)?;
            if update.created_at != 0 {
                return Err(incomplete_publication_refusal());
            }
            newest_log.insert(record.ref_name_key, update.new_ref_state_id);
            log_names.insert(record.ref_name_key, update.ref_name);
        }
        // 0.51.0 step 1 Part A (020's 0.51.0 grade): the tail guard below must not run until every
        // check that can name a genuine incomplete publication (the agreement loop, the object-index
        // lookup, candidate debris, pending active cleanup) has had its say. A tail left by a crash
        // between a publication's pointer write and its log write is, for a *non-excluded* ref, also
        // that ref's own lead -- `require_no_unclean_tail` and the agreement loop below would both
        // refuse, but only the agreement loop's `incomplete_publication_refusal()` is typed
        // `PrikkError::IncompletePublication`, which `ref complete`'s own callers (`seal`, `tag
        // create`, `branch create`, `branch close`) match to name the one-step way out. Firing the
        // tail guard first (the previous order) answered `--repair-tails` for a state `ref complete`
        // alone already fixes -- two steps where one suffices. Deferred here to a plain local, not
        // resolved early, so the checks below run unconditionally first; `excluded_ref_leads` below
        // still decides whether a tail is even a candidate refusal at all.
        if check_ref_log_tail {
            if let Some(tail) = container::ref_log_container_tail(bytes, discovery) {
                // RFC 165 Addendum 1 §1: tests whether the *excluded* ref itself has a pointer lead,
                // not whether the tail's own header names it -- a torn tail can be too short to carry
                // a readable `ref_name_key`, and `tail.attributed_ref_name_key == excluded_key` wrongly
                // refused a seal retrying its own first-ever, very-short torn write
                // (`seal_truncates_only_partial_tail_before_completion` caught this).
                let excluded_ref_leads = match excluded_key {
                    Some(key) => newest_pointer.get(&key) != newest_log.get(&key),
                    None => false,
                };
                if !excluded_ref_leads {
                    pending_tail_refusal = Some((tail.len, tail.offset));
                }
            }
        }
    }

    let mut keys: BTreeSet<[u8; 32]> = BTreeSet::new();
    keys.extend(newest_pointer.keys().copied());
    keys.extend(newest_log.keys().copied());
    for key in keys {
        if Some(key) == excluded_key {
            continue;
        }
        if newest_pointer.get(&key) != newest_log.get(&key) {
            // 0.58.0 F2: a lead whose publisher is still running is not an interrupted publication (`in_flight`).
            if let Some(refusal) =
                in_flight::refusal_for_mismatch(layout, &pointer_replay, &log_names, key)?
            {
                return Err(refusal);
            }
        }
    }

    // One object-index decode, then an O(1) lookup per distinct pointer-named RefState -- the
    // fourth check named above.
    let objects = ObjectReadSnapshot::open(layout)?;
    for (key, ref_state_id) in &newest_pointer {
        if Some(*key) == excluded_key {
            continue;
        }
        if !objects.contains_object(ObjectType::RefState, *ref_state_id) {
            return Err(incomplete_publication_refusal());
        }
    }

    // 0.59.0 step G2d: a leftover candidate no longer refuses (nothing writes one); only one a running publisher could still be using does.
    if let Some(refusal) = candidate_in_flight(layout)? {
        return Err(refusal);
    }
    if let Some(owner) =
        evidence::has_incomplete_active_cleanup_with_replay(layout, exclude_ref_name, replay_out)?
    {
        // 0.59.0 RS2c: a settled publication whose queue is not yet drained is also what a `seal` that is **running** looks like between its publish
        // and its drain. The active lock is asked (the holder, then the queue again): a queue that has drained by then is no finding; a holder that
        // appears running is in flight; anything else is today's refusal.
        let publisher = in_flight::active_publisher(layout)?;
        let still_pending =
            evidence::has_incomplete_active_cleanup_with_replay(layout, exclude_ref_name, None)?
                .is_some();
        match (still_pending, publisher) {
            (false, _) => {}
            (true, Some(pid)) => {
                return Err(in_flight::in_flight_refusal(
                    format!(
                        "{}; run this command again when it finishes",
                        in_flight::in_flight_sentence(&owner, Some(pid))
                    ),
                    Some(pid),
                ));
            }
            (true, None) => return Err(incomplete_publication_refusal()),
        }
    }

    // Every check above that could have named a genuine incomplete publication (and so `ref
    // complete`) has passed. Only now does a still-pending tail -- lead-free by elimination, or the
    // excluded ref's own attributable retry -- answer with its own, differently worded refusal.
    if let Some((len, offset)) = pending_tail_refusal {
        crate::foundation::tail_guard::require_no_unclean_tail(
            "the ref log",
            len,
            offset,
            "`prikk doctor --repair-tails` truncates it",
        )?;
    }
    Ok(())
}

pub(crate) use container::{ref_log_tail_status, ref_log_tail_status_of};

pub(crate) use rebuild_discovery::{decode_ref_log_for_rebuild, mismatched_lead_candidate};

pub(crate) fn incomplete_publication_refusal() -> PrikkError {
    // RFC 132 part 2: an incomplete publication is a caller precondition, not a lock -- nothing is
    // held and no other writer is racing this one; the fix is running verify/doctor and retrying
    // with the right signer, not waiting.
    //
    // Part B review carry 1: `IncompletePublication`, not the generic `Precondition`, so a caller
    // that needs to tell this one condition apart -- to decide whether `prikk ref complete <ref>`
    // is the way out -- matches the variant, never the message's own words.
    PrikkError::IncompletePublication(
        // 0.59.0 step G2a: the last arm, for a state nothing above could name. "use signer-backed seal retry" was not a command;
        // `prikk verify` reads the state and names its way out (a test builds every state that reaches here and asserts it does).
        "repository mutation is blocked by incomplete ref publication; run `prikk verify`, which names the way out of this state"
            .to_string(),
    )
}

/// RFC 165 R5 (§9.2): found live against the architect's own `rfc165_ref_log_tail_shapes_probe.sh`
/// (the `flip-last-body` shape) -- `discovery.has_damage()` was routed through
/// `incomplete_publication_refusal()`, the same text a genuine pointer lead gets ("... use
/// signer-backed seal retry"), which is wrong here: a complete, fully-written record whose checksum
/// or envelope fails is damage, not an interrupted publication, and no seal retry resolves it. The
/// handoff's own classification table names the real way out: "a complete damaged record, anywhere:
/// damage ... The way out is a copy." This names the first damaged offset `has_damage()` found, not
/// just a generic refusal.
fn ref_log_damage_refusal(discovery: &container::RefContainerReplay) -> PrikkError {
    let last_index = discovery.record_outcomes.len().checked_sub(1);
    let detail = discovery
        .record_outcomes
        .iter()
        .enumerate()
        .find_map(|(index, outcome)| match &outcome.status {
            container::RefContainerRecordStatus::Failed {
                message,
                never_a_tail,
                ..
            } if *never_a_tail || Some(index) != last_index => {
                Some(format!(" at byte offset {}: {message}", outcome.offset))
            }
            _ => None,
        })
        .unwrap_or_default();
    PrikkError::Integrity(format!(
        "the ref log has a damaged record{detail}; this is not an incomplete publication and no seal \
         retry resolves it -- the way out is a copy of a sound repository, not a repair"
    ))
}

/// RFC 165 R2: `ensure_no_incomplete_publication`'s own pre-R2 implementation, kept as a test oracle
/// (handoff §2: "equivalence with the old function, kept as a test oracle"). Not called from any
/// production path -- `ensure_no_incomplete_publication` itself no longer calls `verify_refs` at all.
/// RFC 165 Addendum 1 §2: its sole consumer is the equivalence sweep in
/// `refs::tests::no_refs_times_log_precondition`, which lives under `refs::tests`
/// (DC-71-gated to `target_os = "linux"`, real repository mutation) -- gated to match it exactly,
/// the same reasoning `container::append_ref_container_record`'s own re-export already carries,
/// rather than the broader `#[cfg(test)]` this had before: that left it (and `RefVerification::
/// has_item_failure`, its own sole remaining caller) dead code on Windows and macOS, where
/// `refs::tests` does not compile at all.
#[cfg(test)]
pub(crate) fn ensure_no_incomplete_publication_via_verify_refs_for_test(
    layout: &RepositoryLayout,
) -> Result<()> {
    let ref_log = read_and_decode_ref_log(layout, "verify-scan");
    let pointers_read = replay_pointer_index(layout);
    let verification = verify_refs_with_pointers(layout, &ref_log, &pointers_read)?;
    if verification.publication_issues.is_empty()
        && !verification.has_item_failure()
        && evidence::has_incomplete_active_cleanup_with_replay(layout, None, None)?.is_none()
    {
        return Ok(());
    }
    Err(incomplete_publication_refusal())
}

/// Diagnostic ref candidate derived from an append-only format-1 ref log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefRecoveryCandidate {
    /// Human-readable ref name.
    pub ref_name: String,
    /// RefState ID selected by the latest valid ref-log record.
    pub ref_state_id: ObjectId,
    /// Target Block ID selected by the RefState.
    pub target_object_id: ObjectId,
    /// Update sequence of the latest ref-log record.
    pub update_seq: u64,
}

/// One enumerated ref pointer, for deterministic listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefPointerSummary {
    /// Human-readable ref name recovered from the pointer file body.
    pub ref_name: String,
    /// Current RefState object ID selected by this pointer.
    pub ref_state_id: ObjectId,
}

/// Inputs for a single ref publication primitive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefPublication {
    /// Human-readable ref name, such as `heads/main`.
    pub ref_name: String,
    /// Expected current RefState ID for CAS. Use `None` to create a new ref.
    pub expected_previous_ref_state_id: Option<ObjectId>,
    /// Signed RefState object envelope to persist before publishing the pointer.
    pub ref_state: ObjectEnvelope,
    /// Signed RefUpdate envelope to append after the ref pointer is durable.
    pub ref_update: ObjectEnvelope,
}

/// File-backed ref-state and ref-log store.
#[derive(Debug, Clone)]
pub struct RefStore {
    layout: RepositoryLayout,
}

impl RefStore {
    /// Create a ref store for a repository layout.
    #[must_use]
    pub fn new(layout: RepositoryLayout) -> Self {
        Self { layout }
    }

    /// Return the repository layout.
    #[must_use]
    pub fn layout(&self) -> &RepositoryLayout {
        &self.layout
    }

    /// Publish a signed RefState with ref-specific locking and CAS. Writes through a freshly
    /// decoded `FileObjectStore` -- the safe default for any caller not holding its own session. See
    /// [`Self::publish_with_object_store`] for a caller that already has one (RFC 111 §6.1 Stage 2).
    ///
    /// # Examples
    ///
    /// `publish` validates the `RefState`/`RefUpdate` pair for internal consistency and requires
    /// each envelope to carry at least one signature -- it does not itself dereference the target
    /// block, so this example signs a placeholder id rather than sealing a real one, keeping the
    /// example to what this specific entry point actually checks. `expected_previous_ref_state_id:
    /// None` is genesis CAS: it fails closed if the ref already has a current state, the same
    /// signal `branch create`/`seal`'s own first publish use.
    ///
    /// ```
    /// use prikk_object::{
    ///     CanonicalEncode, ObjectEnvelope, ObjectId, ObjectType, RefKind, RefStatePayload,
    ///     RefUpdatePayload,
    /// };
    /// use prikk_store::{
    ///     Ed25519MaintainerSigner, MaintainerSigner as _, RefPublication, RefStore,
    ///     RepositoryLayout, maintainer_signature,
    /// };
    ///
    /// # fn main() -> prikk_error::Result<()> {
    /// let root = std::env::temp_dir().join(format!("prikk-doctest-publish-{}", std::process::id()));
    /// std::fs::create_dir_all(&root)?;
    /// let layout = RepositoryLayout::init(&root)?;
    /// let signer = Ed25519MaintainerSigner::from_seed("doctest-maintainer", &[3u8; 32])?;
    ///
    /// let target_object_id = ObjectId::from_bytes([9u8; 32]);
    /// let ref_state = RefStatePayload {
    ///     ref_name: "heads/main".to_string(),
    ///     kind: RefKind::Branch,
    ///     target_object_id,
    ///     update_seq: 1,
    ///     previous_ref_state_id: None,
    ///     required_attestation_ids: Vec::new(),
    ///     closed: false,
    /// };
    /// let mut ref_state_envelope =
    ///     ObjectEnvelope::unsigned(ObjectType::RefState, 1, ref_state.to_canonical_bytes()?);
    /// let ref_state_id = ref_state_envelope.object_id();
    /// ref_state_envelope
    ///     .add_signature(maintainer_signature(&signer, ObjectType::RefState, ref_state_id)?)?;
    ///
    /// let ref_update = RefUpdatePayload {
    ///     ref_name: "heads/main".to_string(),
    ///     old_ref_state_id: None,
    ///     new_ref_state_id: ref_state_id,
    ///     new_target_object_id: target_object_id,
    ///     update_seq: 1,
    ///     created_at: 0,
    ///     author_key_id: signer.key_id().to_string(),
    /// };
    /// let mut ref_update_envelope =
    ///     ObjectEnvelope::unsigned(ObjectType::RefUpdate, 1, ref_update.to_canonical_bytes()?);
    /// let ref_update_id = ref_update_envelope.object_id();
    /// ref_update_envelope
    ///     .add_signature(maintainer_signature(&signer, ObjectType::RefUpdate, ref_update_id)?)?;
    ///
    /// let store = RefStore::new(layout);
    /// let published_id = store.publish(&RefPublication {
    ///     ref_name: "heads/main".to_string(),
    ///     expected_previous_ref_state_id: None,
    ///     ref_state: ref_state_envelope,
    ///     ref_update: ref_update_envelope,
    /// })?;
    /// assert_eq!(published_id, ref_state_id);
    /// assert_eq!(store.read_current_ref_state_id("heads/main")?, Some(ref_state_id));
    ///
    /// # let _ = std::fs::remove_dir_all(&root);
    /// # Ok(())
    /// # }
    /// ```
    pub fn publish(&self, publication: &RefPublication) -> Result<ObjectId> {
        self.publish_with_object_store(&mut FileObjectStore::new(self.layout.clone()), publication)
    }

    /// Same as [`Self::publish`], but writes the RefState through the caller's own object store
    /// instead of constructing a fresh one -- required for any caller holding an `ObjectWriteSession`
    /// (RFC 111 §6.1 Stage 2 addendum, C1: this is the nested-writer site that must be threaded at or
    /// before the first writer migration, not after).
    pub fn publish_with_object_store(
        &self,
        object_store: &mut impl ObjectWriter,
        publication: &RefPublication,
    ) -> Result<ObjectId> {
        self.layout.require_current_format()?;
        crate::format::validate_object_envelope(self.layout.format(), &publication.ref_state)?;
        crate::format::validate_object_envelope(self.layout.format(), &publication.ref_update)?;
        publication::publish(self, object_store, publication)
    }

    /// As [`Self::publish_with_object_store`], but for a caller that already holds **this ref's `RefLock`** (0.59.0 RS2d: `create_local_tag`, which
    /// takes it before writing the Tag object). The lock is consumed and released when the publication ends.
    pub(crate) fn publish_with_object_store_under_held_ref_lock(
        &self,
        object_store: &mut impl ObjectWriter,
        publication: &RefPublication,
        ref_lock: crate::lock::RefLock,
    ) -> Result<ObjectId> {
        self.layout.require_current_format()?;
        crate::format::validate_object_envelope(self.layout.format(), &publication.ref_state)?;
        crate::format::validate_object_envelope(self.layout.format(), &publication.ref_update)?;
        publication::publish_under_ref_lock(self, object_store, publication, ref_lock)
    }

    /// As [`Self::publish_with_object_store`], but for a caller that already holds
    /// `RefPointerIndex` and `RefLog` itself (RFC 155 Part I-B2, review `rfc155-impl-IB-review-v1`
    /// finding IB1(a)): `archive::import`'s stage 3 landing, which holds every container lock from
    /// the journal to the commit point. See [`publication::publish_under_held_lock`]'s own doc for
    /// why the ordinary path cannot be reused by a caller holding these locks continuously.
    pub(crate) fn publish_with_object_store_under_held_lock(
        &self,
        object_store: &mut impl ObjectWriter,
        publication: &RefPublication,
        guard: &crate::lock::ContainerLockGuard,
    ) -> Result<ObjectId> {
        self.layout.require_current_format()?;
        crate::format::validate_object_envelope(self.layout.format(), &publication.ref_state)?;
        crate::format::validate_object_envelope(self.layout.format(), &publication.ref_update)?;
        publication::publish_under_held_lock(self, object_store, publication, guard)
    }

    /// Finish an exact signer-backed interrupted publication, including a framing-incomplete tail.
    /// Writes through a freshly decoded `FileObjectStore` -- see
    /// [`Self::finish_interrupted_publication_with_object_store`] for a caller that already has one.
    pub fn finish_interrupted_publication(
        &self,
        active_lock: &ActiveLock,
        publication: &RefPublication,
    ) -> Result<ObjectId> {
        self.finish_interrupted_publication_with_object_store(
            &mut FileObjectStore::new(self.layout.clone()),
            active_lock,
            publication,
        )
    }

    /// Same as [`Self::finish_interrupted_publication`], but writes the RefState through the
    /// caller's own object store instead of constructing a fresh one (RFC 111 §6.1 Stage 2 addendum,
    /// C1).
    pub fn finish_interrupted_publication_with_object_store(
        &self,
        object_store: &mut impl ObjectWriter,
        active_lock: &ActiveLock,
        publication: &RefPublication,
    ) -> Result<ObjectId> {
        self.layout.validate_format()?;
        active_lock.require_layout(&self.layout)?;
        crate::format::validate_read_schema(self.layout.format(), &publication.ref_state)?;
        crate::format::validate_read_schema(self.layout.format(), &publication.ref_update)?;
        evidence::validate_signer_backed_recovery(&self.layout, publication)?;
        publication::finish_interrupted(self, object_store, publication)
    }

    #[cfg(test)]
    pub(crate) fn finish_interrupted_publication_for_test(
        &self,
        publication: &RefPublication,
    ) -> Result<ObjectId> {
        publication::finish_interrupted(
            self,
            &mut FileObjectStore::new(self.layout.clone()),
            publication,
        )
    }

    /// RFC 165 R4: `prikk ref complete`'s own write, after its own `ref_completion::plan_ref_
    /// completion` already applied the full completion rule (conditions a-e) -- deliberately not
    /// routed through [`Self::finish_interrupted_publication_with_object_store`], whose own
    /// `evidence::validate_signer_backed_recovery` unconditionally requires a matching, complete,
    /// non-empty active WAL. That is correct for `seal`'s own retry (its only caller today), which
    /// always has one, but it would refuse *every* non-WAL-consuming publication (`branch create`,
    /// `tag create`, `merge`, `sync adopt-tag`) outright -- the exact "seal only" limitation R4 exists
    /// to end. `plan_ref_completion`'s own condition (d) already re-implements the WAL-evidence check,
    /// applied only when the active WAL's retained metadata actually claims this ref, so this
    /// function's job is purely the write: never a new code path for the append itself,
    /// `publication::finish_interrupted` -> `publish_locked` is the same one `seal`'s retry uses.
    pub(crate) fn finish_interrupted_publication_for_ref_complete(
        &self,
        object_store: &mut impl ObjectWriter,
        active_lock: &ActiveLock,
        publication: &RefPublication,
    ) -> Result<ObjectId> {
        self.layout.validate_format()?;
        active_lock.require_layout(&self.layout)?;
        crate::format::validate_read_schema(self.layout.format(), &publication.ref_state)?;
        crate::format::validate_read_schema(self.layout.format(), &publication.ref_update)?;
        publication::finish_interrupted(self, object_store, publication)
    }

    /// Read the current RefState object ID for a ref name. A reader: never refuses on the pointer
    /// index's own trailing-partial tail (rule 1), the same as every other reader of a file RFC 163
    /// guards on the write side.
    pub fn read_current_ref_state_id(&self, ref_name: &str) -> Result<Option<ObjectId>> {
        let key = crate::foundation::layout::ref_name_key_bytes(ref_name);
        let (entry, _tail) = pointer_index::lookup_ref_pointer(&self.layout, key)?;
        let Some(entry) = entry else {
            return Ok(None);
        };
        if entry.ref_name != ref_name {
            return Err(PrikkError::Integrity(format!(
                "ref pointer name mismatch: expected {ref_name}, got {}",
                entry.ref_name
            )));
        }
        Ok(Some(entry.ref_state_id))
    }

    /// Replay the inline ref-update log for a ref name.
    pub fn replay_log(&self, ref_name: &str) -> Result<RefLogReplay> {
        let key = crate::foundation::layout::ref_name_key_bytes(ref_name);
        container::replay_ref_subsequence(&self.layout, key)
    }

    /// **Every ref's log records, from one read of the log container** (0.67.0 N2): what [`Self::replay_log`]'s `records` give for each ref, in
    /// their order, keyed by the ref's name key (`ref_name_key_bytes`). A frame that does not read is left out, as `records` leaves it out. For
    /// a caller that wants the records of many refs: `replay_log` reads and decodes the whole container each time.
    ///
    /// # Errors
    /// The container's read and decode errors, as [`Self::replay_log`]'s.
    pub(crate) fn log_records_by_ref(
        &self,
    ) -> Result<std::collections::HashMap<[u8; 32], Vec<RefLogRecord>>> {
        let mut by_ref: std::collections::HashMap<[u8; 32], Vec<RefLogRecord>> =
            std::collections::HashMap::new();
        if let Some(loaded) = kept_ref_log::load_ref_log_whole(&self.layout)? {
            // `records` holds exactly the frames that read, in their order (`ref_subsequence_of_parts` pairs them with the outcomes so).
            for record in &loaded.replay.records {
                by_ref
                    .entry(record.ref_name_key)
                    .or_default()
                    .push(RefLogRecord {
                        envelope: record.envelope.clone(),
                    });
            }
        }
        Ok(by_ref)
    }

    /// Enumerate every published ref pointer, sorted by name. Reads the ref-pointer index's own
    /// last-entry-per-`ref_name_key` view (RFC 102 Stage 4) -- the container-era equivalent of the
    /// old `by-id/` directory listing, which named the complete set of ref pointers directly; the
    /// index now does.
    pub fn list_ref_pointers(&self) -> Result<Vec<RefPointerSummary>> {
        let replay = kept_pointer_index::replay_pointer_index_shared(&self.layout);
        pointer_summaries_of(replay.as_deref().map_err(Clone::clone))
    }

    /// Return a diagnostic candidate when the pointer is missing but the format-1 log is valid.
    pub fn recoverable_missing_ref(&self, ref_name: &str) -> Result<Option<RefRecoveryCandidate>> {
        if self.read_current_ref_state_id(ref_name)?.is_some() {
            return Ok(None);
        }
        let replay = self.replay_log(ref_name)?;
        // RFC 102 Stage 2: checked before the emptiness check below -- a log whose only record is
        // damaged would otherwise read as `replay.records.is_empty()`, and this function's whole
        // purpose is detecting exactly this kind of condition, not passing over it.
        if replay.has_item_failure() {
            return Err(PrikkError::Integrity(format!(
                "ref log for {ref_name} has a damaged record"
            )));
        }
        if replay.records.is_empty() {
            return Ok(None);
        }
        if replay.trailing_partial_bytes != 0 {
            return Err(PrikkError::Integrity(format!(
                "ref log for {ref_name} has trailing partial bytes"
            )));
        }
        let object_store = FileObjectStore::new(self.layout.clone());
        let mut previous_ref_state_id = None;
        let mut latest = None;
        for record in &replay.records {
            let update = RefUpdatePayload::decode_canonical(&record.envelope.canonical_payload)?;
            if update.ref_name != ref_name {
                return Err(PrikkError::Integrity(format!(
                    "ref-log record name mismatch: expected {ref_name}, got {}",
                    update.ref_name
                )));
            }
            if update.old_ref_state_id != previous_ref_state_id {
                return Err(PrikkError::Integrity(format!(
                    "ref-log chain mismatch for {ref_name} at update {}",
                    update.update_seq
                )));
            }
            let ref_state = verified_ref_state_payload(
                &object_store,
                update.new_ref_state_id,
                ref_name,
                update.new_target_object_id,
            )?;
            if ref_state.previous_ref_state_id != update.old_ref_state_id {
                return Err(PrikkError::Integrity(format!(
                    "RefState previous link disagrees with RefUpdate for {ref_name}"
                )));
            }
            if ref_state.update_seq != update.update_seq {
                return Err(PrikkError::Integrity(format!(
                    "RefState update sequence disagrees with RefUpdate for {ref_name}"
                )));
            }
            previous_ref_state_id = Some(update.new_ref_state_id);
            latest = Some(update);
        }
        let Some(update) = latest else {
            return Ok(None);
        };
        Ok(Some(RefRecoveryCandidate {
            ref_name: ref_name.to_string(),
            ref_state_id: update.new_ref_state_id,
            target_object_id: update.new_target_object_id,
            update_seq: update.update_seq,
        }))
    }

    /// RFC 164 Rule D: the pointer index's own tail/damage check, standalone from the CAS comparison
    /// `ensure_current_matches` also makes. **Call this at the very start of a publishing command**
    /// (`seal`, `branch create`, `tag create`, `merge`), before any content-object write of its own
    /// (a queued patch's objects, a sealed Block) -- not only inside `publish_locked`'s own later,
    /// redundant-but-harmless re-check, which exists only to catch a lock-discipline regression, not
    /// as the primary guard. `lookup_ref_pointer` itself already refuses on interior damage
    /// (`has_item_failure()`); `require_no_unclean_tail` adds the tail check on top, the same pair
    /// every other guarded-file writer performs under its own replay.
    pub fn ensure_pointer_index_has_no_tail(&self, ref_name: &str) -> Result<()> {
        let key = crate::foundation::layout::ref_name_key_bytes(ref_name);
        let (_entry, tail) = pointer_index::lookup_ref_pointer(&self.layout, key)?;
        crate::foundation::tail_guard::require_no_unclean_tail(
            "the ref pointer index",
            tail.trailing_partial_bytes,
            tail.tail_offset,
            "run `prikk doctor --repair-pointer-index-tail`, then retry",
        )
    }

    /// RFC 132 follow-up: this refusal is defence against a lock-discipline regression, not a live
    /// CAS gate on the only path that reaches it today. Its sole production call site is
    /// `publish_locked`'s `PublicationState::Ready` branch (`refs/publication.rs`), which is chosen
    /// only when `classify_state` has already read the same `read_current_ref_state_id` value and
    /// found it equal to `expected` -- and both reads happen under the same `RefPointerIndex`/
    /// `RefLog` container locks, held continuously by `publish_locked` across the whole span between
    /// them, so nothing can write in between. By the time this function re-reads and compares, the
    /// equality is already established; it cannot fail through that path. It stays because it is
    /// exactly what would catch a future change that broke that locking discipline. Exercised
    /// directly (not through `publish`, which cannot reach the failing branch) by the
    /// `ensure_current_matches_refuses_a_mismatched_expectation` test.
    /// RFC 163 §2: also the pointer index's own write-side tail guard. `publish_locked`'s `Ready`
    /// branch calls this immediately before its own `append_ref_pointer_entry`, so the refusal below
    /// runs at the one whole read that branch already performs -- no second read is added.
    fn ensure_current_matches(&self, ref_name: &str, expected: Option<ObjectId>) -> Result<()> {
        let key = crate::foundation::layout::ref_name_key_bytes(ref_name);
        let (entry, tail) = pointer_index::lookup_ref_pointer(&self.layout, key)?;
        crate::foundation::tail_guard::require_no_unclean_tail(
            "the ref pointer index",
            tail.trailing_partial_bytes,
            tail.tail_offset,
            "run `prikk doctor --repair-pointer-index-tail`, then retry",
        )?;
        let current = match entry {
            Some(entry) if entry.ref_name == ref_name => Some(entry.ref_state_id),
            Some(entry) => {
                return Err(PrikkError::Integrity(format!(
                    "ref pointer name mismatch: expected {ref_name}, got {}",
                    entry.ref_name
                )));
            }
            None => None,
        };
        if current != expected {
            return Err(PrikkError::lock_conflict(format!(
                "ref CAS mismatch for {ref_name}: expected {:?}, got {:?}",
                expected, current
            )));
        }
        Ok(())
    }
}

fn verified_ref_state_payload(
    object_store: &FileObjectStore,
    ref_state_id: ObjectId,
    ref_name: &str,
    target_object_id: ObjectId,
) -> Result<RefStatePayload> {
    let Some(envelope) = object_store.read_typed(ref_state_id, ObjectType::RefState)? else {
        return Err(PrikkError::Integrity(format!(
            "missing RefState object for ref recovery: {ref_state_id}"
        )));
    };
    if envelope.signatures.is_empty() {
        return Err(PrikkError::Integrity(format!(
            "RefState {ref_state_id} is unsigned"
        )));
    }
    let payload =
        RefStatePayload::decode_canonical(&envelope.canonical_payload, envelope.schema_version)?;
    if payload.ref_name != ref_name {
        return Err(PrikkError::Integrity(format!(
            "RefState {ref_state_id} name mismatch: expected {ref_name}, got {}",
            payload.ref_name
        )));
    }
    if payload.target_object_id != target_object_id {
        return Err(PrikkError::Integrity(format!(
            "RefState {ref_state_id} target disagrees with ref log for {ref_name}"
        )));
    }
    let Some(target) = object_store.read_object(target_object_id)? else {
        return Err(PrikkError::Integrity(format!(
            "RefState {ref_state_id} targets missing block {target_object_id}"
        )));
    };
    if target.object_type != ObjectType::Block {
        return Err(PrikkError::Integrity(format!(
            "RefState {ref_state_id} targets {}, expected block",
            target.object_type
        )));
    }
    Ok(payload)
}

pub(crate) fn validate_publication(publication: &RefPublication) -> Result<()> {
    require_signed_type(&publication.ref_state, ObjectType::RefState)?;
    require_signed_type(&publication.ref_update, ObjectType::RefUpdate)?;
    publication.ref_state.validate_strict()?;
    publication.ref_update.validate_strict()?;
    Ok(())
}

pub(crate) fn require_signed_type(
    envelope: &ObjectEnvelope,
    object_type: ObjectType,
) -> Result<()> {
    if envelope.object_type != object_type {
        return Err(PrikkError::ObjectTypeMismatch {
            expected: object_type.to_string(),
            actual: envelope.object_type.to_string(),
        });
    }
    if envelope.signatures.is_empty() {
        return Err(PrikkError::InvalidSignature(format!(
            "{object_type} publication envelope must be signed"
        )));
    }
    envelope.validate()
}

/// Validate a local branch ref name and return its canonical identity string.
pub fn validate_local_branch_ref(ref_name: &str) -> Result<String> {
    if ref_name.is_empty() {
        return Err(PrikkError::InvalidName(
            "ref name must not be empty".to_string(),
        ));
    }
    if ref_name.starts_with("tags/")
        || ref_name.starts_with("remotes/")
        || ref_name.starts_with("rollback/")
    {
        return Err(PrikkError::InvalidName(format!(
            "ref namespace is reserved: {ref_name}"
        )));
    }
    if !ref_name.starts_with("heads/") {
        return Err(PrikkError::InvalidName(format!(
            "ref {ref_name} is not a local branch ref; expected heads/<name>"
        )));
    }
    let branch = &ref_name["heads/".len()..];
    if branch.is_empty() {
        return Err(PrikkError::InvalidName(
            "branch ref must include a name after heads/".to_string(),
        ));
    }
    if ref_name.chars().any(|ch| ch == '\0' || ch.is_control()) {
        return Err(PrikkError::InvalidName(format!(
            "ref {ref_name} contains a forbidden control character"
        )));
    }
    if branch.starts_with('/') || branch.ends_with('/') || branch.contains("//") {
        return Err(PrikkError::InvalidName(format!(
            "branch ref {ref_name} contains an empty path component"
        )));
    }
    if branch
        .split('/')
        .any(|component| component == "." || component == "..")
    {
        return Err(PrikkError::InvalidName(format!(
            "branch ref {ref_name} contains a traversal component"
        )));
    }
    Ok(ref_name.to_string())
}

/// The branch a repository with no current-branch pointer is on: every repository initialized before
/// RFC 151, and the unborn default of a fresh one.
pub(crate) const UNBORN_DEFAULT_BRANCH: &str = "heads/main";

/// How the pointer file is named in a refusal -- repository-relative, the path a user edits.
const CURRENT_BRANCH_DISPLAY: &str = ".prikk/current-branch";

/// The refusal for a malformed pointer, naming the exact route when a set switch marker names its target (RFC 168 §3.3).
fn malformed_pointer(layout: &RepositoryLayout, detail: String) -> PrikkError {
    PrikkError::Precondition(crate::worktree_marker::malformed_pointer_message(
        layout,
        CURRENT_BRANCH_DISPLAY,
        &detail,
    ))
}

/// RFC 151 §2.1: the branch `--ref` defaults to, read from `.prikk/current-branch`.
///
/// **A default, never an authority.** Local, mutable and unsigned, so nothing that decides trust
/// reads it: not trust or signing, not `bundle` or `sync`, not any object. Only the CLI's default
/// resolution, `doctor`, and (0.50.0 step 1, A4) `verify`'s own warning call this, and a test over
/// both production trees holds that list closed.
///
/// - no file: `heads/main` (a repository created before RFC 151);
/// - not exactly one valid local branch ref name followed by a newline: `Precondition` naming the
///   file;
/// - a branch that does not exist or is closed: `Precondition` naming the branch and the two ways
///   out. `heads/main` not existing yet is the unborn default of a fresh repository, not a refusal.
///
/// Reads only; it never writes the file, so a pre-RFC repository stays exactly as it was.
pub fn current_branch(layout: &RepositoryLayout) -> Result<String> {
    let Some(canonical) = pointed::pointed_name(layout)? else {
        return Ok(UNBORN_DEFAULT_BRANCH.to_string());
    };
    // 0.63.0 Series 3b E2: this reader sits below the switch (a call up to the function `doctor` and the CLI's refusals share would make a cycle), so it names `prikk
    // doctor`, which can ask the whole question; the CLI's `resolve_ref` adds the way out itself.
    let routes = crate::worktree_marker::ASK_DOCTOR;
    let Some(ref_state_id) = RefStore::new(layout.clone()).read_current_ref_state_id(&canonical)?
    else {
        if canonical == UNBORN_DEFAULT_BRANCH {
            return Ok(canonical);
        }
        return Err(PrikkError::Precondition(format!(
            "{CURRENT_BRANCH_DISPLAY} names {canonical}, which does not exist; {routes}"
        )));
    };
    let envelope = FileObjectStore::new(layout.clone())
        .read_typed(ref_state_id, ObjectType::RefState)?
        .ok_or_else(|| crate::refs::missing_ref_state(Some(&canonical), ref_state_id))?;
    let state =
        RefStatePayload::decode_canonical(&envelope.canonical_payload, envelope.schema_version)?;
    if state.closed {
        // **Words as they were through 0.64.0** (0.65.0 Series 3b, R1), and not told to undo the closure. The writers' path (`resolve_ref_for_write`, CLI) adds
        // the one sentence naming `branch reopen`; since 0.67.0 (A1) a CLI reader does not reach this refusal: it reads a closed current branch
        // ([`closed_current_branch`]) as with `--ref`.
        return Err(PrikkError::Precondition(format!(
            "{CURRENT_BRANCH_DISPLAY} names {canonical}, which is closed; {routes}"
        )));
    }
    Ok(canonical)
}

/// Whether `.prikk/current-branch` exists on disk (0.50.0 step 1, Part D1). [`current_branch`]
/// alone cannot tell "no file, a pre-RFC-151 repository" apart from "a file that correctly names
/// the unborn default" -- both resolve to `Ok(UNBORN_DEFAULT_BRANCH)` -- and `verify` needs that
/// distinction to print an **informational** line over the former (true for a normal, unaffected
/// repository, so a warning would be alarming for nothing) while keeping its existing warning for
/// every other unresolved case unchanged. Reads only, the same contract `current_branch` itself has.
pub fn current_branch_pointer_exists(layout: &RepositoryLayout) -> Result<bool> {
    let relative = layout.repository_relative(&layout.current_branch_path())?;
    Ok(crate::foundation::fsutil::read_file_if_exists(
        layout.repository_mutation_root(),
        &relative,
    )?
    .is_some())
}

/// Validate a local tag ref name and return its canonical identity string.
///
/// Mirrors `validate_local_branch_ref` with the prefix requirement inverted: `tags/` required,
/// `heads/`/`remotes/`/`rollback/` reserved. Deliberately carries no case-collision rule itself —
/// `validate_local_branch_ref` does not have one either — **but that does not mean `tags/V1` and
/// `tags/v1` coexist as distinct refs.** `validate_no_ref_name_collision` (`refs/publication.rs`)
/// folds every ref name through `ascii_fold` at publication time and refuses a new ref whose folded
/// name collides with an existing one, so an ordinary case-only pair is rejected there, not here.
/// What survives this pair of validators is narrower: a collision that predates the publication
/// check, or one that arrives by a path that never goes through publication; and NFC/NFD or
/// non-ASCII case pairs, which `ascii_fold` cannot see by construction (`refs/publication.rs`'s own
/// doc comment on `validate_no_ref_name_collision` already records this). That residual gap is real
/// but is NFR-SEC-03's, unmet for both namespaces, and tracked separately rather than closed
/// asymmetrically here.
pub fn validate_local_tag_ref(ref_name: &str) -> Result<String> {
    if ref_name.is_empty() {
        return Err(PrikkError::InvalidName(
            "ref name must not be empty".to_string(),
        ));
    }
    if ref_name.starts_with("heads/")
        || ref_name.starts_with("remotes/")
        || ref_name.starts_with("rollback/")
    {
        return Err(PrikkError::InvalidName(format!(
            "ref namespace is reserved: {ref_name}"
        )));
    }
    if !ref_name.starts_with("tags/") {
        return Err(PrikkError::InvalidName(format!(
            "ref {ref_name} is not a local tag ref; expected tags/<name>"
        )));
    }
    let tag = &ref_name["tags/".len()..];
    if tag.is_empty() {
        return Err(PrikkError::InvalidName(
            "tag ref must include a name after tags/".to_string(),
        ));
    }
    if ref_name.chars().any(|ch| ch == '\0' || ch.is_control()) {
        return Err(PrikkError::InvalidName(format!(
            "ref {ref_name} contains a forbidden control character"
        )));
    }
    if tag.starts_with('/') || tag.ends_with('/') || tag.contains("//") {
        return Err(PrikkError::InvalidName(format!(
            "tag ref {ref_name} contains an empty path component"
        )));
    }
    if tag
        .split('/')
        .any(|component| component == "." || component == "..")
    {
        return Err(PrikkError::InvalidName(format!(
            "tag ref {ref_name} contains a traversal component"
        )));
    }
    Ok(ref_name.to_string())
}

// Repository mutation is implemented on Linux, macOS and Windows (`platform-support.md`); the
// directory-sync injection point is not(windows) inside the tests that use it.
#[cfg(test)]
mod tests;

//! RFC 165 R4 (N3): completing an interrupted publication.
//!
//! A pointer lead -- the pointer names a RefState the ref log has not yet confirmed -- is completable
//! when the rule below holds. This module is the one place that rule lives: `verify`'s own reporting
//! (`PRIKK-VERIFY-REF-POINTER-LEADS-LOG` vs `PRIKK-VERIFY-REF-DIVERGENCE`) and `prikk ref complete`'s
//! own precondition both call [`plan_ref_completion`], so a lead is never reported completable by one
//! and refused by the other for a reason this rule itself should have caught.
//!
//! **The rule, every condition evaluated before any write (K2: fail closed on any doubt):**
//! - (a) the leading RefState verifies under the current trust policy, signed by an adopted
//!   maintainer key;
//! - (b) it chains: its ref name is the ref, its previous state is the log's own tip, and its
//!   sequence is the next one -- folded into the leading-state classification below, not a separate
//!   check: a pointer that leads by anything other than exactly one coherent transition is not a
//!   completable lead at all;
//! - (c) its target exists, with the kind the ref requires ([`ensure_ref_target_valid`]);
//! - (d) for a publication that consumed the active WAL (a `seal`/`sync seal` in progress for this
//!   exact ref, by the same classification `verify`'s own `ActiveWalMetadataStatus` uses), the
//!   retained WAL evidence still matches. Skipped entirely for every other publication kind (`branch
//!   create`, `tag create`, `sync adopt-tag`, `merge`): there is no WAL evidence for them to check in
//!   the first place, so a check gated on its presence would always refuse them -- the exact DC-38
//!   "seal only" limitation RFC 165 R4 exists to end;
//! - (e) no complete damage anywhere in the ref log or the pointer index -- checked first, globally,
//!   not attributed to one ref until it decodes (matching `refs::ensure_no_incomplete_publication`'s
//!   own reasoning for the same ordering).
//!
//! Never a new code path for the append itself: completing a plan still goes through
//! `publication::finish_interrupted` -> `publish_locked`, the same primitive DC-38's own `seal` retry
//! uses -- reached here via `RefStore::finish_interrupted_publication_for_ref_complete`, a sibling
//! entry point that skips `finish_interrupted_publication_with_object_store`'s own
//! `validate_signer_backed_recovery` (which unconditionally requires matching retained WAL evidence,
//! correct for `seal`'s own retry but wrong for the four publication kinds this rule's condition (d)
//! has no WAL evidence for at all) because the rule above has already decided, more generally, whether
//! this exact write is safe. This module only decides *whether* to call it and *what*
//! `RefPublication` to build, signed by the completing key -- the append itself is untouched.

use prikk_error::{PrikkError, Result};
use prikk_object::{
    BlockPayload, ObjectEnvelope, ObjectId, ObjectType, RefKind, RefStatePayload, RefUpdatePayload,
};

use crate::commit_boundary::active::ActiveRefMetadata;
use crate::foundation::layout::{DEFAULT_ACTIVE_NAME, RepositoryLayout};
use crate::maintainer_signing::{MaintainerSigner, maintainer_signature};
use crate::object_store::{FileObjectStore, ObjectReader, ObjectWriter};
use crate::refs::{
    RefPublication, RefStore, ensure_ref_target_valid, ref_log_tail_status, replay_pointer_index,
};
use crate::trust::{load_maintainer_trust_policy, verify_trusted_publication_envelope};
use crate::wal::Wal;

/// Everything `prikk ref complete <ref>` needs to print before it writes, and to build the
/// publication from once a signer is supplied (K1).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CompletionPlan {
    /// The ref this plan completes.
    pub ref_name: String,
    /// The pointer's own current (leading) RefState id.
    pub leading_ref_state_id: ObjectId,
    /// The adopted key that signed the leading RefState (condition (a)'s own witness).
    pub original_signer_key_id: String,
    /// The leading RefState's own target.
    pub target_object_id: ObjectId,
    /// The leading RefState's own kind.
    pub kind: RefKind,
    /// The ref log's own current tip for this ref -- what the completing record will chain to.
    pub log_tip: Option<ObjectId>,
    /// The sequence number the completing record will carry.
    pub next_sequence: u64,
    /// Trailing bytes this ref's own log subsequence currently carries, attributable to this ref,
    /// that completion's own write removes first (`publish_locked`'s existing partial-tail-repair
    /// path) -- `0` when there is nothing to remove.
    pub removes_partial_tail_bytes: usize,
}

/// Why a lead is not completable. One variant per rule condition, each carrying enough to explain
/// itself without the caller re-deriving which check failed (RFC 165 R4 K3's own "each condition gets
/// a constructed case" -- the per-condition text here is what those tests assert against).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum CompletionRefusal {
    /// The ref has no pointer at all.
    NoPointer,
    /// The pointer does not lead the log by exactly one coherent transition (also covers condition
    /// (b): a chain that does not fit is not a lead this rule recognizes).
    NotALead,
    /// Condition (e): the pointer index has a damaged record, anywhere.
    PointerIndexDamaged,
    /// Condition (e): the ref log has a damaged record, anywhere.
    RefLogDamaged(String),
    /// Condition (e): this ref's own log subsequence has a damaged record.
    OwnLogDamaged,
    /// Condition (a): no adopted key's signature on the leading RefState verifies.
    UntrustedSigner(String),
    /// Condition (c): the leading RefState's own target does not exist, or is the wrong kind.
    InvalidTarget(String),
    /// Condition (d): a WAL-consuming publication's retained evidence does not match.
    WalEvidenceMismatch(String),
    /// 0.58.0 F2: the lead is a publication in flight -- another command holds the ref's lock and appears to be running (its pid).
    PublicationInFlight(u32),
    /// 0.59.0 RS2c: the lead **changed** between two reads -- another command is publishing the ref right now, and no holder read named it.
    PublicationChanging,
}

impl std::fmt::Display for CompletionRefusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoPointer => write!(formatter, "has no pointer; nothing to complete"),
            Self::NotALead => write!(
                formatter,
                "pointer does not lead the log by exactly one coherent transition; not a pending completion"
            ),
            Self::PointerIndexDamaged => {
                write!(formatter, "the ref pointer index has a damaged record")
            }
            Self::RefLogDamaged(message) => {
                write!(formatter, "the ref log has a damaged record: {message}")
            }
            Self::OwnLogDamaged => write!(
                formatter,
                "this ref's own log subsequence has a damaged record"
            ),
            Self::PublicationInFlight(pid) => write!(
                formatter,
                "is being published by another command right now (pid {pid}, from its lock); run this command again when it finishes"
            ),
            Self::PublicationChanging => write!(
                formatter,
                "is being published by another command right now; run this command again when it finishes"
            ),
            Self::UntrustedSigner(message) => write!(
                formatter,
                "the leading RefState's signature does not verify under the current trust policy: {message}"
            ),
            Self::InvalidTarget(message) => {
                write!(
                    formatter,
                    "the leading RefState's own target is invalid: {message}"
                )
            }
            Self::WalEvidenceMismatch(message) => write!(
                formatter,
                "a signer-backed completion requires matching retained active-WAL evidence: {message}"
            ),
        }
    }
}

/// RFC 165 R4: evaluate the completion rule for `ref_name`, read-only. `Ok(Ok(plan))` when every
/// condition holds; `Ok(Err(refusal))` when the ref has a pointer lead that fails one of them (still
/// not an error -- a refused plan is a normal, reportable outcome, not a propagated failure); a hard
/// `Err` only for an I/O or decode failure this rule cannot itself classify.
pub fn plan_ref_completion(
    layout: &RepositoryLayout,
    ref_name: &str,
) -> Result<std::result::Result<CompletionPlan, CompletionRefusal>> {
    // Condition (e), first and global: no complete damage anywhere, checked before this ref's own
    // state is even read (K2 -- a damaged container's own bytes are not trustworthy enough to use
    // for classifying anything, including whether this ref is a lead at all). This pointer-index
    // half is `ref complete`'s own, not shared with RFC 165 R5's rebuild: a rebuild's whole purpose
    // is to fix a damaged pointer-index record, so that same damage must never block it from
    // evaluating an unrelated ref's own lead (`pointer_rebuild.rs` calls [`evaluate_known_lead`]
    // directly, with its own damage-tolerant pointer read, bypassing this gate on purpose).
    // 0.59.0 RS2a: the ref log is read **before** the pointer (the reverse of a publication's write order), so the pointer is at least as new as
    // the log tip this plan compares it with: a publication that lands between the two reads shows as a lead one transition ahead -- which
    // `decide` below judges (in flight, finished, interrupted) -- never as a pointer older than the log (`NotALead`). The reads are held and
    // judged in the order this function has always judged them, so every refusal for a genuine state is unchanged.
    let log = read_lead_log(layout, ref_name);
    if replay_pointer_index(layout)?.has_item_failure() {
        return Ok(Err(CompletionRefusal::PointerIndexDamaged));
    }
    let store = RefStore::new(layout.clone());
    let Some(leading_id) = store.read_current_ref_state_id(ref_name)? else {
        return Ok(Err(CompletionRefusal::NoPointer));
    };
    let plan = judge_known_lead(layout, ref_name, leading_id, log)?;
    // Only a completable lead, or one that is "not exactly one transition ahead", can be a publication that is running or has finished: every other
    // refusal (damage, an untrusted signer, an invalid target, WAL evidence) is today's answer whatever a holder says.
    if !matches!(&plan, Ok(_) | Err(CompletionRefusal::NotALead)) {
        return Ok(plan);
    }
    // 0.58.0 F2, 0.59.0 RS2c: the lead, then the holder, then the lead again -- **by identity** (`decide`): the one judgement the precondition, the
    // rewrite and `verify` use. A publication still running is not completed from under its publisher, and a lead that changed is a publisher running.
    use crate::refs::in_flight::{Lead, decide, lead_now};
    Ok(
        match decide(layout, ref_name, leading_id, || lead_now(layout, ref_name))? {
            Lead::InFlight { pid: Some(pid) } => Err(CompletionRefusal::PublicationInFlight(pid)),
            Lead::InFlight { pid: None } => Err(CompletionRefusal::PublicationChanging),
            Lead::Gone => Err(CompletionRefusal::NotALead),
            Lead::Interrupted { .. } => plan,
        },
    )
}

/// **The one classifier of a completable lead whose queue is already sealed into it** (0.59.0 step G3): a `seal` stopped between its pointer and
/// its ref-log record leaves the pointer one transition ahead of the log **and** an active queue that is exactly the patches of the Block the
/// pointer names. `prikk seal --allow-no-audit` finishes both (and needs the maintainer key); `prikk ref complete` finishes the publication
/// alone, leaving the queue for the `seal` (measured: `verify` is then at `PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING` until it runs). Every surface that
/// names a first step for a lead asks this: `verify`'s message, `doctor`'s way out ([`crate::way_out`]), the writers' refusal, and `merge`'s.
/// `owner` is the ref the active queue belongs to (the active metadata's), `records` the queue; the Block is the lead's.
pub(crate) fn queue_sealed_into_lead(
    layout: &RepositoryLayout,
    ref_name: &str,
    owner: Option<&str>,
    records: &[crate::wal::WalRecord],
) -> Result<Option<ObjectId>> {
    if owner != Some(ref_name) {
        return Ok(None);
    }
    Ok(
        crate::refs::publication::queue_already_sealed(layout, ref_name, records)?
            .map(|sealed| sealed.block),
    )
}

/// [`queue_sealed_into_lead`] for the repository as it is now (the active queue and its owner read here).
pub(crate) fn queue_sealed_into_lead_now(
    layout: &RepositoryLayout,
    ref_name: &str,
) -> Result<Option<ObjectId>> {
    let owner = match crate::commit_boundary::active::read_active_ref_metadata(layout)? {
        ActiveRefMetadata::Valid(owner) => Some(owner),
        _ => None,
    };
    if owner.is_none() {
        return Ok(None);
    }
    let replay = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME).replay()?;
    queue_sealed_into_lead(layout, ref_name, owner.as_deref(), &replay.records)
}

/// The step for a lead whose queue is sealed into it, as every surface says it: the `seal` first, because it finishes the publication **and** the
/// queue; `ref complete` only as what it is, the publication alone, with the `seal` still due after it. **Both need a maintainer key adopted
/// here** (measured: `ref complete` refuses without the maintainer seed, even with `--plan-only`, as `seal` does), so the sentence offers no keyless
/// way and says what the `seal` needs. One text, for every surface.
pub(crate) fn seal_then_complete_steps(ref_name: &str) -> String {
    format!(
        "run `prikk seal --allow-no-audit`: it finishes the publication and the queue, and needs a maintainer key adopted here; \
         `prikk ref complete {ref_name}` would finish the publication alone, needs the same key, and leaves the `seal` still due"
    )
}

/// **The step for a completable lead, as every surface says it** (0.70.0 Part 4 fix): the command, what it needs, and the way for a repository without a
/// key. `ref complete` signs, so it needs a maintainer key adopted here; a repository that follows a branch by `bundle import --adopt` of a bundle with
/// the sender's records (a forge) has none, and its way is the cut import again, which finishes the publication from the bundle's record (RFC 154,
/// Part 4 review v1 §2). **One text, no key detection** (the store cannot see the seed, and a keyed reader is not misled by a clause addressed
/// to a repository without one). `leading` names the state whose record the bundle must carry, where the surface knows it. The archive route is named
/// too (Part 5): a keyless `archive import --adopt` can be cut inside its publication, and the same import again finishes it (the sweep in
/// `real_kill_sweep/advance.rs` shows both).
pub fn complete_publication_step(ref_name: &str, leading: Option<ObjectId>) -> String {
    let record = match leading {
        Some(id) => format!("RefState {id}'s record"),
        None => format!("the record of the state {ref_name}'s pointer leads the log by"),
    };
    format!(
        "run `prikk ref complete {ref_name}` (it signs: it needs a maintainer key adopted here); a repository without one runs the cut `prikk bundle import \
         --adopt` (or `prikk archive import --adopt`) again, with that bundle or archive or any `--with-ref-log` bundle that carries {record}"
    )
}

/// 019 §5.2: the message a caller gives when [`crate::refs::ensure_may_publish`] or
/// [`crate::refs::ensure_no_incomplete_publication_except`] refuses -- names `prikk ref complete
/// <ref>` only when the refusal is a genuine N3 lead (one coherent transition, every RFC 165 R4
/// condition holding for it), never for an ordinary lead-free tail or any of the other reasons that
/// function refuses (damage, a missing object, candidate debris, pending cleanup), which keep their
/// existing text. `refs` itself cannot make this call (`ref_completion` is upper, `refs` is lower --
/// RFC 149's layer rule), so this replays the same read `crate::refs::mismatched_lead_candidate`
/// made and asks whether it is completable.
pub fn incomplete_publication_refusal_naming_any_lead(
    layout: &RepositoryLayout,
    exclude_ref_name: Option<&str>,
) -> Result<PrikkError> {
    let Some((ref_name, leading_id)) =
        crate::refs::mismatched_lead_candidate(layout, exclude_ref_name)?
    else {
        return state_refusal(layout);
    };
    // 0.59.0 RS2a: a lead is a publication in flight, one that has since finished, or an interrupted one -- the same judgement the
    // precondition makes (`decide`, by lead identity: RS2c). A running publisher is never named "interrupted: run `ref complete`".
    use crate::refs::in_flight::{Lead, decide, in_flight_sentence, lead_now};
    match decide(layout, &ref_name, leading_id, || {
        lead_now(layout, &ref_name)
    })? {
        Lead::InFlight { pid } => {
            return Ok(crate::refs::in_flight::in_flight_refusal(
                format!(
                    "{}; run this command again when it finishes",
                    in_flight_sentence(&ref_name, pid)
                ),
                pid,
            ));
        }
        Lead::Gone => {
            return Ok(PrikkError::Precondition(format!(
                "the pointer and the log of {ref_name} disagreed when this command checked and agree now; run this command again"
            )));
        }
        Lead::Interrupted { .. } => {}
    }
    match evaluate_known_lead(layout, &ref_name, leading_id)? {
        Ok(_plan) => {
            // 0.58.0 F2: a lock the interrupted publisher left is named, with what the judge said about its holder.
            let lock_note = crate::refs::in_flight::holder_note(layout, &ref_name)?
                .map(|note| format!(" (the lock it took is still on disk: its holder {note})"))
                .unwrap_or_default();
            // 0.59.0 G3: a lead whose queue is already sealed into it names the `seal` first (it finishes both), then `ref complete`.
            if let Some(block) = queue_sealed_into_lead_now(layout, &ref_name)? {
                return Ok(interrupted_publication(
                    &ref_name,
                    format!(
                        "repository mutation is blocked by an interrupted publication for {ref_name}: its \
                         pointer leads the ref log by one sound transition, and the queued patches are already sealed in block {block}; {}{lock_note}",
                        seal_then_complete_steps(&ref_name)
                    ),
                ));
            }
            Ok(interrupted_publication(
                &ref_name,
                format!(
                    "repository mutation is blocked by an interrupted publication for {ref_name}: its \
                     pointer leads the ref log by one sound transition; {}{lock_note}",
                    complete_publication_step(&ref_name, Some(leading_id))
                ),
            ))
        }
        Err(_) => state_refusal(layout),
    }
}

/// [`crate::refs::ensure_may_publish`] for a writer that has no refusal of its own to word: an `IncompletePublication` becomes the sentence that names the
/// command (`prikk ref complete <ref>`, or the words for a repository with no key that can complete it), as `seal` does, and not *run `prikk verify`*.
/// Any other refusal is returned as it was.
///
/// # Errors
///
/// Whatever `ensure_may_publish` refuses with.
pub fn ensure_ref_may_move_naming_its_way_out(
    layout: &RepositoryLayout,
    ref_name: &str,
) -> Result<()> {
    crate::refs::ensure_may_publish(layout, ref_name)
        .map_err(|error| refine_incomplete_publication(layout, error, Some(ref_name)))
}

/// An interrupted-publication refusal that names its ref (0.60.0 J-1b): a `Refusal` of kind `InterruptedPublication`, so `refusal-v1`'s `details.ref_name`
/// is the typed name and never read from the sentence. `Display` is `IncompletePublication`'s (`precondition not met: ...`). The states that name no
/// ref (a damaged pointer index, a legacy timestamp, the last arm) stay `IncompletePublication`, and `details` is `null` for them.
fn interrupted_publication(ref_name: &str, message: String) -> PrikkError {
    PrikkError::Refusal {
        kind: prikk_error::RefusalKind::InterruptedPublication {
            ref_name: ref_name.to_string(),
        },
        message,
    }
}

/// **The refusal for a state that is not a completable lead** (0.59.0 step G2a): the precondition answered `IncompletePublication` for several
/// genuine states, and each now says which one it is and names the command that clears it, or says plainly that none does. The classification
/// is [`crate::refs::classify_publication_block`] (a damaged pointer index, a legacy timestamp, a missing RefState, candidate debris), then the
/// settled queue (a `seal` that stopped after it published). **The last arm** -- a state none of those names -- says `run \`prikk verify\``,
/// which reads the state and prints its way out (a test builds each state that reaches it and asserts `verify` does).
///
/// The `ref complete` arm is above, for a completable lead. A log that leads the pointer names the rebuild (step G2c: the rebuild refuses a fork
/// and a pointer more than one transition ahead, so the sentence names it only for a shape it accepts).
fn state_refusal(layout: &RepositoryLayout) -> Result<PrikkError> {
    use crate::refs::PublicationBlock;
    match crate::refs::classify_publication_block(layout)? {
        Some(PublicationBlock::PointerIndexDamaged) => {
            return Ok(PrikkError::IncompletePublication(
                "repository mutation is blocked by incomplete ref publication: the ref pointer index has a damaged record; run \
                 `prikk doctor --rebuild-pointer-index --plan-only`, then `prikk doctor --rebuild-pointer-index`"
                    .to_string(),
            ));
        }
        Some(PublicationBlock::LegacyTimestamp) => {
            return Ok(PrikkError::IncompletePublication(
                "repository mutation is blocked by incomplete ref publication: a ref-log record carries a time this version never \
                 writes (legacy data, reported by `prikk verify` as PRIKK-VERIFY-REF-LEGACY-TIMESTAMP); no command edits signed \
                 bytes in place, and `prikk verify` names the way out"
                    .to_string(),
            ));
        }
        Some(PublicationBlock::MissingRefState {
            ref_name,
            ref_state_id,
        }) => {
            return Ok(interrupted_publication(
                &ref_name,
                format!(
                    "repository mutation is blocked by incomplete ref publication: {}",
                    crate::refs::missing_ref_state_sentence(layout, Some(&ref_name), &ref_state_id)
                ),
            ));
        }
        Some(PublicationBlock::LogLeadsPointer { ref_name }) => {
            return Ok(interrupted_publication(
                &ref_name,
                format!(
                    "repository mutation is blocked by incomplete ref publication: the ref log is ahead of the pointer index for {ref_name}; run \
                     `prikk doctor --rebuild-pointer-index --plan-only`, then `prikk doctor --rebuild-pointer-index`"
                ),
            ));
        }
        None => {}
    }
    generic_or_cleanup_pending_refusal(layout)
}

/// Every caller whose precondition error is an `IncompletePublication` and that has no refinement of its own routes it here (0.59.0 step G2a):
/// the refusal becomes the state's own sentence ([`incomplete_publication_refusal_naming_any_lead`]); any other error, and a refinement that
/// itself fails, are returned as they were.
#[must_use]
pub fn refine_incomplete_publication(
    layout: &RepositoryLayout,
    error: PrikkError,
    exclude_ref_name: Option<&str>,
) -> PrikkError {
    if matches!(error, PrikkError::IncompletePublication(_)) {
        incomplete_publication_refusal_naming_any_lead(layout, exclude_ref_name).unwrap_or(error)
    } else {
        error
    }
}

/// The settled-queue refusal, or the last arm. A queue that is exactly the patches of the Block its ref already points at: a `seal` that
/// published and was stopped before it cleaned the queue (0.58.0 step 0b; the recognition `verify` uses for
/// `PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING`). Then the refusal says so and names `prikk seal --allow-no-audit`, the command that
/// finishes it, instead of "use signer-backed seal retry". The error stays `IncompletePublication`, so nothing that matches the
/// variant changes, and it names `seal` only in the one state where `seal` is the way out.
fn generic_or_cleanup_pending_refusal(layout: &RepositoryLayout) -> Result<PrikkError> {
    let replay =
        crate::wal::Wal::for_layout(layout, crate::foundation::layout::DEFAULT_ACTIVE_NAME)
            .replay()?;
    if let crate::ActiveRefMetadata::Valid(owner) = crate::read_active_ref_metadata(layout)? {
        if let Some(sealed) =
            crate::refs::publication::queue_already_sealed(layout, &owner, &replay.records)?
        {
            // 0.59.0 RS2c: a queue that still holds a settled publication is also a `seal` that is running between its publish and its drain: the
            // active lock is asked first, and a holder that appears running is in flight, not "stopped".
            if let Some(pid) = crate::refs::in_flight::active_publisher(layout)? {
                return Ok(crate::refs::in_flight::in_flight_refusal(
                    format!(
                        "{}; run this command again when it finishes",
                        crate::refs::in_flight::in_flight_sentence(&owner, Some(pid))
                    ),
                    Some(pid),
                ));
            }
            return Ok(PrikkError::IncompletePublication(format!(
                "repository mutation is blocked by incomplete ref publication: a seal stopped after it published, before it \
                 cleaned the queue (the queued patches are already sealed in block {}); run `prikk seal --allow-no-audit`",
                sealed.block
            )));
        }
    }
    Ok(crate::refs::incomplete_publication_refusal())
}

/// RFC 165 R4's own rule, conditions (b)-(e)'s ref-log half plus (a)/(c)/(d), given a `leading_id`
/// the caller has already resolved (by whatever means -- [`plan_ref_completion`]'s own damage-gated
/// pointer lookup, or RFC 165 R5's rebuild, which tolerates pointer-index damage elsewhere). Shared
/// so the two verbs' own classification can never drift on what counts as a completable lead.
pub(crate) fn evaluate_known_lead(
    layout: &RepositoryLayout,
    ref_name: &str,
    leading_id: ObjectId,
) -> Result<std::result::Result<CompletionPlan, CompletionRefusal>> {
    let log = read_lead_log(layout, ref_name);
    judge_known_lead(layout, ref_name, leading_id, log)
}

/// What [`judge_known_lead`] reads of the ref log: the container's damage status and the ref's own records. Each read keeps its own `Result`, so
/// a caller can make the read **before** the pointer it compares with and the judgement still meets any failure in the order it always did.
struct LeadLog {
    status: Result<(usize, usize, Option<String>)>,
    replay: Result<crate::refs::RefLogReplay>,
}

fn read_lead_log(layout: &RepositoryLayout, ref_name: &str) -> LeadLog {
    LeadLog {
        status: ref_log_tail_status(layout),
        replay: RefStore::new(layout.clone()).replay_log(ref_name),
    }
}

fn judge_known_lead(
    layout: &RepositoryLayout,
    ref_name: &str,
    leading_id: ObjectId,
    log: LeadLog,
) -> Result<std::result::Result<CompletionPlan, CompletionRefusal>> {
    let (end_len, _, ref_log_interior_damage) = log.status?;
    if let Some(message) = ref_log_interior_damage {
        return Ok(Err(CompletionRefusal::RefLogDamaged(message)));
    }

    let replay = log.replay?;
    if replay.has_item_failure() {
        return Ok(Err(CompletionRefusal::OwnLogDamaged));
    }
    let log_tip = replay
        .records
        .last()
        .map(|record| {
            RefUpdatePayload::decode_canonical(&record.envelope.canonical_payload)
                .map(|update| update.new_ref_state_id)
        })
        .transpose()?;
    let next_sequence = u64::try_from(replay.records.len())
        .ok()
        .and_then(|value| value.checked_add(1))
        .ok_or_else(|| PrikkError::Integrity("ref-log sequence overflow".to_string()))?;

    let objects = FileObjectStore::new(layout.clone());
    let state_envelope = objects
        .read_typed(leading_id, ObjectType::RefState)?
        .ok_or_else(|| crate::refs::missing_ref_state(layout, Some(ref_name), leading_id))?;
    let state = RefStatePayload::decode_canonical(
        &state_envelope.canonical_payload,
        state_envelope.schema_version,
    )?;

    // Condition (b): a pointer lead is, by definition, a pointer naming a RefState the log has not
    // yet confirmed, exactly one transition ahead -- the same test `refs::publication::classify_state`
    // uses to recognize `PublicationState::PointerLeading` in the first place.
    if state.ref_name != ref_name
        || state.previous_ref_state_id != log_tip
        || state.update_seq != next_sequence
    {
        return Ok(Err(CompletionRefusal::NotALead));
    }

    // Condition (a).
    let policy = load_maintainer_trust_policy(layout)?;
    let original_signer_key_id = match verify_trusted_publication_envelope(&policy, &state_envelope)
    {
        Ok(key_id) => key_id,
        Err(issue) => return Ok(Err(CompletionRefusal::UntrustedSigner(issue.message))),
    };

    // Condition (c).
    if let Err(error) =
        ensure_ref_target_valid(&objects, state.kind, state.target_object_id, leading_id)
    {
        return Ok(Err(CompletionRefusal::InvalidTarget(error.to_string())));
    }

    // Condition (d): only when the active WAL's own retained metadata claims *this* ref -- the same
    // classification `verify`'s own `classify_active_wal_metadata` uses, reused directly so the two
    // never drift on what counts as "a seal/sync seal in progress for this ref".
    let wal = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME);
    let wal_replay = wal.replay()?;
    let active_metadata = crate::commit_boundary::active::read_active_ref_metadata(layout)?;
    let wal_claims_this_ref = !wal_replay.records.is_empty()
        && matches!(active_metadata, ActiveRefMetadata::Valid(active) if active == ref_name);
    if wal_claims_this_ref {
        if wal_replay.has_item_failure() {
            return Ok(Err(CompletionRefusal::WalEvidenceMismatch(
                "the active WAL has a damaged record".to_string(),
            )));
        }
        if wal_replay.trailing_partial_bytes != 0 {
            return Ok(Err(CompletionRefusal::WalEvidenceMismatch(
                "the active WAL has an incomplete trailing record".to_string(),
            )));
        }
        let block = objects
            .read_typed(state.target_object_id, ObjectType::Block)?
            .ok_or_else(|| {
                PrikkError::Integrity(format!("missing Block object: {}", state.target_object_id))
            })?;
        let block_payload = BlockPayload::decode_canonical(&block.canonical_payload)?;
        let wal_patch_ids: Vec<ObjectId> = wal_replay
            .records
            .iter()
            .map(|record| record.envelope.object_id())
            .collect();
        if block_payload.patch_ids != wal_patch_ids {
            return Ok(Err(CompletionRefusal::WalEvidenceMismatch(
                "the retained active WAL does not prove the leading target Block".to_string(),
            )));
        }
    }

    Ok(Ok(CompletionPlan {
        ref_name: ref_name.to_string(),
        leading_ref_state_id: leading_id,
        original_signer_key_id,
        target_object_id: state.target_object_id,
        kind: state.kind,
        log_tip,
        next_sequence,
        // The end of the file is one end, whoever left it (Part 7): the completion cuts what follows the last sound record, so the plan says how many bytes.
        removes_partial_tail_bytes: end_len,
    }))
}

/// RFC 165 R4: carry out a plan [`plan_ref_completion`] already found completable, signed by
/// `signer` (any adopted maintainer key -- owner decision 2, RFC 165 §6: the state being endorsed is
/// already signed, the completer adds only the log record, which names its own key). Gates `signer`
/// itself against the trust policy first (`GatedOperation::RefComplete`) -- a separate question from
/// condition (a)'s check of the *original* signer inside `plan_ref_completion`, and the one this
/// module would otherwise be the only publishing verb to skip. Builds the one new object this verb
/// produces (a signed `RefUpdate` envelope chaining to `plan.log_tip` at `plan.next_sequence`, naming
/// `plan.leading_ref_state_id`) and reuses the already-durable, already-signed `RefState` object
/// verbatim -- completion never re-signs or re-derives it.
///
/// Routes through `RefStore::finish_interrupted_publication_for_ref_complete` -- see the module
/// doc comment for why this, and not DC-38's own `finish_interrupted_publication_with_object_store`,
/// is the right entry point; both still terminate in the same `publish_locked` write.
pub fn complete_ref_publication(
    layout: &RepositoryLayout,
    object_store: &mut impl ObjectWriter,
    active_lock: &crate::lock::ActiveLock,
    plan: &CompletionPlan,
    signer: &impl MaintainerSigner,
) -> Result<ObjectId> {
    crate::trust::verify_signer_trusted(layout, signer, crate::trust::GatedOperation::RefComplete)?;
    let objects = FileObjectStore::new(layout.clone());
    let ref_state = objects
        .read_typed(plan.leading_ref_state_id, ObjectType::RefState)?
        .ok_or_else(|| {
            crate::refs::missing_ref_state(layout, Some(&plan.ref_name), plan.leading_ref_state_id)
        })?;

    let update = RefUpdatePayload {
        ref_name: plan.ref_name.clone(),
        old_ref_state_id: plan.log_tip,
        new_ref_state_id: plan.leading_ref_state_id,
        new_target_object_id: plan.target_object_id,
        update_seq: plan.next_sequence,
        created_at: 0,
        author_key_id: signer.key_id().to_string(),
    };
    let mut update_envelope = ObjectEnvelope::unsigned(
        ObjectType::RefUpdate,
        1,
        prikk_object::CanonicalEncode::to_canonical_bytes(&update)?,
    );
    let update_id = update_envelope.object_id();
    update_envelope.add_signature(maintainer_signature(
        signer,
        ObjectType::RefUpdate,
        update_id,
    )?)?;

    let publication = RefPublication {
        ref_name: plan.ref_name.clone(),
        expected_previous_ref_state_id: plan.log_tip,
        ref_state,
        ref_update: update_envelope,
    };
    let store = RefStore::new(layout.clone());
    store.finish_interrupted_publication_for_ref_complete(object_store, active_lock, &publication)
}

#[cfg(test)]
mod tests;

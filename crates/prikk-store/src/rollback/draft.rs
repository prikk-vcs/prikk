//! Mutating rollback draft append for the supported patch subset.
//!
//! This module deliberately keeps rollback publication and worktree mutation out of scope. It
//! validates the same supported inverse plan used by rollback preview, requires an empty active
//! WAL, marks the inverse Patch payload with `PatchPurpose::RollbackDraft`, signs it with a real
//! role-bound Ed25519 AUTHOR signer, and appends that Patch envelope to the active WAL under the
//! active-session lock. The existing seal path is still responsible for publishing refs later.

use prikk_error::{PrikkError, Result};
use prikk_object::{
    CanonicalEncode, ObjectEnvelope, ObjectId, ObjectType, PATCH_MESSAGE_SCHEMA, PatchPurpose,
    RefStatePayload,
};

use crate::author::author_signing::{AuthorSigner, author_signature};
use crate::commit_boundary::active::prepare_empty_active_ref_for_append;
use crate::foundation::layout::{DEFAULT_ACTIVE_NAME, RepositoryLayout};
use crate::lock::ActiveLock;
use crate::object_store::{ObjectReadSnapshot, ObjectReader};
use crate::patch_inverse::{PatchInverseOperationSummary, prepare_patch_inverse_plan};
use crate::refs::RefStore;
use crate::rollback::preview::{RollbackPreviewChange, prepare_rollback_preview};
use crate::wal::Wal;
use crate::{
    ActiveRefMetadata, read_active_ref_metadata, remove_active_ref_metadata,
    validate_local_branch_ref,
};

/// Return true when a Patch envelope carries the rollback-draft payload purpose.
pub(crate) fn is_rollback_draft_envelope(envelope: &ObjectEnvelope) -> Result<bool> {
    if envelope.object_type != ObjectType::Patch {
        return Ok(false);
    }
    Ok(
        PatchPurpose::decode_from_patch_payload(&envelope.canonical_payload)?
            == PatchPurpose::RollbackDraft,
    )
}

/// Result of appending a supported inverse Patch draft to the active WAL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RollbackDraftReport {
    /// Ref used as the rollback-draft target.
    pub ref_name: String,
    /// Published block that the inverse Patch draft targets.
    pub target_block_id: ObjectId,
    /// Signed inverse Patch ID appended to the active WAL.
    pub inverse_patch_id: ObjectId,
    /// Real AUTHOR key id recorded in the rollback draft signature.
    pub author_key_id: String,
    /// WAL sequence assigned to the signed inverse Patch envelope.
    pub wal_sequence: u64,
    /// Number of blocks inspected while deriving the inverse Patch.
    pub block_count: usize,
    /// Number of patch objects inspected while deriving the inverse Patch.
    pub patch_count: usize,
    /// Number of inverse operations appended.
    pub inverse_operation_count: usize,
    /// Number of file-level preview changes compared with the empty state before the chain.
    pub preview_change_count: usize,
    /// Number of files rollback would create or restore.
    pub would_create_files: usize,
    /// Number of files rollback would delete.
    pub would_delete_files: usize,
    /// Number of files rollback would replace.
    pub would_replace_files: usize,
    /// Operation summaries in inverse Patch application order.
    pub operations: Vec<PatchInverseOperationSummary>,
    /// Preview changes reported before the inverse Patch was appended.
    pub preview_changes: Vec<RollbackPreviewChange>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RollbackTargetTip {
    ref_state_id: ObjectId,
    target_block_id: ObjectId,
}

/// Append a signed inverse Patch draft to an empty active WAL.
///
/// This function is intentionally conservative: it refuses an empty message, unpublished refs,
/// unsupported patch operations, partial WAL tails, and non-empty active WALs. It writes no object
/// files, publishes no refs, and makes no worktree changes.
pub fn append_rollback_draft(
    layout: &RepositoryLayout,
    ref_name: &str,
    message: &str,
    signer: &impl AuthorSigner,
) -> Result<RollbackDraftReport> {
    append_draft(layout, ref_name, message, signer, None)
}

/// [`append_rollback_draft`] for a caller that already holds the default active lock: `rollback-draft` takes it before it reads the
/// current branch (0.64.0 Series 2d C1).
pub fn append_rollback_draft_under_lock(
    layout: &RepositoryLayout,
    lock: &ActiveLock,
    ref_name: &str,
    message: &str,
    signer: &impl AuthorSigner,
) -> Result<RollbackDraftReport> {
    append_draft(layout, ref_name, message, signer, Some(lock))
}

fn append_draft(
    layout: &RepositoryLayout,
    ref_name: &str,
    message: &str,
    signer: &impl AuthorSigner,
    held: Option<&ActiveLock>,
) -> Result<RollbackDraftReport> {
    layout.require_current_format()?;
    crate::refs::ensure_no_incomplete_publication(layout).map_err(|error| {
        crate::ref_completion::refine_incomplete_publication(layout, error, None)
    })?;
    // RFC 136 §10.3b.3: the derivation gate, before any write.
    crate::worktree_marker::ensure_worktree_replay_verified(layout)?;
    let canonical_ref = validate_local_branch_ref(ref_name)?;
    if message.trim().is_empty() {
        return Err(PrikkError::InvalidName(
            "rollback draft message must not be empty".to_string(),
        ));
    }

    // 0.65.0 Series 3 (A1): as `commit`, which this queues beside: a closed branch takes nothing.
    crate::refs::ensure_ref_not_closed(layout, &canonical_ref)?;
    // 0.66.0 (Q3): and over a damaged trust chain nothing is queued.
    crate::trust_chain::derive::ensure_trust_chain_sound(layout)?;
    let planned_tip = read_target_tip(layout, &canonical_ref)?;
    let mut inverse = prepare_patch_inverse_plan(layout, &canonical_ref)?;
    if inverse.inverse_operation_count == 0 {
        return Err(PrikkError::InvalidName(
            "rollback draft has no supported inverse operations to append".to_string(),
        ));
    }
    // 0.59.0 RS2c: the tip was read three times (here, for the inverse plan, for the preview). A difference is the ref moving while this command
    // planned: a refusal, as before, but one that says so and says what works -- not "integrity error", and not `prikk doctor`.
    if inverse.target_block_id != planned_tip.target_block_id {
        return Err(ref_moved_while_planning(
            &canonical_ref,
            planned_tip.target_block_id,
            inverse.target_block_id,
        ));
    }
    let preview = prepare_rollback_preview(layout, &canonical_ref)?;
    if preview.target_block_id != inverse.target_block_id {
        return Err(ref_moved_while_planning(
            &canonical_ref,
            inverse.target_block_id,
            preview.target_block_id,
        ));
    }

    inverse.inverse_payload.purpose = PatchPurpose::RollbackDraft;
    // RFC 123 §8: `-m` is mandatory for `rollback-draft --append-inverse` (checked above), stored
    // exactly as given, not `trim()`'d -- matching `author_worktree_patch`'s own precedent.
    inverse.inverse_payload.message = Some(message.to_string());
    let canonical_payload = inverse.inverse_payload.to_canonical_bytes()?;
    // RFC 134 §8 / RFC 123 §8.6: an inverse EditText (text_span::derive_inverse_edit_text) always
    // carries v2 anchor-length fields, and this draft always carries a message, so this freshly
    // authored patch is minted at PATCH_MESSAGE_SCHEMA -- unconditionally, for the same reason as
    // node_authoring.rs's own forward-authoring path.
    let mut envelope =
        ObjectEnvelope::unsigned(ObjectType::Patch, PATCH_MESSAGE_SCHEMA, canonical_payload);
    let signature = author_signature(signer, envelope.object_id())?;
    envelope.add_signature(signature)?;
    let inverse_patch_id = envelope.object_id();

    let wal = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME);
    let mut acquired = None;
    let active_lock = ActiveLock::held_or_acquire(layout, held, &mut acquired)?;
    // 0.72.0: nothing is signed with an AUTHOR key this repository retired -- under the lock, before the first write (the WAL append below).
    crate::author::author_retirement::refuse_a_retired_author_key(
        layout,
        signer.key_id(),
        &signer.public_key_bytes(),
    )?;
    // 0.63.0 Series 3f K3: a draft queued on the ref of an unfinished stopped run, then sealed, would move it.
    crate::worktree_marker::refuse_while_a_stopped_run_names(layout, &canonical_ref)?;
    crate::refs::ensure_no_incomplete_publication(layout).map_err(|error| {
        crate::ref_completion::refine_incomplete_publication(layout, error, None)
    })?;
    let replay = wal.replay()?;
    // RFC 166 round 2 §0: the commit-witness classification speaks first, before the older
    // tail/damage checks below -- see `node_authoring.rs::author_inner`'s identical fix. `owning_ref`
    // is read fresh, not assumed `Missing`: a non-empty WAL here can genuinely have valid ownership
    // (unrelated local queued work, refused below for a different reason), and assuming `Missing`
    // would misfire row 9 (`OwnershipMissing`) on exactly that case.
    let owning_ref_now = read_active_ref_metadata(layout)?;
    {
        let witness = crate::commit_boundary::witness::read_witness(layout, DEFAULT_ACTIVE_NAME)?;
        let verdict = crate::commit_boundary::classification::classify(
            layout,
            &replay,
            &owning_ref_now,
            &witness,
        )?;
        if let Some(reason) = crate::commit_boundary::classification::write_refusal_reason(
            &verdict,
            Some(
                crate::commit_boundary::classification::RestoreRefusalContext {
                    layout,
                    witness: &witness,
                    queued_count: replay.records.len(),
                },
            ),
        ) {
            return Err(PrikkError::Integrity(reason));
        }
    }
    if replay.trailing_partial_bytes != 0 {
        return Err(PrikkError::Integrity(format!(
            "active WAL has {} trailing partial bytes; run doctor before rollback-draft",
            replay.trailing_partial_bytes
        )));
    }
    // RFC 102 Stage 2: `replay.records.is_empty()` below would read a WAL whose only record was
    // damaged as genuinely empty, letting rollback-draft proceed against a WAL that is not empty.
    if replay.has_item_failure() {
        return Err(PrikkError::Integrity(
            "active WAL has a damaged record; run doctor before rollback-draft".to_string(),
        ));
    }
    // DC-66: deliberately unchanged. Composing a correct inverse against a queue's chained,
    // not-yet-sealed baseline is an unaddressed correctness question this increment's acceptance
    // criteria never ask it to answer — see
    // `rfcs/handoffs/DC-66-multi-commit-queuing/queuing-baseline-design-v1.md` §5. A user who wants a
    // rollback draft seals the queue first.
    if !replay.records.is_empty() {
        // RFC 132 part 2: a non-empty active WAL is a caller precondition here, not a lock --
        // nothing is held and no other writer is racing this one; the caller must seal the queue
        // first, not wait.
        return Err(PrikkError::Precondition(
            "rollback-draft requires an empty active WAL".to_string(),
        ));
    }
    let current_tip = read_target_tip(layout, &canonical_ref)?;
    if current_tip != planned_tip {
        return Err(PrikkError::lock_conflict(
            "rollback-draft target ref changed during planning; retry rollback-draft".to_string(),
        ));
    }
    match owning_ref_now {
        ActiveRefMetadata::Missing => {}
        ActiveRefMetadata::Valid(_) | ActiveRefMetadata::Invalid(_) => {
            remove_active_ref_metadata(layout)?;
        }
    }
    // RFC 164 round 2 Addendum 1, item 2: this signer's own author-key check, moved here from its own
    // previous position inside `record_author_key_material` below (where it still runs and re-checks,
    // harmless and cheap under the same held `active_lock`) -- before this fix, a refusal over a
    // damaged or torn author-key container still happened only after `prepare_empty_active_ref_for_
    // append` had already written `active/default/ref-name`, so the refusal did not leave the tree as
    // it found it. Read-only (`check_author_key_conflict` records nothing); the actual append, if any,
    // still happens only at `record_author_key_material`'s own call site below, under the same
    // `active_lock` held continuously since it was acquired above, so nothing else can append to the
    // author-key container between this check and that one.
    crate::author::author_key_index::check_author_key_conflict(
        layout,
        signer.key_id(),
        signer.public_key_bytes(),
    )?;
    prepare_empty_active_ref_for_append(layout, &canonical_ref)?;
    // DC-53 Stage 2 C1: record this signer's key material under the held `ActiveLock`, immediately
    // before the append it gates -- not while planning, before the lock existed. Stage 1's version of
    // this call sat before lock acquisition; Stage 2's reject-on-conflict rule turns "check the
    // container, then append" into a check-then-act that a concurrent rollback-draft (or a
    // rollback-draft racing a commit) could otherwise both pass before either one appends,
    // undetected, since a rejected conflict here is unrecoverable (no prune/rewrite path exists for
    // this container). `worktree_patch/node_authoring.rs` already does this under its own lock; this
    // matches that shape.
    crate::author::author_key_index::record_author_key_material(
        layout,
        signer.key_id(),
        signer.public_key_bytes(),
        active_lock,
    )?;
    let wal_sequence = crate::commit_boundary::witness::append_patch_and_witness(
        layout,
        DEFAULT_ACTIVE_NAME,
        &canonical_ref,
        &envelope,
    )?;

    Ok(RollbackDraftReport {
        ref_name: canonical_ref,
        target_block_id: inverse.target_block_id,
        inverse_patch_id,
        author_key_id: signer.key_id().to_string(),
        wal_sequence,
        block_count: inverse.block_count,
        patch_count: inverse.patch_count,
        inverse_operation_count: inverse.inverse_operation_count,
        preview_change_count: preview.change_count,
        would_create_files: preview.would_create_files,
        would_delete_files: preview.would_delete_files,
        would_replace_files: preview.would_replace_files,
        operations: inverse.operations,
        preview_changes: preview.changes,
    })
}

/// The refusal for a ref whose tip is not the one this command planned over (0.59.0 RS2c).
fn ref_moved_while_planning(ref_name: &str, planned: ObjectId, now: ObjectId) -> PrikkError {
    PrikkError::Precondition(format!(
        "{ref_name} moved while this command planned: its tip was {planned} when it was read and {now} when it was read again; run this command again"
    ))
}

fn read_target_tip(layout: &RepositoryLayout, ref_name: &str) -> Result<RollbackTargetTip> {
    crate::ref_resolution::require_existing_ref(
        layout,
        ref_name,
        crate::ref_resolution::ReceivedRefs::LeftToNameValidation,
    )?;
    let ref_store = RefStore::new(layout.clone());
    let ref_state_id = ref_store
        .read_current_ref_state_id(ref_name)?
        .ok_or_else(|| PrikkError::InvalidName(format!("ref {ref_name} is not published")))?;
    // RFC 111 §6.1: `read_target_tip` never writes an object (this module's own doc: "writes no
    // object files"), so it takes one decoded index snapshot here instead of a fresh decode.
    let object_store = ObjectReadSnapshot::open(layout)?;
    let envelope = object_store
        .read_typed(ref_state_id, ObjectType::RefState)?
        .ok_or_else(|| crate::refs::missing_ref_state(layout, Some(ref_name), ref_state_id))?;
    let payload =
        RefStatePayload::decode_canonical(&envelope.canonical_payload, envelope.schema_version)?;
    if payload.ref_name != ref_name {
        return Err(PrikkError::Integrity(format!(
            "published RefState name mismatch: expected {ref_name}, got {}",
            payload.ref_name
        )));
    }
    Ok(RollbackTargetTip {
        ref_state_id,
        target_block_id: payload.target_object_id,
    })
}

#[cfg(test)]
mod tests;

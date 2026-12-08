//! Minimal local seal command implementation.
//!
//! This module publishes the currently active WAL as one Block and advances `heads/main` through
//! the existing RefState/RefUpdate primitives. It deliberately does not implement audit plugins,
//! patch application, real worktree state materialization, or conflict algebra.

use std::path::PathBuf;

use crate::arg_scan::{SetOnce, flag_value, mark_seen, unknown_argument};
use crate::commands::CliError;
use prikk_object::{CanonicalEncode, ObjectType, RefKind, RefStatePayload, RefUpdatePayload};
use prikk_store::{
    ActiveLock, ActiveRefMetadata, BlockLineage, DEFAULT_ACTIVE_NAME, GatedOperation,
    MaintainerSigner, ObjectWriteSession, RefPublication, RefStore, RepositoryLayout, Wal,
    finish_active_publication_cleanup, read_active_ref_metadata, seal_block,
    validate_local_branch_ref, verify_signer_trusted, worktree_baseline_matches_fold_being_sealed,
};

mod support;

use support::{
    collect_wal_patch_ids, current_ref_state, current_tip_matches_wal_patches,
    finish_current_publication, persist_wal_patches, signed_envelope,
};

/// Result of sealing the current active WAL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealCommandResult {
    /// Ref advanced by seal.
    pub ref_name: String,
    /// Number of patch records sealed.
    pub patch_count: usize,
    /// New block ID.
    pub block_id: prikk_object::ObjectId,
    /// New RefState ID.
    pub ref_state_id: prikk_object::ObjectId,
}

/// Run the local seal scaffold against an already-parsed ref name. AUD-10: parsing is the caller's
/// job now (`parse_seal_args`, called from `main.rs` before the signer is built), so that a bad
/// argument is refused before an unrelated missing-signer environment is ever consulted.
pub fn run_seal(
    root: PathBuf,
    ref_name: Option<String>,
    signer: &impl MaintainerSigner,
) -> std::result::Result<SealCommandResult, CliError> {
    let layout = RepositoryLayout::open(root).map_err(|err| err.to_string())?;
    // RFC 136 §10.3b.3: the derivation gate, before any write.
    prikk_store::ensure_worktree_replay_verified(&layout).map_err(|err| err.to_string())?;
    let active_lock =
        ActiveLock::acquire(&layout, DEFAULT_ACTIVE_NAME).map_err(|err| err.to_string())?;
    // 0.64.0 Series 2f S3: the current branch is read under the lock, so a `seal` seals onto the branch that is current when it writes (a
    // `branch switch` beside it runs before or after it). Over a held lock it waits, then refuses.
    let ref_name = crate::current_branch::resolve_ref_for_write(&layout, ref_name)?;
    seal_active_no_audit(layout, &active_lock, &ref_name, signer)
}

/// Parse `prikk seal`'s own arguments. `pub(crate)` so `main.rs` can call it before building the
/// maintainer signer -- see [`run_seal`]'s doc comment.
pub(crate) fn parse_seal_args(args: Vec<String>) -> std::result::Result<Option<String>, CliError> {
    let mut allow_no_audit = false;
    let mut ref_name = None;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--allow-no-audit" => mark_seen(&mut allow_no_audit, "--allow-no-audit")?,
            "--ref" => {
                let value = flag_value(&mut iter, "seal --ref")?;
                ref_name.set_once("--ref", value)?;
            }
            other => return Err(unknown_argument("seal", other)),
        }
    }
    if !allow_no_audit {
        return Err(CliError::Usage(
            "seal scaffold requires --allow-no-audit".to_string(),
        ));
    }
    // RFC 151 §2.2: an explicit `--ref` is still validated here, before the signer is built; an
    // absent one resolves to the current branch once the repository is open (`run_seal`).
    ref_name
        .map(|ref_name| {
            validate_local_branch_ref(&ref_name).map_err(|err| CliError::from(err.to_string()))
        })
        .transpose()
}

fn seal_active_no_audit(
    layout: RepositoryLayout,
    active_lock: &ActiveLock,
    ref_name: &str,
    signer: &impl MaintainerSigner,
) -> std::result::Result<SealCommandResult, CliError> {
    let ref_name = validate_local_branch_ref(ref_name).map_err(|err| err.to_string())?;
    // RFC 165 R3 (C3) + Addendum 1 §1: refuse while another ref's publication is incomplete, or
    // while the ref log has a lead-free tail not attributable to this ref (Rule D), before any
    // write -- `ref_name` excluded from both, so this seal's own DC-38 retry of its own interrupted
    // publication (the tip-already-matches path below, and an attributable torn tail) is never
    // blocked by the very state it is about to resolve.
    prikk_store::ensure_may_publish(&layout, &ref_name).map_err(|err| {
        // Part B review carry 1/2: name `ref complete` only when another ref's own refusal is a
        // genuine N3 lead, matched by the error's own variant, never by its words.
        if matches!(err, prikk_error::PrikkError::IncompletePublication(_)) {
            prikk_store::incomplete_publication_refusal_naming_any_lead(&layout, Some(&ref_name))
                .map(|refined| refined.to_string())
                .unwrap_or_else(|_| err.to_string())
        } else {
            err.to_string()
        }
    })?;
    let wal = Wal::for_layout(&layout, DEFAULT_ACTIVE_NAME);
    let replay = wal.replay().map_err(|err| err.to_string())?;
    // RFC 166 round 2 §0: the commit-witness classification speaks first, before the older
    // tail/damage checks below -- see `node_authoring.rs::author_inner`'s identical fix.
    // `owning_ref_now` is read fresh (whatever is actually on disk), not assumed `Valid(ref_name)`:
    // the dedicated ownership-match check below (does the queue belong to *this* ref) is a different
    // question classify does not answer, and still needs the real value regardless of what classify
    // finds.
    let owning_ref_now = read_active_ref_metadata(&layout).map_err(|err| err.to_string())?;
    {
        let witness = prikk_store::read_witness(&layout, DEFAULT_ACTIVE_NAME)
            .map_err(|err| err.to_string())?;
        let verdict = prikk_store::classify(&layout, &replay, &owning_ref_now, &witness)
            .map_err(|err| err.to_string())?;
        if let Some(reason) = prikk_store::write_refusal_reason(
            &verdict,
            Some(prikk_store::RestoreRefusalContext {
                layout: &layout,
                witness: &witness,
                queued_count: replay.records.len(),
            }),
        ) {
            return Err(CliError::from(reason));
        }
    }
    // Row 3 only past this point: a genuine crash tail the classification above already confirmed
    // is not acknowledged damage.
    if replay.trailing_partial_bytes != 0 {
        return Err(CliError::from(format!(
            "active WAL has {} trailing partial bytes; run verify/doctor before seal",
            replay.trailing_partial_bytes
        )));
    }
    // RFC 102 Stage 2: a damaged record no longer makes `replay()` return `Err` -- without this,
    // `replay.records` below silently omits the damaged one, and `persist_wal_patches`/the sealed
    // Block's `patch_ids` would seal exactly that reduced set, permanently, with no refusal and no
    // trace of the dropped patch in history.
    if replay.has_item_failure() {
        return Err(CliError::from(
            "active WAL has a damaged record; run verify/doctor before seal".to_string(),
        ));
    }
    if replay.records.is_empty() {
        // 0.58.0 step 0b: a refusal comes before the first write ("every refusal before the first write"). This used to remove
        // stale active ref metadata and then refuse, so the command that said "nothing to seal" had written. The metadata stays;
        // `verify` and `doctor` report it as information, and the next `prikk commit` replaces it.
        return Err(CliError::from(
            "active WAL has no patch records to seal".to_string(),
        ));
    }
    match owning_ref_now {
        ActiveRefMetadata::Valid(actual) if actual == ref_name => {}
        ActiveRefMetadata::Valid(actual) => {
            // 0.59.0 step G2a: a queue seals onto the branch it belongs to; naming it is the command that works from here (measured).
            return Err(CliError::from(format!(
                "active WAL is owned by {actual}; requested seal ref is {ref_name}: `prikk seal --allow-no-audit --ref {actual}` seals \
                 that queue onto {actual}"
            )));
        }
        ActiveRefMetadata::Missing => {
            return Err(CliError::from(
                "active WAL has records but active ref metadata is missing".to_string(),
            ));
        }
        ActiveRefMetadata::Invalid(reason) => {
            return Err(CliError::from(format!(
                "active WAL has records but active ref metadata is malformed: {reason}"
            )));
        }
    }

    let ref_store = RefStore::new(layout.clone());
    // RFC 164 Rule D: the pointer index's own tail check, before any content-object write below
    // (`persist_wal_patches`, `seal_block`) -- previously this ref's own pointer-index tail was not
    // checked until `publish_locked`'s own, later `Ready`-branch-only call, by which point a block
    // and its patches were already durably written, for nothing (a refused publication left them
    // unreferenced, not undone). `current_ref_state` below already reads the pointer index too (and
    // so already refuses on damage via `has_item_failure()`); this call adds the tail half.
    ref_store
        .ensure_pointer_index_has_no_tail(&ref_name)
        .map_err(|err| err.to_string())?;
    // 0.59.0 RS2b: the ref's RefState is read through a `FileObjectStore` (it checks the object index on every read) and the write session opens
    // after the pointer was read, so its snapshot holds the RefState and the Block it names.
    let current = current_ref_state(
        &layout,
        &prikk_store::FileObjectStore::new(layout.clone()),
        &ref_store,
        &ref_name,
    )?;
    // 0.65.0 Series 3 (A1): a closed branch stays closed. **The RefState checked is the one this publication's compare-and-swap expects** (`current`,
    // read once above, under the active lock), and nothing has been written yet.
    if let Some(state) = current.as_ref() {
        prikk_store::ensure_ref_may_be_extended(&ref_name, &state.payload)
            .map_err(CliError::from)?;
    }
    let mut object_store = ObjectWriteSession::open(&layout).map_err(|err| err.to_string())?;
    // 0.56.0 step W2e: read once, here -- after `current_ref_state` above has already confirmed
    // the ref's own pointer/log state is sound (not before: this predicate's own
    // `resolve_worktree_baseline` call resolves the same ref, and reading it any earlier than
    // this surfaced a *less specific* integrity error for a corrupted-pointer-with-ref-log-history
    // repository than the one `current_ref_state` itself already gives, measured directly against
    // `genesis_end_to_end::seal_rejects_missing_pointer_with_ref_log_history` while drafting this
    // round -- moved here to fix it, not merely to make this one test pass) -- and before anything
    // below drains or advances this ref. The comparison this needs is "does the worktree's
    // recorded baseline already match the fold about to be sealed" (the sealed tip `ref_name`
    // resolves to right now, plus this exact `replay`, not yet drained). See
    // `worktree_baseline_matches_fold_being_sealed`'s own doc for why this must gate both record
    // writes below (the DC-38 retry path and the ordinary seal path), not merely one of them.
    let record_matches_fold_being_sealed =
        worktree_baseline_matches_fold_being_sealed(&layout, &ref_name, &replay)
            .map_err(|err| err.to_string())?;
    let wal_patch_ids = collect_wal_patch_ids(&replay.records)?;
    if let Some(current) = current.as_ref() {
        if current_tip_matches_wal_patches(&object_store, current, &wal_patch_ids)? {
            verify_signer_trusted(&layout, signer, GatedOperation::Seal)
                .map_err(|err| err.to_string())?;
            finish_current_publication(
                &ref_store,
                &mut object_store,
                active_lock,
                &ref_name,
                current,
                signer,
            )?;
            finish_active_publication_cleanup(&layout, active_lock)
                .map_err(|err| err.to_string())?;
            // 0.56.0 step W2 (R1), amended step W2e: the fold is now sealed -- the new block, WAL
            // back to empty -- but the record only advances to claim that when the worktree's own
            // recorded baseline actually matched the fold just sealed (`record_matches_fold_being_sealed`,
            // computed above, before this drain). Otherwise the worktree was never told about
            // whatever just got folded in (`rollback-draft --append-inverse`'s own shape), and
            // advancing the record here would falsely claim it now matches a tip it was never
            // written to match; leaving it untouched is what lets the next comparison correctly
            // read `Behind` and resync through `branch switch`.
            if record_matches_fold_being_sealed {
                prikk_store::record_worktree_baseline(
                    &layout,
                    &ref_name,
                    Some(current.target_block_id),
                    0,
                    &[],
                )
                .map_err(|err| err.to_string())?;
            }
            return Ok(SealCommandResult {
                ref_name,
                patch_count: wal_patch_ids.len(),
                block_id: current.target_block_id,
                ref_state_id: current.ref_state_id,
            });
        }
    }
    layout
        .require_current_format()
        .map_err(|err| err.to_string())?;
    verify_signer_trusted(&layout, signer, GatedOperation::Seal).map_err(|err| err.to_string())?;
    // 0.66.0: nothing is built on history the repository no longer trusts. Asked before the first write (`persist_wal_patches`).
    let behind: Vec<(prikk_store::Behind, prikk_store::Building<'_>)> = current
        .iter()
        .map(|state| {
            (
                prikk_store::Behind::Branch(state.ref_state_id),
                prikk_store::Building::Branch(&ref_name),
            )
        })
        .collect();
    let judged = prikk_store::ensure_may_build_on(&layout, &object_store, "seal", &behind)
        .map_err(prikk_store::with_queued_work_way_out)
        .map_err(CliError::from)?;
    drop(behind);
    let patch_ids = persist_wal_patches(&mut object_store, &replay.records)?;
    let parent = current.as_ref().map(|state| state.target_block_id);
    let block_id = seal_block(
        &layout,
        &mut object_store,
        BlockLineage::Linear { parent },
        &patch_ids,
        signer,
    )
    .map_err(|err| err.to_string())?;
    let update_seq = match current.as_ref() {
        Some(state) => state
            .update_seq
            .checked_add(1)
            .ok_or_else(|| format!("seal {ref_name}: ref-state update_seq overflow"))?,
        None => 1,
    };
    let previous_ref_state_id = current.as_ref().map(|state| state.ref_state_id);
    let ref_state_payload = RefStatePayload {
        ref_name: ref_name.to_string(),
        kind: RefKind::Branch,
        target_object_id: block_id,
        update_seq,
        previous_ref_state_id,
        required_attestation_ids: Vec::new(),
        closed: false,
    };
    let ref_state_envelope = signed_envelope(
        ObjectType::RefState,
        1,
        ref_state_payload
            .to_canonical_bytes()
            .map_err(|err| err.to_string())?,
        signer,
    )?;
    let ref_state_id = ref_state_envelope.object_id();
    let ref_update_payload = RefUpdatePayload {
        ref_name: ref_name.to_string(),
        old_ref_state_id: previous_ref_state_id,
        new_ref_state_id: ref_state_id,
        new_target_object_id: block_id,
        update_seq,
        created_at: 0,
        author_key_id: signer.key_id().to_string(),
    };
    let ref_update_envelope = signed_envelope(
        ObjectType::RefUpdate,
        1,
        ref_update_payload
            .to_canonical_bytes()
            .map_err(|err| err.to_string())?,
        signer,
    )?;
    let publication = RefPublication {
        ref_name: ref_name.clone(),
        expected_previous_ref_state_id: previous_ref_state_id,
        ref_state: ref_state_envelope,
        ref_update: ref_update_envelope,
    };
    let published_ref_state_id = ref_store
        .finish_interrupted_publication_with_object_store(
            &mut object_store,
            active_lock,
            &publication,
        )
        .map_err(|err| err.to_string())?;
    judged.published(&layout, active_lock, &[block_id, published_ref_state_id]);
    finish_active_publication_cleanup(&layout, active_lock).map_err(|err| err.to_string())?;
    // 0.56.0 step W2 (R1), amended step W2e: see the DC-38 retry path's own identical comment
    // above -- the same `record_matches_fold_being_sealed`, computed once before this seal drained
    // anything, gates this write too.
    if record_matches_fold_being_sealed {
        prikk_store::record_worktree_baseline(&layout, &ref_name, Some(block_id), 0, &[])
            .map_err(|err| err.to_string())?;
    }
    Ok(SealCommandResult {
        ref_name,
        patch_count: patch_ids.len(),
        block_id,
        ref_state_id: published_ref_state_id,
    })
}

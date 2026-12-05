//! RFC 151 §2.3: `prikk branch switch heads/<name>` -- move the worktree and the current-branch
//! pointer from one branch to another, losing nothing.
//!
//! **Refusals, in order, each `Precondition` naming the way out:**
//! 1. the target is not an existing local branch, or is closed -- except a self-switch whose own
//!    comparison already reads `Behind` against an unpublished target (0.56.0 step W3-0): RFC 147
//!    §2i's own "an unpublished current branch is never 'does not exist'" extends here too, and
//!    the switch materializes the target's empty (Genesis) state instead;
//! 2. the active WAL holds unsealed work owned by a ref other than the target;
//! 3. the worktree is not clean against the branch being left (`worktree_status`'s own report --
//!    untracked files are not a difference this refuses on; they are never touched);
//! 4. a file the target needs is in the way: an untracked file, or a non-file, at a path the
//!    target writes. Checked for every path before the first write, so a refusal writes nothing;
//! 5. (0.59.0 step W2) the target's own queue holds a path the switch would overwrite, create, delete or give a new mode: the
//!    queue is not in the sealed files the switch writes, so those files would be put over the user's committed-but-unsealed
//!    work. See [`crate::queue_held`]. Also before the first write.
//!
//! **The transition.** Create or replace every file of the target's replay baseline (the one
//! `checkout --patch-plan` derives), then delete each file of the old baseline the target lacks --
//! **only when its bytes still equal the old baseline's**, which after refusal 3 is every one of
//! them. Untracked files are never read for deletion. The pointer is written **last**.
//!
//! **Crash posture.** Writes are atomic per file, and the whole transition -- writes, deletions and
//! the pointer and the record -- sits inside the worktree-dirty marker, which is cleared **last**, after the pointer and the
//! record are written (the record before the clear since 0.64.0 Series 2d S2). So an interrupted switch leaves no torn file and the marker set (which makes `commit`
//! refuse until the worktree is re-verified), and:
//! - interrupted in the write phase: the pointer names the old branch and every old file the target
//!   lacks is still present;
//! - interrupted in the delete phase or at the pointer write: the pointer names the old branch and
//!   every target file is already in place;
//! - interrupted at the record's write or the marker clear: the pointer already names the target.
//!
//! **Running the same switch again completes it.** While the marker is set, refusal 3 also accepts a
//! path already holding the target's bytes and a path already absent that the target lacks -- exactly
//! the states an interrupted switch leaves, and states in which switching loses nothing, since those
//! paths end where the target puts them -- and "already on the target" is not a no-op until the
//! marker has been cleared.
//!
//! **An unresolvable pointer** (malformed, or naming a missing branch) passes `from = None`. The files being left are then the worktree
//! record's (0.64.0 Series 2d S1): refusal 3 is not asked, and the plan removes or replaces those the worktree still holds unchanged
//! and refuses a changed one as in the way. With no record either, no file counts as replaceable and nothing is deleted. Either way
//! `doctor`'s route ("run `prikk branch switch`") is usable without risking a byte.
//!
//! **An unborn record of the branch left, over its history** (0.64.0 Series 2g), reads as no record where the switch leaves that branch
//! (`unborn_record_reads_as_missing`), and as it is for the self-switch.

use std::collections::BTreeMap;
use std::path::Path;

use prikk_error::{PrikkError, Result};
use prikk_object::{NodeKind, ObjectId, ObjectType, RefStatePayload};

use crate::blob_access::ensure_blob_matches_node_kind;
use crate::commit_boundary::active::{ActiveRefMetadata, read_active_ref_metadata_for};
use crate::commit_boundary::classification::NO_COMMAND_REPAIRS_THE_QUEUE;
use crate::commit_boundary::classification::{Verdict, classify};
use crate::commit_boundary::witness::{WitnessState, read_witness};
use crate::foundation::fsutil::{
    EntryKind, ensure_directory_required, inspect_entry, read_file_required,
    remove_worktree_file_required, rewrite_in_place_or_create_required,
    set_regular_file_mode_required, stat_file_state_if_exists, write_worktree_file_atomically,
};
use crate::foundation::layout::{DEFAULT_ACTIVE_NAME, RepositoryLayout};
use crate::foundation::temp_files::remove_leftover_worktree_temporaries;
use crate::lock::ActiveLock;
use crate::object_store::{ObjectReadSnapshot, ObjectReader};
use crate::patch_replay::{ReplayManifest, ReplayManifestEntry, SnapshotAnchorFallback};
use crate::refs::ref_log_summary::something_is_published;
use crate::refs::{RefStore, validate_local_branch_ref};
use crate::wal::Wal;
use crate::worktree_marker::{
    MarkedTarget, clear_worktree_dirty, mark_worktree_dirty,
    refuse_a_run_that_would_not_finish_the_marker, worktree_is_dirty,
};
use crate::worktree_status::{WorktreeChange, WorktreeChangeKind, worktree_status};
use crate::{ActiveRefOwnership, active_ref_ownership};

/// What a completed `branch switch` did.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchSwitchReport {
    /// The branch left, when the pointer could be resolved; `None` otherwise.
    pub from: Option<String>,
    /// 0.64.0 Series 2d S1: where the pointer could not be resolved, the ref the worktree record names, whose recorded files this
    /// switch took as the ones being left. `None` where the pointer resolved, and where there is no record to go by.
    pub left_by_the_record: Option<String>,
    /// The branch the pointer now names.
    pub to: String,
    /// Files created or replaced with the target's bytes.
    pub written_files: usize,
    /// Target files already present with identical bytes.
    pub unchanged_files: usize,
    /// Files of the old baseline the target lacks, removed.
    pub deleted_files: usize,
    /// Temporaries a stopped run left beside the files written, removed by this one (their bytes were a prefix of what it wrote).
    pub removed_temporaries: usize,
    /// `true` when `to` was already the current branch and nothing was done.
    pub already_current: bool,
    /// `true` when the pointer could not be resolved and the switch wrote it naming `to`: the unborn default `heads/main` (0.63.0 Series 3
    /// D2.3), or an unpublished `to` whose self-switch was stopped while writing it (Series 3d H2). `false` otherwise.
    pub pointer_completed: bool,
    /// 0.57.0 step 1c: `true` when `to` was already the current branch, the worktree's recorded
    /// baseline was absent or ignored, and the worktree is clean against the branch -- so the switch
    /// wrote the record (and nothing else). `false` otherwise.
    pub worktree_record_restored: bool,
    /// 0.63.0 Series 3c G1: `true` when `to` was already the current branch, unpublished, and a switch marker naming it was
    /// left over a worktree the record does not show behind it -- a command interrupted before its publish, or (0.64.0) the
    /// switch of that branch stopped after its record. Nothing was left to write; the switch cleared the marker. `false`
    /// otherwise.
    pub interrupted_marker_cleared: bool,
    /// The replay-verified snapshot the switch could not anchor at, if any (RFC 136 increment 2b). The
    /// switch replayed from genesis instead; the worktree is the same either way.
    pub anchor_fallback: Option<SnapshotAnchorFallback>,
}

/// Switch the worktree and the current branch to `target`, from the branch `branch_being_left` answers. See the module doc for the
/// refusals, the order of writes and the crash posture.
///
/// `branch_being_left` is **called under the active lock** (0.64.0 Series 2e K1): the store never reads the pointer itself (RFC 151
/// §2.1), and the caller's answer is only good while no other switch can run. It answers `None` where the pointer cannot be resolved.
pub fn switch_branch(
    layout: &RepositoryLayout,
    branch_being_left: impl FnOnce(&RepositoryLayout) -> Option<String>,
    target: &str,
) -> Result<BranchSwitchReport> {
    layout.require_current_format()?;
    let target = validate_local_branch_ref(target)?;
    let _lock = ActiveLock::acquire_for_write(layout, DEFAULT_ACTIVE_NAME)?;
    let read = branch_being_left(layout);
    let from = read.as_deref();
    // RFC 136 §10.3b.3: the derivation gate, before any write.
    crate::worktree_marker::ensure_worktree_replay_verified(layout)?;
    // 0.63.0 Series 3f: a stopped run of another ref is finished first; before the pointer writes below.
    refuse_a_run_that_would_not_finish_the_marker(layout, &target, true)?;

    // 0.63.0 Series 3 D2.3 (A): over an unresolvable pointer, in a repository that holds nothing but the unborn default, the switch goes on as the self-switch -- the one
    // case `switch` answered "does not exist; run `branch create` first" for a branch `create` cannot make. 0.64.0 D2: **the pointer is written after every refusal**, below
    // (where the switch finds nothing to do, or before its first write); written here, a refused switch said "(nothing was written)" after writing it.
    let unborn_default = from.is_none() && unborn_default_way_out_applies(layout, &target)?;
    // 0.63.0 Series 3d H2: and a self-switch stopped while it wrote the pointer, which its marker names instead. It goes on as that
    // self-switch and writes the pointer where every switch does, under the marker.
    let torn_self_switch =
        from.is_none() && stopped_at_the_pointer_by_a_self_switch(layout, &target)?;
    let from = if unborn_default || torn_self_switch {
        Some(target.as_str())
    } else {
        from
    };
    let pointer_completed = unborn_default || torn_self_switch;
    // 0.64.0 Series 2c F3: a closed current branch is still the branch being left -- its files are what the worktree holds. It is not one
    // to switch to again, nor one `branch create` starts from.
    let leaving_closed = match from {
        Some(from) => crate::refs::branch_is_closed(layout, from)?,
        None => false,
    };

    // RFC 147 §2j: naming the branch already current is a no-op whether or not it has ever been
    // sealed -- checked *before* refusal 1, which is about a target that names something else. The
    // unpublished current branch is never "does not exist" here (RFC 147 §2i's own ruling), so this
    // must not funnel through that refusal even by accident.
    //
    // 0.56.0 step W2 (R2): amended -- naming the current branch is a no-op only when the record also
    // shows this worktree is not behind it. When it is (some other command moved the ref without
    // touching the worktree), falling through to the ordinary materialization below is the resync:
    // this is what dissolves §2.7's deadlock ("switch to yourself" used to be an unconditional
    // no-op, so there was no command that could ever bring a stale worktree back in sync). A cheap,
    // separate WAL read here (not the one `active_replay` below becomes) -- its own soundness is
    // refusal 2's job, just below, not this check's.
    //
    // 0.63.0 Series 3c G1: one case passes with the marker set. A command that publishes the current branch marks it first
    // (`mark_current_branch_switch_pending`); killed before the publish, it leaves a switch marker naming an unpublished
    // branch, which refusal 1 below answered with "does not exist". Clearing it is sound because of two facts:
    // - no such command writes the worktree before its publish;
    // - the one marker writer that writes before publishing anything, the self-switch of an unpublished branch below, writes only
    //   from a record `Behind`, and rewrites it only after its last file, deletion and pointer write (0.64.0 Series 2d S2: before
    //   its marker clear). Until that rewrite begins the record stays `Behind`; a rewrite stopped part-way reads `NoRecord`.
    // So under such a marker, `Current | NoRecord` means **nothing is left to write**: nothing was ever to be written, or all of it
    // was and only the clear is missing. `Behind` goes on to the path below, unchanged.
    let interrupted_publication = from == Some(target.as_str())
        && matches!(
            crate::worktree_marker::interrupted_target(layout)?,
            Some(MarkedTarget::Switch(ref marked)) if *marked == target
        )
        && crate::is_unpublished_local_branch(layout, &target)?;
    if from == Some(target.as_str())
        && !leaving_closed
        && (!worktree_is_dirty(layout)? || interrupted_publication)
    {
        let probe_replay = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME).replay()?;
        let comparison =
            crate::worktree_baseline::compare_worktree_baseline(layout, &target, &probe_replay)?;
        let current = matches!(
            comparison,
            crate::worktree_baseline::WorktreeBaselineComparison::NoRecord
                | crate::worktree_baseline::WorktreeBaselineComparison::Current
        );
        if current {
            if unborn_default {
                write_current_branch_whole(layout, &target)?;
            }
            // Before the record restore below, which writes nothing while the marker is set.
            if interrupted_publication {
                clear_worktree_dirty(layout)?;
            }
            // 0.57.0 step 1c: an absent or ignored record is restored here, but only when the
            // worktree is clean against the branch -- the one condition under which "last written
            // from this tip" is true. Otherwise nothing is written, as before.
            let worktree_record_restored = if matches!(
                comparison,
                crate::worktree_baseline::WorktreeBaselineComparison::NoRecord
            ) {
                match plan_worktree_record_restore(
                    layout,
                    &target,
                    &probe_replay,
                    PlanCache::Refresh,
                )? {
                    WorktreeRecordRestore::Restorable(identity) => {
                        crate::worktree_baseline::write_worktree_baseline_identity(
                            &identity, layout,
                        )?;
                        true
                    }
                    WorktreeRecordRestore::NotClean => false,
                }
            } else {
                false
            };
            return Ok(BranchSwitchReport {
                from: Some(target.clone()),
                left_by_the_record: None,
                to: target,
                written_files: 0,
                unchanged_files: 0,
                deleted_files: 0,
                removed_temporaries: 0,
                already_current: true,
                pointer_completed,
                worktree_record_restored,
                interrupted_marker_cleared: interrupted_publication,
                anchor_fallback: None,
            });
        }
    }

    // Refusal 1: an existing, open local branch -- except a self-switch whose own comparison
    // already reads `Behind` against a target with no published `RefState` at all (0.56.0 step
    // W3-0). RFC 147 §2i's own reasoning ("an unpublished current branch is never 'does not
    // exist'") already governs the no-op path just above; it has no equivalent here, so this
    // self-switch refused unconditionally even though the no-op path would treat the same target
    // as existing were the comparison `Current`/`NoRecord` instead of `Behind` -- exactly the
    // `worktree-patch.md` walkthrough's own stuck shape (`commit --ref heads/topic` on a
    // genuinely unborn ref, then `seal`, leaves `heads/main` unpublished and the record `Behind`
    // it). A cheap, separate WAL read here, mirroring the no-op check's own `probe_replay` just
    // above -- its own soundness is refusal 2's job, just below, not this check's. Scoped as
    // narrowly as the shape itself: any other target lacking a published `RefState` (one never
    // named by `commit --ref`, or a genuinely nonexistent branch) still refuses exactly as before,
    // since `from == Some(target.as_str())` is false for it.
    let self_switch_unpublished_behind = from == Some(target.as_str())
        && RefStore::new(layout.clone())
            .read_current_ref_state_id(&target)?
            .is_none()
        && matches!(
            crate::worktree_baseline::compare_worktree_baseline(
                layout,
                &target,
                &Wal::for_layout(layout, DEFAULT_ACTIVE_NAME).replay()?,
            )?,
            crate::worktree_baseline::WorktreeBaselineComparison::Behind { .. }
        );
    if !self_switch_unpublished_behind {
        require_open_branch(layout, &target, from.filter(|_| !leaving_closed))?;
    }

    // Refusal 2: unsealed work belongs to the target or to nobody.
    let wal = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME);
    let active_replay = wal.replay()?;
    if active_replay.trailing_partial_bytes != 0 || active_replay.has_item_failure() {
        return Err(PrikkError::Integrity(
            "the active WAL is damaged or has a partial tail; run `prikk doctor` before switching"
                .to_string(),
        ));
    }
    if !active_replay.records.is_empty() {
        if let ActiveRefOwnership::OwnedByOther(owner) = active_ref_ownership(layout, &target)? {
            return Err(PrikkError::Precondition(format!(
                "the active WAL holds unsealed work for {owner}; seal it (`prikk seal \
                 --allow-no-audit --ref {owner}`) before switching to {target}"
            )));
        }
    }
    // 0.56.0 step W2d-2: a **self-switch** (`from == Some(target)`) whose active WAL is non-empty
    // and whose queued fold has moved (`compare_worktree_baseline` reads `Behind`) now refuses here,
    // before any write, rather than materializing. W2c's own fold-materializing branch (removed by
    // this round -- see the deleted `patch_replay::folded_materialize` module and this file's own
    // git history) built the sealed portion of what it wrote through
    // `resolve_folded_worktree_baseline`, the lifecycle cache -- never through
    // `replay_for_verified_worktree_write`'s own RFC 136 verified-anchor gate, the way every other
    // worktree-overwriting path in this function does. A resync that bypasses that gate is a
    // destructive write on an unverified derivation (the review's own words). Refusal 2, just
    // above, has already confirmed a non-empty active WAL here is owned by `target` itself, so this
    // check only ever fires for the ref actually being switched to -- never another ref's work.
    // The way out this names (`seal`, then `branch switch` again) drains the queue into a new
    // sealed tip, after which the active WAL is empty, this condition no longer applies, and the
    // ordinary materialization below (always `replay_for_verified_worktree_write`) handles it
    // through the verified path, same as any other switch. The fold's own content-identity digest
    // (`WorktreeBaselineIdentity::queued_fold`, compared by `compare_worktree_baseline`) is kept --
    // it is what *detects* this case; only the materialization branch that tried to *act* on the
    // detection by writing unverified bytes is removed.
    if from == Some(target.as_str()) && queued_fold_is_ahead(layout, &target, &active_replay)? {
        return Err(PrikkError::Precondition(format!(
            "the active WAL holds a queued fold for {target} that has moved without its \
             sealed block moving; a self-switch cannot resync it without bypassing the \
             verified-anchor write gate. Run `prikk seal --allow-no-audit --ref {target}` to \
             drain the queue, then `prikk branch switch {target}` again (nothing was written)"
        )));
    }

    // RFC 136 increment 2b: the target's tree may start only at a replay-verified snapshot --
    // except the self-switch-to-unpublished-`Behind` shape just exempted from refusal 1 above
    // (0.56.0 step W3-0), whose target has no published tip to anchor replay at in the first
    // place. Its true "sealed tip" is RFC 147 §2i's own Genesis: an empty baseline, the same shape
    // `resolve_worktree_baseline`'s own `Genesis` branch (`patch_replay.rs`) already gives an
    // unpublished ref elsewhere in this codebase (`commit --ref <unborn ref>`'s own authoring
    // path). `replay_for_verified_worktree_write` itself errors ("ref ... is not published") for
    // exactly this ref, so it is not called for this one case -- the empty manifest is built by
    // hand instead, with no baseline block and no anchor to have fallen back from.
    let (target_manifest, target_baseline_block_id, anchor_fallback): (
        ReplayManifest,
        Option<ObjectId>,
        Option<SnapshotAnchorFallback>,
    ) = if self_switch_unpublished_behind {
        (ReplayManifest { files: Vec::new() }, None, None)
    } else {
        let (target_replay, anchor_fallback) =
            crate::patch_replay::replay_for_verified_worktree_write(layout, &target)?;
        (
            target_replay.manifest,
            Some(target_replay.target_block_id),
            anchor_fallback,
        )
    };
    // 0.56.0 step W2d-2: every switch -- including a self-switch -- now always writes exactly the
    // sealed-tip-only, verified-anchor manifest. `recorded_queued_ids`/`recorded_wal_sequence` are
    // therefore always empty/`0` here, as they were before W2c's now-removed branch: the one case
    // that would have recorded a non-empty fold (self-switch, non-empty queue, `Behind`) is refused
    // above instead of reaching this point.
    let recorded_queued_ids: Vec<ObjectId> = Vec::new();
    let recorded_wal_sequence: u64 = 0;
    // 0.57.0 U3: the same collision rule every other materializer asks, before any decision below and any write.
    crate::worktree::refuse_colliding_manifest_paths(&target_manifest)?;
    let target_files: BTreeMap<&str, &ReplayManifestEntry> = target_manifest
        .files
        .iter()
        .map(|entry| (entry.path.as_str(), entry))
        .collect();
    // 0.64.0 Series 2d S1: where the pointer says nothing, the worktree record still names what was written here, so its tree is the one
    // being left -- without it the switch removed nothing, and the next `commit` recorded the left branch's files. A record that names a
    // Block the repository does not hold reads as no record, as everywhere. The helpers below take the record's ref name: where that
    // ref still holds the recorded state they read it, and where it moved on they read the recorded one.
    let left_by_the_record = match from {
        Some(_) => None,
        None => match crate::worktree_baseline::read_worktree_baseline(layout)? {
            Some(recorded)
                if crate::worktree_baseline::recorded_baseline_block_is_held(
                    &ObjectReadSnapshot::open(layout)?,
                    &recorded,
                )? =>
            {
                Some(recorded.ref_name)
            }
            _ => None,
        },
    };
    let tree_left = from.or(left_by_the_record.as_deref());
    // 0.64.0 Series 2g: an unborn record of the branch left, over its history, reads as missing here.
    let unwritten = match from {
        Some(from) => {
            crate::worktree_baseline::unborn_record_reads_as_missing(layout, from, &target)?
        }
        None => false,
    };
    let from_files = match tree_left {
        Some(from) if unwritten => {
            crate::worktree_materialize::baseline_files(layout, from, &active_replay)?
        }
        Some(from) => crate::worktree_materialize::baseline_files_against_record_or_live(
            layout,
            from,
            &active_replay,
        )?,
        None => BTreeMap::new(),
    };

    // Refusal 3: clean against the branch being left. Not asked of a tree the record alone names (S1): a switch over an unresolvable
    // pointer is a way out, and the plan below already refuses a changed file and removes only an unchanged one.
    if let Some(from) = from {
        require_clean(
            layout,
            from,
            &target,
            &target_files,
            &active_replay,
            leaving_closed,
            unwritten,
        )?;
    }

    // 0.64.0 Series 2f W4: over an unborn record of a branch with history, `from_files` is empty because the record says nothing was written,
    // not because a file is not that branch's.
    let record_says_nothing = match tree_left {
        Some(left) if !unwritten => matches!(
            crate::worktree_baseline::compare_worktree_baseline(layout, left, &active_replay)?,
            crate::worktree_baseline::WorktreeBaselineComparison::Behind { ref recorded, .. }
                if crate::worktree_baseline::says_nothing_was_written(recorded)
        ),
        _ => false,
    };

    // Refusal 4, and the plan: every decision made before the first write.
    let root = layout.worktree_mutation_root();
    let mut writes = Vec::new();
    let mut unchanged = Vec::new();
    let mut deletes = Vec::new();
    let mut in_the_way = Vec::new();
    for entry in &target_manifest.files {
        let path = entry.path.as_str();
        match inspect_entry(root, Path::new(path))? {
            None => writes.push(entry),
            Some(EntryKind::Regular) => {
                let current = read_file_required(root, Path::new(path))?;
                if current == entry.bytes {
                    unchanged.push(entry);
                } else if from_files
                    .get(path)
                    .is_some_and(|(blob, kind)| matches_blob(&current, *blob, *kind))
                {
                    writes.push(entry);
                } else if from_files.contains_key(path) {
                    // Reached only where the dirty check is not asked (S1).
                    in_the_way.push(format!("{path} (changed since the branch being left)"));
                } else {
                    let why = if record_says_nothing {
                        "differs, and the worktree's record says nothing was written here"
                    } else {
                        "a file that is not part of the branch being left"
                    };
                    in_the_way.push(format!("{path} ({why})"));
                }
            }
            Some(_) => in_the_way.push(format!("{path} (not a regular file)")),
        }
    }
    for (path, (blob, kind)) in &from_files {
        if target_files.contains_key(path.as_str()) {
            continue;
        }
        match inspect_entry(root, Path::new(path))? {
            None => {}
            Some(EntryKind::Regular) => {
                let current = read_file_required(root, Path::new(path))?;
                if matches_blob(&current, *blob, *kind) {
                    deletes.push(path.clone());
                } else {
                    in_the_way.push(format!("{path} (changed since the branch being left)"));
                }
            }
            Some(_) => in_the_way.push(format!("{path} (not a regular file)")),
        }
    }
    if !in_the_way.is_empty() {
        return Err(PrikkError::Precondition(format!(
            "refusing to switch to {target}: {} in the way of its files: {}; move them aside and \
             run the switch again (nothing was written)",
            in_the_way.len(),
            in_the_way.join(", ")
        )));
    }

    // Refusal 5 (0.59.0 step W2): a path the target's queue holds is never changed on disk. After refusal 4 and before the
    // first write, like it.
    if let Some(queue) = crate::queue_held::QueueFacts::of(&active_replay) {
        crate::queue_held::refuse_when_the_queue_holds_a_changed_path(
            layout,
            &queue,
            &crate::queue_held::Who::Switch { target: &target },
            &crate::queue_held::PlannedChanges {
                written: writes.iter().map(|entry| entry.path.as_str()).collect(),
                deleted: deletes.iter().map(String::as_str).collect(),
                unchanged: &unchanged,
            },
        )?;
    }

    // The transition: writes, then deletions, then the pointer, then the record, and only then the marker -- so an
    // interruption anywhere, the pointer's and the record's writes included, leaves a switch that running it again
    // completes (module doc).
    if unborn_default {
        write_current_branch_whole(layout, &target)?;
    }
    mark_worktree_dirty(layout, &MarkedTarget::Switch(target.to_string()))?;
    // 0.63.0 Series 3e F9 (a): what a stopped run left of the files about to be written goes first.
    let removed_temporaries = remove_leftover_worktree_temporaries(
        root,
        writes
            .iter()
            .map(|entry| (entry.path.as_str(), entry.bytes.as_slice())),
        || {
            let old = (!from_files.is_empty()).then_some(&from_files);
            crate::worktree_baseline::paths_held_around(layout, &target_manifest, old)
        },
    );
    for entry in &writes {
        let relative = Path::new(entry.path.as_str());
        let parent = relative.parent().unwrap_or_else(|| Path::new(""));
        ensure_directory_required(root, parent)?;
        write_worktree_file_atomically(root, relative, &entry.bytes)?;
        set_regular_file_mode_required(root, relative, entry.mode)?;
    }
    for entry in &unchanged {
        let relative = Path::new(entry.path.as_str());
        let mode = stat_file_state_if_exists(root, relative)?
            .and_then(|stat| stat.mode)
            .map(|mode| mode & 0o7777);
        if mode != Some(entry.mode & 0o7777) {
            set_regular_file_mode_required(root, relative, entry.mode)?;
        }
    }
    for path in &deletes {
        remove_worktree_file_required(root, Path::new(path))?;
    }
    write_current_branch(layout, &target)?;
    // 0.56.0 step W2 (R1), amended step W2c: written inside the dirty-marker choreography -- the worktree now matches `target`'s sealed
    // tip, plus (for a self-switch whose active WAL was folded in above) that queue's own patch ids, in order. **Before the marker is
    // cleared** (0.64.0 Series 2d S2), as checkout and the producers do: written after it, a run killed between the two left the pointer
    // on the target, no marker and the record of the branch left, which nothing finished.
    // Every ordinary switch still records `wal_sequence: 0` and an empty fold, exactly as before
    // this round: `recorded_queued_ids` is empty for every case but the one just fixed.
    crate::worktree_baseline::record_worktree_baseline(
        layout,
        &target,
        target_baseline_block_id,
        recorded_wal_sequence,
        &recorded_queued_ids,
    )?;
    clear_worktree_dirty(layout)?;

    Ok(BranchSwitchReport {
        from: from.map(str::to_string),
        left_by_the_record,
        to: target,
        written_files: writes.len(),
        unchanged_files: unchanged.len(),
        deleted_files: deletes.len(),
        removed_temporaries,
        already_current: false,
        pointer_completed,
        worktree_record_restored: false,
        interrupted_marker_cleared: false,
        anchor_fallback,
    })
}

/// What the way out of an unresolvable current-branch pointer is (0.63.0 Series 3b E1). **One answer** for the switch (A writes the pointer exactly when this is
/// [`PointerWayOut::SwitchToDefault`]: its condition is this predicate, not a copy of it), for `doctor`, for `verify` and for the CLI's refusals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PointerWayOut {
    /// Nothing is published and no switch marker is pending, and the queue, if there is one, is `heads/main`'s own: `prikk branch switch heads/main` writes the
    /// pointer (the self-switch of the unborn default).
    SwitchToDefault,
    /// Nothing is published and no marker is pending, and the queue belongs to another ref (named): it is published by `seal --ref <owner>`, and the switch to
    /// it then works as it does anywhere something is published. Switching to it first refuses (a whole pointer refuses the same), so a broken pointer grants nothing here.
    SealThenSwitch(String),
    /// A switch marker that names its target is pending: the marker's own way out, which the pointer's refusal already carries.
    Marker,
    /// Anything is published (or the state could not be read): the general sentence. `branch switch heads/main` over an unresolvable pointer refuses there as it does
    /// over a whole one.
    General,
}

/// [`EXPLICIT_REF_STILL_WORKS`] where it is true, and nothing where it is not (0.63.0 release preparation G1): **only where something is published.** With nothing
/// published, most commands given `--ref` answer that the ref does not exist. A read that fails grants nothing.
pub(crate) fn explicit_ref_clause(layout: &RepositoryLayout) -> &'static str {
    if something_is_published(layout).unwrap_or(false) {
        EXPLICIT_REF_STILL_WORKS
    } else {
        ""
    }
}

/// The way out of an unresolvable pointer in this repository, read from the repository. An error in a read is `General`, never a grant.
pub(crate) fn pointer_way_out(layout: &RepositoryLayout) -> Result<PointerWayOut> {
    let main = crate::refs::UNBORN_DEFAULT_BRANCH;
    // A switch marker only: finishing an interrupted checkout writes no pointer, so under one the questions below decide.
    if matches!(
        crate::worktree_marker::interrupted_target(layout)?,
        Some(MarkedTarget::Switch(_))
    ) {
        return Ok(PointerWayOut::Marker);
    }
    if worktree_is_dirty(layout)? {
        return Ok(PointerWayOut::General);
    }
    // Nothing published: no ref pointer at all, and `heads/main` has no history (no `RefState`, an empty ref log).
    if something_is_published(layout)? {
        return Ok(PointerWayOut::General);
    }
    let replay = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME).replay()?;
    if replay.trailing_partial_bytes != 0 || replay.has_item_failure() {
        return Ok(PointerWayOut::General);
    }
    if replay.records.is_empty() {
        return Ok(PointerWayOut::SwitchToDefault);
    }
    Ok(match active_ref_ownership(layout, main) {
        Ok(ActiveRefOwnership::Owned) => PointerWayOut::SwitchToDefault,
        Ok(ActiveRefOwnership::OwnedByOther(owner)) => PointerWayOut::SealThenSwitch(owner),
        Err(_) => PointerWayOut::General,
    })
}

/// The sentence for a queue that must be repaired before any switch leads to a working `commit` (0.64.0): **only where nothing is published,** so that the general
/// sentence's *a branch that exists* names none. **It names the repair first, then the switch,** from the same verdict `doctor` and `commit` give the queue
/// ([`classify`]). What follows the repair depends on what it leaves: the switch to `heads/main` alone where no record stays, or `heads/main`'s own stay and its
/// worktree record still matches them; otherwise `seal --ref <owner>` and then the switch (the self-switch refuses a record left `Behind`). Where no command repairs
/// the queue ([`NO_COMMAND_REPAIRS_THE_QUEUE`]) it says so. `None` where nothing needs repairing, where something is published or a worktree marker is pending; an
/// error in a read is the caller's general sentence. **It changes words only:** what a switch grants stays [`pointer_way_out`]'s.
fn queue_repair_first(layout: &RepositoryLayout) -> Result<Option<String>> {
    if worktree_is_dirty(layout)? || something_is_published(layout)? {
        return Ok(None);
    }
    let main = crate::refs::UNBORN_DEFAULT_BRANCH;
    let replay = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME).replay()?;
    let metadata = read_active_ref_metadata_for(layout, DEFAULT_ACTIVE_NAME)?;
    let witness = read_witness(layout, DEFAULT_ACTIVE_NAME)?;
    let torn = replay.trailing_partial_bytes != 0;
    // `behind` is asked only where a repair removes records: the records it leaves are the sound ones `replay` holds, so the switch's own question can be asked
    // of them now. Restoring an owner removes nothing, and the question cannot be asked without one.
    let switch_to = |owner: &str, behind: bool| {
        if replay.records.is_empty() || (owner == main && !behind) {
            format!("then run `prikk branch switch {main}`")
        } else {
            format!(
                "then run `prikk seal --allow-no-audit --ref {owner}`, then `prikk branch switch {owner}`"
            )
        }
    };
    let leaves_behind = || queued_fold_is_ahead(layout, main, &replay);
    let owner = match &metadata {
        ActiveRefMetadata::Valid(owner) => owner.as_str(),
        _ => main,
    };
    let verdict = classify(layout, &replay, &metadata, &witness)?;
    // A damaged record with sound ones behind it is not a tail, and no repair verb takes it.
    if replay.has_item_failure() {
        return Ok(Some(NO_COMMAND_REPAIRS_THE_QUEUE.to_string()));
    }
    Ok(Some(match verdict {
        Verdict::AcknowledgedDamage { .. }
        | Verdict::AcknowledgedLoss { .. }
        | Verdict::UnknownWithDamagedWitness => format!(
            "the queue has lost or damaged a commit you were told had succeeded: run `prikk doctor --discard-damaged-commits` (`--plan-only` first shows what it removes), {}",
            switch_to(owner, owner == main && leaves_behind()?)
        ),
        Verdict::SubstitutedRecord { .. } => NO_COMMAND_REPAIRS_THE_QUEUE.to_string(),
        // Neither repair runs while the other's damage is there: `--repair-wal-tail` skips a queue with no owner, and the owner is not restored over a tail.
        Verdict::OwnershipMissing if torn => NO_COMMAND_REPAIRS_THE_QUEUE.to_string(),
        Verdict::OwnershipMissing => match &witness {
            WitnessState::Valid(record) => format!(
                "the queued commits have lost the record of their branch: run `prikk doctor --restore-queue-target --ref {0}` (`--plan-only` first shows what it does), {1}",
                record.ref_name,
                switch_to(&record.ref_name, false)
            ),
            _ => format!(
                "the queued commits have lost the record of their branch: run `prikk doctor --restore-queue-target --ref <ref> --not-current-branch`, naming the branch they belong to (`--plan-only` first shows what it does), then run `prikk branch switch {main}` where that branch is {main}, or else `prikk seal --allow-no-audit --ref <ref>` and `prikk branch switch <ref>`"
            ),
        },
        _ if torn => format!(
            "the queue ends in an unfinished record: run `prikk doctor --repair-wal-tail`, {}",
            switch_to(owner, owner == main && leaves_behind()?)
        ),
        Verdict::NoWitness { .. }
        | Verdict::Healthy { .. }
        | Verdict::Pending { .. }
        | Verdict::CrashTail { .. }
        | Verdict::WitnessDamaged => return Ok(None),
    }))
}

/// The refusal for a switch to a ref that is not published (0.63.0 Series 3b E1, Series 3c G2): **the sentence says what works, and this is the one place that decides it.**
/// `branch create` without `--from` starts at the current branch, so it needs one that resolves and is published, and it refuses a ref the active queue owns. Where a queue
/// is what stands in the way the sentence names `seal`; over an unresolvable pointer, the pointer's way out; with nothing published, no command; where only the current
/// branch is unpublished, `create` with `--from`; elsewhere `branch create`. `from` is the current branch as the caller read it, `None` where it could not.
fn missing_target_sentence(
    layout: &RepositoryLayout,
    target: &str,
    from: Option<&str>,
) -> Result<String> {
    let replay = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME).replay()?;
    let owner = if replay.records.is_empty() {
        None
    } else {
        match active_ref_ownership(layout, target) {
            Ok(ActiveRefOwnership::Owned) => Some(target.to_string()),
            Ok(ActiveRefOwnership::OwnedByOther(owner)) => Some(owner),
            Err(_) => None,
        }
    };
    let nothing_published = RefStore::new(layout.clone())
        .list_ref_pointers()?
        .is_empty();
    Ok(match owner {
        Some(owner) if owner == target => format!(
            "{target} has queued commits and no published history yet; run `prikk seal --allow-no-audit --ref {target}` to publish it, then `prikk branch switch {target}`"
        ),
        Some(owner) if nothing_published => format!(
            "{target} does not exist, and nothing is published to create it from; the queued commits belong to {owner}: run `prikk seal --allow-no-audit --ref {owner}`, then `prikk branch switch {owner}`"
        ),
        _ => match from {
            None => format!(
                "{target} does not exist, and the current branch cannot be resolved: {}",
                current_branch_way_out(layout, WayOutReader::CommandWithoutRef)
                    .unwrap_or_else(|| WAY_OUT_GENERAL.to_string())
            ),
            Some(_) if nothing_published => {
                format!("{target} does not exist, and nothing is published to create it from")
            }
            Some(current) if crate::is_unpublished_local_branch(layout, current)? => format!(
                "{target} does not exist, and the current branch {current} has no published history to create it from; run `prikk branch create {target} --from heads/<name>` first, naming a published branch"
            ),
            Some(_) => format!("{target} does not exist; run `prikk branch create {target}` first"),
        },
    })
}

/// A's condition (0.63.0 Series 3 D2.3, Series 3b): `branch switch <target>` over an unresolvable pointer (the caller passes `from = None`) may write the pointer
/// only for the unborn default, and only where [`pointer_way_out`] says that switch is the way out.
fn unborn_default_way_out_applies(layout: &RepositoryLayout, target: &str) -> Result<bool> {
    Ok(target == crate::refs::UNBORN_DEFAULT_BRANCH
        && pointer_way_out(layout)? == PointerWayOut::SwitchToDefault)
}

/// H2's condition, over an unresolvable pointer (the caller passes `from = None`): the switch marker names `target`, `target` is unpublished, and the
/// record reads behind it. Only the self-switch of an unpublished branch leaves that: it writes the pointer after its files, under its marker, and its record last.
fn stopped_at_the_pointer_by_a_self_switch(
    layout: &RepositoryLayout,
    target: &str,
) -> Result<bool> {
    if !matches!(
        crate::worktree_marker::interrupted_target(layout)?,
        Some(MarkedTarget::Switch(ref marked)) if marked == target
    ) || !crate::is_unpublished_local_branch(layout, target)?
    {
        return Ok(false);
    }
    let replay = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME).replay()?;
    Ok(matches!(
        crate::worktree_baseline::compare_worktree_baseline(layout, target, &replay)?,
        crate::worktree_baseline::WorktreeBaselineComparison::Behind { .. }
    ))
}

/// Whether `replay` holds queued commits of `target` that the worktree record is behind, as after `doctor --discard-damaged-commits` removed a later commit. **The one
/// predicate** of the self-switch's refusal and of the ways out that must name `seal` before that switch.
fn queued_fold_is_ahead(
    layout: &RepositoryLayout,
    target: &str,
    replay: &crate::wal::WalReplay,
) -> Result<bool> {
    Ok(!replay.records.is_empty()
        && matches!(
            crate::worktree_baseline::compare_worktree_baseline(layout, target, replay)?,
            crate::worktree_baseline::WorktreeBaselineComparison::Behind { .. }
        ))
}

/// Who reads the way out, which decides one clause of it: whether it goes on to say that `--ref` given explicitly still works
/// (0.63.0 release preparation F2 and G1). A command that takes no `--ref` must not offer one, and no reader is told so where nothing is published.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WayOutReader {
    /// `doctor` and `verify`: their report on the pointer.
    Report,
    /// The refusal of a command that takes `--ref`.
    CommandTakingRef,
    /// The refusal of a command that takes no `--ref`.
    CommandWithoutRef,
}

/// What the first step of [`current_branch_way_out`]'s sentence is, for the reason `doctor` records beside its repair (0.64.0 D2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WayOutFirstStep {
    /// A switch, a `seal`, or a pending marker's own way on.
    Switch,
    /// A repair of the queue.
    QueueRepair,
    /// A new repository: no command repairs the queue.
    NewRepository,
}

/// [`current_branch_way_out`]'s own choice, as a value. A read that fails is the general sentence there, and [`WayOutFirstStep::Switch`] here.
pub(crate) fn way_out_first_step(layout: &RepositoryLayout) -> WayOutFirstStep {
    if !matches!(pointer_way_out(layout), Ok(way) if way != PointerWayOut::Marker) {
        return WayOutFirstStep::Switch;
    }
    match queue_repair_first(layout) {
        Ok(Some(sentence)) if sentence == NO_COMMAND_REPAIRS_THE_QUEUE => {
            WayOutFirstStep::NewRepository
        }
        Ok(Some(_)) => WayOutFirstStep::QueueRepair,
        _ => WayOutFirstStep::Switch,
    }
}

/// The way out `doctor`, `verify` and the CLI's refusals name for an unresolvable current-branch pointer: one function, the predicate A uses, worded for its
/// [`WayOutReader`]. A pending switch marker keeps its own way out, in the marker's own words (the ones the pointer's refusal already carries). **`None` when the
/// repository's state cannot be read** (a damaged pointer index, say): a switch is no way out of that, so a caller names nothing here and leaves the damage's own
/// sentence, or `doctor`'s, to say what to do.
#[must_use]
pub fn current_branch_way_out(layout: &RepositoryLayout, reader: WayOutReader) -> Option<String> {
    let way = pointer_way_out(layout).ok()?;
    // A queue that needs a repair first says so, whatever a switch alone would be granted; a read that fails there is the general sentence.
    let repair = match &way {
        PointerWayOut::Marker => Ok(None),
        _ => queue_repair_first(layout),
    };
    let sentence = match (repair, &way) {
        (Ok(Some(sentence)), _) => sentence,
        (Err(_), _) => WAY_OUT_GENERAL.to_string(),
        // 0.64.0 S2 0b: words only (what a switch grants is `pointer_way_out`'s). Where the self-switch would refuse for the queued fold, `seal` comes first.
        (Ok(None), PointerWayOut::SwitchToDefault) => {
            let main = crate::refs::UNBORN_DEFAULT_BRANCH;
            match Wal::for_layout(layout, DEFAULT_ACTIVE_NAME)
                .replay()
                .and_then(|replay| queued_fold_is_ahead(layout, main, &replay))
            {
                Ok(true) => way_out_seal_then_switch(main),
                Ok(false) => WAY_OUT_SWITCH_TO_THE_DEFAULT.to_string(),
                Err(_) => WAY_OUT_GENERAL.to_string(),
            }
        }
        (Ok(None), PointerWayOut::SealThenSwitch(owner)) => way_out_seal_then_switch(owner),
        (Ok(None), PointerWayOut::Marker) => {
            match crate::worktree_marker::interrupted_sentence(layout) {
                Ok(Some(sentence)) => return Some(sentence),
                _ => WAY_OUT_GENERAL.to_string(),
            }
        }
        (Ok(None), PointerWayOut::General) => WAY_OUT_GENERAL.to_string(),
    };
    let offers_ref = match reader {
        WayOutReader::Report | WayOutReader::CommandTakingRef => true,
        WayOutReader::CommandWithoutRef => false,
    };
    Some(if offers_ref {
        format!("{sentence}{}", explicit_ref_clause(layout))
    } else {
        sentence
    })
}

/// `refusal` about an unresolvable current-branch pointer with [`current_branch_way_out`], once (0.63.0 Series 3c G3): where there is a way out to say, it **takes the
/// place of** the refusal's pointer to `prikk doctor`; where there is none, or the refusal already carries it, the refusal is unchanged.
#[must_use]
pub fn with_current_branch_way_out(
    layout: &RepositoryLayout,
    refusal: &str,
    reader: WayOutReader,
) -> String {
    match current_branch_way_out(layout, reader) {
        Some(way) if !refusal.contains(&way) => format!("{}; {way}", without_ask_doctor(refusal)),
        _ => refusal.to_string(),
    }
}

/// `refusal` without its pointer to `prikk doctor`, in either form it takes: for a caller that says the way out itself, and for `doctor`
/// (0.63.0 Series 3d H3: its own message does not send the reader to itself; the recommendation follows).
pub(crate) fn without_ask_doctor(refusal: &str) -> String {
    let doctor = crate::worktree_marker::ASK_DOCTOR;
    refusal
        .replace(&format!("; {doctor}"), "")
        .replace(&format!(" ({doctor})"), "")
}

pub(crate) const WAY_OUT_SWITCH_TO_THE_DEFAULT: &str = "run `prikk branch switch heads/main`";
pub(crate) const WAY_OUT_GENERAL: &str = "run `prikk branch switch heads/<name>` to a branch that exists and is open; where none is, `prikk branch create heads/<new> --from heads/<name>` makes one to switch to";
/// What [`current_branch_way_out`] adds for a reader that can give `--ref` ([`WayOutReader`]), where something is published ([`explicit_ref_clause`]).
pub(crate) const EXPLICIT_REF_STILL_WORKS: &str =
    "; `--ref` given explicitly still works meanwhile";

/// The sentence for a queue that belongs to another ref with nothing published: `seal` publishes it (the flag is the one `branch switch`'s own refusal names), and the
/// switch to it then works.
pub(crate) fn way_out_seal_then_switch(owner: &str) -> String {
    format!(
        "the queued commits belong to {owner}, which is not published yet: run `prikk seal --allow-no-audit --ref {owner}`, then `prikk branch switch {owner}`"
    )
}

/// `from`: the current branch as the caller read it, `None` where it could not, which changes what works for a target that is not there.
fn require_open_branch(layout: &RepositoryLayout, target: &str, from: Option<&str>) -> Result<()> {
    let Some(ref_state_id) = RefStore::new(layout.clone()).read_current_ref_state_id(target)?
    else {
        return Err(PrikkError::Precondition(missing_target_sentence(
            layout, target, from,
        )?));
    };
    let object_store = ObjectReadSnapshot::open(layout)?;
    let envelope = object_store
        .read_typed(ref_state_id, ObjectType::RefState)?
        .ok_or_else(|| crate::refs::missing_ref_state(Some(target), ref_state_id))?;
    let state =
        RefStatePayload::decode_canonical(&envelope.canonical_payload, envelope.schema_version)?;
    if state.closed {
        return Err(PrikkError::Precondition(format!(
            "{target} is closed; switch to an open branch (`prikk branch list` shows them)"
        )));
    }
    Ok(())
}

/// Refusal 3. While the worktree-dirty marker is set, a path already holding the target's bytes, or
/// already absent where the target has no file, is where an interrupted switch left it -- accepted,
/// so running the switch again completes it.
///
/// **0.63.0 Series 3d H1: the same for `branch switch <the current branch>` over a stale record, with no marker.** A switch of
/// 0.63.0 or earlier wrote in this order: marker, files, deletions, pointer, marker cleared, record. Stopped before the record, it
/// left the pointer on the target, no marker, the target's files and the record of the branch left, and a repository may still be in
/// that state (since 0.64.0 Series 2d S2 the record is written before the marker is cleared); running it again is a self-switch
/// whose record is behind. Accepting those two states loses nothing the user wrote: such a path ends where the target puts it.
/// A switch between two branches is not accepted here, whatever its record says.
///
/// 0.56.0 step W2 (R2), generalized step W2f: whenever a record exists and is stale against `from`'s
/// live tip, the comparison baseline is the *recorded* state, not the live one -- otherwise this read
/// against `from`'s live tip would see every file the ref gained since as "missing" and refuse,
/// exactly §2.7's deadlock. **Used whenever `compare_worktree_baseline` reads `Behind` at all,
/// regardless of which ref `recorded.ref_name` names** -- see
/// [`crate::worktree_materialize::baseline_files_against_record_or_live`]'s own doc for why a
/// `recorded.ref_name == from` gate made this unreachable for the one case it most needed to cover (a
/// worktree stuck after `commit --ref <other>`). Unaffected (today's live comparison) only under
/// `NoRecord`/`Current`.
///
/// 0.56.0 step W3b: the dirty-entry classification itself is
/// [`crate::worktree_materialize::dirty_worktree_entries`], and the refusal is
/// [`crate::worktree_materialize::not_clean_refusal`], both shared with the W3b producers' own clean
/// check, which has no resumption case of its own.
fn require_clean(
    layout: &RepositoryLayout,
    from: &str,
    target: &str,
    target_files: &BTreeMap<&str, &ReplayManifestEntry>,
    active_replay: &crate::wal::WalReplay,
    leaving_closed: bool,
    unwritten: bool,
) -> Result<()> {
    let comparison = if unwritten {
        crate::worktree_baseline::WorktreeBaselineComparison::NoRecord
    } else {
        crate::worktree_baseline::compare_worktree_baseline(layout, from, active_replay)?
    };
    let (report, behind) = match &comparison {
        crate::worktree_baseline::WorktreeBaselineComparison::Behind { recorded, .. } => (
            crate::worktree_status::worktree_status_against_recorded_baseline(
                layout,
                from,
                recorded,
                active_replay,
            )?,
            true,
        ),
        _ => (worktree_status(layout, from)?, false),
    };
    let finishing_a_self_switch = from == target && behind;
    let resuming = worktree_is_dirty(layout)? || finishing_a_self_switch;
    let resumed = |change: &WorktreeChange| {
        let target_entry = target_files.get(change.path.as_str());
        resuming
            && match change.kind {
                WorktreeChangeKind::Modified => target_entry.is_some_and(|entry| {
                    std::fs::read(layout.root().join(&change.path))
                        .is_ok_and(|bytes| bytes == entry.bytes)
                }),
                WorktreeChangeKind::Missing => target_entry.is_none(),
                WorktreeChangeKind::Untracked | WorktreeChangeKind::UnsupportedPath => false,
            }
    };
    let dirty = crate::worktree_materialize::dirty_worktree_entries(&report, resumed);
    if dirty.is_empty() {
        return Ok(());
    }
    // 0.64.0 Series 2c F3: nothing is committed onto a closed branch without `--ref`, so "commit it" is not offered; the ways that work
    // are said. Under a marker the shared refusal's own words apply.
    if leaving_closed && !worktree_is_dirty(layout)? {
        let at =
            match &comparison {
                crate::worktree_baseline::WorktreeBaselineComparison::Behind {
                    recorded, ..
                } if recorded.wal_sequence == 0 => recorded.baseline.map(|block| block.to_string()),
                _ => None,
            }
            .unwrap_or_else(|| from.to_string());
        let declaration = if report.declarations.is_empty() {
            ""
        } else {
            "; `prikk mv <new> <old>` takes back a rename declaration"
        };
        return Err(PrikkError::Precondition(format!(
            "the worktree is not clean against {from}, which is closed: {}; keep a copy of your changes, restore those files, switch, then \
             put your changes back: `prikk cat --path <path> --ref {at} --output <path> --force` restores one{declaration} (nothing was \
             written)",
            dirty.join(", ")
        )));
    }
    // 0.64.0 Series 2g: over an unborn record `commit` refuses until a switch of `from` writes it, so "commit it" is not offered alone.
    // Under a marker the shared refusal's own words apply.
    if unwritten && !worktree_is_dirty(layout)? {
        let declared = if report.declarations.is_empty() {
            ""
        } else {
            "take back each declared rename with `prikk mv <new> <old>`, then "
        };
        return Err(PrikkError::Precondition(format!(
            "the worktree is not clean against {from}: {}; its record says nothing was written here, so `commit` cannot record these \
             yet: {declared}move aside the files you changed, run `prikk branch switch {from}` (it writes the record, and a file you deleted comes \
             back), redo your changes and commit; or give the changes up: restore the files and switch (`prikk worktree-status` lists \
             them) (nothing was written)",
            dirty.join(", ")
        )));
    }
    Err(crate::worktree_materialize::not_clean_refusal(
        layout,
        &crate::worktree_materialize::NotClean {
            branch: from,
            comparison: &comparison,
            report: &report,
            resumed: &resumed,
            finishing_the_switch_to_it: from == target,
            before: "switching",
        },
        &dirty,
        active_replay,
    ))
}

fn matches_blob(bytes: &[u8], blob: ObjectId, kind: NodeKind) -> bool {
    ensure_blob_matches_node_kind(bytes, blob, kind).is_ok()
}

/// The one writer of the pointer besides `init`: `heads/<name>\n`, in place (RFC 168 §3.3: truncate, then append), after every
/// worktree write has completed. The switch marker covers the write: a torn pointer is refused, and the refusal names the switch.
fn write_current_branch(layout: &RepositoryLayout, branch: &str) -> Result<()> {
    let relative = layout.repository_relative(&layout.current_branch_path())?;
    rewrite_in_place_or_create_required(
        layout.repository_mutation_root(),
        &relative,
        format!("{branch}\n").as_bytes(),
    )
}

/// The pointer written whole, for a switch that has no marker to cover an in-place write (0.63.0 Series 3 D2.3): a temporary file
/// and a rename, so a kill leaves the old bytes or all of the new.
fn write_current_branch_whole(layout: &RepositoryLayout, branch: &str) -> Result<()> {
    let relative = layout.repository_relative(&layout.current_branch_path())?;
    crate::foundation::fsutil::write_file_atomically(
        layout.repository_mutation_root(),
        &relative,
        format!("{branch}\n").as_bytes(),
    )
}

/// What `branch switch <the current branch>` can do about a worktree record that is absent or ignored
/// (0.57.0 step 1c).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WorktreeRecordRestore {
    /// The worktree is clean against the branch, so "last written from this tip" is true: the switch
    /// writes this identity (the branch's live one) and changes no file.
    Restorable(crate::worktree_baseline::WorktreeBaselineIdentity),
    /// The worktree differs from the branch (a modified, missing or unsupported path, or a live rename
    /// declaration): the switch writes nothing, and `commit`'s own refusals cover the guard's state.
    NotClean,
}

/// Whether [`plan_worktree_record_restore`] may refresh the rebuildable baseline cache while it derives the status.
#[derive(Clone, Copy)]
pub(crate) enum PlanCache {
    /// The switch itself, which writes.
    Refresh,
    /// `doctor`'s question, which must write nothing.
    Never,
}

/// The one predicate behind both the restoring switch and `doctor`'s notice, so the notice appears
/// exactly when the command it names would restore the record: the caller has found the record absent
/// or ignored; this scans the worktree (the same report and the same dirty classification the switch's
/// own refusal 3 uses) and answers whether the live identity may be written.
///
/// **The caller names whether the plan may refresh the rebuildable baseline cache** ([`PlanCache`], 0.57.0 prep P3c): the
/// switch, a writer, lets it; `doctor`'s read-only question does not, because a plain `doctor` must write nothing.
pub(crate) fn plan_worktree_record_restore(
    layout: &RepositoryLayout,
    branch: &str,
    active_replay: &crate::wal::WalReplay,
    cache: PlanCache,
) -> Result<WorktreeRecordRestore> {
    if worktree_is_dirty(layout)? {
        return Ok(WorktreeRecordRestore::NotClean);
    }
    let report = match cache {
        PlanCache::Refresh => crate::worktree_status::worktree_status_over_sound_replay(
            layout,
            branch,
            active_replay,
        )?,
        PlanCache::Never => {
            crate::worktree_status::worktree_status_over_sound_replay_without_cache_write(
                layout,
                branch,
                active_replay,
            )?
        }
    };
    if !crate::worktree_materialize::dirty_worktree_entries(&report, |_| false).is_empty() {
        return Ok(WorktreeRecordRestore::NotClean);
    }
    Ok(WorktreeRecordRestore::Restorable(
        crate::worktree_baseline::live_baseline_identity(layout, branch, active_replay)?,
    ))
}

/// `doctor`'s question (0.63.0 Series 3d H1): does the worktree already hold the current branch's files where its record describes
/// another state, as a switch stopped before its record leaves it, or as the unborn record `init` wrote over history through 0.63.0
/// reads? Then what the record says, for the notice. `None` while a marker is set or the queue is not empty (each has its own notice
/// or refusal).
pub(crate) fn record_left_behind_the_files(
    layout: &RepositoryLayout,
    branch: &str,
) -> Result<Option<crate::worktree_baseline::WorktreeBaselineIdentity>> {
    if worktree_is_dirty(layout)? {
        return Ok(None);
    }
    let replay = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME).replay()?;
    if replay.trailing_partial_bytes != 0 || replay.has_item_failure() || !replay.records.is_empty()
    {
        return Ok(None);
    }
    let crate::worktree_baseline::WorktreeBaselineComparison::Behind { recorded, .. } =
        crate::worktree_baseline::compare_worktree_baseline(layout, branch, &replay)?
    else {
        return Ok(None);
    };
    let over = crate::worktree_baseline::branch_over_record(layout, branch, &recorded, &replay)?;
    Ok(over.whole().then_some(recorded))
}

/// `doctor`'s question: is the current branch's worktree record absent or ignored **and** would
/// `prikk branch switch <it>` restore it? `Ok(false)` for a present record, for a worktree that is not
/// clean (no notice: a warning with nothing to type is noise), and for a WAL that is not sound (that is
/// reported elsewhere).
pub(crate) fn worktree_record_restorable_by_switch(
    layout: &RepositoryLayout,
    branch: &str,
) -> Result<bool> {
    let replay = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME).replay()?;
    if replay.trailing_partial_bytes != 0 || replay.has_item_failure() {
        return Ok(false);
    }
    if !matches!(
        crate::worktree_baseline::compare_worktree_baseline(layout, branch, &replay)?,
        crate::worktree_baseline::WorktreeBaselineComparison::NoRecord
    ) {
        return Ok(false);
    }
    Ok(matches!(
        plan_worktree_record_restore(layout, branch, &replay, PlanCache::Never)?,
        WorktreeRecordRestore::Restorable(_)
    ))
}

// Repository mutation is implemented on Linux, macOS and Windows (`platform-support.md`); tests that
// need a Linux-only, Unix-only or directory-sync mechanism carry their own narrower gate.
#[cfg(test)]
mod tests;

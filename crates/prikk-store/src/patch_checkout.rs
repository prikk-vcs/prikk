//! Conservative patch-replay worktree materialization.
//!
//! PR-022 extends patch materialization with an explicit, opt-in deletion path. Deletion remains
//! narrowly scoped: only files removed by replayed `DeleteFile` operations are eligible, and the
//! current worktree bytes must still match the delete precondition bytes before removal.

use std::collections::BTreeSet;
use std::path::Path;

use prikk_error::{PrikkError, Result};

use crate::DEFAULT_ACTIVE_NAME;
use crate::file_mode::{mode_differs, observed_file_mode};
use crate::foundation::fsutil::{
    EntryKind, inspect_entry, read_file_required, remove_worktree_file_required,
};
use crate::foundation::layout::RepositoryLayout;
use crate::lock::ActiveLock;
use crate::patch_replay::{PatchReplayDeletedFile, SnapshotAnchorFallback};
use crate::path::join_repo_path_to_root;
use crate::worktree::{
    materialize_replay_manifest_entries, refuse_manifest_conflicts, refuse_to_leave_recorded_files,
};
use crate::worktree_marker::{
    MarkedTarget, clear_worktree_dirty, mark_worktree_dirty,
    refuse_a_run_that_would_not_finish_the_marker,
};

/// Result of an opt-in patch replay materialization.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PatchMaterializationReport {
    /// Human-readable ref name.
    pub ref_name: String,
    /// Number of blocks replayed from oldest to newest.
    pub block_count: usize,
    /// Number of patch objects replayed.
    pub patch_count: usize,
    /// Number of supported operations applied.
    pub applied_operation_count: usize,
    /// Number of files in the final replay manifest.
    pub planned_files: usize,
    /// Number of files written by this invocation.
    pub written_files: usize,
    /// Number of files already present with identical bytes.
    pub unchanged_files: usize,
    /// Temporaries a stopped run left beside the files written, removed by this one (their bytes were a prefix of what it wrote).
    pub removed_temporaries: usize,
    /// Number of explicit patch-deleted files removed by this invocation.
    pub deleted_files: usize,
    /// Number of explicit patch-deleted files that were already absent.
    pub already_absent_deleted_files: usize,
    /// Number of explicit patch deletions refused by preflight checks.
    pub deletion_conflicts: usize,
    /// Total content bytes represented by the replayed manifest.
    pub total_content_bytes: u64,
    /// Repository-relative paths in materialization order.
    pub paths: Vec<String>,
}

/// Read-only plan for explicit patch checkout deletions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchDeletionPlan {
    /// Human-readable ref name.
    pub ref_name: String,
    /// Number of files explicitly deleted by the replayed patch chain.
    pub planned_deletions: usize,
    /// Number of deletion candidates that can be removed safely.
    pub deletable_files: usize,
    /// Number of deletion candidates that are already absent.
    pub already_absent_files: usize,
    /// Refused deletion candidates.
    pub conflicts: Vec<PatchDeletionConflict>,
    /// Deletable repository-relative paths.
    pub deletable_paths: Vec<String>,
}

impl PatchDeletionPlan {
    /// Return true when all explicit deletions are either safe or already complete.
    #[must_use]
    pub fn is_safe_to_apply(&self) -> bool {
        self.conflicts.is_empty()
    }
}

/// A deletion candidate that cannot be safely removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchDeletionConflict {
    /// Repository-relative path.
    pub path: String,
    /// Human-readable reason for refusing deletion.
    pub reason: String,
}

/// Materialize the supported patch replay result into the repository worktree.
///
/// This is deliberately conservative:
///
/// - it supports only the `CreateFile`, `DeleteFile`, and `ReplaceBinary` subset already handled by
///   patch replay planning;
/// - it refuses conflicting existing files via the shared safe materializer;
/// - it does not remove files absent from the replay result;
/// - it remains separate from full patch algebra and conflict handling.
pub fn materialize_patch_checkout(
    layout: &RepositoryLayout,
    ref_name: &str,
) -> Result<PatchMaterializationReport> {
    Ok(materialize_patch_checkout_reporting_anchor(layout, ref_name)?.0)
}

/// [`materialize_patch_checkout`], plus the replay-verified snapshot it could not anchor at, if any
/// (RFC 136 increment 2b). The worktree written is the same either way.
pub fn materialize_patch_checkout_reporting_anchor(
    layout: &RepositoryLayout,
    ref_name: &str,
) -> Result<(PatchMaterializationReport, Option<SnapshotAnchorFallback>)> {
    crate::point::refuse_block_point_for_worktree_write(ref_name, "checkout --patch-materialize")?;
    layout.require_current_format()?;
    let lock = ActiveLock::acquire_for_write(layout, DEFAULT_ACTIVE_NAME)?;
    materialize_patch_checkout_inner(layout, &lock, ref_name, false, None)
}

/// [`materialize_patch_checkout_reporting_anchor`] under the active lock the caller already holds (0.64.0 Series 2c G0): a caller that
/// resolves the ref from the current-branch pointer takes the lock first, so what it resolved is still current when this writes.
/// `current_branch` is the current branch it read under that lock, or `None`: what is read as left where the worktree has no record
/// (0.64.0 Series 2f U1(a)).
///
/// # Errors
///
/// As [`materialize_patch_checkout_reporting_anchor`].
pub fn materialize_patch_checkout_under_lock_reporting_anchor(
    layout: &RepositoryLayout,
    lock: &ActiveLock,
    ref_name: &str,
    current_branch: Option<&str>,
) -> Result<(PatchMaterializationReport, Option<SnapshotAnchorFallback>)> {
    crate::point::refuse_block_point_for_worktree_write(ref_name, "checkout --patch-materialize")?;
    layout.require_current_format()?;
    materialize_patch_checkout_inner(layout, lock, ref_name, false, current_branch)
}

/// Materialize the supported patch replay result and remove explicit patch-deleted files.
///
/// This opt-in path removes only files for which the replayed patch chain contains a `DeleteFile`
/// operation and the current worktree bytes still match the operation's `old_blob_id` bytes. It
/// never removes arbitrary untracked files.
pub fn materialize_patch_checkout_with_deletions(
    layout: &RepositoryLayout,
    ref_name: &str,
) -> Result<PatchMaterializationReport> {
    Ok(materialize_patch_checkout_with_deletions_reporting_anchor(layout, ref_name)?.0)
}

/// [`materialize_patch_checkout_with_deletions`], plus the replay-verified snapshot it could not
/// anchor at, if any (RFC 136 increment 2b).
pub fn materialize_patch_checkout_with_deletions_reporting_anchor(
    layout: &RepositoryLayout,
    ref_name: &str,
) -> Result<(PatchMaterializationReport, Option<SnapshotAnchorFallback>)> {
    crate::point::refuse_block_point_for_worktree_write(
        ref_name,
        "checkout --patch-materialize-delete",
    )?;
    layout.require_current_format()?;
    let lock = ActiveLock::acquire_for_write(layout, DEFAULT_ACTIVE_NAME)?;
    materialize_patch_checkout_inner(layout, &lock, ref_name, true, None)
}

/// [`materialize_patch_checkout_with_deletions_reporting_anchor`] under the active lock the caller already holds, as
/// [`materialize_patch_checkout_under_lock_reporting_anchor`] is.
///
/// # Errors
///
/// As [`materialize_patch_checkout_with_deletions_reporting_anchor`].
pub fn materialize_patch_checkout_with_deletions_under_lock_reporting_anchor(
    layout: &RepositoryLayout,
    lock: &ActiveLock,
    ref_name: &str,
    current_branch: Option<&str>,
) -> Result<(PatchMaterializationReport, Option<SnapshotAnchorFallback>)> {
    crate::point::refuse_block_point_for_worktree_write(
        ref_name,
        "checkout --patch-materialize-delete",
    )?;
    layout.require_current_format()?;
    materialize_patch_checkout_inner(layout, lock, ref_name, true, current_branch)
}

/// [`plan_patch_checkout_deletions_reporting_anchor`] at a resolved [`crate::point::Point`] -- a ref, or a bare block id
/// (RFC 153 §7.1). It writes nothing.
///
/// # Errors
///
/// The replay, or reading the worktree, fails.
pub fn plan_patch_checkout_deletions_at_point_reporting_anchor(
    layout: &RepositoryLayout,
    point: &crate::point::Point,
) -> Result<(PatchDeletionPlan, Option<SnapshotAnchorFallback>)> {
    let (snapshot, fallback) =
        crate::patch_replay::replay_point_for_read_only_report(layout, point)?;
    Ok((deletion_plan_from(layout, &snapshot)?, fallback))
}

/// Prepare a read-only deletion plan for explicit patch-deleted files.
pub fn plan_patch_checkout_deletions(
    layout: &RepositoryLayout,
    ref_name: &str,
) -> Result<PatchDeletionPlan> {
    Ok(plan_patch_checkout_deletions_reporting_anchor(layout, ref_name)?.0)
}

/// [`plan_patch_checkout_deletions`], plus the snapshot this read-only report could not anchor at, if
/// any (RFC 136 §10.3b.4). It writes nothing; `--patch-materialize-delete` still replays from genesis.
pub fn plan_patch_checkout_deletions_reporting_anchor(
    layout: &RepositoryLayout,
    ref_name: &str,
) -> Result<(
    PatchDeletionPlan,
    Option<crate::patch_replay::SnapshotAnchorFallback>,
)> {
    let (snapshot, fallback) = crate::patch_replay::replay_for_read_only_report(layout, ref_name)?;
    Ok((deletion_plan_from(layout, &snapshot)?, fallback))
}

fn deletion_plan_from(
    layout: &RepositoryLayout,
    snapshot: &crate::patch_replay::PatchReplaySnapshot,
) -> Result<PatchDeletionPlan> {
    let analysis = analyze_deletions(layout, &snapshot.deleted_files)?;
    Ok(PatchDeletionPlan {
        ref_name: snapshot.ref_name.clone(),
        planned_deletions: snapshot.deleted_files.len(),
        deletable_files: analysis.deletable.len(),
        already_absent_files: analysis.already_absent,
        conflicts: analysis.conflicts,
        deletable_paths: analysis
            .deletable
            .iter()
            .map(|entry| entry.path.path.as_str().to_string())
            .collect(),
    })
}

/// `_lock`: one lock for every worktree writer (0.64.0 Series 2b E1), held by the caller from before the first read this run acts on to
/// after the record. Without it a `commit` running beside this recorded the files written here as the user's, onto the current branch.
fn materialize_patch_checkout_inner(
    layout: &RepositoryLayout,
    _lock: &ActiveLock,
    ref_name: &str,
    delete_removed: bool,
    current_branch: Option<&str>,
) -> Result<(PatchMaterializationReport, Option<SnapshotAnchorFallback>)> {
    // 0.63.0 Series 3f: a stopped run this one does not finish is finished first.
    refuse_a_run_that_would_not_finish_the_marker(layout, ref_name, delete_removed)?;
    // RFC 136 increment 2b: a worktree write may start only at a replay-verified snapshot.
    let (snapshot, fallback) =
        crate::patch_replay::replay_for_verified_worktree_write(layout, ref_name)?;
    let deletion_analysis = analyze_deletions(layout, &snapshot.deleted_files)?;
    if delete_removed && !deletion_analysis.conflicts.is_empty() {
        // Checkout-refusal round §2.3: the user's own files, so `Precondition`, naming each one.
        return Err(PrikkError::Precondition(format!(
            "refusing checkout deletion because {} candidate(s) are unsafe: {}; nothing was written",
            deletion_analysis.conflicts.len(),
            deletion_analysis
                .conflicts
                .iter()
                .map(|conflict| format!("{} ({})", conflict.path, conflict.reason))
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    // 0.64.0 Series 2c G1: and so does a file this run would leave that the target does not have.
    let deletable: BTreeSet<&str> = deletion_analysis
        .deletable
        .iter()
        .map(|entry| entry.path.path.as_str())
        .collect();
    let no_removals = BTreeSet::new();
    refuse_to_leave_recorded_files(
        layout,
        &snapshot.ref_name,
        snapshot.target_block_id,
        &snapshot.manifest,
        if delete_removed {
            &deletable
        } else {
            &no_removals
        },
        (!delete_removed && deletion_analysis.conflicts.is_empty()).then_some(&deletable),
        current_branch,
    )?;
    // Checkout-refusal round §2.1: every write conflict refuses before the dirty marker below, so a
    // refused checkout writes nothing.
    refuse_manifest_conflicts(layout, &snapshot.manifest, current_branch)?;

    // RFC 102 Stage 1: brackets the write phase *and* the deletion phase in one dirty/clean cycle,
    // deliberately, not just the writes. `apply_deletions`' own targets are precondition-verified
    // against sealed history (`analyze_deletions`), not inferred from absence, so an interrupted
    // deletion is not itself a T12-class false-signed-deletion risk -- but a worktree left partway
    // through either phase does not match either the pre- or post-checkout baseline, and bracketing
    // both under one marker cycle is simpler to reason about than two different granularities with
    // two different soundness arguments.
    let marked = if delete_removed {
        MarkedTarget::CheckoutDelete(ref_name.to_string())
    } else {
        MarkedTarget::Checkout(ref_name.to_string())
    };
    mark_worktree_dirty(layout, &marked)?;
    let write_report = materialize_replay_manifest_entries(layout, &snapshot.manifest)?;
    let deleted_files = if delete_removed {
        apply_deletions(
            layout,
            &deletion_analysis.deletable,
            &deletion_analysis.already_absent_paths,
        )?
    } else {
        0
    };
    // **The record, then the marker's clear** (0.63.0 Series 3e F10; the order is `worktree_marker`'s rule for every writer but the switch). A kill between
    // the two leaves the marker set: `commit` refuses and names the checkout, and running it again finishes. The other order left this ref's files under the
    // record of the branch left, with no marker, and the next `commit` recorded them as the user's.
    // 0.56.0 step W2 (R1): this materializes the sealed tip only -- the active WAL, if any, is never
    // folded into a `checkout --patch-materialize` write (confirmed: nothing in this file reads
    // `Wal`/`WalReplay`) -- so `wal_sequence` is always `0` here, truthfully, and (step W2c) the
    // queued-fold identity is the empty one: nothing is folded in.
    crate::worktree_baseline::record_worktree_baseline(
        layout,
        &snapshot.ref_name,
        Some(snapshot.target_block_id),
        0,
        &[],
    )?;
    clear_worktree_dirty(layout)?;
    let paths = snapshot
        .manifest
        .files
        .iter()
        .map(|entry| entry.path.as_str().to_string())
        .collect();
    Ok((
        PatchMaterializationReport {
            ref_name: snapshot.ref_name,
            block_count: snapshot.block_count,
            patch_count: snapshot.patch_count,
            applied_operation_count: snapshot.applied_operation_count,
            planned_files: snapshot.manifest.files.len(),
            written_files: write_report.written_files,
            unchanged_files: write_report.unchanged_files,
            removed_temporaries: write_report.removed_temporaries,
            deleted_files,
            already_absent_deleted_files: deletion_analysis.already_absent,
            deletion_conflicts: deletion_analysis.conflicts.len(),
            total_content_bytes: snapshot.manifest.total_content_bytes(),
            paths,
        },
        fallback,
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DeletionAnalysis {
    deletable: Vec<DeletableFile>,
    already_absent: usize,
    already_absent_paths: Vec<crate::path::RepoPath>,
    conflicts: Vec<PatchDeletionConflict>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DeletableFile {
    path: PatchReplayDeletedFile,
    target: std::path::PathBuf,
}

fn analyze_deletions(
    layout: &RepositoryLayout,
    deleted: &[PatchReplayDeletedFile],
) -> Result<DeletionAnalysis> {
    let mut deletable = Vec::new();
    let mut already_absent = 0_usize;
    let mut already_absent_paths = Vec::new();
    let mut conflicts = Vec::new();
    for deleted_file in deleted {
        let target = join_repo_path_to_root(&deleted_file.path, layout.root());
        let relative = Path::new(deleted_file.path.as_str());
        match inspect_entry(layout.worktree_mutation_root(), relative)? {
            None => {
                already_absent += 1;
                already_absent_paths.push(deleted_file.path.clone());
                continue;
            }
            Some(EntryKind::Regular) => {}
            Some(EntryKind::Symlink) => {
                conflicts.push(PatchDeletionConflict {
                    path: deleted_file.path.as_str().to_string(),
                    reason: "target is a symlink".to_string(),
                });
                continue;
            }
            Some(EntryKind::Directory | EntryKind::Other) => {
                conflicts.push(PatchDeletionConflict {
                    path: deleted_file.path.as_str().to_string(),
                    reason: "target is not a regular file".to_string(),
                });
                continue;
            }
        }
        let current = read_file_required(layout.worktree_mutation_root(), relative)?;
        // The bytes the delete precondition names, compared by content id: the same answer as
        // comparing bytes, because replay checked that id against the deleted bytes (RFC 136 2a).
        if !crate::blob_access::bytes_match_blob_id(
            &current,
            deleted_file.old_blob_id,
            deleted_file.old_node_kind,
        )? {
            conflicts.push(PatchDeletionConflict {
                path: deleted_file.path.as_str().to_string(),
                reason: format!(
                    "current file bytes do not match delete precondition blob {}",
                    deleted_file.old_blob_id
                ),
            });
            continue;
        }
        // 0.64.0 Series 2h: and the mode it names, or the deletion takes an uncommitted permission change with it.
        let observed = observed_file_mode(layout.worktree_mutation_root(), relative)?;
        if mode_differs(observed, deleted_file.old_mode) {
            conflicts.push(PatchDeletionConflict {
                path: deleted_file.path.as_str().to_string(),
                reason: format!(
                    "current file mode does not match delete precondition mode {:o}",
                    deleted_file.old_mode
                ),
            });
            continue;
        }
        deletable.push(DeletableFile {
            path: deleted_file.clone(),
            target,
        });
    }
    Ok(DeletionAnalysis {
        deletable,
        already_absent,
        already_absent_paths,
        conflicts,
    })
}

fn apply_deletions(
    layout: &RepositoryLayout,
    deletable: &[DeletableFile],
    already_absent: &[crate::path::RepoPath],
) -> Result<usize> {
    let mut removed = 0_usize;
    for item in deletable {
        remove_worktree_file_required(
            layout.worktree_mutation_root(),
            Path::new(item.path.path.as_str()),
        )?;
        removed += 1;
    }
    for path in already_absent {
        remove_worktree_file_required(layout.worktree_mutation_root(), Path::new(path.as_str()))?;
    }
    Ok(removed)
}

// Repository mutation is implemented on Linux, macOS and Windows (`platform-support.md`); tests that
// need a Linux-only, Unix-only or directory-sync mechanism carry their own narrower gate.
#[cfg(test)]
mod tests;

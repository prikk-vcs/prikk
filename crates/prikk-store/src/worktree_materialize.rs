//! Shared worktree-materialization helpers for a producer that moves the **current branch** (0.56.0
//! step W3b, `.git-exclude/reviewed/0.56.0-step-3w3-review-v1.md`'s own ruling for R3).
//!
//! **The ordering the ruling gives, so this module's own split matches it exactly** (0.56.0 step
//! W3c-1, `.git-exclude/reviewed/0.56.0-step-3w3b-review-v1.md`'s own correction to W3b: the clean
//! check and the capture must run *before any object write*, since neither one reads anything about
//! the producer's own new state, and the marker must not be set until immediately before the
//! publish, so a refusal between the two leaves nothing written at all):
//! 1. Judge the worktree clean against the record, under the producer's existing lock, before any
//!    write at all -- not merely before the publish ([`require_worktree_clean_for_current_branch`]).
//! 2. Capture the files the current branch's own live tip is about to stop being (judged against the
//!    record exactly like [`crate::branch_switch`]'s own resync, since after step 3 that tip is no
//!    longer reachable as "the ref's live state" at all). Steps 1 and 2 are combined in
//!    [`require_worktree_clean_and_capture`], called once, after every one of the producer's own
//!    read-only refusals (its R4 check, any RFC 164 Rule D tail/damage check, and so on -- each of
//!    those must still refuse before this call ever runs, since it derives and caches lifecycle
//!    state as a side effect, which a refusal must not leave behind either), but before it builds
//!    or writes anything of its own. Separately, immediately before the producer's own publish
//!    (step 3 below) -- not bundled with steps 1-2 any more -- [`mark_current_branch_switch_pending`]
//!    marks the worktree dirty as a `Switch` to the current branch, using the
//!    `PendingCurrentBranchMaterialization` steps 1-2 already captured. The marker's own recorded
//!    way out, `branch switch <current branch>`, is exactly what finishes a crash anywhere from
//!    that point through [`materialize_after_publish`].
//! 3. The producer's own publish call -- unchanged, not this module's concern.
//! 4. Materialize the now-published tip through the ordinary verified path
//!    ([`materialize_after_publish`]): `replay_for_verified_worktree_write`, the identical function
//!    `branch_switch.rs`'s own ordinary (non-self-switch-exempted) path already uses, now reading the
//!    tip step 3 just published. Write, delete what the captured old baseline held but the new tip
//!    does not, record the new baseline, then clear the marker.
//!
//! **Why steps 1-2 need nothing about the producer's own new state:** both only read
//! `current_branch`'s own *current* (pre-producer) record and its live worktree files -- confirmed
//! by their own signatures, neither of which takes anything describing the producer's new content,
//! Block, RefState, or RefUpdate. This is exactly why they can run this early, with the producer's
//! own object-building work (e.g. `seal_block_at`) happening entirely in between the capture and the
//! marker being set.
//!
//! **Shared, not copied**, with `crate::branch_switch`: the dirty-entry classification
//! ([`dirty_worktree_entries`]), the record-aware "what did this ref's worktree last actually hold"
//! derivation ([`baseline_files_against_record_or_live`]), and the write/delete/in-the-way planning a
//! materialization performs ([`plan_materialization`]/[`apply_materialization_plan`]) are the exact
//! logic `branch_switch.rs`'s own `require_clean` and its ordinary materialization loop use -- moved
//! here so both files call one copy, confirmed by `branch_switch.rs` now calling every one of these
//! instead of its own former inline versions.
//!
//! **A file in the way must refuse before the first write too** (0.56.0 step W3c-3,
//! `.git-exclude/reviewed/0.56.0-step-3w3c-2-review-v1.md`'s own "W3c-3" correction): before this
//! round, [`plan_materialization`]'s own `in_the_way` check only ran inside
//! [`materialize_after_publish`] -- step 4, *after* the producer's own publish (step 3) -- so a
//! collision published the ref (or moved the tip), then refused, exactly what `branch_switch.rs`'s
//! own pre-write refusal (`branch_switch.rs:303-310`) has never done. [`require_nothing_in_the_way`]
//! runs the identical planner one step earlier, between steps 1-2 and step 3, against the target's
//! own manifest -- not `pending`'s `old_files` (step 2's own capture, unaffected) -- so a collision
//! refuses while nothing has been written or published yet. [`materialize_after_publish`]'s own
//! `in_the_way` check stays exactly as it is: the backstop for the one window this earlier check
//! cannot see into (a file created by a process outside prikk, between the two checks, under the
//! same lock).

use std::collections::BTreeMap;
use std::path::Path;

use prikk_error::{PrikkError, Result};
use prikk_object::{NodeKind, ObjectId};

use crate::blob_access::ensure_blob_matches_node_kind;
use crate::file_mode::{
    RecordedFile, keep_or_set_bits, mode_may_be_set, observed_file_mode, write_keeping_bits,
};
use crate::foundation::fsutil::{
    EntryKind, MutationRoot, ensure_directory_required, inspect_entry, read_file_required,
    remove_worktree_file_required,
};
use crate::foundation::layout::RepositoryLayout;
use crate::foundation::temp_files::remove_leftover_worktree_temporaries;
use crate::node::node_lifecycle::{NodeContent, NodeLifecycleState};
use crate::object_store::{ObjectReadSnapshot, ObjectReader};
use crate::patch_replay::{
    ReplayManifest, ReplayManifestEntry, SnapshotAnchorFallback,
    replay_for_verified_worktree_write, replay_for_verified_worktree_write_by_block_id,
    resolve_folded_worktree_baseline_with_own_cache, resolve_state_at_recorded_baseline,
};
use crate::wal::WalReplay;
use crate::worktree_baseline::{
    BranchOverRecord, WorktreeBaselineComparison, branch_over_record, compare_worktree_baseline,
    record_worktree_baseline, switch_to_write_the_record_first,
};
use crate::worktree_marker::{
    MarkedTarget, clear_worktree_dirty, mark_worktree_dirty,
    refuse_a_run_that_would_not_finish_the_marker,
};
use crate::worktree_status::{
    WorktreeChange, WorktreeChangeKind, WorktreeStatusReport, worktree_status,
    worktree_status_against_recorded_baseline,
};

/// Entries in `report` that make the worktree not clean, in the shape every caller's own refusal
/// renders: every `Missing`/`Modified`/`UnsupportedPath` change not excused by `resumed`, plus every
/// live rename declaration. `Untracked` changes are never a reason to refuse. `branch_switch.rs`'s own
/// `require_clean` has a genuine resumption case (a switch already interrupted and run again); every
/// W3b producer has none, so its own `resumed` always answers `false`.
pub(crate) fn dirty_worktree_entries(
    report: &WorktreeStatusReport,
    resumed: impl Fn(&WorktreeChange) -> bool,
) -> Vec<String> {
    let mut dirty = Vec::new();
    for change in &report.changes {
        match change.kind {
            WorktreeChangeKind::Untracked => {}
            _ if resumed(change) => {}
            _ => dirty.push(format!("{} ({})", change.path, change.label())),
        }
    }
    for declaration in &report.declarations {
        dirty.push(format!(
            "rename declaration {} -> {}",
            declaration.old_path, declaration.new_path
        ));
    }
    dirty
}

/// Step 1 of the R3 ruling: refuse unless `current_branch`'s worktree is clean against its own
/// record (or, lacking one, its live tip) -- the same comparison `branch_switch.rs`'s own
/// `require_clean` uses for a self-switch, with no resumption case (see [`dirty_worktree_entries`]'s
/// own doc for why).
pub(crate) fn require_worktree_clean_for_current_branch(
    layout: &RepositoryLayout,
    current_branch: &str,
    active_replay: &WalReplay,
    verb: &str,
    resuming_into: Option<&ReplayManifest>,
) -> Result<()> {
    let comparison = compare_worktree_baseline(layout, current_branch, active_replay)?;
    let report = match &comparison {
        WorktreeBaselineComparison::Behind { recorded, .. } => {
            worktree_status_against_recorded_baseline(
                layout,
                current_branch,
                recorded,
                active_replay,
            )?
        }
        _ => worktree_status(layout, current_branch)?,
    };
    // 0.70.0 fix 5 (review 100 §2.2, "the same import again does not finish"): where an earlier run of this producer was stopped while it wrote the files (the switch marker
    // is set), a file that already holds the bytes of the state being written is not a change -- the switch's own test, [`left_by_the_switch`]. A file the user changed is not
    // that, and is refused as before. `None` for every producer that has no resumption case of its own.
    let marked = crate::worktree_marker::worktree_is_dirty(layout).unwrap_or(false);
    let target_files: BTreeMap<&str, &ReplayManifestEntry> = resuming_into
        .filter(|_| marked)
        .map(|manifest| {
            manifest
                .files
                .iter()
                .map(|entry| (entry.path.as_str(), entry))
                .collect()
        })
        .unwrap_or_default();
    let resumed = |change: &WorktreeChange| {
        resuming_into.is_some()
            && marked
            && left_by_the_switch(layout, change, &target_files, marked)
    };
    let dirty = dirty_worktree_entries(&report, resumed);
    if dirty.is_empty() {
        return Ok(());
    }
    Err(not_clean_refusal(
        layout,
        &NotClean {
            branch: current_branch,
            comparison: &comparison,
            report: &report,
            resumed: &resumed,
            finishing_the_switch_to_it: false,
            before: verb,
        },
        &dirty,
        active_replay,
    ))
}

/// What [`not_clean_refusal`] says it about.
pub(crate) struct NotClean<'a> {
    /// The branch the worktree is compared as.
    pub(crate) branch: &'a str,
    /// The record against `branch`.
    pub(crate) comparison: &'a WorktreeBaselineComparison,
    /// The status the dirty entries came from.
    pub(crate) report: &'a WorktreeStatusReport,
    /// The changes the caller accepted.
    pub(crate) resumed: &'a dyn Fn(&WorktreeChange) -> bool,
    /// The refusing command is itself `branch switch <branch>`.
    pub(crate) finishing_the_switch_to_it: bool,
    /// "switching", "merging", and so on.
    pub(crate) before: &'a str,
}

/// The one refusal for a worktree that is not clean, for the switch and for every command that publishes the current branch.
///
/// 0.59.0 step G2b: a stale record makes "commit it" refuse, so the ways that work are said. 0.63.0 Series 3d H1: and where the
/// worktree holds `branch`'s files over that record, neither "commit it" nor a commit where the record says is offered.
pub(crate) fn not_clean_refusal(
    layout: &RepositoryLayout,
    said: &NotClean<'_>,
    dirty: &[String],
    active_replay: &WalReplay,
) -> PrikkError {
    let NotClean {
        branch,
        before,
        comparison,
        ..
    } = said;
    let dirty = dirty.join(", ");
    // 0.63.0 Series 3f: under a set marker `commit` refuses, and a switch other than the marker's own does too, so neither is offered: the
    // marker's route is. A marker that cannot be read counts as set.
    if crate::worktree_marker::worktree_is_dirty(layout).unwrap_or(true) {
        // **While an archive import is unfinished, `branch switch` refuses** (every writer does, until the import is finished or cancelled), so the marker's route is not named (0.69.0
        // fix 3, the external architect's reply 090 §5.3): the three ways that work are.
        if let Ok(Some(present)) = crate::foundation::import_journal_marker::present(layout) {
            // 0.70.0 Series 4d-fix 4.3: a journal that does not read has no import to resume: the one way on is the cancel, in the one sentence.
            if let Some(why) = present.unreadable {
                return PrikkError::Precondition(format!(
                    "the worktree is not clean against {branch}: {dirty}; nothing was written; {}",
                    crate::foundation::import_journal_marker::unreadable_sentence(&present.id, why)
                ));
            }
            let id = present.id;
            return PrikkError::Precondition(format!(
                "the worktree is not clean against {branch}: {dirty}; an archive import did not finish (id {id}); nothing was written, and `prikk branch switch` refuses while it is unfinished. \
                 If you changed any of these files, put each back as the import wrote it and run the same import again (it resumes); or run `prikk doctor --cancel-import {id}` \
                 (it removes what the import wrote, keeps what you changed and names it); or move the changed files aside and run the same import again, which cuts the import \
                 back (that run exits 1 and keeps nothing of it) and is followed by a run that imports"
            ));
        }
        let route = crate::worktree_marker::dirty_marker_route(layout)
            .unwrap_or_else(|_| crate::worktree_marker::DIRTY_MARKER_ROUTE.to_string());
        // 0.70.0 fix 5 (review 100 §2.4): "move aside" was named for every kind of file, and moving a **tracked** file aside makes the next run refuse it as *missing*, unless the
        // state being written has no such file. What works for a file that state holds is to keep a copy of the change and put the file back as that state holds it.
        let target = crate::worktree_marker::interrupted_ref_name(layout)
            .ok()
            .flatten()
            .unwrap_or_else(|| (*branch).to_string());
        return PrikkError::Precondition(format!(
            "the worktree is not clean against {branch}: {dirty}; a run stopped part-way: for each of these files that you changed, keep a copy of your changes elsewhere and \
             put the file back as {target} holds it (`prikk cat --path <path> --ref {target} --output <path> --force`; a file moved aside reads as missing, and the next run \
             refuses it, unless {target} has no such file), then {route} (nothing was written)"
        ));
    }
    let recorded = match comparison {
        WorktreeBaselineComparison::Behind { recorded, .. } => Some(recorded),
        _ => None,
    };
    // `None` where there is no stale record to ask about. A read that fails grants nothing: no commit is named.
    let over = recorded.map(|recorded| branch_over_record(layout, branch, recorded, active_replay));
    let may_hold_writes = over
        .as_ref()
        .is_some_and(|over| over.as_ref().map_or(true, BranchOverRecord::any));
    if let (Some(recorded), Some(Ok(over))) = (recorded, over.as_ref()) {
        if over.whole() && !said.finishing_the_switch_to_it {
            return PrikkError::Precondition(format!(
                "the worktree is not clean against {branch}: {dirty}; {}: run `prikk branch switch {branch}`, which writes \
                 it, before {before} (nothing was written)",
                switch_to_write_the_record_first(branch, recorded)
            ));
        }
    }
    let way_past = recorded
        .and_then(|recorded| {
            let theirs = said.report.changes.iter().find(|change| {
                matches!(
                    change.kind,
                    WorktreeChangeKind::Modified | WorktreeChangeKind::Missing
                ) && !(said.resumed)(change)
                    && !matches!(&over, Some(Ok(over)) if over.holds(&change.path))
            })?;
            crate::worktree_baseline::past_a_stale_record(recorded, &theirs.path, !may_hold_writes)
        })
        .map(|text| format!("; {text}"))
        .unwrap_or_default();
    let first = if may_hold_writes {
        "restore those files"
    } else {
        "commit it, or restore those files,"
    };
    PrikkError::Precondition(format!(
        "the worktree is not clean against {branch}: {dirty}; {first} before {before} (`prikk worktree-status` lists \
         them){way_past}"
    ))
}

/// [`crate::branch_switch`]'s own "the branch being left"'s files, judged against the worktree's
/// record whenever one exists and is stale, never only against the ref's own live tip -- moved here
/// (0.56.0 step W3b) since the W3b producers need exactly this calculation themselves, *before* they
/// publish: the instant they do, `ref_name`'s own live tip stops being the state this call must
/// describe.
pub(crate) fn baseline_files_against_record_or_live(
    layout: &RepositoryLayout,
    ref_name: &str,
    active_replay: &WalReplay,
) -> Result<BTreeMap<String, RecordedFile>> {
    if let WorktreeBaselineComparison::Behind { recorded, .. } =
        compare_worktree_baseline(layout, ref_name, active_replay)?
    {
        let object_store = ObjectReadSnapshot::open(layout)?;
        let mut text_cache = crate::lifecycle_cache::replay::TextCache::new();
        let resolved = resolve_state_at_recorded_baseline(
            layout,
            &object_store,
            recorded.baseline,
            recorded.wal_sequence,
            active_replay,
            &mut text_cache,
        )?;
        return Ok(file_map_from_state(&resolved.state));
    }
    baseline_files(layout, ref_name, active_replay)
}

/// `ref_name`'s own baseline: its sealed tip, with the active queue folded in **only when the queue is its own**. (`pub(crate)`
/// for the 0.59.0 W2 cross-check test; the switch itself goes through [`baseline_files_against_record_or_live`].)
pub(crate) fn baseline_files(
    layout: &RepositoryLayout,
    ref_name: &str,
    active_replay: &WalReplay,
) -> Result<BTreeMap<String, RecordedFile>> {
    let object_store = ObjectReadSnapshot::open(layout)?;
    let resolved = resolve_folded_worktree_baseline_with_own_cache(
        layout,
        &object_store,
        ref_name,
        active_replay,
    )?;
    Ok(file_map_from_state(&resolved.state))
}

fn file_map_from_state(state: &NodeLifecycleState) -> BTreeMap<String, RecordedFile> {
    state
        .live_nodes()
        .filter_map(|(_, node)| match &node.content {
            NodeContent::File { blob_id, mode } => {
                Some((node.path.as_str().to_string(), (*blob_id, node.kind, *mode)))
            }
            _ => None,
        })
        .collect()
}

fn matches_blob(bytes: &[u8], blob: ObjectId, kind: NodeKind) -> bool {
    ensure_blob_matches_node_kind(bytes, blob, kind).is_ok()
}

/// The write/delete/in-the-way plan for replacing `old_files` with `target_manifest`'s files --
/// `branch_switch.rs`'s own ordinary-materialization loop (R2), moved here (0.56.0 step W3b) since the
/// W3b producers need the identical plan (a new tip's manifest replacing a ref's own prior baseline)
/// with nothing about "the branch being left" (a second, different ref) in it at all.
pub(crate) struct MaterializationPlan<'a> {
    pub(crate) writes: Vec<&'a ReplayManifestEntry>,
    pub(crate) unchanged: Vec<&'a ReplayManifestEntry>,
    pub(crate) deletes: Vec<String>,
    pub(crate) in_the_way: Vec<String>,
}

pub(crate) fn plan_materialization<'a>(
    root: &MutationRoot,
    target_manifest: &'a ReplayManifest,
    old_files: &BTreeMap<String, RecordedFile>,
    stopped: bool,
) -> Result<MaterializationPlan<'a>> {
    let target_files: BTreeMap<&str, &ReplayManifestEntry> = target_manifest
        .files
        .iter()
        .map(|entry| (entry.path.as_str(), entry))
        .collect();
    let mut writes = Vec::new();
    let mut unchanged = Vec::new();
    let mut deletes = Vec::new();
    let mut in_the_way = Vec::new();
    for entry in &target_manifest.files {
        let path = entry.path.as_str();
        let entry_here = match inspect_for_the_plan(root, path)? {
            Ok(found) => found,
            Err(blocked) => {
                in_the_way.push(blocked);
                continue;
            }
        };
        match entry_here {
            None => writes.push(entry),
            Some(EntryKind::Regular) => {
                let current = read_file_required(root, Path::new(path))?;
                // 0.64.0 Series 2h: a permission `commit` would record is the user's change, as other content is.
                let mode_is_ours = mode_may_be_set(
                    observed_file_mode(root, Path::new(path))?,
                    entry.mode,
                    old_files.get(path).map(|file| file.2),
                    stopped,
                );
                if current == entry.bytes {
                    if mode_is_ours {
                        unchanged.push(entry);
                    } else {
                        in_the_way.push(format!("{path} (its mode is not the one to be written)"));
                    }
                } else if old_files
                    .get(path)
                    .is_some_and(|file| matches_blob(&current, file.0, file.1))
                    && mode_is_ours
                {
                    writes.push(entry);
                } else {
                    in_the_way.push(format!(
                        "{path} (a file that is not part of the prior state)"
                    ));
                }
            }
            Some(_) => in_the_way.push(format!("{path} (not a regular file)")),
        }
    }
    for (path, (blob, kind, mode)) in old_files {
        if target_files.contains_key(path.as_str()) {
            continue;
        }
        let entry_here = match inspect_for_the_plan(root, path)? {
            Ok(found) => found,
            Err(blocked) => {
                in_the_way.push(blocked);
                continue;
            }
        };
        match entry_here {
            None => {}
            Some(EntryKind::Regular) => {
                let current = read_file_required(root, Path::new(path))?;
                let observed = observed_file_mode(root, Path::new(path))?;
                if matches_blob(&current, *blob, *kind)
                    && mode_may_be_set(observed, *mode, [], false)
                {
                    deletes.push(path.clone());
                } else {
                    in_the_way.push(format!("{path} (changed since the prior state)"));
                }
            }
            Some(_) => in_the_way.push(format!("{path} (not a regular file)")),
        }
    }
    Ok(MaterializationPlan {
        writes,
        unchanged,
        deletes,
        in_the_way,
    })
}

/// [`inspect_entry`] for a plan's path (0.70.0 fix 5, review 100 §2.4): where a **parent** of the path is a file or a link, the path cannot be written, and the answer is that parent, named, as one of the things in the way
/// (`Err`) -- the walk used to end in *i/o error: Not a directory (os error 20)* with no path and no way on. Any other failure of the inspection is the caller's, as before.
fn inspect_for_the_plan(
    root: &MutationRoot,
    path: &str,
) -> Result<std::result::Result<Option<EntryKind>, String>> {
    match inspect_entry(root, Path::new(path)) {
        Ok(found) => Ok(Ok(found)),
        Err(error) => {
            let mut parent = std::path::PathBuf::new();
            let mut components = Path::new(path).components().peekable();
            while let Some(component) = components.next() {
                if components.peek().is_none() {
                    break;
                }
                parent.push(component);
                match inspect_entry(root, &parent) {
                    Ok(Some(EntryKind::Directory) | None) => {}
                    Ok(Some(kind)) => {
                        let what = if kind == EntryKind::Symlink {
                            "a link"
                        } else {
                            "a file"
                        };
                        return Ok(Err(format!(
                            "{path} (it needs {} to be a directory, and that is {what} here)",
                            parent.display()
                        )));
                    }
                    Err(_) => break,
                }
            }
            Err(error)
        }
    }
}

/// `branch switch`'s refusal 4 and its plan (R2), every decision made before the first write: the switch to `target` over `from_files`, the files of the tree being left. `marked` says that this
/// run finishes a stopped one (0.64.0 Series 2h: what a stopped write leaves of a mode is not the user's change).
/// `record_says_nothing` words a file `from_files` lacks only because the record says nothing was written (0.64.0 Series 2f W4).
pub(crate) fn plan_switch<'a>(
    layout: &RepositoryLayout,
    target: &str,
    target_manifest: &'a ReplayManifest,
    from_files: &BTreeMap<String, RecordedFile>,
    record_says_nothing: bool,
    marked: bool,
) -> Result<MaterializationPlan<'a>> {
    let root = layout.worktree_mutation_root();
    let mut writes = Vec::new();
    let mut unchanged = Vec::new();
    let mut deletes = Vec::new();
    let mut in_the_way = Vec::new();
    for entry in &target_manifest.files {
        let path = entry.path.as_str();
        let entry_here = match inspect_for_the_plan(root, path)? {
            Ok(found) => found,
            Err(blocked) => {
                in_the_way.push(blocked);
                continue;
            }
        };
        match entry_here {
            None => writes.push(entry),
            Some(EntryKind::Regular) => {
                let current = read_file_required(root, Path::new(path))?;
                // 0.64.0 Series 2h: a permission `commit` would record is the user's change, as other content is.
                let mode_is_ours = mode_may_be_set(
                    observed_file_mode(root, Path::new(path))?,
                    entry.mode,
                    from_files.get(path).map(|file| file.2),
                    marked,
                );
                if current == entry.bytes {
                    if mode_is_ours {
                        unchanged.push(entry);
                    } else {
                        in_the_way.push(format!("{path} (its mode is not the one to be written)"));
                    }
                } else if from_files
                    .get(path)
                    .is_some_and(|file| matches_blob(&current, file.0, file.1))
                    && mode_is_ours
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
    for (path, (blob, kind, mode)) in from_files {
        if target_manifest
            .files
            .iter()
            .any(|entry| entry.path.as_str() == path)
        {
            continue;
        }
        let entry_here = match inspect_for_the_plan(root, path)? {
            Ok(found) => found,
            Err(blocked) => {
                in_the_way.push(blocked);
                continue;
            }
        };
        match entry_here {
            None => {}
            Some(EntryKind::Regular) => {
                let current = read_file_required(root, Path::new(path))?;
                let observed = observed_file_mode(root, Path::new(path))?;
                if matches_blob(&current, *blob, *kind)
                    && mode_may_be_set(observed, *mode, [], false)
                {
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
    Ok(MaterializationPlan {
        writes,
        unchanged,
        deletes,
        in_the_way,
    })
}

/// Whether `change` is what a switch to the target left before it stopped: the file holds the target's bytes, with the target's mode or
/// the mode a write leaves before it is set (`marked`), or is gone where the target has no such file.
pub(crate) fn left_by_the_switch(
    layout: &RepositoryLayout,
    change: &WorktreeChange,
    target_files: &BTreeMap<&str, &ReplayManifestEntry>,
    marked: bool,
) -> bool {
    let target_entry = target_files.get(change.path.as_str());
    match change.kind {
        WorktreeChangeKind::Modified => target_entry.is_some_and(|entry| {
            let relative = Path::new(&change.path);
            std::fs::read(layout.root().join(relative)).is_ok_and(|bytes| bytes == entry.bytes)
                && observed_file_mode(layout.worktree_mutation_root(), relative)
                    .is_ok_and(|observed| mode_may_be_set(observed, entry.mode, [], marked))
        }),
        WorktreeChangeKind::Missing => target_entry.is_none(),
        WorktreeChangeKind::Untracked | WorktreeChangeKind::UnsupportedPath => false,
    }
}

/// Returns how many temporaries of a stopped run it removed beside the files it wrote (0.63.0 Series 3e F9 (a)).
pub(crate) fn apply_materialization_plan(
    root: &MutationRoot,
    plan: &MaterializationPlan<'_>,
    held: impl FnOnce() -> Option<std::collections::BTreeSet<String>>,
) -> Result<usize> {
    let removed_temporaries = remove_leftover_worktree_temporaries(
        root,
        plan.writes
            .iter()
            .map(|entry| (entry.path.as_str(), entry.bytes.as_slice())),
        held,
    );
    for entry in &plan.writes {
        let relative = Path::new(entry.path.as_str());
        let parent = relative.parent().unwrap_or_else(|| Path::new(""));
        ensure_directory_required(root, parent)?;
        write_keeping_bits(root, relative, &entry.bytes, entry.mode)?;
    }
    for entry in &plan.unchanged {
        let relative = Path::new(entry.path.as_str());
        keep_or_set_bits(root, relative, entry.mode)?;
    }
    for path in &plan.deletes {
        remove_worktree_file_required(root, Path::new(path))?;
    }
    Ok(removed_temporaries)
}

/// What step 1-2 capture, for step 4 ([`materialize_after_publish`]) to consume across the
/// producer's own publish (step 3) in between.
///
/// 0.56.0 step W3c-2: `pub`, not `pub(crate)` -- `branch create --from`'s own publish logic lives
/// in `prikk-cli`, not `prikk-store` (unlike `merge`/`archive import`/`sync seal`), so this type and
/// the two functions that produce/consume it are re-exported narrowly from `lib.rs`, the exact
/// precedent `switch_branch`/`worktree_status` already set, rather than moving `run_create`'s
/// publish logic into this crate to avoid the re-export (the ruling's own call: that would be a
/// refactor with no behaviour attached).
pub struct PendingCurrentBranchMaterialization {
    current_branch: String,
    old_files: BTreeMap<String, RecordedFile>,
    /// The worktree carried this branch's interrupted-materialization marker when it was captured: an earlier run published and was
    /// stopped before it wrote the worktree (0.58.0 S2b, crash row 5).
    interrupted_before: bool,
    /// The active queue as the capture saw it (0.59.0 step W3), whichever ref owns it: what [`require_nothing_in_the_way`] checks
    /// the plan against, so no command that moves the current branch changes a path the queue holds.
    queue: Option<crate::queue_held::QueueFacts>,
}

impl PendingCurrentBranchMaterialization {
    /// Whether an earlier run of a producer was interrupted between its publish and its materialization of this branch, so the worktree
    /// is behind the ref and the marker is set. A batch that publishes nothing this time (every claim already sealed) must then finish
    /// the materialization, not clear the marker (0.58.0 S2b).
    #[must_use]
    pub fn was_interrupted(&self) -> bool {
        self.interrupted_before
    }
}

/// Steps 1 and 2 of the R3 ruling (0.56.0 step W3c-1: no longer bundled with the marker -- see
/// [`mark_current_branch_switch_pending`] for that): refuse unless `current_branch`'s worktree is
/// clean against its record (step 1); otherwise capture the files its own live tip currently holds
/// (step 2), the only two things either step needs. Must be called under the producer's own
/// active-WAL lock, **immediately after its own R4 check and before it builds or writes anything of
/// its own** -- this is what makes a refusal here leave nothing written: there is nothing to undo
/// yet.
pub fn require_worktree_clean_and_capture(
    layout: &RepositoryLayout,
    current_branch: &str,
    active_replay: &WalReplay,
    verb: &str,
) -> Result<PendingCurrentBranchMaterialization> {
    require_worktree_clean_and_capture_resuming(layout, current_branch, active_replay, verb, None)
}

/// [`require_worktree_clean_and_capture`] for a producer that **finishes** what a stopped run of itself began: `resuming_into` is the manifest of the state it writes, and a file
/// that already holds its bytes is not a change (see [`require_worktree_clean_for_current_branch`]).
pub(crate) fn require_worktree_clean_and_capture_resuming(
    layout: &RepositoryLayout,
    current_branch: &str,
    active_replay: &WalReplay,
    verb: &str,
    resuming_into: Option<&ReplayManifest>,
) -> Result<PendingCurrentBranchMaterialization> {
    // 0.63.0 Series 3f: every producer passes here before its first write; a stopped run it does not finish is finished first. It removes the
    // files the new tip lacks, so a stopped run of the current branch it does finish.
    refuse_a_run_that_would_not_finish_the_marker(layout, current_branch, true)?;
    require_worktree_clean_for_current_branch(
        layout,
        current_branch,
        active_replay,
        verb,
        resuming_into,
    )?;
    let old_files = baseline_files_against_record_or_live(layout, current_branch, active_replay)?;
    let interrupted_before = matches!(
        crate::worktree_marker::interrupted_target(layout)?,
        Some(crate::worktree_marker::MarkedTarget::Switch(ref marked)) if marked == current_branch
    );
    Ok(PendingCurrentBranchMaterialization {
        current_branch: current_branch.to_string(),
        old_files,
        interrupted_before,
        queue: crate::queue_held::QueueFacts::of(active_replay),
    })
}

/// The new pre-write check (0.56.0 step W3c-3): runs [`plan_materialization`]'s own planner --
/// the exact function [`materialize_after_publish`] already uses as its own backstop, no second
/// copy -- against `target_manifest` and `pending`'s own captured `old_files`, and refuses when
/// anything is in the way, before the producer's own first write. Must be called after
/// [`require_worktree_clean_and_capture`] (step 1-2) and before the producer's own publish (step
/// 3) -- the same placement [`mark_current_branch_switch_pending`] (step 2b) has, and indeed
/// before it too, so a refusal here never sets the dirty marker at all.
///
/// `pub(crate)`: `target_manifest`'s own type (`ReplayManifest`) stays `pub(crate)` -- a producer
/// whose publish logic lives outside this crate (`branch create --from`) cannot name it, so it
/// goes through the narrower, `pub` [`require_nothing_in_the_way_for_published_ref`] instead,
/// which never requires naming that type across the crate boundary. `execute_merge` (inside this
/// crate, 0.56.0 step W3c-3b) calls this directly: its own target manifest comes from
/// `derive_candidate`'s `entries` plus `text_cache`, converted the way `patch_replay::extract`'s
/// claim path builds its own file list -- see that module's own W3c-3b notes.
///
/// `already_written`: `None` means exactly what the message used to say unconditionally --
/// "(nothing was written)" -- true for every caller except `archive import --adopt`'s own
/// stage-3 backstop (0.56.0 step W3c-5b, defect 1): by the time that one call runs, stage 1 has
/// already admitted the archive's own objects unconditionally and the import journal already
/// names every container it touched, so the plain "(nothing was written)" claim would be false
/// there. `Some(text)` names what is actually true instead, verbatim, in place of that clause.
pub(crate) fn require_nothing_in_the_way(
    layout: &RepositoryLayout,
    pending: &PendingCurrentBranchMaterialization,
    target_manifest: &ReplayManifest,
    action: &str,
    already_written: Option<&str>,
) -> Result<Vec<String>> {
    require_nothing_in_the_way_or_queued(
        layout,
        pending,
        target_manifest,
        action,
        already_written,
        true,
    )
}

/// The `refusal-v1` id of a write refused because worktree files not tracked by the current branch are in the way of the files it would
/// write (0.67.0 Series 3 C9).
pub const WORKTREE_FILES_IN_THE_WAY: &str = "worktree-files-in-the-way";

/// [`require_nothing_in_the_way`]'s two halves, the second optional: a file in the way, and (0.59.0 step W3) a path the active
/// queue holds. `sync seal`'s batch passes `false` for the second: it refuses any non-empty queue itself, in its own sentence
/// (`requires an empty active WAL`), which this check must not pre-empt.
pub(crate) fn require_nothing_in_the_way_or_queued(
    layout: &RepositoryLayout,
    pending: &PendingCurrentBranchMaterialization,
    target_manifest: &ReplayManifest,
    action: &str,
    already_written: Option<&str>,
    queue_held: bool,
) -> Result<Vec<String>> {
    let root = layout.worktree_mutation_root();
    let plan = plan_materialization(
        root,
        target_manifest,
        &pending.old_files,
        pending.interrupted_before,
    )?;
    if !plan.in_the_way.is_empty() {
        // 0.67.0 Series 3 C9: its own `refusal-v1` id (it printed the fallback `refused`); the words are unchanged.
        return Err(PrikkError::Refusal {
            kind: prikk_error::RefusalKind::Named {
                id: WORKTREE_FILES_IN_THE_WAY,
            },
            message: format!(
                "{} file(s) are in the way of {}'s files: {}; move them aside before {action} ({})",
                plan.in_the_way.len(),
                pending.current_branch,
                plan.in_the_way.join(", "),
                already_written.unwrap_or("nothing was written"),
            ),
        });
    }
    // 0.59.0 step W3: and nothing the active queue holds is changed on disk, whichever ref owns the queue.
    if let Some(queue) = pending.queue.as_ref().filter(|_| queue_held) {
        crate::queue_held::refuse_when_the_queue_holds_a_changed_path(
            layout,
            queue,
            &crate::queue_held::Who::Producer {
                branch: &pending.current_branch,
                action,
                already_written,
            },
            &crate::queue_held::PlannedChanges {
                written: plan
                    .writes
                    .iter()
                    .map(|entry| entry.path.as_str())
                    .collect(),
                deleted: plan.deletes.iter().map(String::as_str).collect(),
                unchanged: &plan.unchanged,
            },
        )?;
    }
    // 0.69.0 Series 2: the files the target would write that are already in the worktree with its bytes (the plan's `unchanged`), for a caller that must
    // later tell a file it wrote from one that was there before (`archive import`'s journal).
    Ok(plan
        .unchanged
        .iter()
        .map(|entry| entry.path.as_str().to_string())
        .collect())
}

/// `require_nothing_in_the_way` (above; not linked by name -- it is `pub(crate)`, and
/// `rustdoc::private_intra_doc_links` denies a public item's doc linking to one), for a producer
/// whose target is an **already-published ref** that is not `pending`'s own `current_branch` --
/// `branch create --from`'s own shape (0.56.0 step W3c-3): the target is the `--from` ref's tip,
/// since `current_branch` itself is not yet published at this point in that producer's own call
/// (that is exactly what this create would resolve). Re-derives the target's manifest through
/// `replay_for_verified_worktree_write` (also `pub(crate)`, same reason, not linked), the identical
/// verified-anchor replay [`materialize_after_publish`] already uses on `current_branch` once it is
/// published -- safe to use on `target_ref` here instead, because `target_ref` must already be
/// published to be nameable by `--from` at all (confirmed at the one call site:
/// `resolve_published_target` already refuses otherwise, before this is ever reached). `pub`,
/// re-exported narrowly from `lib.rs` -- the same precedent [`PendingCurrentBranchMaterialization`]
/// itself already set.
pub fn require_nothing_in_the_way_for_published_ref(
    layout: &RepositoryLayout,
    pending: &PendingCurrentBranchMaterialization,
    target_ref: &str,
    action: &str,
) -> Result<()> {
    let (target_replay, _anchor_fallback) = replay_for_verified_worktree_write(layout, target_ref)?;
    require_nothing_in_the_way(layout, pending, &target_replay.manifest, action, None).map(drop)
}

/// As [`require_nothing_in_the_way_for_published_ref`], but for a target addressed by a bare
/// block id rather than an already-published ref name (0.56.0 step W3c-5): `archive import
/// --adopt`'s own shape. The chain of `RefUpdate`s this adoption is about to publish names its own
/// final tip as a real local `Block` (stage 1 already wrote every carried block unconditionally),
/// but nothing publishes it under any ref name -- least of all `pending`'s own `current_branch` --
/// until the caller's own publish loop runs, moments after this call returns. `reader` is the
/// caller's own already-open [`ObjectReader`] (an `ObjectWriteSession`, typically), not a fresh
/// [`ObjectReadSnapshot`], for the same reason
/// [`replay_for_verified_worktree_write_by_block_id`]'s own doc comment gives. `pub(crate)`, the
/// same reason [`require_nothing_in_the_way`] itself is: this producer's own publish logic lives
/// inside `prikk-store` (`archive::import`), unlike `branch create --from`'s, so no cross-crate
/// re-export is needed.
///
/// `already_written`: as [`require_nothing_in_the_way`]'s own parameter of the same name --
/// `archive import --adopt`'s two call sites (0.56.0 step W3c-5b) pass different values: the
/// early check, before the journal, passes `None` (truthfully nothing has been written yet); the
/// unchanged stage-3 backstop passes `Some` (stage 1's objects and the journal already exist by
/// then, every time it runs, not only in the rare race it now exists to catch).
pub(crate) fn require_nothing_in_the_way_for_block(
    layout: &RepositoryLayout,
    pending: &PendingCurrentBranchMaterialization,
    reader: &impl ObjectReader,
    point_name: &str,
    target_block_id: ObjectId,
    action: &str,
    already_written: Option<&str>,
) -> Result<Vec<String>> {
    let (target_replay, _anchor_fallback) = replay_for_verified_worktree_write_by_block_id(
        layout,
        reader,
        point_name,
        target_block_id,
    )?;
    require_nothing_in_the_way(
        layout,
        pending,
        &target_replay.manifest,
        action,
        already_written,
    )
}

/// As the crate-private by-block check `archive import --adopt` uses, for a caller outside this crate whose target is a bare
/// block id the store already holds (0.57.0 step 3, S1: `branch create <name> --from <block id>` onto
/// the unborn current branch). The block is a published, reached Block, so a fresh snapshot sees every
/// object the replay needs. `point_name` is the block id as the user typed it.
pub fn require_nothing_in_the_way_for_held_block(
    layout: &RepositoryLayout,
    pending: &PendingCurrentBranchMaterialization,
    point_name: &str,
    target_block_id: ObjectId,
    action: &str,
) -> Result<()> {
    let reader = ObjectReadSnapshot::open(layout)?;
    require_nothing_in_the_way_for_block(
        layout,
        pending,
        &reader,
        point_name,
        target_block_id,
        action,
        None,
    )
    .map(drop)
}

/// Step 2b of the R3 ruling (0.56.0 step W3c-1): mark the worktree dirty as a `Switch` to the
/// pending capture's own `current_branch`, using the value [`require_worktree_clean_and_capture`]
/// already produced. Called **immediately before the producer's own publish (step 3)** -- not
/// bundled with the clean check any more -- so the marker is set as late as it can be while still
/// bracketing the publish: a crash anywhere from this call through [`materialize_after_publish`]
/// leaves exactly the state `branch switch <current_branch>` (the marker's own named route)
/// resolves.
pub fn mark_current_branch_switch_pending(
    layout: &RepositoryLayout,
    pending: &PendingCurrentBranchMaterialization,
) -> Result<()> {
    mark_worktree_dirty(
        layout,
        &MarkedTarget::Switch(pending.current_branch.clone()),
    )
}

/// What [`materialize_after_publish`] did.
///
/// 0.56.0 step W3c-2: `pub`, with `pub` fields, for the same reason as
/// [`PendingCurrentBranchMaterialization`] -- `branch create --from`'s own CLI output
/// (`crates/prikk-cli/src/branch.rs::run_create`) reads these fields directly, the way `execute_merge`
/// reads them to fill `MergeExecutionReport`'s own five materialization fields.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CurrentBranchMaterializeReport {
    /// Files created or replaced in the worktree.
    pub written_files: usize,
    /// Worktree files already present with identical bytes, found while materializing.
    pub unchanged_files: usize,
    /// Files the pre-publish worktree held that the newly published tip lacks, deleted while
    /// materializing.
    pub deleted_files: usize,
    /// Temporaries a stopped run left beside the files written, removed by this one (their bytes were a prefix of what it wrote).
    pub removed_temporaries: usize,
    /// The replay-verified snapshot the materialization could not anchor at, if any (RFC 136
    /// increment 2b).
    pub anchor_fallback: Option<SnapshotAnchorFallback>,
}

/// Step 4 of the R3 ruling: materialize `current_branch`'s now-published tip through the ordinary
/// verified path -- `replay_for_verified_worktree_write`, the identical function
/// `branch_switch.rs`'s own ordinary (non-self-switch-exempted) path already uses, now reading the tip
/// the producer's own step 3 just published, so this is not stale the way it would have been before
/// that publish. Writes, deletes what [`require_worktree_clean_and_capture`]'s captured old
/// baseline held but the new tip does not, records the new baseline, **then** clears the marker (0.63.0
/// Series 3e F10: `worktree_marker`'s rule for every writer but the switch; the switch's no-op path, G1,
/// reads a switch marker over an unpublished target only, and this runs after a publish, so G1 never sees
/// this order; no test holds the order here, because a stale record names the current branch and 3d's rule
/// then names the switch, so a test of it could not fail). Must be called only after the producer's own publish has
/// already durably returned; a crash at any point up to and including the `in_the_way` refusal below
/// leaves the marker set, which `branch switch <current_branch>` (run again) resolves.
pub fn materialize_after_publish(
    layout: &RepositoryLayout,
    pending: PendingCurrentBranchMaterialization,
) -> Result<CurrentBranchMaterializeReport> {
    let (target_replay, anchor_fallback) =
        replay_for_verified_worktree_write(layout, &pending.current_branch)?;
    let root = layout.worktree_mutation_root();
    let plan = plan_materialization(
        root,
        &target_replay.manifest,
        &pending.old_files,
        pending.interrupted_before,
    )?;
    if !plan.in_the_way.is_empty() {
        return Err(PrikkError::Precondition(format!(
            "{} was published, but {} file(s) are in the way of materializing it into the worktree: \
             {}; move them aside, then run `prikk branch switch {}` to finish (nothing was written \
             just now)",
            pending.current_branch,
            plan.in_the_way.len(),
            plan.in_the_way.join(", "),
            pending.current_branch,
        )));
    }
    let removed_temporaries = apply_materialization_plan(root, &plan, || {
        let old = Some(&pending.old_files);
        crate::worktree_baseline::paths_held_around(layout, &target_replay.manifest, old)
    })?;
    record_worktree_baseline(
        layout,
        &pending.current_branch,
        Some(target_replay.target_block_id),
        0,
        &[],
    )?;
    clear_worktree_dirty(layout)?;
    Ok(CurrentBranchMaterializeReport {
        written_files: plan.writes.len(),
        unchanged_files: plan.unchanged.len(),
        deleted_files: plan.deletes.len(),
        removed_temporaries,
        anchor_fallback,
    })
}

/// 0.56.0 step W3c-4b: when the batch that captured `pending` published nothing at all (every
/// claim either refused outright or was `AlreadySealed` -- see `prikk-cli`'s own `run_seal`, whose
/// `published_count` this answers for), there is no new tip for [`materialize_after_publish`] to
/// replay and nothing to write: the worktree, already confirmed clean against the pre-batch tip by
/// [`require_worktree_clean_and_capture`], is still exactly as correct as it was. Consumes
/// `pending` by value -- so it can never be passed to [`materialize_after_publish`], or anything
/// else, afterward -- and clears the dirty marker the producer's own
/// [`mark_current_branch_switch_pending`] set, the one write this still needs to undo. Does not
/// widen `worktree_marker`'s own module boundary: `clear_worktree_dirty` itself stays
/// `pub(crate)` there; this is simply the one `pub` caller outside that module allowed to ask for
/// it, in the same module [`PendingCurrentBranchMaterialization`] itself already lives in. Must be
/// called under the same held lock the producer's own batch holds, once the loop has confirmed it
/// published zero claims -- the repository is byte-identical before and after, by construction
/// (nothing is read here beyond the marker file itself, and nothing is written but its removal).
pub fn abandon_unpublished_materialization(
    layout: &RepositoryLayout,
    pending: PendingCurrentBranchMaterialization,
) -> Result<()> {
    drop(pending);
    clear_worktree_dirty(layout)
}

// Repository mutation is implemented on Linux, macOS and Windows (`platform-support.md`); tests that
// need a Linux-only, Unix-only or directory-sync mechanism carry their own narrower gate.
#[cfg(test)]
mod tests;

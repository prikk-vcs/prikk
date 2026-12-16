//! What cutting an `archive import` back does to the worktree (0.69.0 Series 2, `.git-exclude/review-request/0.69.0-series-2-report.md`).
//!
//! An `archive import --adopt` onto the current branch writes the adopted tip's files into the worktree, behind a switch marker, and records the
//! worktree's baseline. A cut that took the ref and left those files made **a branch gone and its files behind**: `commit` then recorded them as the
//! user's own. So the cut takes the files with it, by the rules every deleter of prikk keeps:
//!
//! - **It removes only a file the import wrote, and only if it is unchanged since**: its bytes are the tip's and its mode is the one a write leaves.
//! - **It keeps, and names, a file the user changed** (or that is not a regular file now), and a file that was **there before the import**: the
//!   journal lists those (`ImportJournal::present_before`, journal version 3). A journal an older prikk wrote cannot say, so every file removed is
//!   named as one that may have been there before.
//! - **It never decides for the user in a refusal's self-cut**: a changed file stops the cut (`blocks_a_self_cut`), and the journal stays.
//!
//! **Whose worktree it is** is read from the repository, not from what one run did (the 0.68.0 defect read `progress.worktree_written`, which a
//! resumed run that refuses before stage 3 never sets): the switch marker names a switch to a planned landing's ref, or the worktree's record names
//! that ref at that landing's tip. A marker or record that names anything else is not this import's, and is left alone.
//!
//! **The order of a cancel** is what makes a kill during it recoverable (`cancel_import` calls these in turn): remove the files, put the worktree's
//! record back and clear the marker, cut the containers, remove the derived lifecycle cache, empty the journal. Reading the files needs the objects, so
//! the removal comes before any cut, and **nothing after it reads them again**: a rerun after a kill finds the record put back and the marker clear and
//! reads no object (the sweep found the rerun refusing over a store whose index named bytes a cut had already taken). While the journal is present every
//! writer refuses (`lock.rs`), so a `commit` cannot record a file the removal has taken in the meantime. A kill between any two steps leaves the
//! journal, and the same cancel finishes.

use std::collections::BTreeSet;
use std::path::Path;

use prikk_error::Result;
use prikk_object::{ObjectId, RefStatePayload};

use super::{ImportJournal, LandingOrigin, PlanTimeRefState};
use crate::file_mode::{mode_may_be_set, observed_file_mode};
use crate::foundation::fsutil::MutationRoot;
use crate::foundation::fsutil::{
    EntryKind, inspect_entry, list_directory, read_file_required, remove_file_if_present_required,
    remove_worktree_file_required,
};
use crate::foundation::layout::RepositoryLayout;
use crate::foundation::temp_files::remove_leftover_worktree_temporaries;
use crate::object_store::{ObjectReadSnapshot, ObjectReader};
use crate::patch_replay::{ReplayManifest, replay_for_verified_worktree_write_by_block_id};
use crate::refs::RefStore;
use crate::worktree_baseline::{read_worktree_baseline, record_worktree_baseline};
use crate::worktree_marker::{MarkedTarget, clear_worktree_dirty, interrupted_target};

/// What a cancel did, or would do (`--plan-only`), to the refs the import published and to the worktree. `doctor --cancel-import` prints it, and the
/// self-cut after a refusal puts it in the refusal's words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct CancelWorktreeReport {
    /// The local refs this import published, which the cut unpublishes (a ref that was absent when the import began and is there now).
    pub refs_cut: Vec<String>,
    /// The worktree files the import wrote, unchanged since, removed (or, under `--plan-only`, to be removed).
    pub files_removed: Vec<String>,
    /// `true` when the journal could not say which files were there before the import (one an older prikk wrote), so `files_removed` may name
    /// a file the user had.
    pub files_removed_may_have_been_there: bool,
    /// Files the import wrote that the user **changed** (or that are no longer a regular file): kept, and untracked now.
    pub files_kept_changed: Vec<String>,
    /// Files that were in the worktree **before the import**, with the tip's bytes: kept, as they were.
    pub files_kept_before: Vec<String>,
    /// Directories that hold nothing once `files_removed` are gone (nested ones included), left in place: the import may have created them. Said, not
    /// removed.
    pub directories_left: Vec<String>,
    /// Temporaries a stopped write left beside the files, removed.
    pub temporaries_removed: usize,
    /// The switch marker this import set was cleared (or, under `--plan-only`, would be), and the worktree's record put back.
    pub marker_cleared: bool,
    /// Why the import's files could not be read, so none was removed and the marker and record were left as they were. `None` when they were read.
    pub files_not_read: Option<String>,
}

/// The plan of a cut over the worktree: what is the import's, read before anything is cut.
pub(super) struct WorktreeCut {
    /// The branch whose switch the import left: set when the worktree is the import's.
    branch: Option<String>,
    manifest: Option<ReplayManifest>,
    report: CancelWorktreeReport,
}

impl WorktreeCut {
    pub(super) fn report(&self) -> &CancelWorktreeReport {
        &self.report
    }

    /// A self-cut after a refusal stops where it would leave a file the user changed, or cannot read what it would remove.
    pub(super) fn blocks_a_self_cut(&self) -> bool {
        !self.report.files_kept_changed.is_empty() || self.report.files_not_read.is_some()
    }

    /// Step 1: remove the files and the stopped writes' temporaries. Returns the temporaries removed.
    pub(super) fn remove_files(&self, layout: &RepositoryLayout) -> Result<usize> {
        let root = layout.worktree_mutation_root();
        for path in &self.report.files_removed {
            remove_worktree_file_required(root, Path::new(path))?;
        }
        let Some(manifest) = &self.manifest else {
            return Ok(0);
        };
        Ok(remove_leftover_worktree_temporaries(
            root,
            manifest
                .files
                .iter()
                .map(|entry| (entry.path.as_str(), entry.bytes.as_slice())),
            // The record is put back to nothing tracked, so no path is held.
            || Some(BTreeSet::new()),
        ))
    }

    /// Step 2: the record back to an unimported branch's (no baseline), the marker cleared. Done only for a worktree that is the import's and
    /// was read.
    pub(super) fn finish(&self, layout: &RepositoryLayout) -> Result<bool> {
        let Some(branch) = &self.branch else {
            return Ok(false);
        };
        if self.report.files_not_read.is_some() {
            return Ok(false);
        }
        record_worktree_baseline(layout, branch, None, 0, &[])?;
        clear_worktree_dirty(layout)?;
        Ok(true)
    }
}

/// Step 4, and the one for every cut: remove the lifecycle-state cache, a derived file that names the block of a ref the cut unpublished
/// (`verify` reported *PRIKK-DOCTOR-LIFECYCLE-CACHE-DIVERGENCE* after a cancel over a cache `worktree-status` had built).
pub(super) fn remove_lifecycle_cache(layout: &RepositoryLayout) -> Result<()> {
    let relative = layout.repository_relative(&layout.cache_dir().join("lifecycle-state.v1"))?;
    remove_file_if_present_required(layout.repository_mutation_root(), &relative).map(drop)
}

/// Read what the cut would do. Nothing is written.
pub(super) fn plan(layout: &RepositoryLayout, journal: &ImportJournal) -> Result<WorktreeCut> {
    let ref_store = RefStore::new(layout.clone());
    let mut report = CancelWorktreeReport::default();
    // The refs the import published: absent when it began, there now.
    for landing in &journal.landing {
        if landing.origin == LandingOrigin::Local
            && landing.plan_time_local_ref_state == PlanTimeRefState::Absent
            // A ref the cut has half taken (the pointer and the log disagree) reads as an error; the report names only what it can read.
            && ref_store
                .read_current_ref_state_id(&landing.ref_name)
                .ok()
                .flatten()
                .is_some()
        {
            report.refs_cut.push(landing.ref_name.clone());
        }
    }
    let ours = |name: &str| {
        journal
            .landing
            .iter()
            .find(|landing| landing.origin == LandingOrigin::Local && landing.ref_name == name)
    };
    // Whose worktree: the marker's switch to a planned ref, or the record's baseline at a planned ref's tip.
    // The objects are opened only where the marker or the record says the worktree is the import's: a rerun after a kill finds both put back and
    // reads none (the store may be half cut).
    let tip_of = |ref_state_id: ObjectId| -> Result<Option<ObjectId>> {
        let reader = ObjectReadSnapshot::open(layout)?;
        let Some(envelope) = reader.read_object(ref_state_id)? else {
            return Ok(None);
        };
        Ok(Some(
            RefStatePayload::decode_canonical(
                &envelope.canonical_payload,
                envelope.schema_version,
            )?
            .target_object_id,
        ))
    };
    let mut branch = None;
    let mut block = None;
    if let Some(MarkedTarget::Switch(name)) = interrupted_target(layout)? {
        if let Some(landing) = ours(&name) {
            branch = Some(name.clone());
            // The files are written only after the ref is fully published: a ref at a prefix of its chain, or none, means none was written.
            if ref_store.read_current_ref_state_id(&name)? == Some(landing.ref_state_id) {
                block = tip_of(landing.ref_state_id)?;
            }
        }
    } else if let Some(record) = read_worktree_baseline(layout)? {
        if let (Some(landing), Some(recorded)) = (ours(&record.ref_name), record.baseline) {
            if tip_of(landing.ref_state_id)? == Some(recorded) {
                branch = Some(record.ref_name.clone());
                block = Some(recorded);
            }
        }
    }
    let mut cut = WorktreeCut {
        branch,
        manifest: None,
        report,
    };
    cut.report.marker_cleared = cut.branch.is_some();
    let (Some(branch), Some(block)) = (cut.branch.clone(), block) else {
        return Ok(cut);
    };
    let reader = match ObjectReadSnapshot::open(layout) {
        Ok(reader) => reader,
        Err(error) => {
            cut.report.files_not_read = Some(error.to_string());
            cut.report.marker_cleared = false;
            return Ok(cut);
        }
    };
    match replay_for_verified_worktree_write_by_block_id(layout, &reader, &branch, block) {
        Err(error) => {
            cut.report.files_not_read = Some(error.to_string());
            cut.report.marker_cleared = false;
        }
        Ok((replay, _fallback)) => {
            let root = layout.worktree_mutation_root();
            let before = journal.present_before.as_deref();
            for entry in &replay.manifest.files {
                let path = entry.path.as_str();
                match inspect_entry(root, Path::new(path))? {
                    None => {}
                    Some(EntryKind::Regular) => {
                        let current = read_file_required(root, Path::new(path))?;
                        let observed = observed_file_mode(root, Path::new(path))?;
                        // `stopped`: a write that was killed before it set the mode leaves the file not yet executable, and that is ours.
                        if current == entry.bytes && mode_may_be_set(observed, entry.mode, [], true)
                        {
                            if before.is_some_and(|paths| paths.iter().any(|p| p == path)) {
                                cut.report.files_kept_before.push(path.to_string());
                            } else {
                                cut.report.files_removed.push(path.to_string());
                            }
                        } else {
                            cut.report.files_kept_changed.push(path.to_string());
                        }
                    }
                    Some(_) => cut.report.files_kept_changed.push(path.to_string()),
                }
            }
            cut.report.directories_left = directories_left(root, &cut.report.files_removed);
            cut.report.files_removed_may_have_been_there =
                before.is_none() && !cut.report.files_removed.is_empty();
            cut.manifest = Some(replay.manifest);
        }
    }
    Ok(cut)
}

/// The directories that are empty once `removed` (paths relative to the worktree) are gone, the deepest first resolved so a directory holding only such
/// directories counts. Read now, before the removal: a directory with any other entry is not listed.
fn directories_left(root: &MutationRoot, removed: &[String]) -> Vec<String> {
    let removed: BTreeSet<&str> = removed.iter().map(String::as_str).collect();
    let mut candidates: BTreeSet<String> = BTreeSet::new();
    for path in &removed {
        let mut parent = Path::new(path).parent();
        while let Some(dir) = parent.filter(|dir| !dir.as_os_str().is_empty()) {
            candidates.insert(dir.to_string_lossy().replace('\\', "/"));
            parent = dir.parent();
        }
    }
    let mut by_depth: Vec<String> = candidates.into_iter().collect();
    by_depth.sort_by_key(|dir| std::cmp::Reverse(dir.matches('/').count()));
    let mut empty: BTreeSet<String> = BTreeSet::new();
    for dir in by_depth {
        let Ok(entries) = list_directory(root, Path::new(&dir)) else {
            continue;
        };
        let all_go = entries.iter().all(|entry| {
            let path = format!("{dir}/{}", entry.name.to_string_lossy());
            removed.contains(path.as_str()) || empty.contains(&path)
        });
        if all_go {
            empty.insert(dir);
        }
    }
    empty.into_iter().collect()
}

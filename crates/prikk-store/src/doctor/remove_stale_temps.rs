//! 0.61.0 Series 1 part 4: `prikk doctor --remove-stale-temps [--plan-only] [--force]` -- remove the temporary files an atomic replace left behind.
//!
//! **What is removed, and what it costs.** Each temporary (`<file>.tmp.<pid>.<writer token>.<random>`) is a copy of a file, written whole beside its destination and then
//! renamed over it (`foundation::temp_files` has the table of classes). **The destination holds the authoritative bytes, so removing a temporary loses nothing and
//! saves nothing**: no recovery-log entry is written, and there is nothing to restore.
//!
//! **Which ones.** Only the temporaries whose writer is **judged gone** (their name proves they were made on this machine and their pid is not running); with
//! `--force`, also the ones whose writer **cannot be judged** (an old-style name, another machine or pid namespace), which is a person's decision, as for `unlock`.
//! **A live writer's temporary is never removed:** the judgement is made again, under the lock, immediately before each removal, so a writer that is running
//! (`verify` writes the replay-verified record with no writer lock, and `seal` does too) keeps its file, and a pid that was reused keeps the file too.
//!
//! **The worktree's own temporaries (0.71.0 Series 3e).** A stopped `bundle import --adopt`, `archive import --adopt`, `branch switch` or checkout leaves `<file>.tmp.<pid>.<writer token>.<random>`
//! beside a file the worktree holds. The verb lists the ones beside a file **the current branch tracks or the recorded baseline names** (a name the repository itself tracks is a
//! file, not a leftover), and removes one **only when its name proves it was made on this machine by a pid that is not running**. The worktree's files are the person's, so a
//! temporary that cannot be judged (a 0.63.0 through 0.70.0 leftover, which was named without a token; another machine's) is **listed and never removed, `--force` included**: the
//! line says so, and the person deletes it. Nothing is saved when one is removed: it is a copy of bytes the repository holds, written beside the file it was to replace.
//!
//! **A repair verb is a writer, so it takes what a writer takes:** the active lock, refusing at a running holder with the in-flight sentence (it never waits). The
//! plan takes the same lock and reads the same names; it writes nothing.

use std::path::Path;

use prikk_error::Result;

use crate::foundation::fsutil::{remove_file_if_present_required, remove_worktree_file_required};
use crate::foundation::layout::{DEFAULT_ACTIVE_NAME, RepositoryLayout};
use crate::foundation::temp_files::{
    TempFile, parse_temp_name, scan_temp_files, scan_worktree_temp_files,
};
use crate::lock::ActiveLock;
use crate::lock_holder::{TempUnjudgeable, TempWriter, judge_temp_writer_here};

/// What the verb did, or would do, to one temporary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StaleTempAction {
    /// `--plan-only`: the file would be removed.
    WouldRemove,
    /// The file was removed.
    Removed,
    /// The file was gone when the run came to it (its writer finished the rename, or another run removed it).
    AlreadyAbsent,
    /// The writer is running (judged again under the lock, just before the removal): **kept.**
    KeptLiveWriter,
    /// Its writer cannot be judged and `--force` was not given: kept.
    KeptUnjudgeable(TempUnjudgeable),
    /// 0.71.0 Series 3e: a temporary **in the worktree** whose writer cannot be judged: listed, **never removed** (`--force` does not remove it; the file is the person's to delete).
    KeptInWorktree(TempUnjudgeable),
}

/// One temporary and what was done to it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct StaleTempOutcome {
    /// The path relative to `.prikk`.
    pub relative: String,
    /// The pid in its name.
    pub pid: u32,
    /// 0.71.0 Series 3e: the file is in the worktree (`relative` is a repository path), not below `.prikk`.
    pub in_worktree: bool,
    /// `None` when its writer was judged gone; otherwise why it could not be judged (removed only with `--force`).
    pub unjudgeable: Option<TempUnjudgeable>,
    /// What was, or would be, done.
    pub action: StaleTempAction,
}

/// The report of `--remove-stale-temps` (and of its `--plan-only`): one row per temporary the scan found, in path order; empty when there is none.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RemoveStaleTempsReport {
    /// One outcome per temporary.
    pub files: Vec<StaleTempOutcome>,
}

/// `prikk doctor --remove-stale-temps [--force]`. `current_branch` is the branch the worktree is on, as the caller resolved it (the store never reads the pointer): the worktree's own
/// leftovers are listed beside the files it tracks; `None` lists them by the recorded baseline alone.
///
/// # Errors
/// Another command holding the active lock (it never waits); a directory that cannot be listed; a file that cannot be removed.
pub fn remove_stale_temps(
    layout: &RepositoryLayout,
    force: bool,
    current_branch: Option<&str>,
) -> Result<RemoveStaleTempsReport> {
    run(layout, force, false, current_branch)
}

/// `--remove-stale-temps --plan-only`: the same lock, the same read, the same rows, nothing removed.
///
/// # Errors
/// As [`remove_stale_temps`].
pub fn plan_remove_stale_temps(
    layout: &RepositoryLayout,
    force: bool,
    current_branch: Option<&str>,
) -> Result<RemoveStaleTempsReport> {
    run(layout, force, true, current_branch)
}

fn run(
    layout: &RepositoryLayout,
    force: bool,
    plan_only: bool,
    current_branch: Option<&str>,
) -> Result<RemoveStaleTempsReport> {
    let _active_lock =
        ActiveLock::acquire_for_write_allowing_import_journal(layout, DEFAULT_ACTIVE_NAME)?;
    let findings = scan_temp_files(layout)?;
    let in_worktree =
        crate::worktree_baseline::paths_tracked_for_temporaries(layout, current_branch)
            .map(|tracked| scan_worktree_temp_files(layout, &tracked))
            .unwrap_or_default();
    let mut rows: Vec<(TempFile, bool)> = findings
        .stale
        .into_iter()
        .map(|file| (file, true))
        .chain(findings.unjudgeable.into_iter().map(|file| (file, false)))
        .collect();
    rows.sort_by(|a, b| a.0.relative.cmp(&b.0.relative));
    // The worktree's after `.prikk`'s, each in path order.
    rows.extend(
        in_worktree
            .stale
            .into_iter()
            .map(|file| (file, true))
            .chain(
                in_worktree
                    .unjudgeable
                    .into_iter()
                    .map(|file| (file, false)),
            ),
    );
    rows.sort_by_key(|(file, _)| file.in_worktree);
    let root = layout.repository_mutation_root();
    let mut files = Vec::with_capacity(rows.len());
    for (file, judged_gone) in rows {
        let outcome = |action| StaleTempOutcome {
            relative: file.relative.clone(),
            pid: file.pid,
            in_worktree: file.in_worktree,
            unjudgeable: file.unjudgeable,
            action,
        };
        if file.in_worktree && !judged_gone {
            // The person's file: listed, and no flag removes it.
            let why = file.unjudgeable.unwrap_or(TempUnjudgeable::OldStyleName);
            files.push(outcome(StaleTempAction::KeptInWorktree(why)));
            continue;
        }
        if !judged_gone && !force {
            let why = file.unjudgeable.unwrap_or(TempUnjudgeable::OldStyleName);
            files.push(outcome(StaleTempAction::KeptUnjudgeable(why)));
            continue;
        }
        if plan_only {
            files.push(outcome(StaleTempAction::WouldRemove));
            continue;
        }
        // The judgement again, immediately before the removal: a temporary judged gone is removed only if its writer is still not running. (A forced removal
        // of an unjudgeable one is the person's decision and is not re-judged: nothing can judge it.)
        if judged_gone {
            let name = file.relative.rsplit('/').next().unwrap_or(&file.relative);
            let still_gone = parse_temp_name(name).is_some_and(|parsed| {
                judge_temp_writer_here(parsed.pid, parsed.token.as_deref()) == TempWriter::Gone
            });
            if !still_gone {
                files.push(outcome(StaleTempAction::KeptLiveWriter));
                continue;
            }
        }
        #[cfg(test)]
        crate::refs::view_hooks::run("remove-stale-temp-before-removal");
        let removed = if file.in_worktree {
            remove_worktree_file_if_present(layout, &file.relative)?
        } else {
            remove_file_if_present_required(root, Path::new(&file.relative))?
        };
        files.push(outcome(if removed {
            StaleTempAction::Removed
        } else {
            StaleTempAction::AlreadyAbsent
        }));
    }
    Ok(RemoveStaleTempsReport { files })
}

/// Remove a worktree temporary; `false` when it was not there. A file that is not a regular file any more is left (it is no longer what was judged).
fn remove_worktree_file_if_present(layout: &RepositoryLayout, relative: &str) -> Result<bool> {
    use crate::foundation::fsutil::{EntryKind, inspect_entry};
    let root = layout.worktree_mutation_root();
    match inspect_entry(root, Path::new(relative))? {
        None => Ok(false),
        Some(EntryKind::Regular) => {
            remove_worktree_file_required(root, Path::new(relative))?;
            Ok(true)
        }
        Some(_) => Ok(false),
    }
}

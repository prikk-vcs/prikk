//! Safe worktree materialization helpers.
//!
//! PR-017 adds an opt-in snapshot materializer for snapshot-backed blocks. It writes only
//! repository-validated snapshot entries, refuses conflicting existing files, refuses symlinked
//! parents/targets, and never removes files.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use prikk_error::{PrikkError, Result};
use prikk_object::ObjectId;

use crate::checkout::load_snapshot_checkout;
use crate::file_mode::{
    keep_or_set_bits, mode_differs, mode_may_be_set, observed_file_mode, write_keeping_bits,
};
use crate::foundation::fsutil::{
    EntryKind, RootFileStat, ensure_directory_required, inspect_entry, read_file_if_exists,
    read_file_required, stat_file_state_if_exists, sync_directory_required,
};
use crate::foundation::layout::RepositoryLayout;
use crate::foundation::temp_files::remove_leftover_worktree_temporaries;
use crate::lock::ActiveLock;
use crate::node::node_lifecycle::NodeContent;
use crate::object_store::ObjectReadSnapshot;
use crate::patch_replay::read::{files_to_replay_manifest, replay_state_from_snapshot};
use crate::patch_replay::{
    ReplayManifest, ReplayManifestEntry,
    recorded_baseline::state_at_recorded_baseline_with_own_cache,
    resolve_folded_worktree_baseline_without_cache_write,
};
use crate::path::join_repo_path_to_root;
use crate::wal::Wal;
use crate::worktree_baseline::{
    WorktreeBaselineIdentity, live_baseline_identity, read_worktree_baseline,
    recorded_baseline_block_is_held, unborn_record_reads_as_missing,
};
use crate::worktree_marker::{
    MarkedTarget, clear_worktree_dirty, dirty_marker_route, mark_worktree_dirty,
    mark_worktree_provisional, refuse_a_run_that_would_not_finish_the_marker,
};
use crate::{ActiveRefOwnership, DEFAULT_ACTIVE_NAME, active_ref_ownership};

/// Result of an opt-in snapshot worktree materialization.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SnapshotMaterializationReport {
    /// Human-readable ref name.
    pub ref_name: String,
    /// Whether the worktree was marked provisional (RFC 136 §10.3b.2). `false` when the snapshot's Block
    /// is in this repository's replay-verified record (§10.3c ruling 2): its content is what replay
    /// gives, so no marker is written.
    pub provisional: bool,
    /// Number of files described by the snapshot manifest.
    pub planned_files: usize,
    /// Number of files written by this invocation.
    pub written_files: usize,
    /// Number of files already present with identical bytes.
    pub unchanged_files: usize,
    /// Temporaries a stopped run left beside the files written, removed by this one (their bytes were a prefix of what it wrote).
    pub removed_temporaries: usize,
    /// Total content bytes represented by the snapshot manifest.
    pub total_content_bytes: u64,
    /// Repository-relative paths in materialization order.
    pub paths: Vec<String>,
}

/// Materialize a snapshot-backed checkout into the repository worktree.
///
/// This operation is intentionally conservative:
///
/// - it accepts only blocks with a validated snapshot manifest;
/// - it refuses to overwrite an existing file with different bytes;
/// - it refuses symlinked parents and symlinked target files;
/// - it never removes extra worktree files;
/// - it relies on `RepoPath` validation to keep writes inside the worktree.
pub fn materialize_snapshot_checkout(
    layout: &RepositoryLayout,
    ref_name: &str,
) -> Result<SnapshotMaterializationReport> {
    crate::point::refuse_block_point_for_worktree_write(
        ref_name,
        "checkout --snapshot-materialize",
    )?;
    layout.require_current_format()?;
    let lock = ActiveLock::acquire_for_write(layout, DEFAULT_ACTIVE_NAME)?;
    materialize_snapshot_checkout_under_lock(layout, &lock, ref_name, None)
}

/// [`materialize_snapshot_checkout`] under the active lock the caller already holds (0.64.0 Series 2c G0): a caller that resolves
/// the ref from the current-branch pointer takes the lock first, so what it resolved is still current when this writes.
///
/// The lock is held before the snapshot is loaded (0.64.0 Series 2b E2: loaded first, a switch running meanwhile had this write the
/// old branch's files into the new worktree) and across the marker and every write, so `verify`'s compare-and-remove of the marker
/// cannot interleave with this append.
///
/// `current_branch` is the current branch the caller read under this lock, or `None`: what is read as left where the worktree has no record
/// (0.64.0 Series 2f U1(a)).
///
/// # Errors
///
/// As [`materialize_snapshot_checkout`].
pub fn materialize_snapshot_checkout_under_lock(
    layout: &RepositoryLayout,
    _lock: &ActiveLock,
    ref_name: &str,
    current_branch: Option<&str>,
) -> Result<SnapshotMaterializationReport> {
    crate::point::refuse_block_point_for_worktree_write(
        ref_name,
        "checkout --snapshot-materialize",
    )?;
    layout.require_current_format()?;
    // RFC 136 §10.1a: the snapshot is the target block's own state. Each file is written from its
    // Blob with the mode its state entry records, through the same mode-aware materializer patch
    // checkout uses.
    let (plan, files) = load_snapshot_checkout(layout, ref_name)?;
    let block_id = plan.checkout.block_id.ok_or_else(|| {
        PrikkError::Integrity(format!(
            "snapshot checkout plan for {ref_name} names no block"
        ))
    })?;
    let (files, live_nodes) = replay_state_from_snapshot(files);
    let manifest = files_to_replay_manifest(files, &live_nodes)?;
    // RFC 136 §10.3b.2: the worktree about to be written is the block's signed state, not replay's.
    // The marker is durable before the first write; a crash between the two leaves it set, which fails closed.
    // 0.63.0 Series 3f: a stopped run this one does not finish is finished first. A snapshot checkout removes nothing.
    refuse_a_run_that_would_not_finish_the_marker(layout, ref_name, false)?;
    refuse_to_leave_recorded_files(
        layout,
        ref_name,
        block_id,
        &manifest,
        &BTreeSet::new(),
        None,
        current_branch,
    )?;
    // Checkout-refusal round §2.1: every conflict refuses here, before the provisional marker and the
    // dirty marker, so a refused materialization writes nothing at all.
    refuse_manifest_conflicts(layout, &manifest, current_branch)?;
    let provisional = !snapshot_state_is_authenticated(layout, block_id);
    if provisional {
        mark_worktree_provisional(layout, ref_name, block_id)?;
    }
    // RFC 102 Stage 1: dirty before the first possible worktree write, cleared only after every
    // write in this call has durably completed -- see `worktree_marker`'s own doc for why the
    // ordering, not just the primitive, is what closes T12.
    mark_worktree_dirty(layout, &MarkedTarget::Checkout(ref_name.to_string()))?;
    let write_report = materialize_replay_manifest_entries(layout, &manifest)?;
    // The record, then the marker's clear (0.63.0 Series 3e F10; `worktree_marker`'s rule for every writer but the switch).
    // 0.56.0 step W2 (R1): the snapshot materializer never folds the active WAL either (no
    // `Wal`/`WalReplay` use in this file) -- `wal_sequence` is always `0`, and (step W2c) the
    // queued-fold identity is the empty one.
    crate::worktree_baseline::record_worktree_baseline(layout, ref_name, Some(block_id), 0, &[])?;
    clear_worktree_dirty(layout)?;
    Ok(SnapshotMaterializationReport {
        ref_name: ref_name.to_string(),
        provisional,
        planned_files: plan.file_count,
        written_files: write_report.written_files,
        unchanged_files: write_report.unchanged_files,
        removed_temporaries: write_report.removed_temporaries,
        total_content_bytes: plan.total_content_bytes,
        paths: plan.paths,
    })
}

/// Whether the snapshot about to be written is a state this repository may treat as replay-verified, so the worktree
/// needs no provisional marker (RFC 136 §10.3c ruling 2, RFC 159 §8.2): **the anchor-trust function admits the block** --
/// recorded, signed by an adopted maintainer key, its manifest valid. Anything else means the marker is set and the
/// derivation gate applies. A *recorded* block whose manifest or signature fails is named on stderr.
fn snapshot_state_is_authenticated(layout: &RepositoryLayout, block_id: ObjectId) -> bool {
    use crate::anchor_trust::{Admission, AnchorSite, AnchorTrust};
    let Ok(reader) = crate::object_store::ObjectReadSnapshot::open(layout) else {
        return false;
    };
    match AnchorTrust::load(layout).admit(&reader, block_id, 0, AnchorSite::SnapshotMaterialize) {
        Admission::Usable(_) => true,
        Admission::NotUsable(_) => false,
        Admission::Signal(finding) => {
            crate::anchor_fallback::record_anchor_fallback(
                crate::anchor_fallback::SnapshotAnchorFallback::for_state(block_id, finding),
            );
            false
        }
    }
}

/// Result of materializing a validated manifest into a worktree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ManifestMaterializationReport {
    /// Number of files written by this invocation.
    pub(crate) written_files: usize,
    /// Number of files already present with identical bytes.
    pub(crate) unchanged_files: usize,
    /// Temporaries of a stopped run removed beside the files written.
    pub(crate) removed_temporaries: usize,
}

/// Materialize a mode-aware replay manifest without deleting extra files (DC-73) -- the one
/// materializer for patch checkout and, since RFC 136 §10.1a, snapshot checkout.
pub(crate) fn materialize_replay_manifest_entries(
    layout: &RepositoryLayout,
    manifest: &ReplayManifest,
) -> Result<ManifestMaterializationReport> {
    // Gated like its only caller, `patch_checkout`'s Linux-only tests (DC-71).
    #[cfg(test)]
    if let Some(change) = BETWEEN_PLAN_AND_WRITE.with(|slot| slot.borrow_mut().take()) {
        change();
    }
    // 0.63.0 Series 3e F9 (a): the files about to be written are the absent ones, and this run removes what a stopped run left of them.
    let root = layout.worktree_mutation_root();
    let mut absent = Vec::new();
    for entry in &manifest.files {
        if inspect_entry(root, Path::new(entry.path.as_str()))?.is_none() {
            absent.push((entry.path.as_str(), entry.bytes.as_slice()));
        }
    }
    let removed_temporaries = remove_leftover_worktree_temporaries(root, absent, || {
        crate::worktree_baseline::paths_held_around(layout, manifest, None)
    });
    let mut written_files = 0_usize;
    let mut unchanged_files = 0_usize;
    for entry in &manifest.files {
        match materialize_replay_entry(layout, entry)? {
            EntryWriteOutcome::Written => written_files += 1,
            EntryWriteOutcome::Unchanged => unchanged_files += 1,
        }
    }
    Ok(ManifestMaterializationReport {
        written_files,
        unchanged_files,
        removed_temporaries,
    })
}

fn materialize_replay_entry(
    layout: &RepositoryLayout,
    entry: &ReplayManifestEntry,
) -> Result<EntryWriteOutcome> {
    let root = layout.root();
    let target = join_repo_path_to_root(&entry.path, root);
    ensure_target_is_inside_root(root, &target)?;
    ensure_parent_directory(layout, entry.path.as_str())?;
    let relative = Path::new(entry.path.as_str());
    if let Some(current) = read_file_if_exists(layout.worktree_mutation_root(), relative)? {
        // The second guard (checkout-refusal round §2.2). Every caller ran `refuse_manifest_conflicts`
        // first, so a difference here means the file changed during the checkout. The dirty marker
        // stays set, correctly: the worktree is partly written (RFC 102).
        if current != entry.bytes {
            return Err(PrikkError::Precondition(format!(
                "{} changed during the checkout, so the worktree is partly written; move that file \
                 aside, then {}",
                entry.path.as_str(),
                dirty_marker_route(layout)?
            )));
        }
        // Gated like the seam above (0.50.0 step 2 Part C: widened, nothing here needs Linux).
        #[cfg(all(
            test,
            any(target_os = "linux", target_os = "macos", target_os = "windows")
        ))]
        if let Some(change) = BEFORE_STAT.with(|slot| slot.borrow_mut().take()) {
            change();
        }
        // **Two different `None`s, and collapsing them was the defect (DC-87).** The *outer* one is
        // the file having gone between the read above and this stat — the same
        // changed-during-the-checkout case as the byte difference, so it stays an error. The *inner*
        // one is a platform with no observable POSIX mode (DC-87 §3.3/§4.3), where there is no mode
        // to compare and the bytes are the whole of "unchanged".
        let Some(stat) = stat_file_state_if_exists(layout.worktree_mutation_root(), relative)?
        else {
            return Err(PrikkError::Precondition(format!(
                "{} changed during the checkout, so the worktree is partly written; move that file \
                 aside, then {}",
                entry.path.as_str(),
                dirty_marker_route(layout)?
            )));
        };
        // Re-sync the containing directory on every arm: identical bytes here may be an earlier
        // attempt's write whose directory sync failed, and that attempt also never set the mode --
        // so the mode-fixing arm is exactly where an unrepaired rename would otherwise stay
        // undurable (found moving `sync_matrix`'s retry test onto this materializer, RFC 136 1a).
        sync_directory_required(layout.worktree_mutation_root(), relative)?;
        match observed_mode(&stat) {
            // No observable mode: the bytes already match, so nothing about this file differs from
            // what the manifest asks for. Setting the mode here is a documented no-op on such a
            // platform (`anchored/windows.rs::set_permission_bits`), so skipping it changes nothing
            // on disk — it only stops the report claiming a write that wrote nothing.
            None => return Ok(EntryWriteOutcome::Unchanged),
            // 0.64.0 Series 2i: only the executable bit counts, and a file whose bit is right is not touched.
            Some(mode) if !mode_differs(Some(mode), entry.mode) => {
                return Ok(EntryWriteOutcome::Unchanged);
            }
            Some(_) => {}
        }
        keep_or_set_bits(layout.worktree_mutation_root(), relative, entry.mode)?;
        return Ok(EntryWriteOutcome::Written);
    }
    write_keeping_bits(
        layout.worktree_mutation_root(),
        relative,
        &entry.bytes,
        entry.mode,
    )?;
    Ok(EntryWriteOutcome::Written)
}

/// The file's POSIX mode as this platform can observe it, or `None` where it cannot.
///
/// A function rather than a field read so the "no observable mode" arm above can be reached on Linux,
/// where a real stat always carries a mode. The seam is on the **observation**, not a `cfg`: the
/// control then runs the same code Windows runs, instead of a second copy of it (DC-87).
fn observed_mode(stat: &RootFileStat) -> Option<u32> {
    #[cfg(test)]
    if UNOBSERVABLE_MODE.with(std::cell::Cell::get) {
        return None;
    }
    stat.mode.map(|mode| mode & 0o7777)
}

#[cfg(test)]
thread_local! {
    /// Test-only: report every mode as unobservable, as a platform without POSIX modes does.
    static UNOBSERVABLE_MODE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `body` with modes reported as unobservable, then restore. Test-only.
#[cfg(test)]
pub(crate) fn with_unobservable_mode_for_test<T>(body: impl FnOnce() -> T) -> T {
    UNOBSERVABLE_MODE.with(|flag| flag.set(true));
    let outcome = body();
    UNOBSERVABLE_MODE.with(|flag| flag.set(false));
    outcome
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EntryWriteOutcome {
    Written,
    Unchanged,
}

fn ensure_parent_directory(layout: &RepositoryLayout, repo_path: &str) -> Result<()> {
    let relative = Path::new(repo_path);
    let parent = relative.parent().unwrap_or_else(|| Path::new(""));
    ensure_directory_required(layout.worktree_mutation_root(), parent)
}

fn ensure_target_is_inside_root(root: &Path, target: &Path) -> Result<()> {
    if !target.starts_with(root) {
        return Err(PrikkError::Integrity(format!(
            "materialization target escaped repository root: {}",
            target.display()
        )));
    }
    Ok(())
}

/// 0.64.0 Series 2c G1: **a checkout refuses before its first write where it would leave a file its target does not have.** The files asked
/// about are those of the state the worktree's record names, which is what prikk last wrote or committed here. Left beside the target's files,
/// a later `commit` onto the target recorded them as the user's own.
///
/// **With no record, or one naming a Block this repository does not hold, the current branch is what is being left** (0.64.0 Series 2f U1(a)),
/// as `branch switch` and `commit` read it: its tip, with its queued commits. `current_branch` is the caller's answer, read under the lock the
/// caller holds (the store never reads the pointer itself, RFC 151 §2.1); `None`, where the pointer says nothing or a caller gives none, leaves
/// nothing to ask. The same where the record is the unborn one of the current branch, over its history, and `ref_name` is another ref
/// (0.64.0 Series 2g, [`unborn_record_reads_as_missing`]).
///
/// `removes`: what this run itself removes. `delete_form`: what `--patch-materialize-delete` of the same ref would remove, where this run is
/// not it and it would not refuse; the refusal names it only where that is every file.
pub(crate) fn refuse_to_leave_recorded_files(
    layout: &RepositoryLayout,
    ref_name: &str,
    target_block_id: ObjectId,
    manifest: &ReplayManifest,
    removes: &BTreeSet<&str>,
    delete_form: Option<&BTreeSet<&str>>,
    current_branch: Option<&str>,
) -> Result<()> {
    let names_nothing_to_leave = |identity: &WorktreeBaselineIdentity| {
        // The very state being written, or an unborn one: it holds nothing the target lacks.
        identity.wal_sequence == 0
            && identity
                .baseline
                .is_none_or(|block| block == target_block_id)
    };
    let record = read_worktree_baseline(layout)?;
    let unwritten = match current_branch {
        Some(current) => unborn_record_reads_as_missing(layout, current, ref_name)?,
        None => false,
    };
    if !unwritten && record.as_ref().is_some_and(names_nothing_to_leave) {
        return Ok(());
    }
    let reader = ObjectReadSnapshot::open(layout)?;
    let record = match record {
        Some(record) if !unwritten && recorded_baseline_block_is_held(&reader, &record)? => {
            Some(record)
        }
        _ => None,
    };
    if record.is_none() && current_branch.is_none() {
        return Ok(());
    }
    let replay = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME).replay()?;
    // The branch read in the record's place, where there is none.
    let (recorded, instead_of_a_record) = match (record, current_branch) {
        (Some(record), _) => (record, None),
        (None, Some(branch)) => (
            live_baseline_identity(layout, branch, &replay)?,
            Some(branch),
        ),
        (None, None) => return Ok(()),
    };
    if names_nothing_to_leave(&recorded) {
        return Ok(());
    }
    let state = state_at_recorded_baseline_with_own_cache(
        layout,
        &reader,
        recorded.baseline,
        recorded.wal_sequence,
        &replay,
    )?;
    let target: BTreeSet<&str> = manifest
        .files
        .iter()
        .map(|entry| entry.path.as_str())
        .collect();
    let mut left = Vec::new();
    for (_, node) in state.live_nodes() {
        let path = node.path.as_str();
        if matches!(node.content, NodeContent::File { .. })
            && !target.contains(path)
            && !removes.contains(path)
            && holds_a_file(layout, Path::new(path))?
        {
            left.push(path.to_string());
        }
    }
    if left.is_empty() {
        return Ok(());
    }
    left.sort();
    // Files only the target's own queued commits hold are not the record of another state: `seal` publishes them.
    let queued = !replay.records.is_empty()
        && matches!(
            active_ref_ownership(layout, ref_name),
            Ok(ActiveRefOwnership::Owned)
        )
        && {
            // A refusal writes nothing, a rebuildable cache included.
            let folded = resolve_folded_worktree_baseline_without_cache_write(
                layout,
                &reader,
                ref_name,
                &replay,
                &mut Default::default(),
            )?;
            let held: BTreeSet<&str> = folded
                .state
                .live_nodes()
                .map(|(_, node)| node.path.as_str())
                .collect();
            left.iter().all(|path| held.contains(path.as_str()))
        };
    let (count, list) = (left.len(), left.join(", "));
    if queued {
        return Err(PrikkError::Precondition(format!(
            "refusing to materialize: the commits queued for {ref_name} hold {count} file(s) its sealed tip does not, and this checkout \
             writes the sealed tip: {list}; run `prikk seal --allow-no-audit --ref {ref_name}`, then the checkout again; to take one file \
             from the sealed tip meanwhile, `prikk cat --path <path> --ref {ref_name} --output <path>` (nothing was written)"
        )));
    }
    let switch = (ref_name.starts_with("heads/")
        && !crate::refs::branch_is_closed(layout, ref_name)?)
    .then(|| format!("run `prikk branch switch {ref_name}`, which removes them"));
    let delete = delete_form
        .is_some_and(|removed| left.iter().all(|path| removed.contains(path.as_str())))
        .then(|| {
            format!(
                "run `prikk checkout --patch-materialize-delete --ref {ref_name}`, which removes them"
            )
        });
    let ways: String = switch
        .into_iter()
        .chain(delete)
        .map(|way| format!("{way}, or "))
        .collect();
    let whose = instead_of_a_record.map_or_else(
        || "this worktree was last written with".to_string(),
        |branch| {
            let record = if unwritten {
                "this worktree's record says nothing was written here"
            } else {
                "this worktree has no record"
            };
            format!("of {branch}, the current branch ({record})")
        },
    );
    Err(PrikkError::Precondition(format!(
        "refusing to materialize: {ref_name} does not have {count} file(s) {whose}, and this checkout would \
         leave them for a later `commit` to record: {list}; {ways}move them aside and run the checkout again (nothing was written)"
    )))
}

/// Whether the worktree holds a file or a link at `relative`. Walked from the top, as [`entry_conflict`] walks, so no read follows a link.
fn holds_a_file(layout: &RepositoryLayout, relative: &Path) -> Result<bool> {
    let root = layout.worktree_mutation_root();
    let mut ancestor = PathBuf::new();
    for component in relative.parent().into_iter().flat_map(Path::components) {
        ancestor.push(component);
        if inspect_entry(root, &ancestor)? != Some(EntryKind::Directory) {
            return Ok(false);
        }
    }
    Ok(matches!(
        inspect_entry(root, relative)?,
        Some(EntryKind::Regular | EntryKind::Symlink)
    ))
}

/// Checkout-refusal round §2.1, the one planner: a pure pass over every manifest entry, applying the
/// checks `materialize_replay_entry` applies, before any marker and any write. Every conflict is
/// named, not the first. A path escaping the root stays `Integrity`: it is not a user state.
///
/// Callers: `--patch-materialize`, `--patch-materialize-delete` (`patch_checkout.rs`) and
/// `--snapshot-materialize` (above). `branch switch` keeps its own refusal 4: its rule differs, since it
/// may replace a file that still matches the branch being left.
pub(crate) fn refuse_manifest_conflicts(
    layout: &RepositoryLayout,
    manifest: &ReplayManifest,
    current_branch: Option<&str>,
) -> Result<()> {
    refuse_colliding_manifest_paths(manifest)?;
    let root = layout.root();
    let mut conflicts = Vec::new();
    // Read only where a file's bytes are the wanted ones and its mode is not.
    let mut held = None;
    let marked = crate::worktree_marker::worktree_is_dirty(layout)?;
    for entry in &manifest.files {
        let target = join_repo_path_to_root(&entry.path, root);
        ensure_target_is_inside_root(root, &target)?;
        let relative = Path::new(entry.path.as_str());
        if let Some(conflict) = entry_conflict(layout, relative, &entry.bytes)? {
            conflicts.push(format!("{} ({conflict})", entry.path.as_str()));
            continue;
        }
        // 0.64.0 Series 2h: a permission `commit` would record is the user's change, as other content is. A mode a state this
        // worktree holds records is the checkout's own to set.
        let observed = observed_file_mode(layout.worktree_mutation_root(), relative)?;
        if !mode_differs(observed, entry.mode) {
            continue;
        }
        let held = match &mut held {
            Some(held) => held,
            None => held.insert(modes_this_worktree_holds(layout, current_branch)?),
        };
        let prior = held
            .iter()
            .filter_map(|modes| modes.get(entry.path.as_str()).copied());
        if !mode_may_be_set(observed, entry.mode, prior, marked) {
            conflicts.push(format!(
                "{} (an existing file with a different mode)",
                entry.path.as_str()
            ));
        }
    }
    if conflicts.is_empty() {
        return Ok(());
    }
    Err(PrikkError::Precondition(format!(
        "refusing to materialize: {} path(s) in the way: {}; move them aside, or commit them on \
         their own branch, and run the checkout again (nothing was written)",
        conflicts.len(),
        conflicts.join(", ")
    )))
}

/// 0.57.0 U3: **a checkout protects the disk, so it asks the collision rule too.** Two manifest paths with the same canonical
/// caseless key (`Straße` and `STRASSE`, an NFC and an NFD `é`, `K` and the Kelvin sign) are one file on a case-insensitive or
/// normalizing file system: the second write would silently replace the first. `seal` refuses such a state, but a state sealed
/// by another version, or imported, reaches the disk only through here. Refused before any marker and any write. Shared by every
/// materializer (`--patch-materialize*`, `--snapshot-materialize`, and `branch switch`).
pub(crate) fn refuse_colliding_manifest_paths(manifest: &ReplayManifest) -> Result<()> {
    let paths: Vec<crate::path::RepoPath> = manifest
        .files
        .iter()
        .map(|entry| entry.path.clone())
        .collect();
    crate::path::validate_no_path_collisions(&paths).map_err(|err| {
        PrikkError::Precondition(format!(
            "refusing to materialize: {err}; nothing was written"
        ))
    })
}

/// The modes by path of the states this worktree can hold: the one its record names and the current branch's, each where it can be
/// read.
fn modes_this_worktree_holds(
    layout: &RepositoryLayout,
    current_branch: Option<&str>,
) -> Result<Vec<BTreeMap<String, u32>>> {
    let reader = ObjectReadSnapshot::open(layout)?;
    let replay = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME).replay()?;
    let recorded = match read_worktree_baseline(layout)? {
        Some(record) if recorded_baseline_block_is_held(&reader, &record)? => Some(record),
        _ => None,
    };
    let current = match current_branch {
        Some(branch) => Some(live_baseline_identity(layout, branch, &replay)?),
        None => None,
    };
    recorded
        .into_iter()
        .chain(current)
        .map(|identity| {
            let state = state_at_recorded_baseline_with_own_cache(
                layout,
                &reader,
                identity.baseline,
                identity.wal_sequence,
                &replay,
            )?;
            Ok(state
                .live_nodes()
                .filter_map(|(_, node)| match &node.content {
                    NodeContent::File { mode, .. } => Some((node.path.as_str().to_string(), *mode)),
                    _ => None,
                })
                .collect())
        })
        .collect()
}

/// Why writing `bytes` at `relative` would refuse, if it would: a parent that is a symlink or not a
/// directory, walked from the top so no read follows a link, or a target that is not a regular file or
/// holds other bytes.
fn entry_conflict(
    layout: &RepositoryLayout,
    relative: &Path,
    bytes: &[u8],
) -> Result<Option<&'static str>> {
    let root = layout.worktree_mutation_root();
    let mut ancestor = PathBuf::new();
    for component in relative.parent().into_iter().flat_map(Path::components) {
        ancestor.push(component);
        match inspect_entry(root, &ancestor)? {
            // Nothing below an absent directory exists; the write creates it.
            None => return Ok(None),
            Some(EntryKind::Directory) => {}
            Some(EntryKind::Symlink) => return Ok(Some("a parent directory is a symlink")),
            Some(_) => return Ok(Some("a parent path is not a directory")),
        }
    }
    match inspect_entry(root, relative)? {
        None => Ok(None),
        Some(EntryKind::Regular) => Ok((read_file_required(root, relative)? != bytes)
            .then_some("an existing file with different content")),
        Some(EntryKind::Symlink) => Ok(Some("a symlink")),
        Some(_) => Ok(Some("not a regular file")),
    }
}

#[cfg(test)]
thread_local! {
    static BETWEEN_PLAN_AND_WRITE: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

/// Test seam, unreachable from production (checkout-refusal round §3): run `change` once, after the
/// plan and before the first write of the next `materialize_replay_manifest_entries` on this thread.
/// Gated to its only caller's platform: `patch_checkout`'s tests are Linux-only (DC-71).
#[cfg(test)]
pub(crate) fn between_plan_and_write_for_test(change: impl FnOnce() + 'static) {
    BETWEEN_PLAN_AND_WRITE.with(|slot| *slot.borrow_mut() = Some(Box::new(change)));
}

// 0.50.0 step 2 Part C: this seam is a plain thread-local closure and `std::fs::remove_file` --
// nothing unix-only, unlike `between_plan_and_write_for_test` above (gated to match
// `patch_checkout`'s own Linux-only tests, DC-71). Widened to match `fsutil::tests`' own
// tri-platform gate (`fsutil.rs`'s `mod tests` comment): nothing here needs narrowing further.
#[cfg(all(
    test,
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
thread_local! {
    static BEFORE_STAT: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

/// Test seam, unreachable from production: run `change` once, after an existing file's bytes are read
/// and before it is stat'd — the window in which the file can disappear, which is the *outer* `None`
/// the mode check must not confuse with a platform that has no POSIX mode (DC-87).
#[cfg(all(
    test,
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
pub(crate) fn before_stat_for_test(change: impl FnOnce() + 'static) {
    BEFORE_STAT.with(|slot| *slot.borrow_mut() = Some(Box::new(change)));
}

#[cfg(test)]
mod tests;

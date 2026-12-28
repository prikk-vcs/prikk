//! Read-only worktree status against the replay baseline.
//!
//! RFC 122 (`replay-baseline-handoff-v1.md`) rewired this off the pre-node snapshot-blob baseline
//! `commit` left behind at the patch-replay migration (`patch_replay.rs`): every real repository
//! this CLI can create is authored against node-addressed replay state, never a stored snapshot
//! Blob, so requiring one here (as this module did before) refused on every such repository. This
//! module now shares `commit`'s own baseline derivation
//! (`patch_replay::resolve_folded_worktree_baseline`) rather than reconstructing it a second way —
//! see that function's own doc comment for why a second implementation that merely agrees today is
//! itself the defect class being fixed.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use prikk_error::{PrikkError, Result};
use prikk_object::{NodeId, ObjectEnvelope, ObjectId};

use crate::author::author_signing::require_author_key_id;
use crate::blob_access::ensure_blob_matches_node_kind;
use crate::commit_boundary::worktree_patch::{
    WorktreeEntryShape, authoring_refusal_reason, non_ascii_path_needs_upgrade,
};
use crate::file_mode::{EXECUTABLE_FILE_MODE, mode_differs, mode_in, normalize_file_mode};
use crate::foundation::layout::{DEFAULT_ACTIVE_NAME, RepositoryFormat, RepositoryLayout};
use crate::ignore::{IgnoreRules, should_skip_discovery};
use crate::lifecycle_cache::replay::TextCache;
use std::collections::BTreeMap;

use crate::declaration_resolution::{DeclarationOutcome, DeclaredSource, resolve_declarations};
use crate::node::node_lifecycle::{NodeContent, NodeLifecycleState};
use crate::object_store::ObjectReadSnapshot;
use crate::patch_replay::decode::{
    DecodedOperationKind, DecodedPatchOperation, decode_patch_message, decode_patch_operations,
};
use crate::patch_replay::resolve_folded_worktree_baseline;
use crate::path::{RepoPath, authoring_path_error, join_repo_path_to_root};
use crate::refs::validate_local_branch_ref;
use crate::rename_declaration::read_rename_declarations;
use crate::wal::{Wal, WalReplay};
use crate::{ActiveRefMetadata, read_active_ref_metadata};

/// Read-only worktree status report against the replay baseline.
///
/// `#[non_exhaustive]` (RFC 147 §3c): a report type consumers read, never one they construct -- it is
/// not an input to any public function and every construction in this workspace is inside the
/// defining crate. It gained a field at 0.38.0, which was breaking then; this is what keeps the next
/// one from being.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeStatusReport {
    /// Human-readable ref name used as the baseline.
    pub ref_name: String,
    /// Number of tracked files in the baseline.
    pub tracked_files: usize,
    /// Number of tracked files that match the baseline, in bytes and in the permission `commit` records.
    pub unchanged_files: usize,
    /// Worktree changes detected against the baseline.
    pub changes: Vec<WorktreeChange>,
    /// `Some(other_ref)` when the active WAL is non-empty but owned by a ref other than
    /// `ref_name` — real, committed-but-unsealed work, not part of this ref's baseline (RFC 122
    /// `replay-baseline-handoff-v2-amendment.md` §4). Any `Untracked` changes above are reported
    /// relative to `ref_name`'s own baseline regardless — this field adds context, it does not
    /// reclassify them: a queued file for a *different* ref is not part of that other ref's
    /// baseline either, so it correctly still shows as untracked here.
    pub queued_elsewhere: Option<String>,
    /// Live rename declarations (RFC 144 §4o.3): `prikk mv`'s durable intent, not yet consumed by a
    /// commit. A declaration made and forgotten becomes permanent history at the next commit, so it
    /// must be visible in the command whose job is *what will this commit do*.
    ///
    /// RFC 147 §2f: each carries what the next `commit` will do with it, from the classifier commit
    /// itself obeys (`declaration_resolution`) — never a second reading of the same rules.
    pub declarations: Vec<DeclarationOutcome>,
    /// `Some(ref_name)` when `ref_name`'s recorded worktree baseline (0.56.0 step W2, R1) is behind
    /// its live tip -- some other command moved the ref since this worktree was last written, and
    /// the `Missing` entries above that this causes are not a deletion the user made. `None` when no
    /// record exists (R1's migration fallback) or the record is current. The prose printer reports
    /// this instead of walking every such `Missing` entry one by one (R2); `changes` itself is left
    /// exactly as a live replay against the ref's current tip would report it either way, so a
    /// `--format json` consumer that wants the raw per-path facts still has them.
    pub behind_ref: Option<String>,
    /// 0.59.0 step W2: `Some(n)` when [`Self::behind_ref`] is set, the recorded and the live **baseline block are the same**,
    /// and the ref's queue holds `n` commit(s) the record was not written with -- the worktree is behind the *queue*, not behind
    /// a block someone sealed, so the prose says that and names `seal` first. `None` otherwise. Prose only: no JSON field.
    pub behind_queue: Option<usize>,
    /// 0.67.0 Series 3 C6 (F-2d-3): when [`Self::behind_ref`] is set and the branch moved past the block this worktree was written from, the
    /// paths the branch **deleted** since that block that are still here (an `Untracked` entry the recorded baseline held). Empty otherwise,
    /// and empty when the recorded baseline cannot be read again. Prose only: no JSON field.
    pub behind_deleted: Vec<String>,
    /// 0.70.0 Series 4c, 4.4: every `.prikk` entry **below the worktree root**, as the `/`-separated path of the entry: a nested repository's own directory, which `commit` skips at any depth
    /// ([`crate::ignore::NESTED_REPOSITORY_SKIPPED`]). It is named here instead of listed as untracked files `commit` would never author. Empty when there is none.
    pub skipped_nested_repositories: Vec<String>,
}

impl WorktreeStatusReport {
    /// Return true when the worktree has no detected changes.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.changes.is_empty()
    }

    /// Count changes by kind.
    #[must_use]
    pub fn count_kind(&self, kind: WorktreeChangeKind) -> usize {
        self.changes
            .iter()
            .filter(|change| change.kind == kind)
            .count()
    }

    /// RFC 147 §2e: how many entries `commit` would refuse. **Not a change kind and not a subset of
    /// one** -- refused entries are counted here *and* under their own `kind`, because a refused
    /// path is still a real worktree change.
    #[must_use]
    pub fn refused_count(&self) -> usize {
        self.changes
            .iter()
            .filter(|change| change.refusal.is_some())
            .count()
    }

    /// RFC 147 §2f: how many live declarations the next `commit` refuses. A refused declaration can
    /// sit in a worktree this report calls `clean` -- `clean` is about paths, and a declaration is not
    /// one. That is exactly the state stikk's letter 013 measured.
    #[must_use]
    pub fn refused_declaration_count(&self) -> usize {
        self.declarations
            .iter()
            .filter(|outcome| outcome.resolution.refusal().is_some())
            .count()
    }
}

/// A single worktree change detected by the read-only status scanner.
///
/// `#[non_exhaustive]` (RFC 147 §3c, on `PrikkError`'s own RFC 132 precedent): this type is
/// *produced* by `worktree_status` and only ever read by a consumer -- it is not an input to any
/// public function, and nothing outside this crate has a reason to build one. Adding the `refusal`
/// field broke downstream struct literals once; this attribute is what makes every later field free
/// instead of repeating that. Verified free to add: every construction in this workspace is inside
/// the defining crate, where the attribute does not apply.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeChange {
    /// Repository-relative path, when it could be represented safely.
    pub path: String,
    /// Change kind.
    pub kind: WorktreeChangeKind,
    /// Short explanation intended for CLI display.
    pub detail: String,
    /// RFC 147 §2e: the refusal `commit` would raise for this path, or `None` when it would author
    /// it. **Orthogonal to `kind`**, which still answers *how did the worktree change* — a tracked
    /// file replaced by a symlink is `Modified` *and* refused, and the two facts are reported in
    /// one entry precisely because neither implies the other.
    ///
    /// The string is produced by the authoring classifier itself
    /// (`node_authoring::authoring_refusal_reason`), not re-derived here, so it is the same text
    /// `commit` prints when it refuses the same path.
    pub refusal: Option<String>,
    /// For a `Modified` entry, which of the two things `commit` records differs: the content (or the entry's shape), and the
    /// permission. Both `false` for every other kind.
    pub(crate) content_differs: bool,
    pub(crate) mode_differs: bool,
}

impl WorktreeChange {
    /// What a refusal calls the change: the kind, with a permission difference said.
    pub(crate) fn label(&self) -> &'static str {
        match (self.content_differs, self.mode_differs) {
            (false, true) => "mode",
            (true, true) => "modified, mode",
            _ => self.kind.as_str(),
        }
    }
}

/// The `detail` of a `Modified` entry for a regular file.
fn modified_detail(content_changed: bool, mode_changed: bool, observed: Option<u32>) -> String {
    let now = if normalize_file_mode(observed) == Some(EXECUTABLE_FILE_MODE) {
        "now executable"
    } else {
        "no longer executable"
    };
    match (content_changed, mode_changed) {
        (false, true) => format!("tracked file mode differs from the baseline ({now})"),
        (true, true) => format!("tracked file bytes and mode differ from the baseline ({now})"),
        _ => "tracked file bytes differ from the baseline".to_string(),
    }
}

/// Worktree change kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorktreeChangeKind {
    /// A tracked file is missing from the worktree.
    Missing,
    /// A tracked file exists but differs from the baseline, in its bytes or in the permission `commit` records.
    Modified,
    /// A worktree file is not present in the baseline.
    Untracked,
    /// A worktree path could not be safely represented as a Prikk repo path.
    UnsupportedPath,
}

impl WorktreeChangeKind {
    /// Stable CLI label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Modified => "modified",
            Self::Untracked => "untracked",
            Self::UnsupportedPath => "unsupported-path",
        }
    }
}

/// Compute read-only worktree status against the replay baseline for `ref_name` — the same
/// baseline `commit` would author against, already-queued (unsealed) patches folded on top
/// (`resolve_folded_worktree_baseline`'s own doc comment explains why folding is the right choice
/// here: it answers "what would the next commit author?", which is the question this command's own
/// caller is actually asking, and it agrees with `commit` by construction rather than by
/// coincidence).
pub fn worktree_status(layout: &RepositoryLayout, ref_name: &str) -> Result<WorktreeStatusReport> {
    let wal = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME);
    let active_replay = wal.replay()?;
    if active_replay.trailing_partial_bytes != 0 {
        return Err(PrikkError::Integrity(format!(
            "active WAL has {} trailing partial bytes; run `prikk doctor --repair-wal-tail` \
             before checking worktree status",
            active_replay.trailing_partial_bytes
        )));
    }
    if active_replay.has_item_failure() {
        return Err(PrikkError::Integrity(
            "active WAL has a damaged record; run doctor before checking worktree status"
                .to_string(),
        ));
    }
    worktree_status_over_sound_replay(layout, ref_name, &active_replay)
}

/// The bulk of [`worktree_status`], over an `active_replay` the caller already knows is sound --
/// extracted so a caller that has *already* classified a damaged WAL as actionable by some other
/// means (RFC 166 D5's own repair verbs) can supply the sound prefix it already has in hand, rather
/// than hitting this module's own trailing-partial-bytes/damaged-record guard a second time over a
/// condition it is already in the middle of repairing.
pub(crate) fn worktree_status_over_sound_replay(
    layout: &RepositoryLayout,
    ref_name: &str,
    active_replay: &WalReplay,
) -> Result<WorktreeStatusReport> {
    worktree_status_over_sound_replay_with(layout, ref_name, active_replay, StatusCache::Refresh)
}

/// [`worktree_status_over_sound_replay`] for a caller that must **write nothing under `.prikk/`**: the same report, and the
/// rebuildable baseline cache is read when it helps and never refreshed. Plain `doctor` asks this way (0.57.0 prep P3c: it
/// reached the refreshing form through `branch switch`'s plan and rewrote `.prikk/cache/lifecycle-state.v1` on every run);
/// the writers (`branch switch`, `commit`, `uncommit`, the repair verbs) keep the refreshing form.
pub(crate) fn worktree_status_over_sound_replay_without_cache_write(
    layout: &RepositoryLayout,
    ref_name: &str,
    active_replay: &WalReplay,
) -> Result<WorktreeStatusReport> {
    worktree_status_over_sound_replay_with(layout, ref_name, active_replay, StatusCache::Never)
}

/// Whether a status derivation refreshes the rebuildable baseline cache; chosen by the caller, never by a shared rule.
#[derive(Clone, Copy)]
enum StatusCache {
    Refresh,
    Never,
}

fn worktree_status_over_sound_replay_with(
    layout: &RepositoryLayout,
    ref_name: &str,
    active_replay: &WalReplay,
    cache: StatusCache,
) -> Result<WorktreeStatusReport> {
    let object_store = ObjectReadSnapshot::open(layout)?;
    let mut text_cache = TextCache::new();
    let resolve = match cache {
        StatusCache::Refresh => resolve_folded_worktree_baseline,
        StatusCache::Never => {
            crate::patch_replay::resolve_folded_worktree_baseline_without_cache_write
        }
    };
    let resolved = resolve(
        layout,
        &object_store,
        ref_name,
        active_replay,
        &mut text_cache,
    )?;
    // 0.56.0 step W2 (R2): the live identity this report's own `resolved` already derived --
    // `compare_worktree_baseline_with_live`'s own doc explains why this reuses it rather than calling
    // `compare_worktree_baseline`, which would resolve the live baseline a second, avoidable time
    // (measured: enough extra object/pointer-index reading to trip `store_size_independence`'s
    // ref-count ceiling for this call).
    let canonical_ref = validate_local_branch_ref(ref_name)?;
    // 0.56.0 step W2c: `queued_fold` mirrors `wal_sequence`'s own "owned by this ref, or nothing
    // queued at all" condition -- `resolved.queued_on_other_ref` already answers exactly that
    // (there is only one active WAL; when it is not owned by some other ref, every record in
    // `active_replay` belongs to `ref_name` itself, empty or not).
    let (wal_sequence, queued_fold) = if resolved.queued_on_other_ref.is_some() {
        (0, crate::worktree_baseline::empty_queued_fold_digest())
    } else {
        let ids: Vec<ObjectId> = active_replay
            .records
            .iter()
            .map(|record| record.envelope.object_id())
            .collect();
        (
            active_replay.records.last().map_or(0, |record| record.seq),
            crate::worktree_baseline::queued_fold_digest(&ids),
        )
    };
    let live = crate::worktree_baseline::WorktreeBaselineIdentity {
        ref_name: canonical_ref,
        baseline: resolved.lineage.map(|(block, _)| block),
        wal_sequence,
        queued_fold,
    };
    let mut report = worktree_status_from_resolved(layout, ref_name, resolved)?;
    if let crate::worktree_baseline::WorktreeBaselineComparison::Behind { recorded, live } =
        crate::worktree_baseline::compare_worktree_baseline_with_live(layout, live)?
    {
        // Only when the record genuinely names `ref_name` itself -- a record naming some other ref
        // entirely is an odd case this report does not try to characterize as "behind".
        if recorded.ref_name == report.ref_name {
            report.behind_ref = Some(report.ref_name.clone());
            // 0.59.0 step W2: the same block with a different queue is behind the queue, not behind a sealed block.
            if recorded.baseline == live.baseline && live.wal_sequence > 0 {
                report.behind_queue = Some(active_replay.records.len());
            } else if let Ok(at_record) = crate::patch_replay::resolve_state_at_recorded_baseline(
                layout,
                &object_store,
                recorded.baseline,
                recorded.wal_sequence,
                active_replay,
                &mut text_cache,
            ) {
                // 0.67.0 Series 3 C6: an untracked file the recorded baseline held is one the branch deleted since, not a file of yours.
                let recorded_paths: BTreeSet<String> = at_record
                    .state
                    .live_nodes()
                    .map(|(_, node)| node.path.as_str().to_string())
                    .collect();
                report.behind_deleted = report
                    .changes
                    .iter()
                    .filter(|change| {
                        change.kind == WorktreeChangeKind::Untracked
                            && recorded_paths.contains(&change.path)
                    })
                    .map(|change| change.path.clone())
                    .collect();
            }
        }
    }
    Ok(report)
}

/// [`worktree_status_over_sound_replay`], against an **explicit recorded baseline** instead of
/// `ref_name`'s live tip (0.56.0 step W2, R2): what `branch_switch.rs`'s `require_clean` needs when
/// the worktree's record for the branch being left is stale -- "clean" must be judged against what
/// the worktree was actually last materialized from, never against a tip some other command moved it
/// to since. Reuses every line of the declaration/ignore/untracked logic
/// [`worktree_status_from_resolved`] already has; only the baseline derivation differs.
pub(crate) fn worktree_status_against_recorded_baseline(
    layout: &RepositoryLayout,
    ref_name: &str,
    recorded: &crate::worktree_baseline::WorktreeBaselineIdentity,
    active_replay: &WalReplay,
) -> Result<WorktreeStatusReport> {
    let object_store = ObjectReadSnapshot::open(layout)?;
    let mut text_cache = TextCache::new();
    let resolved = crate::patch_replay::resolve_state_at_recorded_baseline(
        layout,
        &object_store,
        recorded.baseline,
        recorded.wal_sequence,
        active_replay,
        &mut text_cache,
    )?;
    worktree_status_from_resolved(layout, ref_name, resolved)
}

/// The body [`worktree_status_over_sound_replay`] and [`worktree_status_against_recorded_baseline`]
/// share (0.56.0 step W2): everything downstream of having a [`crate::patch_replay::FoldedWorktreeBaseline`]
/// in hand, however it was derived. Neither `object_store` nor `active_replay` is needed again past
/// this point -- confirmed by reading the whole function body below before this split, not assumed.
fn worktree_status_from_resolved(
    layout: &RepositoryLayout,
    ref_name: &str,
    resolved: crate::patch_replay::FoldedWorktreeBaseline,
) -> Result<WorktreeStatusReport> {
    let mut baseline_nodes: BTreeMap<String, DeclaredSource> = BTreeMap::new();
    let mut baseline_paths = BTreeSet::new();
    let mut seen_paths = BTreeSet::new();
    let mut changes = Vec::new();
    let mut unchanged_files = 0_usize;
    let mut tracked_files = 0_usize;

    // Every tracked path commit's walk tests `.prikkignore` against, symlink nodes included — the
    // declaration classifier's ignore decision must use the same set commit passes (RFC 147 §2g).
    let mut tracked_paths: BTreeSet<String> = BTreeSet::new();
    for (node_id, node) in resolved.state.live_nodes() {
        tracked_paths.insert(node.path.as_str().to_string());
        // Symlink nodes carry no file-content blob to compare (`ensure_blob_matches_node_kind`
        // refuses one outright) — no current authoring path creates one anyway (module doc: "symlink
        // authoring fails closed"), and the snapshot-manifest baseline this replaced never carried
        // symlinks either, so this is the same, pre-existing blind spot, not a new one.
        let NodeContent::File { blob_id, mode } = &node.content else {
            continue;
        };
        tracked_files += 1;
        let path_text = node.path.as_str().to_string();
        // RFC 147 §2f: the same baseline view the declaration classifier needs, built from the walk
        // this command already performs rather than resolved a second time.
        baseline_nodes.insert(
            path_text.clone(),
            DeclaredSource {
                node_id: *node_id,
                kind: node.kind,
                blob_id: *blob_id,
                mode: *mode,
            },
        );
        baseline_paths.insert(path_text.clone());
        seen_paths.insert(path_text.clone());
        let target = join_repo_path_to_root(&node.path, layout.root());
        // RFC 147 §2e G3: presence is **non-following**. `Path::exists()` resolves the link, so a
        // tracked path replaced by a *dangling* symlink read as absent, took the `Missing` branch,
        // and never reached the classifier at all -- `worktree-status` said `refused paths: 0` for a
        // tree `commit` refuses, because `commit`'s own walk sees the directory entry and this did
        // not. A path exists here if it has a directory entry, whatever that entry points at; the
        // shape logic below then classifies it exactly as it does a resolvable symlink.
        //
        // `symlink_metadata` failing for any other reason still reads as absent, which is precisely
        // what `exists()` did -- this changes the follow/no-follow question and nothing else. It
        // also replaces the second `symlink_metadata` call this branch used to make.
        let Ok(metadata) = fs::symlink_metadata(&target) else {
            changes.push(WorktreeChange {
                path: path_text,
                kind: WorktreeChangeKind::Missing,
                detail: "tracked file is absent from the worktree".to_string(),
                refusal: None,
                content_differs: false,
                mode_differs: false,
            });
            continue;
        };
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            // RFC 147 §2e control 1: both truths in one entry. The kind stays `Modified` -- the
            // worktree really did change -- and the refusal says `commit` will not take it.
            let refusal = authoring_refusal_reason(
                &path_text,
                Some(node.kind),
                WorktreeEntryShape::from_symlink_metadata(&metadata),
                layout.format(),
            );
            changes.push(WorktreeChange {
                path: path_text,
                kind: WorktreeChangeKind::Modified,
                detail: "tracked path is not a regular file".to_string(),
                refusal,
                content_differs: true,
                mode_differs: false,
            });
            continue;
        }
        let bytes = fs::read(&target).map_err(|error| io_naming(&target, &error))?;
        let content_changed = ensure_blob_matches_node_kind(&bytes, *blob_id, node.kind).is_err();
        // 0.64.0 Series 2h: and the permission `commit` records, or a mode change reads as clean and a switch resets it.
        let observed = mode_in(layout.worktree_mutation_root(), &metadata);
        let mode_changed = mode_differs(observed, *mode);
        if !content_changed && !mode_changed {
            unchanged_files += 1;
        } else {
            changes.push(WorktreeChange {
                path: path_text,
                kind: WorktreeChangeKind::Modified,
                detail: modified_detail(content_changed, mode_changed, observed),
                refusal: None,
                content_differs: content_changed,
                mode_differs: mode_changed,
            });
        }
    }

    // RFC 124: the same derivation `commit`'s own worktree walk consults (`ignore.rs`'s own module
    // doc explains why one shared function, not two independently-written checks). Loaded once per
    // call, from the same `.prikkignore` `commit` reads -- both commands otherwise agree, so
    // disagreeing about which paths are ignored would recreate exactly the defect shape RFC 122
    // fixed for the baseline itself.
    let rules = IgnoreRules::load(layout)?;
    let mut skipped_nested_repositories = Vec::new();
    let mut found = UntrackedFound {
        changes: &mut changes,
        skipped_nested_repositories: &mut skipped_nested_repositories,
    };
    scan_untracked(
        layout.root(),
        layout.root(),
        &baseline_paths,
        &seen_paths,
        &rules,
        layout.format(),
        &mut found,
    )?;
    changes.sort_by(|left, right| {
        left.path
            .cmp(&right.path)
            .then(left.kind.as_str().cmp(right.kind.as_str()))
    });
    skipped_nested_repositories.sort();

    let live_declarations = read_rename_declarations(layout)?;
    // RFC 147 §2f/§2g: what commit will do with each one, decided by commit's own classifier — which
    // also decides presence itself, from the same ignore rules and tracked set commit's walk uses.
    let declarations = resolve_declarations(
        layout,
        &live_declarations,
        |path| baseline_nodes.get(path).copied(),
        &rules,
        &tracked_paths,
    )?;

    Ok(WorktreeStatusReport {
        ref_name: ref_name.to_string(),
        tracked_files,
        unchanged_files,
        changes,
        queued_elsewhere: resolved.queued_on_other_ref,
        declarations,
        behind_ref: None,
        behind_queue: None,
        behind_deleted: Vec::new(),
        skipped_nested_repositories,
    })
}

/// What `scan_untracked` finds: the changes, and (0.70.0 Series 4c, 4.4) the nested repositories it names and does not read.
struct UntrackedFound<'a> {
    changes: &'a mut Vec<WorktreeChange>,
    skipped_nested_repositories: &'a mut Vec<String>,
}

/// **An i/o failure on a working file or folder, naming it** (0.72.0 Series 1a): `<path>: <error>`, the kind kept. `std::io::Error` alone says *Permission denied* and nothing of where.
fn io_naming(path: &Path, error: &std::io::Error) -> PrikkError {
    PrikkError::Io {
        kind: Some(error.kind()),
        context: format!("{}: {error}", path.display()),
    }
}

fn scan_untracked(
    root: &Path,
    current: &Path,
    baseline_paths: &BTreeSet<String>,
    seen_paths: &BTreeSet<String>,
    rules: &IgnoreRules,
    format: RepositoryFormat,
    found: &mut UntrackedFound<'_>,
) -> Result<()> {
    let entries = match fs::read_dir(current) {
        Ok(entries) => entries,
        Err(err) => return Err(io_naming(current, &err)),
    };
    for entry in entries {
        let entry = entry.map_err(|error| io_naming(current, &error))?;
        let path = entry.path();
        if is_prikk_metadata_path(root, &path) {
            continue;
        }
        // 0.70.0 Series 4c, 4.4: a `.prikk` below the root is a nested repository's own directory. `commit` skips it at any depth, so this scan names it instead of listing its files as untracked
        // files `commit` would never author (it listed them as `authored`).
        if entry.file_name() == ".prikk" {
            // **An ignore rule silences the name** (0.70.0 Series 4c-fix, 3.2): it is still never read.
            let named = path_to_repo_string(root, &path)
                .unwrap_or_else(|_| path.to_string_lossy().into_owned());
            if !should_skip_discovery(rules, baseline_paths, &named) {
                found.skipped_nested_repositories.push(named);
            }
            continue;
        }
        // RFC 124: an ignored path with no tracked descendant is invisible to this scan -- checked
        // before dispatching on directory/file, so an ignored directory is never descended into at
        // all, the same pruning `commit`'s own walk applies for the same reason (its own module doc
        // in `ignore.rs`). Built through the shared, separator-safe `path_to_repo_string` -- never
        // `path.display()`/`path.to_str()` directly (RFC 124's own re-land: that is exactly the bug
        // this mechanism's first landing had).
        if let Ok(rel) = path_to_repo_string(root, &path) {
            if should_skip_discovery(rules, baseline_paths, &rel) {
                continue;
            }
        }
        let metadata = fs::symlink_metadata(&path).map_err(|error| io_naming(&path, &error))?;
        if metadata.is_dir() && !metadata.file_type().is_symlink() {
            scan_untracked(
                root,
                &path,
                baseline_paths,
                seen_paths,
                rules,
                format,
                found,
            )?;
            continue;
        }
        let repo_path = path_to_repo_string(root, &path);
        match repo_path.and_then(|text| {
            // 0.57.0: a non-ASCII name in a repository that does not admit one is refused by the
            // authoring rule below, with the sentence `commit` prints -- the same decision rendered
            // twice -- not reported as an unrepresentable name.
            if non_ascii_path_needs_upgrade(&text, format).is_some() {
                return Ok(text);
            }
            RepoPath::parse(&text)
                .map_err(authoring_path_error)
                .map(|_| text)
        }) {
            Ok(text) => {
                if !baseline_paths.contains(&text) && !seen_paths.contains(&text) {
                    // RFC 147 §2e: an untracked symlink (or FIFO, socket, device) is still
                    // `untracked` -- that is what happened to the worktree -- and is also what
                    // `commit` refuses. No baseline kind: the path is not tracked.
                    let refusal = authoring_refusal_reason(
                        &text,
                        None,
                        WorktreeEntryShape::from_symlink_metadata(&metadata),
                        format,
                    );
                    // 0.71.0 Series 3e: a file with the name a stopped prikk write leaves is **named** as that, and `commit` refuses it by the same sentence
                    // (`refuse_to_author_worktree_temporaries`), so the entry says what `commit` will say.
                    let leftover = crate::foundation::temp_files::worktree_temporary_target(&text)
                        .map(str::to_string);
                    let refusal = refusal.or_else(|| {
                        leftover.as_ref().and_then(|_| {
                            crate::foundation::temp_files::refuse_to_author_worktree_temporaries([
                                text.as_str(),
                            ])
                            .err()
                            .map(|error| error.to_string())
                        })
                    });
                    let detail = match &leftover {
                        Some(target) => format!(
                            "worktree file is not in the baseline: it is a temporary a stopped prikk write left while writing {target}"
                        ),
                        None => "worktree file is not in the baseline".to_string(),
                    };
                    found.changes.push(WorktreeChange {
                        path: text,
                        kind: WorktreeChangeKind::Untracked,
                        detail,
                        refusal,
                        content_differs: false,
                        mode_differs: false,
                    });
                }
            }
            Err(err) => {
                // `unsupported-path` keeps its own meaning: an unrepresentable *name*, which is a
                // different fact from an unauthorable *entry* (RFC 147 §2e(b)). Not conflated.
                //
                // RFC 147 §3f (Case C, stikk's letter 010): but `commit` refuses this name with this
                // very `err`, so the entry's verdict is `refused` with that error's own text -- the
                // string `commit` prints. And the path is the OS name relative to the worktree root,
                // rendered lossily: no repo-relative form exists, and an absolute path would leak the
                // machine's layout into a repository-scoped report.
                let relative = path.strip_prefix(root).unwrap_or(&path);
                found.changes.push(WorktreeChange {
                    path: relative.to_string_lossy().into_owned(),
                    kind: WorktreeChangeKind::UnsupportedPath,
                    detail: format!(
                        "worktree path is not representable as a safe Prikk path: {err}"
                    ),
                    refusal: Some(err.to_string()),
                    content_differs: false,
                    mode_differs: false,
                });
            }
        }
    }
    Ok(())
}

fn is_prikk_metadata_path(root: &Path, path: &Path) -> bool {
    match path.strip_prefix(root) {
        Ok(relative) => first_component_is_prikk(relative),
        Err(_) => false,
    }
}

fn first_component_is_prikk(relative: &Path) -> bool {
    let Some(first) = relative.components().next() else {
        return false;
    };
    first.as_os_str().to_str() == Some(".prikk")
}

fn path_to_repo_string(root: &Path, path: &Path) -> Result<String> {
    let relative = path.strip_prefix(root).map_err(|_| {
        PrikkError::Integrity(format!(
            "worktree path escaped repository root: {}",
            path.display()
        ))
    })?;
    crate::path::pathbuf_to_slash_string(relative)
}

/// One path a queued operation affects (RFC 140 §3/§4). `CreateFile`, `DeleteNode`, `RenamePath`,
/// and `CreateSymlink` carry their own path(s) directly in the payload and are always `Path` --
/// there is nothing to resolve or fail to resolve. `EditText`, `ChangePerm`, and `ReplaceBinary`
/// are node-addressed (`EditText`'s own doc: "node-addressed, not path-addressed") and are
/// resolved against the folded worktree baseline the queue would author against; `Unresolved` is a
/// real answer for one of those, not a defect -- RFC 140 §4 requires it be reported, never turned
/// into a refusal of the whole enumeration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueuedPathResolution {
    /// A repository-relative path, read from the payload or resolved against the baseline.
    Path(String),
    /// A node-addressed operation whose node id is not live in the folded baseline -- hex-encoded,
    /// matching the format this project already uses for key material (`prikk_hash::to_hex`).
    Unresolved {
        /// Hex-encoded node id that failed to resolve.
        node_id: String,
    },
}

/// One operation inside a queued patch (RFC 140): a stable, lowercase-hyphenated kind label (the
/// same idiom as [`WorktreeChangeKind::as_str`]) plus the path(s) it affects, in payload order.
/// Every kind reports exactly one path except `rename-path`, which reports two:
/// `[old_path, new_path]`.
///
/// `#[non_exhaustive]` (RFC 147 §3c): a report type consumers read, never one they construct -- it is
/// not an input to any public function and every construction in this workspace is inside the
/// defining crate. It gained a field at 0.38.0, which was breaking then; this is what keeps the next
/// one from being.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedOperationEntry {
    /// Stable kind label: `create-file`, `delete-node`, `edit-text`, `rename-path`,
    /// `change-perm`, `create-symlink`, or `replace-binary`.
    pub kind: &'static str,
    /// The path(s) this operation affects, in payload order.
    pub paths: Vec<QueuedPathResolution>,
    /// What this operation carries beyond kind and paths -- RFC 144 §4o.6a's honesty invariant,
    /// the same mechanism `ShowOperationContent` already uses: `RenamePath` cannot be
    /// **constructed** without its asserting AUTHOR key id, so the signer is guaranteed present in
    /// every value that reaches a renderer.
    ///
    /// **The guarantee is construction-enforced, not render-enforced, and the difference matters.**
    /// `kind` remains a stable public string, so a renderer *can* read `kind == "rename-path"` and
    /// present a rename without ever destructuring `content` -- verified by compiling exactly that.
    /// Removing `kind` would enforce it fully and is not on the table: it is an external interface
    /// (RFC 140's vocabulary, shared with `ShowOperation::kind`). So this type makes the signer
    /// impossible to *lose*, not impossible to *ignore*, and a reviewer must still check that a new
    /// rename-presenting surface reads it.
    pub content: QueuedOperationContent,
}

/// What a [`QueuedOperationEntry`] carries beyond its kind label and paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueuedOperationContent {
    /// A path rename; both endpoints are already in [`QueuedOperationEntry::paths`]. RFC 144
    /// §4o.6a: a signed `RenamePath` asserts *this signer* rewrote `old` to `new`, so the
    /// asserting signer must be recoverable in the same answer.
    RenamePath {
        /// The patch's AUTHOR signature key id -- the signer who asserted this rename.
        author_key_id: String,
    },
    /// Every other queued operation kind carries nothing beyond its label and paths today.
    Other,
}

/// One queued patch, in queue order (RFC 140).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedPatchEntry {
    /// Signed Patch object id.
    pub patch_id: ObjectId,
    /// The patch's own message, decoded exactly as `prikk log` decodes it (RFC 123): `None` when the
    /// patch carries none. RFC 142 §7a / RFC 140, on stikk's letter 011.
    pub message: Option<String>,
    /// This patch's own operations, in their own canonical (`op_seq`) order.
    pub operations: Vec<QueuedOperationEntry>,
    /// The AUTHOR key id the patch names, and what this repository can say about it (0.60.0 J-3d): `None` for a patch with no AUTHOR signature.
    pub author: Option<crate::PatchAuthor>,
}

/// Enumerate the active WAL's queued patches, in queue order, with node-addressed operations
/// resolved against the same folded-baseline derivation `commit` and `worktree-status` already use
/// (`resolve_folded_worktree_baseline`, RFC 122 §3) -- not a second derivation (RFC 140 §3).
///
/// **Called only when enumeration is actually requested** (`status --format json`): an empty
/// active WAL returns an empty list without calling that derivation at all, so the ordinary,
/// argument-less `status` path -- which never reaches this function -- keeps paying nothing new
/// (RFC 140 §5).
///
/// **A queue whose owning ref cannot be determined still enumerates.** If the active-ref metadata
/// is missing or malformed, every node-addressed operation in the queue is reported `Unresolved`
/// rather than failing the whole read -- the same principle §4 states for one bad node id inside
/// an otherwise-good baseline, extended to a queue that has no good baseline to resolve against at
/// all. Path-addressed operations (which need no resolution) are reported normally regardless.
pub fn enumerate_queued_patches(layout: &RepositoryLayout) -> Result<Vec<QueuedPatchEntry>> {
    Ok(enumerate_queue(layout)?.patches)
}

/// The queue [`enumerate_queued_patches`] lists, with the one fact about it that changes what its patches mean (0.58.0 step 0b).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueEnumeration {
    /// The queued patches, in queue order.
    pub patches: Vec<QueuedPatchEntry>,
    /// `Some(block)` when a `seal` published a Block and was stopped before it cleaned the queue: the queue is exactly that
    /// Block's patches, already sealed, and `prikk seal --allow-no-audit` finishes the cleanup. The same recognition `verify`
    /// uses for `PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING`. In that state the patches are enumerated against the Block's parent
    /// (what they were authored against), not against the tip that already holds them.
    pub already_sealed_in: Option<ObjectId>,
}

/// [`enumerate_queued_patches`], and whether the queue is already sealed ([`QueueEnumeration::already_sealed_in`]).
pub fn enumerate_queue(layout: &RepositoryLayout) -> Result<QueueEnumeration> {
    let wal = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME);
    let active_replay = wal.replay()?;
    if active_replay.records.is_empty() {
        return Ok(QueueEnumeration {
            patches: Vec::new(),
            already_sealed_in: None,
        });
    }

    let mut already_sealed_in = None;
    let resolved_state = match read_active_ref_metadata(layout)? {
        ActiveRefMetadata::Valid(owner) => {
            let snapshot = ObjectReadSnapshot::open(layout)?;
            // 0.59.0 RS2b: the sealed Block is found from the pointer, read after the snapshot opened: fresh-on-miss reader.
            let object_store = crate::refs::PointerFreshReader::over(layout, &snapshot);
            let mut text_cache = TextCache::new();
            let sealed = crate::refs::publication::queue_already_sealed(
                layout,
                &owner,
                &active_replay.records,
            )?;
            let folded = match sealed {
                // Over the Block's parent: the queue is what that Block was sealed from, so the tip (which holds it) is the wrong
                // base and replaying the queue over it reports a node that is "already live".
                Some(sealed) => {
                    already_sealed_in = Some(sealed.block);
                    crate::patch_replay::resolve_state_at_recorded_baseline(
                        layout,
                        &object_store,
                        sealed.parent,
                        u64::MAX,
                        &active_replay,
                        &mut text_cache,
                    )?
                }
                None => resolve_folded_worktree_baseline(
                    layout,
                    &object_store,
                    &owner,
                    &active_replay,
                    &mut text_cache,
                )?,
            };
            Some(folded.state)
        }
        ActiveRefMetadata::Missing | ActiveRefMetadata::Invalid(_) => None,
    };

    // 0.72.0: the retirement is read once for the whole queue; a queued patch is in no block, so none of them needs the point's walk.
    let judge = crate::author::author_retirement::RetirementJudge::open(layout)?;
    let mut entries = Vec::with_capacity(active_replay.records.len());
    for record in &active_replay.records {
        let operations = decode_patch_operations(
            &record.envelope.canonical_payload,
            record.envelope.schema_version,
        )?;
        entries.push(QueuedPatchEntry {
            author: crate::author::author_key_index::patch_author_judged(
                layout,
                &record.envelope,
                &judge,
                crate::author::author_retirement::Standing::NamedByNoBlock,
            )?,
            patch_id: record.envelope.object_id(),
            message: decode_patch_message(
                &record.envelope.canonical_payload,
                record.envelope.schema_version,
            )?,
            operations: operations
                .iter()
                .map(|operation| {
                    queued_operation_entry(&record.envelope, operation, resolved_state.as_ref())
                })
                .collect::<Result<Vec<_>>>()?,
        });
    }
    Ok(QueueEnumeration {
        patches: entries,
        already_sealed_in,
    })
}

/// One queued commit as the text of `prikk status` lists it (0.71.0 Series 1b): its patch id, its message, and how many operations it holds. Read from the patch alone: nothing is resolved
/// against a worktree baseline (the prose form pays for none; the JSON form's `enumerate_queue` does).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedCommitSummary {
    /// Signed Patch object id.
    pub patch_id: ObjectId,
    /// The patch's own message (RFC 123), `None` when it carries none.
    pub message: Option<String>,
    /// How many operations the patch holds.
    pub operation_count: usize,
}

/// The first `limit` queued commits of `replay`, oldest first, read from the patches alone. An `Err` is a patch that does not decode: the caller says so and lists nothing (`status` never fails over it).
pub fn queued_commit_summaries(
    replay: &WalReplay,
    limit: usize,
) -> Result<Vec<QueuedCommitSummary>> {
    replay
        .records
        .iter()
        .take(limit)
        .map(|record| {
            let payload = &record.envelope.canonical_payload;
            let version = record.envelope.schema_version;
            Ok(QueuedCommitSummary {
                patch_id: record.envelope.object_id(),
                message: decode_patch_message(payload, version)?,
                operation_count: decode_patch_operations(payload, version)?.len(),
            })
        })
        .collect()
}

fn queued_operation_entry(
    envelope: &ObjectEnvelope,
    operation: &DecodedPatchOperation,
    resolved_state: Option<&NodeLifecycleState>,
) -> Result<QueuedOperationEntry> {
    Ok(match &operation.kind {
        DecodedOperationKind::CreateFile { path, .. } => single_path("create-file", path.clone()),
        DecodedOperationKind::DeleteNode { path, .. } => single_path("delete-node", path.clone()),
        DecodedOperationKind::CreateSymlink { path, .. } => {
            single_path("create-symlink", path.clone())
        }
        DecodedOperationKind::RenamePath {
            old_path, new_path, ..
        } => QueuedOperationEntry {
            kind: "rename-path",
            paths: vec![
                QueuedPathResolution::Path(old_path.clone()),
                QueuedPathResolution::Path(new_path.clone()),
            ],
            content: QueuedOperationContent::RenamePath {
                author_key_id: require_author_key_id(envelope)?,
            },
        },
        DecodedOperationKind::EditText { node_id, .. } => {
            resolved_node_path("edit-text", *node_id, resolved_state)
        }
        DecodedOperationKind::ChangePerm { node_id, .. } => {
            resolved_node_path("change-perm", *node_id, resolved_state)
        }
        DecodedOperationKind::ReplaceBinary { node_id, .. } => {
            resolved_node_path("replace-binary", *node_id, resolved_state)
        }
    })
}

fn single_path(kind: &'static str, path: String) -> QueuedOperationEntry {
    QueuedOperationEntry {
        kind,
        paths: vec![QueuedPathResolution::Path(path)],
        content: QueuedOperationContent::Other,
    }
}

fn resolved_node_path(
    kind: &'static str,
    node_id: NodeId,
    resolved_state: Option<&NodeLifecycleState>,
) -> QueuedOperationEntry {
    let resolution = resolved_state
        .and_then(|state| state.live_node(&node_id))
        .map(|node| QueuedPathResolution::Path(node.path.as_str().to_string()))
        .unwrap_or_else(|| QueuedPathResolution::Unresolved {
            node_id: prikk_hash::to_hex(node_id.as_bytes()),
        });
    QueuedOperationEntry {
        kind,
        paths: vec![resolution],
        content: QueuedOperationContent::Other,
    }
}

#[cfg(test)]
mod tests;

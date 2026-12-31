//! Worktree-to-patch authoring.
//!
//! Turns worktree changes into a node-addressed, role-bound Ed25519 AUTHOR-signed Patch envelope
//! against a replay-derived baseline and appends it to the active WAL. The change-detection,
//! operation-mapping, minting, mode-normalization, and canonical-ordering logic lives in
//! [`node_authoring`]; signing goes through the injected [`crate::AuthorSigner`] boundary (no
//! placeholder signer). Existing paths resolve to their persisted `node_id`; fresh nodes are minted
//! in canonical create order; text edits go through the shared `text_span` module. Rename authoring
//! (RFC 144 §4o) is declaration-based, never inferred from content -- see `node_authoring`'s own
//! consumption of `rename_declaration`'s live store. Symlink authoring remains out of scope.

use prikk_error::{PrikkError, Result};
use prikk_object::ObjectId;

use crate::author::author_signing::AuthorSigner;
use crate::foundation::layout::RepositoryLayout;
use crate::node::node_id_gen::NodeIdGenerator;

mod node_authoring;

/// RFC 147 §2e: the authoring refusal rule, republished for `worktree_status` -- the only reader of
/// it outside `commit_boundary`. The module itself stays private (RFC 131 §6d.3) and `AuthorError`
/// stays `pub(in crate::commit_boundary)`; what crosses the boundary is the *decision*, already
/// rendered, so no caller outside can reconstruct or diverge from the rule.
pub(crate) use node_authoring::{
    WorktreeEntryShape, authoring_refusal_reason, non_ascii_path_needs_upgrade,
};

/// What `commit` compares each worktree file with, for `verify`'s judgement of a commit-index entry (0.64.0, C2).
pub(crate) use node_authoring::commit_baseline_blobs;
pub(crate) use node_authoring::rebuild_caches_for;
pub use node_authoring::{CachesRebuildReport, LifecycleCacheRebuildReport};
/// The read-only view of what `commit` would author, for `prikk diff` (RFC 153 §6.2). Built from `commit`'s own
/// parts inside `node_authoring`, so the private module stays private and what crosses is the result.
pub(crate) use node_authoring::{Retain, read_worktree_for_diff};

/// Result of authoring and appending a node-addressed patch from worktree changes.
///
/// `#[non_exhaustive]` (RFC 147 §3c): a report type consumers read, never one they construct -- it is
/// not an input to any public function and every construction in this workspace is inside the
/// defining crate. It gained a field at 0.38.0, which was breaking then; this is what keeps the next
/// one from being.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreePatchCommitReport {
    /// Baseline ref used to classify changes.
    pub ref_name: String,
    /// Patch object ID appended to the active WAL.
    pub patch_id: ObjectId,
    /// WAL sequence assigned to the patch envelope.
    pub wal_sequence: u64,
    /// Number of patch operations emitted.
    pub operation_count: usize,
    /// Number of Blob object references written or reused for operation payloads.
    pub referenced_blob_count: usize,
    /// Number of `EditText` operations emitted (text-file modifications).
    pub text_edit_count: usize,
    /// Operation summaries in emitted order.
    pub changes: Vec<WorktreePatchOperationSummary>,
    /// Live declarations that did not author the rename they asserted (RFC 144 §4p.2). Disclosure
    /// only -- none of these change what this commit actually authors; the contradiction case
    /// (worktree disagrees with a live declaration) refuses the whole commit instead of reaching
    /// this report at all, so it never appears here.
    pub declaration_disclosures: Vec<DeclarationDisclosure>,
    /// Unambiguous exact-content-match delete+create pairs this commit authored, that `prikk mv`
    /// could have preserved identity for (RFC 144 §4o.4). Purely a suggestion computed from what
    /// was already planned -- authors nothing, and never changes `changes` above.
    pub move_hints: MoveHints,
    /// 0.73.0 part 6: the files this commit wrote a blob for whose object is over the per-object bound (so the branch can no longer be bundled, nor the repository archived, once
    /// they are sealed). Disclosure only -- the commit is made, and nothing is refused. A file whose version before this commit was already over the bound is not listed: the
    /// branch could not be shared before, and saying so on every edit would help no one.
    pub files_too_large_to_share: Vec<FileTooLargeToShare>,
}

/// One file `commit` took in whose object is over the per-object bound ([`WorktreePatchCommitReport::files_too_large_to_share`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileTooLargeToShare {
    /// Repository-relative path.
    pub path: String,
    /// The file's size in bytes.
    pub size: u64,
    /// The per-object bound the file's object is over, in bytes.
    pub bound: u64,
    /// The largest file, in bytes, whose object is within that bound (the bound less the object's own header).
    pub largest_file_that_travels: u64,
    /// What made the file's commit too large.
    pub kind: TooLargeKind,
}

/// What made a commit's object over the per-object bound ([`FileTooLargeToShare::kind`]).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TooLargeKind {
    /// A file that was not in the project: its own object is over the bound, `size` is the file's size.
    NewFile,
    /// A binary file that was in the project, replaced by a version whose object is over the bound; `size` is the file's size. The version before was within the bound.
    ReplacedFile,
    /// A text file that was in the project, edited: the **patch** is over the bound by the text the edit carries, and `size` is the size of that text.
    TextEdit,
}

/// Summary of one generated patch operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreePatchOperationSummary {
    /// Repository-relative path.
    pub path: String,
    /// Generated operation kind.
    pub operation: WorktreePatchOperationKind,
}

/// One live declaration that resolved to something other than the rename it asserted (RFC 144
/// §4p.2: "say what a declaration became" -- every resolution here is correct, and was already
/// correct before this disclosure existed; only the silence about it was the defect).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclarationDisclosure {
    /// The declaration's own source path.
    pub old_path: String,
    /// The declaration's own destination path.
    pub new_path: String,
    /// What actually happened to it.
    pub resolution: DeclarationDisclosureReason,
}

/// Why a live declaration did not author the rename it asserted.
///
/// `#[non_exhaustive]` from RFC 147 §2g, which added a reason: the next one is then not a break.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeclarationDisclosureReason {
    /// `old_path` was never a tracked baseline node -- there was no node to rename.
    NeverTracked,
    /// The destination is absent from the worktree because it was deleted -- recorded as a plain
    /// deletion of `old_path`, not a rename.
    DestinationDeleted,
    /// A directory stands at the destination, so it is not a file at that path -- recorded as a plain
    /// deletion of `old_path` (RFC 147 §2g ruling 2). Its own reason so the disclosure names the real
    /// cause rather than calling the directory ignored.
    DestinationIsDirectory,
    /// The destination is absent from `commit`'s own worktree view because `.prikkignore` excludes
    /// it -- recorded as a plain deletion of `old_path`, the same as an outright deletion, since the
    /// node left the tracked set either way.
    DestinationIgnored,
}

impl DeclarationDisclosureReason {
    /// Stable, human-readable explanation -- the tail of the one-line disclosure the CLI prints.
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::NeverTracked => "source was never a tracked node; there was no node to rename",
            Self::DestinationDeleted => "destination is gone; recorded as a deletion, not a rename",
            Self::DestinationIsDirectory => {
                "destination is a directory; recorded as a deletion, not a rename"
            }
            Self::DestinationIgnored => {
                "destination is ignored; recorded as a deletion, not a rename"
            }
        }
    }
}

/// RFC 144 §4o.4: above this many unambiguous move-hint candidates in one commit, `commit` reports
/// [`MoveHints::Summary`] (one line naming the count) instead of [`MoveHints::Pairs`] (one line per
/// pair) -- a wall of hints is noise. A small number, chosen to comfortably cover an ordinary
/// handful of renamed files while still catching a genuine mass reorganisation; not derived from
/// any measurement, and free to move without any compatibility concern -- this is presentation
/// only, never part of authored history.
pub const MOVE_HINT_SUMMARY_THRESHOLD: usize = 5;

/// One unambiguous move candidate `commit` may hint at (RFC 144 §4o.4): a deleted path's baseline
/// content and a created path's new content are byte-identical, and each side has exactly one such
/// path in this commit. Authors nothing -- purely a suggestion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveHintCandidate {
    /// The deleted path whose baseline content matched.
    pub old_path: String,
    /// The created path whose new content matched.
    pub new_path: String,
}

/// What `commit` should report about this commit's own move-hint candidates (RFC 144 §4o.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveHints {
    /// No unambiguous move candidate in this commit.
    None,
    /// One line per candidate, at or below [`MOVE_HINT_SUMMARY_THRESHOLD`].
    Pairs(Vec<MoveHintCandidate>),
    /// More than [`MOVE_HINT_SUMMARY_THRESHOLD`] candidates -- the count, not the pairs.
    Summary {
        /// How many unambiguous candidates were found.
        count: usize,
    },
}

/// Generated operation kind for CLI/reporting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorktreePatchOperationKind {
    /// A new file will be represented as `CreateFile`.
    CreateFile,
    /// A missing tracked file will be represented as `DeleteFile`.
    DeleteFile,
    /// A modified tracked file will be represented as `ReplaceBinary`.
    ReplaceBinary,
    /// A modified UTF-8 text file is represented as an arbitrary-span `EditText`.
    EditText,
    /// A regular file whose normalized mode changed is represented as `ChangePerm`.
    ChangePerm,
    /// A declared move (RFC 144 §4o) is represented as `RenamePath`. `path` on the report carries
    /// both sides as `"old_path -> new_path"`, since a rename is the one kind this report's
    /// single-path summary shape must describe two paths for.
    RenamePath,
}

impl WorktreePatchOperationKind {
    /// Stable CLI label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CreateFile => "create-file",
            Self::DeleteFile => "delete-file",
            Self::ReplaceBinary => "replace-binary",
            Self::EditText => "edit-text",
            Self::ChangePerm => "change-perm",
            Self::RenamePath => "rename-path",
        }
    }
}

/// DC-57 default hard block on active (queued, unsealed) patches — NFR-PERF-02's default 1000,
/// overridable per invocation via `PRIKK_ACTIVE_PATCH_LIMIT` at the CLI boundary, never persisted.
pub const DEFAULT_ACTIVE_PATCH_LIMIT: usize = 1000;

/// DC-57 (NFR-PERF-02): true when the active WAL already holds `active_patch_limit` or more queued
/// patches, so appending one more must be refused. "Active patches" has exactly one definition — the
/// active WAL's record count — and this is the one comparison every authoring path
/// (`node_authoring.rs::author_inner`, `active.rs::ActiveSession::append_patch`) calls, rather than
/// each reimplementing it. `>=`, not `>`: once the queue already holds the limit, no more may join it.
/// RFC 131 §6d.2: narrowed to `commit_boundary` — every caller is `active` or `worktree_patch`'s own
/// `node_authoring`, both under this parent, and grouping under a shared parent is what makes this
/// narrower visibility expressible at all.
#[must_use]
pub(in crate::commit_boundary) const fn active_patch_limit_exceeded(
    current_count: usize,
    active_patch_limit: usize,
) -> bool {
    current_count >= active_patch_limit
}

#[cfg(test)]
mod threshold_tests {
    use super::active_patch_limit_exceeded;

    /// DC-57 criterion 5: the literal boundary values named in the RFC, tested directly against the
    /// one shared comparison — this is the pure-arithmetic half of the boundary proof; the
    /// integration half (proving it is actually wired into `author_inner` before any write, with a
    /// small scaled limit) lives in `worktree_patch/tests.rs`.
    #[test]
    fn boundary_values_match_the_rfc() {
        assert!(!active_patch_limit_exceeded(799, 800));
        assert!(active_patch_limit_exceeded(800, 800));
        assert!(!active_patch_limit_exceeded(999, 1000));
        assert!(active_patch_limit_exceeded(1000, 1000));
        assert!(active_patch_limit_exceeded(1001, 1000));
    }
}

/// Options for authoring a node-addressed patch from worktree changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorktreePatchCommitOptions {
    /// Retained for API compatibility. Existing-node `NodeKind` is now authoritative for the
    /// modified-file mapping (text files author `EditText`, binary files author `ReplaceBinary`),
    /// so this flag no longer drives kind selection and is a no-op.
    pub prefer_text_edits: bool,
    /// DC-57 (NFR-PERF-02): the active-patch count — the active WAL's record count, the one
    /// definition every authoring path uses — must be strictly less than this before `author_inner`
    /// does anything else. Defaults to [`DEFAULT_ACTIVE_PATCH_LIMIT`]; the CLI overrides it from
    /// `PRIKK_ACTIVE_PATCH_LIMIT`, failing closed on a malformed value rather than silently keeping
    /// the default.
    pub active_patch_limit: usize,
}

impl WorktreePatchCommitOptions {
    /// Default options (kind-driven mapping; `prefer_text_edits` is a no-op, see the field).
    #[must_use]
    pub const fn file_level() -> Self {
        Self {
            prefer_text_edits: false,
            active_patch_limit: DEFAULT_ACTIVE_PATCH_LIMIT,
        }
    }

    /// Options with `prefer_text_edits` set; retained for API compatibility (no-op, see the field).
    #[must_use]
    pub const fn prefer_text_edits() -> Self {
        Self {
            prefer_text_edits: true,
            active_patch_limit: DEFAULT_ACTIVE_PATCH_LIMIT,
        }
    }

    /// Override the active-patch hard-block limit (DC-57). The CLI calls this with a value parsed
    /// from `PRIKK_ACTIVE_PATCH_LIMIT`; everything else keeps the default.
    #[must_use]
    pub const fn with_active_patch_limit(mut self, limit: usize) -> Self {
        self.active_patch_limit = limit;
        self
    }
}

impl Default for WorktreePatchCommitOptions {
    fn default() -> Self {
        Self::file_level()
    }
}

/// Author a node-addressed patch from worktree changes against the replay-derived baseline, sign it
/// with a real role-bound Ed25519 AUTHOR signature from the injected `signer`, and append it to the
/// active WAL (DC-09 Phase 4.4a, R1). Existing paths resolve to their persisted `node_id`; fresh
/// nodes are minted through the production `NodeIdGenerator`; text edits go through the shared
/// `text_span` module. There is no placeholder signing path.
pub fn commit_worktree_changes_signed(
    layout: &RepositoryLayout,
    ref_name: &str,
    message: &str,
    options: WorktreePatchCommitOptions,
    signer: &impl AuthorSigner,
) -> Result<WorktreePatchCommitReport> {
    layout.require_current_format()?;
    let mut generator = NodeIdGenerator::production();
    node_authoring::author_worktree_patch(
        layout,
        ref_name,
        message,
        options,
        &mut generator,
        signer,
        None,
    )
}

/// [`commit_worktree_changes_signed`] for a caller that already holds the default active lock. `commit` takes it before it reads the
/// current branch (0.64.0 Series 2d C1), so a switch cannot move the pointer between that read and the queued patch.
pub fn commit_worktree_changes_signed_under_lock(
    layout: &RepositoryLayout,
    lock: &crate::lock::ActiveLock,
    ref_name: &str,
    message: &str,
    options: WorktreePatchCommitOptions,
    signer: &impl AuthorSigner,
) -> Result<WorktreePatchCommitReport> {
    layout.require_current_format()?;
    let mut generator = NodeIdGenerator::production();
    node_authoring::author_worktree_patch(
        layout,
        ref_name,
        message,
        options,
        &mut generator,
        signer,
        Some(lock),
    )
}

/// Test-only entry that injects a deterministic node-id generator and an explicit signer so authoring
/// is reproducible.
#[cfg(test)]
pub(in crate::commit_boundary) fn commit_worktree_changes_with_generator<S, A>(
    layout: &RepositoryLayout,
    ref_name: &str,
    message: &str,
    options: WorktreePatchCommitOptions,
    generator: &mut NodeIdGenerator<S>,
    signer: &A,
) -> Result<WorktreePatchCommitReport>
where
    S: crate::node::node_id_gen::NodeIdEntropySource,
    A: AuthorSigner,
{
    node_authoring::author_worktree_patch(
        layout, ref_name, message, options, generator, signer, None,
    )
}

/// Assign a contiguous `op_seq` (1-based) for the operation at `index`. Used by node-addressed
/// worktree authoring.
pub(in crate::commit_boundary) fn next_op_seq(index: usize) -> Result<u32> {
    let next = index
        .checked_add(1)
        .ok_or_else(|| PrikkError::CanonicalEncoding("operation count overflow".to_string()))?;
    u32::try_from(next)
        .map_err(|_| PrikkError::CanonicalEncoding("operation count exceeds u32".to_string()))
}

#[cfg(test)]
mod tests;

// Repository mutation is implemented on Linux, macOS and Windows (`platform-support.md`); tests that
// need a Linux-only, Unix-only or directory-sync mechanism carry their own narrower gate.
#[cfg(test)]
mod ref_name_once_per_session_tests;

#[cfg(test)]
mod step1_merged_decode_tests;

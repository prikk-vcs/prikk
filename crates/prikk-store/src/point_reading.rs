//! Reading a point of history (RFC 157): the present leaf paths at a point, and one file's content there.
//!
//! **One replay, one entry.** Both readers take a resolved [`Point`], replay it once -- the same anchor and the same
//! blocks after it as `checkout --patch-plan`'s read-only replay, **without reading the anchor's files up front** (0.66.0
//! Series 3, [`crate::patch_replay::replay_point_lazily_for_read`]) -- and describe each file through
//! [`described`], whose text/binary decision is [`crate::patch_replay::classify_kind`] -- the
//! classification `checkout`'s content report makes (`entry_of` is the same description of an eagerly replayed file). A
//! listing and a single file's metadata therefore cannot disagree. `cat` reads the one file it prints; `tree` reads each
//! file it lists, for its size, and lets it go. A checkpoint copy a call needs and cannot read costs that call the
//! shortcut, not the answer ([`over_point_files`]).
//!
//! An upper-layer module (RFC 149): an operation built on replay and the point resolver.

use prikk_error::{PrikkError, Result};
use prikk_object::ObjectId;

use crate::foundation::layout::RepositoryLayout;
use crate::patch_replay::{
    LazyPointEntry, LazyPointState, ManifestEncoding, ReplayManifestEntry, SnapshotAnchorFallback,
    classify_manifest_entry, replay_point_lazily_for_read, replay_point_whole_for_read,
};
use crate::point::Point;

/// What a listed path is (RFC 157 §3's `kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PointEntryKind {
    /// A regular file.
    File,
}

impl PointEntryKind {
    /// The `kind` value in `tree-listing-v1` and `path-content-v1`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
        }
    }
}

/// How a file's content is encoded (RFC 157 §3's `encoding`): checkout's own classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PointEntryEncoding {
    /// A text file: its content is reconstructed by replay and has no stored object of its own.
    Text,
    /// A binary file, stored as a blob.
    Binary,
}

impl PointEntryEncoding {
    /// The `encoding` value in `tree-listing-v1` and `path-content-v1`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Binary => "binary",
        }
    }
}

/// One present leaf path at a point (RFC 157 §3, one `tree-listing-v1` entry).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PointEntry {
    /// Repository-relative path.
    pub path: String,
    /// What the path is.
    pub kind: PointEntryKind,
    /// Text or binary.
    pub encoding: PointEntryEncoding,
    /// The full file mode, as `checkout` reports it (`33188`, `33261`).
    pub mode: u32,
    /// The exact size, in bytes, of the content at the point -- reconstructed for text.
    pub size: u64,
    /// The stored blob id, **for a binary file only**. Never for text, even when a checkpoint happens to
    /// store that content, so the listing does not change with snapshot cadence.
    pub content_id: Option<ObjectId>,
}

/// The present leaf paths at a point (RFC 157 §3, `tree-listing-v1`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TreeListing {
    /// The point exactly as named: a ref name, or a block id.
    pub point: String,
    /// The Block listed, or `None` for an unpublished current branch, which lists nothing.
    pub target_block_id: Option<ObjectId>,
    /// The `--prefix` exactly as given.
    pub prefix: Option<String>,
    /// Entries in canonical path order.
    pub entries: Vec<PointEntry>,
}

/// Describe one replayed file. The one place an entry's metadata is decided (module doc).
pub(crate) fn entry_of(entry: &ReplayManifestEntry) -> Result<PointEntry> {
    described(
        entry.path.as_str(),
        classify_manifest_entry(entry),
        entry.mode,
        entry.bytes.len() as u64,
    )
}

/// [`entry_of`] for a file the replay did not read (`cat` and `tree`, 0.66.0 Series 3): the same description, from the same function, with the size the
/// caller measured from the bytes it read.
fn entry_of_lazy(entry: &LazyPointEntry, size: u64) -> Result<PointEntry> {
    described(entry.path.as_str(), entry.encoding(), entry.mode, size)
}

fn described(path: &str, encoding: ManifestEncoding, mode: u32, size: u64) -> Result<PointEntry> {
    let (encoding, content_id) = match encoding {
        ManifestEncoding::Text => (PointEntryEncoding::Text, None),
        ManifestEncoding::Binary(blob_id) => (PointEntryEncoding::Binary, Some(blob_id)),
        ManifestEncoding::Opaque => {
            return Err(PrikkError::Integrity(format!(
                "{path} has no text or binary kind after replay"
            )));
        }
    };
    Ok(PointEntry {
        path: path.to_string(),
        kind: PointEntryKind::File,
        encoding,
        mode,
        size,
        content_id,
    })
}

/// Do `call` over a point's files, read as `call` asks for them. **Where a checkpoint copy `call` needs cannot be read, the checkpoint is
/// unusable for this call** (0.66.0 Series 3 fix 1): `call` is done again over every file read as `checkout`'s read-only report reads them,
/// which names the block it could not use and replays the whole history. A failure that is not a checkpoint file's is returned as it is.
fn over_point_files<T, E: From<PrikkError>>(
    layout: &RepositoryLayout,
    point: &Point,
    call: impl Fn(&LazyPointState) -> std::result::Result<T, E>,
) -> std::result::Result<(T, Option<SnapshotAnchorFallback>), E> {
    let (state, fallback) = replay_point_lazily_for_read(layout, point)?;
    let answer = call(&state);
    if !state.a_checkpoint_file_failed() {
        return Ok((answer?, fallback));
    }
    drop((answer, state));
    let (state, fallback) = replay_point_whole_for_read(layout, point)?;
    Ok((call(&state)?, fallback))
}

/// Whether `path` lies at or under `prefix`, by **whole path components**: `src` matches `src` and
/// `src/main.rs`, never `srcx/a`. `prefix` carries no trailing `/`.
fn under_prefix(path: &str, prefix: &str) -> bool {
    path == prefix
        || path
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// A `--prefix` as the component path it names: one trailing `/` is dropped (`src/` names `src`).
///
/// # Errors
///
/// `InvalidName` when what remains is not a valid repository-relative path.
pub fn parse_tree_prefix(prefix: &str) -> Result<String> {
    let trimmed = prefix.strip_suffix('/').unwrap_or(prefix);
    Ok(crate::path::RepoPath::parse(trimmed)?.as_str().to_string())
}

/// **List the present leaf paths at a point** (RFC 157 §3): one anchored replay, whole-tree whatever
/// `prefix` is, then the entries at or under `prefix` by whole path components. The snapshot this
/// read-only report could not anchor at, if any, is returned beside it (RFC 136 §10.3b.4).
///
/// # Errors
///
/// The replay fails -- an unsupported operation anywhere in the chain fails the whole call, never a
/// partial listing (RFC 140 §7b) -- or `prefix` is not a valid path.
pub fn list_tree_at_point_reporting_anchor(
    layout: &RepositoryLayout,
    point: &Point,
    prefix: Option<&str>,
) -> Result<(TreeListing, Option<SnapshotAnchorFallback>)> {
    let component_prefix = prefix.map(parse_tree_prefix).transpose()?;
    let (entries, fallback) =
        over_point_files(layout, point, |state| -> Result<Vec<PointEntry>> {
            let mut entries = Vec::new();
            for entry in &state.entries {
                if component_prefix
                    .as_deref()
                    .is_some_and(|prefix| !under_prefix(entry.path.as_str(), prefix))
                {
                    continue;
                }
                // **One file at a time** (0.66.0 Series 3, R): its size is in the record that holds its bytes (a binary Blob's `declared_size`;
                // a text file's is reconstructed), so the file is read -- validated as every read is -- measured and dropped. A file the
                // replay already read is measured where it is.
                let size = state.bytes_of(entry)?.len() as u64;
                entries.push(entry_of_lazy(entry, size)?);
            }
            Ok(entries)
        })?;
    Ok((
        TreeListing {
            point: point.name.clone(),
            target_block_id: Some(point.block_id),
            prefix: prefix.map(str::to_string),
            entries,
        },
        fallback,
    ))
}

/// One file's content at a point (RFC 157 §4), with the same metadata one [`TreeListing`] entry carries.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PathContent {
    /// The point exactly as named.
    pub point: String,
    /// The Block read.
    pub target_block_id: ObjectId,
    /// The path's own entry: the same description `tree` lists for this path, from the same code.
    pub entry: PointEntry,
    /// The content at the point: a text file's reconstructed bytes, or a binary file's stored bytes.
    pub bytes: Vec<u8>,
}

/// Which of the two caller-fixable conditions [`read_path_at_point_reporting_anchor`] raised itself
/// (0.57.0 step 3, S4). Carried beside the ordinary error so `cat --format json` classifies a refusal from
/// the raise site, never from the message text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PathReadRefusalKind {
    /// The path is not a file present at the point (a directory prefix is not a file either).
    PathNotFound,
    /// The path's content is above the caller's `--max-bytes` bound.
    OverMaxBytes,
}

/// [`read_path_at_point_reporting_anchor`]'s error: the ordinary error, with a classification when the raise
/// site already knows one. `kind: None` is any other failure (the replay's own), which the caller classifies
/// by `error`'s variant. Its `Display` is `error`'s, unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PathReadError {
    /// The refusal kind, when the raise site knows it.
    pub kind: Option<PathReadRefusalKind>,
    /// The ordinary error.
    pub error: PrikkError,
    /// For [`PathReadRefusalKind::OverMaxBytes`]: the file's byte count (the `size` of `tree` and `show`), which the message names (0.60.0 J-1b).
    pub size: Option<u64>,
}

impl PathReadError {
    fn classified(kind: PathReadRefusalKind, error: PrikkError) -> Self {
        Self {
            kind: Some(kind),
            error,
            size: None,
        }
    }
}

impl std::fmt::Display for PathReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.error, f)
    }
}

impl std::error::Error for PathReadError {}

impl From<PrikkError> for PathReadError {
    fn from(error: PrikkError) -> Self {
        Self {
            kind: None,
            error,
            size: None,
        }
    }
}

impl From<PathReadError> for PrikkError {
    fn from(value: PathReadError) -> Self {
        value.error
    }
}

/// **Read one path's content at a point** (RFC 157 §4): one anchored replay, the path's own entry, and its
/// bytes -- **fully resolved before the caller writes anything**.
///
/// `max_bytes` is the caller's all-or-nothing bound (§4): content above it refuses, naming the size and the
/// bound, **before** any byte is handed back, so a caller that writes only what it receives cannot write a
/// partial file. The size compared is the entry's own exact size, which for a binary file is its stored
/// content's length and for a text file is the replay's reconstruction.
///
/// # Errors
///
/// `Precondition` when the path is not present at the point (a directory prefix is not a file, and is
/// refused the same way) or exceeds `max_bytes`; the replay's own failures otherwise -- an unsupported
/// operation, or a missing or non-recomputing blob, fails the whole call (RFC 157 §5a).
pub fn read_path_at_point_reporting_anchor(
    layout: &RepositoryLayout,
    point: &Point,
    path: &str,
    max_bytes: Option<u64>,
) -> std::result::Result<(PathContent, Option<SnapshotAnchorFallback>), PathReadError> {
    let ((bytes, entry), fallback) = over_point_files(
        layout,
        point,
        |state| -> std::result::Result<(Vec<u8>, PointEntry), PathReadError> {
            let found = state
                .entries
                .iter()
                .find(|entry| entry.path.as_str() == path)
                .ok_or_else(|| {
                    PathReadError::classified(
                        PathReadRefusalKind::PathNotFound,
                        PrikkError::Precondition(format!(
                            "path {path} does not exist at {}",
                            point.name
                        )),
                    )
                })?;
            // **The one file `cat` prints is the one it reads** (0.66.0 Series 3, R).
            let bytes = state.bytes_of(found)?.into_owned();
            let entry = entry_of_lazy(found, bytes.len() as u64)?;
            Ok((bytes, entry))
        },
    )?;
    if let Some(bound) = max_bytes {
        if entry.size > bound {
            let mut error = PathReadError::classified(
                PathReadRefusalKind::OverMaxBytes,
                PrikkError::Precondition(format!(
                    "{path} is {} bytes at {}, above the --max-bytes bound of {bound}; nothing was written",
                    entry.size, point.name
                )),
            );
            error.size = Some(entry.size);
            return Err(error);
        }
    }
    Ok((
        PathContent {
            point: point.name.clone(),
            target_block_id: point.block_id,
            bytes,
            entry,
        },
        fallback,
    ))
}

/// The listing of an **unpublished current branch** (RFC 157 §3: a fresh repository lists nothing, with
/// exit 0 -- the refusal sweep's implicit-branch rule). An explicit absent ref refuses instead; that is
/// the caller's decision, made through [`crate::ref_resolution::require_existing_ref`].
#[must_use]
pub fn unpublished_branch_tree_listing(branch: &str, prefix: Option<&str>) -> TreeListing {
    TreeListing {
        point: branch.to_string(),
        target_block_id: None,
        prefix: prefix.map(str::to_string),
        entries: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::under_prefix;

    #[test]
    fn a_prefix_matches_whole_components_only() {
        assert!(under_prefix("src/main.rs", "src"));
        assert!(under_prefix("src", "src"));
        assert!(under_prefix("src/a/b.rs", "src/a"));
        assert!(!under_prefix("srcx/a", "src"));
        assert!(!under_prefix("src.rs", "src"));
        assert!(!under_prefix("sr", "src"));
    }
}

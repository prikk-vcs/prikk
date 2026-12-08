//! A point's files as `cat` and `tree` read them (0.66.0 Series 3, R): the anchored read-only replay with the anchor's files left
//! unread until a reader asks. Split out of `patch_replay.rs` (size-check); see [`LazyPointState`].

use std::collections::BTreeMap;

use prikk_error::{PrikkError, Result};
use prikk_object::{NodeKind, ObjectId};

use super::read::single_parent_chain;
use super::{ManifestEncoding, SnapshotAnchorFallback, anchor, apply, classify_kind};
use crate::foundation::layout::RepositoryLayout;
use crate::object_store::ObjectReadSnapshot;
use crate::path::RepoPath;
use crate::point::Point;

/// A point's files **as `cat` and `tree` read them** (0.66.0 Series 3, R): the same anchor and the same replay of the blocks after it as
/// [`super::replay_point_for_read_only_report`], but a file's bytes are read **when a reader asks for them**, not all at once. The anchor's manifest is validated
/// as there (container, state root, every Blob named stored); each file read goes through [`crate::snapshot::read_snapshot_file_bytes`], the read the eager
/// loader makes. A file an operation after the anchor names is read by the replay (`anchor::load_files_named_by`); every other file is read only by the
/// reader that prints it.
///
/// **A checkpoint file the call needs and cannot read makes the checkpoint unusable for that call** (fix 1): the replay's own read does that
/// itself (`anchor::replay_chain`); a reader's read marks it here ([`Self::a_checkpoint_file_failed`]), and the reader does its call again over
/// [`replay_point_whole_for_read`].
pub(crate) struct LazyPointState {
    reader: ObjectReadSnapshot,
    pending_block: Option<ObjectId>,
    checkpoint_file_failed: std::cell::Cell<bool>,
    /// Every live file, in canonical path order.
    pub(crate) entries: Vec<LazyPointEntry>,
}

/// One live file at a point: what the replay knows of it, and its bytes **if the replay already read them**.
pub(crate) struct LazyPointEntry {
    pub(crate) path: RepoPath,
    pub(crate) mode: u32,
    pub(crate) kind: NodeKind,
    /// The Blob the replay says holds this file's current content. Read for a binary file only.
    pub(crate) blob_id: ObjectId,
    loaded: Option<Vec<u8>>,
}

impl LazyPointEntry {
    /// Test-only: whether the replay read this file's bytes.
    #[cfg(test)]
    pub(crate) fn is_loaded(&self) -> bool {
        self.loaded.is_some()
    }

    /// The entry's classification, by [`classify_kind`], the function every other reader of a replayed file uses.
    pub(crate) fn encoding(&self) -> ManifestEncoding {
        classify_kind(
            Some(self.kind),
            (self.kind == NodeKind::BinaryFile).then_some(self.blob_id),
        )
    }
}

impl LazyPointState {
    /// Whether a read by [`Self::bytes_of`] failed: the checkpoint is then unusable for the call that made it.
    pub(crate) fn a_checkpoint_file_failed(&self) -> bool {
        self.checkpoint_file_failed.get()
    }

    /// `entry`'s bytes: those the replay already read, or read now (and handed back to be dropped, not kept).
    pub(crate) fn bytes_of<'a>(
        &self,
        entry: &'a LazyPointEntry,
    ) -> Result<std::borrow::Cow<'a, [u8]>> {
        if let Some(bytes) = &entry.loaded {
            return Ok(std::borrow::Cow::Borrowed(bytes.as_slice()));
        }
        let block_id = self.pending_block.ok_or_else(|| {
            PrikkError::Integrity("a pending file has no anchor block".to_string())
        })?;
        crate::snapshot::read_snapshot_file_bytes(
            &self.reader,
            block_id,
            entry.path.as_str(),
            entry.blob_id,
            entry.kind,
        )
        .map(std::borrow::Cow::Owned)
        .inspect_err(|_| self.checkpoint_file_failed.set(true))
    }
}

/// [`super::replay_point_for_read_only_report`] without reading the files that nothing after the anchor names (see [`LazyPointState`]).
pub(crate) fn replay_point_lazily_for_read(
    layout: &RepositoryLayout,
    point: &Point,
) -> Result<(LazyPointState, Option<SnapshotAnchorFallback>)> {
    replay_point_for_read(layout, point, anchor::Anchoring::ReadOnlyReportLazy)
}

/// The same state with every file read, as [`super::replay_point_for_read_only_report`] reads it -- what a reader does its call over after a
/// checkpoint file failed it (see [`LazyPointState`]). That replay finds the same failure, so it returns the finding and replays from genesis.
pub(crate) fn replay_point_whole_for_read(
    layout: &RepositoryLayout,
    point: &Point,
) -> Result<(LazyPointState, Option<SnapshotAnchorFallback>)> {
    replay_point_for_read(layout, point, anchor::Anchoring::ReadOnlyReport)
}

fn replay_point_for_read(
    layout: &RepositoryLayout,
    point: &Point,
    anchoring: anchor::Anchoring<'_>,
) -> Result<(LazyPointState, Option<SnapshotAnchorFallback>)> {
    let reader = ObjectReadSnapshot::open(layout)?;
    let block_ids = single_parent_chain(&reader, point.block_id)?;
    let mut chain = anchor::replay_chain(&reader, &block_ids, anchoring)?;
    let live_by_path: BTreeMap<&str, &apply::ReplayLiveNode> = chain
        .live_nodes
        .values()
        .map(|node| (node.path.as_str(), node))
        .collect();
    let mut paths: Vec<&String> = chain.files.keys().chain(chain.pending.keys()).collect();
    paths.sort();
    let mut entries = Vec::with_capacity(paths.len());
    for path in paths {
        let live = live_by_path.get(path.as_str()).copied().ok_or_else(|| {
            PrikkError::Integrity(format!("replayed path {path} has no live node"))
        })?;
        entries.push((path.clone(), live.mode, live.kind, live.blob_id));
    }
    drop(live_by_path);
    let mut listed = Vec::with_capacity(entries.len());
    for (path, mode, kind, blob_id) in entries {
        listed.push(LazyPointEntry {
            path: RepoPath::parse(&path)?,
            mode,
            kind,
            blob_id,
            loaded: chain.files.remove(&path),
        });
    }
    let fallback = chain.fallback.take();
    Ok((
        LazyPointState {
            reader,
            pending_block: chain.pending_block,
            checkpoint_file_failed: std::cell::Cell::new(false),
            entries: listed,
        },
        fallback,
    ))
}

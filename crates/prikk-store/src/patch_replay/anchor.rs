//! Anchored replay for read-only reports (RFC 136 increment 2a: §10.3c ruling 1, §10.3a ruling 5,
//! §10.3b.4).
//!
//! A read-only report may start at the nearest block whose snapshot passes the loader, seeding files
//! and live nodes from it and replaying only the blocks after it. The snapshot supplies **state only**.
//! Every field that is a function of history -- the patch and operation counts, the kinds applied, and
//! the files history deleted -- is computed over the **whole** chain by decoding the anchor and every
//! block before it, never by applying them and never from the snapshot.
//!
//! **Who may anchor.** [`Anchoring`] is an explicit argument to [`replay_chain`], with no default. A
//! worktree write (`checkout --patch-materialize`, `--patch-materialize-delete`, `branch switch`) and
//! rollback preview pass [`Anchoring::Never`] through `replay_supported_patch_chain`; only the
//! read-only reports pass [`Anchoring::ReadOnlyReport`], and a source-scan test pins which files may
//! name it (`every_read_only_anchor_caller_is_a_read_only_report`). State from a snapshot must not
//! reach the worktree before increment 2b's replay-verified anchor exists (§10.3c ruling 2).
//!
//! **A snapshot that fails the loader** is never trusted and never silently skipped: the replay falls
//! back to genesis and returns the finding, which the caller prints on stderr naming `prikk verify`.

use std::collections::{BTreeMap, BTreeSet};

use prikk_error::Result;
use prikk_object::{NodeId, ObjectId};

use super::apply::ReplayLiveNode;
use super::decode::{
    DecodedDeletePreimage, DecodedOperationKind, DecodedPatchOperation,
    applied_operation_kind_label, decode_patch_operations, ensure_apply_supported,
};
use super::read::{read_block, read_patch, replay_state_from_snapshot};
use super::{PatchReplayDeletedFile, apply_operation_sequence};
use crate::ObjectReader;
pub use crate::anchor_fallback::SnapshotAnchorFallback;
use crate::anchor_trust::{Admission, AnchorSite, AnchorTrust, MAX_ANCHOR_DISTANCE};
use crate::path::RepoPath;
use crate::snapshot::{
    PendingSnapshotFile, SnapshotFile, load_block_snapshot, pending_files_from_manifest,
    read_snapshot_file_bytes, snapshot_files_from_manifest, validate_snapshot_manifest,
};

/// Whether a replay may start at a snapshot. There is no default: every caller states it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Anchoring<'a> {
    /// Replay every block from genesis. Rollback preview.
    Never,
    /// A read-only report: may start at the nearest snapshot that passes the loader.
    ReadOnlyReport,
    /// [`Anchoring::ReadOnlyReport`], **without reading the anchor's files** (0.66.0 Series 3, R): the same anchor, the same manifest validation
    /// (container, state root, every named Blob stored), the files left pending in [`ChainReplay::pending`] and read one at a time by the reader that
    /// prints them -- or by the replay itself, for a file an operation after the anchor names (see [`load_files_named_by`]). `cat` and `tree` only.
    ReadOnlyReportLazy,
    /// A worktree write (RFC 136 §10.3c ruling 2, increment 2b, and RFC 159 §8.2): may start only at a snapshot that
    /// **the anchor-trust function admits** -- in this repository's replay-verified record, signed by an adopted
    /// maintainer key, passing the loader, and at most 63 blocks back. A snapshot on a block it does not admit is
    /// skipped; a recorded one whose manifest or signature fails is named and the replay runs from genesis.
    VerifiedWorktreeWrite(&'a AnchorTrust),
    /// `prikk extract`'s own site, under [`AnchorSite::Extract`] -- **not** `extract`'s own production
    /// anchoring (0.54.0 step 3 Part 2): `extract` never holds a point's files resident (streaming,
    /// `patch_replay::extract`'s own module doc), so it cannot use this variant in production, which
    /// seeds `ChainReplay.files` fully materialized the same as every other `Anchoring` variant. This
    /// exists only so `patch_replay::extract`'s own parallel, independent admission search
    /// (never materializing a file) can be **cross-checked** against the identical, already-proven
    /// mechanism every other verified site shares, under `extract`'s own site name -- confirmed by
    /// `patch_replay::extract::tests`, never reached by the shipped binary.
    #[cfg(test)]
    VerifiedExtract(&'a AnchorTrust),
}

/// The replayed chain: state, the whole chain's history fields, and any fallback.
pub(crate) struct ChainReplay {
    /// The files read so far, by path. **Every live file** unless the replay was lazy ([`Anchoring::ReadOnlyReportLazy`]).
    pub(crate) files: BTreeMap<String, Vec<u8>>,
    /// Live files whose bytes have not been read (lazy replays only; empty otherwise), by path: what the anchor's manifest says of them.
    pub(crate) pending: BTreeMap<String, PendingSnapshotFile>,
    /// The anchor's block, which a pending file's read names in its refusals.
    pub(crate) pending_block: Option<ObjectId>,
    pub(crate) live_nodes: BTreeMap<NodeId, ReplayLiveNode>,
    pub(crate) deleted_files: BTreeMap<String, PatchReplayDeletedFile>,
    pub(crate) patch_count: usize,
    pub(crate) applied_operation_count: usize,
    pub(crate) applied_operation_kinds: BTreeSet<&'static str>,
    pub(crate) fallback: Option<SnapshotAnchorFallback>,
    /// Blocks whose patches were applied operation by operation: the whole chain from genesis, or only
    /// those after the anchor. What an anchor saves, counted.
    pub(crate) replayed_block_count: usize,
    /// DC-78 v2: the content of deleted files whose preimage Blob a caller asked for. Empty unless
    /// [`replay_chain_capturing`] was given ids, and never filled for blocks an anchor skipped --
    /// their bytes were never replayed. [`super::derive_deleted_content`] handles that.
    pub(crate) capture: super::apply::DeletedContentCapture,
}

/// Replay `block_ids` (oldest first, as `single_parent_chain` returns them).
pub(crate) fn replay_chain(
    reader: &impl ObjectReader,
    block_ids: &[ObjectId],
    anchoring: Anchoring<'_>,
) -> Result<ChainReplay> {
    replay_chain_capturing(
        reader,
        block_ids,
        anchoring,
        super::apply::DeletedContentCapture::default(),
    )
}

/// [`replay_chain`], recording the content of any deletion whose preimage Blob `capture` wants.
pub(crate) fn replay_chain_capturing(
    reader: &impl ObjectReader,
    block_ids: &[ObjectId],
    anchoring: Anchoring<'_>,
    capture: super::apply::DeletedContentCapture,
) -> Result<ChainReplay> {
    let mut chain = ChainReplay {
        files: BTreeMap::new(),
        pending: BTreeMap::new(),
        pending_block: None,
        live_nodes: BTreeMap::new(),
        deleted_files: BTreeMap::new(),
        patch_count: 0,
        applied_operation_count: 0,
        applied_operation_kinds: BTreeSet::new(),
        fallback: None,
        replayed_block_count: 0,
        capture,
    };
    let mut lazy_seed = None;
    let (anchor, fallback) = match anchoring {
        Anchoring::Never => (None, None),
        Anchoring::ReadOnlyReport => find_anchor(reader, block_ids, None)?,
        Anchoring::ReadOnlyReportLazy => {
            let (found, fallback) = find_anchor_lazily(reader, block_ids)?;
            match found {
                Some((index, block_id, pending)) => {
                    lazy_seed = Some((block_id, pending));
                    (Some((index, Vec::new())), fallback)
                }
                None => (None, fallback),
            }
        }
        Anchoring::VerifiedWorktreeWrite(trust) => {
            find_anchor(reader, block_ids, Some((trust, AnchorSite::WorktreeWrite)))?
        }
        #[cfg(test)]
        Anchoring::VerifiedExtract(trust) => {
            find_anchor(reader, block_ids, Some((trust, AnchorSite::Extract)))?
        }
    };
    chain.fallback = fallback;
    let replay_from = match anchor {
        Some((index, snapshot)) => {
            let history = block_ids.get(..=index).unwrap_or_default();
            decode_history(reader, history, &mut chain)?;
            let (files, live_nodes) = replay_state_from_snapshot(snapshot);
            chain.files = files;
            chain.live_nodes = live_nodes;
            if let Some((block_id, pending)) = lazy_seed {
                chain.pending_block = Some(block_id);
                for file in pending {
                    chain.live_nodes.insert(
                        file.node_id,
                        ReplayLiveNode {
                            path: file.path.clone(),
                            kind: file.kind,
                            mode: file.mode,
                            blob_id: file.blob_id,
                        },
                    );
                    chain.pending.insert(file.path.clone(), file);
                }
            }
            index + 1
        }
        None => 0,
    };
    let replayed = block_ids.get(replay_from..).unwrap_or_default();
    chain.replayed_block_count = replayed.len();
    for block_id in replayed {
        let block = read_block(reader, *block_id)?;
        for patch_id in block.patch_ids {
            let patch = read_patch(reader, patch_id)?;
            let operations =
                decode_patch_operations(&patch.canonical_payload, patch.schema_version)?;
            // **A checkpoint file this replay needs and cannot read makes the checkpoint unusable for this call** (0.66.0 Series 3
            // fix 1): the same replay again as [`Anchoring::ReadOnlyReport`], which reads every file, finds the failure, names the
            // block and replays from genesis -- its result and its words, not a copy of them. Only `load_files_named_by`'s own reads
            // can fail here; it consults nothing but the checkpoint's files.
            if load_files_named_by(reader, &mut chain, &operations).is_err() {
                return replay_chain_capturing(
                    reader,
                    block_ids,
                    Anchoring::ReadOnlyReport,
                    chain.capture,
                );
            }
            let (count, kinds) = apply_operation_sequence(
                reader,
                &mut chain.files,
                &mut chain.live_nodes,
                &mut chain.deleted_files,
                &mut chain.capture,
                operations,
            )?;
            chain.applied_operation_count += count;
            chain.applied_operation_kinds.extend(kinds);
            chain.patch_count += 1;
        }
    }
    Ok(chain)
}

/// The nearest snapshot on the chain that may be used, with its index; or, when the nearest candidate fails, no
/// anchor and the finding.
///
/// **A read-only report** (`trust` is `None`) uses the nearest snapshot that passes the loader (§10.3c ruling 1).
/// **A verified caller** (`trust` is `Some((trust, site))`) uses the nearest one the anchor-trust function admits for
/// its own `site`: candidates it finds not usable are skipped silently, back to the distance bound (an older one is
/// farther still); a *recorded* candidate whose manifest or signature fails ends the search with the finding.
/// `site` is threaded through from the caller (0.54.0 step 3 Part 2) rather than hardcoded here, so a worktree write
/// and `extract` -- the identical rule, two different callers -- each count and control their own site
/// (`anchor_trust.rs`'s own top-of-file doc: "which site consulted it is a name").
#[allow(clippy::type_complexity)]
fn find_anchor(
    reader: &impl ObjectReader,
    block_ids: &[ObjectId],
    trust: Option<(&AnchorTrust, AnchorSite)>,
) -> Result<(
    Option<(usize, Vec<SnapshotFile>)>,
    Option<SnapshotAnchorFallback>,
)> {
    #[cfg(test)]
    if ANCHORING_SUPPRESSED.with(std::cell::Cell::get) {
        return Ok((None, None));
    }
    for (index, block_id) in block_ids.iter().enumerate().rev() {
        let block = read_block(reader, *block_id)?;
        if block.snapshot_blob_ref.is_none() {
            continue;
        }
        if let Some((trust, site)) = trust {
            let distance = block_ids.len() - 1 - index;
            match trust.admit(reader, *block_id, distance, site) {
                Admission::Usable(manifest) => {
                    // A snapshot was loaded (a candidate the function did not admit was skipped without being read).
                    #[cfg(test)]
                    SNAPSHOT_ANCHOR_LOADS.with(|loads| loads.set(loads.get() + 1));
                    return Ok(
                        match snapshot_files_from_manifest(reader, *block_id, manifest) {
                            Ok(files) => (Some((index, files)), None),
                            Err(err) => (
                                None,
                                Some(SnapshotAnchorFallback::for_state(
                                    *block_id,
                                    err.to_string(),
                                )),
                            ),
                        },
                    );
                }
                Admission::NotUsable(_) if distance > MAX_ANCHOR_DISTANCE => {
                    return Ok((None, None));
                }
                Admission::NotUsable(_) => continue,
                Admission::Signal(finding) => {
                    #[cfg(test)]
                    SNAPSHOT_ANCHOR_LOADS.with(|loads| loads.set(loads.get() + 1));
                    return Ok((
                        None,
                        Some(SnapshotAnchorFallback::for_state(*block_id, finding)),
                    ));
                }
            }
        }
        #[cfg(test)]
        SNAPSHOT_ANCHOR_LOADS.with(|loads| loads.set(loads.get() + 1));
        match load_block_snapshot(reader, *block_id, &block) {
            Ok(Some(snapshot)) => return Ok((Some((index, snapshot)), None)),
            Ok(None) => continue,
            Err(err) => {
                return Ok((
                    None,
                    Some(SnapshotAnchorFallback::for_report(
                        *block_id,
                        err.to_string(),
                    )),
                ));
            }
        }
    }
    Ok((None, None))
}

/// [`find_anchor`] for a read-only report that reads no file (0.66.0 Series 3, R): the same search, the same candidate (the nearest block carrying a
/// snapshot), the same validation of its manifest (`validate_snapshot_manifest`: the container, the manifest recomputing to the block's state root, every
/// Blob it names stored) and the same refusal of a symlink entry -- but the files' bytes are not read. A candidate that fails any of those is a fallback
/// named for the report, as it is there. **What it does not do is read each file's Blob**: a Blob that is stored but whose bytes do not recompute is found
/// where the file is read, not here -- by the replay or by the reader, and either then does the whole call as [`Anchoring::ReadOnlyReport`] does it.
#[allow(clippy::type_complexity)]
fn find_anchor_lazily(
    reader: &impl ObjectReader,
    block_ids: &[ObjectId],
) -> Result<(
    Option<(usize, ObjectId, Vec<PendingSnapshotFile>)>,
    Option<SnapshotAnchorFallback>,
)> {
    #[cfg(test)]
    if ANCHORING_SUPPRESSED.with(std::cell::Cell::get) {
        return Ok((None, None));
    }
    for (index, block_id) in block_ids.iter().enumerate().rev() {
        let block = read_block(reader, *block_id)?;
        if block.snapshot_blob_ref.is_none() {
            continue;
        }
        #[cfg(test)]
        SNAPSHOT_ANCHOR_LOADS.with(|loads| loads.set(loads.get() + 1));
        let found = validate_snapshot_manifest(reader, *block_id, &block).and_then(|manifest| {
            manifest
                .map(|m| pending_files_from_manifest(*block_id, m))
                .transpose()
        });
        match found {
            Ok(Some(pending)) => return Ok((Some((index, *block_id, pending)), None)),
            Ok(None) => continue,
            Err(err) => {
                return Ok((
                    None,
                    Some(SnapshotAnchorFallback::for_report(
                        *block_id,
                        err.to_string(),
                    )),
                ));
            }
        }
    }
    Ok((None, None))
}

/// **The one rule of a lazy replay: an operation sees every file it names read.** Before `operations` (one patch's) are applied, each pending file
/// they name is read -- by path (`CreateFile`, `DeleteNode`, both paths of a `RenamePath`) or by the node they address (`EditText`, `ReplaceBinary`,
/// the node's current path) -- so `apply` finds exactly the state it would have found had every file been read, for every file it consults: the
/// existence tests (`CreateFile` onto an occupied path, a rename onto one), the preimage checks, the text a span edit lands in. A file no operation
/// names is never read here. `ChangePerm` addresses a node and reads no bytes, so it names no file.
fn load_files_named_by(
    reader: &impl ObjectReader,
    chain: &mut ChainReplay,
    operations: &[DecodedPatchOperation],
) -> Result<()> {
    if chain.pending.is_empty() {
        return Ok(());
    }
    for operation in operations {
        match &operation.kind {
            DecodedOperationKind::CreateFile { path, .. }
            | DecodedOperationKind::DeleteNode { path, .. } => {
                load_pending_file(reader, chain, path)?
            }
            DecodedOperationKind::EditText { node_id, .. }
            | DecodedOperationKind::ReplaceBinary { node_id, .. } => {
                if let Some(path) = chain.live_nodes.get(node_id).map(|live| live.path.clone()) {
                    load_pending_file(reader, chain, &path)?;
                }
            }
            DecodedOperationKind::RenamePath {
                node_id,
                old_path,
                new_path,
            } => {
                if let Some(path) = chain.live_nodes.get(node_id).map(|live| live.path.clone()) {
                    load_pending_file(reader, chain, &path)?;
                }
                load_pending_file(reader, chain, old_path)?;
                load_pending_file(reader, chain, new_path)?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// Read `path`'s file if it is pending: [`read_snapshot_file_bytes`], the read the eager loader makes.
pub(crate) fn load_pending_file(
    reader: &impl ObjectReader,
    chain: &mut ChainReplay,
    path: &str,
) -> Result<()> {
    let Some(file) = chain.pending.remove(path) else {
        return Ok(());
    };
    let block_id = chain.pending_block.ok_or_else(|| {
        prikk_error::PrikkError::Integrity("a pending file has no anchor block".to_string())
    })?;
    let bytes = read_snapshot_file_bytes(reader, block_id, &file.path, file.blob_id, file.kind)?;
    chain.files.insert(file.path, bytes);
    Ok(())
}

/// The history fields of `blocks` -- the anchor and everything before it -- by decoding, never by
/// applying: the same counts, kinds and `deleted_files` rules `apply_operation_sequence` follows. A
/// `DeleteNode` of a file records the deleted path; a later `CreateFile` at that path removes it
/// (`apply.rs`); a rename touches neither. An operation replay refuses is refused here too.
fn decode_history(
    reader: &impl ObjectReader,
    blocks: &[ObjectId],
    chain: &mut ChainReplay,
) -> Result<()> {
    for block_id in blocks {
        let block = read_block(reader, *block_id)?;
        for patch_id in block.patch_ids {
            let patch = read_patch(reader, patch_id)?;
            for operation in
                decode_patch_operations(&patch.canonical_payload, patch.schema_version)?
            {
                ensure_apply_supported(&operation)?;
                chain
                    .applied_operation_kinds
                    .insert(applied_operation_kind_label(&operation.kind));
                chain.applied_operation_count += 1;
                match operation.kind {
                    DecodedOperationKind::DeleteNode {
                        path,
                        preimage:
                            DecodedDeletePreimage::File {
                                old_node_kind,
                                old_blob_id,
                                old_mode,
                            },
                        ..
                    } => {
                        let deleted = PatchReplayDeletedFile {
                            path: RepoPath::parse(&path)?,
                            old_blob_id,
                            old_node_kind,
                            old_mode,
                        };
                        chain.deleted_files.insert(path, deleted);
                    }
                    DecodedOperationKind::CreateFile { path, .. } => {
                        chain.deleted_files.remove(&path);
                    }
                    _ => {}
                }
            }
            chain.patch_count += 1;
        }
    }
    Ok(())
}

#[cfg(test)]
std::thread_local! {
    static ANCHORING_SUPPRESSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SNAPSHOT_ANCHOR_LOADS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Test-only: run `body` with anchoring suppressed on this thread, so a test can compare every
/// anchored report with the same report replayed from genesis. `cfg(test)`, like
/// `without_checkpoints_for_test`.
#[cfg(test)]
pub(crate) fn without_anchoring_for_test<T>(body: impl FnOnce() -> T) -> T {
    ANCHORING_SUPPRESSED.with(|flag| flag.set(true));
    let result = body();
    ANCHORING_SUPPRESSED.with(|flag| flag.set(false));
    result
}

/// Test-only: how many snapshots this thread's anchor searches have loaded.
#[cfg(test)]
pub(crate) fn snapshot_anchor_loads_for_test() -> usize {
    SNAPSHOT_ANCHOR_LOADS.with(std::cell::Cell::get)
}

#[cfg(test)]
mod tests;

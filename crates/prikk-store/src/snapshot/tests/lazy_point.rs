//! 0.66.0 Series 3, R: `cat` reads the one file it prints, and `tree` holds one file at a time.
//!
//! The lazy replay of a point (`replay_point_lazily_for_read`) is the eager one (`replay_point_for_read_only_report`) with the anchor's
//! files left unread until a reader asks. These tests hold the two together and count the reads:
//!
//! 1. **Agreement.** Over a history with an anchor and blocks after it that delete, rename, change the mode of and create files, the lazy
//!    state describes every file at every point exactly as the eager manifest does -- path, mode, classification, and bytes.
//! 2. **The reads.** `cat` of an untouched file reads that file and the files the blocks after the anchor name -- not every file of the
//!    anchor. `tree --prefix` reads only the listed files (and those same files).
//! 3. **The anchor's checks stand.** A manifest that does not recompute to its block's state root is
//!    not an anchor: the replay falls back to genesis and names the block, as the eager replay does.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use prikk_error::PrikkError;
use prikk_object::{
    ChangePerm, DeleteNode, DeleteNodePreimage, NodeId, NodeKind, ObjectId, OperationKind,
    RenamePath,
};

use super::readers::{Chain, Snapshot, create, operation};
use crate::patch_replay::{
    classify_manifest_entry, replay_point_for_read_only_report, replay_point_lazily_for_read,
};
use crate::point::{Point, PointKind};
use crate::snapshot::snapshot_file_reads_for_test;
use crate::test_gates::test_support::{text_entry, unique_temp_dir};
use crate::{
    RepositoryLayout, SnapshotManifest, list_tree_at_point_reporting_anchor,
    read_path_at_point_reporting_anchor,
};

const SEEDS: [u8; 6] = [0x60, 0x61, 0x62, 0x63, 0x64, 0x65];

struct History {
    blocks: Vec<ObjectId>,
}

/// Block 1 creates `f0..f5` and carries a snapshot of all six. Block 2 (no snapshot) deletes `f1`, renames `f2` to `g2` and changes `f3`'s
/// mode. Block 3 creates `f6`. So after the anchor: `f1` and `f2` are named by an operation that reads bytes (a deletion's preimage check, a
/// rename's move); `f3`'s mode change reads none; `f0`, `f4`, `f5` are named by nothing.
fn publish(layout: &RepositoryLayout) -> prikk_error::Result<History> {
    let mut chain = Chain::new(layout);
    let mut blobs = Vec::new();
    for index in 0..6_u8 {
        blobs.push(chain.blob(format!("content of f{index}\n").as_bytes())?);
    }
    let mut blocks = Vec::new();
    let creates = (0..6_u8)
        .map(|index| {
            create(
                u32::from(index) + 1,
                &format!("f{index}"),
                SEEDS[usize::from(index)],
                blobs[usize::from(index)],
            )
        })
        .collect();
    let snapshot = Snapshot::Entries(
        (0..6_u8)
            .map(|index| {
                text_entry(
                    &format!("f{index}"),
                    SEEDS[usize::from(index)],
                    blobs[usize::from(index)],
                )
            })
            .collect::<prikk_error::Result<Vec<_>>>()?,
    );
    chain.seal(creates, snapshot)?;
    blocks.extend(chain.tip);
    chain.seal(
        vec![
            operation(
                1,
                OperationKind::DeleteNode(DeleteNode {
                    path: "f1".to_string(),
                    node_id: NodeId::from_bytes([SEEDS[1]; 32]),
                    old_node_kind: NodeKind::TextFile,
                    preimage: DeleteNodePreimage::File {
                        old_blob_id: blobs[1],
                        old_mode: 0o100644,
                    },
                }),
            ),
            operation(
                2,
                OperationKind::RenamePath(RenamePath {
                    node_id: NodeId::from_bytes([SEEDS[2]; 32]),
                    old_path: "f2".to_string(),
                    new_path: "g2".to_string(),
                }),
            ),
            operation(
                3,
                OperationKind::ChangePerm(ChangePerm {
                    node_id: NodeId::from_bytes([SEEDS[3]; 32]),
                    old_mode: 0o100644,
                    new_mode: 0o100755,
                }),
            ),
        ],
        Snapshot::None,
    )?;
    blocks.extend(chain.tip);
    let seven = chain.blob(b"content of f6\n")?;
    chain.seal(vec![create(1, "f6", 0x66, seven)], Snapshot::None)?;
    blocks.extend(chain.tip);
    Ok(History { blocks })
}

fn point(block_id: ObjectId) -> Point {
    Point {
        name: block_id.to_string(),
        kind: PointKind::Block,
        block_id,
    }
}

/// Control 1: at every point of the history, the lazy state lists the eager manifest's files with the eager manifest's mode, classification and
/// bytes -- the bytes by [`LazyPointState::bytes_of`], whether the replay read them or not.
#[test]
fn the_lazy_state_describes_every_file_as_the_eager_manifest_does() -> prikk_error::Result<()> {
    let root = unique_temp_dir("lazy-point-agrees");
    let layout = RepositoryLayout::init(root.clone())?;
    let history = publish(&layout)?;
    for block_id in &history.blocks {
        let point = point(*block_id);
        let (eager, eager_fallback) = replay_point_for_read_only_report(&layout, &point)?;
        let (lazy, lazy_fallback) = replay_point_lazily_for_read(&layout, &point)?;
        assert_eq!(eager_fallback, None);
        assert_eq!(lazy_fallback, None);
        assert_eq!(lazy.entries.len(), eager.manifest.files.len());
        for (lazy_entry, eager_entry) in lazy.entries.iter().zip(&eager.manifest.files) {
            assert_eq!(lazy_entry.path, eager_entry.path);
            assert_eq!(
                lazy_entry.mode,
                eager_entry.mode,
                "{}",
                eager_entry.path.as_str()
            );
            assert_eq!(
                lazy_entry.encoding(),
                classify_manifest_entry(eager_entry),
                "{}",
                eager_entry.path.as_str()
            );
            assert_eq!(
                lazy.bytes_of(lazy_entry)?.as_ref(),
                eager_entry.bytes.as_slice(),
                "{}",
                eager_entry.path.as_str()
            );
        }
    }
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// Control 2: the reads. At the tip the anchor is block 1 (six files); blocks 2 and 3 name `f1` (deleted) and `f2` (renamed), which the replay
/// reads, and create `f6`, which `CreateFile` reads as it always did. `cat f4` therefore reads `f1`, `f2` and `f4`: **three of the anchor's
/// six**, where the eager loader read all six. `cat f3` (only its mode changed) and `cat g2` (already read by the rename) read as few.
///
/// **Red control:** make the lazy seed read every file (`load_pending_file` over all of `chain.pending`) and these counts rise to six.
#[test]
fn cat_reads_the_one_file_it_prints_and_the_files_the_later_blocks_name() -> prikk_error::Result<()>
{
    let root = unique_temp_dir("lazy-point-cat-reads");
    let layout = RepositoryLayout::init(root.clone())?;
    let history = publish(&layout)?;
    let tip = point(history.blocks[2]);

    let reads_for = |path: &str| -> prikk_error::Result<(usize, Vec<u8>)> {
        let before = snapshot_file_reads_for_test();
        let (content, fallback) = read_path_at_point_reporting_anchor(&layout, &tip, path, None)
            .map_err(PrikkError::from)?;
        assert_eq!(fallback, None);
        Ok((snapshot_file_reads_for_test() - before, content.bytes))
    };
    assert_eq!(reads_for("f4")?, (3, b"content of f4\n".to_vec()));
    assert_eq!(reads_for("f0")?, (3, b"content of f0\n".to_vec()));
    assert_eq!(reads_for("f3")?, (3, b"content of f3\n".to_vec()));
    assert_eq!(reads_for("g2")?, (2, b"content of f2\n".to_vec()));
    // The file the third block created is the replay's own read (`CreateFile`), not the anchor's: it adds no snapshot-file read of its own.
    assert_eq!(reads_for("f6")?, (2, b"content of f6\n".to_vec()));

    // At the anchor itself nothing is named after it: one file read, of six.
    let anchor = point(history.blocks[0]);
    let before = snapshot_file_reads_for_test();
    let (content, _) = read_path_at_point_reporting_anchor(&layout, &anchor, "f5", None)
        .map_err(PrikkError::from)?;
    assert_eq!(content.bytes, b"content of f5\n");
    assert_eq!(snapshot_file_reads_for_test() - before, 1);
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// Control 3: `tree` reads only what it lists. A prefix naming one file reads that file and the two the later blocks name; a prefix naming
/// nothing reads only those two; the whole tree reads every anchor file once.
#[test]
fn tree_reads_only_the_files_it_lists() -> prikk_error::Result<()> {
    let root = unique_temp_dir("lazy-point-tree-reads");
    let layout = RepositoryLayout::init(root.clone())?;
    let history = publish(&layout)?;
    let tip = point(history.blocks[2]);
    let reads_for = |prefix: Option<&str>| -> prikk_error::Result<(usize, usize)> {
        let before = snapshot_file_reads_for_test();
        let (listing, fallback) = list_tree_at_point_reporting_anchor(&layout, &tip, prefix)?;
        assert_eq!(fallback, None);
        Ok((
            snapshot_file_reads_for_test() - before,
            listing.entries.len(),
        ))
    };
    assert_eq!(reads_for(Some("f4"))?, (3, 1));
    assert_eq!(reads_for(Some("nothing"))?, (2, 0));
    assert_eq!(
        reads_for(None)?,
        (6, 6),
        "f0, f3, f4, f5 by the listing; f1, f2 by the replay"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// Control 4: the lazy replay keeps only the files the later blocks named. After the replay, exactly `f2` (moved to `g2`) is held --
/// `f1` was deleted -- and none of the anchor's other files is.
#[test]
fn the_replay_holds_only_what_the_later_blocks_named() -> prikk_error::Result<()> {
    let root = unique_temp_dir("lazy-point-holds");
    let layout = RepositoryLayout::init(root.clone())?;
    let history = publish(&layout)?;
    let (lazy, _) = replay_point_lazily_for_read(&layout, &point(history.blocks[2]))?;
    let held: Vec<&str> = lazy
        .entries
        .iter()
        .filter(|entry| entry.is_loaded())
        .map(|entry| entry.path.as_str())
        .collect();
    assert_eq!(
        held,
        vec!["f6", "g2"],
        "f6 by its own CreateFile, g2 by the rename"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// Control 5: the anchor's state-root check stands. A manifest that decodes but does not recompute to its block's state root is no anchor
/// (`validate_snapshot_manifest`): the lazy replay falls back to genesis, names the block with the eager replay's own words, and lists what the
/// eager replay lists. The manifest is validated whole -- every entry, its root -- before any file is read.
///
/// **Red control:** delete the `recomputed_state_root` comparison in `validate_snapshot_manifest` and this goes red, as does the eager twin
/// (`a_tampered_manifest_changes_no_replay_output...`).
#[test]
fn a_manifest_that_does_not_recompute_is_no_anchor_for_the_lazy_replay() -> prikk_error::Result<()>
{
    let root = unique_temp_dir("lazy-point-tampered-manifest");
    let layout = RepositoryLayout::init(root.clone())?;
    let mut chain = Chain::new(&layout);
    let a = chain.blob(b"a\n")?;
    let mut content = SnapshotManifest {
        entries: vec![text_entry("a.txt", 0xA1, a)?],
    }
    .encode()?;
    if let Some(last) = content.last_mut() {
        *last ^= 0x01;
    }
    chain.seal(
        vec![create(1, "a.txt", 0xA1, a)],
        Snapshot::Content(content),
    )?;
    let tip = chain
        .tip
        .ok_or_else(|| PrikkError::Integrity("no block".to_string()))?;
    let point = point(tip);
    let (eager, eager_fallback) = replay_point_for_read_only_report(&layout, &point)?;
    let (lazy, lazy_fallback) = replay_point_lazily_for_read(&layout, &point)?;
    let eager_fallback = eager_fallback
        .ok_or_else(|| PrikkError::Integrity("eager did not fall back".to_string()))?;
    let lazy_fallback =
        lazy_fallback.ok_or_else(|| PrikkError::Integrity("lazy did not fall back".to_string()))?;
    assert_eq!(lazy_fallback.block_id, tip);
    assert_eq!(lazy_fallback.to_string(), eager_fallback.to_string());
    assert!(
        lazy_fallback
            .to_string()
            .contains("snapshot manifest does not recompute to its block's state root"),
        "{lazy_fallback}"
    );
    assert_eq!(lazy.entries.len(), eager.manifest.files.len());
    assert_eq!(lazy.bytes_of(&lazy.entries[0])?.as_ref(), b"a\n");
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// A Root block with no patches whose snapshot is `entries`, the state root being the manifest's own: the shape a lying-but-recomputing snapshot has
/// (RFC 136 increment 2b §0). The blocks of `lazy_point`'s other tests are real histories; this one lets an entry name what the store does not hold, or
/// hold a Blob of a kind the entry does not record.
fn publish_block_with_manifest(
    layout: &RepositoryLayout,
    entries: Vec<crate::StateRootEntry>,
) -> prikk_error::Result<ObjectId> {
    use crate::test_gates::test_support::{signed_block_with_state_root, write_snapshot};
    use crate::{FileObjectStore, ObjectWriter};
    let mut store = FileObjectStore::new(layout.clone());
    let manifest = SnapshotManifest {
        entries: entries.clone(),
    };
    let state_root = manifest.recomputed_state_root()?;
    let snapshot = write_snapshot(&mut store, entries, state_root)?;
    let block = signed_block_with_state_root(
        prikk_object::BlockKind::Root,
        Vec::new(),
        Vec::new(),
        Some(snapshot),
        state_root,
    );
    store.write_object(&block)
}

fn unwritten_text_blob_id(content: &[u8]) -> prikk_error::Result<ObjectId> {
    use prikk_object::{BlobKind, BlobPayload, CanonicalEncode, ObjectEnvelope, ObjectType};
    Ok(ObjectEnvelope::unsigned(
        ObjectType::Blob,
        1,
        BlobPayload::new(BlobKind::Text, content.to_vec()).to_canonical_bytes()?,
    )
    .object_id())
}

/// Control 6: a manifest that names a Blob the store does not hold is no anchor -- checked against the index, no file read
/// (`validate_snapshot_manifest`). The lazy replay falls back to genesis and names the block, as the eager one does; it does **not** hand out the
/// manifest's other files as if the snapshot were sound.
///
/// **Red control:** delete the `has_object` loop in `validate_snapshot_manifest` and this goes red (the lazy replay then anchors, and the missing
/// Blob is found only when that file is read).
#[test]
fn a_manifest_naming_an_unstored_blob_is_no_anchor() -> prikk_error::Result<()> {
    let root = unique_temp_dir("lazy-point-unstored-blob");
    let layout = RepositoryLayout::init(root.clone())?;
    let mut chain = Chain::new(&layout);
    let present = chain.blob(b"present\n")?;
    let absent = unwritten_text_blob_id(b"never stored\n")?;
    let block_id = publish_block_with_manifest(
        &layout,
        vec![
            text_entry("a.txt", 0xA1, present)?,
            text_entry("b.txt", 0xA2, absent)?,
        ],
    )?;
    let (lazy, fallback) = replay_point_lazily_for_read(&layout, &point(block_id))?;
    let fallback =
        fallback.ok_or_else(|| PrikkError::Integrity("the lazy replay anchored".to_string()))?;
    assert_eq!(fallback.block_id, block_id);
    assert!(
        fallback.to_string().contains("which is missing"),
        "{fallback}"
    );
    assert!(
        lazy.entries.is_empty(),
        "the block has no patches: genesis lists nothing"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// Control 7: a file whose Blob is not the kind its manifest entry records makes the snapshot unusable **for the call that reads that file**
/// (`read_snapshot_file_bytes`, the one read the eager loader shares; fix 1): that call does what the eager replay does -- names the block, the
/// path and both kinds in the warning, and replays the whole history -- and a call that reads only a sound sibling keeps the snapshot.
///
/// **Red control:** delete the `blob_kind != entry_kind` comparison in `read_snapshot_file_bytes` and this goes red (the entry's text bytes are
/// printed from a Blob that is not text).
#[test]
fn a_file_whose_blob_is_not_its_recorded_kind_falls_back_where_it_is_read()
-> prikk_error::Result<()> {
    use prikk_object::{BlobKind, BlobPayload, CanonicalEncode, ObjectEnvelope, ObjectType};
    let root = unique_temp_dir("lazy-point-kind-mismatch");
    let layout = RepositoryLayout::init(root.clone())?;
    let mut chain = Chain::new(&layout);
    let sound = chain.blob(b"sound\n")?;
    let binary_blob = {
        let mut store = crate::FileObjectStore::new(layout.clone());
        let mut envelope = ObjectEnvelope::unsigned(
            ObjectType::Blob,
            1,
            BlobPayload::new(BlobKind::Binary, vec![0xff, 0x00, 0x01]).to_canonical_bytes()?,
        );
        envelope.add_signature(crate::test_gates::test_support::dummy_signature())?;
        crate::ObjectWriter::write_object(&mut store, &envelope)?
    };
    let block_id = publish_block_with_manifest(
        &layout,
        vec![
            text_entry("a.txt", 0xA1, sound)?,
            // The entry records a text file; its Blob is binary.
            text_entry("b.txt", 0xA2, binary_blob)?,
        ],
    )?;
    let tip = point(block_id);
    let (content, fallback) = read_path_at_point_reporting_anchor(&layout, &tip, "a.txt", None)
        .map_err(PrikkError::from)?;
    assert_eq!(content.bytes, b"sound\n");
    assert_eq!(
        fallback, None,
        "the manifest itself is sound: the lie is found where b.txt is read"
    );

    let (eager, eager_fallback) = replay_point_for_read_only_report(&layout, &tip)?;
    let eager_fallback =
        eager_fallback.ok_or_else(|| PrikkError::Integrity("eager anchored".to_string()))?;
    let (listing, fallback) = list_tree_at_point_reporting_anchor(&layout, &tip, None)?;
    let fallback = fallback.ok_or_else(|| PrikkError::Integrity("tree anchored".to_string()))?;
    assert_eq!(fallback.to_string(), eager_fallback.to_string());
    let text = fallback.to_string();
    assert!(
        text.contains(&block_id.to_string())
            && text.contains("b.txt")
            && text.contains("TextFile")
            && text.contains("BinaryFile"),
        "{text}"
    );
    // The block has no patches, so the whole history -- the record -- holds neither file.
    assert!(eager.manifest.files.is_empty());
    assert!(listing.entries.is_empty(), "{:?}", listing.entries);
    let refused = read_path_at_point_reporting_anchor(&layout, &tip, "b.txt", None)
        .expect_err("history holds no b.txt");
    assert_eq!(refused.kind, Some(crate::PathReadRefusalKind::PathNotFound));
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// Control 8: **an operation sees every file it names, so a refusal that depends on a file being there is the refusal the eager replay gives.** A
/// block after the anchor renames `f0` onto `f1`, which the anchor holds and nothing has read: the eager replay refuses (`target path f1 is occupied
/// by another live node`), and so must the lazy one -- not rename over a file it never looked at. The block is hand-built (a state root that does not
/// matter to a replay), since no sealer would derive a root for this patch.
///
/// **Red control:** delete the `load_pending_file(reader, chain, new_path)` line of the `RenamePath` arm in `load_files_named_by`.
#[test]
fn a_rename_onto_an_unread_anchor_file_is_refused_as_the_eager_replay_refuses()
-> prikk_error::Result<()> {
    use crate::test_gates::test_support::{dummy_signature, signed_block_with_state_root};
    use prikk_object::{
        BlockKind, CanonicalEncode, ObjectEnvelope, ObjectType, PatchPayload, PatchPurpose,
    };
    let root = unique_temp_dir("lazy-point-rename-onto-pending");
    let layout = RepositoryLayout::init(root.clone())?;
    let mut chain = Chain::new(&layout);
    let blobs = [chain.blob(b"zero\n")?, chain.blob(b"one\n")?];
    chain.seal(
        vec![
            create(1, "f0", SEEDS[0], blobs[0]),
            create(2, "f1", SEEDS[1], blobs[1]),
        ],
        Snapshot::Entries(vec![
            text_entry("f0", SEEDS[0], blobs[0])?,
            text_entry("f1", SEEDS[1], blobs[1])?,
        ]),
    )?;
    let anchor = chain
        .tip
        .ok_or_else(|| PrikkError::Integrity("no block".to_string()))?;
    let payload = PatchPayload {
        operations: vec![operation(
            1,
            OperationKind::RenamePath(RenamePath {
                node_id: NodeId::from_bytes([SEEDS[0]; 32]),
                old_path: "f0".to_string(),
                new_path: "f1".to_string(),
            }),
        )],
        intent: None,
        preconditions: Vec::new(),
        purpose: PatchPurpose::Normal,
        message: None,
    };
    let mut patch = ObjectEnvelope::unsigned(ObjectType::Patch, 1, payload.to_canonical_bytes()?);
    patch.add_signature(dummy_signature())?;
    let mut store = crate::FileObjectStore::new(layout.clone());
    let patch_id = crate::ObjectWriter::write_object(&mut store, &patch)?;
    let anchor_root = {
        use crate::object_store::ObjectReader;
        let envelope = store
            .read_typed(anchor, ObjectType::Block)?
            .ok_or_else(|| PrikkError::Integrity("anchor missing".to_string()))?;
        prikk_object::BlockPayload::decode_canonical(&envelope.canonical_payload)?.state_merkle_root
    };
    let block = signed_block_with_state_root(
        BlockKind::Normal,
        vec![anchor],
        vec![patch_id],
        None,
        anchor_root,
    );
    let bad = crate::ObjectWriter::write_object(&mut store, &block)?;

    let eager = replay_point_for_read_only_report(&layout, &point(bad))
        .expect_err("the eager replay refuses a rename onto an occupied path");
    let lazy = replay_point_lazily_for_read(&layout, &point(bad))
        .err()
        .ok_or_else(|| {
            PrikkError::Integrity("the lazy replay renamed over an unread file".to_string())
        })?;
    assert!(
        eager
            .to_string()
            .contains("is occupied by another live node"),
        "{eager}"
    );
    assert_eq!(lazy.to_string(), eager.to_string());
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

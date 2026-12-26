//! 0.71.0 release preparation, F1 (the review's ruling): **the old content a file delete names is a statement that replay checks, not an object the repository must hold.** After text edits no blob was
//! ever stored for that content (DC-65). Three readers took the id for something the repository must hold -- the reachability walk, the queued-patch connectivity, and the early check of an archive's
//! first adoption and of `merge` -- and so one ordinary delete switched the archive's leave-out off for good, called a queued delete damaged, and refused a sound restore.
//!
//! Here, with the objects forged in the store (a `CreateFile` whose blob nothing holds is something no honest `commit` leaves behind):
//!
//! | what the history holds | `archive export` |
//! |---|---|
//! | a delete names a blob nothing holds | filters (`left out: 1 object(s)`), no `not filtered:` |
//! | a `CreateFile` names a blob nothing holds, and a later patch deletes that file | `not filtered:` (a real hole) |
//! | a delete names a blob a container holds and the object index lost | `not filtered:`, and the sentence names the object index |
//!
//! Each fails before the fix in the first and third rows, or holds in the second (the control that stays a failure). The end-to-end rows (restore by archive, `merge`, the queued delete) are in
//! `archive_and_bundle/f1_a_delete_names_its_old_content.rs`.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;

use super::u4_unreached_outside_version_rule::{
    fresh, maintainer, text, write_block, write_create_file_patch_with_blob, write_ref_state,
};
use crate::support;
use prikk_object::{
    BlobKind, BlobPayload, BlockKind, BlockPayload, CanonicalEncode, DeleteNode,
    DeleteNodePreimage, NodeId, NodeKind, ObjectEnvelope, ObjectId, ObjectType, Operation,
    OperationKind, PatchPayload, PatchPurpose,
};
use prikk_store::{
    Ed25519AuthorSigner, FileObjectStore, ObjectWriter, RepoPath, RepositoryLayout,
    SnapshotManifest, StateRootContent, StateRootEntry, author_signature, compute_state_root,
    maintainer_signature,
};

const INDEX_ENTRY: usize = 133;

fn blob(store: &mut FileObjectStore, bytes: &[u8]) -> ObjectId {
    let payload = BlobPayload::new(BlobKind::Text, bytes.to_vec());
    let envelope =
        ObjectEnvelope::unsigned(ObjectType::Blob, 1, payload.to_canonical_bytes().unwrap());
    store.write_object(&envelope).unwrap()
}

/// A patch that deletes the file `path` (node `node_byte`) and records `old_blob_id` as its old content.
fn write_delete_patch(
    store: &mut FileObjectStore,
    path: &str,
    node_byte: u8,
    old_blob_id: ObjectId,
) -> ObjectId {
    let author = Ed25519AuthorSigner::from_seed("u4-author", &[0x71; 32]).unwrap();
    let payload = PatchPayload {
        operations: vec![Operation {
            op_seq: 1,
            op_id: None,
            preconditions: Vec::new(),
            kind: OperationKind::DeleteNode(DeleteNode {
                path: path.to_string(),
                node_id: NodeId::from_bytes([node_byte; 32]),
                old_node_kind: NodeKind::TextFile,
                preimage: DeleteNodePreimage::File {
                    old_blob_id,
                    old_mode: 0o100_644,
                },
            }),
        }],
        intent: None,
        preconditions: Vec::new(),
        purpose: PatchPurpose::Normal,
        message: None,
    };
    let mut patch =
        ObjectEnvelope::unsigned(ObjectType::Patch, 1, payload.to_canonical_bytes().unwrap());
    let patch_id = patch.object_id();
    patch
        .add_signature(author_signature(&author, patch_id).unwrap())
        .unwrap();
    store.write_object(&patch).unwrap()
}

/// `remotes/heads/side` points at the block over `patches`, which sits on genesis (a received ref is a root of the walk, and an export of a repository with it is not refused by a local ref's state).
fn reach(repo: &Path, store: &mut FileObjectStore, genesis: ObjectId, patches: Vec<ObjectId>) {
    let block = write_block(store, genesis, patches);
    let state = write_ref_state(store, "heads/side", block);
    prikk_store::write_received_pointer_for_test(
        &RepositoryLayout::open(repo).unwrap(),
        "remotes/heads/side",
        state,
    )
    .unwrap();
}

fn export(repo: &Path) -> String {
    let archive = repo.join("f1.prepo");
    let _ = std::fs::remove_file(&archive);
    text(
        &support::prikk(repo)
            .args(["archive", "export", archive.to_str().unwrap()])
            .output()
            .unwrap(),
    )
}

#[test]
fn a_blob_only_a_delete_names_is_not_a_hole_and_the_export_filters() {
    let (repo, mut store, genesis) = fresh("f1-named-only");
    let patch = write_delete_patch(
        &mut store,
        "gone.txt",
        0x31,
        ObjectId::from_bytes([0x77; 32]),
    );
    reach(&repo, &mut store, genesis, vec![patch]);
    blob(&mut store, b"nothing reaches this\n");
    let said = export(&repo);
    assert!(
        said.contains("left out: 1 object(s)"),
        "the export filters: {said}"
    );
    assert!(
        !said.contains("not filtered:") && !said.contains("named and not held"),
        "a blob a delete only names is not a hole: {said}"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// The control that stays a failure: the blob a `CreateFile` names is lost, and the file is then deleted -- the delete names the same id, which the `CreateFile` **needs**.
#[test]
fn a_blob_a_create_file_names_stays_a_hole_even_when_a_later_delete_names_it_too() {
    let (repo, mut store, genesis) = fresh("f1-create-lost");
    let lost = ObjectId::from_bytes([0x78; 32]);
    let create = write_create_file_patch_with_blob(&mut store, "doomed.txt", 0x32, lost);
    let delete = write_delete_patch(&mut store, "doomed.txt", 0x32, lost);
    reach(&repo, &mut store, genesis, vec![create, delete]);
    blob(&mut store, b"nothing reaches this\n");
    let said = export(&repo);
    assert!(
        said.contains("not filtered:") && said.contains("is named and not held"),
        "a blob a CreateFile needs and nothing holds is a hole: {said}"
    );
    assert!(!said.contains("left out:"), "{said}");
    let _ = std::fs::remove_dir_all(&repo);
}

/// The same, with the delete in a **later block** than the `CreateFile` (another patch names the id a `CreateFile` needs).
#[test]
fn the_needed_blob_stays_a_hole_when_the_delete_is_in_a_later_patch() {
    let (repo, mut store, genesis) = fresh("f1-create-lost-later");
    let lost = ObjectId::from_bytes([0x79; 32]);
    let delete = write_delete_patch(&mut store, "doomed.txt", 0x33, lost);
    let create = write_create_file_patch_with_blob(&mut store, "doomed.txt", 0x33, lost);
    // The delete's patch is met first by whatever order the walk takes; the id is needed by the other one either way.
    reach(&repo, &mut store, genesis, vec![delete, create]);
    let said = export(&repo);
    assert!(said.contains("not filtered:"), "{said}");
    let _ = std::fs::remove_dir_all(&repo);
}

/// A delete names a blob a container holds and the object index lost: not damage to the history, but the index's loss -- the export does not filter, and says why.
#[test]
fn a_blob_a_delete_names_that_the_object_index_lost_is_said_so() {
    let (repo, mut store, genesis) = fresh("f1-index-lost");
    let content = b"held, and lost from the index\n";
    let id = {
        let payload = BlobPayload::new(BlobKind::Text, content.to_vec());
        ObjectEnvelope::unsigned(ObjectType::Blob, 1, payload.to_canonical_bytes().unwrap())
            .object_id()
    };
    let patch = write_delete_patch(&mut store, "gone.txt", 0x34, id);
    reach(&repo, &mut store, genesis, vec![patch]);
    // Written last, so that cutting the index's last entry loses exactly this one.
    assert_eq!(blob(&mut store, content), id);
    let index = repo.join(".prikk/containers/index.container");
    let bytes = std::fs::read(&index).unwrap();
    std::fs::write(&index, &bytes[..bytes.len() - INDEX_ENTRY]).unwrap();
    let said = export(&repo);
    assert!(
        said.contains("not filtered:") && said.contains("object index"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// A Block over `parent` that names `snapshot` as its checkpoint manifest (`write_block`, with a snapshot reference).
fn write_block_with_snapshot(
    store: &mut FileObjectStore,
    parent: ObjectId,
    patch_ids: Vec<ObjectId>,
    snapshot: ObjectId,
) -> ObjectId {
    let payload = BlockPayload {
        parent_block_ids: vec![parent],
        kind: BlockKind::Normal,
        patch_ids,
        state_merkle_root: compute_state_root(&[]).unwrap(),
        snapshot_blob_ref: Some(snapshot),
        mainline_parent_id: None,
        merge_baseline_block_id: None,
    };
    let mut block =
        ObjectEnvelope::unsigned(ObjectType::Block, 2, payload.to_canonical_bytes().unwrap());
    let block_id = block.object_id();
    block
        .add_signature(maintainer_signature(&maintainer(), ObjectType::Block, block_id).unwrap())
        .unwrap();
    store.write_object(&block).unwrap()
}

/// **Every id that anything but a file delete names is needed.** A checkpoint's manifest names a content blob that a delete in the same history also names: lost, it is a hole, whichever the walk meets
/// first. (Before the round-2 fix only a Patch added to the walk's needed set, so this blob read as only named and the export filtered.)
#[test]
fn a_blob_a_checkpoint_manifest_names_is_needed_even_when_a_delete_names_it_too() {
    let (repo, mut store, genesis) = fresh("f1-manifest-names-it");
    let lost = ObjectId::from_bytes([0x7a; 32]);
    let manifest = SnapshotManifest {
        entries: vec![StateRootEntry {
            path: RepoPath::parse("doomed.txt").unwrap(),
            node_id: NodeId::from_bytes([0x35; 32]),
            kind: NodeKind::TextFile,
            mode: 0o100_644,
            content: StateRootContent::Blob(lost),
        }],
    };
    let snapshot = {
        let payload = BlobPayload::new(BlobKind::Snapshot, manifest.encode().unwrap());
        let envelope =
            ObjectEnvelope::unsigned(ObjectType::Blob, 1, payload.to_canonical_bytes().unwrap());
        store.write_object(&envelope).unwrap()
    };
    // The checkpoint is in the **parent** block and the delete in its child: the walk pops the child's patch first, so the delete names the id before the manifest does -- the order in which only a
    // walk that counts what every object type names as needed gets it right.
    let checkpoint = write_block_with_snapshot(&mut store, genesis, Vec::new(), snapshot);
    let delete = write_delete_patch(&mut store, "doomed.txt", 0x35, lost);
    let block = write_block(&mut store, checkpoint, vec![delete]);
    let state = write_ref_state(&mut store, "heads/side", block);
    prikk_store::write_received_pointer_for_test(
        &RepositoryLayout::open(&repo).unwrap(),
        "remotes/heads/side",
        state,
    )
    .unwrap();
    let said = export(&repo);
    assert!(
        said.contains("not filtered:") && said.contains("is named and not held"),
        "a blob a manifest names is needed: {said}"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

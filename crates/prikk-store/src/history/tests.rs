//! History inspection tests.

use prikk_object::{
    BlockKind, BlockPayload, CanonicalEncode, MerkleRoot, ObjectEnvelope, ObjectType,
};

use crate::{
    FileObjectStore, ObjectWriter, RefPublication, RefStore, RepositoryLayout, load_ref_history,
    verify_repository,
};

use crate::test_gates::test_support::{
    maintainer_signature, rollback_patch_blob_envelope, rollback_patch_envelope,
    signed_patch_envelope, signed_patch_envelope_with_message, signed_ref_state_envelope,
    signed_ref_update_envelope, unique_temp_dir,
};

#[test]
fn history_reports_published_ref_state_chain_newest_first() {
    let root = unique_temp_dir("history-chain");
    let layout = RepositoryLayout::init(root.clone());
    assert!(layout.is_ok());
    if let Ok(layout) = layout {
        let mut object_store = FileObjectStore::new(layout.clone());
        let root_block = signed_block_envelope(BlockKind::Root, Vec::new(), Vec::new());
        let root_block_id = root_block.object_id();
        assert!(object_store.write_object(&root_block).is_ok());

        let ref_store = RefStore::new(layout.clone());
        let ref_state_1 = signed_ref_state_envelope("heads/main", None, root_block_id, 1);
        let ref_state_1_id = ref_state_1.object_id();
        let ref_update_1 =
            signed_ref_update_envelope("heads/main", None, ref_state_1_id, root_block_id, 1);
        let publication_1 = RefPublication {
            ref_name: "heads/main".to_string(),
            expected_previous_ref_state_id: None,
            ref_state: ref_state_1,
            ref_update: ref_update_1,
        };
        assert!(ref_store.publish(&publication_1).is_ok());

        let normal_block =
            signed_block_envelope(BlockKind::Normal, vec![root_block_id], Vec::new());
        let normal_block_id = normal_block.object_id();
        assert!(object_store.write_object(&normal_block).is_ok());
        let ref_state_2 =
            signed_ref_state_envelope("heads/main", Some(ref_state_1_id), normal_block_id, 2);
        let ref_state_2_id = ref_state_2.object_id();
        let ref_update_2 = signed_ref_update_envelope(
            "heads/main",
            Some(ref_state_1_id),
            ref_state_2_id,
            normal_block_id,
            2,
        );
        let publication_2 = RefPublication {
            ref_name: "heads/main".to_string(),
            expected_previous_ref_state_id: Some(ref_state_1_id),
            ref_state: ref_state_2,
            ref_update: ref_update_2,
        };
        assert!(ref_store.publish(&publication_2).is_ok());

        let history = load_ref_history(&layout, "heads/main", 20);
        assert!(history.is_ok());
        if let Ok(history) = history {
            assert_eq!(history.entries.len(), 2);
            assert_eq!(
                history.entries.first().map(|entry| entry.block_id),
                Some(normal_block_id)
            );
            assert_eq!(
                history.entries.first().map(|entry| entry.update_seq),
                Some(2)
            );
            assert_eq!(
                history.entries.get(1).map(|entry| entry.block_id),
                Some(root_block_id)
            );
            assert_eq!(
                history.entries.get(1).map(|entry| entry.block_kind),
                Some(BlockKind::Root)
            );
        }
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn history_respects_limit() {
    let root = unique_temp_dir("history-limit");
    let layout = RepositoryLayout::init(root.clone());
    assert!(layout.is_ok());
    if let Ok(layout) = layout {
        let mut object_store = FileObjectStore::new(layout.clone());
        let block = signed_block_envelope(BlockKind::Root, Vec::new(), Vec::new());
        let block_id = block.object_id();
        assert!(object_store.write_object(&block).is_ok());
        let ref_store = RefStore::new(layout.clone());
        let ref_state = signed_ref_state_envelope("heads/main", None, block_id, 1);
        let ref_state_id = ref_state.object_id();
        let ref_update = signed_ref_update_envelope("heads/main", None, ref_state_id, block_id, 1);
        let publication = RefPublication {
            ref_name: "heads/main".to_string(),
            expected_previous_ref_state_id: None,
            ref_state,
            ref_update,
        };
        assert!(ref_store.publish(&publication).is_ok());
        let history = load_ref_history(&layout, "heads/main", 0);
        assert!(history.is_ok());
        assert_eq!(history.ok().map(|value| value.entries.len()), Some(0));
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn history_and_verify_classify_sealed_rollback_block() {
    let root = unique_temp_dir("history-rollback-block");
    let layout = RepositoryLayout::init(root.clone());
    assert!(layout.is_ok());
    if let Ok(layout) = layout {
        let mut object_store = FileObjectStore::new(layout.clone());
        let rollback_patch = rollback_patch_envelope();
        let rollback_patch_id = rollback_patch.object_id();
        assert!(
            object_store
                .write_object(&rollback_patch_blob_envelope())
                .is_ok()
        );
        assert!(object_store.write_object(&rollback_patch).is_ok());

        let root = crate::derive_next_state_root(&object_store, None, &[rollback_patch_id]);
        assert!(root.is_ok());
        let block = signed_block_envelope_with_root(
            BlockKind::Root,
            Vec::new(),
            vec![rollback_patch_id],
            root.unwrap_or(MerkleRoot([0; 32])),
        );
        let block_id = block.object_id();
        assert!(object_store.write_object(&block).is_ok());

        let ref_store = RefStore::new(layout.clone());
        let ref_state = signed_ref_state_envelope("heads/main", None, block_id, 1);
        let ref_state_id = ref_state.object_id();
        let ref_update = signed_ref_update_envelope("heads/main", None, ref_state_id, block_id, 1);
        let publication = RefPublication {
            ref_name: "heads/main".to_string(),
            expected_previous_ref_state_id: None,
            ref_state,
            ref_update,
        };
        assert!(ref_store.publish(&publication).is_ok());

        let history = load_ref_history(&layout, "heads/main", 20);
        assert!(history.is_ok());
        if let Ok(history) = history {
            let entry = history.entries.first();
            assert!(entry.is_some());
            if let Some(entry) = entry {
                assert!(entry.is_rollback_block);
                assert_eq!(entry.rollback_patch_count, 1);
            }
        }

        let verification = verify_repository(&layout);
        assert!(verification.is_ok());
        if let Ok(verification) = verification {
            assert_eq!(verification.checked_rollback_blocks, Some(1));
            assert_eq!(verification.checked_sealed_rollback_patches, Some(1));
        }
    }
    let _ = std::fs::remove_dir_all(root);
}

/// RFC 123 §6/§8.4: a patch carrying a message (schema 4) surfaces it in `patch_messages`, keyed
/// by the patch's own id, with the exact text -- review v1 §4's required "the message appears"
/// assertion, at the mechanism this project's history inspection actually reads from.
#[test]
fn history_reports_a_patch_message_when_present() {
    let root = unique_temp_dir("history-patch-message-present");
    let layout = RepositoryLayout::init(root.clone());
    assert!(layout.is_ok());
    if let Ok(layout) = layout {
        let mut object_store = FileObjectStore::new(layout.clone());
        let patch = signed_patch_envelope_with_message("a real commit message");
        let patch_id = patch.object_id();
        assert!(object_store.write_object(&patch).is_ok());
        let block = signed_block_envelope(BlockKind::Root, Vec::new(), vec![patch_id]);
        let block_id = block.object_id();
        assert!(object_store.write_object(&block).is_ok());

        let ref_store = RefStore::new(layout.clone());
        let ref_state = signed_ref_state_envelope("heads/main", None, block_id, 1);
        let ref_state_id = ref_state.object_id();
        let ref_update = signed_ref_update_envelope("heads/main", None, ref_state_id, block_id, 1);
        let publication = RefPublication {
            ref_name: "heads/main".to_string(),
            expected_previous_ref_state_id: None,
            ref_state,
            ref_update,
        };
        assert!(ref_store.publish(&publication).is_ok());

        let history = load_ref_history(&layout, "heads/main", 20);
        assert!(history.is_ok());
        if let Ok(history) = history {
            let entry = history.entries.first();
            assert!(entry.is_some());
            if let Some(entry) = entry {
                assert_eq!(entry.patch_messages.len(), 1);
                if let Some(patch_message) = entry.patch_messages.first() {
                    assert_eq!(patch_message.patch_id, patch_id);
                    assert_eq!(patch_message.message, "a real commit message");
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(root);
}

/// RFC 123 §6/§8.4, the negative half review v1 §4 named as the one that matters more: a patch
/// with no message (schema 1 -- `signed_patch_envelope`'s own shape) contributes **no entry at
/// all** to `patch_messages`, never a placeholder. Absence and emptiness must never read the same
/// way; this is the test that would fail if a future change ever conflated them.
#[test]
fn history_reports_no_patch_message_for_a_patch_without_one() {
    let root = unique_temp_dir("history-patch-message-absent");
    let layout = RepositoryLayout::init(root.clone());
    assert!(layout.is_ok());
    if let Ok(layout) = layout {
        let mut object_store = FileObjectStore::new(layout.clone());
        let patch = signed_patch_envelope();
        let patch_id = patch.object_id();
        assert!(object_store.write_object(&patch).is_ok());
        let block = signed_block_envelope(BlockKind::Root, Vec::new(), vec![patch_id]);
        let block_id = block.object_id();
        assert!(object_store.write_object(&block).is_ok());

        let ref_store = RefStore::new(layout.clone());
        let ref_state = signed_ref_state_envelope("heads/main", None, block_id, 1);
        let ref_state_id = ref_state.object_id();
        let ref_update = signed_ref_update_envelope("heads/main", None, ref_state_id, block_id, 1);
        let publication = RefPublication {
            ref_name: "heads/main".to_string(),
            expected_previous_ref_state_id: None,
            ref_state,
            ref_update,
        };
        assert!(ref_store.publish(&publication).is_ok());

        let history = load_ref_history(&layout, "heads/main", 20);
        assert!(history.is_ok());
        if let Ok(history) = history {
            let entry = history.entries.first();
            assert!(entry.is_some());
            if let Some(entry) = entry {
                assert!(
                    entry.patch_messages.is_empty(),
                    "a schema-1 patch must contribute no patch_messages entry, not an empty-message one"
                );
            }
        }
    }
    let _ = std::fs::remove_dir_all(root);
}

fn signed_block_envelope(
    kind: BlockKind,
    parent_block_ids: Vec<prikk_object::ObjectId>,
    patch_ids: Vec<prikk_object::ObjectId>,
) -> ObjectEnvelope {
    signed_block_envelope_with_root(
        kind,
        parent_block_ids,
        patch_ids,
        crate::compute_state_root(&[]).unwrap_or(MerkleRoot([0_u8; 32])),
    )
}

fn signed_block_envelope_with_root(
    kind: BlockKind,
    parent_block_ids: Vec<prikk_object::ObjectId>,
    patch_ids: Vec<prikk_object::ObjectId>,
    state_merkle_root: MerkleRoot,
) -> ObjectEnvelope {
    let payload = BlockPayload {
        parent_block_ids,
        kind,
        patch_ids,
        state_merkle_root,
        snapshot_blob_ref: None,
        mainline_parent_id: None,
        merge_baseline_block_id: None,
    };
    let payload_bytes = payload.to_canonical_bytes();
    assert!(payload_bytes.is_ok());
    let mut envelope =
        ObjectEnvelope::unsigned(ObjectType::Block, 2, payload_bytes.unwrap_or_default());
    assert!(envelope.add_signature(maintainer_signature()).is_ok());
    envelope
}

/// Publish `block` as `heads/main`'s next entry and return its ref-state id.
fn publish_block(
    layout: &RepositoryLayout,
    block_id: prikk_object::ObjectId,
    previous: Option<prikk_object::ObjectId>,
    seq: u64,
) -> prikk_object::ObjectId {
    let ref_state = signed_ref_state_envelope("heads/main", previous, block_id, seq);
    let ref_state_id = ref_state.object_id();
    let ref_update =
        signed_ref_update_envelope("heads/main", previous, ref_state_id, block_id, seq);
    RefStore::new(layout.clone())
        .publish(&RefPublication {
            ref_name: "heads/main".to_string(),
            expected_previous_ref_state_id: previous,
            ref_state,
            ref_update,
        })
        .unwrap();
    ref_state_id
}

/// 0.60.0 J-2c: `truncated` is true exactly when the walk stopped with a previous RefState still to read -- at the limit, one under, one over, and `--limit 0`.
#[test]
fn truncated_is_true_exactly_when_more_entries_remain() {
    let root = unique_temp_dir("history-truncated");
    let layout = RepositoryLayout::init(root.clone()).unwrap();
    let mut store = FileObjectStore::new(layout.clone());
    let mut previous = None;
    let mut parent = None;
    for seq in 1..=3_u64 {
        let block = signed_block_envelope(
            if parent.is_none() {
                BlockKind::Root
            } else {
                BlockKind::Normal
            },
            parent.into_iter().collect(),
            Vec::new(),
        );
        let block_id = block.object_id();
        store.write_object(&block).unwrap();
        previous = Some(publish_block(&layout, block_id, previous, seq));
        parent = Some(block_id);
    }
    for (limit, listed, truncated) in [
        (3, 3, false),
        (2, 2, true),
        (4, 3, false),
        (1, 1, true),
        (0, 0, true),
    ] {
        let history = load_ref_history(&layout, "heads/main", limit).unwrap();
        assert_eq!(history.entries.len(), listed, "limit {limit}");
        assert_eq!(history.truncated, truncated, "limit {limit}");
    }
    let _ = std::fs::remove_dir_all(root);
}

/// 0.60.0 J-2c: a block with no single starting state (two parents, no mainline) has no operations -- `None`, never an empty list standing for it -- and a
/// block with one has `Some`, empty when it has no patches.
#[test]
fn a_block_with_no_single_starting_state_has_no_operations() {
    let root = unique_temp_dir("history-no-starting-state");
    let layout = RepositoryLayout::init(root.clone()).unwrap();
    let mut store = FileObjectStore::new(layout.clone());
    let first = signed_block_envelope(BlockKind::Root, Vec::new(), Vec::new());
    let first_id = first.object_id();
    store.write_object(&first).unwrap();
    // A second root, distinguishable from the first by its state root.
    let other = signed_block_envelope_with_root(
        BlockKind::Root,
        Vec::new(),
        Vec::new(),
        MerkleRoot([1_u8; 32]),
    );
    let other_id = other.object_id();
    store.write_object(&other).unwrap();
    let multi = signed_block_envelope(BlockKind::Normal, vec![first_id, other_id], Vec::new());
    let multi_id = multi.object_id();
    store.write_object(&multi).unwrap();
    let first_state = publish_block(&layout, first_id, None, 1);
    publish_block(&layout, multi_id, Some(first_state), 2);

    let history = load_ref_history(&layout, "heads/main", 10).unwrap();
    assert_eq!(history.entries.len(), 2);
    let operations = crate::load_history_operations(&layout, &history).unwrap();
    assert_eq!(operations.len(), 2, "index-aligned with the entries");
    assert_eq!(operations[0], None, "the two-parent block: no operations");
    assert_eq!(
        operations[1],
        Some(Vec::new()),
        "the root: a starting state, and no patches"
    );
    let _ = std::fs::remove_dir_all(root);
}

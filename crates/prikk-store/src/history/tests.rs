//! History inspection tests.

use prikk_object::{
    BlockKind, BlockPayload, CanonicalEncode, MerkleRoot, ObjectEnvelope, ObjectType,
};

use crate::{
    FileObjectStore, ObjectWriter, RefPublication, RefStore, RepositoryLayout, load_ref_positions,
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

        let history = load_ref_positions(&layout, "heads/main", 20);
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
        let history = load_ref_positions(&layout, "heads/main", 0);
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

        let history = load_ref_positions(&layout, "heads/main", 20);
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

        let history = load_ref_positions(&layout, "heads/main", 20);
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

        let history = load_ref_positions(&layout, "heads/main", 20);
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
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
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
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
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
        let history = load_ref_positions(&layout, "heads/main", limit).unwrap();
        assert_eq!(history.entries.len(), listed, "limit {limit}");
        assert_eq!(history.truncated, truncated, "limit {limit}");
    }
    let _ = std::fs::remove_dir_all(root);
}

/// 0.60.0 J-2c: a block with no single starting state (two parents, no mainline) has no operations -- `None`, never an empty list standing for it -- and a
/// block with one has `Some`, empty when it has no patches.
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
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

    let history = load_ref_positions(&layout, "heads/main", 10).unwrap();
    assert_eq!(history.entries.len(), 2);
    let block_ids: Vec<prikk_object::ObjectId> =
        history.entries.iter().map(|entry| entry.block_id).collect();
    let operations = crate::load_history_operations(&layout, &block_ids).unwrap();
    assert_eq!(operations.len(), 2, "index-aligned with the entries");
    assert_eq!(operations[0], None, "the two-parent block: no operations");
    assert_eq!(
        operations[1],
        Some(Vec::new()),
        "the root: a starting state, and no patches"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 0.60.0 J-2d: the ancestry function. **A merge's second parent counts**, a block only another branch holds does not, and a received ref's name cannot be
/// made into the type the function takes.
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
#[test]
fn the_ancestry_function_counts_every_parent_and_takes_a_local_ref_only() {
    use crate::{LocalRefName, block_is_in_ref_history};
    let root = unique_temp_dir("history-ancestry");
    let layout = RepositoryLayout::init(root.clone()).unwrap();
    let mut store = FileObjectStore::new(layout.clone());
    let empty_root = crate::compute_state_root(&[]).unwrap_or(MerkleRoot([0_u8; 32]));
    let base = signed_block_envelope(BlockKind::Root, Vec::new(), Vec::new());
    let base_id = base.object_id();
    store.write_object(&base).unwrap();
    // Two children of the base that differ only by their state root (a state root is part of the id).
    let main_one =
        signed_block_envelope_with_root(BlockKind::Normal, vec![base_id], Vec::new(), empty_root);
    let main_one_id = main_one.object_id();
    store.write_object(&main_one).unwrap();
    let side_one = signed_block_envelope_with_root(
        BlockKind::Normal,
        vec![base_id],
        Vec::new(),
        MerkleRoot([2_u8; 32]),
    );
    let side_one_id = side_one.object_id();
    store.write_object(&side_one).unwrap();
    // The merge: mainline `main_one`, second parent `side_one`.
    let mut parents = vec![main_one_id, side_one_id];
    parents.sort();
    let merge_payload = BlockPayload {
        parent_block_ids: parents,
        kind: BlockKind::Merge,
        patch_ids: Vec::new(),
        state_merkle_root: empty_root,
        snapshot_blob_ref: None,
        mainline_parent_id: Some(main_one_id),
        merge_baseline_block_id: Some(base_id),
    };
    let mut merge = ObjectEnvelope::unsigned(
        ObjectType::Block,
        2,
        merge_payload.to_canonical_bytes().unwrap(),
    );
    assert!(merge.add_signature(maintainer_signature()).is_ok());
    let merge_id = merge.object_id();
    store.write_object(&merge).unwrap();

    // `heads/main`: base, main_one, the merge. `heads/side`: side_one alone.
    let first = publish_block(&layout, base_id, None, 1);
    let second = publish_block(&layout, main_one_id, Some(first), 2);
    publish_block(&layout, merge_id, Some(second), 3);
    let side_state = signed_ref_state_envelope("heads/side", None, side_one_id, 1);
    let side_state_id = side_state.object_id();
    RefStore::new(layout.clone())
        .publish(&RefPublication {
            ref_name: "heads/side".to_string(),
            expected_previous_ref_state_id: None,
            ref_state: side_state,
            ref_update: signed_ref_update_envelope(
                "heads/side",
                None,
                side_state_id,
                side_one_id,
                1,
            ),
        })
        .unwrap();

    let main = LocalRefName::parse("heads/main").unwrap();
    let side = LocalRefName::parse("heads/side").unwrap();
    let held = |name: &LocalRefName, block| block_is_in_ref_history(&layout, name, block).unwrap();
    assert!(held(&main, merge_id), "the tip is in its own history");
    assert!(held(&main, main_one_id) && held(&main, base_id));
    assert!(
        held(&main, side_one_id),
        "a merge's second parent is in the history of the ref that merged it"
    );
    assert!(held(&side, side_one_id) && held(&side, base_id));
    assert!(
        !held(&side, main_one_id) && !held(&side, merge_id),
        "a block only another branch holds is not in this one"
    );
    let nowhere = prikk_object::ObjectId::from_bytes([7_u8; 32]);
    assert!(
        !held(&main, nowhere),
        "a block the repository does not hold"
    );
    let none = LocalRefName::parse("heads/none").unwrap();
    assert!(!held(&none, base_id), "a ref with no tip has no history");

    // The type: a received ref's name is not a `LocalRefName`, and the function takes nothing else.
    assert!(LocalRefName::parse("remotes/heads/main").is_err());
    assert!(LocalRefName::parse("").is_err());
    let _ = std::fs::remove_dir_all(root);
}

/// 0.61.0 Series 1 part 1 (external 061 §3.3): **the target is read before it is compared.** A block the repository does not hold is `Ok(false)` even when a held
/// block names it as a parent (the old order compared the id first and answered `true` for it); and **a held block beyond a parent the walk cannot read is an
/// error, never `false`** (a history that cannot be read is not a history without the block).
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
#[test]
fn an_absent_target_is_false_even_as_a_named_parent_and_a_held_block_beyond_a_missing_parent_is_an_error()
 {
    use crate::{LocalRefName, block_is_in_ref_history};
    let root = unique_temp_dir("history-ancestry-absent");
    let layout = RepositoryLayout::init(root.clone()).unwrap();
    let mut store = FileObjectStore::new(layout.clone());
    let empty_root = crate::compute_state_root(&[]).unwrap_or(MerkleRoot([0_u8; 32]));
    // A held block that is nowhere near the history asked about (a different state root keeps its id apart).
    let elsewhere = signed_block_envelope_with_root(
        BlockKind::Root,
        Vec::new(),
        Vec::new(),
        MerkleRoot([3_u8; 32]),
    );
    let elsewhere_id = elsewhere.object_id();
    store.write_object(&elsewhere).unwrap();
    // The tip names a parent the repository does not hold.
    let missing_parent = prikk_object::ObjectId::from_bytes([9_u8; 32]);
    let tip = signed_block_envelope_with_root(
        BlockKind::Normal,
        vec![missing_parent],
        Vec::new(),
        empty_root,
    );
    let tip_id = tip.object_id();
    store.write_object(&tip).unwrap();
    publish_block(&layout, tip_id, None, 1);
    let main = LocalRefName::parse("heads/main").unwrap();

    // 1. The target is the absent parent a held block names: not held, so `Ok(false)`.
    assert!(
        !block_is_in_ref_history(&layout, &main, missing_parent).unwrap(),
        "an absent target is nowhere, even where a held block names it"
    );
    // 2. A held target the walk does not meet before it needs the missing parent: an error, never `false`.
    assert!(
        block_is_in_ref_history(&layout, &main, elsewhere_id).is_err(),
        "a history that cannot be read is not a history without the block"
    );
    // The tip itself is found without reading past it.
    assert!(block_is_in_ref_history(&layout, &main, tip_id).unwrap());
    let _ = std::fs::remove_dir_all(root);
}

// ---------------------------------------------------------------------------------------------------------------------------------
// 0.73.0 L1: `log` lists the history. The walk along the mainline, its refusal and its cost.
// ---------------------------------------------------------------------------------------------------------------------------------

/// **A block with several parents and no mainline ends the walk with an error that names it, never with a short list** (L1.3), for the whole list, for `--limit` that reaches it and for
/// `--after`; and **a `--limit` that ends above it lists and says `truncated`**, because the walk needs no parent it was not asked to read. The block is made by hand: no command makes
/// one. **Red control:** `unnamable_parent` replaced by ending the list (`break`) makes the first three rows list the blocks above it and succeed.
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
#[test]
fn a_block_with_two_parents_and_no_mainline_is_an_error_where_the_walk_needs_its_parent() {
    use crate::{load_block_history, load_block_history_after};
    let root = unique_temp_dir("history-no-mainline");
    let layout = RepositoryLayout::init(root.clone()).unwrap();
    let mut store = FileObjectStore::new(layout.clone());
    let write = |store: &mut FileObjectStore, envelope: ObjectEnvelope| {
        let id = envelope.object_id();
        store.write_object(&envelope).unwrap();
        id
    };
    let first = write(
        &mut store,
        signed_block_envelope(BlockKind::Root, Vec::new(), Vec::new()),
    );
    let other = write(
        &mut store,
        signed_block_envelope_with_root(
            BlockKind::Root,
            Vec::new(),
            Vec::new(),
            MerkleRoot([1_u8; 32]),
        ),
    );
    // Two parents, kind `Normal`: no parent can be named.
    let two = write(
        &mut store,
        signed_block_envelope(BlockKind::Normal, vec![first, other], Vec::new()),
    );
    let tip = write(
        &mut store,
        signed_block_envelope(BlockKind::Normal, vec![two], Vec::new()),
    );
    let state = publish_block(&layout, first, None, 1);
    publish_block(&layout, tip, Some(state), 2);

    for limit in [100, 2] {
        let err = load_block_history(&layout, "heads/main", limit).unwrap_err();
        assert!(
            matches!(err, prikk_error::PrikkError::Integrity(_))
                && err.to_string().contains(&two.to_string())
                && err.to_string().contains("2 parents"),
            "limit {limit}: {err}"
        );
    }
    let err = load_block_history_after(&layout, "heads/main", first, 100).unwrap_err();
    assert!(err.to_string().contains(&two.to_string()), "after: {err}");
    let err = load_block_history(&layout, &two.to_string(), 100).unwrap_err();
    assert!(err.to_string().contains(&two.to_string()), "by id: {err}");

    // A limit that ends above it: the tip is listed, the list says it is not whole, and nothing is refused.
    let above = load_block_history(&layout, "heads/main", 1).unwrap();
    assert_eq!(above.entries.len(), 1);
    assert_eq!(above.entries[0].block_id, tip);
    assert!(above.truncated);
    // The positions of the ref are not a walk of blocks: they still list both states.
    assert_eq!(
        load_ref_positions(&layout, "heads/main", 10)
            .unwrap()
            .entries
            .len(),
        2
    );
    let _ = std::fs::remove_dir_all(root);
}

/// A reader that counts every object it is asked for.
struct Counting<'a> {
    inner: &'a FileObjectStore,
    reads: std::cell::Cell<usize>,
}

impl crate::ObjectReader for Counting<'_> {
    fn read_object(
        &self,
        id: prikk_object::ObjectId,
    ) -> prikk_error::Result<Option<ObjectEnvelope>> {
        self.reads.set(self.reads.get() + 1);
        self.inner.read_object(id)
    }
}

/// **`--limit N` reads N blocks, and for `truncated` no more than one step further** (L1.2): the number of objects read for `--limit 1` and for `--limit 20` is the same at 30 blocks and
/// at 300. **Red control:** a walk that reads to the root before it cuts the list (`entries.len() >= limit` tested after the walk) makes the counts differ between the two lengths.
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
#[test]
fn a_limit_reads_the_same_objects_at_any_length_of_history() {
    let mut counts = Vec::new();
    for length in [30_usize, 300] {
        let root = unique_temp_dir(&format!("history-cost-{length}"));
        let layout = RepositoryLayout::init(root.clone()).unwrap();
        let mut store = FileObjectStore::new(layout.clone());
        let mut previous: Vec<prikk_object::ObjectId> = Vec::new();
        let mut tip = None;
        for index in 0..length {
            let mut state = [0_u8; 32];
            state[..8].copy_from_slice(&(index as u64 + 7).to_le_bytes());
            let kind = if previous.is_empty() {
                BlockKind::Root
            } else {
                BlockKind::Normal
            };
            let envelope = signed_block_envelope_with_root(
                kind,
                previous.clone(),
                Vec::new(),
                MerkleRoot(state),
            );
            let id = envelope.object_id();
            store.write_object(&envelope).unwrap();
            previous = vec![id];
            tip = Some(id);
        }
        let mut row = Vec::new();
        for limit in [1_usize, 20] {
            let reader = Counting {
                inner: &store,
                reads: std::cell::Cell::new(0),
            };
            let walked = super::blocks::walk(&reader, tip, limit, None).unwrap();
            assert_eq!(walked.entries.len(), limit);
            assert!(walked.truncated, "{length} blocks, limit {limit}");
            row.push(reader.reads.get());
        }
        counts.push(row);
        let _ = std::fs::remove_dir_all(root);
    }
    assert_eq!(
        counts[0], counts[1],
        "the reads of `--limit 1` and `--limit 20` do not grow with the history: {counts:?}"
    );
    assert!(counts[0][0] < counts[0][1]);
}

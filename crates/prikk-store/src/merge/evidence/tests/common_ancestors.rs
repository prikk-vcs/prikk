#![allow(clippy::indexing_slicing, clippy::expect_used, clippy::unwrap_used)]

use std::collections::BTreeMap;

use prikk_object::{BlockPayload, ObjectId};

use super::super::{ANCESTOR_STEPS, find_lowest_common_ancestors};

/// The higher-level tests in `crates/prikk-store/src/bundle/tests/preview.rs` exercise
/// `preview_impact` end to end, and `crates/prikk-cli/tests/merge/s2_a_merge_finds_its_own_base.rs` runs the merge commands; this file holds
/// the function's own cases (it moved here from `bundle/preview.rs` in 0.68.0, where `merge` began to use it too).
#[test]
fn find_lowest_common_ancestors_of_a_single_shared_tip_is_that_tip() {
    let tip = ObjectId::from_bytes([0x01; 32]);
    let mut ancestors = BTreeMap::new();
    ancestors.insert(
        tip,
        BlockPayload {
            parent_block_ids: Vec::new(),
            kind: prikk_object::BlockKind::Root,
            patch_ids: Vec::new(),
            state_merkle_root: prikk_object::MerkleRoot([0; 32]),
            snapshot_blob_ref: None,
            mainline_parent_id: None,
            merge_baseline_block_id: None,
        },
    );
    let found = find_lowest_common_ancestors(&ancestors, &ancestors);
    assert_eq!(found, vec![tip]);
}

/// A linear chain shared by both sides: the *nearest* shared block (not genesis) is the only
/// maximal element, even though genesis is also in the intersection.
#[test]
fn find_lowest_common_ancestors_prefers_the_nearest_shared_block() {
    let genesis = ObjectId::from_bytes([0x01; 32]);
    let middle = ObjectId::from_bytes([0x02; 32]);
    let mut ancestors = BTreeMap::new();
    ancestors.insert(
        genesis,
        BlockPayload {
            parent_block_ids: Vec::new(),
            kind: prikk_object::BlockKind::Root,
            patch_ids: Vec::new(),
            state_merkle_root: prikk_object::MerkleRoot([0; 32]),
            snapshot_blob_ref: None,
            mainline_parent_id: None,
            merge_baseline_block_id: None,
        },
    );
    ancestors.insert(
        middle,
        BlockPayload {
            parent_block_ids: vec![genesis],
            kind: prikk_object::BlockKind::Normal,
            patch_ids: Vec::new(),
            state_merkle_root: prikk_object::MerkleRoot([0; 32]),
            snapshot_blob_ref: None,
            mainline_parent_id: None,
            merge_baseline_block_id: None,
        },
    );
    let found = find_lowest_common_ancestors(&ancestors, &ancestors);
    assert_eq!(
        found,
        vec![middle],
        "genesis is a common ancestor too, but it is dominated by middle, which is also shared"
    );
}

fn block_with_parents(parent_block_ids: Vec<ObjectId>) -> BlockPayload {
    BlockPayload {
        parent_block_ids,
        kind: prikk_object::BlockKind::Normal,
        patch_ids: Vec::new(),
        state_merkle_root: prikk_object::MerkleRoot([0; 32]),
        snapshot_blob_ref: None,
        mainline_parent_id: None,
        merge_baseline_block_id: None,
    }
}

/// 0.66.0 Series 4a: on a history where every block is shared, the search follows **each parent link once**.
///
/// **Red control:** walk from each shared block in its own turn, with its own `visited` set.
#[test]
fn find_lowest_common_ancestors_follows_each_parent_link_once() {
    let ids: Vec<ObjectId> = (1..=64_u8).map(|n| ObjectId::from_bytes([n; 32])).collect();
    let mut ancestors = BTreeMap::new();
    ancestors.insert(ids[0], block_with_parents(Vec::new()));
    for pair in ids.windows(2) {
        ancestors.insert(pair[1], block_with_parents(vec![pair[0]]));
    }
    let before = ANCESTOR_STEPS.with(std::cell::Cell::get);
    let found = find_lowest_common_ancestors(&ancestors, &ancestors);
    assert_eq!(found, vec![ids[63]]);
    assert_eq!(ANCESTOR_STEPS.with(std::cell::Cell::get) - before, 63);
}

/// Two shared blocks with neither above the other are both returned, and what lies under them is not.
#[test]
fn find_lowest_common_ancestors_of_two_unrelated_shared_blocks_is_both() {
    let [root, left, right] = [1_u8, 2, 3].map(|n| ObjectId::from_bytes([n; 32]));
    let mut ancestors = BTreeMap::new();
    ancestors.insert(root, block_with_parents(Vec::new()));
    ancestors.insert(left, block_with_parents(vec![root]));
    ancestors.insert(right, block_with_parents(vec![root]));
    assert_eq!(
        find_lowest_common_ancestors(&ancestors, &ancestors),
        vec![left, right]
    );
}

//! 0.71.0 Series 4a: `group_side_blocks` finds each side Block's entry once, and finds the entry the old climb found.

use std::collections::{BTreeMap, BTreeSet};

use prikk_object::{BlockKind, BlockPayload, MerkleRoot, ObjectId};

use super::{SideJudging, group_side_blocks};
use crate::block_state::state_derivation_parent;

fn id(n: u32) -> ObjectId {
    let mut bytes = [0_u8; 32];
    bytes[..4].copy_from_slice(&n.to_be_bytes());
    ObjectId::from_bytes(bytes)
}

fn normal(parent: Option<ObjectId>) -> BlockPayload {
    BlockPayload {
        parent_block_ids: parent.into_iter().collect(),
        kind: if parent.is_some() {
            BlockKind::Normal
        } else {
            BlockKind::Root
        },
        patch_ids: Vec::new(),
        state_merkle_root: MerkleRoot([0; 32]),
        snapshot_blob_ref: None,
        mainline_parent_id: None,
        merge_baseline_block_id: None,
    }
}

fn merge(mainline: ObjectId, other: ObjectId) -> BlockPayload {
    BlockPayload {
        parent_block_ids: vec![mainline, other],
        kind: BlockKind::Merge,
        patch_ids: Vec::new(),
        state_merkle_root: MerkleRoot([0; 32]),
        snapshot_blob_ref: None,
        mainline_parent_id: Some(mainline),
        merge_baseline_block_id: Some(mainline),
    }
}

/// The climb as 0.70.0 wrote it, from every Block again: the reference the memoized one must agree with.
fn climbed(
    side: &BTreeSet<ObjectId>,
    payloads: &BTreeMap<ObjectId, BlockPayload>,
    mainline: &BTreeSet<ObjectId>,
) -> (BTreeMap<ObjectId, BTreeSet<ObjectId>>, BTreeSet<ObjectId>) {
    let mut by_entry: BTreeMap<ObjectId, BTreeSet<ObjectId>> = BTreeMap::new();
    let mut from_genesis = BTreeSet::new();
    for block in side {
        let Some(payload) = payloads.get(block) else {
            continue;
        };
        let mut entry = state_derivation_parent(payload);
        while let Some(parent) = entry {
            if !side.contains(&parent) {
                break;
            }
            entry = payloads.get(&parent).and_then(state_derivation_parent);
        }
        match entry {
            Some(entry) if mainline.contains(&entry) => {
                by_entry.entry(entry).or_default().insert(*block);
            }
            _ => {
                from_genesis.insert(*block);
            }
        }
    }
    (by_entry, from_genesis)
}

fn shape_of(judging: &SideJudging) -> (BTreeMap<ObjectId, BTreeSet<ObjectId>>, BTreeSet<ObjectId>) {
    (
        judging
            .by_entry
            .iter()
            .map(|(entry, blocks)| (*entry, blocks.keys().copied().collect()))
            .collect(),
        judging.from_genesis.keys().copied().collect(),
    )
}

fn agrees(
    side: &BTreeSet<ObjectId>,
    payloads: &BTreeMap<ObjectId, BlockPayload>,
    mainline: &BTreeSet<ObjectId>,
) {
    assert_eq!(
        shape_of(&group_side_blocks(side, payloads, mainline)),
        climbed(side, payloads, mainline)
    );
}

/// A line of `length` side Blocks above one mainline Block, the shape of a long delivery.
fn line(
    length: u32,
) -> (
    BTreeSet<ObjectId>,
    BTreeMap<ObjectId, BlockPayload>,
    BTreeSet<ObjectId>,
) {
    let mainline: BTreeSet<ObjectId> = std::iter::once(id(0)).collect();
    let mut payloads = BTreeMap::new();
    let mut side = BTreeSet::new();
    payloads.insert(id(0), normal(None));
    for n in 1..=length {
        payloads.insert(id(n), normal(Some(id(n - 1))));
        side.insert(id(n));
    }
    (side, payloads, mainline)
}

#[test]
fn a_line_of_side_blocks_has_one_entry() {
    let (side, payloads, mainline) = line(300);
    agrees(&side, &payloads, &mainline);
    let judging = group_side_blocks(&side, &payloads, &mainline);
    assert_eq!(judging.by_entry.len(), 1);
    assert_eq!(
        judging.by_entry.get(&id(0)).map(|blocks| blocks.len()),
        Some(300)
    );
    assert!(judging.from_genesis.is_empty());
}

#[test]
fn shapes_with_a_missing_payload_a_merge_and_no_mainline_agree() {
    // A line whose middle Block's payload is not here: what is above it has no entry (judged from genesis), what is below it has.
    let (side, mut payloads, mainline) = line(40);
    payloads.remove(&id(20));
    agrees(&side, &payloads, &mainline);
    // A merge side Block: its entry follows the mainline parent, not the other parent.
    let (mut side, mut payloads, mainline) = line(10);
    payloads.insert(id(100), normal(Some(id(0))));
    payloads.insert(id(101), merge(id(5), id(100)));
    side.insert(id(100));
    side.insert(id(101));
    agrees(&side, &payloads, &mainline);
    // Two lines and no mainline at all.
    let (side, payloads, _) = line(25);
    agrees(&side, &payloads, &BTreeSet::new());
    // The mainline holds a Block in the middle of the line: the Block above it enters there.
    let (side, payloads, _) = line(30);
    let mainline: BTreeSet<ObjectId> = [id(0), id(12)].into_iter().collect();
    let mut side = side;
    side.remove(&id(12));
    agrees(&side, &payloads, &mainline);
}

/// **Red control:** the climb from every Block again takes 7.4 s at 10,000 side Blocks and 45 s at 20,000 (measured, release build); the memo takes about 25 ms. The bound is
/// loose enough for a loaded machine and far below what the climb needs even in a debug build.
#[test]
fn twenty_thousand_side_blocks_are_grouped_in_linear_time() {
    let (side, payloads, mainline) = line(20_000);
    let started = std::time::Instant::now();
    let judging = group_side_blocks(&side, &payloads, &mainline);
    let took = started.elapsed();
    assert_eq!(
        judging.by_entry.get(&id(0)).map(|blocks| blocks.len()),
        Some(20_000)
    );
    assert!(
        took < std::time::Duration::from_secs(5),
        "grouping 20,000 side Blocks took {took:?}"
    );
}

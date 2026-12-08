//! 0.66.0 Series 4a: **a command reads each Block of a history once.** A branch with many RefStates and many merges is walked by the reopen
//! judge, by `bundle export` and by `verify`'s merge check; the walk's own counter says how often it read a Block. Before, each of the three
//! read a whole ancestry once for every RefState or merge.
//!
//! **Red controls:** give each root its own `walked` set (in `ensure_history_trusted` or `export_bundle`), or each merge its own
//! `AncestryMemo` (in `verify_merge_baseline`), and that command's test goes red.

use std::collections::BTreeSet;

use prikk_error::{PrikkError, Result};
use prikk_object::{BlockKind, ObjectId};

use super::{write_block, write_create_block, write_merge_block};
use crate::merge::evidence::{AncestryMemo, ancestors_inclusive, walked_block_reads_for_test};
use crate::test_gates::test_support::{
    signed_ref_state_envelope, signed_ref_update_envelope, unique_temp_dir,
};
use crate::{FileObjectStore, RefPublication, RefStore, RepositoryLayout};

const ROUNDS: usize = 6;

struct History {
    layout: RepositoryLayout,
    root: std::path::PathBuf,
    /// Every Block written, oldest first.
    blocks: Vec<ObjectId>,
    tip_ref_state: ObjectId,
}

/// A root, then `ROUNDS` times: a side Block off the tip, a Block on the main line, and a merge of the two. `heads/main` publishes every tip
/// of the main line, so it has one RefState for each, and each one's ancestry holds all the earlier ones.
fn history(name: &str) -> Result<History> {
    let root = unique_temp_dir(name);
    let layout = RepositoryLayout::init(root.clone())?;
    let ref_store = RefStore::new(layout.clone());
    let mut blocks = Vec::new();
    let mut previous: Option<ObjectId> = None;
    let mut sequence = 0_u64;
    let mut publish = |block: ObjectId| -> Result<ObjectId> {
        sequence += 1;
        let ref_state = signed_ref_state_envelope("heads/main", previous, block, sequence);
        let id = ref_state.object_id();
        let ref_update = signed_ref_update_envelope("heads/main", previous, id, block, sequence);
        ref_store.publish(&RefPublication {
            ref_name: "heads/main".to_string(),
            expected_previous_ref_state_id: previous,
            ref_state,
            ref_update,
        })?;
        previous = Some(id);
        Ok(id)
    };

    let mut tip = write_block(&layout, BlockKind::Root, Vec::new(), Vec::new())?;
    blocks.push(tip);
    let mut tip_ref_state = publish(tip)?;
    for round in 0..ROUNDS {
        let fork = tip;
        // The side Block carries a patch, so that it differs from the main Block that has the same parent.
        let side = write_create_block(
            &layout,
            BlockKind::Normal,
            vec![fork],
            &format!("side{round}.txt"),
            0x30 + u8::try_from(round).unwrap_or_default(),
        )?;
        let main = write_block(&layout, BlockKind::Normal, vec![fork], Vec::new())?;
        publish(main)?;
        tip = write_merge_block(&layout, vec![main, side], main, fork, Vec::new())?;
        tip_ref_state = publish(tip)?;
        blocks.extend([side, main, tip]);
    }
    assert_eq!(blocks.iter().collect::<BTreeSet<_>>().len(), 1 + 3 * ROUNDS);
    Ok(History {
        layout,
        root,
        blocks,
        tip_ref_state,
    })
}

fn reads_of<T>(command: impl FnOnce() -> Result<T>) -> Result<(usize, T)> {
    let before = walked_block_reads_for_test();
    let answer = command()?;
    Ok((walked_block_reads_for_test() - before, answer))
}

#[test]
fn the_reopen_judge_reads_each_block_once() -> Result<()> {
    let history = history("one-read-judge")?;
    let store = FileObjectStore::new(history.layout.clone());
    let (reads, _) = reads_of(|| {
        crate::history_gate::ensure_history_trusted(&history.layout, &store, history.tip_ref_state)
    })?;
    assert_eq!(reads, history.blocks.len());
    let _ = std::fs::remove_dir_all(history.root);
    Ok(())
}

#[test]
fn bundle_export_reads_each_block_once() -> Result<()> {
    let history = history("one-read-export")?;
    let (reads, (report, _)) = reads_of(|| crate::export_bundle(&history.layout, "heads/main"))?;
    assert_eq!(reads, history.blocks.len(), "{report:?}");
    let _ = std::fs::remove_dir_all(history.root);
    Ok(())
}

/// Every merge asks about both its parents; between them they reach every Block but the last merge.
#[test]
fn verifys_merge_check_reads_each_block_once_for_all_the_merges() -> Result<()> {
    let history = history("one-read-verify")?;
    let (reads, verification) = reads_of(|| crate::verify_repository(&history.layout))?;
    assert_eq!(reads, history.blocks.len() - 1);
    assert!(
        verification.merge_baseline_divergences.is_empty(),
        "{:?}",
        verification.merge_baseline_divergences
    );
    let _ = std::fs::remove_dir_all(history.root);
    Ok(())
}

/// The memo answers as the whole walk does, for every pair of Blocks, whatever was asked before.
#[test]
fn the_memo_reaches_exactly_what_the_whole_walk_reaches() -> Result<()> {
    let history = history("one-read-memo")?;
    let store = FileObjectStore::new(history.layout.clone());
    let mut memo = AncestryMemo::default();
    for start in &history.blocks {
        memo.read_ancestry_of(&store, *start)?;
        let whole = ancestors_inclusive(&store, *start)?;
        for ancestor in &history.blocks {
            assert_eq!(
                memo.reaches(*start, *ancestor),
                whole.contains_key(ancestor),
                "start {start} ancestor {ancestor}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(history.root);
    Ok(())
}

/// A walk that fails is not remembered: asked again, it fails again, with the whole walk's own words.
#[test]
fn a_failed_walk_is_not_remembered() -> Result<()> {
    let root = unique_temp_dir("one-read-failed-walk");
    let layout = RepositoryLayout::init(root.clone())?;
    let store = FileObjectStore::new(layout.clone());
    let absent = ObjectId::from_bytes([0x5a; 32]);
    let low = write_block(&layout, BlockKind::Normal, vec![absent], Vec::new())?;
    let high = write_block(&layout, BlockKind::Normal, vec![low], Vec::new())?;
    let mut memo = AncestryMemo::default();
    for _ in 0..2 {
        let error: PrikkError = match memo.read_ancestry_of(&store, high) {
            Ok(()) => return Err(PrikkError::Integrity("walked past a hole".to_string())),
            Err(error) => error,
        };
        assert_eq!(
            error.to_string(),
            format!("integrity error: missing Block {absent}")
        );
    }
    assert!(!memo.reaches(high, low));
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

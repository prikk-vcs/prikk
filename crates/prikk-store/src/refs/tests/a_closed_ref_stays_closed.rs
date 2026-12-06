//! 0.65.0 Series 3 (A2): the publication's own invariant. An open RefState after a closed one keeps its target and takes the next sequence (a reopen);
//! any other is refused with the `branch-closed` id, whichever writer built it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use prikk_error::{PrikkError, RefusalKind};

use crate::test_gates::test_support::{
    sample_object_id, signed_ref_state_envelope_closed, signed_ref_update_envelope, unique_temp_dir,
};
use crate::{FileObjectStore, ObjectWriter, RefPublication, RefStore, RepositoryLayout};

/// A ref `heads/main` published open at sequence 1, then closed at sequence 2; returns the store, the closed RefState's id and its target.
fn closed_ref(
    tag: &str,
) -> (
    std::path::PathBuf,
    RefStore,
    prikk_object::ObjectId,
    prikk_object::ObjectId,
) {
    let root = unique_temp_dir(tag);
    let layout = RepositoryLayout::init(root.clone()).unwrap();
    let store = RefStore::new(layout.clone());
    let target = sample_object_id("a2-target");
    let mut objects = FileObjectStore::new(layout);
    let first = signed_ref_state_envelope_closed("heads/main", None, target, 1, false);
    let first_id = first.object_id();
    objects.write_object(&first).unwrap();
    let update = signed_ref_update_envelope("heads/main", None, first_id, target, 1);
    store
        .publish_with_object_store(
            &mut objects,
            &RefPublication {
                ref_name: "heads/main".to_string(),
                expected_previous_ref_state_id: None,
                ref_state: first,
                ref_update: update,
            },
        )
        .unwrap();
    let closed = signed_ref_state_envelope_closed("heads/main", Some(first_id), target, 2, true);
    let closed_id = closed.object_id();
    let update = signed_ref_update_envelope("heads/main", Some(first_id), closed_id, target, 2);
    store
        .publish_with_object_store(
            &mut objects,
            &RefPublication {
                ref_name: "heads/main".to_string(),
                expected_previous_ref_state_id: Some(first_id),
                ref_state: closed,
                ref_update: update,
            },
        )
        .unwrap();
    (root, store, closed_id, target)
}

fn publish_open_successor(
    store: &RefStore,
    previous: prikk_object::ObjectId,
    target: prikk_object::ObjectId,
    seq: u64,
) -> prikk_error::Result<prikk_object::ObjectId> {
    let state = signed_ref_state_envelope_closed("heads/main", Some(previous), target, seq, false);
    let state_id = state.object_id();
    let update = signed_ref_update_envelope("heads/main", Some(previous), state_id, target, seq);
    let mut objects = FileObjectStore::new(store.layout().clone());
    store.publish_with_object_store(
        &mut objects,
        &RefPublication {
            ref_name: "heads/main".to_string(),
            expected_previous_ref_state_id: Some(previous),
            ref_state: state,
            ref_update: update,
        },
    )
}

fn is_branch_closed(error: &PrikkError) -> bool {
    matches!(
        error,
        PrikkError::Refusal { kind: RefusalKind::Named { id }, .. } if *id == crate::BRANCH_CLOSED_REFUSAL
    )
}

/// The reopen's shape: same target, next sequence, flag cleared. It publishes.
#[test]
fn an_open_successor_with_the_same_target_and_the_next_sequence_publishes() {
    let (root, store, closed_id, target) = closed_ref("a2-reopen-shape");
    let reopened = publish_open_successor(&store, closed_id, target, 3).unwrap();
    assert_eq!(
        store.read_current_ref_state_id("heads/main").unwrap(),
        Some(reopened)
    );
    let _ = std::fs::remove_dir_all(root);
}

/// An open successor that **moves the target** is a silent reopen (what `seal`, `merge --into` and `sync seal` did): refused, with the id, and the pointer
/// still names the closed RefState.
#[test]
fn an_open_successor_that_moves_the_target_is_refused() {
    let (root, store, closed_id, _target) = closed_ref("a2-moved-target");
    let error = publish_open_successor(&store, closed_id, sample_object_id("a2-other-target"), 3)
        .unwrap_err();
    assert!(is_branch_closed(&error), "{error:?}");
    assert_eq!(
        store.read_current_ref_state_id("heads/main").unwrap(),
        Some(closed_id)
    );
    let _ = std::fs::remove_dir_all(root);
}

/// The same target with a skipped sequence is not a reopen either.
#[test]
fn an_open_successor_that_skips_a_sequence_is_refused() {
    let (root, store, closed_id, target) = closed_ref("a2-skipped-seq");
    let error = publish_open_successor(&store, closed_id, target, 4).unwrap_err();
    assert!(is_branch_closed(&error), "{error:?}");
    assert_eq!(
        store.read_current_ref_state_id("heads/main").unwrap(),
        Some(closed_id)
    );
    let _ = std::fs::remove_dir_all(root);
}

//! 0.73.0 part 17, round 2: *a pointer index is called damaged only where a second read of the pointer, made after the ref log was read, gives the answer
//! the first gave.*
//!
//! A publication writes the pointer first and its log record second. A read that finds *none* (or a pointer that the log then leads) while a publication
//! ends between the pointer and the log has read a healthy repository as a damaged one. Each test lands a whole publication at that point
//! (`refs::view_hooks`, `judged-between-pointer-and-log`), asserts its hook ran, and holds the other half too: where nothing landed, the same state is damage.
//! Each was made red by removing the second read it holds.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use prikk_object::ObjectId;

use crate::refs::view_hooks;
use crate::test_gates::test_support::{
    signed_empty_block_envelope, signed_ref_state_envelope, signed_ref_update_envelope,
    unique_temp_dir,
};
use crate::{FileObjectStore, ObjectWriter, RefPublication, RefStore, RepositoryLayout};

const HOOK: &str = "judged-between-pointer-and-log";

fn repository(name: &str) -> (RepositoryLayout, std::path::PathBuf, ObjectId) {
    let root = unique_temp_dir(name);
    let layout = RepositoryLayout::init(root.clone()).unwrap();
    let block = signed_empty_block_envelope();
    let target = block.object_id();
    FileObjectStore::new(layout.clone())
        .write_object(&block)
        .unwrap();
    (layout, root, target)
}

fn publish(
    layout: &RepositoryLayout,
    ref_name: &str,
    previous: Option<ObjectId>,
    seq: u64,
    target: ObjectId,
) -> ObjectId {
    let ref_state = signed_ref_state_envelope(ref_name, previous, target, seq);
    let ref_state_id = ref_state.object_id();
    let ref_update = signed_ref_update_envelope(ref_name, previous, ref_state_id, target, seq);
    RefStore::new(layout.clone())
        .publish(&RefPublication {
            ref_name: ref_name.to_string(),
            expected_previous_ref_state_id: previous,
            ref_state,
            ref_update,
        })
        .unwrap()
}

fn is_damaged(error: &prikk_error::PrikkError) -> bool {
    error
        .to_string()
        .contains("ref pointer index has a damaged entry")
}

#[test]
fn a_first_publication_landing_between_the_pointer_and_the_log_is_the_answer_not_damage() {
    let (layout, root, target) = repository("part17r2-single");
    let publisher = layout.clone();
    view_hooks::set(HOOK, move || {
        publish(&publisher, "heads/new", None, 1, target);
    });
    let read = RefStore::new(layout.clone())
        .read_current_ref_state_id_judged("heads/new")
        .expect("a healthy repository is never called damaged");
    assert!(!view_hooks::pending(HOOK));
    assert!(read.is_some(), "the newer pointer is the answer");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_pointer_that_is_none_while_the_log_holds_the_ref_is_still_damage_where_nothing_landed() {
    let (layout, root, target) = repository("part17r2-single-damage");
    publish(&layout, "heads/main", None, 1, target);
    crate::refs::remove_pointer_entries_for_test(
        &layout,
        crate::foundation::layout::ref_name_key_bytes("heads/main"),
    )
    .unwrap();
    let error = RefStore::new(layout.clone())
        .read_current_ref_state_id_judged("heads/main")
        .expect_err("the index lost the ref");
    assert!(is_damaged(&error), "{error}");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_first_publication_landing_between_the_listing_and_the_log_is_the_listing_not_damage() {
    let (layout, root, target) = repository("part17r2-listing");
    let publisher = layout.clone();
    view_hooks::set(HOOK, move || {
        publish(&publisher, "heads/new", None, 1, target);
    });
    let listing = RefStore::new(layout.clone())
        .list_ref_pointers_judged()
        .expect("a healthy repository is never called damaged");
    assert!(!view_hooks::pending(HOOK));
    assert_eq!(listing.len(), 1, "the newer listing is the answer");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn an_empty_listing_while_the_log_holds_a_ref_is_still_damage_where_nothing_landed() {
    let (layout, root, target) = repository("part17r2-listing-damage");
    publish(&layout, "heads/main", None, 1, target);
    crate::refs::remove_pointer_entries_for_test(
        &layout,
        crate::foundation::layout::ref_name_key_bytes("heads/main"),
    )
    .unwrap();
    let error = RefStore::new(layout.clone())
        .list_ref_pointers_judged()
        .expect_err("the index lost every ref");
    assert!(is_damaged(&error), "{error}");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_publication_landing_between_the_pointer_and_the_log_does_not_make_the_pointer_a_cut_one() {
    let (layout, root, target) = repository("part17r2-behind");
    let first = publish(&layout, "heads/main", None, 1, target);
    let publisher = layout.clone();
    let second_cell = std::rc::Rc::new(std::cell::Cell::new(None));
    let seen = second_cell.clone();
    view_hooks::set(HOOK, move || {
        seen.set(Some(publish(
            &publisher,
            "heads/main",
            Some(first),
            2,
            target,
        )));
    });
    let read = RefStore::new(layout.clone())
        .read_pointer_not_behind_its_log("heads/main", "bundle export")
        .expect("a healthy repository is never refused");
    assert!(!view_hooks::pending(HOOK));
    let second = second_cell.get().expect("the hook ran");
    assert_eq!(read, Some(second), "the newer pointer is the answer");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_pointer_that_is_an_earlier_record_of_its_log_is_still_refused_where_nothing_landed() {
    let (layout, root, target) = repository("part17r2-behind-damage");
    let first = publish(&layout, "heads/main", None, 1, target);
    publish(&layout, "heads/main", Some(first), 2, target);
    crate::refs::write_ref_pointer_candidate_for_test(&layout, "heads/main", first).unwrap();
    let error = RefStore::new(layout.clone())
        .read_pointer_not_behind_its_log("heads/main", "bundle export")
        .expect_err("the pointer was cut back");
    let text = error.to_string();
    assert!(
        text.contains("the ref log is ahead of the pointer index"),
        "{text}"
    );
    assert!(text.contains("bundle export refuses heads/main"), "{text}");
    let _ = std::fs::remove_dir_all(root);
}

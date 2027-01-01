//! 0.73.0 part 17, round 3: *an export refuses over every ref `verify` calls failed, and over nothing a writer made look so.*
//!
//! The pointer index lost or cut behind the ref log is a state `verify` fails (`unexplained pointer/log divergence`) and no import of the archive takes.
//! The export read that state and wrote the archive. Each test asserts what `verify` and the export say of the same state, and holds the other half:
//! where a publication lands between the read of the log and the read of the pointers, nothing is refused.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use prikk_object::ObjectId;

use crate::archive::{export_archive, refuse_on_blocking_ref_publication};
use crate::foundation::layout::ContainerSlot;
use crate::refs::judged_reads::BETWEEN_LOG_AND_POINTERS;
use crate::refs::view_hooks;
use crate::test_gates::test_support::{
    signed_empty_block_envelope, signed_ref_state_envelope, signed_ref_update_envelope,
    unique_temp_dir,
};
use crate::{FileObjectStore, ObjectWriter, RefPublication, RefStore, RepositoryLayout};

fn repository(name: &str) -> (RepositoryLayout, ObjectId) {
    let layout = RepositoryLayout::init(unique_temp_dir(name)).unwrap();
    let block = signed_empty_block_envelope();
    let target = block.object_id();
    FileObjectStore::new(layout.clone())
        .write_object(&block)
        .unwrap();
    (layout, target)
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

/// `count` publications of one branch; the length of the pointer index after each.
fn publish_states(layout: &RepositoryLayout, target: ObjectId, count: u64) -> Vec<u64> {
    let slot = layout.ref_pointer_index_slot_path(ContainerSlot::A);
    let mut previous = None;
    let mut sizes = Vec::new();
    for seq in 1..=count {
        previous = Some(publish(layout, "heads/main", previous, seq, target));
        sizes.push(std::fs::metadata(&slot).unwrap().len());
    }
    sizes
}

fn cut_pointer_index(layout: &RepositoryLayout, length: u64) {
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(layout.ref_pointer_index_slot_path(ContainerSlot::A))
        .unwrap();
    file.set_len(length).unwrap();
}

fn refusal(layout: &RepositoryLayout) -> String {
    let mut buffer = Vec::new();
    let error = export_archive(layout, &mut buffer).expect_err("must refuse");
    assert!(buffer.is_empty(), "a refused export writes nothing");
    error.to_string()
}

#[test]
fn an_emptied_pointer_index_of_one_branch_refuses_the_export_and_names_the_rebuild() {
    let (layout, target) = repository("part17r3-emptied");
    publish_states(&layout, target, 3);
    cut_pointer_index(&layout, 0);
    let message = refusal(&layout);
    assert!(message.contains("ref heads/main"), "{message}");
    assert!(
        message.contains("unexplained pointer/log divergence"),
        "{message}"
    );
    assert!(
        message.contains("prikk doctor --rebuild-pointer-index --plan-only"),
        "{message}"
    );
}

#[test]
fn a_pointer_index_cut_one_two_or_three_records_back_refuses_the_export() {
    for back in 1..=3usize {
        let (layout, target) = repository(&format!("part17r3-behind-{back}"));
        let sizes = publish_states(&layout, target, 4);
        cut_pointer_index(&layout, sizes[3 - back]);
        let message = refusal(&layout);
        assert!(
            message.contains("ref heads/main"),
            "{back} behind: {message}"
        );
    }
}

#[test]
fn a_sound_repository_is_not_refused_by_the_new_check() {
    let (layout, target) = repository("part17r3-sound");
    publish_states(&layout, target, 3);
    refuse_on_blocking_ref_publication(&layout).expect("a sound pointer and log are not refused");
}

#[test]
fn two_publications_landing_between_the_log_and_the_pointers_are_no_divergence() {
    let (layout, target) = repository("part17r3-race");
    let first = publish(&layout, "heads/main", None, 1, target);
    let publisher = layout.clone();
    view_hooks::set(BETWEEN_LOG_AND_POINTERS, move || {
        let second = publish(&publisher, "heads/main", Some(first), 2, target);
        publish(&publisher, "heads/main", Some(second), 3, target);
    });
    refuse_on_blocking_ref_publication(&layout)
        .expect("a writer at work is not a damaged pointer index");
    assert!(
        !view_hooks::pending(BETWEEN_LOG_AND_POINTERS),
        "the hook ran"
    );
}

#[test]
fn the_same_state_without_a_writer_is_refused() {
    let (layout, target) = repository("part17r3-race-control");
    let sizes = publish_states(&layout, target, 3);
    cut_pointer_index(&layout, sizes[0]);
    // The hook publishes nothing: the second pass reads what the first read, and agrees.
    view_hooks::set(BETWEEN_LOG_AND_POINTERS, || {});
    let error = refuse_on_blocking_ref_publication(&layout).expect_err("the state is damage");
    assert!(
        error
            .to_string()
            .contains("unexplained pointer/log divergence"),
        "{error}"
    );
}

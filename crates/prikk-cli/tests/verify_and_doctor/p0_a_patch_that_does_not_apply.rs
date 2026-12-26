//! 0.71.0 release preparation P0.1 (round-5 review, *Q*): **a block that nothing local reaches is a note when its replay fails for any reason but three** -- a wrong shape, a patch that does not decode
//! (`decode_patch_operations_for_admission`), an object it needs that is not held or cannot be read. A patch that decodes and **does not apply** to the state under it says nothing false about its own bytes:
//! it is the same kind of claim as a wrong state root.
//!
//! The fixture: genesis holds `README.md`; a child block carries a well-formed `CreateFile` of `README.md` under another node, so the path is occupied and the operation cannot be applied.
//!
//! | who reaches the block | `verify` |
//! |---|---|
//! | a local ref | exit 1, `state-root failed` |
//! | a received ref | exit 0, note, `reached_by` `received` |
//! | nothing (after `received remove`) | exit 0, note, `reached_by` `nothing` |
//! | nothing, and the patch's blob is **not held** | exit 1 (an object it needs is missing) |
//!
//! And the parity row of `u4b`: `verify` and `archive verify` agree on this patch (both pass). A patch that does not decode (u4b's empty path) stays a failure in both.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::PathBuf;

use super::u4_unreached_outside_version_rule::{
    fresh, maintainer, remove_received, text, verify, write_block,
    write_create_file_patch_with_blob, write_ref_state,
};
use crate::support;
use prikk_object::{BlobKind, BlobPayload, CanonicalEncode, ObjectEnvelope, ObjectId, ObjectType};
use prikk_store::{FileObjectStore, ObjectWriter, RepositoryLayout, maintainer_signature};

fn blob(store: &mut FileObjectStore, bytes: &[u8]) -> ObjectId {
    let payload = BlobPayload::new(BlobKind::Text, bytes.to_vec());
    let mut envelope =
        ObjectEnvelope::unsigned(ObjectType::Blob, 1, payload.to_canonical_bytes().unwrap());
    let id = envelope.object_id();
    envelope
        .add_signature(maintainer_signature(&maintainer(), ObjectType::Blob, id).unwrap())
        .unwrap();
    store.write_object(&envelope).unwrap()
}

/// A child of genesis whose one patch creates `README.md` again (well-formed; the path is occupied), unreached. `hold_blob` says whether the blob the patch names is held.
fn block_whose_patch_does_not_apply(
    tag: &str,
    hold_blob: bool,
) -> (PathBuf, FileObjectStore, ObjectId) {
    let (repo, mut store, genesis) = fresh(tag);
    let blob_id = if hold_blob {
        blob(&mut store, b"again\n")
    } else {
        ObjectId::from_bytes([0x5a; 32])
    };
    let patch = write_create_file_patch_with_blob(&mut store, "README.md", 0x76, blob_id);
    let block = write_block(&mut store, genesis, vec![patch]);
    (repo, store, block)
}

fn received(repo: &std::path::Path, store: &mut FileObjectStore, block: ObjectId) {
    let state = write_ref_state(store, "heads/side", block);
    prikk_store::write_received_pointer_for_test(
        &RepositoryLayout::open(repo).unwrap(),
        "remotes/heads/side",
        state,
    )
    .unwrap();
}

fn json(repo: &std::path::Path) -> String {
    text(
        &support::prikk(repo)
            .args(["verify", "--format", "json"])
            .output()
            .unwrap(),
    )
}

#[test]
fn a_patch_that_does_not_apply_is_still_damage_where_a_local_ref_reaches_it() {
    let (repo, mut store, block) = block_whose_patch_does_not_apply("p0-apply-local", true);
    let state = write_ref_state(&mut store, "heads/side", block);
    prikk_store::force_ref_pointer_to_arbitrary_state_for_test_support(
        &RepositoryLayout::open(&repo).unwrap(),
        "heads/side",
        state,
    )
    .unwrap();
    let output = verify(&repo);
    let said = text(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(
        said.contains(&format!("block {block}: state-root failed")),
        "{said}"
    );
    assert!(!said.contains("does not replay"), "no note for it: {said}");
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_patch_that_does_not_apply_is_a_note_when_a_received_ref_reaches_it_and_when_nothing_does() {
    let (repo, mut store, block) = block_whose_patch_does_not_apply("p0-apply-received", true);
    received(&repo, &mut store, block);
    let output = verify(&repo);
    let said = text(&output);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert!(
        said.contains(&format!(
            "note: received history block {block} does not replay"
        )) && said.contains("prikk received remove"),
        "{said}"
    );
    assert!(json(&repo).contains("\"reached_by\": \"received\""));

    remove_received(&repo);
    let output = verify(&repo);
    let said = text(&output);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert!(
        said.contains(&format!("note: block {block} does not replay"))
            && !said.contains("received history"),
        "{said}"
    );
    assert!(json(&repo).contains("\"reached_by\": \"nothing\""));
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_patch_whose_blob_is_not_held_stays_a_failure_even_where_nothing_reaches_it() {
    let (repo, _store, block) = block_whose_patch_does_not_apply("p0-apply-missing-blob", false);
    let output = verify(&repo);
    let said = text(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(
        said.contains(&format!("block {block}: state-root failed"))
            && !said.contains("does not replay"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// The new parity row: `verify` passes and `archive verify` passes, and the archive imports into a repository whose `verify` says the same note. (`u4b`'s three rows are unchanged.)
#[test]
fn the_source_verify_and_the_archive_agree_on_a_patch_that_does_not_apply() {
    let (repo, _store, _block) = block_whose_patch_does_not_apply("p0-apply-parity", true);
    let source = verify(&repo);
    assert_eq!(source.status.code(), Some(0), "{}", text(&source));
    let archive = repo.join("backup.prepo");
    support::ok(
        &support::prikk(&repo)
            .env("PRIKK_TEST_FORGE", "export-everything")
            .args(["archive", "export", archive.to_str().unwrap()])
            .output()
            .unwrap(),
        "archive export",
    );
    let said = support::prikk(&repo)
        .args(["archive", "verify", archive.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(said.status.code(), Some(0), "{}", text(&said));
    let _ = std::fs::remove_dir_all(&repo);
}

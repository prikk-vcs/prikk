//! Bundle export/import tests.

mod decision_scan;
mod failed_chunk;
mod non_fast_forward;
mod preview;
mod proptest_decode_bundle;
mod ref_log_records;
mod unreached_objects;

use prikk_object::{
    BlockKind, CanonicalEncode, CreateFile, NodeId, ObjectEnvelope, ObjectId, ObjectType,
    Operation, OperationKind, PatchPayload, PatchPurpose, RefKind, RefStatePayload,
    RefUpdatePayload, TagPayload,
};

use crate::author::author_key_index::{
    AuthorKeyEntry, force_conflicting_author_key_entry_for_test, lookup_author_key_entries,
    record_author_key_material, verify_author_signature,
};
use crate::author::author_signing::{AuthorSigner, author_signature};
use crate::bundle::{
    BundleImportOptions, BundleManifest, BundleScope, BundleSource,
    DEFAULT_BUNDLE_MAX_OBJECT_BYTES, DEFAULT_BUNDLE_MAX_OBJECT_COUNT, decode_bundle, encode_bundle,
    encode_bundle_v1_for_test, encode_bundle_v2_for_test, export_bundle,
    first_over_bound_object_index, import_bundle, import_bundle_from_bytes,
    preview_bundle_from_bytes, verify_bundle, verify_bundle_from_bytes,
};
use crate::foundation::file_codec::{encode_envelope_file, push_bytes_u64, push_u64};
use crate::foundation::fsutil::len_to_u64;
use crate::foundation::layout::{ContainerSlot, DEFAULT_ACTIVE_NAME, LockableContainer};
use crate::lock::{ActiveLock, acquire_container_locks};
use crate::received::read_received_pointer;
use crate::test_gates::test_support::{
    publish_text_create_then_edit_block_v1, signed_block, signed_patch_blob_envelope,
    signed_patch_envelope, signed_ref_state_envelope, signed_ref_update_envelope, unique_temp_dir,
};
use crate::{
    Ed25519AuthorSigner, Ed25519MaintainerSigner, FileObjectStore, MaintainerSigner, ObjectReader,
    ObjectWriter, RefPublication, RefStore, RepositoryLayout,
};

/// A `BundleManifest` for tests that re-encode already-decoded `objects`/`ref_name` and only care
/// about something else (author-key tampering, a declared-count boundary) -- `encode_bundle` itself
/// derives the manifest's `declared_ref_name`/`declared_object_count` from its own `ref_name`/
/// `objects` parameters, so this only needs to supply the three fields it does not derive.
fn test_manifest() -> BundleManifest {
    BundleManifest {
        repository_format: 6,
        tool_version: "test".to_string(),
        scope: BundleScope::SingleRef,
    }
}

/// Seal a two-block `heads/main` (a Root block plus a Normal child referencing one Patch, whose
/// `CreateFile` operation itself references one Blob) into `layout`, returning the tip Block id —
/// enough to exercise a genuinely multi-block, genesis-complete export rather than a single trivial
/// object, and to exercise blob discovery through a Patch's own operations, not just a Block's
/// `snapshot_blob_ref`.
fn seal_two_block_history(
    layout: &RepositoryLayout,
) -> prikk_error::Result<prikk_object::ObjectId> {
    let mut object_store = FileObjectStore::new(layout.clone());
    object_store.write_object(&signed_patch_blob_envelope())?;
    let patch = signed_patch_envelope();
    let patch_id = object_store.write_object(&patch)?;

    let root_block = signed_block(BlockKind::Root, Vec::new(), Vec::new(), None);
    let root_block_id = object_store.write_object(&root_block)?;

    let child_block = signed_block(BlockKind::Normal, vec![root_block_id], vec![patch_id], None);
    let child_block_id = object_store.write_object(&child_block)?;

    let ref_store = RefStore::new(layout.clone());
    let ref_state = signed_ref_state_envelope("heads/main", None, child_block_id, 1);
    let ref_state_id = ref_state.object_id();
    let ref_update =
        signed_ref_update_envelope("heads/main", None, ref_state_id, child_block_id, 1);
    ref_store.publish(&RefPublication {
        ref_name: "heads/main".to_string(),
        expected_previous_ref_state_id: None,
        ref_state,
        ref_update,
    })?;
    Ok(child_block_id)
}

/// `seal_two_block_history`'s own shape, plus a `snapshot_blob_ref` on the Root block -- a distinct
/// blob (`rollback_patch_blob_envelope`'s fixed "rollback fixture\n" content, not the Patch's own
/// "patch fixture\n" one) so the two blobs never collide by content-address. Returns the tip Block id
/// and the snapshot Blob's own id (review condition two,
/// `DC-78-import-closure-validation-review-v1.md` §3: a Block's own `snapshot_blob_ref` is a blob
/// reference too, and needed its own fixture -- `seal_two_block_history`'s blocks never set it).
fn seal_two_block_history_with_snapshot_blob(
    layout: &RepositoryLayout,
) -> prikk_error::Result<(ObjectId, ObjectId)> {
    let mut object_store = FileObjectStore::new(layout.clone());
    object_store.write_object(&signed_patch_blob_envelope())?;
    let patch = signed_patch_envelope();
    let patch_id = object_store.write_object(&patch)?;

    // RFC 136 increment 1b: export validates a snapshot before carrying it, so this is a real v2
    // manifest -- empty, recomputing to the root block's own empty state.
    let snapshot_blob_id = crate::test_gates::test_support::write_snapshot_content(
        &mut object_store,
        crate::SnapshotManifest {
            entries: Vec::new(),
        }
        .encode()?,
    )?;

    let root_block = signed_block(
        BlockKind::Root,
        Vec::new(),
        Vec::new(),
        Some(snapshot_blob_id),
    );
    let root_block_id = object_store.write_object(&root_block)?;

    let child_block = signed_block(BlockKind::Normal, vec![root_block_id], vec![patch_id], None);
    let child_block_id = object_store.write_object(&child_block)?;

    let ref_store = RefStore::new(layout.clone());
    let ref_state = signed_ref_state_envelope("heads/main", None, child_block_id, 1);
    let ref_state_id = ref_state.object_id();
    let ref_update =
        signed_ref_update_envelope("heads/main", None, ref_state_id, child_block_id, 1);
    ref_store.publish(&RefPublication {
        ref_name: "heads/main".to_string(),
        expected_previous_ref_state_id: None,
        ref_state,
        ref_update,
    })?;
    Ok((child_block_id, snapshot_blob_id))
}

/// DC-53 Stage 2: a fixed-seed AUTHOR signer, distinct across callers via `discriminant` so tests
/// signing more than one Patch under this helper get distinct `key_id`s and object ids.
fn transport_test_signer(discriminant: u8) -> prikk_error::Result<Ed25519AuthorSigner> {
    Ed25519AuthorSigner::from_seed(
        format!("dc53-stage2-transport-{discriminant}"),
        &[discriminant; 32],
    )
}

/// Seal a two-block `heads/main` whose Patch carries a real AUTHOR signature from `signer`, rather
/// than `seal_two_block_history`'s fixed structural fixture -- DC-53 Stage 2's transport tests need
/// a signature `record_author_key_material`/`verify_author_signature` can actually be asked about.
/// If `record_locally` is true, `signer`'s key material is recorded on `layout` before this returns
/// (real authoring's own order, `node_authoring.rs:589`); if false, the Patch is signed but no local
/// material exists for it yet -- vector 7's starting state.
fn seal_two_block_history_with_author(
    layout: &RepositoryLayout,
    signer: &Ed25519AuthorSigner,
    record_locally: bool,
) -> prikk_error::Result<ObjectId> {
    let mut object_store = FileObjectStore::new(layout.clone());
    let blob = signed_patch_blob_envelope();
    object_store.write_object(&blob)?;

    let payload = PatchPayload {
        operations: vec![Operation {
            op_seq: 1,
            op_id: None,
            preconditions: Vec::new(),
            kind: OperationKind::CreateFile(CreateFile {
                path: "transport.txt".to_string(),
                node_id: NodeId::from_bytes([0x54; 32]),
                blob_id: blob.object_id(),
                mode: 0o100_644,
            }),
        }],
        intent: None,
        preconditions: Vec::new(),
        purpose: PatchPurpose::Normal,
        message: None,
    };
    let mut patch = ObjectEnvelope::unsigned(ObjectType::Patch, 1, payload.to_canonical_bytes()?);
    let patch_object_id = patch.object_id();
    let signature = author_signature(signer, patch_object_id)?;
    patch.add_signature(signature)?;
    let patch_id = object_store.write_object(&patch)?;

    if record_locally {
        let active_lock = ActiveLock::acquire(layout, DEFAULT_ACTIVE_NAME)?;
        record_author_key_material(
            layout,
            signer.key_id(),
            signer.public_key_bytes(),
            &active_lock,
        )?;
    }

    let root_block = signed_block(BlockKind::Root, Vec::new(), Vec::new(), None);
    let root_block_id = object_store.write_object(&root_block)?;
    let child_block = signed_block(BlockKind::Normal, vec![root_block_id], vec![patch_id], None);
    let child_block_id = object_store.write_object(&child_block)?;

    let ref_store = RefStore::new(layout.clone());
    let ref_state = signed_ref_state_envelope("heads/main", None, child_block_id, 1);
    let ref_state_id = ref_state.object_id();
    let ref_update =
        signed_ref_update_envelope("heads/main", None, ref_state_id, child_block_id, 1);
    ref_store.publish(&RefPublication {
        ref_name: "heads/main".to_string(),
        expected_previous_ref_state_id: None,
        ref_state,
        ref_update,
    })?;
    Ok(child_block_id)
}

/// Every file under `root`'s `.prikk` (lock files and the derived cache aside) with its bytes, in path order: what "nothing was written" is compared on.
fn store_bytes_for_test(root: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    fn walk(dir: &std::path::Path, out: &mut Vec<(std::path::PathBuf, Vec<u8>)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|name| name == "cache") {
                    continue;
                }
                walk(&path, out);
            } else if path.extension().is_none_or(|ext| ext != "lock") {
                out.push((path.clone(), std::fs::read(&path).unwrap_or_default()));
            }
        }
    }
    let mut out = Vec::new();
    walk(&root.join(".prikk"), &mut out);
    out.sort();
    out
}

/// Find the imported Patch in `target`'s object store by scanning for the one carrying
/// `transport.txt` -- `seal_two_block_history_with_author`'s own fixture path, distinct from
/// `seal_two_block_history`'s `a.txt`.
fn find_imported_transport_patch(target: &RepositoryLayout) -> prikk_error::Result<ObjectEnvelope> {
    // The Patch's object id is derived from its canonical payload, which the sender and receiver
    // both compute identically -- recompute it here rather than threading it through `import_bundle`'s
    // own report, which deliberately reports only counts (DC-53 Stage 2, D6/D7's own "no new
    // verification path" -- this helper is test-only introspection, not part of the transport
    // contract).
    let target_store = FileObjectStore::new(target.clone());
    let ref_state_id = read_received_pointer(target, "remotes/heads/main")?
        .ok_or_else(|| {
            prikk_error::PrikkError::Integrity("received ref state missing".to_string())
        })?
        .ref_state_id;
    let ref_state_envelope = target_store
        .read_typed(ref_state_id, ObjectType::RefState)?
        .ok_or_else(|| {
            prikk_error::PrikkError::Integrity("received RefState missing".to_string())
        })?;
    let ref_state_payload = prikk_object::RefStatePayload::decode_canonical(
        &ref_state_envelope.canonical_payload,
        ref_state_envelope.schema_version,
    )?;
    let block_envelope = target_store
        .read_typed(ref_state_payload.target_object_id, ObjectType::Block)?
        .ok_or_else(|| prikk_error::PrikkError::Integrity("received Block missing".to_string()))?;
    let block_payload =
        prikk_object::BlockPayload::decode_canonical(&block_envelope.canonical_payload)?;
    for patch_id in &block_payload.patch_ids {
        if let Some(envelope) = target_store.read_typed(*patch_id, ObjectType::Patch)? {
            return Ok(envelope);
        }
    }
    Err(prikk_error::PrikkError::Integrity(
        "no Patch found in received Block".to_string(),
    ))
}

#[test]
fn export_of_missing_ref_fails() {
    let root = unique_temp_dir("bundle-export-missing-ref");
    let layout = RepositoryLayout::init(root.clone());
    assert!(layout.is_ok());
    if let Ok(layout) = layout {
        assert!(export_bundle(&layout, "heads/main").is_err());
    }
    let _ = std::fs::remove_dir_all(root);
}

/// 0.73.0 step 1, part 6: the one per-object bound (`object_bound`, a leaf the lower layer reaches too) is the bundle's own default.
#[test]
fn the_one_per_object_bound_is_the_bundles_own_default() {
    assert_eq!(
        crate::object_bound::DEFAULT_BOUND,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES as u64
    );
}

/// 0.52.0 step 1 Part A, item 1: the scanning logic `export_bundle` calls before encoding, exercised
/// directly against a small, test-chosen bound -- building a real over-256-MiB object just to prove
/// the comparison works would be pure cost for no more signal. Shown red on the code before this
/// part (there was no such function at all, so every object passed, however large) and green after.
#[test]
#[allow(clippy::expect_used)]
fn first_over_bound_object_index_finds_the_one_object_declaring_more_than_the_bound() {
    let small = signed_patch_envelope();
    let small_encoded_len = encode_envelope_file(&small).expect("encode small").len() as u64;
    let objects = vec![small.clone(), small.clone(), small];
    assert_eq!(
        first_over_bound_object_index(&objects, small_encoded_len).expect("scan"),
        None,
        "every object is exactly at the bound, not over it"
    );
    assert_eq!(
        first_over_bound_object_index(&objects, small_encoded_len - 1).expect("scan"),
        Some((0, small_encoded_len)),
        "every object is now one byte over a bound set just below its own size"
    );
}

#[test]
fn import_of_malformed_bytes_fails_closed() {
    let root = unique_temp_dir("bundle-import-malformed");
    let layout = RepositoryLayout::init(root.clone());
    assert!(layout.is_ok());
    if let Ok(layout) = layout {
        let options = BundleImportOptions::default_limits();
        assert!(import_bundle_from_bytes(&layout, b"not a bundle", &options).is_err());
        assert!(import_bundle_from_bytes(&layout, b"PBNDL001", &options).is_err());
        assert!(import_bundle_from_bytes(&layout, &[], &options).is_err());
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn export_then_import_carries_the_full_genesis_complete_closure() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-export-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    let child_block_id = seal_two_block_history(&source)?;

    let (report, bytes) = export_bundle(&source, "heads/main")?;
    assert_eq!(report.ref_name, "heads/main");
    assert_eq!(report.tip_block_id, child_block_id);
    // RefState + 2 Blocks + 1 Patch + 1 Blob (the Patch's CreateFile references it) = 5 objects;
    // no Attestation in this fixture.
    assert_eq!(report.object_count, 5);

    let target_root = unique_temp_dir("bundle-import-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let import_report =
        import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits())?;
    assert_eq!(import_report.ref_name, "remotes/heads/main");
    assert_eq!(import_report.object_count, 5);
    assert_eq!(import_report.written_object_count, 5);

    let pointer = read_received_pointer(&target, "remotes/heads/main")?;
    assert!(pointer.is_some());
    if let Some(pointer) = pointer {
        assert_eq!(pointer.ref_state_id, import_report.ref_state_id);
    }

    let target_objects = FileObjectStore::new(target.clone());
    assert!(
        target_objects
            .read_typed(child_block_id, ObjectType::Block)?
            .is_some()
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// RFC 134 §8, §3.2: a repository containing genuine v1 (schema 1, `dup_index`-positional
/// identity) `EditText` history must still `bundle export`/`import`/verify cleanly through the
/// post-§8 code -- demonstrated, not assumed. `PATCH_TEXT_SPAN_V2_SCHEMA`'s admission and the new
/// decode-side tag-10/11 schema gate touch the same code paths this exercises end to end.
#[test]
fn export_then_import_carries_genuine_v1_edit_text_history() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-v1-edittext-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    publish_text_create_then_edit_block_v1(&source, b"hello world\n", b"hello prikk\n")?;
    let source_checked = crate::verify_repository(&source)?.checked_objects;
    assert!(
        source_checked.is_some_and(|count| count > 0),
        "source must verify at least one object"
    );

    let (report, bytes) = export_bundle(&source, "heads/main")?;
    assert_eq!(report.ref_name, "heads/main");

    let target_root = unique_temp_dir("bundle-v1-edittext-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let import_report =
        import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits())?;
    assert_eq!(import_report.ref_name, "remotes/heads/main");
    assert_eq!(import_report.object_count, report.object_count);
    assert_eq!(import_report.written_object_count, report.object_count);

    assert_eq!(
        crate::verify_repository(&target)?.checked_objects,
        source_checked,
        "target must verify exactly what source verified"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// RFC 102 Stage 6 Step 2, design-v1.md §15.8: `import_bundle` acquires the `ReceivedIndex`
/// container lock -- the gap the received-index concurrency investigation surfaced in the first
/// place (`FINDINGS.md`), closed here. Proven the same way as the ref/trust equivalents: hold the
/// lock externally, observe the refusal, release, observe success. Object writes must not have
/// happened either -- the lock is acquired after them, so a refused import still leaves the target
/// repository's received-index untouched, but confirming the objects themselves aren't silently
/// re-imported on retry is the property this test also checks.
#[test]
fn import_refuses_while_received_index_lock_is_externally_held() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-lock-conflict-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;

    let target_root = unique_temp_dir("bundle-lock-conflict-target");
    let target = RepositoryLayout::init(target_root.clone())?;

    let held = acquire_container_locks(&target, &[LockableContainer::ReceivedIndex])?;
    assert!(
        import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits()).is_err()
    );
    assert!(read_received_pointer(&target, "remotes/heads/main")?.is_none());
    drop(held);

    let report = import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits())?;
    assert_eq!(report.ref_name, "remotes/heads/main");
    assert!(read_received_pointer(&target, "remotes/heads/main")?.is_some());

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

#[test]
fn import_never_writes_a_local_ref_pointer() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-negctrl-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;

    let target_root = unique_temp_dir("bundle-negctrl-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let ref_store = RefStore::new(target.clone());
    let before = ref_store.list_ref_pointers()?;
    assert!(before.is_empty());

    import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits())?;

    let after = RefStore::new(target.clone()).list_ref_pointers()?;
    assert_eq!(
        before, after,
        "bundle import must never advance or create a local heads/*-or-tags/* ref pointer"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

#[test]
fn reimporting_the_same_bundle_is_idempotent() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-reimport-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;

    let target_root = unique_temp_dir("bundle-reimport-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let options = BundleImportOptions::default_limits();
    let first = import_bundle_from_bytes(&target, &bytes, &options)?;
    assert_eq!(first.written_object_count, 5);

    let second = import_bundle_from_bytes(&target, &bytes, &options)?;
    assert_eq!(second.written_object_count, 0);
    assert_eq!(second.ref_state_id, first.ref_state_id);

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// DC-86 criterion 3, the negative control: a bundle whose declared object count is exactly at the
/// limit is accepted, and the identical bundle against a limit one below its actual count is refused.
/// A bound nobody has seen fire is a bound nobody knows exists.
#[test]
fn import_object_count_limit_fires_exactly_at_the_boundary() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-limit-count-boundary-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (report, bytes) = export_bundle(&source, "heads/main")?;
    assert_eq!(report.object_count, 5);

    let under_root = unique_temp_dir("bundle-limit-count-boundary-under");
    let under_target = RepositoryLayout::init(under_root.clone())?;
    let refused = import_bundle_from_bytes(
        &under_target,
        &bytes,
        &BundleImportOptions::default_limits().with_max_object_count(4),
    );
    assert!(
        refused.is_err(),
        "a limit one below the actual count (5) must refuse"
    );

    let at_root = unique_temp_dir("bundle-limit-count-boundary-at");
    let at_target = RepositoryLayout::init(at_root.clone())?;
    let accepted = import_bundle_from_bytes(
        &at_target,
        &bytes,
        &BundleImportOptions::default_limits().with_max_object_count(5),
    );
    assert!(
        accepted.is_ok(),
        "a limit exactly at the actual count (5) must accept"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(under_root);
    let _ = std::fs::remove_dir_all(at_root);
    Ok(())
}

/// The same negative control for the total-bytes bound: one byte short of the encoded bundle's own
/// length refuses; the exact length accepts.
#[test]
fn import_total_bytes_limit_fires_exactly_at_the_boundary() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-limit-bytes-boundary-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;

    let under_root = unique_temp_dir("bundle-limit-bytes-boundary-under");
    let under_target = RepositoryLayout::init(under_root.clone())?;
    let refused = import_bundle_from_bytes(
        &under_target,
        &bytes,
        &BundleImportOptions::default_limits().with_max_total_bytes(bytes.len() - 1),
    );
    assert!(
        refused.is_err(),
        "a byte limit one below the bundle's own length must refuse"
    );

    let at_root = unique_temp_dir("bundle-limit-bytes-boundary-at");
    let at_target = RepositoryLayout::init(at_root.clone())?;
    let accepted = import_bundle_from_bytes(
        &at_target,
        &bytes,
        &BundleImportOptions::default_limits().with_max_total_bytes(bytes.len()),
    );
    assert!(
        accepted.is_ok(),
        "a byte limit exactly at the bundle's own length must accept"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(under_root);
    let _ = std::fs::remove_dir_all(at_root);
    Ok(())
}

/// DC-86 criterion 2, measured rather than asserted: a refused over-limit import leaves the target's
/// object store with exactly the same object count as before the attempt — "it returned an error"
/// does not by itself prove nothing was written.
#[test]
fn import_refused_over_the_object_count_limit_writes_nothing() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-limit-writes-nothing-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;

    let target_root = unique_temp_dir("bundle-limit-writes-nothing-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let before = crate::verify_repository(&target)?.checked_objects;

    let refused = import_bundle_from_bytes(
        &target,
        &bytes,
        &BundleImportOptions::default_limits().with_max_object_count(4),
    );
    assert!(refused.is_err());

    let after = crate::verify_repository(&target)?.checked_objects;
    assert_eq!(
        before, after,
        "a refused import must leave the object store's checked-object count unchanged"
    );
    assert_eq!(before, Some(0));

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// DC-53 Stage 2, §7 vector 7: a bundle whose author-key section omits a key for a Patch it
/// contains -- material is optional per-author -- must still import, and the Patch must read
/// Unverifiable, not Sound and not a failure.
#[test]
fn dc53_stage2_vector7_omitted_material_imports_as_unverifiable() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc53-vector7-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    let signer = transport_test_signer(0xa1)?;
    seal_two_block_history_with_author(&source, &signer, false)?;

    let (report, bytes) = export_bundle(&source, "heads/main")?;
    assert_eq!(
        report.author_key_count, 0,
        "no local material exists for this key_id, so the section must omit it"
    );

    let target_root = unique_temp_dir("dc53-vector7-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let import_report =
        import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits())?;
    assert_eq!(import_report.recorded_author_key_count, 0);

    let imported_patch = find_imported_transport_patch(&target)?;
    let outcome = verify_author_signature(&target, &imported_patch)?;
    assert_eq!(
        outcome,
        Some((signer.key_id().to_string(), false)),
        "expected Unverifiable, got {outcome:?}"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// Positive control alongside vector 7: material that *is* recorded locally transports and the
/// imported Patch reads Sound, not merely "not a failure" -- `Unverifiable` would also pass that
/// weaker bar.
#[test]
fn dc53_stage2_transported_material_imports_as_sound() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc53-vector-sound-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    let signer = transport_test_signer(0xa2)?;
    seal_two_block_history_with_author(&source, &signer, true)?;

    let (report, bytes) = export_bundle(&source, "heads/main")?;
    assert_eq!(report.author_key_count, 1);

    let target_root = unique_temp_dir("dc53-vector-sound-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let import_report =
        import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits())?;
    assert_eq!(import_report.recorded_author_key_count, 1);

    let imported_patch = find_imported_transport_patch(&target)?;
    let outcome = verify_author_signature(&target, &imported_patch)?;
    assert_eq!(outcome, Some((signer.key_id().to_string(), true)));

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// DC-53 Stage 2, §7 vector 8, **as amended by 0.70.0 fix 6** (design-stage-2-v1 §4): a bundle whose author-key section carries a key that does not verify the Patch's signature -- the
/// transport-layer forgery case, and a flipped bit in the carried key -- is **refused before the first write**: every import judges a new Patch's author signatures against the keys this
/// repository holds and the keys the bundle carries (D7 used to record the material and let `verify` decide, which left a wrong key recorded and the undamaged file refused afterwards as a
/// key rotation). Nothing is written and no key is recorded; no trust is given.
#[test]
fn dc53_stage2_vector8_a_transported_key_that_does_not_verify_reads_failed()
-> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc53-vector8-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    let signer = transport_test_signer(0xa3)?;
    seal_two_block_history_with_author(&source, &signer, true)?;

    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let (ref_name, objects, mut author_keys, _manifest) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    assert_eq!(author_keys.len(), 1);
    if let Some(entry) = author_keys.first_mut() {
        // Swap in an unrelated public key for the same key_id -- the forgery this vector targets.
        entry.public_key = [0xbb; 32];
    }
    let tampered = encode_bundle(&ref_name, &objects, &author_keys, &test_manifest())?;

    let target_root = unique_temp_dir("dc53-vector8-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let before = store_bytes_for_test(&target_root);
    let refused =
        import_bundle_from_bytes(&target, &tampered, &BundleImportOptions::default_limits());
    let Err(error) = refused else {
        return Err(prikk_error::PrikkError::Integrity(
            "a carried key that does not verify the signature must refuse the import".to_string(),
        ));
    };
    assert!(
        error
            .to_string()
            .contains("whose author signature does not verify"),
        "{error}"
    );
    assert_eq!(
        store_bytes_for_test(&target_root),
        before,
        "nothing was written"
    );
    assert!(
        crate::author::author_key_index::lookup_author_key_entries(&target, signer.key_id())?
            .is_empty(),
        "no key was recorded"
    );
    // The undamaged file is not refused afterwards (the point of the amendment).
    import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits())?;

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// DC-53 Stage 2, D7/C2: a bundle whose own author-key section carries two different public keys
/// for one `key_id` must be refused before any write -- a hostile or merely stale bundle must not
/// be able to leave a receiver with an unresolvable, permanently unverifiable `key_id`.
#[test]
fn import_rejects_a_bundle_whose_author_key_section_disagrees_with_itself()
-> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc53-bundle-internal-conflict-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    let signer = transport_test_signer(0xa4)?;
    seal_two_block_history_with_author(&source, &signer, true)?;

    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let (ref_name, objects, mut author_keys, _manifest) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    assert_eq!(author_keys.len(), 1);
    let key_id = author_keys
        .first()
        .map(|entry| entry.key_id.clone())
        .ok_or_else(|| {
            prikk_error::PrikkError::Integrity("expected one decoded author-key entry".to_string())
        })?;
    author_keys.push(AuthorKeyEntry {
        key_id: key_id.clone(),
        public_key: [0xcc; 32],
    });
    let hostile = encode_bundle(&ref_name, &objects, &author_keys, &test_manifest())?;

    let target_root = unique_temp_dir("dc53-bundle-internal-conflict-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let before = crate::verify_repository(&target)?.checked_objects;
    let result =
        import_bundle_from_bytes(&target, &hostile, &BundleImportOptions::default_limits());
    assert!(
        result.is_err(),
        "a bundle whose own author-key section disagrees with itself must be refused"
    );
    let after = crate::verify_repository(&target)?.checked_objects;
    assert_eq!(
        before, after,
        "refused before any write -- the object store must be untouched"
    );
    assert_eq!(before, Some(0));
    // DC-53 Stage 2 implementation review v1, C1: the object store is not the container this
    // check protects -- the hazard is a partial write to the author-key container itself, which
    // has no prune/repair path. Asserted directly, not inferred from the object store happening
    // to move together with it (a coincidence of today's ordering, not a guarantee).
    assert_eq!(
        lookup_author_key_entries(&target, &key_id)?,
        Vec::new(),
        "a refused hostile bundle must leave no author-key entry behind, not even the attacker's \
         first-listed one"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// DC-53 Stage 2, D7: reusing Step 1's `record_author_key_material` at import means a transported
/// key conflicting with material this receiver *already* has locally is refused too -- distinct
/// from the bundle-internal case above, and the receiver's own existing material must survive
/// untouched.
#[test]
fn import_rejects_a_transported_key_conflicting_with_local_material() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc53-import-local-conflict-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    let signer = transport_test_signer(0xa5)?;
    seal_two_block_history_with_author(&source, &signer, true)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;

    let target_root = unique_temp_dir("dc53-import-local-conflict-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let active_lock = ActiveLock::acquire(&target, DEFAULT_ACTIVE_NAME)?;
    record_author_key_material(&target, signer.key_id(), [0xdd; 32], &active_lock)?;
    drop(active_lock);

    let result = import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits());
    assert!(
        result.is_err(),
        "a transported key conflicting with existing local material must be refused"
    );
    assert!(
        read_received_pointer(&target, "remotes/heads/main")?.is_none(),
        "a refused import must not create the received pointer"
    );
    let entries = lookup_author_key_entries(&target, signer.key_id())?;
    assert_eq!(
        entries,
        vec![AuthorKeyEntry {
            key_id: signer.key_id().to_string(),
            public_key: [0xdd; 32],
        }],
        "the transported conflicting key must never be recorded -- {entries:?}"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// DC-53 Stage 2 follow-up (`multi-key-import-partial-write-v1.md`): with `m > 1` transported keys,
/// a conflict at a later entry must not leave an earlier, non-conflicting entry durably recorded --
/// the container that leak would land in has no prune, no compaction and no repair. Built by
/// exporting one signer's real bundle, then splicing in a second, synthetic transported key whose
/// `key_id` the target already holds under a *different* public key -- the first entry has nothing
/// wrong with it; the second is the one that must refuse the whole import.
#[test]
fn import_rejects_a_later_conflicting_key_without_recording_an_earlier_one()
-> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc53-multi-key-import-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    let signer_a = transport_test_signer(0xb1)?;
    seal_two_block_history_with_author(&source, &signer_a, true)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let (ref_name, objects, mut author_keys, _manifest) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    assert_eq!(
        author_keys.len(),
        1,
        "expected exactly one transported key from a single-author export"
    );

    let signer_b = transport_test_signer(0xb2)?;
    author_keys.push(AuthorKeyEntry {
        key_id: signer_b.key_id().to_string(),
        public_key: signer_b.public_key_bytes(),
    });
    let hostile = encode_bundle(&ref_name, &objects, &author_keys, &test_manifest())?;

    let target_root = unique_temp_dir("dc53-multi-key-import-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let active_lock = ActiveLock::acquire(&target, DEFAULT_ACTIVE_NAME)?;
    record_author_key_material(&target, signer_b.key_id(), [0xdd; 32], &active_lock)?;
    drop(active_lock);

    let result =
        import_bundle_from_bytes(&target, &hostile, &BundleImportOptions::default_limits());
    assert!(
        result.is_err(),
        "a later transported key conflicting with local material must refuse the whole import"
    );
    assert!(
        read_received_pointer(&target, "remotes/heads/main")?.is_none(),
        "a refused import must not create the received pointer"
    );
    assert_eq!(
        lookup_author_key_entries(&target, signer_a.key_id())?,
        Vec::new(),
        "the earlier entry, which conflicted with nothing, must not have been recorded either -- \
         the whole import is refused before any entry is written"
    );
    assert_eq!(
        lookup_author_key_entries(&target, signer_b.key_id())?,
        vec![AuthorKeyEntry {
            key_id: signer_b.key_id().to_string(),
            public_key: [0xdd; 32],
        }],
        "the target's own pre-existing material for the conflicting key_id must survive untouched"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// `multi-key-import-partial-write-v1.md` §5.3: re-importing an unchanged bundle must stay
/// idempotent under the new pre-validation pass too -- a repeat import must hit
/// `check_author_key_conflict`'s `AlreadyRecorded` outcome, not a manufactured conflict, and must
/// not grow the container.
#[test]
fn reimporting_the_same_bundle_records_no_new_author_key_entries() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc53-multi-key-reimport-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    let signer = transport_test_signer(0xb3)?;
    seal_two_block_history_with_author(&source, &signer, true)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;

    let target_root = unique_temp_dir("dc53-multi-key-reimport-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let options = BundleImportOptions::default_limits();
    import_bundle_from_bytes(&target, &bytes, &options)?;
    let after_first = lookup_author_key_entries(&target, signer.key_id())?;
    assert_eq!(after_first.len(), 1);

    import_bundle_from_bytes(&target, &bytes, &options)?;
    let after_second = lookup_author_key_entries(&target, signer.key_id())?;
    assert_eq!(
        after_second, after_first,
        "re-importing an unchanged bundle must not grow the author-key container"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// DC-53 Stage 2, §1's ratified edge case: exporting a `key_id` whose *local* material already
/// disagrees with itself (only reachable via a legacy pre-Stage-2 state, planted directly here)
/// must fail the export rather than silently pick one of the two conflicting keys -- presenting the
/// receiver with an arbitrarily-chosen key would look like a provenance claim this sender's own
/// repository does not actually make.
#[test]
fn export_fails_when_local_material_already_conflicts_for_an_exported_key_id()
-> prikk_error::Result<()> {
    let root = unique_temp_dir("dc53-export-local-conflict");
    let layout = RepositoryLayout::init(root.clone())?;
    let signer = transport_test_signer(0xa6)?;
    seal_two_block_history_with_author(&layout, &signer, true)?;
    force_conflicting_author_key_entry_for_test(&layout, signer.key_id(), [0xee; 32])?;

    let result = export_bundle(&layout, "heads/main");
    assert!(
        result.is_err(),
        "export must refuse rather than silently pick one of two conflicting local keys"
    );

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// DC-53 Stage 2, C1 (plan review): the author-key section's own declared count needs the same
/// DC-86 bound the object count already has -- a second declared count in a format a hostile
/// sender fully controls, with no bound, would reopen the hole DC-86 closed.
#[test]
fn author_key_count_limit_fires_exactly_at_the_boundary() -> prikk_error::Result<()> {
    let ref_name = "heads/main".to_string();
    let objects: Vec<ObjectEnvelope> = Vec::new();
    let author_keys = vec![
        AuthorKeyEntry {
            key_id: "a".to_string(),
            public_key: [1; 32],
        },
        AuthorKeyEntry {
            key_id: "b".to_string(),
            public_key: [2; 32],
        },
    ];
    let bytes = encode_bundle(&ref_name, &objects, &author_keys, &test_manifest())?;

    let refused = decode_bundle(&bytes, 1, DEFAULT_BUNDLE_MAX_OBJECT_BYTES);
    assert!(
        refused.is_err(),
        "a limit one below the actual author-key count (2) must refuse"
    );

    let accepted = decode_bundle(&bytes, 2, DEFAULT_BUNDLE_MAX_OBJECT_BYTES);
    assert!(
        accepted.is_ok(),
        "a limit exactly at the actual author-key count (2) must accept"
    );

    Ok(())
}

/// DC-53 Stage 2 follow-up (bundle-v1-import-regression-v1.md): the actual migration path
/// `layout.rs`'s retired-format messages promise, walked end to end. A `PBNDL001` bundle -- encoded
/// the way a Stage-1-or-earlier build really produced one, not hand-edited bytes -- must import, its
/// Patch must read `Unverifiable` (never `Sound`: this bundle carries no author-key section at all,
/// regardless of what material the sender happened to have locally), and `verify_repository` must
/// pass and say so.
#[test]
fn a_pbndl001_bundle_imports_and_its_patch_reads_unverifiable() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc53-pbndl001-import-source");
    let source = RepositoryLayout::init(source_root.clone())?;

    // A genuinely, fully sealed history -- real commit, real seal, real adopted maintainer -- not
    // the lightweight `signed_block` structural fixture other tests in this file use, which never
    // computes a real state-merkle-root and so would fail `verify_repository`'s block-state stage
    // for reasons unrelated to this test. `verify passes and says so` (handoff §4) means a genuine
    // pass, not one read past unrelated fixture noise.
    let author = transport_test_signer(0xa8)?;
    let maintainer = Ed25519MaintainerSigner::from_seed("dc53-pbndl001-maintainer", &[0xa9; 32])?;
    crate::trust::add_trusted_maintainer(
        &source,
        maintainer.key_id(),
        &prikk_hash::to_hex(&maintainer.public_key_bytes()),
    )?;
    std::fs::write(source.root().join("v1-import.txt"), b"v1 import\n")?;
    crate::commit_boundary::worktree_patch::commit_worktree_changes_signed(
        &source,
        "heads/main",
        "dc53 pbndl001 fixture",
        crate::commit_boundary::worktree_patch::WorktreePatchCommitOptions::default(),
        &author,
    )?;
    // Records `author`'s key material locally on `source` as a side effect (the same production
    // path `node_authoring.rs` uses) -- the sender genuinely has material to carry, so the v1
    // path's own omission below is a real assertion, not an accident of the fixture having
    // nothing to drop.
    crate::rfc111_seal_simulation::simulate_one_seal(&source, "heads/main", &maintainer)?;

    // DC-44 increment 3: renamed from "v2" -- `export_bundle` now always emits `PBNDL003`, not
    // `PBNDL002`; only `v1_bytes` below is genuinely format-specific.
    let (_, current_bytes) = export_bundle(&source, "heads/main")?;
    let (ref_name, objects, author_keys, _manifest) = decode_bundle(
        &current_bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    assert_eq!(
        author_keys.len(),
        1,
        "sanity: the sender really did have material to carry"
    );
    let v1_bytes = encode_bundle_v1_for_test(&ref_name, &objects)?;

    let target_root = unique_temp_dir("dc53-pbndl001-import-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let import_report =
        import_bundle_from_bytes(&target, &v1_bytes, &BundleImportOptions::default_limits())?;
    assert_eq!(
        import_report.recorded_author_key_count, 0,
        "a PBNDL001 bundle carries no author-key section to record"
    );

    let imported_patch = find_imported_transport_patch(&target)?;
    let outcome = verify_author_signature(&target, &imported_patch)?;
    assert_eq!(
        outcome,
        Some((author.key_id().to_string(), false)),
        "expected Unverifiable, got {outcome:?}"
    );

    let report = crate::verify_repository(&target)?;
    assert!(
        !report.has_item_failure(),
        "verify must pass against a v1-imported repository: {report:?}"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

fn author_key_container_bytes(layout: &RepositoryLayout) -> prikk_error::Result<Vec<u8>> {
    let relative = layout.repository_relative(&layout.author_key_container_path())?;
    Ok(crate::foundation::fsutil::read_file_if_exists(
        layout.repository_mutation_root(),
        &relative,
    )?
    .unwrap_or_default())
}

/// Byte-for-byte snapshot of the received-ref index's full on-disk state: both container slots plus
/// the generation log that decides which slot is live (RFC 102 Stage 6 Step 1's compaction shape).
/// An ordinary import only ever appends to the live slot, but comparing all three files, not just
/// one, is what makes "unchanged" a real claim rather than one that only holds for today's write
/// pattern.
fn received_index_bytes(
    layout: &RepositoryLayout,
) -> prikk_error::Result<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    // 0.49.0 step 5, D11/P1: this is fixture inspection (proving a refused import's "before" and
    // "after" bytes are identical), not a production reader, so a ranged read standing in for a
    // whole one -- not a new declared scope -- is the honest fix: the guard is about production
    // reads whose cost follows the store, and this test helper's own cost already does not.
    let read = |path: std::path::PathBuf| -> prikk_error::Result<Vec<u8>> {
        let relative = layout.repository_relative(&path)?;
        Ok(crate::foundation::fsutil::read_file_range_if_exists(
            layout.repository_mutation_root(),
            &relative,
            0,
            usize::MAX,
        )?
        .unwrap_or_default())
    };
    Ok((
        read(layout.received_index_slot_path(ContainerSlot::A))?,
        read(layout.received_index_slot_path(ContainerSlot::B))?,
        read(layout.received_index_generation_log_path())?,
    ))
}

// DC-78 `import-closure-validation-handoff-v1.md` §5: `import_bundle` validates the bundle's own
// closure -- ref target, patch-referenced blobs, block-named patches, block-named parents -- before
// any write, matching `accept_exchange_artifact`'s own precedent. Each row below has its own test;
// the corresponding negative control (removing the one check that row proves) was run by hand in an
// isolated, discarded worktree per this project's own standing review discipline, not encoded here.

/// §5 row 1: a bundle whose exported ref's target does not resolve -- carried by the bundle nor
/// already local -- is refused. Built exactly as report item 3 asks: a genuine tag-ref bundle, minus
/// the Tag envelope the DC-78 tag-export fix (`d605c10`) added -- the literal shape a pre-fix
/// `export_bundle` build used to emit for a tag ref. Confirms a pre-DC-78-shaped tag bundle can
/// actually be constructed in a test, not merely asserted to exist.
#[test]
fn row1_a_bundle_whose_ref_target_is_absent_is_refused() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc78-closure-row1-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    let tip_block_id = seal_two_block_history(&source)?;
    let maintainer =
        Ed25519MaintainerSigner::from_seed("dc78-closure-row1-maintainer", &[0xc1; 32])?;
    let mut object_store = FileObjectStore::new(source.clone());
    publish_tag(
        &source,
        &mut object_store,
        "tags/v1",
        tip_block_id,
        &maintainer,
    )?;

    let (_, bytes) = export_bundle(&source, "tags/v1")?;
    let (ref_name, objects, author_keys, _manifest) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    assert!(
        objects
            .iter()
            .any(|envelope| envelope.object_type == ObjectType::Tag),
        "fixture sanity: a genuine tag bundle must carry the Tag envelope"
    );
    let pre_fix_shaped_objects: Vec<ObjectEnvelope> = objects
        .into_iter()
        .filter(|envelope| envelope.object_type != ObjectType::Tag)
        .collect();
    let pre_fix_shaped_bytes = encode_bundle(
        &ref_name,
        &pre_fix_shaped_objects,
        &author_keys,
        &test_manifest(),
    )?;

    let target_root = unique_temp_dir("dc78-closure-row1-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let result = import_bundle_from_bytes(
        &target,
        &pre_fix_shaped_bytes,
        &BundleImportOptions::default_limits(),
    );
    let err = match result {
        Ok(report) => panic!(
            "a bundle whose RefState targets a Tag object it never carried must be refused: \
             {report:?}"
        ),
        Err(err) => err,
    };
    assert!(
        err.to_string().contains("targets missing tag"),
        "unexpected error: {err}"
    );
    assert!(read_received_pointer(&target, "remotes/tags/v1")?.is_none());

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// §5 row 2: a bundle missing a blob a carried patch's operations reference is refused.
#[test]
fn row2_a_bundle_missing_a_referenced_blob_is_refused() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc78-closure-row2-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let (ref_name, objects, author_keys, _manifest) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    assert!(
        objects
            .iter()
            .any(|envelope| envelope.object_type == ObjectType::Blob),
        "fixture sanity"
    );
    let broken_objects: Vec<ObjectEnvelope> = objects
        .into_iter()
        .filter(|envelope| envelope.object_type != ObjectType::Blob)
        .collect();
    let broken_bytes = encode_bundle(&ref_name, &broken_objects, &author_keys, &test_manifest())?;

    let target_root = unique_temp_dir("dc78-closure-row2-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let result = import_bundle_from_bytes(
        &target,
        &broken_bytes,
        &BundleImportOptions::default_limits(),
    );
    let err = match result {
        Ok(report) => {
            panic!("a bundle missing a patch-referenced blob must be refused: {report:?}")
        }
        Err(err) => err,
    };
    assert!(
        err.to_string().contains("references blob"),
        "unexpected error: {err}"
    );
    assert!(read_received_pointer(&target, "remotes/heads/main")?.is_none());

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// Review condition two (`DC-78-import-closure-validation-review-v1.md` §3): a Block's own
/// `snapshot_blob_ref` is a blob reference too, on the same terms as a Patch's own operations
/// (row 2's own property, restated for the other blob-naming site). A well-formed bundle carrying
/// the snapshot blob still imports and the blob lands; a bundle missing it is refused.
#[test]
fn row2b_a_bundle_missing_a_blocks_snapshot_blob_is_refused() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc78-closure-row2b-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    let (_, snapshot_blob_id) = seal_two_block_history_with_snapshot_blob(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let (ref_name, objects, author_keys, _manifest) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    assert!(
        objects
            .iter()
            .any(|envelope| envelope.object_id() == snapshot_blob_id),
        "fixture sanity: the exported bundle must carry the block's own snapshot blob"
    );

    // Positive half: the well-formed bundle, snapshot blob included, still imports and the blob
    // actually lands.
    let good_target_root = unique_temp_dir("dc78-closure-row2b-good-target");
    let good_target = RepositoryLayout::init(good_target_root.clone())?;
    import_bundle_from_bytes(&good_target, &bytes, &BundleImportOptions::default_limits())?;
    let good_target_objects = FileObjectStore::new(good_target.clone());
    assert!(
        good_target_objects
            .read_typed(snapshot_blob_id, ObjectType::Blob)?
            .is_some(),
        "the snapshot blob must actually land in the receiving repository's store"
    );

    // Negative half: the same bundle, minus only the snapshot blob, is refused.
    let broken_objects: Vec<ObjectEnvelope> = objects
        .into_iter()
        .filter(|envelope| envelope.object_id() != snapshot_blob_id)
        .collect();
    let broken_bytes = encode_bundle(&ref_name, &broken_objects, &author_keys, &test_manifest())?;

    let target_root = unique_temp_dir("dc78-closure-row2b-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let result = import_bundle_from_bytes(
        &target,
        &broken_bytes,
        &BundleImportOptions::default_limits(),
    );
    let err = match result {
        Ok(report) => {
            panic!("a bundle missing a block's own snapshot blob must be refused: {report:?}")
        }
        Err(err) => err,
    };
    assert!(
        err.to_string().contains("names snapshot blob"),
        "unexpected error: {err}"
    );
    assert!(read_received_pointer(&target, "remotes/heads/main")?.is_none());

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(good_target_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// §5 row 3: a bundle missing a block's own named patch is refused.
#[test]
fn row3_a_bundle_missing_a_blocks_patch_is_refused() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc78-closure-row3-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let (ref_name, objects, author_keys, _manifest) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    assert!(
        objects
            .iter()
            .any(|envelope| envelope.object_type == ObjectType::Patch),
        "fixture sanity"
    );
    let broken_objects: Vec<ObjectEnvelope> = objects
        .into_iter()
        .filter(|envelope| envelope.object_type != ObjectType::Patch)
        .collect();
    let broken_bytes = encode_bundle(&ref_name, &broken_objects, &author_keys, &test_manifest())?;

    let target_root = unique_temp_dir("dc78-closure-row3-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let result = import_bundle_from_bytes(
        &target,
        &broken_bytes,
        &BundleImportOptions::default_limits(),
    );
    let err = match result {
        Ok(report) => {
            panic!("a bundle missing a block's own named patch must be refused: {report:?}")
        }
        Err(err) => err,
    };
    assert!(
        err.to_string().contains("names patch"),
        "unexpected error: {err}"
    );
    assert!(read_received_pointer(&target, "remotes/heads/main")?.is_none());

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// 0.55.0 step 3 Part 3b-iv (P1): `import`, `verify`, and `preview` all decide the manifest's own
/// declared-object-count cross-check through the identical `validate_bundle_closure` call -- not
/// three separately-maintained copies of the same check. Chosen over row 4's own rule
/// deliberately: a missing block parent is also independently caught by `preview`'s own replay
/// walk (which fails to read the same absent block for an unrelated reason), so disabling only
/// `validate_bundle_closure`'s own copy of that rule would not, by itself, prove `preview` is
/// going through the shared validator rather than a redundant safety net. The manifest
/// cross-check has no such overlap -- nothing in the replay machinery ever reads the manifest --
/// so this is the cleaner proof that the same one function's own decision now reaches all three.
/// Verified by hand (see the report): with the check disabled inside `validate_bundle_closure`,
/// all three calls below wrongly return `Ok`; restored, this test is green.
#[test]
fn the_shared_closure_validator_enforces_the_same_rule_for_all_three_commands()
-> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc78-closure-shared-validator-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let (ref_name, objects, author_keys, manifest) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    let Some(manifest) = manifest else {
        return Err(prikk_error::PrikkError::Integrity(
            "fixture sanity: a real export carries a manifest".to_string(),
        ));
    };
    let manifest = BundleManifest {
        repository_format: manifest.repository_format,
        tool_version: manifest.tool_version,
        scope: manifest.scope,
    };
    let broken_bytes = encode_bundle_with_wrong_manifest_object_count(
        &ref_name,
        &objects,
        &author_keys,
        &manifest,
    )?;
    let options = BundleImportOptions::default_limits();

    let import_target_root = unique_temp_dir("dc78-closure-shared-validator-import-target");
    let import_target = RepositoryLayout::init(import_target_root.clone())?;
    let import_err = match import_bundle_from_bytes(&import_target, &broken_bytes, &options) {
        Ok(report) => {
            panic!("import must refuse a manifest whose declared object count is wrong: {report:?}")
        }
        Err(err) => err,
    };
    assert!(
        import_err.to_string().contains("declares"),
        "unexpected error: {import_err}"
    );

    let verify_err = match verify_bundle_from_bytes(&broken_bytes, &options) {
        Ok(report) => {
            panic!("verify must refuse a manifest whose declared object count is wrong: {report:?}")
        }
        Err(err) => err,
    };
    assert!(
        verify_err.to_string().contains("declares"),
        "unexpected error: {verify_err}"
    );

    let preview_target_root = unique_temp_dir("dc78-closure-shared-validator-preview-target");
    let preview_target = RepositoryLayout::init(preview_target_root.clone())?;
    let preview_err =
        match preview_bundle_from_bytes(&preview_target, &broken_bytes, &options, "heads/main") {
            Ok(report) => panic!(
                "preview must refuse a manifest whose declared object count is wrong: {report:?}"
            ),
            Err(err) => err,
        };
    assert!(
        preview_err.to_string().contains("declares"),
        "unexpected error: {preview_err}"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(import_target_root);
    let _ = std::fs::remove_dir_all(preview_target_root);
    Ok(())
}

/// §5 row 4: a bundle missing a block's own named parent is refused.
#[test]
fn row4_a_bundle_missing_a_blocks_parent_is_refused() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc78-closure-row4-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    let child_block_id = seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let (ref_name, objects, author_keys, _manifest) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    let is_root_block = |envelope: &ObjectEnvelope| {
        envelope.object_type == ObjectType::Block && envelope.object_id() != child_block_id
    };
    assert!(
        objects.iter().any(is_root_block),
        "fixture sanity: the root block must be present before removal"
    );
    let broken_objects: Vec<ObjectEnvelope> = objects
        .into_iter()
        .filter(|envelope| !is_root_block(envelope))
        .collect();
    let broken_bytes = encode_bundle(&ref_name, &broken_objects, &author_keys, &test_manifest())?;

    let target_root = unique_temp_dir("dc78-closure-row4-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let result = import_bundle_from_bytes(
        &target,
        &broken_bytes,
        &BundleImportOptions::default_limits(),
    );
    let err = match result {
        Ok(report) => {
            panic!("a bundle missing a block's own named parent must be refused: {report:?}")
        }
        Err(err) => err,
    };
    assert!(
        err.to_string().contains("names parent"),
        "unexpected error: {err}"
    );
    assert!(read_received_pointer(&target, "remotes/heads/main")?.is_none());

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// §5 row 5: objects already held locally satisfy "present" -- the ordinary incremental case, not an
/// edge case (handoff §2/§5's own warning: this is the row most likely to be got wrong). Two
/// independent partial-bundle scenarios, one per surviving call site (review condition one,
/// `DC-78-import-closure-validation-review-v1.md` §2: the first version of this test only pinned the
/// patch and parent sites, not the blob site -- the blob happened to always ride along inside the
/// bundle whenever the Patch that references it did, so the blob check's own local-fallback half was
/// never actually exercised).
///
/// Scenario A hand-truncates a genuine bundle down to only its RefState and tip Block, after
/// pre-seeding the receiver with the Root block, Patch, and Blob directly -- pins the block's own
/// patch-presence and parent-presence checks (item 3, item 4).
///
/// Scenario B carries everything *except* the Blob -- RefState, both Blocks, and the Patch that
/// references it -- after pre-seeding only the Blob directly. This is what actually exercises the
/// blob-presence check's local-fallback half (item 2): that check only ever scans blobs referenced by
/// a Patch's operations, and it only scans a Patch that is itself decoded from the bundle's own
/// bytes -- so the blob site can only be pinned by a fixture where the Patch travels with the bundle
/// but its own Blob does not.
#[test]
fn row5_objects_already_held_locally_satisfy_present() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc78-closure-row5-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    let child_block_id = seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;

    // Scenario A: item 3 (block's own patch) and item 4 (block's own parent).
    let (ref_name, objects, author_keys, _manifest) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    let target_root = unique_temp_dir("dc78-closure-row5-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let mut target_objects = FileObjectStore::new(target.clone());
    let mut carried_objects: Vec<ObjectEnvelope> = Vec::new();
    for envelope in objects {
        let already_local = match envelope.object_type {
            ObjectType::Block => envelope.object_id() != child_block_id,
            ObjectType::Patch | ObjectType::Blob => true,
            _ => false,
        };
        if already_local {
            target_objects.write_object(&envelope)?;
        } else {
            carried_objects.push(envelope);
        }
    }
    assert_eq!(
        carried_objects.len(),
        2,
        "fixture sanity: only the RefState and tip Block should remain in the partial bundle"
    );
    let partial_bytes = encode_bundle(&ref_name, &carried_objects, &author_keys, &test_manifest())?;

    let report = import_bundle_from_bytes(
        &target,
        &partial_bytes,
        &BundleImportOptions::default_limits(),
    )?;
    assert_eq!(report.object_count, 2);
    assert_eq!(
        report.written_object_count, 2,
        "the pre-seeded objects must not be double-counted as newly written"
    );
    assert!(read_received_pointer(&target, "remotes/heads/main")?.is_some());
    assert!(
        target_objects
            .read_typed(child_block_id, ObjectType::Block)?
            .is_some()
    );

    // Scenario B: item 2 (blob referenced by a carried patch's own operations).
    let (ref_name_b, objects_b, author_keys_b, _manifest_b) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    let target_b_root = unique_temp_dir("dc78-closure-row5-target-b");
    let target_b = RepositoryLayout::init(target_b_root.clone())?;
    let mut target_b_objects = FileObjectStore::new(target_b.clone());
    let mut carried_objects_b: Vec<ObjectEnvelope> = Vec::new();
    for envelope in objects_b {
        if envelope.object_type == ObjectType::Blob {
            target_b_objects.write_object(&envelope)?;
        } else {
            carried_objects_b.push(envelope);
        }
    }
    assert_eq!(
        carried_objects_b.len(),
        4,
        "fixture sanity: everything except the Blob should remain in this partial bundle"
    );
    assert!(
        carried_objects_b
            .iter()
            .any(|envelope| envelope.object_type == ObjectType::Patch),
        "fixture sanity: the Patch that references the omitted Blob must itself be carried, or \
         the blob check's own loop never runs"
    );
    let partial_bytes_b = encode_bundle(
        &ref_name_b,
        &carried_objects_b,
        &author_keys_b,
        &test_manifest(),
    )?;

    let report_b = import_bundle_from_bytes(
        &target_b,
        &partial_bytes_b,
        &BundleImportOptions::default_limits(),
    )?;
    assert_eq!(report_b.object_count, 4);
    assert_eq!(
        report_b.written_object_count, 4,
        "the pre-seeded Blob must not be double-counted as newly written"
    );
    assert!(read_received_pointer(&target_b, "remotes/heads/main")?.is_some());

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    let _ = std::fs::remove_dir_all(target_b_root);
    Ok(())
}

/// §5 row 6: a refused import writes no received pointer and records no key material. Compared
/// byte-for-byte against both the received-ref index (all three on-disk files) and the author-key
/// container, each pre-seeded with a genuine, unrelated entry first -- an empty-to-empty comparison
/// would only prove nothing was ever written to an empty container, not that a refusal leaves
/// existing state untouched (the Stage 3 review's own row 1 model, mirrored here for
/// `import_bundle`'s second receiving path). The pre-seed is a genuine successful import for the
/// *same* ref name, so this also proves a hostile re-import cannot clobber a good existing pointer.
#[test]
fn row6_a_refused_import_writes_no_pointer_and_records_no_key_material() -> prikk_error::Result<()>
{
    let good_source_root = unique_temp_dir("dc78-closure-row6-good-source");
    let good_source = RepositoryLayout::init(good_source_root.clone())?;
    seal_two_block_history(&good_source)?;
    let (_, good_bytes) = export_bundle(&good_source, "heads/main")?;

    let target_root = unique_temp_dir("dc78-closure-row6-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let good_report =
        import_bundle_from_bytes(&target, &good_bytes, &BundleImportOptions::default_limits())?;

    let unrelated_signer = transport_test_signer(0xc6)?;
    let unrelated_lock = ActiveLock::acquire(&target, DEFAULT_ACTIVE_NAME)?;
    record_author_key_material(
        &target,
        unrelated_signer.key_id(),
        unrelated_signer.public_key_bytes(),
        &unrelated_lock,
    )?;
    drop(unrelated_lock);

    let received_before = received_index_bytes(&target)?;
    let author_keys_before = author_key_container_bytes(&target)?;
    assert!(
        !received_before.0.is_empty() || !received_before.1.is_empty(),
        "fixture sanity"
    );
    assert!(!author_keys_before.is_empty(), "fixture sanity");

    // A different, hostile bundle for the SAME ref name -- row 3's shape (missing a block's own
    // named patch) -- carrying its own transportable author-key material, so "records no key
    // material" is a real assertion, not a vacuous one. Row 2's shape (a missing blob) will not do
    // here: `seal_two_block_history_with_author` and the good pre-seed above both build their Blob
    // from the same fixed fixture bytes, so it is content-addressed to the same id and the target
    // already holds it from the good import -- "already present locally" would correctly let it
    // through, proving the wrong thing for this test. The Patch and child Block differ between the
    // two fixtures (distinct paths/node ids), so removing the Patch is genuinely absent everywhere.
    let attack_signer = transport_test_signer(0xc7)?;
    let attack_source_root = unique_temp_dir("dc78-closure-row6-attack-source");
    let attack_source = RepositoryLayout::init(attack_source_root.clone())?;
    seal_two_block_history_with_author(&attack_source, &attack_signer, true)?;
    let (_, attack_bytes) = export_bundle(&attack_source, "heads/main")?;
    let (ref_name, objects, author_keys, _manifest) = decode_bundle(
        &attack_bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    assert_eq!(
        author_keys.len(),
        1,
        "fixture sanity: the attack bundle must carry material"
    );
    let broken_objects: Vec<ObjectEnvelope> = objects
        .into_iter()
        .filter(|envelope| envelope.object_type != ObjectType::Patch)
        .collect();
    let broken_bytes = encode_bundle(&ref_name, &broken_objects, &author_keys, &test_manifest())?;

    let result = import_bundle_from_bytes(
        &target,
        &broken_bytes,
        &BundleImportOptions::default_limits(),
    );
    assert!(result.is_err(), "the hostile re-import must be refused");

    let received_after = received_index_bytes(&target)?;
    let author_keys_after = author_key_container_bytes(&target)?;
    assert_eq!(
        received_before, received_after,
        "byte-for-byte: the received-ref index must be untouched by a refused import"
    );
    assert_eq!(
        author_keys_before, author_keys_after,
        "byte-for-byte: the author-key container must be untouched by a refused import"
    );

    let pointer = read_received_pointer(&target, "remotes/heads/main")?;
    assert_eq!(
        pointer.map(|pointer| pointer.ref_state_id),
        Some(good_report.ref_state_id),
        "the genuine earlier import's pointer must survive a refused re-import unchanged"
    );
    assert!(
        lookup_author_key_entries(&target, attack_signer.key_id())?.is_empty(),
        "the attack bundle's own key material must not be recorded"
    );

    let _ = std::fs::remove_dir_all(good_source_root);
    let _ = std::fs::remove_dir_all(attack_source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// §5 row 7 (regression guard): a well-formed bundle still imports, the current format and
/// `PBNDL001` alike. **Renamed from "v2" to "current" (DC-44 increment 3):** `export_bundle` now
/// always emits `PBNDL003`, so `bytes` below is a `PBNDL003` bundle, not `PBNDL002` -- see
/// `a_pbndl002_bundle_imports_with_no_manifest_but_recorded_author_key_material` for the dedicated,
/// real-bytes `PBNDL002` case control 2 asks for.
#[test]
fn row7_a_well_formed_bundle_still_imports_both_formats() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc78-closure-row7-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let (ref_name, objects, _author_keys, _manifest) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    let v1_bytes = encode_bundle_v1_for_test(&ref_name, &objects)?;

    let current_target_root = unique_temp_dir("dc78-closure-row7-current-target");
    let current_target = RepositoryLayout::init(current_target_root.clone())?;
    import_bundle_from_bytes(
        &current_target,
        &bytes,
        &BundleImportOptions::default_limits(),
    )?;
    assert!(read_received_pointer(&current_target, "remotes/heads/main")?.is_some());

    let v1_target_root = unique_temp_dir("dc78-closure-row7-v1-target");
    let v1_target = RepositoryLayout::init(v1_target_root.clone())?;
    import_bundle_from_bytes(
        &v1_target,
        &v1_bytes,
        &BundleImportOptions::default_limits(),
    )?;
    assert!(read_received_pointer(&v1_target, "remotes/heads/main")?.is_some());

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(current_target_root);
    let _ = std::fs::remove_dir_all(v1_target_root);
    Ok(())
}

/// DC-44 increment 3, control 2: `PBNDL002` (an author-key section, but no manifest) still
/// imports, with real bytes -- the same real export's own objects/author-keys, re-encoded in the
/// `PBNDL002` shape via `encode_bundle_v2_for_test`, not a hand-built approximation. Uses
/// `seal_two_block_history_with_author` (not the plain structural fixture) so the author-key
/// section actually carries something, the same reason the existing `PBNDL001` test does.
#[test]
fn a_pbndl002_bundle_imports_with_no_manifest_but_recorded_author_key_material()
-> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc44-manifest-pbndl002-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    // A genuinely, fully sealed history, not the lightweight `signed_block` structural fixture
    // (`seal_two_block_history_with_author`) -- see
    // `verify_of_a_real_export_succeeds_and_matches_the_export_report`'s own doc comment for why
    // this test's own `verify_repository` call below needs one that can actually pass it.
    let author = transport_test_signer(0xc1)?;
    let maintainer =
        Ed25519MaintainerSigner::from_seed("dc44-manifest-pbndl002-maintainer", &[0xc2; 32])?;
    crate::trust::add_trusted_maintainer(
        &source,
        maintainer.key_id(),
        &prikk_hash::to_hex(&maintainer.public_key_bytes()),
    )?;
    std::fs::write(
        source.root().join("dc44-pbndl002.txt"),
        b"dc44 pbndl002 fixture\n",
    )?;
    crate::commit_boundary::worktree_patch::commit_worktree_changes_signed(
        &source,
        "heads/main",
        "dc44 pbndl002 fixture",
        crate::commit_boundary::worktree_patch::WorktreePatchCommitOptions::default(),
        &author,
    )?;
    crate::rfc111_seal_simulation::simulate_one_seal(&source, "heads/main", &maintainer)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let (ref_name, objects, author_keys, _manifest) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    assert_eq!(author_keys.len(), 1, "fixture sanity: material to carry");
    let v2_bytes = encode_bundle_v2_for_test(&ref_name, &objects, &author_keys)?;

    // `verify_bundle` sees no manifest at all -- absence, not a decode failure (§4.2).
    let verify_report =
        verify_bundle_from_bytes(&v2_bytes, &BundleImportOptions::default_limits())?;
    assert_eq!(verify_report.manifest, None);
    assert_eq!(verify_report.author_key_count, 1);

    let target_root = unique_temp_dir("dc44-manifest-pbndl002-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let report =
        import_bundle_from_bytes(&target, &v2_bytes, &BundleImportOptions::default_limits())?;
    assert_eq!(report.recorded_author_key_count, 1);
    assert!(read_received_pointer(&target, "remotes/heads/main")?.is_some());
    let repository_report = crate::verify_repository(&target)?;
    assert!(
        !repository_report.has_item_failure(),
        "verify must pass against a repository that imported a PBNDL002 bundle: \
         {repository_report:?}"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// DC-44 increment 3, control 3 -- the control that proves the manifest is additive, not a
/// change to object identity. The exact same real objects, re-encoded once in the `PBNDL002` shape
/// (no manifest) and once by the real, current `export_bundle` (`PBNDL003`, with a manifest), must
/// decode to the identical set of object ids either way.
#[test]
fn object_ids_are_unchanged_across_the_pbndl003_bump() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc44-manifest-object-ids-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, current_bytes) = export_bundle(&source, "heads/main")?;
    let (ref_name, objects, author_keys, manifest) = decode_bundle(
        &current_bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    assert!(
        manifest.is_some(),
        "fixture sanity: a real export carries a manifest"
    );

    let v2_bytes = encode_bundle_v2_for_test(&ref_name, &objects, &author_keys)?;
    let (_, v2_objects, _, v2_manifest) = decode_bundle(
        &v2_bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    assert!(
        v2_manifest.is_none(),
        "fixture sanity: PBNDL002 carries no manifest"
    );

    let current_ids: std::collections::BTreeSet<ObjectId> =
        objects.iter().map(ObjectEnvelope::object_id).collect();
    let v2_ids: std::collections::BTreeSet<ObjectId> =
        v2_objects.iter().map(ObjectEnvelope::object_id).collect();
    assert_eq!(
        current_ids, v2_ids,
        "the manifest section must not change a single object's own id"
    );
    assert!(
        !current_ids.is_empty(),
        "fixture sanity: a non-trivial closure"
    );

    let _ = std::fs::remove_dir_all(source_root);
    Ok(())
}

/// DC-44 increment 3, control 4: a manifest that disagrees with the payload is refused, by both
/// `verify` and `import` -- the same treatment the bundle-internal author-key self-consistency
/// check above already gets. Three independent disagreements, each its own case: the manifest's
/// declared ref name against the bundle's own header, the manifest's declared ref name against the
/// exported RefState's own signed name, and the manifest's declared object count against how many
/// objects the bundle actually carries.
#[test]
fn a_manifest_that_disagrees_with_the_payload_is_refused_by_verify_and_import()
-> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc44-manifest-disagreement-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let (ref_name, objects, author_keys, manifest) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    let Some(manifest) = manifest else {
        return Err(prikk_error::PrikkError::Integrity(
            "fixture sanity: a real export carries a manifest".to_string(),
        ));
    };
    let manifest = BundleManifest {
        repository_format: manifest.repository_format,
        tool_version: manifest.tool_version,
        scope: manifest.scope,
    };

    let options = BundleImportOptions::default_limits();
    let target_root = unique_temp_dir("dc44-manifest-disagreement-target");

    // Case 1: the manifest's own declared object count disagrees with what the bundle actually
    // carries -- built by hand-encoding the manifest section with a wrong count, since
    // `encode_bundle` itself always derives an agreeing count from the real `objects` slice.
    let wrong_count_bytes = encode_bundle_with_wrong_manifest_object_count(
        &ref_name,
        &objects,
        &author_keys,
        &manifest,
    )?;
    assert!(verify_bundle_from_bytes(&wrong_count_bytes, &options).is_err());
    let target = RepositoryLayout::init(target_root.clone())?;
    assert!(import_bundle_from_bytes(&target, &wrong_count_bytes, &options).is_err());
    assert!(
        read_received_pointer(&target, "remotes/heads/main")?.is_none(),
        "a refused import must leave no pointer"
    );

    // Case 2: the manifest's declared ref name disagrees with the bundle's own header ref name.
    let wrong_header_bytes =
        encode_bundle_with_wrong_manifest_ref_name(&ref_name, &objects, &author_keys, &manifest)?;
    assert!(verify_bundle_from_bytes(&wrong_header_bytes, &options).is_err());
    assert!(import_bundle_from_bytes(&target, &wrong_header_bytes, &options).is_err());

    // Case 3: the manifest's declared ref name disagrees with the exported RefState's own signed
    // `ref_name` -- both the header and the manifest agree with each other, but not with the
    // signed payload underneath, so the header-vs-manifest check alone would miss this.
    let mismatched_signed_name = format!("{ref_name}-does-not-exist");
    let bytes_with_mismatched_header =
        encode_bundle(&mismatched_signed_name, &objects, &author_keys, &manifest)?;
    assert!(verify_bundle_from_bytes(&bytes_with_mismatched_header, &options).is_err());
    assert!(import_bundle_from_bytes(&target, &bytes_with_mismatched_header, &options).is_err());

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

fn encode_bundle_with_wrong_manifest_object_count(
    ref_name: &str,
    objects: &[ObjectEnvelope],
    author_keys: &[AuthorKeyEntry],
    manifest: &BundleManifest,
) -> prikk_error::Result<Vec<u8>> {
    let mut out = Vec::new();
    out.extend_from_slice(b"PBNDL003");
    push_bytes_u64(&mut out, ref_name.as_bytes())?;
    push_u64(&mut out, len_to_u64(objects.len())?);
    for envelope in objects {
        push_bytes_u64(&mut out, &encode_envelope_file(envelope)?)?;
    }
    push_u64(&mut out, len_to_u64(author_keys.len())?);
    for entry in author_keys {
        push_bytes_u64(&mut out, entry.key_id.as_bytes())?;
        out.extend_from_slice(&entry.public_key);
    }
    push_u64(&mut out, u64::from(manifest.repository_format));
    push_bytes_u64(&mut out, manifest.tool_version.as_bytes())?;
    push_bytes_u64(&mut out, ref_name.as_bytes())?;
    push_u64(&mut out, len_to_u64(objects.len())? + 1); // wrong: one more than reality
    push_u64(&mut out, 0);
    Ok(out)
}

fn encode_bundle_with_wrong_manifest_ref_name(
    ref_name: &str,
    objects: &[ObjectEnvelope],
    author_keys: &[AuthorKeyEntry],
    manifest: &BundleManifest,
) -> prikk_error::Result<Vec<u8>> {
    let mut out = Vec::new();
    out.extend_from_slice(b"PBNDL003");
    push_bytes_u64(&mut out, ref_name.as_bytes())?;
    push_u64(&mut out, len_to_u64(objects.len())?);
    for envelope in objects {
        push_bytes_u64(&mut out, &encode_envelope_file(envelope)?)?;
    }
    push_u64(&mut out, len_to_u64(author_keys.len())?);
    for entry in author_keys {
        push_bytes_u64(&mut out, entry.key_id.as_bytes())?;
        out.extend_from_slice(&entry.public_key);
    }
    push_u64(&mut out, u64::from(manifest.repository_format));
    push_bytes_u64(&mut out, manifest.tool_version.as_bytes())?;
    push_bytes_u64(&mut out, format!("{ref_name}-wrong").as_bytes())?; // wrong: disagrees with header
    push_u64(&mut out, len_to_u64(objects.len())?);
    push_u64(&mut out, 0);
    Ok(out)
}

// DC-78 bundle-export tag-ref gap follow-up (`bundle-export-tag-ref-gap-v1.md`): a tag ref must
// resolve its second hop (ref -> Tag object -> Block) and the Tag envelope itself must travel,
// not just the Block closure it points to -- omitting it hands the receiver a signed RefState
// naming an object they do not have, and their own `verify` fails on exactly that (ruling §1).

/// Publish `tag_name` (a `tags/*` ref) pointing, via a Tag object, at `target_block_id`, every
/// object genuinely MAINTAINER-signed by `maintainer` -- matching `tag.rs`'s own doc, tags are
/// "maintainer-signed, on the same terms as `seal`/`branch create`", not the dummy structural
/// signature `test_support::signed_ref_state_envelope` uses (which cannot pass a real trust check).
fn publish_tag(
    layout: &RepositoryLayout,
    object_store: &mut FileObjectStore,
    tag_name: &str,
    target_block_id: ObjectId,
    maintainer: &Ed25519MaintainerSigner,
) -> prikk_error::Result<ObjectId> {
    let (patch_set_digest, patch_count) =
        crate::compute_patch_set_digest_and_count_from_block(object_store, target_block_id)?;
    let tag_payload = TagPayload {
        name: tag_name.to_string(),
        target_block_id,
        message: None,
        created_at: 0,
        author_key_id: maintainer.key_id().to_string(),
        patch_set_digest,
        patch_count,
    };
    let mut tag_envelope =
        ObjectEnvelope::unsigned(ObjectType::Tag, 1, tag_payload.to_canonical_bytes()?);
    let tag_object_id = tag_envelope.object_id();
    tag_envelope.add_signature(crate::maintainer_signing::maintainer_signature(
        maintainer,
        ObjectType::Tag,
        tag_object_id,
    )?)?;
    let tag_id = object_store.write_object(&tag_envelope)?;

    let ref_state_payload = RefStatePayload {
        ref_name: tag_name.to_string(),
        kind: RefKind::Tag,
        target_object_id: tag_id,
        update_seq: 1,
        previous_ref_state_id: None,
        required_attestation_ids: Vec::new(),
        closed: false,
    };
    let mut ref_state_envelope = ObjectEnvelope::unsigned(
        ObjectType::RefState,
        1,
        ref_state_payload.to_canonical_bytes()?,
    );
    let ref_state_id = ref_state_envelope.object_id();
    ref_state_envelope.add_signature(crate::maintainer_signing::maintainer_signature(
        maintainer,
        ObjectType::RefState,
        ref_state_id,
    )?)?;

    let ref_update_payload = RefUpdatePayload {
        ref_name: tag_name.to_string(),
        old_ref_state_id: None,
        new_ref_state_id: ref_state_id,
        new_target_object_id: tag_id,
        update_seq: 1,
        created_at: 0,
        author_key_id: maintainer.key_id().to_string(),
    };
    let mut ref_update_envelope = ObjectEnvelope::unsigned(
        ObjectType::RefUpdate,
        1,
        ref_update_payload.to_canonical_bytes()?,
    );
    let ref_update_id = ref_update_envelope.object_id();
    ref_update_envelope.add_signature(crate::maintainer_signing::maintainer_signature(
        maintainer,
        ObjectType::RefUpdate,
        ref_update_id,
    )?)?;

    let ref_store = RefStore::new(layout.clone());
    ref_store.publish_with_object_store(
        object_store,
        &RefPublication {
            ref_name: tag_name.to_string(),
            expected_previous_ref_state_id: None,
            ref_state: ref_state_envelope,
            ref_update: ref_update_envelope,
        },
    )?;
    Ok(tag_id)
}

/// Ruling §3's required addition, stronger than asserting the Tag object is merely present:
/// exporting a tag ref succeeds, and the receiver's own `verify_repository` passes against the
/// imported result -- the property that fails today (before the fix) because the receiver holds a
/// signed RefState naming a Tag object it never received.
///
/// Uses a genuinely, fully sealed history -- real commit, real seal, real adopted maintainer, the
/// same discipline `a_pbndl001_bundle_imports_and_its_patch_reads_unverifiable` documents above --
/// not the lightweight `signed_block` structural fixture, which never computes a real
/// state-merkle-root and would fail `verify_repository`'s block-state stage for reasons unrelated
/// to this test.
#[test]
fn export_of_a_tag_ref_succeeds_and_the_imported_bundle_verifies() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc78-tag-export-source");
    let source = RepositoryLayout::init(source_root.clone())?;

    let author = transport_test_signer(0xb4)?;
    let maintainer = Ed25519MaintainerSigner::from_seed("dc78-tag-maintainer", &[0xb5; 32])?;
    crate::trust::add_trusted_maintainer(
        &source,
        maintainer.key_id(),
        &prikk_hash::to_hex(&maintainer.public_key_bytes()),
    )?;
    std::fs::write(source.root().join("dc78-tag.txt"), b"dc78 tag fixture\n")?;
    crate::commit_boundary::worktree_patch::commit_worktree_changes_signed(
        &source,
        "heads/main",
        "dc78 tag fixture",
        crate::commit_boundary::worktree_patch::WorktreePatchCommitOptions::default(),
        &author,
    )?;
    let sealed_ref_state_id =
        crate::rfc111_seal_simulation::simulate_one_seal(&source, "heads/main", &maintainer)?;
    let source_object_store = FileObjectStore::new(source.clone());
    let sealed_ref_state_envelope = source_object_store
        .read_typed(sealed_ref_state_id, ObjectType::RefState)?
        .ok_or_else(|| prikk_error::PrikkError::Integrity("missing sealed RefState".to_string()))?;
    let sealed_ref_state_payload = RefStatePayload::decode_canonical(
        &sealed_ref_state_envelope.canonical_payload,
        sealed_ref_state_envelope.schema_version,
    )?;
    let tip_block_id = sealed_ref_state_payload.target_object_id;

    let mut object_store = FileObjectStore::new(source.clone());
    let tag_id = publish_tag(
        &source,
        &mut object_store,
        "tags/v1",
        tip_block_id,
        &maintainer,
    )?;

    // RFC 154 §6: a tag's bundle never carries records (`bundle import --adopt` adopts branches only); the refusal names why.
    let refused = crate::bundle::export_bundle_with_ref_log(&source, "tags/v1")
        .err()
        .ok_or_else(|| {
            prikk_error::PrikkError::Integrity("a tag export with records was accepted".to_string())
        })?
        .to_string();
    assert!(
        refused.contains("--with-ref-log is for a branch"),
        "{refused}"
    );
    let (_, bytes) = export_bundle(&source, "tags/v1")?;

    let target_root = unique_temp_dir("dc78-tag-export-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits())?;

    let report = crate::verify_repository(&target)?;
    assert!(
        !report.has_item_failure(),
        "verify must pass against a repository that imported a tag bundle: {report:?}"
    );

    // Review condition (`DC-78-bundle-tag-gap-implementation-review-v1.md` §4): the export-side
    // closure-count test does not prove the Tag object actually *arrived* -- if import ever grew
    // object-type filtering, the exported count would stay +1 while the Tag stopped landing here,
    // and nothing above would notice. Assert arrival directly, on the receiving side, by id.
    let target_object_store = FileObjectStore::new(target.clone());
    assert!(
        target_object_store
            .read_typed(tag_id, ObjectType::Tag)?
            .is_some(),
        "the Tag object must be present in the receiving repository's store after import"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// Ruling §1's structural claim, made executable: a tag ref and a `heads/*` ref pointing at the
/// same block export the identical Block/Patch/Blob closure -- the property that says the second
/// hop landed in the right place, not merely that it landed somewhere.
#[test]
fn tag_ref_and_heads_ref_at_the_same_block_export_the_same_object_closure()
-> prikk_error::Result<()> {
    let root = unique_temp_dir("dc78-tag-vs-heads-closure");
    let layout = RepositoryLayout::init(root.clone())?;
    let tip_block_id = seal_two_block_history(&layout)?;
    let maintainer =
        Ed25519MaintainerSigner::from_seed("dc78-tag-vs-heads-maintainer", &[0xb6; 32])?;
    let mut object_store = FileObjectStore::new(layout.clone());
    publish_tag(
        &layout,
        &mut object_store,
        "tags/v1",
        tip_block_id,
        &maintainer,
    )?;

    let (_, heads_bytes) = export_bundle(&layout, "heads/main")?;
    let (_, tag_bytes) = export_bundle(&layout, "tags/v1")?;

    let (_, heads_objects, _, _) = decode_bundle(
        &heads_bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    let (_, tag_objects, _, _) = decode_bundle(
        &tag_bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;

    let closure_only = |objects: &[ObjectEnvelope]| {
        objects
            .iter()
            .filter(|envelope| {
                matches!(
                    envelope.object_type,
                    ObjectType::Block | ObjectType::Patch | ObjectType::Blob
                )
            })
            .map(|envelope| (envelope.object_type, envelope.object_id()))
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(
        closure_only(&heads_objects),
        closure_only(&tag_objects),
        "a tag ref and a heads ref at the same block must export the identical Block/Patch/Blob \
         closure"
    );
    // The tag bundle carries one more object than the heads bundle: the Tag envelope itself.
    assert_eq!(tag_objects.len(), heads_objects.len() + 1);

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

// DC-44 increment 1 (`bundle-offline-verify-handoff-v1.md`): `bundle verify`, offline. Every test
// below exercises `verify_bundle` through the same `validate_bundle_contents` `import_bundle`
// itself calls -- §2's "reuse the decode path, do not re-implement it" -- and several also run
// `import_bundle` against the identical bytes to demonstrate control 3's "verify and import
// agree" in both directions, not merely assert it.

/// Control 1: a good bundle, produced by a real `export_bundle`, verifies -- and the report
/// matches what export itself reported, field for field. A genuinely, fully sealed history --
/// real commit, real seal, real adopted maintainer, the same discipline
/// `a_pbndl001_bundle_imports_and_its_patch_reads_unverifiable` documents -- not the lightweight
/// `signed_block` structural fixture (`seal_two_block_history`), which never computes a real
/// state-merkle-root and would fail `verify_repository`'s block-state stage below for reasons
/// unrelated to this test (DC-44 increment 3, control 1's own "verify the restored repository"
/// half needs a fixture that can actually pass it).
#[test]
fn verify_of_a_real_export_succeeds_and_matches_the_export_report() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc44-verify-good");
    let source = RepositoryLayout::init(source_root.clone())?;
    let author = transport_test_signer(0xc4)?;
    let maintainer =
        Ed25519MaintainerSigner::from_seed("dc44-verify-good-maintainer", &[0xc5; 32])?;
    crate::trust::add_trusted_maintainer(
        &source,
        maintainer.key_id(),
        &prikk_hash::to_hex(&maintainer.public_key_bytes()),
    )?;
    std::fs::write(
        source.root().join("dc44-verify-good.txt"),
        b"dc44 manifest fixture\n",
    )?;
    crate::commit_boundary::worktree_patch::commit_worktree_changes_signed(
        &source,
        "heads/main",
        "dc44 manifest fixture",
        crate::commit_boundary::worktree_patch::WorktreePatchCommitOptions::default(),
        &author,
    )?;
    let sealed_ref_state_id =
        crate::rfc111_seal_simulation::simulate_one_seal(&source, "heads/main", &maintainer)?;
    let source_object_store = FileObjectStore::new(source.clone());
    let sealed_ref_state_envelope = source_object_store
        .read_typed(sealed_ref_state_id, ObjectType::RefState)?
        .ok_or_else(|| prikk_error::PrikkError::Integrity("missing sealed RefState".to_string()))?;
    let tip_block_id = RefStatePayload::decode_canonical(
        &sealed_ref_state_envelope.canonical_payload,
        sealed_ref_state_envelope.schema_version,
    )?
    .target_object_id;
    let (export_report, bytes) = export_bundle(&source, "heads/main")?;

    let verify_report = verify_bundle_from_bytes(&bytes, &BundleImportOptions::default_limits())?;
    assert_eq!(verify_report.ref_name, export_report.ref_name);
    assert_eq!(verify_report.tip_block_id, tip_block_id);
    assert_eq!(verify_report.object_count, export_report.object_count);
    assert_eq!(
        verify_report.author_key_count,
        export_report.author_key_count
    );
    // DC-44 increment 3, control 1 (round trip) + control 5 (verify reports the manifest):
    // `verify_bundle`'s own manifest must match `export_bundle`'s exactly, and it must be present
    // at all -- a real export always emits `PBNDL003`.
    assert_eq!(verify_report.manifest, Some(export_report.manifest));

    // Control 1's other half: the same bundle, imported and then verified by ordinary,
    // unmodified `verify_repository` -- the manifest changes nothing about what import writes or
    // what verify checks (module doc: "no new verification path").
    let import_target_root = unique_temp_dir("dc44-verify-good-import-target");
    let import_target = RepositoryLayout::init(import_target_root.clone())?;
    import_bundle_from_bytes(
        &import_target,
        &bytes,
        &BundleImportOptions::default_limits(),
    )?;
    let repository_report = crate::verify_repository(&import_target)?;
    assert!(
        !repository_report.has_item_failure(),
        "verify must pass against a repository that imported a PBNDL003 bundle: \
         {repository_report:?}"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(import_target_root);
    Ok(())
}

/// Control 2 (framing) + control 3 (agreement): the exact three malformed byte sequences
/// `import_of_malformed_bytes_fails_closed` already covers for import -- confirmed here to be
/// refused by `verify_bundle` too, with no repository at all.
#[test]
fn verify_rejects_the_same_malformed_bytes_import_rejects() {
    let options = BundleImportOptions::default_limits();
    assert!(verify_bundle_from_bytes(b"not a bundle", &options).is_err());
    assert!(verify_bundle_from_bytes(b"PBNDL001", &options).is_err());
    assert!(verify_bundle_from_bytes(&[], &options).is_err());
}

/// Control 2 (framing): a bundle truncated partway through its object list is refused, by both
/// `verify` and `import` -- exercising `ByteCursor`'s own "unexpected end of record" rather than
/// a bespoke truncation check, since decode is shared.
#[test]
fn verify_and_import_agree_a_truncated_bundle_is_refused() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc44-verify-truncated");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let (truncated, _) = bytes.split_at(bytes.len() / 2);
    let options = BundleImportOptions::default_limits();

    assert!(
        verify_bundle_from_bytes(truncated, &options).is_err(),
        "a truncated bundle must fail verification"
    );
    let target_root = unique_temp_dir("dc44-verify-truncated-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    assert!(
        import_bundle_from_bytes(&target, truncated, &options).is_err(),
        "the same truncated bytes must fail import too"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// Control 2 (framing): a bundle whose declared object count disagrees with what actually
/// follows -- both directions (claims more than it carries, claims fewer than it carries) --
/// refused by `verify` and `import` alike.
#[test]
fn verify_and_import_agree_a_declared_count_that_disagrees_with_content_is_refused()
-> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc44-verify-count-mismatch");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let (ref_name, objects, author_keys, _manifest) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    assert!(
        objects.len() > 1,
        "fixture sanity: need room to under-count"
    );
    let options = BundleImportOptions::default_limits();

    for declared_count in [
        len_to_u64(objects.len())? + 1, // claims one more object than it carries
        len_to_u64(objects.len())? - 1, // claims one fewer -- leaves trailing bytes unconsumed
    ] {
        let malformed_bytes =
            encode_bundle_with_declared_count(&ref_name, &objects, &author_keys, declared_count)?;
        assert!(
            verify_bundle_from_bytes(&malformed_bytes, &options).is_err(),
            "declared count {declared_count} against {} real objects must fail verification",
            objects.len()
        );
        let target_root = unique_temp_dir("dc44-verify-count-mismatch-target");
        let target = RepositoryLayout::init(target_root.clone())?;
        assert!(
            import_bundle_from_bytes(&target, &malformed_bytes, &options).is_err(),
            "the same bytes must fail import too"
        );
        let _ = std::fs::remove_dir_all(target_root);
    }

    let _ = std::fs::remove_dir_all(source_root);
    Ok(())
}

/// Hand-encode a `PBNDL002` bundle with a caller-chosen declared object count, independent of
/// `objects.len()` -- `encode_bundle` always writes the true count, so producing a disagreeing one
/// needs this sibling rather than a parameter on the real encoder (which must never be able to
/// lie about its own input).
fn encode_bundle_with_declared_count(
    ref_name: &str,
    objects: &[ObjectEnvelope],
    author_keys: &[AuthorKeyEntry],
    declared_count: u64,
) -> prikk_error::Result<Vec<u8>> {
    let mut out = Vec::new();
    out.extend_from_slice(b"PBNDL002");
    push_bytes_u64(&mut out, ref_name.as_bytes())?;
    push_u64(&mut out, declared_count);
    for envelope in objects {
        push_bytes_u64(&mut out, &encode_envelope_file(envelope)?)?;
    }
    push_u64(&mut out, len_to_u64(author_keys.len())?);
    for entry in author_keys {
        push_bytes_u64(&mut out, entry.key_id.as_bytes())?;
        out.extend_from_slice(&entry.public_key);
    }
    Ok(out)
}

/// Control 2's decisive case, and the reason this increment is worth building (§3.1): a Patch
/// object whose bytes were corrupted -- replaced with different, still individually well-formed
/// Patch content, so it decodes cleanly on its own -- recomputes to a different object id than the
/// one the child Block's own `patch_ids` names. Neither `verify` nor `import` can find "that id"
/// among the bundle's objects any more, because it no longer exists; both refuse, for the same
/// reason, via the same closure check.
#[test]
fn verify_and_import_agree_a_corrupted_object_whose_id_no_longer_matches_its_bytes_is_refused()
-> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc44-verify-corrupted-id");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let (ref_name, objects, author_keys, _manifest) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    let original_patch_id = objects
        .iter()
        .find(|envelope| envelope.object_type == ObjectType::Patch)
        .ok_or_else(|| {
            prikk_error::PrikkError::Integrity("fixture sanity: exactly one patch".to_string())
        })?
        .object_id();

    // A different, still-valid Patch payload -- different node id and path from
    // `signed_patch_envelope`'s own fixture, referencing the same blob so only the patch's own
    // identity changes, not blob closure.
    let blob_id = objects
        .iter()
        .find(|envelope| envelope.object_type == ObjectType::Blob)
        .ok_or_else(|| {
            prikk_error::PrikkError::Integrity(
                "fixture sanity: the patch's own blob travels too".to_string(),
            )
        })?
        .object_id();
    let corrupted_payload = PatchPayload {
        operations: vec![Operation {
            op_seq: 1,
            op_id: None,
            preconditions: Vec::new(),
            kind: OperationKind::CreateFile(CreateFile {
                path: "corrupted.txt".to_string(),
                node_id: NodeId::from_bytes([0x99; 32]),
                blob_id,
                mode: 0o100_644,
            }),
        }],
        intent: None,
        preconditions: Vec::new(),
        purpose: PatchPurpose::Normal,
        message: None,
    };
    let corrupted_bytes = corrupted_payload.to_canonical_bytes()?;
    let corrupted_objects: Vec<ObjectEnvelope> = objects
        .into_iter()
        .map(|mut envelope| {
            if envelope.object_type == ObjectType::Patch {
                envelope.canonical_payload = corrupted_bytes.clone();
            }
            envelope
        })
        .collect();
    let corrupted_patch_id = corrupted_objects
        .iter()
        .find(|envelope| envelope.object_type == ObjectType::Patch)
        .ok_or_else(|| {
            prikk_error::PrikkError::Integrity(
                "fixture sanity: still exactly one patch".to_string(),
            )
        })?
        .object_id();
    assert_ne!(
        original_patch_id, corrupted_patch_id,
        "fixture sanity: the corruption must actually change the recomputed id"
    );
    let corrupted_bundle_bytes = encode_bundle(
        &ref_name,
        &corrupted_objects,
        &author_keys,
        &test_manifest(),
    )?;

    let options = BundleImportOptions::default_limits();
    let verify_err = match verify_bundle_from_bytes(&corrupted_bundle_bytes, &options) {
        Ok(report) => panic!("a corrupted patch id must fail verification: {report:?}"),
        Err(err) => err,
    };
    assert!(
        verify_err.to_string().contains("names patch"),
        "expected a closure-check failure naming the missing patch id: {verify_err}"
    );

    let target_root = unique_temp_dir("dc44-verify-corrupted-id-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let import_err = match import_bundle_from_bytes(&target, &corrupted_bundle_bytes, &options) {
        Ok(report) => panic!("the same corrupted bytes must fail import too: {report:?}"),
        Err(err) => err,
    };
    assert!(
        import_err.to_string().contains("names patch"),
        "expected the identical closure-check failure at import: {import_err}"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// Control 3, the other direction: a bundle missing a patch-referenced blob is refused by
/// `verify` exactly as `row2_a_bundle_missing_a_referenced_blob_is_refused` already proves it is
/// refused by `import` -- same fixture-construction technique, both callers checked here.
#[test]
fn verify_and_import_agree_a_bundle_missing_a_referenced_blob_is_refused() -> prikk_error::Result<()>
{
    let source_root = unique_temp_dir("dc44-verify-missing-blob");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let (ref_name, objects, author_keys, _manifest) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    let broken_objects: Vec<ObjectEnvelope> = objects
        .into_iter()
        .filter(|envelope| envelope.object_type != ObjectType::Blob)
        .collect();
    let broken_bytes = encode_bundle(&ref_name, &broken_objects, &author_keys, &test_manifest())?;
    let options = BundleImportOptions::default_limits();

    let verify_err = match verify_bundle_from_bytes(&broken_bytes, &options) {
        Ok(report) => {
            panic!("a bundle missing a patch-referenced blob must fail verification: {report:?}")
        }
        Err(err) => err,
    };
    assert!(verify_err.to_string().contains("references blob"));

    let target_root = unique_temp_dir("dc44-verify-missing-blob-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let import_err = match import_bundle_from_bytes(&target, &broken_bytes, &options) {
        Ok(report) => panic!("the same bundle must fail import too: {report:?}"),
        Err(err) => err,
    };
    assert!(import_err.to_string().contains("references blob"));

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// Control 3, positive direction restated for `verify` specifically (control 1 already proves
/// `verify` accepts a good bundle; this proves `import` accepts the identical bytes too, closing
/// the loop both ways in one place).
#[test]
fn verify_and_import_agree_a_well_formed_bundle_is_accepted() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("dc44-verify-agree-good");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let options = BundleImportOptions::default_limits();

    assert!(verify_bundle_from_bytes(&bytes, &options).is_ok());

    let target_root = unique_temp_dir("dc44-verify-agree-good-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    assert!(import_bundle_from_bytes(&target, &bytes, &options).is_ok());

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// RFC 136 increment 1b: a checkpoint's manifest names a content blob no patch names -- an edited
/// file's text, stored at the checkpoint. Export carries it, import lands it and the receiver's
/// snapshot loads with its bytes; the same bundle without that blob is refused.
#[test]
fn a_bundle_carries_a_checkpoints_content_blobs_and_refuses_one_without_them()
-> prikk_error::Result<()> {
    use crate::MaintainerSigner as _;
    use prikk_object::{
        BlobKind, BlobPayload, BlockPayload, CreateFile, EditText, NodeId, Operation,
        OperationKind, PatchPayload,
    };

    let source_root = unique_temp_dir("rfc136-1b-bundle-content-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    let maintainer = crate::Ed25519MaintainerSigner::from_seed("rfc136-1b-bundle", &[0x3C; 32])?;
    crate::add_trusted_maintainer(
        &source,
        maintainer.key_id(),
        &prikk_hash::to_hex(&maintainer.public_key_bytes()),
    )?;
    let author = crate::Ed25519AuthorSigner::from_seed("rfc136-1b-bundle-author", &[0x3D; 32])?;
    let node_id = NodeId::from_bytes([0x5B; 32]);
    let (old, new) = (b"alpha beta\n", b"alpha BETA\n");
    let mut objects = FileObjectStore::new(source.clone());
    let old_blob = objects.write_object(&ObjectEnvelope::unsigned(
        ObjectType::Blob,
        1,
        BlobPayload::new(BlobKind::Text, old.to_vec()).to_canonical_bytes()?,
    ))?;
    let span = crate::text_span::plan_authored_text_span(old, new, node_id)
        .map_err(|err| prikk_error::PrikkError::Integrity(err.to_string()))?
        .ok_or_else(|| prikk_error::PrikkError::Integrity("unchanged".to_string()))?;
    let payload = PatchPayload {
        operations: vec![
            Operation {
                op_seq: 1,
                op_id: None,
                preconditions: Vec::new(),
                kind: OperationKind::CreateFile(CreateFile {
                    path: "a.txt".to_string(),
                    node_id,
                    blob_id: old_blob,
                    mode: 0o100644,
                }),
            },
            Operation {
                op_seq: 2,
                op_id: None,
                preconditions: Vec::new(),
                kind: OperationKind::EditText(EditText {
                    node_id,
                    span_id: span.span_id,
                    old_span_hash: span.old_span_hash,
                    left_anchor_hash: span.left_anchor_hash,
                    right_anchor_hash: span.right_anchor_hash,
                    replacement_text: span.replacement_text,
                    presentation_hint_line: None,
                    presentation_hint_column: None,
                    old_span_text: span.old_span_text,
                    left_anchor_len: Some(span.left_anchor_len),
                    right_anchor_len: Some(span.right_anchor_len),
                }),
            },
        ],
        intent: None,
        preconditions: Vec::new(),
        purpose: PatchPurpose::Normal,
        message: None,
    };
    let mut patch = ObjectEnvelope::unsigned(
        ObjectType::Patch,
        prikk_object::PATCH_TEXT_SPAN_V2_SCHEMA,
        payload.to_canonical_bytes()?,
    );
    let patch_id = patch.object_id();
    patch.add_signature(crate::author_signature(&author, patch_id)?)?;
    crate::Wal::for_layout(&source, crate::DEFAULT_ACTIVE_NAME).append_patch(&patch)?;
    crate::write_active_ref_metadata(&source, "heads/main")?;
    crate::rfc111_seal_simulation::simulate_one_seal(&source, "heads/main", &maintainer)?;

    let tip = crate::refs::read_current_ref_tip_block(&source, &objects, "heads/main")?;
    let block_envelope = objects
        .read_typed(tip, ObjectType::Block)?
        .ok_or_else(|| prikk_error::PrikkError::Integrity("tip missing".to_string()))?;
    let block = BlockPayload::decode_canonical(&block_envelope.canonical_payload)?;
    let edited_blob_id = ObjectId::from_canonical_payload(
        ObjectType::Blob,
        1,
        &BlobPayload::new(BlobKind::Text, new.to_vec()).to_canonical_bytes()?,
    );
    assert!(
        block.snapshot_blob_ref.is_some(),
        "fixture sanity: the root block is a checkpoint"
    );

    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let (ref_name, carried, author_keys, _manifest) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    assert!(
        carried
            .iter()
            .any(|envelope| envelope.object_id() == edited_blob_id),
        "the export carries the edited content blob no patch names"
    );

    let good_root = unique_temp_dir("rfc136-1b-bundle-content-good");
    let good = RepositoryLayout::init(good_root.clone())?;
    import_bundle_from_bytes(&good, &bytes, &BundleImportOptions::default_limits())?;
    let good_objects = FileObjectStore::new(good.clone());
    let files = crate::snapshot::load_block_snapshot(&good_objects, tip, &block)?
        .ok_or_else(|| prikk_error::PrikkError::Integrity("no snapshot".to_string()))?;
    assert_eq!(
        files
            .iter()
            .map(|file| file.bytes.clone())
            .collect::<Vec<_>>(),
        vec![new.to_vec()],
        "the receiver's snapshot loads with the edited bytes"
    );

    let broken: Vec<ObjectEnvelope> = carried
        .into_iter()
        .filter(|envelope| envelope.object_id() != edited_blob_id)
        .collect();
    let broken_bytes = encode_bundle(&ref_name, &broken, &author_keys, &test_manifest())?;
    let broken_root = unique_temp_dir("rfc136-1b-bundle-content-broken");
    let broken_target = RepositoryLayout::init(broken_root.clone())?;
    let err = match import_bundle_from_bytes(
        &broken_target,
        &broken_bytes,
        &BundleImportOptions::default_limits(),
    ) {
        Ok(report) => {
            panic!("a bundle missing a checkpoint's content blob must be refused: {report:?}")
        }
        Err(err) => err,
    };
    assert!(
        err.to_string().contains("names content blob"),
        "unexpected error: {err}"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(good_root);
    let _ = std::fs::remove_dir_all(broken_root);
    Ok(())
}

// A refused import writes nothing. Every control below compares the whole `.prikk` directory byte for
// byte, not one container: "nothing" is only a claim if every file is in it.

/// A source repository whose history is signed by `signer`, exported, and a target that already binds
/// `signer`'s key id to a different public key.
fn conflicting_import_fixture(
    tag: &str,
) -> prikk_error::Result<(
    std::path::PathBuf,
    std::path::PathBuf,
    RepositoryLayout,
    Vec<u8>,
)> {
    let source_root = unique_temp_dir(&format!("{tag}-source"));
    let source = RepositoryLayout::init(source_root.clone())?;
    let signer = transport_test_signer(0xc3)?;
    seal_two_block_history_with_author(&source, &signer, true)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;

    let target_root = unique_temp_dir(&format!("{tag}-target"));
    let target = RepositoryLayout::init(target_root.clone())?;
    Ok((source_root, target_root, target, bytes))
}

/// The case that shipped: the target already binds the bundle's author key id to a different key.
/// The import must refuse, and the repository must be byte-identical afterwards — before, every
/// object in the bundle was written first and the refusal came after.
#[test]
fn an_import_refused_for_a_conflicting_author_key_writes_nothing() -> prikk_error::Result<()> {
    let (source_root, target_root, target, bytes) =
        conflicting_import_fixture("import-conflict-writes-nothing")?;
    let signer = transport_test_signer(0xc3)?;
    let active_lock = ActiveLock::acquire(&target, DEFAULT_ACTIVE_NAME)?;
    record_author_key_material(&target, signer.key_id(), [0xdd; 32], &active_lock)?;
    drop(active_lock);

    let before = crate::test_gates::test_support::repository_bytes(&target)?;
    let result = import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits());
    assert!(
        matches!(&result, Err(error) if refusal_id_and_message(error).is_some_and(|(id, message)| id == "author-key-conflict" && message.contains("already has a different recorded public key"))),
        "the conflict must refuse the import: {result:?}"
    );
    assert_eq!(
        crate::test_gates::test_support::repository_bytes(&target)?,
        before,
        "a refused import must leave every file under .prikk unchanged"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// A conflicting key recorded by another writer after the bundle's own header is read but before
/// the import takes its locks: the check inside the lock sees it, so the import still refuses and
/// still writes nothing. 0.55.0 step 3 Part 3b-i2 (Q1): the structural and closure checks that used
/// to run in this same window, before any lock, now run inside the locked streaming pass together
/// with admission -- so this seam, fired at the identical point, now proves that the *whole*
/// locked decision sees a concurrent writer acting here, not only the author-key-conflict check
/// this test happens to target.
#[test]
fn a_key_recorded_concurrently_before_the_lock_still_refuses_with_nothing_written()
-> prikk_error::Result<()> {
    let (source_root, target_root, target, bytes) =
        conflicting_import_fixture("import-conflict-concurrent")?;
    let signer = transport_test_signer(0xc3)?;
    let before = crate::test_gates::test_support::repository_bytes(&target)?;

    let concurrent = target.clone();
    let key_id = signer.key_id().to_string();
    // The seam cannot return an error, so it reports whether the concurrent writer really recorded
    // its key; the test asserts that below rather than letting a failed recording pass silently.
    let recorded = std::rc::Rc::new(std::cell::Cell::new(false));
    let recorded_in_seam = std::rc::Rc::clone(&recorded);
    crate::bundle::before_import_lock_for_test(move || {
        recorded_in_seam.set(
            ActiveLock::acquire(&concurrent, DEFAULT_ACTIVE_NAME).is_ok_and(|lock| {
                record_author_key_material(&concurrent, &key_id, [0xee; 32], &lock).is_ok()
            }),
        );
    });
    let result = import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits());
    assert!(
        result.is_err(),
        "the conflict recorded concurrently must refuse: {result:?}"
    );
    assert!(
        recorded.get(),
        "the concurrent writer must have recorded its key"
    );

    // The only change is the concurrent writer's own key, never anything from the bundle.
    let after = crate::test_gates::test_support::repository_bytes(&target)?;
    let changed: Vec<_> = after
        .iter()
        .filter(|(path, bytes)| before.get(*path) != Some(*bytes))
        .map(|(path, _)| path.clone())
        .collect();
    assert_eq!(
        changed,
        vec![target.author_key_container_path()],
        "only the concurrent writer's key container may change"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// The lock is held from the check through the writes: another recorder trying to take it while the
/// import is writing is refused, and the import completes with the bundle's own key recorded.
#[test]
fn the_import_holds_the_active_lock_across_its_object_writes() -> prikk_error::Result<()> {
    let (source_root, target_root, target, bytes) =
        conflicting_import_fixture("import-lock-held-across-writes")?;
    let signer = transport_test_signer(0xc3)?;

    let concurrent = target.clone();
    let observed = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = std::rc::Rc::clone(&observed);
    crate::bundle::during_import_writes_for_test(move || {
        seen.set(matches!(
            ActiveLock::acquire(&concurrent, DEFAULT_ACTIVE_NAME),
            Err(prikk_error::PrikkError::LockConflict { .. })
        ));
    });
    import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits())?;
    assert!(
        observed.get(),
        "a concurrent recorder must be refused while the import writes"
    );
    assert_eq!(
        lookup_author_key_entries(&target, signer.key_id())?.len(),
        1,
        "the import records the bundle's own key"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// The store's own write decision runs before the first write: an id this repository already holds
/// under different envelope bytes refuses the import with nothing further written. Before, the objects
/// ahead of it in the bundle were written and the store refused mid-loop.
#[test]
fn an_import_meeting_a_stored_id_with_other_envelope_bytes_writes_nothing()
-> prikk_error::Result<()> {
    let (source_root, target_root, _, bytes) =
        conflicting_import_fixture("import-stored-id-conflict")?;
    // The refusal this control proves is format 6's (RFC 156 §5b): a format-7 target merges instead.
    let target = crate::test_gates::test_support::init_format_6_repository(target_root.clone())?;
    let (_, objects, _, _) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    // The last object, so every object ahead of it would have been written under the old order.
    let last = objects.last().cloned().ok_or_else(|| {
        prikk_error::PrikkError::Integrity("the bundle carries no objects".to_string())
    })?;
    let mut other = last.clone();
    let resigned = transport_test_signer(0x7e)?;
    other.signatures.clear();
    other.add_signature(author_signature(&resigned, other.object_id())?)?;
    assert_eq!(other.object_id(), last.object_id());
    assert_ne!(other, last);
    FileObjectStore::new(target.clone()).write_object(&other)?;

    let before = crate::test_gates::test_support::repository_bytes(&target)?;
    let result = import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits());
    assert!(result.is_err(), "the stored id must refuse: {result:?}");
    assert_eq!(
        crate::test_gates::test_support::repository_bytes(&target)?,
        before
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// One id carried twice with different envelopes is a malformed bundle, refused by the validation
/// `bundle verify` shares — before, import wrote the first and was refused by the store on the second.
#[test]
fn a_bundle_carrying_one_id_twice_with_different_envelopes_is_refused_before_writing()
-> prikk_error::Result<()> {
    let (source_root, target_root, target, bytes) =
        conflicting_import_fixture("import-duplicate-id")?;
    let (ref_name, mut objects, author_keys, _manifest) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    let mut twin = objects.last().cloned().ok_or_else(|| {
        prikk_error::PrikkError::Integrity("the bundle carries no objects".to_string())
    })?;
    let resigned = transport_test_signer(0x7f)?;
    twin.signatures.clear();
    twin.add_signature(author_signature(&resigned, twin.object_id())?)?;
    objects.push(twin);
    let tampered = encode_bundle(&ref_name, &objects, &author_keys, &test_manifest())?;

    assert!(
        matches!(
            verify_bundle_from_bytes(&tampered, &BundleImportOptions::default_limits()),
            Err(prikk_error::PrikkError::MalformedData(ref message)) if message.contains("twice")
        ),
        "offline verification refuses it"
    );
    let before = crate::test_gates::test_support::repository_bytes(&target)?;
    assert!(
        import_bundle_from_bytes(&target, &tampered, &BundleImportOptions::default_limits())
            .is_err()
    );
    assert_eq!(
        crate::test_gates::test_support::repository_bytes(&target)?,
        before
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

// RFC 156 Stage 2b: the signature union, format 7. Two sources seal the same deterministic history
// (`seal_two_block_history_with_author`'s fixed node id and blob), each signing the one patch with its own
// author key — so both bundles carry the same patch id under different signatures.

/// Two bundles of one history whose patch is signed by two different authors, and the patch's id.
fn two_authored_bundles(tag: &str) -> prikk_error::Result<(Vec<u8>, Vec<u8>, ObjectId)> {
    let mut bundles = Vec::new();
    for (index, discriminant) in [0xa1_u8, 0xb2].into_iter().enumerate() {
        let root = unique_temp_dir(&format!("{tag}-source-{index}"));
        let source = RepositoryLayout::init(root.clone())?;
        let signer = transport_test_signer(discriminant)?;
        seal_two_block_history_with_author(&source, &signer, true)?;
        let (_, bytes) = export_bundle(&source, "heads/main")?;
        bundles.push(bytes);
        let _ = std::fs::remove_dir_all(root);
    }
    let patch_id = |bytes: &[u8]| -> prikk_error::Result<ObjectId> {
        let (_, objects, _, _) = decode_bundle(
            bytes,
            DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
            DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
        )?;
        objects
            .iter()
            .find(|envelope| envelope.object_type == ObjectType::Patch)
            .map(ObjectEnvelope::object_id)
            .ok_or_else(|| prikk_error::PrikkError::Integrity("no patch".to_string()))
    };
    let [first, second]: [Vec<u8>; 2] = bundles
        .try_into()
        .map_err(|_| prikk_error::PrikkError::Integrity("two bundles".to_string()))?;
    let id = patch_id(&first)?;
    assert_eq!(
        patch_id(&second)?,
        id,
        "both sources must carry the same patch id for these controls to prove anything"
    );
    Ok((first, second, id))
}

fn stored(layout: &RepositoryLayout, id: ObjectId) -> prikk_error::Result<ObjectEnvelope> {
    FileObjectStore::new(layout.clone())
        .read_object(id)?
        .ok_or_else(|| prikk_error::PrikkError::Integrity(format!("{id} is not stored")))
}

/// Controls 1 and 2: imported in either order, the stored patch is byte-identical and carries both
/// authors' signatures — a copy arriving first can no longer keep the other from being stored.
#[test]
fn a_patch_imported_under_two_signers_merges_identically_in_either_order() -> prikk_error::Result<()>
{
    let (bundle_a, bundle_b, patch_id) = two_authored_bundles("union-order")?;
    let options = BundleImportOptions::default_limits();

    let root_ab = unique_temp_dir("union-order-ab");
    let ab = RepositoryLayout::init(root_ab.clone())?;
    import_bundle_from_bytes(&ab, &bundle_a, &options)?;
    let second_ab = import_bundle_from_bytes(&ab, &bundle_b, &options)?;
    assert_eq!(
        second_ab.merged_object_count, 1,
        "the patch gains a signature"
    );
    assert!(second_ab.dropped_signatures.is_empty());

    let root_ba = unique_temp_dir("union-order-ba");
    let ba = RepositoryLayout::init(root_ba.clone())?;
    import_bundle_from_bytes(&ba, &bundle_b, &options)?;
    import_bundle_from_bytes(&ba, &bundle_a, &options)?;

    let from_ab = stored(&ab, patch_id)?;
    let from_ba = stored(&ba, patch_id)?;
    assert_eq!(from_ab, from_ba, "order must not change what is stored");
    let signers: Vec<&str> = from_ab
        .signatures
        .iter()
        .map(|signature| signature.key_id.as_str())
        .collect();
    assert_eq!(
        signers,
        vec!["dc53-stage2-transport-161", "dc53-stage2-transport-178"],
        "both authors, in canonical order"
    );
    assert!(
        crate::author::author_key_index::verify_author_signature(&ab, &from_ab)?
            .is_some_and(|(_, sound)| sound),
        "every stored signature verifies"
    );

    let _ = std::fs::remove_dir_all(root_ab);
    let _ = std::fs::remove_dir_all(root_ba);
    Ok(())
}

/// Control 3: an invalid incoming signature refuses the whole import, with nothing written.
#[test]
fn an_invalid_signature_for_a_held_object_refuses_the_import_with_nothing_written()
-> prikk_error::Result<()> {
    let (bundle_a, bundle_b, patch_id) = two_authored_bundles("union-invalid")?;
    let (ref_name, mut objects, author_keys, _) = decode_bundle(
        &bundle_b,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    for envelope in &mut objects {
        if envelope.object_id() == patch_id {
            for signature in &mut envelope.signatures {
                if let Some(byte) = signature.signature_bytes.first_mut() {
                    *byte ^= 0x01;
                }
            }
        }
    }
    let tampered = encode_bundle(&ref_name, &objects, &author_keys, &test_manifest())?;

    let root = unique_temp_dir("union-invalid-target");
    let target = RepositoryLayout::init(root.clone())?;
    import_bundle_from_bytes(&target, &bundle_a, &BundleImportOptions::default_limits())?;
    let before = crate::test_gates::test_support::repository_bytes(&target)?;
    let refused =
        import_bundle_from_bytes(&target, &tampered, &BundleImportOptions::default_limits());
    assert!(
        matches!(&refused, Err(error) if refusal_id_and_message(error).is_some_and(|(id, message)| id == "admission-refused" && message.contains("invalid signature"))),
        "{refused:?}"
    );
    assert_eq!(
        crate::test_gates::test_support::repository_bytes(&target)?,
        before,
        "a refused import writes nothing"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// Control 4: a MAINTAINER signature by a key this repository has not adopted is not stored, and the
/// import reports it.
#[test]
fn a_non_adopted_maintainer_signature_for_a_held_object_is_dropped_and_reported()
-> prikk_error::Result<()> {
    let (bundle_a, _, _) = two_authored_bundles("union-maintainer")?;
    let (ref_name, mut objects, author_keys, _) = decode_bundle(
        &bundle_a,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    let stranger = Ed25519MaintainerSigner::from_seed("stranger-maintainer", &[0x77; 32])?;
    let block = objects
        .iter_mut()
        .find(|envelope| envelope.object_type == ObjectType::Block)
        .ok_or_else(|| prikk_error::PrikkError::Integrity("no block".to_string()))?;
    let block_id = block.object_id();
    block.add_signature(crate::maintainer_signing::maintainer_signature(
        &stranger,
        ObjectType::Block,
        block_id,
    )?)?;
    let extended = encode_bundle(&ref_name, &objects, &author_keys, &test_manifest())?;

    let root = unique_temp_dir("union-maintainer-target");
    let target = RepositoryLayout::init(root.clone())?;
    import_bundle_from_bytes(&target, &bundle_a, &BundleImportOptions::default_limits())?;
    let stored_before = stored(&target, block_id)?;
    let report =
        import_bundle_from_bytes(&target, &extended, &BundleImportOptions::default_limits())?;
    assert_eq!(report.merged_object_count, 0);
    assert_eq!(report.dropped_signatures.len(), 1, "{report:?}");
    let [dropped] = report.dropped_signatures.as_slice() else {
        return Err(prikk_error::PrikkError::Integrity(format!(
            "expected one dropped signature: {report:?}"
        )));
    };
    assert_eq!(dropped.object_id, block_id);
    assert_eq!(dropped.key_id, "stranger-maintainer");
    assert_eq!(
        dropped.reason,
        crate::DroppedSignatureReason::MaintainerKeyNotAdopted
    );
    assert_eq!(
        stored(&target, block_id)?,
        stored_before,
        "the block is unchanged"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

// RFC 156 §7.4: the bound. The fixture patch is signed by `transport_test_signer(0xa1)`; each bundle below
// adds AUTHOR signatures by further transport signers, whose key material the target records first — so
// every one is admissible, and only the bound can refuse.

/// A bundle of `seal_two_block_history_with_author`'s history whose patch also carries a signature by
/// `transport_test_signer(d)` for every `d` in `extra`, and one by `maintainer` if given.
fn bundle_with_patch_signers(
    tag: &str,
    extra: &[u8],
    maintainer: Option<&Ed25519MaintainerSigner>,
) -> prikk_error::Result<(Vec<u8>, ObjectId)> {
    let root = unique_temp_dir(&format!("{tag}-source"));
    let source = RepositoryLayout::init(root.clone())?;
    seal_two_block_history_with_author(&source, &transport_test_signer(0xa1)?, true)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let _ = std::fs::remove_dir_all(root);
    let (ref_name, mut objects, author_keys, _) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    let patch = objects
        .iter_mut()
        .find(|envelope| envelope.object_type == ObjectType::Patch)
        .ok_or_else(|| prikk_error::PrikkError::Integrity("no patch".to_string()))?;
    let patch_id = patch.object_id();
    for &discriminant in extra {
        patch.add_signature(author_signature(
            &transport_test_signer(discriminant)?,
            patch_id,
        )?)?;
    }
    if let Some(maintainer) = maintainer {
        patch.add_signature(crate::maintainer_signing::maintainer_signature(
            maintainer,
            ObjectType::Patch,
            patch_id,
        )?)?;
    }
    Ok((
        encode_bundle(&ref_name, &objects, &author_keys, &test_manifest())?,
        patch_id,
    ))
}

/// A format-7 target that has recorded key material for every transport signer in `signers`.
fn target_knowing(tag: &str, signers: &[u8]) -> prikk_error::Result<RepositoryLayout> {
    let target = RepositoryLayout::init(unique_temp_dir(&format!("{tag}-target")))?;
    let lock = ActiveLock::acquire(&target, DEFAULT_ACTIVE_NAME)?;
    for &discriminant in signers {
        let signer = transport_test_signer(discriminant)?;
        record_author_key_material(&target, signer.key_id(), signer.public_key_bytes(), &lock)?;
    }
    Ok(target)
}

/// 0.71.0 Series 3d: the id a refused delivery carries (the raise site's own, `bundle::adopt_local_ref::refused_as`) and its message.
fn refusal_id_and_message(error: &prikk_error::PrikkError) -> Option<(&'static str, &str)> {
    match error {
        prikk_error::PrikkError::Refusal {
            kind: prikk_error::RefusalKind::Named { id },
            message,
        } => Some((*id, message.as_str())),
        _ => None,
    }
}

fn assert_bound_refusal(
    result: &prikk_error::Result<crate::BundleImportReport>,
    patch_id: ObjectId,
    count: usize,
) {
    assert!(
        matches!(&result, Err(error) if refusal_id_and_message(error).is_some_and(|(id, message)| id == "admission-refused"
            && message.contains(&format!("patch {patch_id}"))
                && message.contains(&format!("{count} counted signatures"))
                && message.contains("limit of 4"))),
        "{result:?}"
    );
}

/// §7.4 controls 1 and 3: exactly four counted signatures import; a copy adding a fifth to the held
/// object refuses, naming it, its count and the limit, and every `.prikk` file is unchanged.
#[test]
fn a_fifth_counted_signature_on_a_held_object_refuses_with_nothing_written()
-> prikk_error::Result<()> {
    let target = target_knowing("bound-held", &[0xb1, 0xb2, 0xb3, 0xb4])?;
    let (four, patch_id) = bundle_with_patch_signers("bound-held-four", &[0xb1, 0xb2, 0xb3], None)?;
    let options = BundleImportOptions::default_limits();
    import_bundle_from_bytes(&target, &four, &options)?;
    assert_eq!(stored(&target, patch_id)?.signatures.len(), 4);

    let (five, _) = bundle_with_patch_signers("bound-held-five", &[0xb1, 0xb2, 0xb3, 0xb4], None)?;
    let before = crate::test_gates::test_support::repository_bytes(&target)?;
    let refused = import_bundle_from_bytes(&target, &five, &options);
    assert_bound_refusal(&refused, patch_id, 5);
    assert_eq!(
        crate::test_gates::test_support::repository_bytes(&target)?,
        before
    );
    let _ = std::fs::remove_dir_all(target.root());
    Ok(())
}

/// §7.4 control 2: a **new** object carrying five counted signatures refuses too, with nothing written.
#[test]
fn a_new_object_carrying_five_counted_signatures_refuses_with_nothing_written()
-> prikk_error::Result<()> {
    let target = target_knowing("bound-new", &[0xb1, 0xb2, 0xb3, 0xb4])?;
    let (five, patch_id) =
        bundle_with_patch_signers("bound-new-five", &[0xb1, 0xb2, 0xb3, 0xb4], None)?;
    let before = crate::test_gates::test_support::repository_bytes(&target)?;
    let refused = import_bundle_from_bytes(&target, &five, &BundleImportOptions::default_limits());
    assert_bound_refusal(&refused, patch_id, 5);
    assert_eq!(
        crate::test_gates::test_support::repository_bytes(&target)?,
        before
    );
    let _ = std::fs::remove_dir_all(target.root());
    Ok(())
}

/// §7.4 control 3 on its own: a new object with exactly four counted signatures imports.
#[test]
fn exactly_four_counted_signatures_import() -> prikk_error::Result<()> {
    let target = target_knowing("bound-exact", &[0xb1, 0xb2, 0xb3])?;
    let (four, patch_id) =
        bundle_with_patch_signers("bound-exact-four", &[0xb1, 0xb2, 0xb3], None)?;
    import_bundle_from_bytes(&target, &four, &BundleImportOptions::default_limits())?;
    assert_eq!(stored(&target, patch_id)?.signatures.len(), 4);
    let _ = std::fs::remove_dir_all(target.root());
    Ok(())
}

/// §7.4 control 4: a MAINTAINER signature by an adopted key that verifies does not count — four AUTHOR
/// signatures plus one import, on a new object and merged onto a held one.
#[test]
fn an_adopted_maintainer_signature_is_not_counted() -> prikk_error::Result<()> {
    let maintainer = Ed25519MaintainerSigner::from_seed("bound-adopted-maintainer", &[0x7a; 32])?;
    let target = target_knowing("bound-adopted", &[0xb1, 0xb2, 0xb3])?;
    crate::trust::add_trusted_maintainer(
        &target,
        maintainer.key_id(),
        &prikk_hash::to_hex(&maintainer.public_key_bytes()),
    )?;
    let options = BundleImportOptions::default_limits();

    let (four, patch_id) =
        bundle_with_patch_signers("bound-adopted-four", &[0xb1, 0xb2, 0xb3], None)?;
    import_bundle_from_bytes(&target, &four, &options)?;
    let (with_maintainer, _) = bundle_with_patch_signers(
        "bound-adopted-merge",
        &[0xb1, 0xb2, 0xb3],
        Some(&maintainer),
    )?;
    let merged = import_bundle_from_bytes(&target, &with_maintainer, &options)?;
    assert_eq!(merged.merged_object_count, 1);
    assert_eq!(stored(&target, patch_id)?.signatures.len(), 5);

    let fresh = target_knowing("bound-adopted-fresh", &[0xb1, 0xb2, 0xb3])?;
    crate::trust::add_trusted_maintainer(
        &fresh,
        maintainer.key_id(),
        &prikk_hash::to_hex(&maintainer.public_key_bytes()),
    )?;
    import_bundle_from_bytes(&fresh, &with_maintainer, &options)?;
    assert_eq!(stored(&fresh, patch_id)?.signatures.len(), 5);

    let _ = std::fs::remove_dir_all(target.root());
    let _ = std::fs::remove_dir_all(fresh.root());
    Ok(())
}

/// §7.4 control 5: a local writer merging onto a full set is not refused; and a later import adding
/// nothing to that set is not refused either (nothing would be stored).
#[test]
fn a_local_writer_merges_onto_a_full_set_and_a_reimport_adding_nothing_still_imports()
-> prikk_error::Result<()> {
    let target = target_knowing("bound-local", &[0xb1, 0xb2, 0xb3])?;
    let (four, patch_id) =
        bundle_with_patch_signers("bound-local-four", &[0xb1, 0xb2, 0xb3], None)?;
    let options = BundleImportOptions::default_limits();
    import_bundle_from_bytes(&target, &four, &options)?;

    let mut local = stored(&target, patch_id)?;
    local.add_signature(author_signature(&transport_test_signer(0xb4)?, patch_id)?)?;
    FileObjectStore::new(target.clone()).write_object(&local)?;
    assert_eq!(stored(&target, patch_id)?.signatures.len(), 5);

    let reimported = import_bundle_from_bytes(&target, &four, &options)?;
    assert_eq!(reimported.merged_object_count, 0);
    let _ = std::fs::remove_dir_all(target.root());
    Ok(())
}

/// §7.4 control 7: an import that fills the set between another import's header read and its lock
/// is seen by that import, which then refuses — the count is read under the lock. 0.55.0 step 3
/// Part 3b-i2 (Q1): now that validation runs inside the locked streaming pass alongside admission,
/// this seam's own window proves the same thing it always did (the count is read under the lock),
/// as part of the single combined locked decision rather than a separate later step.
#[test]
fn an_import_filling_the_set_before_the_lock_is_seen_by_the_racing_import()
-> prikk_error::Result<()> {
    let target = target_knowing("bound-race", &[0xb1, 0xb2, 0xb3, 0xb4])?;
    let options = BundleImportOptions::default_limits();
    let (three, patch_id) = bundle_with_patch_signers("bound-race-three", &[0xb1, 0xb2], None)?;
    import_bundle_from_bytes(&target, &three, &options)?;
    let (filling, _) = bundle_with_patch_signers("bound-race-fill", &[0xb1, 0xb2, 0xb3], None)?;
    let (racing, _) = bundle_with_patch_signers("bound-race-racing", &[0xb1, 0xb2, 0xb4], None)?;

    let concurrent = target.clone();
    let filled = std::rc::Rc::new(std::cell::Cell::new(false));
    let filled_in_seam = std::rc::Rc::clone(&filled);
    crate::bundle::before_import_lock_for_test(move || {
        filled_in_seam.set(
            import_bundle_from_bytes(
                &concurrent,
                &filling,
                &BundleImportOptions::default_limits(),
            )
            .is_ok(),
        );
    });
    let refused = import_bundle_from_bytes(&target, &racing, &options);
    assert!(filled.get(), "the concurrent import must fill the set");
    assert_bound_refusal(&refused, patch_id, 5);
    assert_eq!(stored(&target, patch_id)?.signatures.len(), 4);
    let _ = std::fs::remove_dir_all(target.root());
    Ok(())
}

/// Stage 3 follow-up (review F1): a new object carrying 64 forged MAINTAINER signatures under an adopted
/// key id is refused after at most limit + 1 verifications — counted on the verification call, not timed.
#[test]
fn the_bound_stops_verifying_once_the_count_passes_the_limit() -> prikk_error::Result<()> {
    let maintainer = Ed25519MaintainerSigner::from_seed("bound-forged-maintainer", &[0x7b; 32])?;
    let target = target_knowing("bound-forged", &[])?;
    crate::trust::add_trusted_maintainer(
        &target,
        maintainer.key_id(),
        &prikk_hash::to_hex(&maintainer.public_key_bytes()),
    )?;
    let (bytes, patch_id) = bundle_with_patch_signers("bound-forged-source", &[], None)?;
    let (ref_name, mut objects, author_keys, _) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    let patch = objects
        .iter_mut()
        .find(|envelope| envelope.object_id() == patch_id)
        .ok_or_else(|| prikk_error::PrikkError::Integrity("no patch".to_string()))?;
    let genuine =
        crate::maintainer_signing::maintainer_signature(&maintainer, ObjectType::Patch, patch_id)?;
    for forgery in 0_u8..64 {
        let mut forged = genuine.clone();
        forged.signature_bytes = vec![forgery; 64];
        patch.add_signature(forged)?;
    }
    let forged_bundle = encode_bundle(&ref_name, &objects, &author_keys, &test_manifest())?;

    let before = crate::test_gates::test_support::repository_bytes(&target)?;
    let _ = crate::signature_admission::take_bound_maintainer_verifications_for_test();
    let refused = import_bundle_from_bytes(
        &target,
        &forged_bundle,
        &BundleImportOptions::default_limits(),
    );
    let verifications = crate::signature_admission::take_bound_maintainer_verifications_for_test();
    assert!(
        matches!(&refused, Err(error) if refusal_id_and_message(error).is_some_and(|(id, message)| id == "admission-refused"
            && message.contains(&format!("patch {patch_id}")) && message.contains("limit of 4"))),
        "{refused:?}"
    );
    assert!(
        (1..=crate::MAX_COUNTED_SIGNATURES_PER_OBJECT + 1).contains(&verifications),
        "the bound ran {verifications} verifications for 64 forged signatures"
    );
    assert_eq!(
        crate::test_gates::test_support::repository_bytes(&target)?,
        before
    );
    let _ = std::fs::remove_dir_all(target.root());
    Ok(())
}

/// `seal_two_block_history` plus one more published RefState on top of its tip, so the ref's chain has a link
/// to walk (the first RefState has no previous state, so the item-1 refusal needs a second one).
#[allow(clippy::expect_used, clippy::indexing_slicing)]
fn seal_two_ref_states(layout: &RepositoryLayout) -> prikk_error::Result<()> {
    let child_block_id = seal_two_block_history(layout)?;
    let ref_store = RefStore::new(layout.clone());
    let first = ref_store
        .read_current_ref_state_id("heads/main")?
        .expect("the first publication made a tip");
    let second_state = signed_ref_state_envelope("heads/main", Some(first), child_block_id, 2);
    let second_id = second_state.object_id();
    let second_update =
        signed_ref_update_envelope("heads/main", Some(first), second_id, child_block_id, 2);
    ref_store.publish(&RefPublication {
        ref_name: "heads/main".to_string(),
        expected_previous_ref_state_id: Some(first),
        ref_state: second_state,
        ref_update: second_update,
    })?;
    Ok(())
}

/// 0.49.0 step 5, round 2 item 1: an honest export re-encoded in the manifest-free shape, with `edit` applied to
/// the object list first. The re-encoding is the same one the existing manifest-free fixtures use.
#[allow(clippy::expect_used, clippy::indexing_slicing)]
fn forged_bundle(
    source: &RepositoryLayout,
    edit: impl FnOnce(&mut Vec<ObjectEnvelope>),
) -> prikk_error::Result<Vec<u8>> {
    let (_, bytes) = export_bundle(source, "heads/main")?;
    let (ref_name, mut objects, author_keys, _manifest) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    edit(&mut objects);
    encode_bundle_v2_for_test(&ref_name, &objects, &author_keys)
}

/// **Item 1, refusal A: a bundle whose exported ref's previous RefState is not carried is refused.** The honest
/// export carries the whole chain, so the control (the unforged bundle) imports.
/// **Perturb:** delete the chain-walk's presence check and this goes green.
#[test]
#[allow(clippy::expect_used, clippy::indexing_slicing)]
fn a_bundle_whose_chain_lacks_a_previous_ref_state_is_refused() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("item1-chain-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_ref_states(&source)?;

    let honest = forged_bundle(&source, |_| {})?;
    let target_root = unique_temp_dir("item1-chain-control-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    import_bundle_from_bytes(&target, &honest, &BundleImportOptions::default_limits())?;

    let forged = forged_bundle(&source, |objects| {
        let tip = RefStatePayload::decode_canonical(
            &objects[0].canonical_payload,
            objects[0].schema_version,
        )
        .expect("the exported tip decodes");
        let previous = tip
            .previous_ref_state_id
            .expect("the fixture has a history");
        objects.retain(|envelope| envelope.object_id() != previous);
    })?;
    let refused_root = unique_temp_dir("item1-chain-refused-target");
    let refused = RepositoryLayout::init(refused_root.clone())?;
    let error = import_bundle_from_bytes(&refused, &forged, &BundleImportOptions::default_limits())
        .expect_err("a chain with a missing previous state is refused");
    assert!(
        error.to_string().contains("names previous RefState"),
        "{error}"
    );
    assert!(read_received_pointer(&refused, "remotes/heads/main")?.is_none());

    for root in [source_root, target_root, refused_root] {
        let _ = std::fs::remove_dir_all(root);
    }
    Ok(())
}

/// **Item 1, refusal B: a required attestation the bundle does not carry is refused.** The tip is re-encoded with a
/// required attestation id that no object carries. **Control:** the same tip with that attestation carried, and its
/// own target block also carried, is not refused on this rule. **Perturb:** remove the attestation presence check
/// and the refusal goes away.
///
/// 0.50.0 step 2 Part B: the attestation is now a genuinely canonical `AttestationPayload` (it has to decode for
/// the new target-block check, below, to run at all), naming a block the "carried" case also carries -- the case
/// table's "an attestation arriving by bundle before its block" row: nothing in `import_bundle`'s own object
/// ordering requires the block to arrive first, only that it is present somewhere in the same import.
#[test]
#[allow(clippy::expect_used, clippy::indexing_slicing)]
fn a_bundle_requiring_an_absent_attestation_is_refused_and_a_carried_one_is_not()
-> prikk_error::Result<()> {
    let source_root = unique_temp_dir("item1-attest-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;

    let attestation_target_block = crate::test_gates::test_support::signed_empty_block_envelope();
    let attestation_target_block_id = attestation_target_block.object_id();
    let attestation_payload = prikk_object::AttestationPayload {
        target_block_id: attestation_target_block_id,
        policy_version: "v1".to_string(),
        plugin_set_hash: vec![1, 2, 3],
        results: Vec::new(),
        status: prikk_object::AttestationStatus::Pass,
        created_at: 0,
        is_reproducible_offline: true,
    };
    let mut writer = prikk_object::CanonicalWriter::new();
    attestation_payload
        .encode_canonical(&mut writer)
        .expect("encode");
    let attestation = ObjectEnvelope::unsigned(ObjectType::Attestation, 1, writer.finish());
    let attestation_id = attestation.object_id();
    let requiring = |objects: &mut Vec<ObjectEnvelope>| {
        let mut tip = RefStatePayload::decode_canonical(
            &objects[0].canonical_payload,
            objects[0].schema_version,
        )
        .expect("the exported tip decodes");
        tip.required_attestation_ids.push(attestation_id);
        let mut edited = ObjectEnvelope::unsigned(
            ObjectType::RefState,
            objects[0].schema_version,
            tip.to_canonical_bytes().expect("the edited tip encodes"),
        );
        // A bundle's RefState carries a maintainer signature (0.70.0 fix 5 refuses one that carries none); this one stands in for the sender's.
        edited
            .add_signature(crate::test_gates::test_support::maintainer_signature())
            .expect("the stand-in signature is well formed");
        objects[0] = edited;
    };

    let absent = forged_bundle(&source, requiring)?;
    let refused_root = unique_temp_dir("item1-attest-refused-target");
    let refused = RepositoryLayout::init(refused_root.clone())?;
    let error = import_bundle_from_bytes(&refused, &absent, &BundleImportOptions::default_limits())
        .expect_err("an absent required attestation is refused");
    assert!(
        error
            .to_string()
            .contains(&format!("requires attestation {attestation_id}")),
        "{error}"
    );

    let carried = forged_bundle(&source, |objects| {
        requiring(objects);
        objects.push(attestation.clone());
        objects.push(attestation_target_block.clone());
    })?;
    let carried_root = unique_temp_dir("item1-attest-carried-target");
    let carried_target = RepositoryLayout::init(carried_root.clone())?;
    let carried_error = import_bundle_from_bytes(
        &carried_target,
        &carried,
        &BundleImportOptions::default_limits(),
    )
    .err()
    .map(|error| error.to_string())
    .unwrap_or_default();
    assert_eq!(
        carried_error, "",
        "a carried attestation whose own target block is also carried must import cleanly"
    );

    for root in [source_root, refused_root, carried_root] {
        let _ = std::fs::remove_dir_all(root);
    }
    Ok(())
}

/// **Part B's own new row: a required attestation is carried, but its own `target_block_id` is
/// not** -- carried by the bundle, nor already local. Refused before any write, naming the block.
/// **Control:** the identical bundle with that block also carried is not refused on this rule
/// (the test above). **Perturb:** remove the target-block check in the import loop and this import
/// would otherwise proceed (the attestation's own presence still holds, masking the gap).
#[test]
#[allow(clippy::expect_used, clippy::indexing_slicing)]
fn a_carried_attestation_whose_target_block_is_absent_is_refused() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("item1-attest-target-missing-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;

    let missing_target_block_id = ObjectId::from_bytes([0x42; 32]);
    let attestation_payload = prikk_object::AttestationPayload {
        target_block_id: missing_target_block_id,
        policy_version: "v1".to_string(),
        plugin_set_hash: vec![1, 2, 3],
        results: Vec::new(),
        status: prikk_object::AttestationStatus::Pass,
        created_at: 0,
        is_reproducible_offline: true,
    };
    let mut writer = prikk_object::CanonicalWriter::new();
    attestation_payload
        .encode_canonical(&mut writer)
        .expect("encode");
    let attestation = ObjectEnvelope::unsigned(ObjectType::Attestation, 1, writer.finish());
    let attestation_id = attestation.object_id();

    let bundle = forged_bundle(&source, |objects| {
        let mut tip = RefStatePayload::decode_canonical(
            &objects[0].canonical_payload,
            objects[0].schema_version,
        )
        .expect("the exported tip decodes");
        tip.required_attestation_ids.push(attestation_id);
        objects[0] = ObjectEnvelope::unsigned(
            ObjectType::RefState,
            objects[0].schema_version,
            tip.to_canonical_bytes().expect("the edited tip encodes"),
        );
        objects.push(attestation.clone());
    })?;
    let target_root = unique_temp_dir("item1-attest-target-missing-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let error = import_bundle_from_bytes(&target, &bundle, &BundleImportOptions::default_limits())
        .expect_err("a carried attestation naming an absent target block is refused");
    assert!(
        error
            .to_string()
            .contains(&format!("targets block {missing_target_block_id}")),
        "{error}"
    );

    for root in [source_root, target_root] {
        let _ = std::fs::remove_dir_all(root);
    }
    Ok(())
}

/// 0.49.0 step 5, round 2 item 1 (verify's half): a received ref whose tip is stored but whose previous state is not
/// is damage at `verify`, not a clean received ref. **Control:** the same received tip with its previous state stored
/// is evaluated clean. **Perturb:** remove the one-read check in `verify_received_refs` and the first case goes green.
#[test]
#[allow(clippy::expect_used, clippy::indexing_slicing)]
fn verify_fails_a_received_tip_whose_previous_state_is_absent_and_passes_it_when_present()
-> prikk_error::Result<()> {
    use crate::object_store::ObjectWriter;
    use crate::received::write_received_pointer;
    use crate::refs::RefItemStatus;

    let source_root = unique_temp_dir("item1-received-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_ref_states(&source)?;
    let source_refs = RefStore::new(source.clone());
    let tip_id = source_refs
        .read_current_ref_state_id("heads/main")?
        .expect("the source has a tip");
    let tip = FileObjectStore::new(source.clone())
        .read_object(tip_id)?
        .expect("the tip envelope is readable");
    let payload = RefStatePayload::decode_canonical(&tip.canonical_payload, tip.schema_version)?;
    let previous_id = payload
        .previous_ref_state_id
        .expect("the fixture has a history");
    let previous = FileObjectStore::new(source.clone())
        .read_object(previous_id)?
        .expect("the previous state is readable");
    let block = FileObjectStore::new(source.clone())
        .read_object(payload.target_object_id)?
        .expect("the target block is readable");

    let received_outcome = |with_previous: bool| -> prikk_error::Result<RefItemStatus> {
        let root = unique_temp_dir(if with_previous {
            "item1-received-control"
        } else {
            "item1-received-forged"
        });
        let target = RepositoryLayout::init(root.clone())?;
        let mut store = FileObjectStore::new(target.clone());
        store.write_object(&block)?;
        store.write_object(&tip)?;
        if with_previous {
            store.write_object(&previous)?;
        }
        write_received_pointer(&target, "remotes/heads/main", tip_id)?;
        let report = crate::verify_repository(&target)?;
        let status = report
            .received_ref_item_outcomes
            .iter()
            .find(|outcome| outcome.ref_name == "remotes/heads/main")
            .expect("the received ref is reported")
            .status
            .clone();
        let _ = std::fs::remove_dir_all(root);
        Ok(status)
    };

    let forged = received_outcome(false)?;
    assert!(
        matches!(&forged, RefItemStatus::Failed { message } if message.contains("names missing previous RefState")),
        "{forged:?}"
    );
    let control = received_outcome(true)?;
    assert!(matches!(control, RefItemStatus::Evaluated), "{control:?}");

    let _ = std::fs::remove_dir_all(source_root);
    Ok(())
}

/// 0.55.0 step 3 Part 3b-i, K1 row 2: pass 2's own re-admission must agree with pass 1's record
/// for every object, or the import refuses with an internal error *before* that object's write --
/// R4's own reasoning ("the store cannot change while the lock is held") made into an assertion,
/// exercised through the one seam that can disagree with a correctly held lock.
#[test]
fn a_pass_two_admission_mismatch_refuses_before_that_objects_write() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-admission-mismatch-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let (_, objects, _, _) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    assert_eq!(objects.len(), 5, "seal_two_block_history's own known shape");
    let Some(target_object) = objects.get(3) else {
        panic!("the fixture carries at least four objects");
    };
    let target_id = target_object.object_id();

    let target_root = unique_temp_dir("bundle-admission-mismatch-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    crate::bundle::corrupt_admission_outcome_for_test(target_id);
    let refused = import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits());
    assert!(
        matches!(&refused, Err(prikk_error::PrikkError::Integrity(message))
            if message.contains("admitted differently") && message.contains(&target_id.to_string())),
        "{refused:?}"
    );
    let object_store = FileObjectStore::new(target.clone());
    assert!(
        !object_store.contains_object(target_object.object_type, target_id),
        "the mismatched object itself must not have been written"
    );
    assert!(
        read_received_pointer(&target, "remotes/heads/main")?.is_none(),
        "no received pointer may be written when pass 2 refuses"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// 0.55.0 step 3 Part 3b-i2 (Q2, K1): `import_bundle` now holds a real regular file open across
/// both passes instead of a `bytes: &[u8]` snapshot, so the file can genuinely change between pass
/// 1 and pass 2 -- a real version of the simulated read-failure row above. Truncated here, through
/// a second handle on the same path, between the two passes: pass 2's own seek-and-read for an
/// object whose frame now lies past the shortened file fails exactly as a real crash-truncated or
/// otherwise unreadable bundle would, with R3's own message shape and no received pointer written.
#[test]
#[allow(clippy::expect_used)]
fn a_pass_two_file_truncated_between_passes_refuses_with_rs_message_shape_and_writes_no_pointer()
-> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-real-truncate-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;

    let mut bundle_path = source_root.clone();
    bundle_path.push("exported.bundle");
    std::fs::write(&bundle_path, &bytes)?;
    let total_len = std::fs::metadata(&bundle_path)?.len();
    assert!(
        total_len > 8,
        "the fixture bundle must carry more than a bare header"
    );

    let target_root = unique_temp_dir("bundle-real-truncate-target");
    let target = RepositoryLayout::init(target_root.clone())?;

    let seam_path = bundle_path.clone();
    crate::bundle::corrupt_file_between_passes_for_test(move || {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(&seam_path)
            .expect("reopen the bundle file to truncate it");
        file.set_len(total_len / 2)
            .expect("truncate the bundle file to half its own length");
    });

    let mut source_handle = BundleSource::File(std::fs::File::open(&bundle_path)?);
    let refused = import_bundle(
        &target,
        &mut source_handle,
        &BundleImportOptions::default_limits(),
    );
    assert!(
        matches!(&refused, Err(prikk_error::PrikkError::Integrity(message))
            if message.contains("could not be re-read")
                && message.contains("were already written")
                && message.contains("no received pointer was written")
                && message.contains("re-running the import once the file is stable")),
        "{refused:?}"
    );
    assert!(
        read_received_pointer(&target, "remotes/heads/main")?.is_none(),
        "no received pointer may be written when pass 2 refuses"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// 0.55.0 step 3 Part 3b-i2 (Q2, R3): the same real-file mutation as the truncate test above, but
/// rewriting specific bytes in place instead of shortening the file -- a real version of the
/// simulated digest-mismatch row. The file's own length is unchanged, so pass 2's read succeeds,
/// but the bytes it reads no longer match the digest pass 1 recorded.
#[test]
#[allow(clippy::expect_used)]
fn a_pass_two_file_rewritten_between_passes_refuses_with_rs_message_shape()
-> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-real-rewrite-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;

    let mut bundle_path = source_root.clone();
    bundle_path.push("exported.bundle");
    std::fs::write(&bundle_path, &bytes)?;
    let total_len = std::fs::metadata(&bundle_path)?.len();
    // A byte well past the fixed-position header (magic, ref name "heads/main", count) and well
    // before the author-key/manifest sections that follow every object frame -- inside the first
    // object's own frame body, which pass 2 re-reads, unlike those later sections (read once,
    // before the lock, never again). Flipped in place, so the file's own length never changes.
    let corrupt_offset = 40_u64;
    assert!(
        corrupt_offset < total_len,
        "the fixture bundle must be larger than the header plus one short frame"
    );

    let target_root = unique_temp_dir("bundle-real-rewrite-target");
    let target = RepositoryLayout::init(target_root.clone())?;

    let seam_path = bundle_path.clone();
    crate::bundle::corrupt_file_between_passes_for_test(move || {
        use std::io::{Seek, SeekFrom, Write};
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .open(&seam_path)
            .expect("reopen the bundle file to rewrite a byte in place");
        file.seek(SeekFrom::Start(corrupt_offset))
            .expect("seek to the byte being corrupted");
        file.write_all(&[0xA5])
            .expect("rewrite one byte of the bundle file in place");
    });

    let mut source_handle = BundleSource::File(std::fs::File::open(&bundle_path)?);
    let refused = import_bundle(
        &target,
        &mut source_handle,
        &BundleImportOptions::default_limits(),
    );
    assert!(
        matches!(&refused, Err(prikk_error::PrikkError::Integrity(message))
            if message.contains("changed between validation and writing")
                && message.contains("were already written")
                && message.contains("no received pointer was written")
                && message.contains("re-running the import once the file is stable")),
        "{refused:?}"
    );
    assert!(
        read_received_pointer(&target, "remotes/heads/main")?.is_none(),
        "no received pointer may be written when pass 2 refuses"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// 0.55.0 step 3 Part 3b-i2 (D1/Q2): the positive control the two tests above both need -- the
/// identical real-file path (`BundleSource::File`, not the `Buffered` cursor every other test in
/// this module exercises through `import_bundle_from_bytes`), with no corruption seam armed,
/// imports exactly as the buffered path does.
#[test]
fn bundle_import_against_a_real_file_succeeds_without_the_corruption_seam()
-> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-real-file-control-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;

    let mut bundle_path = source_root.clone();
    bundle_path.push("exported.bundle");
    std::fs::write(&bundle_path, &bytes)?;

    let target_root = unique_temp_dir("bundle-real-file-control-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let mut source_handle = BundleSource::File(std::fs::File::open(&bundle_path)?);
    let report = import_bundle(
        &target,
        &mut source_handle,
        &BundleImportOptions::default_limits(),
    )?;
    assert_eq!(
        report.written_object_count, 5,
        "seal_two_block_history's own known shape"
    );

    let reference_target_root = unique_temp_dir("bundle-real-file-control-reference");
    let reference_target = RepositoryLayout::init(reference_target_root.clone())?;
    let reference_report = import_bundle_from_bytes(
        &reference_target,
        &bytes,
        &BundleImportOptions::default_limits(),
    )?;
    assert_eq!(
        report, reference_report,
        "the real-file path and the buffered path must land the identical report"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    let _ = std::fs::remove_dir_all(reference_target_root);
    Ok(())
}

/// 0.55.0 step 3 Part 3b-i2 (Q2, K1): the third real-file mutation named alongside truncate and
/// rewrite -- deleting the bundle's own backing file between the two passes -- is not actually a
/// distinct case on a POSIX filesystem, and this test states that plainly instead of forcing a
/// refusal that would not reflect reality. `import_bundle` never reopens the path; it keeps the
/// one handle `bounded_read::open_bundle_source` gave it. Deleting the *name* (`unlink`) does not
/// invalidate an already-open file descriptor or change the bytes it reads -- the kernel keeps the
/// inode alive until the last open handle closes, so pass 2's reads succeed exactly as if nothing
/// happened, and the import completes normally. This is the real, observable behavior; asserting a
/// refusal here would misrepresent it. Truncate and rewrite, tested above, are the two mutations
/// that genuinely are observable through an already-open handle, because file length and content
/// (unlike the directory entry) are properties of the inode itself, not of the name that reaches
/// it.
#[test]
#[allow(clippy::expect_used)]
fn a_pass_two_file_deleted_between_passes_still_completes_through_the_open_handle()
-> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-real-delete-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;

    let mut bundle_path = source_root.clone();
    bundle_path.push("exported.bundle");
    std::fs::write(&bundle_path, &bytes)?;

    let target_root = unique_temp_dir("bundle-real-delete-target");
    let target = RepositoryLayout::init(target_root.clone())?;

    let seam_path = bundle_path.clone();
    crate::bundle::corrupt_file_between_passes_for_test(move || {
        std::fs::remove_file(&seam_path).expect("delete the bundle's own backing file");
        assert!(
            !seam_path.exists(),
            "the file's name must actually be gone from the directory"
        );
    });

    // The handle was opened before the seam ran, so it keeps the now-unlinked inode alive.
    let mut source_handle = BundleSource::File(std::fs::File::open(&bundle_path)?);
    let report = import_bundle(
        &target,
        &mut source_handle,
        &BundleImportOptions::default_limits(),
    )?;
    assert_eq!(
        report.written_object_count, 5,
        "a deleted directory entry does not disturb an already-open handle's own reads"
    );
    assert!(
        read_received_pointer(&target, "remotes/heads/main")?.is_some(),
        "the import completed normally and must have written its received pointer"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// 0.55.0 step 3 Part 3b-i, K1 row 2 (companion): the identical bundle, with the seam disarmed,
/// still imports cleanly -- the assertion above is a real property of the fixture, not an
/// always-refusing one.
#[test]
fn the_same_bundle_imports_cleanly_without_the_admission_mismatch_seam() -> prikk_error::Result<()>
{
    let source_root = unique_temp_dir("bundle-admission-mismatch-control-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;

    let target_root = unique_temp_dir("bundle-admission-mismatch-control-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let report = import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits())?;
    assert_eq!(report.written_object_count, 5);

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// 0.55.0 step 3 Part 3b-i, K1 row 1: a read failure re-finding an object's own frame for pass
/// 2's check (a truncated, deleted, or otherwise unreadable file between a real file's two reads)
/// refuses with R3's own message shape -- how many objects were already written and admitted,
/// that no pointer was written, and that re-running once the file is stable completes the
/// import. Exercised here through its own thread-local seam, targeting one exact object with no
/// real file I/O; 0.55.0 step 3 Part 3b-i2 adds the real-file counterpart,
/// `a_pass_two_file_truncated_between_passes_refuses_with_rs_message_shape_and_writes_no_pointer`.
#[test]
fn a_pass_two_read_failure_refuses_with_rs_message_shape_and_writes_no_pointer()
-> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-read-failure-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let (_, objects, _, _) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    let Some(target_object) = objects.get(3) else {
        panic!("the fixture carries at least four objects");
    };
    let target_id = target_object.object_id();

    let target_root = unique_temp_dir("bundle-read-failure-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    crate::bundle::simulate_pass_two_read_failure_for_test(target_id);
    let refused = import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits());
    assert!(
        matches!(&refused, Err(prikk_error::PrikkError::Integrity(message))
            if message.contains("could not be re-read")
                && message.contains("were already written")
                && message.contains("no received pointer was written")
                && message.contains("re-running the import once the file is stable")),
        "{refused:?}"
    );
    assert!(
        read_received_pointer(&target, "remotes/heads/main")?.is_none(),
        "no received pointer may be written when pass 2 refuses"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// 0.55.0 step 3 Part 3b-i, R3: a per-frame digest mismatch between the two passes refuses with
/// the same message shape as a read failure -- "what is kept," never "(nothing written)" (the
/// 2A2 review's own correction to an earlier, wrong draft of this message). Exercised here through
/// its own thread-local seam, one exact object with no real file I/O; 0.55.0 step 3 Part 3b-i2
/// adds the real-file counterpart,
/// `a_pass_two_file_rewritten_between_passes_refuses_with_rs_message_shape`.
#[test]
fn a_pass_two_digest_mismatch_refuses_with_rs_message_shape() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-digest-mismatch-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;
    let (_, objects, _, _) = decode_bundle(
        &bytes,
        DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
        DEFAULT_BUNDLE_MAX_OBJECT_BYTES,
    )?;
    let Some(target_object) = objects.get(3) else {
        panic!("the fixture carries at least four objects");
    };
    let target_id = target_object.object_id();

    let target_root = unique_temp_dir("bundle-digest-mismatch-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    crate::bundle::corrupt_frame_digest_for_test(target_id);
    let refused = import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits());
    assert!(
        matches!(&refused, Err(prikk_error::PrikkError::Integrity(message))
            if message.contains("changed between validation and writing")
                && message.contains("were already written")
                && message.contains("no received pointer was written")
                && message.contains("re-running the import once the file is stable")),
        "{refused:?}"
    );
    let object_store = FileObjectStore::new(target.clone());
    assert!(
        !object_store.contains_object(target_object.object_type, target_id),
        "the mismatched object itself must not have been written"
    );
    assert!(
        read_received_pointer(&target, "remotes/heads/main")?.is_none(),
        "no received pointer may be written when pass 2 refuses"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// 0.55.0 step 3 Part 3b-iii (D1): `bundle verify`'s own real-file path lands the identical report
/// as the buffered path, the same positive control
/// `bundle_import_against_a_real_file_succeeds_without_the_corruption_seam` already proves for
/// `import` -- `verify_bundle` never writes, so there is no write-security seam to pair this with,
/// only this equivalence.
#[test]
fn bundle_verify_against_a_real_file_matches_the_buffered_path() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-verify-real-file-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;

    let mut bundle_path = source_root.clone();
    bundle_path.push("exported.bundle");
    std::fs::write(&bundle_path, &bytes)?;

    let mut source_handle = BundleSource::File(std::fs::File::open(&bundle_path)?);
    let report = verify_bundle(&mut source_handle, &BundleImportOptions::default_limits())?;
    assert_eq!(
        report.object_count, 5,
        "seal_two_block_history's own known shape"
    );

    let reference_report =
        verify_bundle_from_bytes(&bytes, &BundleImportOptions::default_limits())?;
    assert_eq!(
        report, reference_report,
        "the real-file path and the buffered path must land the identical report"
    );

    let _ = std::fs::remove_dir_all(source_root);
    Ok(())
}

/// 0.55.0 step 3 Part 3b-iii (D1): `bundle preview`'s own real-file path lands the identical report
/// (and the identical anchor-fallback list) as the buffered path.
#[test]
fn bundle_preview_against_a_real_file_matches_the_buffered_path() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-preview-real-file-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;

    let mut bundle_path = source_root.clone();
    bundle_path.push("exported.bundle");
    std::fs::write(&bundle_path, &bytes)?;

    let target_root = unique_temp_dir("bundle-preview-real-file-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let mut source_handle = BundleSource::File(std::fs::File::open(&bundle_path)?);
    let (report, fallbacks) = crate::bundle::preview_bundle_reporting_anchor(
        &target,
        &mut source_handle,
        &BundleImportOptions::default_limits(),
        "heads/main",
    )?;

    let reference_target_root = unique_temp_dir("bundle-preview-real-file-reference");
    let reference_target = RepositoryLayout::init(reference_target_root.clone())?;
    let (reference_report, reference_fallbacks) =
        crate::bundle::preview_bundle_reporting_anchor_from_bytes(
            &reference_target,
            &bytes,
            &BundleImportOptions::default_limits(),
            "heads/main",
        )?;
    assert_eq!(
        report, reference_report,
        "the real-file path and the buffered path must land the identical report"
    );
    assert_eq!(
        fallbacks.len(),
        reference_fallbacks.len(),
        "the real-file path and the buffered path must anchor-fallback the same amount"
    );

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    let _ = std::fs::remove_dir_all(reference_target_root);
    Ok(())
}

/// 0.55.0 step 3 Part 3b-iii (D1): the simpler `preview_bundle` wrapper (not `_reporting_anchor`)
/// also takes a real file -- a one-line control that its own signature update did not break the
/// delegation to `preview_bundle_reporting_anchor`.
#[test]
fn bundle_preview_simple_wrapper_accepts_a_real_file() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-preview-simple-real-file-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;

    let mut bundle_path = source_root.clone();
    bundle_path.push("exported.bundle");
    std::fs::write(&bundle_path, &bytes)?;

    let target_root = unique_temp_dir("bundle-preview-simple-real-file-target");
    let target = RepositoryLayout::init(target_root.clone())?;
    let mut source_handle = BundleSource::File(std::fs::File::open(&bundle_path)?);
    let report = crate::bundle::preview_bundle(
        &target,
        &mut source_handle,
        &BundleImportOptions::default_limits(),
        "heads/main",
    )?;
    assert_eq!(report.bundle_ref_name, "heads/main");

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// 0.55.0 step 3 Part 3b-v (Q1): `BundleAndLocalReader` never serves a `Blob` from `cache` --
/// every lookup for the same blob id is a real seek-and-decode. Built directly against the
/// reader (not through a full `preview` call) so the test controls exactly how many times the
/// same blob id is asked for, rather than relying on the replay machinery to happen to revisit
/// it. Every non-`Blob` type keeps the existing cache-after-first-read behavior, confirmed
/// unchanged by every other `bundle::`/`preview::` test in this module still passing unmodified.
#[test]
fn bundle_and_local_reader_never_caches_a_blob() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-blob-not-cached-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    let tip_block_id = seal_two_block_history(&source)?;
    let (_, bytes) = export_bundle(&source, "heads/main")?;

    let blob_id = signed_patch_blob_envelope().object_id();

    let mut source_handle = BundleSource::Buffered(std::io::Cursor::new(bytes));
    let metadata = crate::bundle::decode_bundle_closure_metadata(
        &mut source_handle,
        &BundleImportOptions::default_limits(),
        None,
    )?;
    assert!(
        metadata.index_by_id.contains_key(&blob_id),
        "the fixture's own patch blob must be carried by the bundle"
    );

    let source_cell = std::cell::RefCell::new(&mut source_handle);
    let cache = std::cell::RefCell::new(std::collections::BTreeMap::new());
    let reader = crate::bundle::BundleAndLocalReader {
        source: &source_cell,
        prepared: &metadata.prepared,
        index_by_id: &metadata.index_by_id,
        cache: &cache,
        local: None,
    };

    let _ = crate::bundle::take_blob_reread_count_for_test(); // clear any prior test's count
    let Some(first) = reader.read_object(blob_id)? else {
        return Err(prikk_error::PrikkError::Integrity(
            "fixture sanity: the patch blob must be present on the first read".to_string(),
        ));
    };
    let Some(second) = reader.read_object(blob_id)? else {
        return Err(prikk_error::PrikkError::Integrity(
            "fixture sanity: the patch blob must be present on the second read".to_string(),
        ));
    };
    assert_eq!(
        first, second,
        "both real reads must decode the identical envelope"
    );
    assert_eq!(
        crate::bundle::take_blob_reread_count_for_test(),
        2,
        "a Blob asked for twice must be read from the file twice, never served from cache"
    );
    assert!(
        !cache.borrow().contains_key(&blob_id),
        "a Blob must never be inserted into the cache"
    );

    // A non-Blob id (the tip Block) is the control: it must be cached after its first read.
    let _ = reader.read_object(tip_block_id)?;
    assert!(
        cache.borrow().contains_key(&tip_block_id),
        "a non-Blob id must still be cached after its first read"
    );

    let _ = std::fs::remove_dir_all(source_root);
    Ok(())
}

/// 0.56.0 F2 item 3 (review `.git-exclude/reviewed/0.56.0-step-3-f-review-v1.md`, "F2 item 3"):
/// `bundle import` refuses a carried `Patch` whose own `CreateFile` operation names a path
/// outside this version's own rule (a non-ASCII path), reporting
/// `PrikkError::RefusedPathCharacter`/`DecodeFailureKind::OutsideVersionRule` -- the library-level
/// classification `refusal-v1`'s own `"outside-version-rule"` id is built from
/// (`crates/prikk-cli/src/bundle.rs`'s own `err.decode_failure_kind() ==
/// DecodeFailureKind::OutsideVersionRule` check). Built directly through `encode_bundle`, not
/// `export_bundle`: `export_bundle` itself decodes every carried Patch's own operations
/// (`decode_patch_operations`, to discover referenced Blobs) as part of its own closure walk, so
/// no *local* repository holding this fixture (built the same write-time bypass
/// `crates/prikk-store/src/archive/tests.rs::seal_one_block_with_an_outside_version_rule_patch`
/// uses) can ever be exported to a bundle at all -- confirmed directly: attempting it fails with
/// the identical `RefusedPathCharacter` at *export* time, before any bundle file exists to import.
/// `encode_bundle` sidesteps that: it serializes already-built envelopes verbatim, with no decode
/// of its own, so this is the only way to get this exact byte shape into a `.pbndl` at all.
/// Destination trust is irrelevant here (the dummy `maintainer_signature()`/`rollback_author_
/// signature()` fixtures are never adopted by the destination, so a real `Ed25519` keypair is not
/// needed): decode of a carried `Patch`'s own operations
/// (`decode_patch_operations_for_admission`, called from `closure_metadata_for` during pass 1)
/// runs unconditionally for every carried `Patch`, before any publication-trust check -- a path
/// outside this version's own rule is refused on its own, regardless of who signed it.
#[test]
fn bundle_import_refuses_outside_version_rule_for_a_non_ascii_path() -> prikk_error::Result<()> {
    use prikk_object::{CanonicalWriter, WireType};

    let root_block = signed_block(BlockKind::Root, Vec::new(), Vec::new(), None);
    let root_block_id = root_block.object_id();

    // CreateFile tags (payload/patch/operations.rs): 1=path, 2=node_id, 3=blob_id, 4=mode. Built
    // by driving `CanonicalWriter` directly -- bypassing `CreateFile`'s own validating
    // `encode_canonical`/`validate_repo_path` -- the identical bypass `archive/tests.rs::seal_
    // one_block_with_an_outside_version_rule_patch` already uses. The named blob id need not
    // exist anywhere: decode fails on the path itself, before any dependency is ever resolved.
    let mut create_file = CanonicalWriter::new();
    create_file.field_repo_path(1, "pages/zw\u{200d}j.md")?;
    create_file.field_bytes(2, NodeId::from_bytes([0x5c; 32]).as_bytes())?;
    create_file.field_object_id(3, &ObjectId::from_bytes([0x5d; 32]))?;
    create_file.field_u32(4, 0o100_644)?;
    let create_file_bytes = create_file.finish();

    let mut operation = CanonicalWriter::new();
    operation.field_u32(1, 1)?;
    operation.field_raw(10, WireType::Record, &create_file_bytes)?;
    let operation_bytes = operation.finish();

    let mut payload = CanonicalWriter::new();
    payload.field_raw(1, WireType::RecordListItem, &operation_bytes)?;
    let canonical_payload = payload.finish();

    let mut patch = ObjectEnvelope::unsigned(ObjectType::Patch, 1, canonical_payload);
    let patch_id = patch.object_id();
    patch.add_signature(crate::test_gates::test_support::rollback_author_signature())?;

    let child_block = signed_block(BlockKind::Normal, vec![root_block_id], vec![patch_id], None);
    let child_block_id = child_block.object_id();

    let ref_state = signed_ref_state_envelope("heads/main", None, child_block_id, 1);
    let ref_name = "heads/main".to_string();
    let objects = vec![ref_state, root_block, child_block, patch];
    let bytes = encode_bundle(&ref_name, &objects, &[], &test_manifest())?;

    let target_root = unique_temp_dir("step3f2-bundle-outside-version-rule");
    let target = RepositoryLayout::init(target_root.clone())?;
    let before = crate::test_gates::test_support::repository_bytes(&target)?;
    let options = BundleImportOptions::default_limits();
    let result = import_bundle_from_bytes(&target, &bytes, &options);
    let error = match result {
        Ok(report) => panic!("a non-ASCII path must refuse, not import: {report:?}"),
        Err(err) => err,
    };
    assert_eq!(
        error.decode_failure_kind(),
        prikk_error::DecodeFailureKind::OutsideVersionRule,
        "{error}"
    );
    assert!(
        matches!(error, prikk_error::PrikkError::RefusedPathCharacter { .. }),
        "{error:?}"
    );
    assert_eq!(
        crate::test_gates::test_support::repository_bytes(&target)?,
        before,
        "a refused bundle import must leave every file under .prikk unchanged"
    );

    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

/// 0.71.0 release preparation P0.1: the twin of `bundle_import_refuses_outside_version_rule_for_a_non_ascii_path` for a patch that **does not decode** (an empty path: damage, never excused). A plain `bundle import` refuses it in pass 1
/// (`decode_patch_operations_for_admission`, before the first write), whoever reaches it, and leaves every file under `.prikk` as it was: the reason the wider excuse for a block that does not replay never covers it. The archive's twins:
/// `archive::import::tests::import_refuses_an_archive_carrying_an_undecodable_patch_and_writes_nothing` and `u4b_...::an_unreached_patch_with_a_damaged_path_is_never_excused`.
#[test]
fn bundle_import_refuses_a_patch_that_does_not_decode_and_writes_nothing() -> prikk_error::Result<()>
{
    use prikk_object::{CanonicalWriter, WireType};

    let root_block = signed_block(BlockKind::Root, Vec::new(), Vec::new(), None);
    let root_block_id = root_block.object_id();

    // CreateFile tags (payload/patch/operations.rs): 1=path, 2=node_id, 3=blob_id, 4=mode. Built
    // by driving `CanonicalWriter` directly -- bypassing `CreateFile`'s own validating
    // `encode_canonical`/`validate_repo_path` -- the identical bypass `archive/tests.rs::seal_
    // one_block_with_an_outside_version_rule_patch` already uses. The named blob id need not
    // exist anywhere: decode fails on the path itself, before any dependency is ever resolved.
    let mut create_file = CanonicalWriter::new();
    create_file.field_repo_path(1, "")?;
    create_file.field_bytes(2, NodeId::from_bytes([0x5c; 32]).as_bytes())?;
    create_file.field_object_id(3, &ObjectId::from_bytes([0x5d; 32]))?;
    create_file.field_u32(4, 0o100_644)?;
    let create_file_bytes = create_file.finish();

    let mut operation = CanonicalWriter::new();
    operation.field_u32(1, 1)?;
    operation.field_raw(10, WireType::Record, &create_file_bytes)?;
    let operation_bytes = operation.finish();

    let mut payload = CanonicalWriter::new();
    payload.field_raw(1, WireType::RecordListItem, &operation_bytes)?;
    let canonical_payload = payload.finish();

    let mut patch = ObjectEnvelope::unsigned(ObjectType::Patch, 1, canonical_payload);
    let patch_id = patch.object_id();
    patch.add_signature(crate::test_gates::test_support::rollback_author_signature())?;

    let child_block = signed_block(BlockKind::Normal, vec![root_block_id], vec![patch_id], None);
    let child_block_id = child_block.object_id();

    let ref_state = signed_ref_state_envelope("heads/main", None, child_block_id, 1);
    let ref_name = "heads/main".to_string();
    let objects = vec![ref_state, root_block, child_block, patch];
    let bytes = encode_bundle(&ref_name, &objects, &[], &test_manifest())?;

    let target_root = unique_temp_dir("p0-bundle-undecodable-patch");
    let target = RepositoryLayout::init(target_root.clone())?;
    let before = crate::test_gates::test_support::repository_bytes(&target)?;
    let options = BundleImportOptions::default_limits();
    let result = import_bundle_from_bytes(&target, &bytes, &options);
    let error = match result {
        Ok(report) => panic!("an undecodable patch must refuse, not import: {report:?}"),
        Err(err) => err,
    };
    assert_eq!(
        error.decode_failure_kind(),
        prikk_error::DecodeFailureKind::Corrupt,
        "{error}"
    );
    assert_eq!(
        crate::test_gates::test_support::repository_bytes(&target)?,
        before,
        "a refused bundle import must leave every file under .prikk unchanged"
    );

    let _ = std::fs::remove_dir_all(target_root);
    Ok(())
}

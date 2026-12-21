//! RFC 154 §6, 0.70.0 Part 1: `bundle export --with-ref-log` and what a bundle that carries the sender's signed ref-log records is
//! to `verify`, `preview` and a **plain** import. Each test names the perturbation that makes it fail (Series 2 design round §4).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use prikk_error::PrikkError;
use prikk_object::{ObjectEnvelope, ObjectId, ObjectType, RefUpdatePayload};

use super::non_fast_forward::seal_create_file_block;
use crate::bundle::{
    BundleImportOptions, BundleManifest, BundleScope, decode_bundle, encode_bundle, export_bundle,
    export_bundle_with_ref_log, import_bundle_from_bytes, verify_bundle_from_bytes,
};
use crate::received::read_received_pointer;
use crate::refs::RefStore;
use crate::test_gates::test_support::{
    repository_bytes, signed_ref_update_envelope, unique_temp_dir,
};
use crate::{FileObjectStore, RepositoryLayout};

/// A repository whose `heads/main` holds three states (`update_seq` 1, 2, 3), each published with its own record.
fn three_states(tag: &str) -> (RepositoryLayout, Vec<ObjectId>) {
    let layout = RepositoryLayout::init(unique_temp_dir(tag)).unwrap();
    let (b1, s1) = seal_create_file_block(&layout, None, "a.txt", 1, b"one\n", 1, None).unwrap();
    let (b2, s2) =
        seal_create_file_block(&layout, Some(b1), "b.txt", 2, b"two\n", 2, Some(s1)).unwrap();
    let (_b3, s3) =
        seal_create_file_block(&layout, Some(b2), "c.txt", 3, b"three\n", 3, Some(s2)).unwrap();
    (layout, vec![s3, s2, s1])
}

fn options() -> BundleImportOptions {
    BundleImportOptions::default_limits()
}

fn fresh_receiver(tag: &str) -> RepositoryLayout {
    RepositoryLayout::init(unique_temp_dir(tag)).unwrap()
}

fn refusal_text(error: PrikkError) -> String {
    error.to_string()
}

/// The records of a with-ref-log export, as the bundle's own object list holds them.
fn records_of(bytes: &[u8]) -> (Vec<ObjectEnvelope>, Vec<ObjectEnvelope>, BundleManifest) {
    let (_ref_name, objects, _keys, manifest) = decode_bundle(bytes, 1000, 1 << 24).unwrap();
    let (records, others): (Vec<_>, Vec<_>) = objects
        .into_iter()
        .partition(|object| object.object_type == ObjectType::RefUpdate);
    (
        records,
        others,
        manifest
            .map(|m| BundleManifest {
                repository_format: m.repository_format,
                tool_version: m.tool_version,
                scope: m.scope,
            })
            .unwrap(),
    )
}

/// Re-encode `objects` (records last) under `scope`, the way a hostile sender could.
fn reencode(sender: &RepositoryLayout, objects: &[ObjectEnvelope], scope: BundleScope) -> Vec<u8> {
    let (report, _) = export_bundle(sender, "heads/main").unwrap();
    let mut manifest = report.manifest;
    manifest.scope = scope;
    encode_bundle("heads/main", objects, &[], &manifest).unwrap()
}

#[test]
fn the_export_carries_one_record_per_state_and_the_manifest_says_so() {
    // Perturbation: carry only the tip's record, or leave the scope at single-ref.
    let (sender, _states) = three_states("r154p1-export");
    let (plain_report, plain) = export_bundle(&sender, "heads/main").unwrap();
    let (report, with) = export_bundle_with_ref_log(&sender, "heads/main").unwrap();
    assert_eq!(plain_report.ref_log_record_count, 0);
    assert_eq!(plain_report.manifest.scope, BundleScope::SingleRef);
    assert_eq!(report.manifest.scope, BundleScope::SingleRefWithRefLog);
    assert_eq!(report.ref_log_record_count, 3);
    // Fix 1 (Part 1 review): `object_count` counts objects. The records are frames, not objects, and are reported beside it.
    assert_eq!(report.object_count, plain_report.object_count);
    // The records go after every object, so the RefState stays first and nothing a reader of 0.69.0 would meet changes order.
    let (records, others, _) = records_of(&with);
    assert_eq!(records.len(), 3);
    assert_eq!(others.len(), plain_report.object_count);
    // Verify reports the same count and the same scope, with no repository.
    let verified = verify_bundle_from_bytes(&with, &options()).unwrap();
    assert_eq!(verified.ref_log_record_count, 3);
    assert_eq!(verified.ref_state_count, 3);
    assert_eq!(verified.object_count, plain_report.object_count);
    assert_eq!(
        verified.manifest.unwrap().scope,
        BundleScope::SingleRefWithRefLog
    );
    let plain_verified = verify_bundle_from_bytes(&plain, &options()).unwrap();
    assert_eq!(plain_verified.ref_log_record_count, 0);
}

#[test]
fn an_export_without_the_flag_is_byte_for_byte_what_it_always_was() {
    // Perturbation: let the plain export carry the records (the bytes change at once).
    let (sender, _) = three_states("r154p1-plain");
    let (_, first) = export_bundle(&sender, "heads/main").unwrap();
    let (_, second) = export_bundle(&sender, "heads/main").unwrap();
    assert_eq!(first, second);
    let (_, with) = export_bundle_with_ref_log(&sender, "heads/main").unwrap();
    assert_ne!(first, with);
    // The plain bytes end in scope tag 0, exactly the 0.69.0 shape.
    assert_eq!(&first[first.len() - 8..], &0_u64.to_be_bytes());
    assert_eq!(&with[with.len() - 8..], &1_u64.to_be_bytes());
}

#[test]
fn a_plain_import_of_a_records_bundle_lands_received_and_moves_nothing() {
    // Perturbation: let a plain import republish the records (a local ref then appears, and stikk and planeter would meet it).
    let (sender, states) = three_states("r154p1-plain-import-sender");
    let (_, with) = export_bundle_with_ref_log(&sender, "heads/main").unwrap();
    let (_, plain) = export_bundle(&sender, "heads/main").unwrap();

    let receiver = fresh_receiver("r154p1-plain-import-receiver");
    let report = import_bundle_from_bytes(&receiver, &with, &options()).unwrap();
    assert_eq!(report.ref_log_record_count, 3);
    assert!(!report.adopted);
    assert_eq!(
        read_received_pointer(&receiver, "remotes/heads/main")
            .unwrap()
            .map(|pointer| pointer.ref_state_id),
        Some(states[0])
    );
    // Nothing local: no pointer, no ref-log record, and no RefUpdate in the object store.
    let ref_store = RefStore::new(receiver.clone());
    assert_eq!(
        ref_store.read_current_ref_state_id("heads/main").unwrap(),
        None
    );
    assert!(
        ref_store
            .replay_log("heads/main")
            .unwrap()
            .records
            .is_empty()
    );

    // The same objects as the plain bundle brings, and nothing more.
    let other = fresh_receiver("r154p1-plain-import-receiver-2");
    let plain_report = import_bundle_from_bytes(&other, &plain, &options()).unwrap();
    assert_eq!(
        report.written_object_count,
        plain_report.written_object_count
    );
    assert_eq!(plain_report.ref_log_record_count, 0);
    assert_eq!(report.object_count, plain_report.object_count);
}

#[test]
fn an_export_refuses_a_state_without_a_record_naming_ref_complete() {
    // Perturbation: skip the per-state lookup (the bundle would then carry two of three records and the receiver could not adopt).
    let (sender, states) = three_states("r154p1-missing-record");
    let ref_store = RefStore::new(sender.clone());
    let records = ref_store.replay_log("heads/main").unwrap().records;
    let log_path = sender.ref_log_container_slot_path(crate::foundation::layout::ContainerSlot::A);
    let key = crate::foundation::layout::ref_name_key_bytes("heads/main");
    let mut kept = Vec::new();
    for record in &records[..2] {
        kept.extend(
            crate::refs::encode_ref_container_record_for_test(key, &record.envelope).unwrap(),
        );
    }
    std::fs::write(&log_path, kept).unwrap();

    let error = refusal_text(export_bundle_with_ref_log(&sender, "heads/main").unwrap_err());
    assert!(
        error.contains(&format!("holds no record for RefState {}", states[0])),
        "{error}"
    );
    assert!(error.contains("prikk ref complete heads/main"), "{error}");
    // 0.70.0 Part 4 fix: the keyless way names the record this bundle lacks.
    assert!(
        error.contains("a repository without one runs the cut `prikk bundle import --adopt` (or `prikk archive import --adopt`) again, with that bundle or archive or any `--with-ref-log` bundle that carries RefState")
            && error.contains(&format!("carries RefState {}'s record", states[0])),
        "{error}"
    );
    // The plain export does not depend on the log's tail and is unchanged.
    export_bundle(&sender, "heads/main").unwrap();
}

#[test]
fn a_record_in_a_bundle_whose_scope_does_not_carry_records_is_refused_whole() {
    // Perturbation: accept records in any scope (a scope-0 bundle with records is what a build that ignores the manifest would write).
    let (sender, _) = three_states("r154p1-scope0");
    let (_, with) = export_bundle_with_ref_log(&sender, "heads/main").unwrap();
    let (records, others, _) = records_of(&with);
    let mut objects = others;
    objects.extend(records);
    let bytes = reencode(&sender, &objects, BundleScope::SingleRef);
    let receiver = fresh_receiver("r154p1-scope0-receiver");
    let before = repository_bytes(&receiver).unwrap();
    for text in [
        refusal_text(verify_bundle_from_bytes(&bytes, &options()).unwrap_err()),
        refusal_text(import_bundle_from_bytes(&receiver, &bytes, &options()).unwrap_err()),
    ] {
        assert!(
            text.contains("does not declare the scope that carries them"),
            "{text}"
        );
    }
    assert_eq!(
        repository_bytes(&receiver).unwrap(),
        before,
        "a refused import writes nothing"
    );
}

/// Refuse `bytes` by verify and by a plain import, writing nothing, and return the sentence both gave.
fn refused_everywhere(bytes: &[u8], tag: &str) -> String {
    let receiver = fresh_receiver(tag);
    let before = repository_bytes(&receiver).unwrap();
    let from_verify = refusal_text(verify_bundle_from_bytes(bytes, &options()).unwrap_err());
    let from_import =
        refusal_text(import_bundle_from_bytes(&receiver, bytes, &options()).unwrap_err());
    assert_eq!(from_verify, from_import);
    assert_eq!(
        repository_bytes(&receiver).unwrap(),
        before,
        "a refused import writes nothing"
    );
    from_import
}

fn with_records_changed(
    sender: &RepositoryLayout,
    change: impl FnOnce(&mut Vec<ObjectEnvelope>),
) -> Vec<u8> {
    let (_, with) = export_bundle_with_ref_log(sender, "heads/main").unwrap();
    let (records, others, _) = records_of(&with);
    let mut records = records;
    change(&mut records);
    let mut objects = others;
    objects.extend(records);
    reencode(sender, &objects, BundleScope::SingleRefWithRefLog)
}

#[test]
fn two_records_for_one_state_are_refused_whole() {
    // Perturbation: take the first record per state and ignore the rest (a bundle that says it twice is not read for the one that suits).
    let (sender, states) = three_states("r154p1-dup");
    let bytes = with_records_changed(&sender, |records| {
        let again = records[0].clone();
        records.push(again);
    });
    let text = refused_everywhere(&bytes, "r154p1-dup-receiver");
    assert!(
        text.contains("carries two ref-log records for RefState"),
        "{text}"
    );
    assert!(
        states.iter().any(|state| text.contains(&state.to_string())),
        "{text}"
    );
}

#[test]
fn a_record_for_a_state_the_bundle_does_not_carry_is_refused_whole() {
    // Perturbation: skip the membership check.
    let (sender, states) = three_states("r154p1-foreign");
    let bogus = states[0];
    let bytes = with_records_changed(&sender, |records| {
        let stranger = signed_ref_update_envelope(
            "heads/main",
            Some(bogus),
            ObjectId::from_bytes([9; 32]),
            bogus,
            4,
        );
        records.push(stranger);
    });
    let text = refused_everywhere(&bytes, "r154p1-foreign-receiver");
    assert!(text.contains("which the bundle does not carry"), "{text}");

    // A record that names an object the bundle does carry, but which is a Block and not a RefState, is the same refusal.
    let block = ref_state_target(&sender, bogus);
    let bytes = with_records_changed(&sender, |records| {
        records.push(signed_ref_update_envelope(
            "heads/main",
            Some(bogus),
            block,
            block,
            4,
        ));
    });
    let text = refused_everywhere(&bytes, "r154p1-foreign-block-receiver");
    assert!(text.contains("which the bundle does not carry"), "{text}");
}

#[test]
fn a_record_that_disagrees_with_its_own_refstate_is_refused_whole_for_each_field() {
    // Perturbation: compare fewer fields (each case below turns red when its own comparison is dropped).
    let (sender, states) = three_states("r154p1-fields");
    let tip = states[0];
    let block = ref_state_target(&sender, tip);
    let cases: Vec<(&str, ObjectEnvelope)> = vec![
        (
            "update_seq",
            signed_ref_update_envelope("heads/main", Some(states[1]), tip, block, 9),
        ),
        (
            "old_ref_state_id",
            signed_ref_update_envelope("heads/main", Some(states[2]), tip, block, 3),
        ),
        (
            "new_target_object_id",
            signed_ref_update_envelope(
                "heads/main",
                Some(states[1]),
                tip,
                ObjectId::from_bytes([7; 32]),
                3,
            ),
        ),
        ("created_at", record_with_clock(tip, states[1], block, 5)),
    ];
    for (field, replacement) in cases {
        let bytes = with_records_changed(&sender, |records| {
            let at = records
                .iter()
                .position(|record| {
                    RefUpdatePayload::decode_canonical(&record.canonical_payload)
                        .unwrap()
                        .new_ref_state_id
                        == tip
                })
                .unwrap();
            records[at] = replacement;
        });
        let text = refused_everywhere(&bytes, &format!("r154p1-field-{field}"));
        assert!(text.contains(&format!("says {field}")), "{field}: {text}");
    }
}

fn ref_state_target(layout: &RepositoryLayout, state: ObjectId) -> ObjectId {
    use crate::object_store::ObjectReader;
    let store = FileObjectStore::new(layout.clone());
    let envelope = store
        .read_typed(state, ObjectType::RefState)
        .unwrap()
        .unwrap();
    prikk_object::RefStatePayload::decode_canonical(
        &envelope.canonical_payload,
        envelope.schema_version,
    )
    .unwrap()
    .target_object_id
}

#[test]
fn a_record_for_another_ref_and_an_unsigned_record_are_refused_whole() {
    // Perturbation: skip the ref-name check, or the signature-presence check.
    let (sender, states) = three_states("r154p1-name");
    let tip = states[0];
    let block = ref_state_target(&sender, tip);
    let other_ref = with_records_changed(&sender, |records| {
        records.push(signed_ref_update_envelope(
            "heads/other",
            Some(states[1]),
            tip,
            block,
            3,
        ));
    });
    let text = refused_everywhere(&other_ref, "r154p1-name-receiver");
    assert!(text.contains("names ref heads/other"), "{text}");

    let unsigned = with_records_changed(&sender, |records| {
        let at = records
            .iter()
            .position(|record| {
                RefUpdatePayload::decode_canonical(&record.canonical_payload)
                    .unwrap()
                    .new_ref_state_id
                    == tip
            })
            .unwrap();
        records[at] = ObjectEnvelope::unsigned(
            ObjectType::RefUpdate,
            1,
            records[at].canonical_payload.clone(),
        );
    });
    let text = refused_everywhere(&unsigned, "r154p1-unsigned-receiver");
    assert!(text.contains("carries no signature"), "{text}");
}

/// A record that is right in every field but the clock: schema 1 requires `created_at == 0`.
fn record_with_clock(
    state: ObjectId,
    previous: ObjectId,
    target: ObjectId,
    created_at: u64,
) -> ObjectEnvelope {
    use prikk_object::CanonicalEncode;
    let payload = RefUpdatePayload {
        ref_name: "heads/main".to_string(),
        old_ref_state_id: Some(previous),
        new_ref_state_id: state,
        new_target_object_id: target,
        update_seq: 3,
        created_at,
        author_key_id: "fixture".to_string(),
    };
    let mut envelope = ObjectEnvelope::unsigned(
        ObjectType::RefUpdate,
        1,
        payload.to_canonical_bytes().unwrap(),
    );
    envelope
        .add_signature(crate::test_gates::test_support::dummy_signature())
        .unwrap();
    envelope
}

#[test]
fn a_bundle_with_records_for_some_states_verifies_and_reports_both_counts() {
    // Perturbation (Part 1 review, fix 3): report only `ref_log_record_count`; a reader then cannot tell two records for three states from
    // two records for two. `verify` passes the bundle (a plain import needs no record); `--adopt` is what needs one per state.
    let (sender, _states) = three_states("r154p2-some-records");
    let bytes = with_records_changed(&sender, |records| {
        records.pop();
    });
    let verified = verify_bundle_from_bytes(&bytes, &options()).unwrap();
    assert_eq!(verified.ref_log_record_count, 2);
    assert_eq!(verified.ref_state_count, 3);
    // And the object count is the plain bundle's, however many records ride along.
    let (plain_report, _) = export_bundle(&sender, "heads/main").unwrap();
    assert_eq!(verified.object_count, plain_report.object_count);
}

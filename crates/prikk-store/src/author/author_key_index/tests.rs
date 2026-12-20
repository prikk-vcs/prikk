#![allow(clippy::indexing_slicing)]

use prikk_error::Result;

use super::{
    AuthorKeyEntry, AuthorKeyRecordStatus, decode_author_key_records, encode_author_key_record,
    lookup_author_key_entries, record_author_key_material,
};
use crate::foundation::layout::{DEFAULT_ACTIVE_NAME, RepositoryLayout};
use crate::lock::ActiveLock;
use crate::test_gates::test_support::unique_temp_dir;

fn sample_public_key(seed: u8) -> [u8; 32] {
    [seed; 32]
}

#[test]
fn a_single_key_entry_round_trips_through_decode() -> Result<()> {
    let entry = AuthorKeyEntry {
        key_id: "alice".to_string(),
        public_key: sample_public_key(1),
    };
    let bytes = encode_author_key_record(&entry)?;
    let replay = decode_author_key_records(&bytes)?;
    assert_eq!(replay.entries, vec![entry]);
    assert_eq!(replay.trailing_partial_bytes, 0);
    assert!(
        replay
            .record_outcomes
            .iter()
            .all(|outcome| matches!(outcome.status, AuthorKeyRecordStatus::Evaluated))
    );
    Ok(())
}

/// RFC 164 §9.2, Addendum 2 item 3's whole-record sweep: flip every byte of a single complete
/// author-key record in turn and assert none of them decodes to a tail. Decode only, cheap.
#[test]
fn no_offset_of_a_single_author_key_record_decodes_to_a_tail() -> Result<()> {
    let entry = AuthorKeyEntry {
        key_id: "alice".to_string(),
        public_key: sample_public_key(1),
    };
    let sound = encode_author_key_record(&entry)?;
    for offset in 0..sound.len() {
        let mut flipped = sound.clone();
        flipped[offset] ^= 0xFF;
        let replay = decode_author_key_records(&flipped)?;
        assert_eq!(
            replay.trailing_partial_bytes, 0,
            "offset {offset}: a flipped byte in the only (complete) record must never read as a tail"
        );
        assert!(
            replay
                .record_outcomes
                .iter()
                .any(|outcome| matches!(outcome.status, AuthorKeyRecordStatus::Failed { .. })),
            "offset {offset}: a flipped byte must be reported as damage, not silently dropped"
        );
    }
    Ok(())
}

#[test]
fn trailing_partial_key_bytes_are_tolerated_not_treated_as_corruption() -> Result<()> {
    let entry = AuthorKeyEntry {
        key_id: "alice".to_string(),
        public_key: sample_public_key(1),
    };
    let mut bytes = encode_author_key_record(&entry)?;
    bytes.extend_from_slice(&[0_u8; 10]);
    let replay = decode_author_key_records(&bytes)?;
    assert_eq!(replay.entries, vec![entry]);
    assert_eq!(replay.trailing_partial_bytes, 10);
    Ok(())
}

/// Decode-level isolation, matching `trust_index.rs`'s own key-material precedent: a damaged entry
/// is named at its own offset and the scan resyncs past it.
#[test]
fn isolates_a_damaged_key_entry_and_reads_sound_entries_around_it() -> Result<()> {
    let first = AuthorKeyEntry {
        key_id: "alice".to_string(),
        public_key: sample_public_key(1),
    };
    let damaged_source = AuthorKeyEntry {
        key_id: "bob".to_string(),
        public_key: sample_public_key(2),
    };
    let third = AuthorKeyEntry {
        key_id: "carol".to_string(),
        public_key: sample_public_key(3),
    };
    let mut bytes = encode_author_key_record(&first)?;
    let damaged_start = bytes.len();
    let damaged_record = encode_author_key_record(&damaged_source)?;
    let damaged_end = damaged_start + damaged_record.len();
    bytes.extend_from_slice(&damaged_record);
    bytes.extend_from_slice(&encode_author_key_record(&third)?);
    bytes[damaged_end - 1] ^= 0x01;

    let replay = decode_author_key_records(&bytes)?;
    let failed_offsets: Vec<_> = replay
        .record_outcomes
        .iter()
        .filter_map(|outcome| match &outcome.status {
            AuthorKeyRecordStatus::Failed { .. } => Some(outcome.offset),
            AuthorKeyRecordStatus::Evaluated => None,
        })
        .collect();
    assert_eq!(failed_offsets, vec![damaged_start]);
    assert_eq!(replay.entries, vec![first, third]);
    Ok(())
}

#[test]
fn a_repository_with_no_container_file_reads_as_empty_not_an_error() -> Result<()> {
    // A repository initialized before this container existed -- the module doc's own migration
    // note. `RepositoryLayout::init` now allocates the file, so simulate the pre-increment case by
    // removing it after init.
    let root = unique_temp_dir("author-key-index-missing-container");
    let layout = RepositoryLayout::init(root.clone())?;
    std::fs::remove_file(layout.author_key_container_path())?;
    assert_eq!(lookup_author_key_entries(&layout, "alice")?, Vec::new());
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// DC-53 Stage 1 implementation review v1, B1: a repository initialized before this container
/// existed must still be able to *author* afterward, not just read as empty.
/// `append_file_required` requires the target to exist, unlike the read path -- this reproduces
/// the review's own probe (remove the container after `init`, then try to record) and proves
/// `record_author_key_material` self-heals the container rather than failing.
#[test]
fn record_author_key_material_creates_a_missing_container_before_appending() -> Result<()> {
    let root = unique_temp_dir("author-key-index-missing-container-write");
    let layout = RepositoryLayout::init(root.clone())?;
    std::fs::remove_file(layout.author_key_container_path())?;
    assert!(!layout.author_key_container_path().is_file());
    let lock = ActiveLock::acquire(&layout, DEFAULT_ACTIVE_NAME)?;
    record_author_key_material(&layout, "alice", sample_public_key(1), &lock)?;
    assert!(layout.author_key_container_path().is_file());
    let entries = lookup_author_key_entries(&layout, "alice")?;
    assert_eq!(
        entries,
        vec![AuthorKeyEntry {
            key_id: "alice".to_string(),
            public_key: sample_public_key(1),
        }]
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

#[test]
fn record_author_key_material_is_idempotent_for_the_same_pair() -> Result<()> {
    let root = unique_temp_dir("author-key-index-idempotent");
    let layout = RepositoryLayout::init(root.clone())?;
    let lock = ActiveLock::acquire(&layout, DEFAULT_ACTIVE_NAME)?;
    record_author_key_material(&layout, "alice", sample_public_key(1), &lock)?;
    record_author_key_material(&layout, "alice", sample_public_key(1), &lock)?;
    let entries = lookup_author_key_entries(&layout, "alice")?;
    assert_eq!(entries.len(), 1, "{entries:?}");
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// DC-53 Stage 2, D8: a second, different key for an existing `key_id` is refused, not appended --
/// superseding Stage 1's own permissive behaviour, which this test used to assert.
#[test]
fn record_author_key_material_rejects_a_conflicting_key() -> Result<()> {
    let root = unique_temp_dir("author-key-index-conflict-rejected");
    let layout = RepositoryLayout::init(root.clone())?;
    let lock = ActiveLock::acquire(&layout, DEFAULT_ACTIVE_NAME)?;
    record_author_key_material(&layout, "alice", sample_public_key(1), &lock)?;
    assert!(record_author_key_material(&layout, "alice", sample_public_key(2), &lock).is_err());
    let entries = lookup_author_key_entries(&layout, "alice")?;
    assert_eq!(
        entries,
        vec![AuthorKeyEntry {
            key_id: "alice".to_string(),
            public_key: sample_public_key(1),
        }],
        "a rejected conflicting key must not be appended -- {entries:?}"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

#[test]
fn lookup_only_returns_entries_for_the_requested_key_id() -> Result<()> {
    let root = unique_temp_dir("author-key-index-scoped-lookup");
    let layout = RepositoryLayout::init(root.clone())?;
    let lock = ActiveLock::acquire(&layout, DEFAULT_ACTIVE_NAME)?;
    record_author_key_material(&layout, "alice", sample_public_key(1), &lock)?;
    record_author_key_material(&layout, "bob", sample_public_key(2), &lock)?;
    assert_eq!(
        lookup_author_key_entries(&layout, "alice")?,
        vec![AuthorKeyEntry {
            key_id: "alice".to_string(),
            public_key: sample_public_key(1),
        }]
    );
    assert_eq!(lookup_author_key_entries(&layout, "carol")?, Vec::new());
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

// ---- 0.70.0 Series 1a (K1): the public key an author block carries, the signature it names, and the listing ----

use super::{
    PatchAuthorOutcome, force_conflicting_author_key_entry_for_test, patch_author,
    recorded_author_keys,
};
use crate::{AuthorSigner, Ed25519AuthorSigner, author_signature};
use prikk_error::PrikkError;
use prikk_object::{ObjectEnvelope, ObjectType, Signature};

/// `patch_author`'s answer for an envelope that carries an AUTHOR signature.
fn author_block(
    layout: &RepositoryLayout,
    envelope: &ObjectEnvelope,
) -> Result<super::PatchAuthor> {
    patch_author(layout, envelope)?.ok_or_else(|| {
        PrikkError::MalformedData("the envelope carries no AUTHOR signature".to_string())
    })
}

fn hex_of(key: [u8; 32]) -> String {
    prikk_hash::to_hex(&key)
}

fn corrupted_signature(mut signature: Signature) -> Signature {
    if let Some(byte) = signature.signature_bytes.first_mut() {
        *byte ^= 0x01;
    }
    signature
}

/// A patch envelope signed by `first` and then by `second` (`corrupt_second`: its signature bytes are changed).
fn two_author_envelope(
    first: &Ed25519AuthorSigner,
    second: &Ed25519AuthorSigner,
    corrupt_second: bool,
) -> Result<ObjectEnvelope> {
    let mut envelope = ObjectEnvelope::unsigned(ObjectType::Patch, 1, b"k1 two authors".to_vec());
    let id = envelope.object_id();
    envelope.add_signature(author_signature(first, id)?)?;
    let signature = author_signature(second, id)?;
    envelope.add_signature(if corrupt_second {
        corrupted_signature(signature)
    } else {
        signature
    })?;
    Ok(envelope)
}

/// **The author block names the signature that failed, not the first** (0.60.0 to 0.69.0 named the first), with that signature's own recorded key. The twin, both valid,
/// names the first. **Red control** (`.git-exclude/logs/0.70.0-series-1a/red-control-failing-signature.txt`): `find(first)` restored in `patch_author`.
#[test]
fn the_author_block_names_the_signature_that_failed_and_its_key() -> Result<()> {
    let root = unique_temp_dir("k1-names-the-failing-signature");
    let layout = RepositoryLayout::init(root.clone())?;
    let first = Ed25519AuthorSigner::from_seed("a-first-author", &[0x51; 32])?;
    let second = Ed25519AuthorSigner::from_seed("b-second-author", &[0x52; 32])?;
    let lock = ActiveLock::acquire(&layout, DEFAULT_ACTIVE_NAME)?;
    record_author_key_material(&layout, first.key_id(), first.public_key_bytes(), &lock)?;
    record_author_key_material(&layout, second.key_id(), second.public_key_bytes(), &lock)?;
    drop(lock);

    let twin = author_block(&layout, &two_author_envelope(&first, &second, false)?)?;
    assert_eq!(twin.key_id, "a-first-author");
    assert_eq!(twin.outcome, PatchAuthorOutcome::Sound);
    assert_eq!(twin.public_key, Some(hex_of(first.public_key_bytes())));

    let failed = author_block(&layout, &two_author_envelope(&first, &second, true)?)?;
    assert_eq!(
        failed.key_id, "b-second-author",
        "the signature that failed, not the first"
    );
    assert_eq!(failed.outcome, PatchAuthorOutcome::Invalid);
    assert_eq!(
        failed.public_key,
        Some(hex_of(second.public_key_bytes())),
        "one key is recorded for the id: it is the one to compare"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// Each `(outcome, public_key)` row of the table, once: sound, unverifiable, invalid with the key, invalid with two keys, and unreadable. The two-keys row names the id
/// that holds them even where the first signature is sound.
#[test]
fn every_row_of_the_author_table_is_what_patch_author_gives() -> Result<()> {
    let root = unique_temp_dir("k1-every-row-of-the-table");
    let layout = RepositoryLayout::init(root.clone())?;
    let alice = Ed25519AuthorSigner::from_seed("alice", &[0x61; 32])?;
    let stranger = Ed25519AuthorSigner::from_seed("stranger", &[0x62; 32])?;
    let lock = ActiveLock::acquire(&layout, DEFAULT_ACTIVE_NAME)?;
    record_author_key_material(&layout, alice.key_id(), alice.public_key_bytes(), &lock)?;
    drop(lock);
    let signed_by = |signer: &Ed25519AuthorSigner| -> Result<ObjectEnvelope> {
        let mut envelope = ObjectEnvelope::unsigned(ObjectType::Patch, 1, b"k1 table".to_vec());
        let id = envelope.object_id();
        envelope.add_signature(author_signature(signer, id)?)?;
        Ok(envelope)
    };

    // sound: the key.
    let sound = author_block(&layout, &signed_by(&alice)?)?;
    assert_eq!(
        (sound.outcome, sound.public_key),
        (
            PatchAuthorOutcome::Sound,
            Some(hex_of(alice.public_key_bytes()))
        )
    );
    // unverifiable: nothing recorded for the id.
    let unrecorded = author_block(&layout, &signed_by(&stranger)?)?;
    assert_eq!(
        (unrecorded.outcome, unrecorded.public_key),
        (PatchAuthorOutcome::Unverifiable, None)
    );
    // invalid with the key: one key recorded for the id, and the signature does not verify against it.
    let impostor = Ed25519AuthorSigner::from_seed("alice", &[0x63; 32])?;
    let invalid = author_block(&layout, &signed_by(&impostor)?)?;
    assert_eq!(
        (invalid.outcome, invalid.public_key),
        (
            PatchAuthorOutcome::Invalid,
            Some(hex_of(alice.public_key_bytes()))
        )
    );
    // invalid with no key: two different keys recorded for the id.
    force_conflicting_author_key_entry_for_test(&layout, "alice", impostor.public_key_bytes())?;
    let two = author_block(&layout, &signed_by(&alice)?)?;
    assert_eq!(
        (two.key_id.as_str(), two.outcome, two.public_key),
        ("alice", PatchAuthorOutcome::Invalid, None)
    );
    // The listing: one entry for the id, both keys, sorted.
    let listed = recorded_author_keys(&layout)?;
    assert_eq!(listed.len(), 1);
    let mut both = vec![
        hex_of(alice.public_key_bytes()),
        hex_of(impostor.public_key_bytes()),
    ];
    both.sort();
    assert_eq!(listed[0].public_keys, both);

    // unreadable: a damaged entry. The signature was never checked, so it is not `invalid`; the listing refuses with the same sentence.
    let path = layout.author_key_container_path();
    let mut bytes = std::fs::read(&path)?;
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    std::fs::write(&path, &bytes)?;
    let unreadable = author_block(&layout, &signed_by(&alice)?)?;
    assert_eq!(
        (
            unreadable.key_id.as_str(),
            unreadable.outcome,
            unreadable.public_key
        ),
        ("alice", PatchAuthorOutcome::Unreadable, None)
    );
    let refused = recorded_author_keys(&layout);
    assert!(
        matches!(refused, Err(PrikkError::Integrity(ref message)) if message.contains("author key container has a damaged entry")),
        "{refused:?}"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

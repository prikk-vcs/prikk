//! 0.70.0 fix round 5 (external review 100, §2.2): `verify` judges the publication trust of a Block or RefState at its **latest** stored record, as every reader does.
//! A RefState stored first from a damaged file (no usable maintainer signature) and then from the good one (RFC 156 merges the good signature into a later record) is one
//! RefState whose current record is trusted; the earlier record, which the later one replaced, is not a finding. Nothing is lost by it: the later record holds every signature
//! of the earlier, so a bad signature under an adopted key is still reported. Each test names the perturbation that makes it fail.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use prikk_error::Result;
use prikk_object::{
    BlockKind, BlockPayload, CanonicalEncode, ObjectEnvelope, ObjectId, ObjectType, RefKind,
    RefStatePayload, RefUpdatePayload, Signature,
};

use crate::maintainer_signing::MaintainerSigner;
use crate::test_gates::test_support::unique_temp_dir;
use crate::{
    Ed25519MaintainerSigner, FileObjectStore, ObjectWriter, RepositoryLayout,
    add_trusted_maintainer, derive_next_state_root, maintainer_signature, verify_repository,
};

fn signer(label: &str, byte: u8) -> Ed25519MaintainerSigner {
    Ed25519MaintainerSigner::from_seed(label, &[byte; 32]).unwrap()
}

fn adopt(layout: &RepositoryLayout, signer: &Ed25519MaintainerSigner) {
    let key: String = signer
        .public_key_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    add_trusted_maintainer(layout, signer.key_id(), &key).unwrap();
}

fn corrupted(mut signature: Signature) -> Signature {
    if let Some(byte) = signature.signature_bytes.first_mut() {
        *byte ^= 0x01;
    }
    signature
}

/// A repository whose `heads/main` is published (one state, one block), with `adopted` adopted, and the RefState stored **twice**: first carrying `first_signatures`, then
/// carrying `second_signatures` (the store merges them into the later record). `which` picks the object type the pair is stored for: a RefState or the Block.
fn published_with_two_records(
    tag: &str,
    adopted: &[&Ed25519MaintainerSigner],
    which: ObjectType,
    first_signatures: impl Fn(ObjectType, ObjectId) -> Vec<Signature>,
    second_signatures: impl Fn(ObjectType, ObjectId) -> Vec<Signature>,
) -> (std::path::PathBuf, RepositoryLayout) {
    let root = unique_temp_dir(tag);
    let layout = RepositoryLayout::init(root.clone()).unwrap();
    for signer in adopted {
        adopt(&layout, signer);
    }
    let mut objects = FileObjectStore::new(layout.clone());
    let block_payload = BlockPayload {
        parent_block_ids: Vec::new(),
        kind: BlockKind::Root,
        patch_ids: Vec::new(),
        state_merkle_root: derive_next_state_root(&mut objects, None, &[]).unwrap(),
        snapshot_blob_ref: None,
        mainline_parent_id: None,
        merge_baseline_block_id: None,
    };
    let block_bytes = block_payload.to_canonical_bytes().unwrap();
    let block_id = ObjectEnvelope::unsigned(ObjectType::Block, 2, block_bytes.clone()).object_id();
    let state_payload = |target: ObjectId| RefStatePayload {
        ref_name: "heads/main".to_string(),
        kind: RefKind::Branch,
        target_object_id: target,
        update_seq: 1,
        previous_ref_state_id: None,
        required_attestation_ids: Vec::new(),
        closed: false,
    };
    let state_bytes = state_payload(block_id).to_canonical_bytes().unwrap();
    let state_id =
        ObjectEnvelope::unsigned(ObjectType::RefState, 1, state_bytes.clone()).object_id();
    let store = |objects: &mut FileObjectStore,
                 object_type: ObjectType,
                 version: u32,
                 bytes: &[u8],
                 signatures: Vec<Signature>| {
        let mut envelope = ObjectEnvelope::unsigned(object_type, version, bytes.to_vec());
        for signature in signatures {
            envelope.add_signature(signature).unwrap();
        }
        objects.write_object(&envelope).unwrap();
    };
    let good = |object_type: ObjectType, id: ObjectId| {
        vec![maintainer_signature(adopted[0], object_type, id).unwrap()]
    };
    // The object that is not the pair under test is stored once, signed by the first adopted key.
    if which == ObjectType::RefState {
        store(
            &mut objects,
            ObjectType::Block,
            2,
            &block_bytes,
            good(ObjectType::Block, block_id),
        );
        store(
            &mut objects,
            ObjectType::RefState,
            1,
            &state_bytes,
            first_signatures(ObjectType::RefState, state_id),
        );
        store(
            &mut objects,
            ObjectType::RefState,
            1,
            &state_bytes,
            second_signatures(ObjectType::RefState, state_id),
        );
    } else {
        store(
            &mut objects,
            ObjectType::Block,
            2,
            &block_bytes,
            first_signatures(ObjectType::Block, block_id),
        );
        store(
            &mut objects,
            ObjectType::Block,
            2,
            &block_bytes,
            second_signatures(ObjectType::Block, block_id),
        );
        store(
            &mut objects,
            ObjectType::RefState,
            1,
            &state_bytes,
            good(ObjectType::RefState, state_id),
        );
    }
    let update_payload = RefUpdatePayload {
        ref_name: "heads/main".to_string(),
        old_ref_state_id: None,
        new_ref_state_id: state_id,
        new_target_object_id: block_id,
        update_seq: 1,
        created_at: 0,
        author_key_id: adopted[0].key_id().to_string(),
    };
    let mut update = ObjectEnvelope::unsigned(
        ObjectType::RefUpdate,
        1,
        update_payload.to_canonical_bytes().unwrap(),
    );
    let update_id = update.object_id();
    update
        .add_signature(maintainer_signature(adopted[0], ObjectType::RefUpdate, update_id).unwrap())
        .unwrap();
    crate::refs::append_log_record_for_signature_test(&layout, "heads/main", &update).unwrap();
    crate::refs::write_ref_pointer_candidate_for_test(&layout, "heads/main", state_id).unwrap();
    (root, layout)
}

fn trust_codes(layout: &RepositoryLayout) -> Result<Vec<&'static str>> {
    Ok(verify_repository(layout)?
        .publication_trust_issues
        .iter()
        .map(|issue| issue.code)
        .collect())
}

/// **A record that a later one replaced is not judged.** A RefState and a Block each stored first with no signature, then with the good one: `verify` finds no trust issue.
/// **Perturb:** judge every stored record (`replaced_by_a_later_record` always false): the first, unsigned record is `PRIKK-TRUST-PUBLICATION-UNTRUSTED`.
#[test]
fn an_unsigned_first_record_replaced_by_a_signed_one_is_not_a_finding() -> Result<()> {
    let maintainer = signer("fix5-latest-a", 0x41);
    for which in [ObjectType::RefState, ObjectType::Block] {
        let (root, layout) = published_with_two_records(
            "fix5-latest-unsigned",
            &[&maintainer],
            which,
            |_, _| Vec::new(),
            |object_type, id| vec![maintainer_signature(&maintainer, object_type, id).unwrap()],
        );
        assert_eq!(trust_codes(&layout)?, Vec::<&str>::new(), "{which:?}");
        let _ = std::fs::remove_dir_all(root);
    }
    Ok(())
}

/// **Control: the latest record is judged.** The same pair in the other order (signed first, then a record that has no trusted signature of its own) is *one* record
/// carrying the first record's signature too, so it is trusted: a later record never **removes** what an earlier one held. And a repository whose only record is unsigned
/// is still `PRIKK-TRUST-PUBLICATION-UNTRUSTED`. **Perturb:** skip the trust judgement for every record: the unsigned-only repository is clean.
#[test]
fn a_record_nothing_replaces_is_still_judged() -> Result<()> {
    let maintainer = signer("fix5-latest-b", 0x42);
    for which in [ObjectType::RefState, ObjectType::Block] {
        let (root, layout) = published_with_two_records(
            "fix5-latest-only-unsigned",
            &[&maintainer],
            which,
            |_, _| Vec::new(),
            |_, _| Vec::new(),
        );
        assert!(
            trust_codes(&layout)?.contains(&"PRIKK-TRUST-PUBLICATION-UNTRUSTED"),
            "{which:?}"
        );
        let _ = std::fs::remove_dir_all(root);
        let (root, layout) = published_with_two_records(
            "fix5-latest-signed-then-bare",
            &[&maintainer],
            which,
            |object_type, id| vec![maintainer_signature(&maintainer, object_type, id).unwrap()],
            |_, _| Vec::new(),
        );
        assert_eq!(trust_codes(&layout)?, Vec::<&str>::new(), "{which:?}");
        let _ = std::fs::remove_dir_all(root);
    }
    Ok(())
}

/// **Nothing is lost by judging only the latest record.** The first record carries a bad signature under an adopted key (and nothing else); the second carries the good
/// one. The merged, latest record holds both, so the bad signature is **still reported**. **Perturb:** skip the trust judgement for a record that has an earlier one
/// (judge nothing once an id is stored twice): the bad signature goes unreported and this fails.
#[test]
fn a_bad_signature_under_an_adopted_key_in_the_first_record_is_still_reported_after_a_merge()
-> Result<()> {
    let first = signer("a-first-maintainer", 0x43);
    let second = signer("b-second-maintainer", 0x44);
    for which in [ObjectType::RefState, ObjectType::Block] {
        let (root, layout) = published_with_two_records(
            "fix5-latest-bad-merged",
            &[&first, &second],
            which,
            |object_type, id| {
                vec![corrupted(
                    maintainer_signature(&second, object_type, id).unwrap(),
                )]
            },
            |object_type, id| vec![maintainer_signature(&first, object_type, id).unwrap()],
        );
        let codes = trust_codes(&layout)?;
        assert!(
            codes.contains(&"PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE"),
            "{which:?}: {codes:?}"
        );
        let _ = std::fs::remove_dir_all(root);
    }
    Ok(())
}

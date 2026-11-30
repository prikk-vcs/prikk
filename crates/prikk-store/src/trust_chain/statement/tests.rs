//! 0.61.0 Series 4 part 1: the statement file's bytes and its strict decoding.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use prikk_crypto::Ed25519KeyPair;
use prikk_object::ObjectId;

use super::StatementFile;
use crate::trust_chain::{PointRef, TransitionAction, TrustPoint};

const SEED: [u8; 32] = [0x44; 32];

fn id(byte: u8) -> ObjectId {
    ObjectId::from_bytes([byte; 32])
}

fn actions() -> Vec<TransitionAction> {
    let point = TrustPoint {
        refs: vec![PointRef {
            ref_name: "heads/main".to_string(),
            tip_block: id(0x11),
            tip_ref_state: Some(id(0x12)),
        }],
    };
    vec![
        TransitionAction::Add {
            key_id: "new".to_string(),
            public_key: [0xA1; 32],
        },
        TransitionAction::Remove {
            key_id: "old".to_string(),
        },
        TransitionAction::Retire {
            key_id: "lost".to_string(),
            point: point.clone(),
            reason: Some("lost".to_string()),
        },
        TransitionAction::Rotate {
            from: "k1".to_string(),
            to: "k2".to_string(),
            public_key: [0xB2; 32],
            point,
        },
    ]
}

fn statement(action: TransitionAction) -> StatementFile {
    StatementFile::sign(action, "signer", &SEED, [0x33; 32], id(0x44)).unwrap()
}

/// Every action round-trips, and the record it becomes verifies as it stands (the signature is the chain's own preimage).
#[test]
fn every_action_round_trips_and_its_signature_verifies() {
    let public = Ed25519KeyPair::from_seed(&SEED).public_key_bytes();
    for action in actions() {
        let file = statement(action.clone());
        let bytes = file.encode().unwrap();
        assert_eq!(&bytes[..8], b"PTRUSTM1");
        assert_eq!(StatementFile::decode(&bytes).unwrap(), file, "{action:?}");
        assert!(file.verifies_against(&public), "{action:?}");
        let other = Ed25519KeyPair::from_seed(&[0x45; 32]).public_key_bytes();
        assert!(!file.verifies_against(&other), "{action:?}");
        // The record `apply` would append is the chain's own signed record.
        let record = file.to_record(5);
        assert_eq!(record.previous_record_hash, [0x33; 32]);
        assert_eq!(record.action, action);
        let preimage = crate::trust_chain::signature_preimage(&record)
            .unwrap()
            .unwrap();
        assert!(
            prikk_crypto::verify_ed25519(&public, &preimage, &record.signing.unwrap().signature)
                .is_ok()
        );
    }
}

/// Decoding is strict: a changed byte anywhere (the checksum covers the header and the body), a cut, an extension, a wrong magic and a wrong version are each an error.
#[test]
fn decoding_is_strict() {
    let bytes = statement(actions().remove(3)).encode().unwrap();
    for at in 0..bytes.len() {
        let mut bad = bytes.clone();
        bad[at] ^= 0x01;
        assert!(
            StatementFile::decode(&bad).is_err(),
            "a changed byte at {at}"
        );
    }
    for len in 0..bytes.len() {
        assert!(
            StatementFile::decode(&bytes[..len]).is_err(),
            "cut at {len}"
        );
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(StatementFile::decode(&longer).is_err(), "a trailing byte");
    assert!(StatementFile::decode(&[]).is_err());
    // A body whose frame is sound and whose fields end early or late: rebuild the frame around a body with a trailing byte.
    let body = &bytes[50..];
    let mut padded = body.to_vec();
    padded.push(0);
    let len = u64::try_from(padded.len()).unwrap();
    let mut frame = Vec::new();
    frame.extend_from_slice(b"PTRUSTM1");
    frame.extend_from_slice(&1_u16.to_be_bytes());
    frame.extend_from_slice(&len.to_be_bytes());
    frame.extend_from_slice(&prikk_hash::sha256_parts(&[
        b"PTRUSTM1",
        &1_u16.to_be_bytes(),
        &len.to_be_bytes(),
        &padded,
    ]));
    frame.extend_from_slice(&padded);
    assert!(
        StatementFile::decode(&frame).is_err(),
        "a sound frame whose body has a trailing byte"
    );
}

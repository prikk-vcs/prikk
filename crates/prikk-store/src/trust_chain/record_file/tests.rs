//! 0.61.0 Series 5 part 0: the trust-record file's bytes and its strict decoding.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::TrustRecordFile;
use crate::trust_chain::{TransitionAction, TransitionRecord, record_hash};

fn file() -> TrustRecordFile {
    let first = TransitionRecord {
        seq: 1,
        previous_record_hash: [7; 32],
        action: TransitionAction::Add {
            key_id: "third".to_string(),
            public_key: [0xA3; 32],
        },
        signing: None,
    };
    let second = TransitionRecord {
        seq: 2,
        previous_record_hash: record_hash(&first).unwrap(),
        action: TransitionAction::Remove {
            key_id: "second".to_string(),
        },
        signing: None,
    };
    TrustRecordFile {
        policy: Some(vec!["first".to_string(), "second".to_string()]),
        keys: vec![
            ("first".to_string(), [0xA1; 32]),
            ("second".to_string(), [0xA2; 32]),
            ("third".to_string(), [0xA3; 32]),
        ],
        chain: vec![first, second],
    }
}

/// Round trip, with a chain, without one, and with no policy.
#[test]
fn it_round_trips() {
    let full = file();
    let bytes = full.encode().unwrap();
    assert_eq!(&bytes[..8], b"PTRUSTE1");
    assert_eq!(TrustRecordFile::decode(&bytes).unwrap(), full);
    let epoch_only = TrustRecordFile {
        chain: Vec::new(),
        ..file()
    };
    assert_eq!(
        TrustRecordFile::decode(&epoch_only.encode().unwrap()).unwrap(),
        epoch_only
    );
    let chain_only = TrustRecordFile {
        policy: None,
        keys: Vec::new(),
        ..file()
    };
    assert_eq!(
        TrustRecordFile::decode(&chain_only.encode().unwrap()).unwrap(),
        chain_only
    );
}

/// Strict: every changed byte, every prefix, a trailing byte, a bound id twice, and a sound frame whose fields end late or early.
#[test]
fn decoding_is_strict() {
    let bytes = file().encode().unwrap();
    for at in 0..bytes.len() {
        let mut bad = bytes.clone();
        bad[at] ^= 0x01;
        assert!(
            TrustRecordFile::decode(&bad).is_err(),
            "a changed byte at {at}"
        );
    }
    for len in 0..bytes.len() {
        assert!(
            TrustRecordFile::decode(&bytes[..len]).is_err(),
            "cut at {len}"
        );
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(TrustRecordFile::decode(&longer).is_err());
    let twice = TrustRecordFile {
        keys: vec![("a".to_string(), [1; 32]), ("a".to_string(), [2; 32])],
        ..file()
    };
    assert!(
        TrustRecordFile::decode(&twice.encode().unwrap()).is_err(),
        "an id bound twice"
    );
    // A sound frame (checksum recomputed) around a body with a trailing byte.
    let body = &bytes[50..];
    let mut padded = body.to_vec();
    padded.push(0);
    let len = u64::try_from(padded.len()).unwrap();
    let mut frame = Vec::new();
    frame.extend_from_slice(b"PTRUSTE1");
    frame.extend_from_slice(&1_u16.to_be_bytes());
    frame.extend_from_slice(&len.to_be_bytes());
    frame.extend_from_slice(&prikk_hash::sha256_parts(&[
        b"PTRUSTE1",
        &1_u16.to_be_bytes(),
        &len.to_be_bytes(),
        &padded,
    ]));
    frame.extend_from_slice(&padded);
    assert!(
        TrustRecordFile::decode(&frame).is_err(),
        "trailing bytes in a sound frame"
    );
}

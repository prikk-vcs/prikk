//! The chain's witness: its frame, and the rule the derivation holds the chain to (0.61.0 release prep P6).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::{WitnessRecord, WitnessSpec, check, witness_for};
use crate::trust_chain::container::StoredTransition;
use crate::trust_chain::framed::{decode_frames, encode_frame_of};
use crate::trust_chain::{TransitionAction, TransitionRecord};

fn stored(seq: u64, seed: u8) -> StoredTransition {
    StoredTransition {
        record: TransitionRecord {
            seq,
            previous_record_hash: [seed; 32],
            action: TransitionAction::Remove {
                key_id: format!("k{seq}"),
            },
            signing: None,
        },
        hash: [seed.wrapping_add(u8::try_from(seq).unwrap()); 32],
    }
}

fn chain(n: u64) -> Vec<StoredTransition> {
    (1..=n).map(|seq| stored(seq, 7)).collect()
}

fn frame_of(record: &WitnessRecord) -> Vec<u8> {
    let mut body = record.len.to_be_bytes().to_vec();
    body.extend_from_slice(&record.tip);
    encode_frame_of::<WitnessSpec>(&body).unwrap()
}

/// A witness record is one frame, read back whole; two frames read as two.
#[test]
fn a_witness_frame_round_trips() {
    let one = WitnessRecord {
        len: 1,
        tip: [3; 32],
    };
    let two = WitnessRecord {
        len: 2,
        tip: [4; 32],
    };
    let mut bytes = frame_of(&one);
    assert_eq!(bytes.len(), 8 + 2 + 8 + 32 + 40);
    bytes.extend(frame_of(&two));
    let replay = decode_frames::<WitnessSpec>(&bytes).unwrap();
    assert_eq!(replay.items, vec![one, two]);
    assert_eq!(replay.trailing_partial_bytes, 0);
}

/// **Strict:** every byte of a frame changed is not the record it was (a tail or damage, never a different record that reads), and every prefix of a frame is a torn tail.
#[test]
fn a_changed_or_cut_frame_never_reads_as_a_record() {
    let record = WitnessRecord {
        len: 5,
        tip: [9; 32],
    };
    let frame = frame_of(&record);
    for at in 0..frame.len() {
        let mut bad = frame.clone();
        bad[at] ^= 0x01;
        let replay = decode_frames::<WitnessSpec>(&bad).unwrap();
        assert!(replay.items.is_empty(), "byte {at} changed: {replay:?}");
    }
    for cut in 1..frame.len() {
        let replay = decode_frames::<WitnessSpec>(&frame[..cut]).unwrap();
        assert!(replay.items.is_empty(), "cut at {cut}");
        assert_eq!(
            replay.trailing_partial_bytes, cut,
            "cut at {cut}: a torn tail"
        );
    }
}

/// **The rule.**
#[test]
fn the_chain_must_reach_its_witness_match_it_and_be_at_most_one_ahead() {
    // Nothing, and nothing: whole.
    assert!(check(&[], &[]).is_ok());
    // Level, and one ahead (a kill between the two appends): accepted.
    let three = chain(3);
    let witness = witness_for(&three);
    assert!(check(&three, &witness).is_ok());
    assert!(check(&three, &witness[..2]).is_ok(), "one ahead");
    assert!(
        check(&three[..1], &[]).is_ok(),
        "one record, no witness yet: one ahead"
    );
    // Two ahead, and a lost witness over a longer chain: broken.
    let message = check(&three, &witness[..1]).unwrap_err();
    assert!(message.contains("more than one record ahead"), "{message}");
    assert!(check(&three, &[]).is_err());
    // The chain file lost, or cut: shorter than the witness.
    let message = check(&[], &witness).unwrap_err();
    assert!(message.contains("lost or cut"), "{message}");
    let message = check(&three[..2], &witness).unwrap_err();
    assert!(message.contains("lost or cut"), "{message}");
    // A record that is not the one recorded.
    let mut other = three.clone();
    other[1].hash = [0xee; 32];
    let message = check(&other, &witness).unwrap_err();
    assert!(
        message.contains("is not the one its witness recorded"),
        "{message}"
    );
    // A witness out of order.
    let mut skipped = witness.clone();
    skipped.remove(1);
    let message = check(&three, &skipped).unwrap_err();
    assert!(
        message.contains("one record per chain record, in order"),
        "{message}"
    );
}

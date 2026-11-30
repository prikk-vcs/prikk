//! Part 1 of Series 2: the record encoding, its hashes and the container's frames.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use prikk_crypto::Ed25519KeyPair;
use prikk_object::ObjectId;

use super::container::{TransitionFrameStatus, decode_chain_records, encode_frame};
use super::{
    MAX_REASON_BYTES, PointRef, Signing, Statement, TransitionAction, TransitionRecord, TrustPoint,
    check_reason, decode_record_body, encode_record_body, record_hash, root_epoch_hash,
    signature_preimage, signature_preimage_of,
};

fn id(byte: u8) -> ObjectId {
    ObjectId::from_bytes([byte; 32])
}

fn point() -> TrustPoint {
    TrustPoint {
        refs: vec![
            PointRef {
                ref_name: "heads/main".to_string(),
                tip_block: id(0x11),
                tip_ref_state: Some(id(0x12)),
            },
            PointRef {
                ref_name: "tags/v1".to_string(),
                tip_block: id(0x21),
                tip_ref_state: None,
            },
        ],
    }
}

fn actions() -> Vec<TransitionAction> {
    vec![
        TransitionAction::Add {
            key_id: "maintainer".to_string(),
            public_key: [0xA1; 32],
        },
        TransitionAction::Remove {
            key_id: "old".to_string(),
        },
        TransitionAction::Retire {
            key_id: "lost".to_string(),
            point: point(),
            reason: None,
        },
        TransitionAction::Rotate {
            from: "k1".to_string(),
            to: "k2".to_string(),
            public_key: [0xB2; 32],
            point: point(),
        },
        // Last, so the positions above stay: a retirement that says why (non-ASCII too).
        TransitionAction::Retire {
            key_id: "lost".to_string(),
            point: point(),
            reason: Some("laptop lost, 盗難 reported".to_string()),
        },
    ]
}

fn unsigned(seq: u64, previous: [u8; 32], action: TransitionAction) -> TransitionRecord {
    TransitionRecord {
        seq,
        previous_record_hash: previous,
        action,
        signing: None,
    }
}

fn signed(action: TransitionAction) -> (TransitionRecord, Ed25519KeyPair) {
    let keypair = Ed25519KeyPair::from_seed(&[5_u8; 32]);
    let previous = [0x33; 32];
    let statement = Statement {
        trust_tip: previous,
        in_history: id(0x44),
    };
    let preimage = signature_preimage_of(&previous, &action, "signer", &statement).unwrap();
    let signature = keypair.sign(&preimage);
    (
        TransitionRecord {
            seq: 7,
            previous_record_hash: previous,
            action,
            signing: Some(Signing {
                signed_by: "signer".to_string(),
                statement,
                signature,
            }),
        },
        keypair,
    )
}

/// Every action, unsigned and signed, round-trips through the body and through a frame.
#[test]
fn every_action_round_trips_unsigned_and_signed() {
    for action in actions() {
        let record = unsigned(3, [9; 32], action.clone());
        let body = encode_record_body(&record).unwrap();
        assert_eq!(decode_record_body(&body).unwrap(), record, "{action:?}");
        let (record, _) = signed(action.clone());
        let body = encode_record_body(&record).unwrap();
        assert_eq!(decode_record_body(&body).unwrap(), record, "{action:?}");
        let replay = decode_chain_records(&encode_frame(&record).unwrap()).unwrap();
        assert_eq!(replay.transitions.len(), 1);
        assert_eq!(replay.transitions[0].record, record);
        assert_eq!(replay.transitions[0].hash, record_hash(&record).unwrap());
        assert_eq!(replay.trailing_partial_bytes, 0);
    }
}

/// Decoding is strict: an unknown action, a flag that is neither 0 nor 1, a half-signed record, a short field and trailing bytes are each an error, never skipped.
#[test]
fn decoding_is_strict() {
    let record = unsigned(1, [0; 32], actions().remove(0));
    let good = encode_record_body(&record).unwrap();
    // Unknown action tag (the byte after seq and the previous hash).
    let mut bad = good.clone();
    bad[8 + 32] = 9;
    assert!(decode_record_body(&bad).is_err(), "an unknown action");
    // The signed flag is the last byte of an unsigned body.
    let mut bad = good.clone();
    *bad.last_mut().unwrap() = 2;
    assert!(decode_record_body(&bad).is_err(), "a flag of 2");
    // A flag of 1 with nothing after it: a half-signed record.
    let mut bad = good.clone();
    *bad.last_mut().unwrap() = 1;
    assert!(
        decode_record_body(&bad).is_err(),
        "signed, with no signing fields"
    );
    // Trailing bytes.
    let mut bad = good.clone();
    bad.push(0);
    assert!(decode_record_body(&bad).is_err(), "a trailing byte");
    // Every proper prefix is an error (no field is optional by running out of bytes).
    for len in 0..good.len() {
        assert!(
            decode_record_body(&good[..len]).is_err(),
            "a prefix of {len}"
        );
    }
    // A ref-state flag that is neither 0 nor 1.
    let with_point = unsigned(1, [0; 32], actions().remove(2));
    let mut body = encode_record_body(&with_point).unwrap();
    // The first point entry's flag: seq(8) prev(32) tag(1) id(2+4) count(4) name(2+10) block(32), then the flag.
    let flag_at = 8 + 32 + 1 + 2 + 4 + 4 + 2 + 10 + 32;
    assert_eq!(
        body[flag_at], 1,
        "the offset names the first ref-state flag"
    );
    body[flag_at] = 2;
    assert!(decode_record_body(&body).is_err(), "a ref-state flag of 2");
}

/// **Every field the signer knows is covered by the signature**: changing any one of them changes the preimage. `seq` is not one of them, and a record whose `seq`
/// is not its position does not link (`derive`'s tests).
#[test]
fn every_signed_field_is_in_the_preimage() {
    let (record, keypair) = signed(actions().remove(3));
    let base = signature_preimage(&record).unwrap().unwrap();
    assert!(
        prikk_crypto::verify_ed25519(
            &keypair.public_key_bytes(),
            &base,
            &record.signing.as_ref().unwrap().signature
        )
        .is_ok()
    );
    let mut variants: Vec<(&str, TransitionRecord)> = Vec::new();
    let mut r = record.clone();
    r.previous_record_hash[0] ^= 1;
    variants.push(("previous_record_hash", r));
    let mut r = record.clone();
    r.action = TransitionAction::Rotate {
        from: "k1".to_string(),
        to: "k3".to_string(),
        public_key: [0xB2; 32],
        point: point(),
    };
    variants.push(("action: to", r));
    let mut r = record.clone();
    r.action = TransitionAction::Rotate {
        from: "k1".to_string(),
        to: "k2".to_string(),
        public_key: [0xB3; 32],
        point: point(),
    };
    variants.push(("action: public key", r));
    let mut r = record.clone();
    if let TransitionAction::Rotate { point, .. } = &mut r.action {
        point.refs[1].tip_ref_state = Some(id(0x22));
    }
    variants.push(("action: point", r));
    let mut r = record.clone();
    r.signing.as_mut().unwrap().signed_by = "other".to_string();
    variants.push(("signed_by", r));
    let mut r = record.clone();
    r.signing.as_mut().unwrap().statement.trust_tip[0] ^= 1;
    variants.push(("statement.trust_tip", r));
    let mut r = record.clone();
    r.signing.as_mut().unwrap().statement.in_history = id(0x45);
    variants.push(("statement.in_history", r));
    // 0.61.0 Series 3 part 0: a retirement's reason is inside the action's bytes, so it is under the signature too.
    let (retire, retire_key) = signed(actions().remove(4));
    let retire_base = signature_preimage(&retire).unwrap().unwrap();
    let mut other_reason = retire.clone();
    if let TransitionAction::Retire { reason, .. } = &mut other_reason.action {
        *reason = Some("stolen".to_string());
    }
    let mut no_reason = retire.clone();
    if let TransitionAction::Retire { reason, .. } = &mut no_reason.action {
        *reason = None;
    }
    for (what, changed) in [("another reason", other_reason), ("no reason", no_reason)] {
        let other = signature_preimage(&changed).unwrap().unwrap();
        assert_ne!(other, retire_base, "{what}: the reason is not covered");
        assert!(
            prikk_crypto::verify_ed25519(
                &retire_key.public_key_bytes(),
                &other,
                &retire.signing.as_ref().unwrap().signature
            )
            .is_err(),
            "{what}: the old signature still verifies"
        );
    }
    for (field, changed) in variants {
        let other = signature_preimage(&changed).unwrap().unwrap();
        assert_ne!(other, base, "{field} is not covered by the signature");
        assert!(
            prikk_crypto::verify_ed25519(
                &keypair.public_key_bytes(),
                &other,
                &record.signing.as_ref().unwrap().signature
            )
            .is_err(),
            "{field}: the old signature still verifies"
        );
    }
    // `seq` is deliberately outside the preimage; the signature itself is outside it too.
    let mut r = record.clone();
    r.seq = 99;
    assert_eq!(signature_preimage(&r).unwrap().unwrap(), base);
    // An unsigned record has no preimage.
    assert_eq!(
        signature_preimage(&unsigned(1, [0; 32], actions().remove(0))).unwrap(),
        None
    );
}

/// A record with a changed byte does not decode, or decodes to something else whose hash differs (so the next record does not link).
#[test]
fn a_changed_byte_does_not_decode_or_changes_the_hash() {
    let (record, _) = signed(actions().remove(3));
    let body = encode_record_body(&record).unwrap();
    let original = super::record_hash_of_body(&body);
    for at in 0..body.len() {
        let mut bad = body.clone();
        bad[at] ^= 0x01;
        match decode_record_body(&bad) {
            Err(_) => {}
            Ok(other) => {
                assert_ne!(other, record, "byte {at}");
                assert_ne!(super::record_hash_of_body(&bad), original, "byte {at}");
            }
        }
    }
    // And in a frame: the checksum refuses it.
    let frame = encode_frame(&record).unwrap();
    for at in 0..frame.len() {
        let mut bad = frame.clone();
        bad[at] ^= 0x01;
        let replay = decode_chain_records(&bad).unwrap();
        assert!(
            replay.transitions.is_empty(),
            "byte {at}: a frame with a changed byte decoded"
        );
    }
}

/// Frames: two records read in order; a torn tail is a trailing partial and the records before it stand; a damaged frame before a sound one is a failure that does
/// not hide the sound one.
#[test]
fn the_container_reads_records_a_torn_tail_and_damage() {
    let a = unsigned(1, [1; 32], actions().remove(0));
    let b = unsigned(2, record_hash(&a).unwrap(), actions().remove(1));
    let (fa, fb) = (encode_frame(&a).unwrap(), encode_frame(&b).unwrap());
    let both = [fa.clone(), fb.clone()].concat();
    let replay = decode_chain_records(&both).unwrap();
    assert_eq!(replay.transitions.len(), 2);
    assert!(!replay.has_item_failure());
    // A torn tail: every proper prefix of the second frame.
    for cut in 1..fb.len() {
        let torn = [fa.clone(), fb[..cut].to_vec()].concat();
        let replay = decode_chain_records(&torn).unwrap();
        assert_eq!(replay.transitions.len(), 1, "cut {cut}");
        assert_eq!(replay.trailing_partial_bytes, cut, "cut {cut}");
        assert_eq!(replay.tail_offset, fa.len(), "cut {cut}");
        assert!(!replay.has_item_failure(), "cut {cut}");
    }
    // Damage inside the chain: a changed byte in the first frame's body, with a sound frame after it.
    let mut damaged = both.clone();
    damaged[fa.len() - 3] ^= 0xFF;
    let replay = decode_chain_records(&damaged).unwrap();
    assert!(replay.has_item_failure());
    assert_eq!(
        replay.transitions.len(),
        1,
        "the sound frame after the damage is still read"
    );
    assert!(matches!(
        replay.record_outcomes[0].status,
        TransitionFrameStatus::Failed { .. }
    ));
    // A header that claims a body no record can hold is damage, not a tail.
    let mut huge = fa.clone();
    huge[10..18].copy_from_slice(&u64::MAX.to_be_bytes());
    let replay = decode_chain_records(&huge).unwrap();
    assert!(replay.has_item_failure());
}

/// **The known answer.** A fixed chain gives a fixed trust tip. The expected values were computed by an independent implementation of this page's rules (Python's
/// `hashlib`, in `known_answer.py` beside this file), never by this crate.
#[test]
fn a_fixed_chain_gives_a_fixed_trust_tip() {
    let epoch = root_epoch_hash(&[
        ("maintainer".to_string(), [0xA1; 32]),
        ("second".to_string(), [0xA2; 32]),
    ])
    .unwrap();
    let first = unsigned(
        1,
        epoch,
        TransitionAction::Add {
            key_id: "third".to_string(),
            public_key: [0xA3; 32],
        },
    );
    let first_hash = record_hash(&first).unwrap();
    let second = unsigned(
        2,
        first_hash,
        TransitionAction::Remove {
            key_id: "second".to_string(),
        },
    );
    let second_hash = record_hash(&second).unwrap();
    let hex = prikk_hash::to_hex;
    assert_eq!(hex(&epoch), KNOWN_EPOCH, "the root epoch hash");
    assert_eq!(hex(&first_hash), KNOWN_FIRST, "the first record's hash");
    assert_eq!(
        hex(&second_hash),
        KNOWN_SECOND,
        "the trust tip after two records"
    );
    // The bytes of the first record's body, in full.
    assert_eq!(
        hex(&encode_record_body(&first).unwrap()),
        KNOWN_FIRST_BODY,
        "the first record's body"
    );
}

const KNOWN_EPOCH: &str = "a82b885543c33f37b7717b3012ca73a3cecc67f8dc89d5db9d0712e13657670d";
const KNOWN_FIRST: &str = "df0a3f0515d4ffa7fae09efe3c22e02bd3154b505979ec541e61dabf60c50063";
const KNOWN_SECOND: &str = "36f24258c3d95bb516995c85bd37395d59c5b384c1b4e780b185054251c90793";
const KNOWN_FIRST_BODY: &str = "0000000000000001a82b885543c33f37b7717b3012ca73a3cecc67f8dc89d5db9d0712e13657670d0100057468697264a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a300";

/// 0.61.0 Series 3 part 0: **a retirement's reason.** It round-trips with and without text; the writer refuses an empty one, one past the bound, one with a control
/// character; the decoder calls the same things damage (never a record that reads); and a flag that is not `0` or `1` is damage.
#[test]
fn a_retirements_reason_is_bounded_clean_and_strict() {
    let retire = |reason: Option<&str>| {
        unsigned(
            1,
            [0; 32],
            TransitionAction::Retire {
                key_id: "lost".to_string(),
                point: point(),
                reason: reason.map(str::to_string),
            },
        )
    };
    // Round trip, with and without; the bytes differ.
    let (none, some) = (retire(None), retire(Some("lost")));
    for record in [&none, &some] {
        let body = encode_record_body(record).unwrap();
        assert_eq!(&decode_record_body(&body).unwrap(), record);
    }
    assert_ne!(
        encode_record_body(&none).unwrap(),
        encode_record_body(&some).unwrap()
    );
    // Exactly the bound is accepted; one byte more is refused by the writer.
    let longest = "x".repeat(MAX_REASON_BYTES);
    assert!(encode_record_body(&retire(Some(&longest))).is_ok());
    let too_long = "x".repeat(MAX_REASON_BYTES + 1);
    assert!(encode_record_body(&retire(Some(&too_long))).is_err());
    // The writer refuses an empty reason and every control character, a tab, a newline, an escape, NUL and U+0085 included.
    assert!(encode_record_body(&retire(Some(""))).is_err());
    for bad in ["a\nb", "a\tb", "\u{1b}[31m", "a\0b", "a\u{85}b", "a\u{7f}b"] {
        assert!(check_reason(bad).is_err(), "{bad:?}");
        assert!(encode_record_body(&retire(Some(bad))).is_err(), "{bad:?}");
    }
    // The decoder: the same three are damage. Build the bytes of a good one, then change them (the reason is the last field before the signed flag).
    let good = encode_record_body(&retire(Some("lost"))).unwrap();
    let flag_at = good.len() - 1 - 4 - 2 - 1;
    assert_eq!(good[flag_at], 1, "the offset names the reason flag");
    let mut bad = good.clone();
    bad[flag_at] = 2;
    assert!(decode_record_body(&bad).is_err(), "a reason flag of 2");
    let mut bad = good.clone();
    bad[flag_at + 3] = b'\n';
    assert!(decode_record_body(&bad).is_err(), "a newline in the reason");
    let mut bad = good.clone();
    bad[flag_at + 3] = 0xFF;
    assert!(
        decode_record_body(&bad).is_err(),
        "a reason that is not UTF-8"
    );
    // An empty reason behind a flag of 1 is damage, so there is one way to say "none".
    let mut bad = good[..flag_at].to_vec();
    bad.extend_from_slice(&[1, 0, 0, 0]);
    assert!(decode_record_body(&bad).is_err(), "an empty reason");
    // A reason that claims more bytes than the bound.
    let mut bad = good[..flag_at].to_vec();
    bad.push(1);
    bad.extend_from_slice(&u16::try_from(MAX_REASON_BYTES + 1).unwrap().to_be_bytes());
    bad.extend(std::iter::repeat_n(b'x', MAX_REASON_BYTES + 1));
    bad.push(0);
    assert!(decode_record_body(&bad).is_err(), "a reason past the bound");
}

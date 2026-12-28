//! The log of work taken back: its frame, its fold, and what a changed or cut frame is (0.72.0).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::collections::BTreeSet;

use super::{Kind, LogSpec, decode_body, encode_record, fold};
use crate::trust_chain::framed::decode_frames;
use prikk_object::ObjectId;

fn id(byte: u8) -> ObjectId {
    ObjectId::from_bytes([byte; 32])
}

fn set(bytes: &[u8]) -> BTreeSet<ObjectId> {
    bytes.iter().map(|byte| id(*byte)).collect()
}

/// A record is one frame and reads back whole, in order.
#[test]
fn a_record_round_trips_with_its_claims_in_order() {
    let frame = encode_record(Kind::Unaccepted, &set(&[9, 3, 5])).unwrap();
    let replay = decode_frames::<LogSpec>(&frame).unwrap();
    assert_eq!(replay.trailing_partial_bytes, 0);
    assert_eq!(replay.items.len(), 1);
    assert_eq!(replay.items[0].kind, Kind::Unaccepted);
    assert_eq!(replay.items[0].claims, vec![id(3), id(5), id(9)]);
}

/// **The last record about a claim decides**: taken back, brought back, taken back again; and a claim only ever brought back is not taken back.
#[test]
fn the_last_record_about_a_claim_decides() {
    let mut bytes = Vec::new();
    bytes.extend(encode_record(Kind::Unaccepted, &set(&[1, 2, 3])).unwrap());
    bytes.extend(encode_record(Kind::Accepted, &set(&[2, 9])).unwrap());
    let state = fold(&decode_frames::<LogSpec>(&bytes).unwrap());
    assert_eq!(state.taken_back, set(&[1, 3]));
    bytes.extend(encode_record(Kind::Unaccepted, &set(&[2])).unwrap());
    let state = fold(&decode_frames::<LogSpec>(&bytes).unwrap());
    assert_eq!(state.taken_back, set(&[1, 2, 3]));
    assert_eq!(state.records, 3);
}

/// **A changed frame is never a record that reads differently, and a cut frame is a tail**: every byte changed gives damage or a tail and never another set; every prefix is a tail
/// (a stopped append), never damage.
#[test]
fn a_changed_or_cut_frame_never_reads_as_another_record() {
    let frame = encode_record(Kind::Unaccepted, &set(&[4, 8])).unwrap();
    for index in 0..frame.len() {
        let mut changed = frame.clone();
        changed[index] ^= 0x01;
        let replay = decode_frames::<LogSpec>(&changed).unwrap();
        let reads_as_the_record = replay.items.len() == 1 && replay.first_failure().is_none();
        assert!(
            !reads_as_the_record,
            "byte {index} changed and the frame still read as a record"
        );
    }
    for cut in 1..frame.len() {
        let replay = decode_frames::<LogSpec>(&frame[..cut]).unwrap();
        assert!(
            replay.items.is_empty(),
            "a prefix of {cut} bytes is no record"
        );
        assert!(
            replay.first_failure().is_none() && replay.trailing_partial_bytes == cut,
            "a prefix of {cut} bytes is a tail, not damage"
        );
    }
}

/// **Strict body:** no claims, a repeat, a descending order, a kind this prikk does not know and a trailing byte are each refused.
#[test]
fn a_body_that_is_not_canonical_is_refused() {
    let one = [1_u8; 32];
    let two = [2_u8; 32];
    let mut body = vec![1_u8, 0, 0, 0, 2];
    body.extend_from_slice(&one);
    body.extend_from_slice(&two);
    assert!(decode_body(&body).is_ok());
    let mut descending = vec![1_u8, 0, 0, 0, 2];
    descending.extend_from_slice(&two);
    descending.extend_from_slice(&one);
    assert!(decode_body(&descending).is_err());
    let mut repeated = vec![1_u8, 0, 0, 0, 2];
    repeated.extend_from_slice(&one);
    repeated.extend_from_slice(&one);
    assert!(decode_body(&repeated).is_err());
    assert!(decode_body(&[1, 0, 0, 0, 0]).is_err(), "no claims");
    let mut other_kind = body.clone();
    other_kind[0] = 3;
    assert!(decode_body(&other_kind).is_err());
    let mut trailing = body;
    trailing.push(0);
    assert!(decode_body(&trailing).is_err());
}

/// A record with no claim is not written.
#[test]
fn an_empty_record_is_refused_before_it_is_written() {
    assert!(encode_record(Kind::Accepted, &BTreeSet::new()).is_err());
}

/// **The whole new log of `doctor --unaccept-all` is several records when it must be**, each ascending, every claim in one, and it reads back as every claim taken back. Fails if a
/// claim is lost at a record's edge, or a record is out of order.
#[test]
fn the_whole_new_log_is_several_records_over_the_limit() {
    let claims = set(&[9, 1, 5, 3, 7]);
    let bytes = super::with_write_limit(2, || super::whole_new_log(&claims).unwrap());
    let replay = decode_frames::<LogSpec>(&bytes).unwrap();
    assert_eq!(replay.trailing_partial_bytes, 0);
    assert!(replay.first_failure().is_none());
    let sizes: Vec<usize> = replay
        .items
        .iter()
        .map(|record| record.claims.len())
        .collect();
    assert_eq!(sizes, vec![2, 2, 1]);
    assert_eq!(fold(&replay).taken_back, claims);
    // one record at the real limit
    let one = super::whole_new_log(&claims).unwrap();
    assert_eq!(decode_frames::<LogSpec>(&one).unwrap().items.len(), 1);
}

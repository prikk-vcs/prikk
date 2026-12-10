//! The cache's own rules: what is a hit, what is a miss and why, and that damage never grants anything.

#![allow(clippy::indexing_slicing, clippy::expect_used, clippy::unwrap_used)]

use prikk_object::ObjectId;

use super::{Kept, Miss, RECORD_LEN, cache_path, damage, header, keep, record};
use crate::foundation::layout::RepositoryLayout;
use crate::test_gates::test_support::unique_temp_dir;

const TIP: [u8; 32] = [7; 32];
const OTHER_TIP: [u8; 32] = [8; 32];

fn layout(name: &str) -> RepositoryLayout {
    RepositoryLayout::init(unique_temp_dir(name)).unwrap()
}

fn id(n: u32) -> ObjectId {
    let mut bytes = [0_u8; 32];
    bytes[..4].copy_from_slice(&n.to_be_bytes());
    ObjectId::from_bytes(bytes)
}

fn holds(layout: &RepositoryLayout, tip: &[u8; 32], n: u32) -> bool {
    Kept::open(layout, tip).holds(layout, id(n))
}

fn file(layout: &RepositoryLayout) -> Vec<u8> {
    std::fs::read(cache_path(layout)).unwrap()
}

fn replace(layout: &RepositoryLayout, bytes: &[u8]) {
    std::fs::write(cache_path(layout), bytes).unwrap();
}

#[test]
fn kept_ids_are_found_among_the_newest_and_further_back() {
    let layout = layout("history-cache-lookup");
    assert_eq!(Kept::open(&layout, &TIP).miss, Some(Miss::Absent));
    keep(&layout, &TIP, &(0..300).map(id).collect::<Vec<_>>());
    keep(&layout, &TIP, &[id(1000)]);
    let mut kept = Kept::open(&layout, &TIP);
    assert_eq!(kept.miss, None);
    assert!(kept.holds(&layout, id(1000)), "the newest record");
    assert!(kept.all.is_none(), "found without reading the whole file");
    assert!(kept.holds(&layout, id(0)), "the oldest record");
    assert!(!kept.holds(&layout, id(999)));
    assert!(!damage(&layout).unwrap());
}

#[test]
fn another_trust_tip_or_version_is_a_miss_that_says_which() {
    let layout = layout("history-cache-miss");
    keep(&layout, &TIP, &[id(1)]);
    assert_eq!(
        Kept::open(&layout, &OTHER_TIP).miss,
        Some(Miss::TrustChanged)
    );
    assert!(!holds(&layout, &OTHER_TIP, 1));
    let mut older = header(&TIP, "0.0.1");
    older.extend_from_slice(&record(&header(&TIP, "0.0.1"), id(1).as_bytes()));
    replace(&layout, &older);
    assert_eq!(Kept::open(&layout, &TIP).miss, Some(Miss::Upgraded));
    assert!(!holds(&layout, &TIP, 1));
    assert!(!damage(&layout).unwrap(), "another key is not damage");
    keep(&layout, &TIP, &[id(2)]);
    assert!(holds(&layout, &TIP, 2));
    assert!(
        !holds(&layout, &TIP, 1),
        "a replaced file carries nothing over"
    );
}

#[test]
fn a_record_made_under_another_key_grants_nothing() {
    let layout = layout("history-cache-foreign");
    keep(&layout, &OTHER_TIP, &[id(5)]);
    let foreign = file(&layout)[header(&OTHER_TIP, env!("CARGO_PKG_VERSION")).len()..].to_vec();
    keep(&layout, &TIP, &[id(6)]);
    let mut bytes = file(&layout);
    bytes.extend_from_slice(&foreign);
    replace(&layout, &bytes);
    assert!(holds(&layout, &TIP, 6));
    assert!(!holds(&layout, &TIP, 5));
    assert!(damage(&layout).unwrap());
}

#[test]
fn a_torn_append_loses_only_the_torn_record_and_the_next_keep_makes_the_file_whole() {
    let layout = layout("history-cache-torn");
    keep(&layout, &TIP, &[id(1)]);
    keep(&layout, &TIP, &[id(2)]);
    let whole = file(&layout);
    // Every length a torn append of the second record can leave.
    for cut in 1..RECORD_LEN {
        replace(&layout, &whole[..whole.len() - cut]);
        assert!(holds(&layout, &TIP, 1), "cut {cut}");
        assert!(!holds(&layout, &TIP, 2), "cut {cut}");
        assert!(damage(&layout).unwrap(), "cut {cut}");
        keep(&layout, &TIP, &[id(3)]);
        assert!(
            holds(&layout, &TIP, 1) && holds(&layout, &TIP, 3),
            "cut {cut}"
        );
        assert!(!damage(&layout).unwrap(), "cut {cut}");
    }
}

#[test]
fn a_damaged_header_is_a_miss_never_an_error() {
    let layout = layout("history-cache-header");
    keep(&layout, &TIP, &[id(1)]);
    let whole = file(&layout);
    let header_len = header(&TIP, env!("CARGO_PKG_VERSION")).len();
    for at in 0..header_len {
        let mut bytes = whole.clone();
        bytes[at] ^= 0xff;
        replace(&layout, &bytes);
        assert!(Kept::open(&layout, &TIP).miss.is_some(), "byte {at}");
        assert!(!holds(&layout, &TIP, 1), "byte {at}");
    }
    for cut in [0, 1, header_len / 2, header_len - 1] {
        replace(&layout, &whole[..cut]);
        assert!(!holds(&layout, &TIP, 1), "length {cut}");
    }
    keep(&layout, &TIP, &[id(1)]);
    assert!(holds(&layout, &TIP, 1));
}

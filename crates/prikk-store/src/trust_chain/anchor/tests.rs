//! The chain's anchor, written (0.63.0 Series 2 A2): one record per chain append, after the chain and the witness; the writers' completion of what a kill left behind; and what a
//! writer refuses before it writes.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use prikk_crypto::Ed25519KeyPair;
use prikk_error::PrikkError;

use super::{ANCHOR_MAGIC, replay_anchor, write_anchor_whole};
use crate::foundation::layout::RepositoryLayout;
use crate::test_gates::test_support::unique_temp_dir;
use crate::trust_chain::container::replay_transitions;
use crate::trust_chain::derive::derive_trust_set;
use crate::trust_chain::witness::{WITNESS_MAGIC, replay_witness};
use crate::{add_trusted_maintainer, add_trusted_maintainer_at_setup};

fn hex(seed: u8) -> String {
    prikk_hash::to_hex(&Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
}

/// A format-10 repository whose root epoch is adopted and which holds `records` chain records.
fn with_records(tag: &str, records: u8) -> RepositoryLayout {
    let layout = RepositoryLayout::init(unique_temp_dir(tag)).unwrap();
    assert!(layout.format().has_trust_anchor());
    add_trusted_maintainer_at_setup(&layout, "root", &hex(1)).unwrap();
    for n in 0..records {
        add_trusted_maintainer(&layout, &format!("k{n}"), &hex(10 + n)).unwrap();
    }
    layout
}

fn anchor_path(layout: &RepositoryLayout) -> std::path::PathBuf {
    layout.trust_anchor_container_path()
}

fn witness_path(layout: &RepositoryLayout) -> std::path::PathBuf {
    layout.trust_witness_container_path()
}

/// **At format 10 every chain append leaves the anchor level with the witness**, in the witness's own records and frames of its own magic; `init` made both files empty.
#[test]
fn every_chain_append_writes_the_witness_and_then_the_anchor() {
    let layout = RepositoryLayout::init(unique_temp_dir("anchor-init")).unwrap();
    assert_eq!(std::fs::read(anchor_path(&layout)).unwrap(), b"");
    assert_eq!(std::fs::read(witness_path(&layout)).unwrap(), b"");
    let layout = with_records("anchor-appends", 3);
    let chain = replay_transitions(&layout).unwrap();
    assert_eq!(chain.items.len(), 3);
    let anchor = replay_anchor(&layout).unwrap();
    assert!(anchor.present);
    let witness = replay_witness(&layout).unwrap();
    assert_eq!(anchor.replay.items, witness.items, "one record per length");
    assert_eq!(anchor.replay.items.len(), 3);
    for (index, record) in anchor.replay.items.iter().enumerate() {
        assert_eq!(record.len, u64::try_from(index + 1).unwrap());
        assert_eq!(record.tip, chain.items[index].hash);
    }
    let anchor_bytes = std::fs::read(anchor_path(&layout)).unwrap();
    let witness_bytes = std::fs::read(witness_path(&layout)).unwrap();
    assert!(anchor_bytes.starts_with(ANCHOR_MAGIC));
    assert!(witness_bytes.starts_with(WITNESS_MAGIC));
    assert_eq!(
        anchor_bytes.len(),
        witness_bytes.len(),
        "the same 40-byte bodies"
    );
    assert_ne!(anchor_bytes, witness_bytes, "frames of another magic");
}

/// **Below format 10 the anchor is neither written nor read.**
#[test]
fn format_9_writes_no_anchor() {
    let layout = RepositoryLayout::init_at_format(unique_temp_dir("anchor-format-9"), 9).unwrap();
    add_trusted_maintainer_at_setup(&layout, "root", &hex(1)).unwrap();
    add_trusted_maintainer(&layout, "second", &hex(2)).unwrap();
    assert!(!anchor_path(&layout).exists());
    assert!(!layout.trust_anchor_dir().exists());
    let read = replay_anchor(&layout).unwrap();
    assert!(read.present && read.replay.items.is_empty());
}

/// **A kill after the chain's append, or after the witness's, is completed by the next writer**, witness first and then anchor, and the gap is never two.
#[test]
fn the_next_writer_completes_what_a_kill_left_behind() {
    for (what, cut_witness) in [
        ("after the chain's append", true),
        ("after the witness's append", false),
    ] {
        let layout = with_records("anchor-completes", 2);
        let frame = std::fs::read(anchor_path(&layout)).unwrap().len() / 2;
        let anchor_bytes = std::fs::read(anchor_path(&layout)).unwrap();
        let witness_bytes = std::fs::read(witness_path(&layout)).unwrap();
        // As if the third append had been killed: the chain has the record, and the witness (and the anchor) do not.
        if cut_witness {
            std::fs::write(witness_path(&layout), &witness_bytes[..frame]).unwrap();
        }
        std::fs::write(anchor_path(&layout), &anchor_bytes[..frame]).unwrap();
        // Still derivable: the chain is one ahead of the witness (and of the anchor), as the rule allows.
        assert!(derive_trust_set(&layout).is_ok(), "{what}");
        // The next writer completes both, then appends its own.
        add_trusted_maintainer(&layout, "third", &hex(30)).unwrap();
        let chain = replay_transitions(&layout).unwrap();
        assert_eq!(chain.items.len(), 3, "{what}");
        let anchor = replay_anchor(&layout).unwrap().replay.items;
        let witness = replay_witness(&layout).unwrap().items;
        assert_eq!(anchor, witness, "{what}");
        assert_eq!(anchor.len(), 3, "{what}");
        for (index, record) in anchor.iter().enumerate() {
            assert_eq!(
                record.tip, chain.items[index].hash,
                "{what}: record {index}"
            );
        }
    }
}

/// **A writer refuses, writing nothing,** over an anchor that is absent, one more than a record behind the chain, or one with a torn tail.
#[test]
fn a_writer_refuses_a_missing_cut_or_torn_anchor_before_it_writes() {
    // Absent.
    let layout = with_records("anchor-absent", 2);
    std::fs::remove_file(anchor_path(&layout)).unwrap();
    let before = std::fs::read(layout.trust_transitions_container_path()).unwrap();
    let Err(PrikkError::Integrity(said)) = add_trusted_maintainer(&layout, "x", &hex(40)) else {
        panic!("a writer must refuse an absent anchor");
    };
    assert!(said.contains("the trust chain is damaged"), "{said}");
    assert!(said.contains("anchor"), "{said}");
    assert_eq!(
        std::fs::read(layout.trust_transitions_container_path()).unwrap(),
        before,
        "nothing was written"
    );
    // Cut by two records (a record boundary).
    let layout = with_records("anchor-cut", 3);
    let bytes = std::fs::read(anchor_path(&layout)).unwrap();
    let frame = bytes.len() / 3;
    std::fs::write(anchor_path(&layout), &bytes[..frame]).unwrap();
    let Err(PrikkError::Integrity(said)) = add_trusted_maintainer(&layout, "x", &hex(40)) else {
        panic!("a writer must refuse a cut anchor");
    };
    assert!(said.contains("its anchor only 1"), "{said}");
    // A torn tail.
    let layout = with_records("anchor-torn", 2);
    let bytes = std::fs::read(anchor_path(&layout)).unwrap();
    std::fs::write(anchor_path(&layout), &bytes[..bytes.len() - 5]).unwrap();
    let Err(PrikkError::Integrity(said)) = add_trusted_maintainer(&layout, "x", &hex(40)) else {
        panic!("a writer must refuse a torn anchor");
    };
    assert!(
        said.contains("the trust anchor has an incomplete tail"),
        "{said}"
    );
    assert!(said.contains("doctor --repair-tails"), "{said}");
}

/// **`write_anchor_whole` replaces what is there** (a killed upgrade's file, to which 0.62.0 may have appended chain records the anchor does not hold).
#[test]
fn the_anchor_written_whole_replaces_any_anchor_already_there() {
    let layout = with_records("anchor-whole", 2);
    std::fs::write(anchor_path(&layout), b"left over by something else").unwrap();
    let witness = replay_witness(&layout).unwrap().items;
    write_anchor_whole(&layout, &witness).unwrap();
    let anchor = replay_anchor(&layout).unwrap();
    assert_eq!(anchor.replay.items, witness);
    assert_eq!(anchor.replay.trailing_partial_bytes, 0);
    assert!(anchor.replay.first_failure().is_none());
    let leftovers: Vec<_> = std::fs::read_dir(layout.trust_anchor_dir())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(leftovers, ["trust.container"], "no temporary is left");
}

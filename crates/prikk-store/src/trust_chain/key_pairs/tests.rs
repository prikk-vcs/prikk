//! 0.68.0 Series 1e: the one finder of a key under more than one id. The sets are built in memory by the one derivation, as `trust/rules/tests.rs` builds them, **with a
//! pair in them**: an earlier prikk allowed one, and the derivation reads it as it always did.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use prikk_crypto::Ed25519KeyPair;

use super::{HeldAs, ended_but_signing, still_adopted};
use crate::trust_chain::container::StoredTransition;
use crate::trust_chain::derive::{DerivedTrust, TrustInput, derive_input};
use crate::trust_chain::{
    TransitionAction, TransitionRecord, TrustHash, TrustPoint, encode_record_body,
    record_hash_of_body,
};

fn key(seed: u8) -> [u8; 32] {
    Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes()
}

fn stored(seq: u64, previous: TrustHash, action: TransitionAction) -> StoredTransition {
    let record = TransitionRecord {
        seq,
        previous_record_hash: previous,
        action,
        signing: None,
    };
    let hash = record_hash_of_body(&encode_record_body(&record).unwrap());
    StoredTransition { record, hash }
}

fn add(id: &str, seed: u8) -> TransitionAction {
    TransitionAction::Add {
        key_id: id.to_string(),
        public_key: key(seed),
    }
}

fn retire(id: &str) -> TransitionAction {
    TransitionAction::Retire {
        key_id: id.to_string(),
        point: TrustPoint { refs: Vec::new() },
        reason: None,
    }
}

/// A root epoch that adopts `root` ids (seed per id), then `chain` over it. The first id of `root` is `x` (seed 1).
fn set_with(
    root: &[(&str, u8)],
    chain: impl FnOnce(TrustHash) -> Vec<StoredTransition>,
) -> DerivedTrust {
    let entries: Vec<(String, [u8; 32])> = root
        .iter()
        .map(|(id, seed)| ((*id).to_string(), key(*seed)))
        .collect();
    let snapshot = Some(root.iter().map(|(id, _)| (*id).to_string()).collect());
    let epoch = derive_input(TrustInput::from_parts(
        snapshot.clone(),
        entries.clone(),
        Vec::new(),
    ))
    .unwrap()
    .unwrap()
    .epoch_hash;
    derive_input(TrustInput::from_parts(snapshot, entries, chain(epoch)))
        .unwrap()
        .unwrap()
}

/// Both ids adopted: the key is named under each, **and `doctor`'s finder says nothing**: two adopted ids harm nothing.
#[test]
fn a_key_adopted_twice_is_named_and_harms_nothing() {
    let set = set_with(&[("x", 1), ("other", 2)], |epoch| {
        vec![stored(1, epoch, add("y", 1))]
    });
    let x = still_adopted(&set, "x").expect("x's key is also y");
    assert_eq!(x.ids, vec!["y".to_string()]);
    assert!(x.another_key_remains, "`other` is a different key");
    let y = still_adopted(&set, "y").expect("y's key is also x");
    assert_eq!(y.ids, vec!["x".to_string()]);
    assert_eq!(still_adopted(&set, "other"), None);
    assert_eq!(still_adopted(&set, "nobody"), None);
    assert!(ended_but_signing(&set).is_empty());
}

/// **Retired as `x`, adopted as `y`: the harmful state**, named with how `x` ended. A retired id still answers `still_adopted` (it reads the binding).
#[test]
fn an_id_retired_while_its_key_is_adopted_as_another_is_the_harmful_state() {
    let set = set_with(&[("x", 1), ("other", 2)], |epoch| {
        let one = stored(1, epoch, add("y", 1));
        let two = stored(2, one.hash, retire("x"));
        vec![one, two]
    });
    let found = ended_but_signing(&set);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].ended, "x");
    assert_eq!(found[0].how, HeldAs::Retired { seq: 2 });
    assert_eq!(found[0].adopted_as.ids, vec!["y".to_string()]);
    assert!(found[0].adopted_as.another_key_remains);
    assert_eq!(still_adopted(&set, "x").unwrap().ids, vec!["y".to_string()]);
}

/// **Removed as `y`, adopted as `x`**: by the chain, and (the key container remembers an id from before the chain) with no chain at all.
#[test]
fn an_id_removed_while_its_key_is_adopted_as_another_is_the_harmful_state() {
    let by_the_chain = set_with(&[("x", 1), ("other", 2)], |epoch| {
        let one = stored(1, epoch, add("y", 1));
        let two = stored(
            2,
            one.hash,
            TransitionAction::Remove {
                key_id: "y".to_string(),
            },
        );
        vec![one, two]
    });
    let found = ended_but_signing(&by_the_chain);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        (found[0].ended.as_str(), &found[0].how),
        ("y", &HeldAs::Removed)
    );
    assert_eq!(found[0].adopted_as.ids, vec!["x".to_string()]);

    // No chain: the key container binds `gone` to the key `x` holds, and the snapshot adopts only `x` and `other`.
    let entries = vec![
        ("x".to_string(), key(1)),
        ("other".to_string(), key(2)),
        ("gone".to_string(), key(1)),
    ];
    let no_chain = derive_input(TrustInput::from_parts(
        Some(vec!["x".to_string(), "other".to_string()]),
        entries,
        Vec::new(),
    ))
    .unwrap()
    .unwrap();
    let found = ended_but_signing(&no_chain);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        (found[0].ended.as_str(), &found[0].how),
        ("gone", &HeldAs::Removed)
    );
}

/// **The pair is the only thing adopted**: `another_key_remains` is false, so `retire` of the last id is refused and the way out is a rotation.
#[test]
fn a_pair_that_is_everything_adopted_says_no_other_key_remains() {
    let set = set_with(&[("x", 1)], |epoch| {
        let one = stored(1, epoch, add("y", 1));
        let two = stored(2, one.hash, retire("x"));
        vec![one, two]
    });
    let found = ended_but_signing(&set);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].adopted_as.ids, vec!["y".to_string()]);
    assert!(!found[0].adopted_as.another_key_remains);
}

/// A key under one id, and an id that ended with its key held nowhere else, are nothing to name.
#[test]
fn no_pair_is_nothing_to_name() {
    let set = set_with(&[("x", 1), ("other", 2)], |epoch| {
        let one = stored(1, epoch, add("z", 3));
        let two = stored(2, one.hash, retire("z"));
        vec![one, two]
    });
    assert!(ended_but_signing(&set).is_empty());
    assert_eq!(still_adopted(&set, "x"), None);
    assert_eq!(still_adopted(&set, "z"), None);
}

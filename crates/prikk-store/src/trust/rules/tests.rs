//! 0.61.0 release prep, P0 item 1: the rules of a trust change are one function, and every refusal of it is said by both callers.
//!
//! The class test (`every_refusal_has_a_case_for_each_caller`): each [`ActionRefusal`] variant has an example, and each example, said by the verbs and said by
//! `trust apply`, keeps the id it has when it has one and is `statement-action-invalid` when it has none. The rule tests judge real trust sets built in memory by the one
//! derivation, so the same rule is shown to hold for a repository with a chain and for one with none.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use prikk_crypto::Ed25519KeyPair;
use prikk_error::{PrikkError, RefusalKind};

use super::{ACTION_REFUSAL_NAMES, ActionRefusal, check_action};
use crate::trust_chain::container::StoredTransition;
use crate::trust_chain::derive::{DerivedTrust, TrustInput, derive_input};
use crate::trust_chain::{
    TransitionAction, TransitionRecord, TrustHash, TrustPoint, encode_record_body,
    record_hash_of_body,
};

fn key(seed: u8) -> [u8; 32] {
    Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes()
}

fn no_point() -> TrustPoint {
    TrustPoint { refs: Vec::new() }
}

/// One example of every variant. **The match below has no wildcard**: a variant added to the enum does not compile here until it has an example.
fn examples() -> Vec<ActionRefusal> {
    let example = |name: &str| -> ActionRefusal {
        let id = || "ops".to_string();
        match name {
            "key" => ActionRefusal::Key(PrikkError::InvalidName("x".to_string())),
            "reason" => ActionRefusal::Reason("a retirement's reason is not empty".to_string()),
            "not-adopted" => ActionRefusal::NotAdopted {
                key_id: id(),
                verb: "retire",
                why: "ops is not an adopted key".to_string(),
            },
            "last-key" => ActionRefusal::LastKey {
                key_id: id(),
                verb: "retire",
            },
            "retired" => ActionRefusal::Retired {
                key_id: id(),
                seq: 1,
                rotating: false,
            },
            "bound" => ActionRefusal::Bound {
                key_id: id(),
                currently_adopted: false,
            },
            "already-adopted" => ActionRefusal::AlreadyAdopted { key_id: id() },
            "rotate-to-itself" => ActionRefusal::RotateToItself { id: id() },
            "rotate-to-adopted" => ActionRefusal::RotateToAdopted {
                from: "a".to_string(),
                to: id(),
            },
            other => panic!("no example for {other}"),
        }
    };
    ACTION_REFUSAL_NAMES
        .iter()
        .map(|name| example(name))
        .collect()
}

/// The id a refusal has of its own, as the CLI classifies it: a named kind or an id-bound refusal. `None`: a refusal with no id of its own.
fn own_id(error: &PrikkError) -> Option<String> {
    match error {
        PrikkError::Refusal {
            kind: RefusalKind::Named { id },
            ..
        } => Some((*id).to_string()),
        PrikkError::Refusal {
            kind: RefusalKind::MaintainerKeyIdNotTheKeys,
            ..
        } => Some("maintainer-key-id-not-the-keys".to_string()),
        PrikkError::Refusal {
            kind: RefusalKind::MaintainerPublicKeyUnusable,
            ..
        } => Some("maintainer-public-key-unusable".to_string()),
        PrikkError::MaintainerKeyIdBound {
            currently_adopted, ..
        } => Some(
            if *currently_adopted {
                "maintainer-key-id-adopted-with-different-key"
            } else {
                "maintainer-key-id-bound-to-removed-key"
            }
            .to_string(),
        ),
        _ => None,
    }
}

/// **The class test.** Every variant has an example; and what the verbs raise and what `trust apply` raises for it agree on the id: the verbs' own when they have one
/// (the statement passes it through), and `statement-action-invalid` when they have none.
#[test]
fn every_refusal_has_a_case_for_each_caller() {
    let examples = examples();
    let mut names: Vec<&str> = examples.iter().map(ActionRefusal::name).collect();
    names.sort_unstable();
    let mut listed = ACTION_REFUSAL_NAMES.to_vec();
    listed.sort_unstable();
    assert_eq!(names, listed, "one example per variant, each listed once");
    // A `Key` refusal carries the error its check raised, and both callers pass it through with the id it has: one that has an id of its own, and one that has none.
    let mut cases = examples;
    cases.push(ActionRefusal::Key(PrikkError::Refusal {
        kind: RefusalKind::MaintainerKeyIdNotTheKeys,
        message: "not the key's own".to_string(),
    }));
    for refusal in cases {
        let name = refusal.name();
        let said_by_a_verb = refusal.clone().into_verb_error();
        let said_by_apply = refusal.clone().into_statement_error();
        let expected = match refusal {
            ActionRefusal::Key(_) => own_id(&said_by_a_verb),
            _ => Some(
                own_id(&said_by_a_verb).unwrap_or_else(|| "statement-action-invalid".to_string()),
            ),
        };
        assert_eq!(
            own_id(&said_by_apply),
            expected,
            "{name}: the verb says {said_by_a_verb}, apply says {said_by_apply}"
        );
    }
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

/// A trust set built in memory by the one derivation: a root epoch of `a` and `b`, a key container that also binds `gone` (a removed id of a repository that was never
/// upgraded: no chain), and `chain` over it.
fn set_with(chain: impl FnOnce(TrustHash) -> Vec<StoredTransition>) -> DerivedTrust {
    let entries = vec![
        ("a".to_string(), key(1)),
        ("b".to_string(), key(2)),
        ("gone".to_string(), key(3)),
    ];
    let snapshot = Some(vec!["a".to_string(), "b".to_string()]);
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

fn add(id: &str, seed: u8) -> TransitionAction {
    TransitionAction::Add {
        key_id: id.to_string(),
        public_key: key(seed),
    }
}

fn refused(derived: &DerivedTrust, action: &TransitionAction) -> &'static str {
    match check_action(derived, action) {
        Ok(()) => "ok",
        Err(refusal) => refusal.name(),
    }
}

/// **A removed id stays bound, with a chain or without one**: the same rule for an id the chain removed and for one the key container remembers from before the
/// chain began. (Before 0.61.0's release prep, a repository with no chain asked the key container in `add` and nowhere else, and `rotate` and `trust apply` could
/// hand a removed id to a different key.)
#[test]
fn a_removed_id_stays_bound_with_a_chain_or_without_one() {
    let no_chain = set_with(|_| Vec::new());
    let removed_by_the_chain = set_with(|epoch| {
        let one = stored(1, epoch, add("late", 4));
        let two = stored(
            2,
            one.hash,
            TransitionAction::Remove {
                key_id: "late".to_string(),
            },
        );
        vec![one, two]
    });
    for (derived, id, seed) in [(&no_chain, "gone", 9), (&removed_by_the_chain, "late", 9)] {
        // A different key under the id: refused, by `add` and by `rotate` alike.
        assert_eq!(refused(derived, &add(id, seed)), "bound");
        let rotate = TransitionAction::Rotate {
            from: "a".to_string(),
            to: id.to_string(),
            public_key: key(seed),
            point: no_point(),
        };
        assert_eq!(refused(derived, &rotate), "bound");
    }
    // Its own key again: adopted (re-adding works).
    assert_eq!(refused(&no_chain, &add("gone", 3)), "ok");
    assert_eq!(refused(&removed_by_the_chain, &add("late", 4)), "ok");
}

/// Each rule, once, on a set that has a chain.
#[test]
fn each_rule_refuses_what_it_names() {
    let set = set_with(|epoch| {
        let one = stored(1, epoch, add("c", 5));
        let two = stored(
            2,
            one.hash,
            TransitionAction::Retire {
                key_id: "c".to_string(),
                point: no_point(),
                reason: None,
            },
        );
        vec![one, two]
    });
    let retire = |id: &str, reason: Option<&str>| TransitionAction::Retire {
        key_id: id.to_string(),
        point: no_point(),
        reason: reason.map(str::to_string),
    };
    let rotate = |from: &str, to: &str, seed: u8| TransitionAction::Rotate {
        from: from.to_string(),
        to: to.to_string(),
        public_key: key(seed),
        point: no_point(),
    };
    let remove = |id: &str| TransitionAction::Remove {
        key_id: id.to_string(),
    };
    assert_eq!(refused(&set, &add("new", 7)), "ok");
    assert_eq!(refused(&set, &add("a", 1)), "already-adopted");
    assert_eq!(refused(&set, &add("a", 7)), "bound");
    assert_eq!(refused(&set, &add("c", 5)), "retired");
    assert_eq!(refused(&set, &add("A", 7)), "key", "case collision");
    assert_eq!(refused(&set, &add("ed25519-0123456789abcdef", 7)), "key");
    assert_eq!(refused(&set, &remove("a")), "ok");
    assert_eq!(refused(&set, &remove("nobody")), "not-adopted");
    assert_eq!(refused(&set, &retire("b", Some("moved on"))), "ok");
    assert_eq!(refused(&set, &retire("b", Some(""))), "reason");
    assert_eq!(refused(&set, &retire("c", None)), "not-adopted");
    assert_eq!(refused(&set, &rotate("a", "d", 8)), "ok");
    assert_eq!(refused(&set, &rotate("a", "a", 1)), "rotate-to-itself");
    assert_eq!(refused(&set, &rotate("a", "b", 2)), "rotate-to-adopted");
    assert_eq!(refused(&set, &rotate("a", "c", 5)), "retired");
    assert_eq!(refused(&set, &rotate("nobody", "d", 8)), "not-adopted");
    // The last key cannot leave, by `remove` or by `retire`; `rotate` hands its place over.
    let alone = set_with(|epoch| {
        vec![stored(
            1,
            epoch,
            TransitionAction::Remove {
                key_id: "a".to_string(),
            },
        )]
    });
    assert_eq!(refused(&alone, &remove("b")), "last-key");
    assert_eq!(refused(&alone, &retire("b", None)), "last-key");
    assert_eq!(refused(&alone, &rotate("b", "d", 8)), "ok");
}

/// A key container that cannot be read whole cannot say an id is unbound: adopting an id it does not list refuses, as `add` always did.
#[test]
fn a_damaged_key_container_cannot_say_an_id_is_unbound() {
    let mut set = set_with(|_| Vec::new());
    assert_eq!(refused(&set, &add("new", 7)), "ok");
    set.key_container_damaged = true;
    assert_eq!(refused(&set, &add("new", 7)), "key");
    assert_eq!(
        refused(&set, &add("gone", 3)),
        "ok",
        "an id it does list is judged as listed"
    );
}

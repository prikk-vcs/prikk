//! Part 2 of Series 2: the one derivation function, the chain's judging, and the class test that every reader goes through it.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use prikk_crypto::Ed25519KeyPair;
use prikk_object::ObjectId;

use super::{ChainDefectKind, TrustInput, derive_detailed, derive_input, derive_trust_set};
use crate::foundation::layout::RepositoryLayout;
use crate::test_gates::test_support::unique_temp_dir;
use crate::trust_chain::container::{append_record, replay_transitions};
use crate::trust_chain::{
    Signing, Statement, TransitionAction, TransitionRecord, TrustHash, record_hash,
    root_epoch_hash, signature_preimage_of,
};
use crate::trust_index::{TrustKeyEntry, append_trust_key_entry, append_trust_policy_snapshot};

fn pair(seed: u8) -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed(&[seed; 32])
}

fn public(seed: u8) -> [u8; 32] {
    pair(seed).public_key_bytes()
}

/// A repository whose root epoch holds `epoch` (id, seed), in that order, written the way 0.60.0 wrote it.
fn repository(tag: &str, epoch: &[(&str, u8)]) -> RepositoryLayout {
    let layout = RepositoryLayout::init(unique_temp_dir(tag)).unwrap();
    for (id, seed) in epoch {
        append_trust_key_entry(
            &layout,
            &TrustKeyEntry {
                key_id: (*id).to_string(),
                public_key: public(*seed),
            },
        )
        .unwrap();
    }
    if !epoch.is_empty() {
        let ids: Vec<String> = epoch.iter().map(|(id, _)| (*id).to_string()).collect();
        append_trust_policy_snapshot(&layout, &ids).unwrap();
    }
    layout
}

fn add(id: &str, seed: u8) -> TransitionAction {
    TransitionAction::Add {
        key_id: id.to_string(),
        public_key: public(seed),
    }
}

fn remove(id: &str) -> TransitionAction {
    TransitionAction::Remove {
        key_id: id.to_string(),
    }
}

/// The tip the next record must name, and its seq, as the chain stands.
fn next(layout: &RepositoryLayout) -> (u64, TrustHash) {
    let derived = derive_trust_set(layout).unwrap();
    (
        u64::try_from(derived.chain.len()).unwrap() + 1,
        derived.trust_tip,
    )
}

fn append_unsigned(layout: &RepositoryLayout, action: TransitionAction) {
    let (seq, previous) = next(layout);
    append_record(
        layout,
        &TransitionRecord {
            seq,
            previous_record_hash: previous,
            action,
            signing: None,
        },
    )
    .unwrap();
}

fn append_signed(
    layout: &RepositoryLayout,
    action: TransitionAction,
    signer_id: &str,
    signer: &Ed25519KeyPair,
    in_history: ObjectId,
) {
    let (seq, previous) = next(layout);
    let statement = Statement {
        trust_tip: previous,
        in_history,
    };
    let preimage = signature_preimage_of(&previous, &action, signer_id, &statement).unwrap();
    append_record(
        layout,
        &TransitionRecord {
            seq,
            previous_record_hash: previous,
            action,
            signing: Some(Signing {
                signed_by: signer_id.to_string(),
                statement,
                signature: signer.sign(&preimage),
            }),
        },
    )
    .unwrap();
}

fn ids(layout: &RepositoryLayout) -> Vec<String> {
    derive_trust_set(layout)
        .unwrap()
        .adopted
        .into_iter()
        .map(|key| key.key_id)
        .collect()
}

/// A repository with no chain: the set is the policy as written, the trust tip is the root epoch's hash, and nothing is "configured" until a key is adopted.
#[test]
fn no_chain_reads_the_policy_as_written() {
    let fresh = repository("derive-fresh", &[]);
    let derived = derive_trust_set(&fresh).unwrap();
    assert!(!derived.configured);
    assert!(derived.adopted.is_empty() && derived.chain.is_empty());
    assert_eq!(derived.trust_tip, root_epoch_hash(&[]).unwrap());

    let layout = repository("derive-legacy", &[("a", 1), ("b", 2)]);
    let derived = derive_trust_set(&layout).unwrap();
    assert!(derived.configured);
    assert_eq!(ids(&layout), ["a", "b"]);
    assert_eq!(
        derived.trust_tip,
        root_epoch_hash(&[("a".to_string(), public(1)), ("b".to_string(), public(2))]).unwrap(),
        "with no chain the trust tip is the root epoch's hash"
    );
    assert_eq!(derived.trust_tip, derived.epoch_hash);
}

/// **A chain of adds and removes gives the set today's commands give**, in the order today's commands give it: the same sequence run as 0.60.0 snapshots and as
/// chain records ends with the same adopted keys.
#[test]
fn a_chain_of_adds_and_removes_gives_the_set_the_commands_give() {
    // The sequence: add c, add d, remove a, remove c, add c again (its own key), add e.
    let sequence: [(&str, &str, u8); 6] = [
        ("add", "c", 3),
        ("add", "d", 4),
        ("remove", "a", 1),
        ("remove", "c", 3),
        ("add", "c", 3),
        ("add", "e", 5),
    ];
    // Legacy: a snapshot per step, over a key container that keeps every id.
    let legacy = repository("derive-seq-legacy", &[("a", 1), ("b", 2)]);
    let mut adopted: Vec<String> = vec!["a".to_string(), "b".to_string()];
    for (verb, id, seed) in sequence {
        if verb == "add" {
            if !adopted.iter().any(|existing| existing == id) {
                let known = crate::trust_index::lookup_trust_key_entry(&legacy, id).unwrap();
                if known.is_none() {
                    append_trust_key_entry(
                        &legacy,
                        &TrustKeyEntry {
                            key_id: id.to_string(),
                            public_key: public(seed),
                        },
                    )
                    .unwrap();
                }
                adopted.push(id.to_string());
                append_trust_policy_snapshot(&legacy, &adopted).unwrap();
            }
        } else {
            adopted.retain(|existing| existing != id);
            append_trust_policy_snapshot(&legacy, &adopted).unwrap();
        }
    }
    // The same, as a chain over the same root epoch.
    let chained = repository("derive-seq-chain", &[("a", 1), ("b", 2)]);
    for (verb, id, seed) in sequence {
        append_unsigned(
            &chained,
            if verb == "add" {
                add(id, seed)
            } else {
                remove(id)
            },
        );
    }
    let from_legacy = derive_trust_set(&legacy).unwrap();
    let from_chain = derive_trust_set(&chained).unwrap();
    assert_eq!(
        from_legacy.adopted, from_chain.adopted,
        "the adopted keys, in order"
    );
    assert_eq!(ids(&chained), ["b", "d", "c", "e"]);
    assert_eq!(from_chain.chain.len(), 6);
    // The trust tip is the last record's hash.
    assert_eq!(from_chain.trust_tip, from_chain.chain.last().unwrap().hash);
    assert_eq!(
        from_chain.trust_tip,
        record_hash(&from_chain.chain[5].record).unwrap()
    );
}

/// Today's binding rules hold in the chain: a removed id stays bound, re-adding it with its key works, and a different key under a bound id is a broken chain.
#[test]
fn an_id_stays_bound_to_its_first_key() {
    let layout = repository("derive-bound", &[("a", 1)]);
    append_unsigned(&layout, add("b", 2));
    append_unsigned(&layout, remove("b"));
    append_unsigned(&layout, add("b", 2));
    assert_eq!(ids(&layout), ["a", "b"], "re-adding with its own key works");
    // A different key under the id of the epoch's key.
    let (seq, previous) = next(&layout);
    append_record(
        &layout,
        &TransitionRecord {
            seq,
            previous_record_hash: previous,
            action: add("a", 9),
            signing: None,
        },
    )
    .unwrap();
    let defect = derive_detailed(&layout).unwrap().unwrap_err();
    assert_eq!(defect.kind, ChainDefectKind::Broken);
    assert_eq!(defect.seq, Some(4));
    assert!(defect.detail.contains("bound"), "{defect:?}");
    // And a different key under a chain-bound id.
    let other = repository("derive-bound2", &[("a", 1)]);
    append_unsigned(&other, add("b", 2));
    append_unsigned(&other, remove("b"));
    append_unsigned(&other, add("b", 3));
    assert_eq!(
        derive_detailed(&other).unwrap().unwrap_err().kind,
        ChainDefectKind::Broken
    );
    // The set reads closed: a reader gets an error naming the sound-copy sequence, never a set.
    let error = derive_trust_set(&other).unwrap_err().to_string();
    assert!(error.contains("sound-copy sequence"), "{error}");
    assert!(error.contains("transition 3"), "{error}");
}

/// A record that does not link is `Broken`: a wrong `seq`, a wrong previous hash (the first record's against the root epoch, a later one's against its
/// predecessor), a record that does not decode, and an action this build does not apply.
#[test]
fn a_record_that_does_not_link_breaks_the_chain() {
    let tamper = |tag: &str, mutate: &dyn Fn(&mut TransitionRecord)| {
        let layout = repository(tag, &[("a", 1)]);
        append_unsigned(&layout, add("b", 2));
        let (seq, previous) = next(&layout);
        let mut record = TransitionRecord {
            seq,
            previous_record_hash: previous,
            action: add("c", 3),
            signing: None,
        };
        mutate(&mut record);
        append_record(&layout, &record).unwrap();
        derive_detailed(&layout).unwrap().unwrap_err()
    };
    let defect = tamper("derive-bad-seq", &|r| r.seq = 7);
    assert_eq!(
        (defect.kind, defect.seq),
        (ChainDefectKind::Broken, Some(7))
    );
    let defect = tamper("derive-bad-prev", &|r| r.previous_record_hash[0] ^= 1);
    assert_eq!(
        (defect.kind, defect.seq),
        (ChainDefectKind::Broken, Some(2))
    );
    let defect = tamper("derive-retire", &|r| {
        r.action = TransitionAction::Retire {
            key_id: "never-adopted".to_string(),
            point: crate::trust_chain::TrustPoint { refs: Vec::new() },
            reason: None,
        }
    });
    assert_eq!(defect.kind, ChainDefectKind::Broken);
    assert!(defect.detail.contains("not adopted"), "{defect:?}");
    // The first record against the root epoch.
    let layout = repository("derive-bad-first", &[("a", 1)]);
    append_record(
        &layout,
        &TransitionRecord {
            seq: 1,
            previous_record_hash: [0; 32],
            action: add("b", 2),
            signing: None,
        },
    )
    .unwrap();
    let defect = derive_detailed(&layout).unwrap().unwrap_err();
    assert_eq!(
        (defect.kind, defect.seq),
        (ChainDefectKind::Broken, Some(1))
    );
    assert!(defect.detail.contains("root epoch"), "{defect:?}");
    // A snapshot rewritten after the chain began changes the root epoch, so the first record no longer links.
    let layout = repository("derive-rewritten", &[("a", 1)]);
    append_unsigned(&layout, add("b", 2));
    append_trust_key_entry(
        &layout,
        &TrustKeyEntry {
            key_id: "c".to_string(),
            public_key: public(3),
        },
    )
    .unwrap();
    append_trust_policy_snapshot(&layout, &["a".to_string(), "c".to_string()]).unwrap();
    assert_eq!(
        derive_detailed(&layout).unwrap().unwrap_err().kind,
        ChainDefectKind::Broken,
        "rewriting the snapshot under a chain is detected"
    );
    // A frame with a changed byte is damage inside the chain.
    let layout = repository("derive-flipped", &[("a", 1)]);
    append_unsigned(&layout, add("b", 2));
    append_unsigned(&layout, add("c", 3));
    let path = layout.trust_transitions_container_path();
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[60] ^= 0xFF;
    std::fs::write(&path, &bytes).unwrap();
    let defect = derive_detailed(&layout).unwrap().unwrap_err();
    assert_eq!(defect.kind, ChainDefectKind::Broken);
    assert!(defect.seq.is_none(), "damage names an offset, not a record");
}

/// A signed record is judged against the key adopted at that point: a valid one passes (and its signer may be one the chain itself adopted), and a bad signature,
/// a signer who is not adopted, a statement for another trust tip and a removed signer are each `Invalid`.
#[test]
fn a_signed_record_is_judged_against_the_key_adopted_at_that_point() {
    let history = ObjectId::from_bytes([0x77; 32]);
    let layout = repository("derive-signed", &[("a", 1)]);
    append_signed(&layout, add("b", 2), "a", &pair(1), history);
    append_signed(&layout, add("c", 3), "b", &pair(2), history);
    assert_eq!(
        ids(&layout),
        ["a", "b", "c"],
        "a signer the chain itself adopted"
    );
    // The wrong key's signature.
    let (seq, previous) = next(&layout);
    let statement = Statement {
        trust_tip: previous,
        in_history: history,
    };
    let make = |statement: Statement, signer_id: &str, key: &Ed25519KeyPair| {
        let action = add("d", 4);
        let preimage = signature_preimage_of(&previous, &action, signer_id, &statement).unwrap();
        TransitionRecord {
            seq,
            previous_record_hash: previous,
            action,
            signing: Some(Signing {
                signed_by: signer_id.to_string(),
                statement,
                signature: key.sign(&preimage),
            }),
        }
    };
    let invalid = |tag: &str, record: &TransitionRecord| {
        let copy = repository(tag, &[("a", 1)]);
        append_signed(&copy, add("b", 2), "a", &pair(1), history);
        append_signed(&copy, add("c", 3), "b", &pair(2), history);
        append_record(&copy, record).unwrap();
        derive_detailed(&copy).unwrap().unwrap_err()
    };
    let defect = invalid("derive-wrong-key", &make(statement, "a", &pair(9)));
    assert_eq!(
        (defect.kind, defect.seq),
        (ChainDefectKind::Invalid, Some(3))
    );
    assert_eq!(defect.code(), "PRIKK-TRUST-TRANSITION-INVALID");
    let defect = invalid("derive-unadopted", &make(statement, "ghost", &pair(9)));
    assert_eq!(defect.kind, ChainDefectKind::Invalid);
    assert!(defect.detail.contains("not adopted"), "{defect:?}");
    let defect = invalid(
        "derive-other-tip",
        &make(
            Statement {
                trust_tip: [1; 32],
                in_history: history,
            },
            "a",
            &pair(1),
        ),
    );
    assert_eq!(defect.kind, ChainDefectKind::Invalid);
    assert!(defect.detail.contains("trust tip"), "{defect:?}");
    // A signature made over another statement block does not verify (the block is covered).
    let mut record = make(statement, "a", &pair(1));
    record.signing.as_mut().unwrap().statement.in_history = ObjectId::from_bytes([0x78; 32]);
    assert_eq!(
        invalid("derive-other-block", &record).kind,
        ChainDefectKind::Invalid
    );
    // A removed key cannot sign.
    let layout = repository("derive-removed-signer", &[("a", 1), ("b", 2)]);
    append_unsigned(&layout, remove("b"));
    let (seq, previous) = next(&layout);
    let statement = Statement {
        trust_tip: previous,
        in_history: history,
    };
    let action = add("z", 26);
    let preimage = signature_preimage_of(&previous, &action, "b", &statement).unwrap();
    append_record(
        &layout,
        &TransitionRecord {
            seq,
            previous_record_hash: previous,
            action,
            signing: Some(Signing {
                signed_by: "b".to_string(),
                statement,
                signature: pair(2).sign(&preimage),
            }),
        },
    )
    .unwrap();
    assert_eq!(
        derive_detailed(&layout).unwrap().unwrap_err().kind,
        ChainDefectKind::Invalid
    );
}

/// **The public readers return the derived set**, not the epoch: `load_maintainer_trust_policy` and `_or_empty` over a chain, a repository with a chain and no
/// policy snapshot at all (the first key adopted by a transition) is configured, and a defective chain fails both closed.
#[test]
fn the_loaders_return_the_derived_set() {
    let layout = repository("derive-loaders", &[("a", 1)]);
    append_unsigned(&layout, add("b", 2));
    append_unsigned(&layout, remove("a"));
    for policy in [
        crate::load_maintainer_trust_policy(&layout).unwrap(),
        crate::load_maintainer_trust_policy_or_empty(&layout).unwrap(),
    ] {
        let found: Vec<(&str, [u8; 32])> = policy
            .keys
            .iter()
            .map(|key| (key.key_id.as_str(), key.public_key))
            .collect();
        assert_eq!(found, [("b", public(2))]);
    }
    assert!(crate::trust::trust_is_configured(&layout).unwrap());
    // No snapshot, a chain: configured by the chain.
    let bare = repository("derive-loaders-bare", &[]);
    assert!(!crate::trust::trust_is_configured(&bare).unwrap());
    append_unsigned(&bare, add("first", 7));
    assert!(crate::trust::trust_is_configured(&bare).unwrap());
    assert_eq!(
        crate::load_maintainer_trust_policy(&bare)
            .unwrap()
            .keys
            .len(),
        1
    );
    // A defective chain fails every reader closed.
    append_record(
        &bare,
        &TransitionRecord {
            seq: 9,
            previous_record_hash: [0; 32],
            action: add("x", 8),
            signing: None,
        },
    )
    .unwrap();
    assert!(crate::load_maintainer_trust_policy(&bare).is_err());
    assert!(crate::load_maintainer_trust_policy_or_empty(&bare).is_err());
    assert!(crate::trust::trust_is_configured(&bare).is_err());
}

/// A torn tail is not damage for a reader: the records before it derive, and the tail is reported for the writers to refuse on.
#[test]
fn a_torn_tail_is_reported_and_the_sound_prefix_derives() {
    let layout = repository("derive-torn", &[("a", 1)]);
    append_unsigned(&layout, add("b", 2));
    let path = layout.trust_transitions_container_path();
    let sound = std::fs::metadata(&path).unwrap().len();
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap();
    file.write_all(b"PTRUTRN1\x00\x01\x00").unwrap();
    drop(file);
    let derived = derive_trust_set(&layout).unwrap();
    assert_eq!(ids(&layout), ["a", "b"]);
    assert_eq!(derived.chain_tail.trailing_partial_bytes, 11);
    assert_eq!(derived.chain_tail.tail_offset as u64, sound);
    assert_eq!(replay_transitions(&layout).unwrap().items.len(), 1);
}

/// **The class test (memory: a rule over a class checks every member).** The policy and key containers hold the *root epoch*; once a chain exists they are not
/// the trust set. So **no source file outside this list names a function that reads them**; every reader of the set goes through `derive_trust_set`
/// (`trust::load_maintainer_trust_policy[_or_empty]`, `trust::trust_is_configured`). **Each file listed is listed for what it does with the containers, not for
/// reading the set:** the trust-index owns them, the derivation and `trust.rs`'s writers read the epoch on purpose, `verify`'s tail rows, `doctor`'s repair and
/// `compact` read their bytes and tails, `recovery_log` saves them, and the archive carries and checks them as files.
///
/// **Perturb:** make any other production file call `read_current_trust_policy_snapshot_with_tail` (or name `lookup_trust_key_entry`): this fails, naming it.
#[test]
fn no_reader_reads_the_policy_containers_except_through_the_derivation() {
    const ALLOWED: &[(&str, &str)] = &[
        ("trust_index.rs", "owns the containers"),
        (
            "trust_chain/derive.rs",
            "the one derivation function: reads the root epoch",
        ),
        (
            "trust.rs",
            "the writers read the epoch they append to; the loaders call the derivation",
        ),
        (
            "verify.rs",
            "`check_appended_file_tails`: each container's own tail and damage row",
        ),
        (
            "verify/objects.rs",
            "the stage failure naming a damaged container",
        ),
        (
            "doctor/repair_tails.rs",
            "truncates a container's torn tail",
        ),
        (
            "compact.rs",
            "compacts the policy container to its last snapshot",
        ),
        (
            "recovery_log.rs",
            "saves the containers' bytes before a repair",
        ),
        ("archive.rs", "export carries the containers as sections"),
        (
            "archive/carried_trust.rs",
            "export of a repository with a chain carries the set it derives, built from the epoch's key material and the chain's adds",
        ),
        (
            "archive/verify.rs",
            "decodes the archive's own carried sections (never this repository's)",
        ),
        ("foundation/layout.rs", "names the paths"),
        ("foundation/layout/init_set.rs", "what `init` creates"),
        (
            "foundation/fsutil/anchored/whole_read_guard.rs",
            "names the containers it guards",
        ),
        (
            "author/author_key_index.rs",
            "a comment naming the trust-key container",
        ),
        (
            "trust_retirement/transfer.rs",
            "`trust export` and `trust import` move the record: they read the three containers as bytes (what a stage holds, what a source holds), and decide nothing about whom to trust; export checks its file derives to `derive_trust_set`'s trust tip, and import derives the file with `derive_input` (the one derivation) before it writes",
        ),
    ];
    const NAMES: &[&str] = &[
        "read_current_trust_policy_snapshot",
        "lookup_trust_key_entry",
        "replay_trust_policy",
        "replay_trust_keys",
        "decode_trust_policy_records",
        "decode_trust_key_records",
        "trust_policy_container_slot_path",
        "trust_key_container_path",
        "trust_transitions_container_path",
        "replay_transitions",
    ];
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut offenders = Vec::new();
    let mut stack = vec![src.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let relative = path
                .strip_prefix(&src)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let is_test_file = relative.ends_with("tests.rs")
                || relative.contains("/tests/")
                || relative.starts_with("test_gates/");
            if !relative.ends_with(".rs") || is_test_file {
                continue;
            }
            if ALLOWED.iter().any(|(allowed, _)| *allowed == relative)
                || relative.starts_with("trust_chain/")
            {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            // Production text only: what is before the first `#[cfg(test)]`.
            let production = text.split("#[cfg(test)]").next().unwrap_or("");
            for name in NAMES {
                if production.contains(name) {
                    offenders.push(format!("{relative}: {name}"));
                }
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "a reader of the trust set that does not go through `trust_chain::derive::derive_trust_set`: {offenders:?}"
    );
}

fn empty_point() -> crate::trust_chain::TrustPoint {
    crate::trust_chain::TrustPoint { refs: Vec::new() }
}

/// 0.61.0 Series 3 part 1: **`Retire` and `Rotate` change the adopted set** (and keep the key as retired, with its point); an id retired is never adopted again, by
/// an `Add` or as a rotation's target; and a record that retires a key that is not adopted at that point breaks the chain.
#[test]
fn retire_and_rotate_change_the_set_and_a_retired_key_stays_retired() {
    let layout = repository("derive-retire-rotate", &[("a", 1), ("b", 2)]);
    append_unsigned(
        &layout,
        TransitionAction::Retire {
            key_id: "b".to_string(),
            point: empty_point(),
            reason: Some("lost".to_string()),
        },
    );
    let derived = derive_trust_set(&layout).unwrap();
    let ids = |d: &super::DerivedTrust| -> Vec<String> {
        d.adopted.iter().map(|k| k.key_id.clone()).collect()
    };
    assert_eq!(ids(&derived), vec!["a"]);
    assert_eq!(derived.retired.len(), 1);
    assert_eq!(derived.retired[0].key_id, "b");
    assert_eq!(derived.retired[0].seq, 1);
    assert_eq!(derived.retired[0].reason.as_deref(), Some("lost"));
    assert_eq!(derived.retired[0].public_key, public(2));
    // A rotation: a retired, c adopted, with the point it names.
    append_unsigned(
        &layout,
        TransitionAction::Rotate {
            from: "a".to_string(),
            to: "c".to_string(),
            public_key: public(3),
            point: empty_point(),
        },
    );
    let derived = derive_trust_set(&layout).unwrap();
    assert_eq!(ids(&derived), vec!["c"]);
    assert_eq!(
        derived
            .retired
            .iter()
            .map(|k| k.key_id.as_str())
            .collect::<Vec<_>>(),
        vec!["b", "a"]
    );
    assert_eq!(derived.retired[1].rotated_to.as_deref(), Some("c"));
    // Each of these chains is broken at its last record: the key is retired for good, the target is adopted already, the source is not adopted.
    let broken = |tag: &str, action: TransitionAction| {
        let other = repository(tag, &[("a", 1), ("b", 2)]);
        append_unsigned(
            &other,
            TransitionAction::Retire {
                key_id: "b".to_string(),
                point: empty_point(),
                reason: None,
            },
        );
        append_unsigned(&other, action);
        derive_detailed(&other).unwrap().unwrap_err()
    };
    let defect = broken("derive-readd-retired", add("b", 2));
    assert_eq!(defect.kind, ChainDefectKind::Broken);
    assert!(defect.detail.contains("retired"), "{defect:?}");
    let rotate = |from: &str, to: &str, seed: u8| TransitionAction::Rotate {
        from: from.to_string(),
        to: to.to_string(),
        public_key: public(seed),
        point: empty_point(),
    };
    assert!(
        broken("derive-rotate-to-retired", rotate("a", "b", 2))
            .detail
            .contains("retired")
    );
    assert!(
        broken("derive-rotate-to-itself", rotate("a", "a", 1))
            .detail
            .contains("itself")
    );
    assert!(
        broken("derive-rotate-from-retired", rotate("b", "c", 3))
            .detail
            .contains("not adopted")
    );
    assert!(
        broken(
            "derive-retire-twice",
            TransitionAction::Retire {
                key_id: "b".to_string(),
                point: empty_point(),
                reason: None,
            }
        )
        .detail
        .contains("not adopted")
    );
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------
// 0.61.0 release prep, P0 item 2: one input type and one epoch-and-fold
// ---------------------------------------------------------------------------------------------------------------------------------------------------------------

/// **Every id the key container binds is bound in the derived set, with a chain or without one**: a rule about to adopt an id asks the set, so a removed id of a
/// repository that was never upgraded (its key is in the container, its id is out of the snapshot, the chain is empty) must be as bound as one the chain removed.
#[test]
fn the_derived_set_binds_every_id_the_key_container_binds_with_no_chain_too() {
    let layout = repository("p0-bindings-no-chain", &[("kept", 0x11)]);
    append_trust_key_entry(
        &layout,
        &TrustKeyEntry {
            key_id: "left".to_string(),
            public_key: public(0x22),
        },
    )
    .unwrap();
    let derived = derive_trust_set(&layout).unwrap();
    assert!(derived.chain.is_empty());
    assert_eq!(derived.adopted.len(), 1);
    assert_eq!(derived.bindings.get("kept"), Some(&public(0x11)));
    assert_eq!(derived.bindings.get("left"), Some(&public(0x22)));
}

/// **The containers and a record held in memory are one derivation**: the input read from the containers, turned into the parts a trust-record file holds and
/// derived again, gives the same set in every field a rule or a report reads.
#[test]
fn the_containers_and_the_parts_derive_the_same_set() {
    let layout = repository("p0-one-input", &[("first", 0x11), ("second", 0x22)]);
    append_unsigned(&layout, add("third", 0x33));
    append_unsigned(&layout, remove("second"));
    let from_containers = derive_trust_set(&layout).unwrap();
    let input = TrustInput::read(&layout).unwrap();
    let from_parts = derive_input(TrustInput::from_parts(
        input.snapshot.clone(),
        input.entries.clone(),
        input.chain.clone(),
    ))
    .unwrap()
    .unwrap();
    // (The tails are where a container's bytes end; a file holds none, so they are the one field that differs.)
    let without_tails = |mut set: super::DerivedTrust| {
        set.policy_tail = super::TailStatus::default();
        set.chain_tail = super::TailStatus::default();
        set.witness_tail = super::TailStatus::default();
        set.anchor_tail = super::TailStatus::default();
        // And a file admits a record that moves a point earlier whatever it is read into; a format-10 repository does not.
        set.admits_move_earlier = false;
        // And so does a retirement of an AUTHOR key (0.72.0).
        set.admits_author_retirement = false;
        set
    };
    assert_eq!(
        without_tails(from_containers),
        without_tails(from_parts.clone())
    );
    assert_eq!(from_parts.chain.len(), 2);
}

/// 0.67.0 N1: **a defect is reported when two reads in a row agree on it, with at most three reads**; a sound read ends the reading.
#[test]
fn a_defect_is_what_two_reads_in_a_row_agree_on() {
    use super::{ChainDefect, agreed};
    let defect = |detail: &str| ChainDefect::broken(None, detail);
    let reads_of = |answers: Vec<std::result::Result<u8, ChainDefect>>| {
        let mut answers = answers.into_iter();
        let mut count = 0;
        let answer = agreed(|| {
            count += 1;
            Ok(answers.next().expect("no more reads than three"))
        })
        .unwrap();
        (answer, count)
    };
    // Damage that is there: reported, as it was read, at the second read.
    assert_eq!(
        reads_of(vec![Err(defect("cut")), Err(defect("cut"))]),
        (Err(defect("cut")), 2)
    );
    // A change in flight: the next read is sound, and is the answer.
    assert_eq!(reads_of(vec![Err(defect("ahead")), Ok(7)]), (Ok(7), 2));
    // Sound at once: one read.
    assert_eq!(reads_of(vec![Ok(1)]), (Ok(1), 1));
    // Two reads that disagree, then a third that agrees with the second: reported.
    assert_eq!(
        reads_of(vec![Err(defect("a")), Err(defect("b")), Err(defect("b"))]),
        (Err(defect("b")), 3)
    );
    // At most three reads: three defects that never agree report the last.
    assert_eq!(
        reads_of(vec![Err(defect("a")), Err(defect("b")), Err(defect("c"))]),
        (Err(defect("c")), 3)
    );
}

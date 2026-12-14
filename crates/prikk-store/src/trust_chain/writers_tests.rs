//! Part 3 of Series 2: what `trust maintainer add` and `remove` write in each format, and what `setup` writes.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use prikk_crypto::Ed25519KeyPair;
use prikk_error::PrikkError;

use crate::foundation::layout::RepositoryLayout;
use crate::test_gates::test_support::{init_at_format_8, unique_temp_dir};
use crate::trust_chain::TransitionAction;
use crate::trust_chain::container::replay_transitions;
use crate::trust_chain::derive::derive_trust_set;
use crate::{
    add_trusted_maintainer, add_trusted_maintainer_at_setup, load_maintainer_trust_policy,
    remove_trusted_maintainer,
};

fn hex(seed: u8) -> String {
    prikk_hash::to_hex(&Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
}

fn format_9(tag: &str) -> RepositoryLayout {
    let layout = RepositoryLayout::init(unique_temp_dir(tag)).unwrap();
    assert!(layout.format().has_trust_chain());
    layout
}

fn trust_files(layout: &RepositoryLayout) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(layout.trust_dir())
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            (
                path.file_name().unwrap().to_string_lossy().to_string(),
                std::fs::read(&path).unwrap(),
            )
        })
        .collect();
    files.sort();
    files
}

fn bytes_of(files: &[(String, Vec<u8>)], name: &str) -> Vec<u8> {
    files
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, b)| b.clone())
        .unwrap_or_default()
}

fn ids(layout: &RepositoryLayout) -> Vec<String> {
    load_maintainer_trust_policy(layout)
        .unwrap()
        .keys
        .into_iter()
        .map(|key| key.key_id)
        .collect()
}

/// **In format 9 `add` and `remove` are chain records, and only that.** Each is one unsigned record at the trust tip, the policy and key containers are not
/// touched (the snapshot is never rewritten once a chain exists), a repeat writes nothing, and the rules are today's: re-adding a removed id with its key
/// works, a different key under a bound id is refused (adopted or removed), and the last key cannot be removed.
#[test]
fn in_format_9_add_and_remove_write_chain_records_and_nothing_else() {
    let layout = format_9("writers-chain");
    // The root epoch, as `setup` writes it.
    add_trusted_maintainer_at_setup(&layout, "maintainer", &hex(1)).unwrap();
    let epoch_files = trust_files(&layout);
    assert!(
        !layout.trust_transitions_container_path().exists(),
        "setup writes the root epoch and no chain record"
    );
    let epoch_tip = derive_trust_set(&layout).unwrap().trust_tip;

    let (adopted, wrote) = add_trusted_maintainer(&layout, "second", &hex(2)).unwrap();
    assert!(wrote);
    assert_eq!(adopted.key_id, "second");
    assert_eq!(ids(&layout), ["maintainer", "second"]);
    let chain = replay_transitions(&layout).unwrap();
    assert_eq!(chain.items.len(), 1);
    let record = &chain.items[0].record;
    assert_eq!(record.seq, 1);
    assert_eq!(
        record.previous_record_hash, epoch_tip,
        "the first record links to the root epoch"
    );
    assert!(record.signing.is_none(), "a one-step verb never signs");
    assert!(matches!(&record.action, TransitionAction::Add { key_id, .. } if key_id == "second"));
    let after_add = trust_files(&layout);
    for name in [
        "policy-a.container",
        "policy-b.container",
        "keys.container",
        "policy-generation.log",
    ] {
        assert_eq!(
            bytes_of(&after_add, name),
            bytes_of(&epoch_files, name),
            "{name} is not rewritten once there is a chain"
        );
    }

    // A repeat writes nothing.
    let before = trust_files(&layout);
    let (_, wrote) = add_trusted_maintainer(&layout, "second", &hex(2)).unwrap();
    assert!(!wrote);
    assert_eq!(trust_files(&layout), before);

    // `remove`: one record; an id that is not adopted writes nothing.
    assert!(
        remove_trusted_maintainer(&layout, "second")
            .unwrap()
            .removed()
    );
    assert_eq!(ids(&layout), ["maintainer"]);
    let before = trust_files(&layout);
    assert!(
        !remove_trusted_maintainer(&layout, "second")
            .unwrap()
            .removed(),
        "already removed"
    );
    assert!(
        !remove_trusted_maintainer(&layout, "never-adopted")
            .unwrap()
            .removed()
    );
    assert_eq!(trust_files(&layout), before);
    assert_eq!(replay_transitions(&layout).unwrap().items.len(), 2);

    // Today's binding rules.
    let (_, wrote) = add_trusted_maintainer(&layout, "second", &hex(2)).unwrap();
    assert!(wrote, "re-adding a removed id with its own key works");
    match add_trusted_maintainer(&layout, "second", &hex(3)) {
        Err(PrikkError::MaintainerKeyIdBound {
            currently_adopted, ..
        }) => assert!(currently_adopted),
        other => panic!("{other:?}"),
    }
    remove_trusted_maintainer(&layout, "second").unwrap();
    match add_trusted_maintainer(&layout, "second", &hex(3)) {
        Err(PrikkError::MaintainerKeyIdBound {
            currently_adopted, ..
        }) => {
            assert!(
                !currently_adopted,
                "a removed id stays bound to its first key"
            );
        }
        other => panic!("{other:?}"),
    }
    match add_trusted_maintainer(&layout, "maintainer", &hex(3)) {
        Err(PrikkError::MaintainerKeyIdBound { .. }) => {}
        other => panic!("the epoch's key stays bound too: {other:?}"),
    }
    // The last key cannot be removed.
    assert!(matches!(
        remove_trusted_maintainer(&layout, "maintainer"),
        Err(PrikkError::Refusal {
            kind: prikk_error::RefusalKind::Named {
                id: "last-maintainer-key"
            },
            ..
        })
    ));
    assert_eq!(ids(&layout), ["maintainer"]);
    // Case-insensitive collisions are refused as before.
    assert!(add_trusted_maintainer(&layout, "MAINTAINER", &hex(4)).is_err());
    // Every record so far is unsigned and the chain is whole.
    let derived = derive_trust_set(&layout).unwrap();
    assert!(
        derived
            .chain
            .iter()
            .all(|stored| stored.record.signing.is_none())
    );
}

/// Series 1's two refusals apply to a chain's `Add` as to a snapshot's: a derived-shaped id that is not the key's own, and a public key that can verify nothing,
/// are refused **before** anything is written.
#[test]
fn the_two_refusals_apply_to_a_chain_add() {
    let layout = format_9("writers-refusals");
    add_trusted_maintainer_at_setup(&layout, "maintainer", &hex(1)).unwrap();
    let before = trust_files(&layout);
    let not_its_own = "ed25519-0123456789abcdef";
    assert!(matches!(
        add_trusted_maintainer(&layout, not_its_own, &hex(2)),
        Err(PrikkError::Refusal {
            kind: prikk_error::RefusalKind::MaintainerKeyIdNotTheKeys,
            ..
        })
    ));
    assert!(matches!(
        add_trusted_maintainer(&layout, "zero", &"00".repeat(32)),
        Err(PrikkError::Refusal {
            kind: prikk_error::RefusalKind::MaintainerPublicKeyUnusable,
            ..
        })
    ));
    assert_eq!(trust_files(&layout), before, "nothing was written");
    // The key's own derived id is accepted.
    let own = prikk_crypto::derived_key_id(&Ed25519KeyPair::from_seed(&[2; 32]).public_key_bytes());
    add_trusted_maintainer(&layout, &own, &hex(2)).unwrap();
}

/// **Format 6, 7 and 8 write exactly what they wrote**: the snapshot and the key material, no chain record and no chain container, whatever the route.
#[test]
fn older_formats_write_snapshots_and_never_a_chain() {
    let layout = init_at_format_8(unique_temp_dir("writers-format-8")).unwrap();
    assert!(!layout.format().has_trust_chain());
    add_trusted_maintainer(&layout, "a", &hex(1)).unwrap();
    add_trusted_maintainer(&layout, "b", &hex(2)).unwrap();
    add_trusted_maintainer_at_setup(&layout, "c", &hex(3)).unwrap();
    remove_trusted_maintainer(&layout, "a").unwrap();
    assert_eq!(ids(&layout), ["b", "c"]);
    assert!(!layout.trust_transitions_container_path().exists());
    let derived = derive_trust_set(&layout).unwrap();
    assert!(derived.chain.is_empty());
    // A container planted in a format-8 repository is never read.
    std::fs::write(layout.trust_transitions_container_path(), b"garbage").unwrap();
    assert_eq!(ids(&layout), ["b", "c"]);
}

/// `setup` writes the root epoch while there is no chain, and a transition once there is one (the snapshot is never rewritten under a chain).
#[test]
fn setup_writes_the_root_epoch_until_a_chain_exists() {
    let layout = format_9("writers-setup");
    add_trusted_maintainer_at_setup(&layout, "first", &hex(1)).unwrap();
    add_trusted_maintainer_at_setup(&layout, "second", &hex(2)).unwrap();
    assert!(!layout.trust_transitions_container_path().exists());
    assert_eq!(ids(&layout), ["first", "second"]);
    add_trusted_maintainer(&layout, "third", &hex(3)).unwrap();
    let files = trust_files(&layout);
    add_trusted_maintainer_at_setup(&layout, "fourth", &hex(4)).unwrap();
    let after = trust_files(&layout);
    for name in ["policy-a.container", "policy-b.container", "keys.container"] {
        assert_eq!(bytes_of(&files, name), bytes_of(&after, name), "{name}");
    }
    assert_eq!(ids(&layout), ["first", "second", "third", "fourth"]);
    assert_eq!(replay_transitions(&layout).unwrap().items.len(), 2);
    // A fresh repository whose very first adoption is the verb: the chain's first record links to the empty root epoch.
    let bare = format_9("writers-bare");
    add_trusted_maintainer(&bare, "only", &hex(9)).unwrap();
    assert_eq!(ids(&bare), ["only"]);
    let derived = derive_trust_set(&bare).unwrap();
    assert_eq!(derived.chain.len(), 1);
    assert_eq!(
        derived.chain[0].record.previous_record_hash,
        crate::trust_chain::root_epoch_hash(&[]).unwrap()
    );
}

/// **A torn tail: writers refuse and name `doctor --repair-tails`; nothing was applied.** A damaged record inside the chain: writers fail closed and the sentence
/// names the sound-copy sequence. Readers of a torn tail still read the sound prefix.
#[test]
fn writers_refuse_a_torn_tail_and_a_damaged_chain() {
    let layout = format_9("writers-torn");
    add_trusted_maintainer(&layout, "a", &hex(1)).unwrap();
    add_trusted_maintainer(&layout, "b", &hex(2)).unwrap();
    let path = layout.trust_transitions_container_path();
    let sound = std::fs::read(&path).unwrap();
    // Torn: a prefix of a third frame.
    let mut torn = sound.clone();
    torn.extend_from_slice(b"PTRUTRN1\x00\x01\x00\x00");
    std::fs::write(&path, &torn).unwrap();
    assert_eq!(ids(&layout), ["a", "b"], "a reader reads the sound prefix");
    for result in [
        add_trusted_maintainer(&layout, "c", &hex(3)).map(|_| ()),
        remove_trusted_maintainer(&layout, "a").map(|_| ()),
    ] {
        let message = result.unwrap_err().to_string();
        assert!(
            message.contains("the trust chain has an incomplete tail"),
            "{message}"
        );
        assert!(message.contains("prikk doctor --repair-tails"), "{message}");
    }
    assert_eq!(std::fs::read(&path).unwrap(), torn, "nothing was written");
    // Damaged: a changed byte inside the first record.
    let mut damaged = sound.clone();
    damaged[40] ^= 0xFF;
    std::fs::write(&path, &damaged).unwrap();
    for result in [
        add_trusted_maintainer(&layout, "c", &hex(3)).map(|_| ()),
        remove_trusted_maintainer(&layout, "a").map(|_| ()),
        load_maintainer_trust_policy(&layout).map(|_| ()),
    ] {
        let message = result.unwrap_err().to_string();
        assert!(message.contains("sound-copy sequence"), "{message}");
        assert!(message.contains("trust chain is damaged"), "{message}");
    }
    assert_eq!(
        std::fs::read(&path).unwrap(),
        damaged,
        "nothing was written"
    );
}

/// 0.68.0 Series 3b A: **`remove` answers from the one derivation it reads, in the words a plan says.** A removed id and one never adopted are `NothingToDo` (nothing written), in the
/// chain's format and in a format with no chain; **a retired id is a refusal** (what it signed before its point still counts), and nothing is written either. Red control: the retired
/// row routed back to nothing to do.
#[test]
fn remove_says_how_a_key_that_is_not_adopted_left_and_refuses_a_retired_one() {
    use crate::Removal;
    let nothing = |why: &str| Removal::NothingToDo {
        why: why.to_string(),
    };
    // A format with no chain: removed, and never adopted.
    let root = unique_temp_dir("s3b-remove-words-f8");
    let layout = init_at_format_8(root.clone()).unwrap();
    add_trusted_maintainer(&layout, "keep", &hex(1)).unwrap();
    add_trusted_maintainer(&layout, "gone", &hex(2)).unwrap();
    assert_eq!(
        remove_trusted_maintainer(&layout, "gone").unwrap(),
        Removal::Removed
    );
    let before = trust_files(&layout);
    assert_eq!(
        remove_trusted_maintainer(&layout, "gone").unwrap(),
        nothing("gone is not adopted any more (it was removed)")
    );
    assert_eq!(
        remove_trusted_maintainer(&layout, "never").unwrap(),
        nothing("never is not an adopted key")
    );
    assert_eq!(trust_files(&layout), before, "nothing was written");
    let _ = std::fs::remove_dir_all(root);
    // The chain's format: the same two, and a retired id refused.
    let layout = format_9("s3b-remove-words-chain");
    add_trusted_maintainer(&layout, "keep", &hex(1)).unwrap();
    add_trusted_maintainer(&layout, "gone", &hex(2)).unwrap();
    add_trusted_maintainer(&layout, "old", &hex(3)).unwrap();
    assert_eq!(
        remove_trusted_maintainer(&layout, "gone").unwrap(),
        Removal::Removed
    );
    crate::trust_retirement::retire_trusted_maintainer(&layout, "old", &[], None).unwrap();
    let before = trust_files(&layout);
    assert_eq!(
        remove_trusted_maintainer(&layout, "gone").unwrap(),
        nothing("gone is not adopted any more (it was removed)")
    );
    assert_eq!(
        remove_trusted_maintainer(&layout, "never").unwrap(),
        nothing("never is not an adopted key")
    );
    let refused = remove_trusted_maintainer(&layout, "old")
        .expect_err("a retired key is refused")
        .to_string();
    assert!(
        refused.contains("cannot remove old: old was retired by transition")
            && refused.contains("what it signed before its point still counts")
            && refused.contains("`remove` cannot change a retired key"),
        "{refused}"
    );
    assert_eq!(trust_files(&layout), before, "nothing was written");
}

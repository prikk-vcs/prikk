//! RFC 156 §5b: `prikk format upgrade` at the store level.

use std::path::Path;

use prikk_error::PrikkError;

use super::{
    FormatUpgradeOutcome, before_marker_write_for_test, upgrade_repository_format,
    upgrade_repository_format_in,
};
use crate::foundation::layout::{DEFAULT_ACTIVE_NAME, RepositoryFormat, RepositoryLayout};
use crate::lock::ActiveLock;
use crate::test_gates::test_support::{repository_bytes, unique_temp_dir};

/// A fresh repository with its marker set to format 6. A newly initialized repository holds nothing a
/// format-6 repository could not, so this is a genuine format-6 repository, not a forged one.
fn format_6_repository(tag: &str) -> prikk_error::Result<(std::path::PathBuf, RepositoryLayout)> {
    let root = unique_temp_dir(tag);
    RepositoryLayout::init_at_format(root.clone(), 9)?;
    std::fs::write(root.join(".prikk").join("FORMAT"), b"6\n")?;
    let layout = RepositoryLayout::open(root.clone())?;
    assert_eq!(layout.format(), RepositoryFormat::CurrentV6);
    Ok((root, layout))
}

/// A fresh repository with its marker set to format 7 -- genuine for the same reason as above: a new repository holds
/// nothing a format-7 repository could not.
fn format_7_repository(tag: &str) -> prikk_error::Result<(std::path::PathBuf, RepositoryLayout)> {
    let root = unique_temp_dir(tag);
    RepositoryLayout::init_at_format(root.clone(), 9)?;
    std::fs::write(root.join(".prikk").join("FORMAT"), b"7\n")?;
    let layout = RepositoryLayout::open(root.clone())?;
    assert_eq!(layout.format(), RepositoryFormat::V7);
    Ok((root, layout))
}

/// A fresh repository with its marker set to format 8 (a new repository holds nothing a format-8 repository could not, except that a format-9 one may later hold a
/// chain; this one has none).
fn format_8_repository(tag: &str) -> prikk_error::Result<(std::path::PathBuf, RepositoryLayout)> {
    let root = unique_temp_dir(tag);
    RepositoryLayout::init_at_format(root.clone(), 9)?;
    std::fs::write(root.join(".prikk").join("FORMAT"), b"8\n")?;
    let layout = RepositoryLayout::open(root.clone())?;
    assert_eq!(layout.format(), RepositoryFormat::V8);
    Ok((root, layout))
}

fn marker(root: &Path) -> Vec<u8> {
    std::fs::read(root.join(".prikk").join("FORMAT")).unwrap_or_default()
}

fn passes(_: &crate::verify::RepositoryVerification) -> std::result::Result<(), String> {
    Ok(())
}

#[test]
fn a_verified_format_6_repository_is_upgraded_in_place() -> prikk_error::Result<()> {
    let (root, layout) = format_6_repository("format-upgrade-ok")?;
    assert_eq!(
        upgrade_repository_format(&layout, passes)?,
        FormatUpgradeOutcome::Upgraded {
            from: 6,
            to: 10,
            wrote_unaccepted_log: false,
        }
    );
    assert_eq!(marker(&root), b"10\n");
    assert_eq!(
        RepositoryLayout::open(root.clone())?.format(),
        RepositoryFormat::V10
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// 0.57.0 U1 (and 0.61.0): the 7 -> 9 step. The marker's first byte is overwritten, and the repository opens at format 9 (which, unlike 7,
/// admits a non-ASCII path to author). Nothing else is written.
#[test]
fn a_verified_format_7_repository_is_upgraded_in_place_to_format_9() -> prikk_error::Result<()> {
    let (root, layout) = format_7_repository("format-upgrade-7-to-8")?;
    assert!(!layout.format().admits_non_ascii_paths());
    let before = repository_bytes(&layout)?;
    assert_eq!(
        upgrade_repository_format(&layout, passes)?,
        FormatUpgradeOutcome::Upgraded {
            from: 7,
            to: 10,
            wrote_unaccepted_log: false,
        }
    );
    assert_eq!(marker(&root), b"10\n");
    let upgraded = RepositoryLayout::open(root.clone())?;
    assert_eq!(upgraded.format(), RepositoryFormat::V10);
    assert!(upgraded.format().admits_non_ascii_paths());
    // Everything but the marker is byte for byte what it was.
    let mut after = repository_bytes(&upgraded)?;
    let mut expected = before;
    let marker_path = root.join(".prikk").join("FORMAT");
    assert_eq!(after.remove(&marker_path), Some(b"10\n".to_vec()));
    assert_eq!(expected.remove(&marker_path), Some(b"7\n".to_vec()));
    // The marker, and the two files a format-10 repository holds from the start: the witness and the anchor, empty (there is no chain).
    expected.insert(upgraded.trust_witness_container_path(), Vec::new());
    expected.insert(upgraded.trust_anchor_container_path(), Vec::new());
    assert_eq!(
        after, expected,
        "nothing but the marker, the witness and the anchor"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// 0.61.0, 0.63.0: the 8 -> 10 step writes **no trust chain record, and not even the transitions container** (RFC 172 §6: the chain begins with the first trust change after the
/// upgrade); it writes the marker and, from 0.63.0, the witness and the anchor, both empty. Everything else is as it was.
#[test]
fn a_verified_format_8_repository_is_upgraded_to_format_10_with_an_empty_anchor()
-> prikk_error::Result<()> {
    let (root, layout) = format_8_repository("format-upgrade-8-to-9")?;
    assert!(!layout.format().has_trust_chain());
    let before = repository_bytes(&layout)?;
    assert_eq!(
        upgrade_repository_format(&layout, passes)?,
        FormatUpgradeOutcome::Upgraded {
            from: 8,
            to: 10,
            wrote_unaccepted_log: false,
        }
    );
    let upgraded = RepositoryLayout::open(root.clone())?;
    assert_eq!(upgraded.format(), RepositoryFormat::V10);
    assert!(upgraded.format().has_trust_chain());
    let mut after = repository_bytes(&upgraded)?;
    let mut expected = before;
    let marker_path = root.join(".prikk").join("FORMAT");
    assert_eq!(after.remove(&marker_path), Some(b"10\n".to_vec()));
    assert_eq!(expected.remove(&marker_path), Some(b"8\n".to_vec()));
    expected.insert(upgraded.trust_witness_container_path(), Vec::new());
    expected.insert(upgraded.trust_anchor_container_path(), Vec::new());
    assert_eq!(
        after, expected,
        "nothing but the marker, the witness and the anchor"
    );
    assert!(
        !upgraded.trust_transitions_container_path().exists(),
        "the upgrade creates no chain container"
    );
    assert!(
        crate::trust_chain::derive::derive_trust_set(&upgraded)?
            .chain
            .is_empty()
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// Control 4, first half: idempotent — a second upgrade reports the current format and writes nothing.
#[test]
fn upgrading_a_format_9_repository_changes_nothing() -> prikk_error::Result<()> {
    let (root, layout) = format_6_repository("format-upgrade-idempotent")?;
    upgrade_repository_format(&layout, passes)?;
    let before = repository_bytes(&RepositoryLayout::open(root.clone())?)?;
    assert_eq!(
        upgrade_repository_format(&layout, passes)?,
        FormatUpgradeOutcome::AlreadyCurrent { format: 10 }
    );
    assert_eq!(
        repository_bytes(&RepositoryLayout::open(root.clone())?)?,
        before
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// Control 4, second half: refused while another writer holds the lock, and nothing is written.
#[test]
fn an_upgrade_is_refused_while_another_writer_holds_the_lock() -> prikk_error::Result<()> {
    let (root, layout) = format_6_repository("format-upgrade-locked")?;
    let before = repository_bytes(&layout)?;
    let held = ActiveLock::acquire(&layout, DEFAULT_ACTIVE_NAME)?;
    let refused = upgrade_repository_format(&layout, passes);
    assert!(
        matches!(refused, Err(PrikkError::LockConflict { .. })),
        "{refused:?}"
    );
    drop(held);
    assert_eq!(repository_bytes(&layout)?, before);
    assert_eq!(marker(&root), b"6\n");
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// Control 3, store half: a verification that does not pass refuses the upgrade, writing nothing.
#[test]
fn an_upgrade_is_refused_when_verification_does_not_pass() -> prikk_error::Result<()> {
    let (root, layout) = format_6_repository("format-upgrade-unverified")?;
    let before = repository_bytes(&layout)?;
    let refused = upgrade_repository_format(&layout, |_| Err("item-failure".to_string()));
    assert!(
        matches!(refused, Err(PrikkError::Precondition(ref message)) if message.contains("item-failure") && message.contains("nothing was changed")),
        "{refused:?}"
    );
    assert_eq!(repository_bytes(&layout)?, before);
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// The lock is held from verification through the marker write: a writer arriving in between is
/// refused.
#[test]
fn the_upgrade_holds_its_lock_through_the_marker_write() -> prikk_error::Result<()> {
    let (root, layout) = format_6_repository("format-upgrade-lock-held")?;
    let concurrent = layout.clone();
    let observed = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = std::rc::Rc::clone(&observed);
    before_marker_write_for_test(move || {
        seen.set(matches!(
            ActiveLock::acquire(&concurrent, DEFAULT_ACTIVE_NAME),
            Err(PrikkError::LockConflict { .. })
        ));
    });
    upgrade_repository_format(&layout, passes)?;
    assert!(
        observed.get(),
        "a writer must be refused while the upgrade runs"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// RFC 168 §3.3, torn at the marker's one-byte overwrite: the write does not happen, so the marker still reads format 6 and
/// the repository opens as format 6.
#[test]
fn a_format_marker_write_torn_before_its_byte_leaves_the_marker_at_six() -> prikk_error::Result<()>
{
    use crate::foundation::fsutil::{TestFailPoint, clear_failpoint_for_test, fail_once_for_test};
    let (root, layout) = format_6_repository("format-torn-marker")?;
    fail_once_for_test(TestFailPoint::InPlaceWrite);
    let torn = upgrade_repository_format(&layout, passes);
    clear_failpoint_for_test();
    assert!(torn.is_err(), "the injected failure must fire");
    assert_eq!(marker(&root), b"6\n", "the marker still reads format 6");
    assert_eq!(
        RepositoryLayout::open(root.clone())?.format(),
        RepositoryFormat::CurrentV6
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// 0.59.0 step K4: a repository whose marker is lost (absent or empty) and that holds more than a killed `init` leaves. The stray file is what makes it
/// populated; `verify` ignores it, so the repository verifies.
fn populated_with_a_lost_marker(tag: &str, empty: bool) -> prikk_error::Result<std::path::PathBuf> {
    let root = unique_temp_dir(tag);
    RepositoryLayout::init_at_format(root.clone(), 9)?;
    std::fs::write(root.join(".prikk").join("stray"), b"history")?;
    std::fs::remove_file(root.join(".prikk").join("FORMAT"))?;
    if empty {
        std::fs::write(root.join(".prikk").join("FORMAT"), b"")?;
    }
    Ok(root)
}

fn without_the_marker(
    files: std::collections::BTreeMap<std::path::PathBuf, Vec<u8>>,
) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    files
        .into_iter()
        .filter(|(path, _)| !path.ends_with("FORMAT"))
        .collect()
}

#[test]
fn a_lost_marker_on_a_populated_repository_is_written_after_it_verifies() -> prikk_error::Result<()>
{
    for empty in [false, true] {
        let root = populated_with_a_lost_marker("k4-restore-marker", empty)?;
        let before = without_the_marker(repository_bytes_of(&root)?);
        assert_eq!(
            upgrade_repository_format_in(root.clone(), passes)?,
            FormatUpgradeOutcome::MarkerRestored {
                to: 9,
                anchor: None
            },
            "empty marker: {empty}"
        );
        // **Format 9** (0.63.0): the number it held is not known, and there is no anchor here (a repository that holds one is restored as 10).
        assert_eq!(marker(&root), b"9\n");
        assert_eq!(
            RepositoryLayout::open(root.clone())?.format(),
            RepositoryFormat::V9
        );
        assert_eq!(
            without_the_marker(repository_bytes_of(&root)?),
            before,
            "nothing but the marker changed"
        );
        // Run again: the marker is there, so it is the ordinary upgrade from the format it now names.
        assert_eq!(
            upgrade_repository_format_in(root.clone(), passes)?,
            FormatUpgradeOutcome::Upgraded {
                from: 9,
                to: 10,
                wrote_unaccepted_log: false,
            }
        );
        let _ = std::fs::remove_dir_all(root);
    }
    Ok(())
}

fn repository_bytes_of(
    root: &Path,
) -> prikk_error::Result<std::collections::BTreeMap<std::path::PathBuf, Vec<u8>>> {
    // `RepositoryLayout::open` refuses a lost marker, so walk the files directly.
    let mut files = std::collections::BTreeMap::new();
    let mut stack = vec![root.join(".prikk")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let path = entry?.path();
            if path.is_dir() {
                stack.push(path);
            } else if !path.to_string_lossy().contains("lock") {
                files.insert(path.clone(), std::fs::read(&path)?);
            }
        }
    }
    Ok(files)
}

#[test]
fn a_lost_marker_whose_verification_fails_writes_nothing_and_names_a_way_out()
-> prikk_error::Result<()> {
    let root = populated_with_a_lost_marker("k4-restore-refused", false)?;
    let before = repository_bytes_of(&root)?;
    let refused = upgrade_repository_format_in(root.clone(), |_| Err("a-finding".to_string()));
    let Err(PrikkError::Precondition(sentence)) = refused else {
        panic!("{refused:?}");
    };
    assert!(sentence.contains("a-finding"), "{sentence}");
    assert!(
        sentence.contains(crate::foundation::layout::SOUND_COPY),
        "{sentence}"
    );
    assert!(
        !sentence.contains("run `prikk verify`"),
        "verify cannot run without the marker: {sentence}"
    );
    assert_eq!(repository_bytes_of(&root)?, before);
    assert!(!root.join(".prikk").join("FORMAT").exists());
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

#[test]
fn a_lost_marker_on_an_unpopulated_directory_names_init_and_writes_nothing()
-> prikk_error::Result<()> {
    let root = unique_temp_dir("k4-restore-unpopulated");
    RepositoryLayout::init(root.clone())?;
    std::fs::remove_file(root.join(".prikk").join("FORMAT"))?;
    let before = repository_bytes_of(&root)?;
    let refused = upgrade_repository_format_in(root.clone(), passes);
    let Err(PrikkError::Precondition(sentence)) = refused else {
        panic!("{refused:?}");
    };
    assert!(sentence.contains("`prikk init` finishes it"), "{sentence}");
    assert_eq!(repository_bytes_of(&root)?, before);
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

#[test]
fn a_kill_in_the_restored_markers_write_leaves_it_lost_and_a_run_again_finishes()
-> prikk_error::Result<()> {
    use crate::foundation::fsutil::{TestFailPoint, clear_failpoint_for_test, fail_once_for_test};
    let root = populated_with_a_lost_marker("k4-restore-torn", true)?;
    fail_once_for_test(TestFailPoint::MutableRename);
    let torn = upgrade_repository_format_in(root.clone(), passes);
    clear_failpoint_for_test();
    assert!(torn.is_err(), "the injected failure must fire");
    assert_eq!(
        marker(&root),
        b"",
        "the marker is as it was: empty, not a part of format 8"
    );
    assert_eq!(
        upgrade_repository_format_in(root.clone(), passes)?,
        FormatUpgradeOutcome::MarkerRestored {
            to: 9,
            anchor: None
        }
    );
    assert_eq!(marker(&root), b"9\n");
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

// ---- 0.63.0 Series 2 A4: what the upgrade to format 10 writes ----------------------------------------------------------------------------------------------------------

#[allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]
mod anchor_seeding {
    use super::{FormatUpgradeOutcome, marker, passes, upgrade_repository_format};
    use crate::foundation::layout::RepositoryLayout;
    use crate::test_gates::test_support::unique_temp_dir;
    use crate::trust_chain::anchor::replay_anchor;
    use crate::trust_chain::container::replay_transitions;
    use crate::trust_chain::derive::derive_trust_set;
    use crate::trust_chain::witness::replay_witness;
    use crate::{add_trusted_maintainer, add_trusted_maintainer_at_setup};
    use prikk_crypto::Ed25519KeyPair;

    fn hex(seed: u8) -> String {
        prikk_hash::to_hex(&Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
    }

    /// A format-9 repository holding `records` chain records, made as 0.62.0 makes one.
    fn format_9_with_chain(tag: &str, records: u8) -> (std::path::PathBuf, RepositoryLayout) {
        let root = unique_temp_dir(tag);
        let layout = RepositoryLayout::init_at_format(root.clone(), 9).unwrap();
        add_trusted_maintainer_at_setup(&layout, "root", &hex(1)).unwrap();
        for n in 0..records {
            add_trusted_maintainer(&layout, &format!("k{n}"), &hex(10 + n)).unwrap();
        }
        assert!(!layout.trust_anchor_container_path().exists());
        (root, layout)
    }

    /// **From 9 with a chain**: the anchor holds a record per chain record, equal to the witness's; the chain and the witness are byte for byte as they were; the marker is 10.
    #[test]
    fn upgrading_a_format_9_chain_writes_an_anchor_equal_to_the_witness() {
        let (root, layout) = format_9_with_chain("upgrade-anchor-chain", 3);
        let chain_before = std::fs::read(layout.trust_transitions_container_path()).unwrap();
        let witness_before = std::fs::read(layout.trust_witness_container_path()).unwrap();
        assert_eq!(
            upgrade_repository_format(&layout, passes).unwrap(),
            FormatUpgradeOutcome::Upgraded {
                from: 9,
                to: 10,
                wrote_unaccepted_log: false,
            }
        );
        let upgraded = RepositoryLayout::open(root.clone()).unwrap();
        assert_eq!(marker(&root), b"10\n");
        assert_eq!(
            std::fs::read(upgraded.trust_transitions_container_path()).unwrap(),
            chain_before
        );
        assert_eq!(
            std::fs::read(upgraded.trust_witness_container_path()).unwrap(),
            witness_before
        );
        let anchor = replay_anchor(&upgraded).unwrap();
        assert!(anchor.present);
        assert_eq!(
            anchor.replay.items,
            replay_witness(&upgraded).unwrap().items
        );
        assert_eq!(anchor.replay.items.len(), 3);
        assert!(derive_trust_set(&upgraded).is_ok());
        let _ = std::fs::remove_dir_all(root);
    }

    /// **A chain one record ahead of its witness (a killed trust writer's) is completed first**: the witness gets the record, and the anchor holds it too.
    #[test]
    fn a_chain_one_ahead_of_its_witness_is_completed_before_the_anchor_is_written() {
        let (root, layout) = format_9_with_chain("upgrade-anchor-one-ahead", 2);
        let witness = std::fs::read(layout.trust_witness_container_path()).unwrap();
        std::fs::write(
            layout.trust_witness_container_path(),
            &witness[..witness.len() / 2],
        )
        .unwrap();
        upgrade_repository_format(&layout, passes).unwrap();
        let upgraded = RepositoryLayout::open(root.clone()).unwrap();
        assert_eq!(
            std::fs::read(upgraded.trust_witness_container_path()).unwrap(),
            witness,
            "the witness is whole again"
        );
        assert_eq!(replay_anchor(&upgraded).unwrap().replay.items.len(), 2);
        assert!(derive_trust_set(&upgraded).is_ok());
        let _ = std::fs::remove_dir_all(root);
    }

    /// **A chain the derivation refuses is not upgraded**, and nothing is written: no anchor, and the marker is 9.
    #[test]
    fn a_broken_chain_is_refused_and_no_anchor_is_made_from_it() {
        let (root, layout) = format_9_with_chain("upgrade-anchor-broken", 2);
        // The chain cut by a whole record while the witness stands (a loss the format-9 rule names).
        let chain = std::fs::read(layout.trust_transitions_container_path()).unwrap();
        std::fs::write(
            layout.trust_transitions_container_path(),
            &chain[..chain.len() / 3],
        )
        .unwrap();
        let before = super::repository_bytes_of(&root).unwrap();
        let refused = upgrade_repository_format(&layout, passes);
        assert!(
            matches!(&refused, Err(error) if error.to_string().contains("the trust chain is damaged")),
            "{refused:?}"
        );
        assert_eq!(marker(&root), b"9\n");
        assert!(!layout.trust_anchor_container_path().exists());
        let after = super::repository_bytes_of(&root).unwrap();
        // (the verification the upgrade ran may write its cache, and nothing else)
        for (path, bytes) in &before {
            if !path.to_string_lossy().contains("/cache/") {
                assert_eq!(after.get(path), Some(bytes), "{path:?}");
            }
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// **The derivation is what refuses, not only the witness's check.** A damaged key container passes the witness's rule (the chain and its witness agree) and fails the
    /// derivation closed: the upgrade refuses it, writing no anchor, and the marker stays 9. (The red control removes the derivation from the seeding, and this turns red.)
    #[test]
    fn a_repository_whose_trust_does_not_derive_is_refused_before_any_anchor_is_made() {
        let (root, layout) = format_9_with_chain("upgrade-anchor-underivable", 2);
        let keys = layout.trust_dir().join("keys.container");
        let mut bytes = std::fs::read(&keys).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 0xff;
        std::fs::write(&keys, &bytes).unwrap();
        assert!(
            derive_trust_set(&layout).is_err(),
            "the premise: it does not derive"
        );
        let refused = upgrade_repository_format(&layout, passes);
        assert!(refused.is_err(), "{refused:?}");
        assert_eq!(marker(&root), b"9\n");
        assert!(!layout.trust_anchor_container_path().exists());
        let _ = std::fs::remove_dir_all(root);
    }

    /// **Kill rows.** After the anchor's rename and before the marker: a format-9 repository that holds an anchor file, which is ignored there; 0.62.0-shaped writers may append to
    /// the chain; the run again replaces the anchor whole from the witness and writes the marker.
    #[test]
    fn a_kill_after_the_anchor_and_before_the_marker_is_finished_by_a_run_again() {
        let (root, layout) = format_9_with_chain("upgrade-anchor-kill", 2);
        super::super::before_marker_write_for_test(|| panic!("killed before the marker"));
        let killed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            upgrade_repository_format(&layout, passes)
        }));
        assert!(killed.is_err());
        assert_eq!(marker(&root), b"9\n", "the marker is as it was");
        let held = RepositoryLayout::open(root.clone()).unwrap();
        assert!(held.trust_anchor_container_path().exists());
        assert_eq!(
            std::fs::read(held.trust_anchor_container_path())
                .unwrap()
                .len(),
            std::fs::read(held.trust_witness_container_path())
                .unwrap()
                .len(),
            "the anchor file holds the two records the witness holds"
        );
        // A format-9 writer appends: at format 9 the anchor is neither written nor read.
        add_trusted_maintainer(&held, "after-the-kill", &hex(70)).unwrap();
        assert_eq!(replay_transitions(&held).unwrap().items.len(), 3);
        assert_eq!(
            replay_anchor(&held).unwrap().replay.items.len(),
            0,
            "read as absent below format 10"
        );
        upgrade_repository_format(&layout, passes).unwrap();
        let upgraded = RepositoryLayout::open(root.clone()).unwrap();
        assert_eq!(marker(&root), b"10\n");
        assert_eq!(replay_anchor(&upgraded).unwrap().replay.items.len(), 3);
        assert!(derive_trust_set(&upgraded).is_ok());
        let _ = std::fs::remove_dir_all(root);
    }

    /// **Replaced, not appended to**: an anchor file left by anything else is overwritten by the run.
    #[test]
    fn an_anchor_file_that_is_already_there_is_replaced() {
        let (root, layout) = format_9_with_chain("upgrade-anchor-replaced", 1);
        std::fs::create_dir_all(layout.trust_anchor_dir()).unwrap();
        std::fs::write(
            layout.trust_anchor_container_path(),
            b"junk that is not a frame",
        )
        .unwrap();
        upgrade_repository_format(&layout, passes).unwrap();
        let upgraded = RepositoryLayout::open(root.clone()).unwrap();
        let anchor = replay_anchor(&upgraded).unwrap();
        assert_eq!(anchor.replay.items.len(), 1);
        assert_eq!(anchor.replay.trailing_partial_bytes, 0);
        assert!(derive_trust_set(&upgraded).is_ok());
        let _ = std::fs::remove_dir_all(root);
    }

    /// **A power cut during the marker's write (0.63.0 Series 2b B3, review F3):** the three bytes `10\n` are written over `9\n`, a file that grows from two bytes to three, and a
    /// power cut may persist the data without the new size: **the marker reads `10` with no newline**. That is a damaged marker; `format upgrade` restores it as 10 (the anchor
    /// is there, and is held to the chain first). `verify` passes, and the anchor is exactly what it was.
    #[test]
    fn a_marker_that_reads_10_without_its_newline_is_restored_as_10() {
        let (root, layout) = format_9_with_chain("upgrade-marker-no-newline", 2);
        upgrade_repository_format(&layout, passes).unwrap();
        assert_eq!(marker(&root), b"10\n");
        let anchor_before = std::fs::read(layout.trust_anchor_container_path()).unwrap();
        let chain_before = std::fs::read(layout.trust_transitions_container_path()).unwrap();
        std::fs::write(root.join(".prikk/FORMAT"), b"10").unwrap();

        let first =
            crate::format_upgrade::upgrade_repository_format_in(root.clone(), passes).unwrap();
        assert_eq!(
            first,
            FormatUpgradeOutcome::MarkerRestored {
                to: 10,
                anchor: None
            }
        );
        assert_eq!(marker(&root), b"10\n");

        let upgraded = RepositoryLayout::open(root.clone()).unwrap();
        assert!(passes(&crate::verify_repository(&upgraded).unwrap()).is_ok());
        assert_eq!(
            std::fs::read(upgraded.trust_anchor_container_path()).unwrap(),
            anchor_before,
            "the anchor is unchanged"
        );
        assert_eq!(
            std::fs::read(upgraded.trust_transitions_container_path()).unwrap(),
            chain_before
        );
        let _ = std::fs::remove_dir_all(root);
    }
}

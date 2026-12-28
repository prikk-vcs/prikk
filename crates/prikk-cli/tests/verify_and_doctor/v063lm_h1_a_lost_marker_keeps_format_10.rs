//! 0.63.0, the lost-marker series H1 (the external architect's reply to 068 §2), through the compiled binary: **a lost or damaged marker does not turn the anchor off.**
//!
//! Before: `format upgrade` over a lost marker wrote 9 whatever the repository held. At 9 the anchor is not read, so `trust/` restored from an older copy after it adopted a
//! removed key again with `verify` 0. Now it writes 10 where the chain's anchor is there, and 9 only where there is none, saying the limit.
//!
//! **Red control** (`.git-exclude/logs/release-0.63.0-lost-marker/h1-red.log`): the restore writing 9 where the anchor is there.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use super::v063s2a5_the_trust_anchor::{
    add, adopted_now, anchor, boundaries, chain, run, text, witness,
};
use super::v063s2b1_the_upgrade_holds_the_anchor::{
    assert_refused_naming_the_anchor, stored, the_anchor_an_upgrade_of_this_repository_writes,
};
use crate::support;

const TEN: &str = "so the format it should name is not known. The chain's anchor (.prikk/anchor/trust.container) is here, so the repository is now format 10";
const NINE: &str = "so the format it should name is not known. No chain anchor (.prikk/anchor/trust.container) is here, so the repository is now format 9";
const LIMIT: &str = "limit: a format-10 repository that lost its anchor as well as its marker also reads as format 9, and nothing here can tell them apart; from then on the anchor no longer protects it.";

fn marker(repo: &Path) -> PathBuf {
    repo.join(".prikk/FORMAT")
}

fn lose(repo: &Path) {
    std::fs::remove_file(marker(repo)).unwrap();
}

/// A repository at `format` with its root epoch (as `setup` writes it) and a sealed block.
fn with_a_block(tag: &str, format: u8) -> PathBuf {
    let repo = support::unique_repo(tag);
    if format == 10 {
        support::init(&repo);
    } else {
        support::init_at_format(&repo, format);
    }
    let layout = prikk_store::RepositoryLayout::open(repo.clone()).unwrap();
    prikk_store::add_trusted_maintainer_at_setup(
        &layout,
        support::MAINTAINER_KEY_ID,
        &support::maintainer_public_key_hex(),
    )
    .unwrap();
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    repo
}

fn remove(repo: &Path, id: &str) {
    support::ok(
        &run(repo, &["trust", "maintainer", "remove", "--key-id", id]),
        "remove",
    );
}

fn copy_trust(repo: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    std::fs::read_dir(repo.join(".prikk/trust"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .map(|path| (path.clone(), std::fs::read(&path).unwrap()))
        .collect()
}

fn restore_trust(repo: &Path, copy: &[(PathBuf, Vec<u8>)]) {
    std::fs::remove_dir_all(repo.join(".prikk/trust")).unwrap();
    std::fs::create_dir_all(repo.join(".prikk/trust")).unwrap();
    for (path, bytes) in copy {
        std::fs::write(path, bytes).unwrap();
    }
}

/// The external architect's order: `add K`, a copy of `trust/`, `remove K`.
fn with_a_removed_key(tag: &str) -> (PathBuf, Vec<(PathBuf, Vec<u8>)>) {
    let repo = with_a_block(tag, 10);
    support::ok(&add(&repo, "k", 0x31), "add k");
    let older = copy_trust(&repo);
    remove(&repo, "k");
    assert!(!adopted_now(&repo).unwrap().split(',').any(|id| id == "k"));
    (repo, older)
}

fn restore(repo: &Path, expected: &str) -> String {
    let refusal = run(repo, &["verify"]);
    assert_eq!(refusal.status.code(), Some(1), "{}", text(&refusal));
    assert!(
        text(&refusal).contains(
            "`prikk format upgrade` verifies the repository and writes format 9, format 10 where the chain's anchor (`.prikk/anchor/trust.container`) is there, format 11 where the chain holds a record that moves a retired key's point earlier, or format 12 where it holds a retirement of an AUTHOR key"
        ),
        "{}",
        text(&refusal)
    );
    let restored = run(repo, &["format", "upgrade"]);
    assert_eq!(restored.status.code(), Some(0), "{}", text(&restored));
    let said = text(&restored);
    assert!(said.contains(expected), "{said}");
    said
}

fn verifies(repo: &Path) {
    let verify = run(repo, &["verify"]);
    assert_eq!(verify.status.code(), Some(0), "{}", text(&verify));
}

/// **The marker lost, or damaged, then restored, then an older copy of `trust/`:** 10, and the older copy is `PRIKK-TRUST-CHAIN-BROKEN` to `verify`, the list and the writers.
#[test]
fn a_restored_repository_still_catches_an_older_trust() {
    for damaged in [false, true] {
        let (repo, older) = with_a_removed_key("lm-order");
        let anchor_before = std::fs::read(anchor(&repo)).unwrap();
        if damaged {
            std::fs::write(marker(&repo), b"1x\n").unwrap();
        } else {
            lose(&repo);
        }
        let said = restore(&repo, TEN);
        assert!(!said.contains("limit:"), "{said}");
        assert_eq!(std::fs::read(marker(&repo)).unwrap(), b"10\n");
        assert_eq!(
            std::fs::read(anchor(&repo)).unwrap(),
            anchor_before,
            "the anchor is kept as it was"
        );
        verifies(&repo);
        restore_trust(&repo, &older);
        let verify = run(&repo, &["verify"]);
        assert_eq!(verify.status.code(), Some(1), "{}", text(&verify));
        assert!(
            text(&verify).contains("PRIKK-TRUST-CHAIN-BROKEN"),
            "{}",
            text(&verify)
        );
        assert!(adopted_now(&repo).is_none(), "the list refuses");
        let before = stored(&repo);
        let writer = add(&repo, "later", 0x32);
        assert_eq!(writer.status.code(), Some(1), "{}", text(&writer));
        assert!(
            text(&writer).contains("the trust chain is damaged"),
            "{}",
            text(&writer)
        );
        assert!(stored(&repo) == before, "the writer wrote nothing");
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// **No anchor, no 10:** the marker and the anchor lost together read as 9, and the command says the limit.
#[test]
fn a_marker_and_an_anchor_lost_together_read_as_9_and_the_limit_is_said() {
    let (repo, _) = with_a_removed_key("lm-both");
    lose(&repo);
    std::fs::remove_file(anchor(&repo)).unwrap();
    let said = restore(&repo, NINE);
    assert!(said.contains(LIMIT), "{said}");
    assert_eq!(std::fs::read(marker(&repo)).unwrap(), b"9\n");
    verifies(&repo);
    // And the way back is the one the limit names.
    let upgraded = run(&repo, &["format", "upgrade"]);
    assert_eq!(upgraded.status.code(), Some(0), "{}", text(&upgraded));
    assert_eq!(std::fs::read(marker(&repo)).unwrap(), b"10\n");
    verifies(&repo);
    let _ = std::fs::remove_dir_all(repo);
}

/// **An empty anchor is an anchor** (`init` at 10, no chain record).
#[test]
fn an_empty_anchor_restores_as_10() {
    let repo = with_a_block("lm-empty", 10);
    assert_eq!(std::fs::read(anchor(&repo)).unwrap(), b"");
    lose(&repo);
    restore(&repo, TEN);
    assert_eq!(std::fs::read(marker(&repo)).unwrap(), b"10\n");
    verifies(&repo);
    let _ = std::fs::remove_dir_all(repo);
}

/// **An upgrade from 9 stopped after the anchor's rename, then the marker lost:** 10. With older writers' records after the stopped upgrade (the chain two ahead of the anchor,
/// which format 10 would call a loss), the restore brings the anchor level, and `verify` is 0.
#[test]
fn a_stopped_upgrades_anchor_restores_as_10_however_far_behind() {
    for older_writes in [0_u8, 1, 2] {
        let repo = with_a_block("lm-killed", 9);
        support::ok(&add(&repo, "first", 0x41), "add first");
        let held = the_anchor_an_upgrade_of_this_repository_writes(&repo);
        std::fs::create_dir_all(repo.join(".prikk/anchor")).unwrap();
        std::fs::write(anchor(&repo), &held).unwrap();
        for n in 0..older_writes {
            support::ok(&add(&repo, &format!("older-{n}"), 0x50 + n), "older write");
        }
        lose(&repo);
        restore(&repo, TEN);
        assert_eq!(std::fs::read(marker(&repo)).unwrap(), b"10\n");
        verifies(&repo);
        let records = boundaries(&std::fs::read(chain(&repo)).unwrap()).len();
        let anchored = boundaries(&std::fs::read(anchor(&repo)).unwrap()).len();
        // One behind is a state format 10 already accepts, and is left; more than one is brought level.
        let expected = if older_writes == 1 {
            records - 1
        } else {
            records
        };
        assert_eq!(anchored, expected, "older writes: {older_writes}");
        support::ok(&add(&repo, "after", 0x42), "a writer goes on");
        assert_eq!(
            std::fs::read(anchor(&repo)).unwrap().len(),
            std::fs::read(witness(&repo)).unwrap().len()
        );
        verifies(&repo);
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// **A torn tail on the witness or the anchor does not block the restore** (`doctor --repair-tails` cannot run without the marker), and is cut after it.
#[test]
fn a_torn_tail_beside_a_lost_marker_is_repaired_after_the_restore() {
    for (which, behind) in [(false, false), (true, false), (false, true), (true, true)] {
        let repo = with_a_block("lm-torn", 10);
        support::ok(&add(&repo, "one", 0x61), "add one");
        support::ok(&add(&repo, "two", 0x62), "add two");
        if behind {
            std::fs::write(anchor(&repo), b"").unwrap();
        }
        let path = if which { anchor(&repo) } else { witness(&repo) };
        let mut bytes = std::fs::read(&path).unwrap();
        let head = std::fs::read(witness(&repo)).unwrap()[..20].to_vec();
        bytes.extend_from_slice(&head);
        std::fs::write(&path, &bytes).unwrap();
        lose(&repo);
        restore(&repo, TEN);
        let repaired = run(&repo, &["doctor", "--repair-tails"]);
        assert_eq!(repaired.status.code(), Some(0), "{}", text(&repaired));
        verifies(&repo);
        support::ok(&add(&repo, "three", 0x63), "a writer goes on");
        verifies(&repo);
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// **What format 10 calls a loss is refused before the marker is written:** an anchor with a witness that is not there, and (Series 2b) a chain cut below the anchor.
#[test]
fn a_loss_format_10_would_name_is_refused_before_anything_is_written() {
    for cut in ["witness gone", "chain and witness cut"] {
        let repo = with_a_block("lm-refused", 10);
        support::ok(&add(&repo, "one", 0x71), "add one");
        if cut == "witness gone" {
            std::fs::remove_file(witness(&repo)).unwrap();
        } else {
            std::fs::remove_file(chain(&repo)).unwrap();
            std::fs::remove_file(witness(&repo)).unwrap();
        }
        lose(&repo);
        let before = stored(&repo);
        let refused = run(&repo, &["format", "upgrade"]);
        if cut == "witness gone" {
            assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
            assert!(
                text(&refused).contains("witness")
                    && text(&refused).contains("sound-copy sequence"),
                "{}",
                text(&refused)
            );
        } else {
            assert_refused_naming_the_anchor(&refused, cut);
        }
        assert!(!marker(&repo).exists(), "{cut}: no marker was written");
        assert!(stored(&repo) == before, "{cut}: nothing was written");
        let _ = std::fs::remove_dir_all(repo);
    }
}

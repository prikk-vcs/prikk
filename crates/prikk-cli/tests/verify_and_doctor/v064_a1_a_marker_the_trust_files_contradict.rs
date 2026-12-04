//! 0.64.0 A1, through the compiled binary: **below format 9 a chain, witness or anchor that holds anything means the marker is damaged.** No format below 9 writes them, so a
//! marker rewritten to 6, 7 or 8 over a newer repository was believed, and it read the policy snapshot instead of the chain: a key the chain had removed was adopted again with
//! `verify` and `doctor` at 0, and `format upgrade` from there wrote an empty anchor over the real one. Every command now refuses, and `format upgrade` restores the marker as it
//! restores a lost one. An empty witness or anchor (an upgrade stopped after writing them) is not a record.
//!
//! **Red control** (`.git-exclude/logs/0.64.0-series-1b/a1-red.log`): the marker's number read without the check.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::v063s2a5_the_trust_anchor::{
    add, adopted_now, anchor, chain, key_hex, run, text, witness,
};
use crate::support;

const CONTRADICTED: &str = "what no format below 9 writes, so the marker is damaged: `prikk format upgrade` verifies the repository";

fn set_marker(repo: &Path, number: u8) {
    std::fs::write(repo.join(".prikk/FORMAT"), format!("{number}\n")).unwrap();
}

fn remove(repo: &Path, id: &str) {
    support::ok(
        &run(repo, &["trust", "maintainer", "remove", "--key-id", id]),
        "remove",
    );
}

fn adopts(repo: &Path, id: &str) -> bool {
    adopted_now(repo)
        .expect("the list")
        .split(',')
        .any(|key| key == id)
}

/// Every file under `.prikk` but locks: what a refusal must leave as it was.
fn store(repo: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut stack = vec![repo.join(".prikk")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.to_string_lossy().contains("lock") {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else {
                files.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
    }
    files
}

fn every_command_refuses(repo: &Path, what: &str) {
    let before = store(repo);
    let key = key_hex(0x41);
    let commands: [&[&str]; 8] = [
        &["verify"],
        &["doctor"],
        &["status"],
        &["format", "show"],
        &["trust", "maintainer", "list"],
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            "z",
            "--public-key",
            &key,
        ],
        &["commit", "-m", "x"],
        &["init"],
    ];
    for args in commands {
        let out = run(repo, args);
        assert_eq!(
            out.status.code(),
            Some(1),
            "{what} {args:?}: {}",
            text(&out)
        );
        assert!(
            text(&out).contains(CONTRADICTED),
            "{what} {args:?}: {}",
            text(&out)
        );
    }
    assert_eq!(store(repo), before, "{what}: nothing written");
}

fn upgrade(repo: &Path) -> String {
    let out = run(repo, &["format", "upgrade"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    support::ok(&run(repo, &["verify"]), "verify after the restore");
    text(&out)
}

/// Format 10, a key added and removed, then the marker written by hand. Before, `format upgrade` from there wrote an empty anchor and left the repository broken.
#[test]
fn a_rewritten_marker_refuses_and_the_restore_keeps_the_anchor() {
    for number in [6u8, 7, 8] {
        let repo = support::unique_repo("v064-a1-f1");
        support::init(&repo);
        support::ok(&add(&repo, "kept", 0x21), "add");
        support::ok(&add(&repo, "removed", 0x22), "add");
        remove(&repo, "removed");
        let held = std::fs::read(anchor(&repo)).unwrap();
        set_marker(&repo, number);
        every_command_refuses(&repo, &format!("format {number}"));
        let said = upgrade(&repo);
        assert!(
            said.contains("so the repository is now format 10"),
            "{said}"
        );
        assert_eq!(std::fs::read(anchor(&repo)).unwrap(), held, "the anchor");
        assert!(adopts(&repo, "kept") && !adopts(&repo, "removed"));
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// A key adopted below 9 lives in the policy snapshot; removed at 10, it is gone from the chain only. A rewritten marker adopted it again, and nothing said so.
#[test]
fn a_key_the_chain_removed_is_not_adopted_by_a_rewritten_marker() {
    for number in [6u8, 7, 8] {
        let repo = support::unique_repo("v064-a1-f2");
        support::init_at_format(&repo, 8);
        support::ok(&add(&repo, "kept", 0x21), "add at 8");
        support::ok(&add(&repo, "removed", 0x22), "add at 8");
        support::ok(&run(&repo, &["format", "upgrade"]), "upgrade");
        remove(&repo, "removed");
        assert!(!adopts(&repo, "removed"));
        set_marker(&repo, number);
        every_command_refuses(&repo, &format!("format {number}"));
        upgrade(&repo);
        assert!(
            adopts(&repo, "kept") && !adopts(&repo, "removed"),
            "format {number}"
        );
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// The anchor gone and the chain cut as well: refused, and restored as 9 with the limit said (the marker and the anchor lost together).
#[test]
fn with_no_anchor_the_restore_writes_9_and_says_the_limit() {
    let repo = support::unique_repo("v064-a1-row");
    support::init(&repo);
    support::ok(&add(&repo, "kept", 0x21), "add");
    support::ok(&add(&repo, "removed", 0x22), "add");
    let (chain_before, witness_before) = (
        std::fs::read(chain(&repo)).unwrap(),
        std::fs::read(witness(&repo)).unwrap(),
    );
    remove(&repo, "removed");
    std::fs::write(chain(&repo), chain_before).unwrap();
    std::fs::write(witness(&repo), witness_before).unwrap();
    std::fs::remove_file(anchor(&repo)).unwrap();
    set_marker(&repo, 8);
    every_command_refuses(&repo, "no anchor");
    let said = upgrade(&repo);
    assert!(
        said.contains("so the repository is now format 9") && said.contains("limit:"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(repo);
}

/// An empty witness and anchor under 8 are what a stopped upgrade leaves: the repository reads as 8 and works; **one byte in any of the three is refused.**
#[test]
fn an_empty_file_is_no_record_and_one_byte_is() {
    let repo = support::unique_repo("v064-a1-empty");
    support::init_at_format(&repo, 8);
    support::ok(&add(&repo, "kept", 0x21), "add at 8");
    std::fs::create_dir_all(anchor(&repo).parent().unwrap()).unwrap();
    for file in [chain(&repo), witness(&repo), anchor(&repo)] {
        std::fs::write(file, b"").unwrap();
    }
    support::ok(&run(&repo, &["verify"]), "verify over empty files");
    let shown = run(&repo, &["format", "show"]);
    assert!(
        text(&shown).contains("format 8") || text(&shown).contains("format: 8"),
        "{}",
        text(&shown)
    );
    assert!(adopts(&repo, "kept"));
    for file in [chain(&repo), witness(&repo), anchor(&repo)] {
        std::fs::write(&file, b"x").unwrap();
        let out = run(&repo, &["verify"]);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out));
        assert!(text(&out).contains(CONTRADICTED), "{}", text(&out));
        std::fs::write(&file, b"").unwrap();
    }
    let _ = std::fs::remove_dir_all(repo);
}

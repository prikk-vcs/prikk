//! 0.64.0 A2, through the compiled binary: **at format 9, an anchor that is there is held by every reader**, as a prefix of the chain: `verify`, `doctor`, the trust list, `check`,
//! `export` and `import`, `seal` and every trust writer. A cut chain is `PRIKK-TRUST-CHAIN-BROKEN`. Until 0.64.0 only `format upgrade` held it, and the list printed a removed key.
//! The chain may be any number of records ahead: nothing at 9 adds to the anchor.
//!
//! **Red control** (`.git-exclude/logs/0.64.0-series-1b/a2-red.log`): the derivation made to hold no anchor at 9.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use super::v063s2a5_the_trust_anchor::{add, anchor, chain, key_hex, run, text, witness};
use crate::support;

/// Format 9 with the anchor a stopped upgrade or a rewritten marker leaves: `kept` and `gone` adopted, then `gone` removed. Also the chain and witness as they were before the removal.
fn nine_with_an_anchor(tag: &str) -> (PathBuf, Vec<u8>, Vec<u8>) {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::ok(&add(&repo, "kept", 0x31), "add");
    support::ok(&add(&repo, "gone", 0x32), "add");
    let before = (
        std::fs::read(chain(&repo)).unwrap(),
        std::fs::read(witness(&repo)).unwrap(),
    );
    support::ok(
        &run(
            &repo,
            &["trust", "maintainer", "remove", "--key-id", "gone"],
        ),
        "remove",
    );
    std::fs::write(repo.join(".prikk/FORMAT"), b"9\n").unwrap();
    (repo, before.0, before.1)
}

fn refused_as_broken(repo: &Path, args: &[&str]) {
    let out = run(repo, args);
    assert_eq!(out.status.code(), Some(1), "{args:?}: {}", text(&out));
    assert!(
        text(&out).contains("PRIKK-TRUST-CHAIN-BROKEN")
            || text(&out).contains("the trust chain is damaged"),
        "{args:?}: {}",
        text(&out)
    );
}

fn every_reader_and_writer_refuses(repo: &Path) {
    let key = key_hex(0x33);
    let record = repo.join("record.ptrust");
    let record = record.to_str().unwrap();
    let commands: [&[&str]; 9] = [
        &["verify"],
        &["doctor"],
        &["trust", "maintainer", "list"],
        &["trust", "maintainer", "check", "--key-id", "kept"],
        &["trust", "export", record],
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            "new",
            "--public-key",
            &key,
        ],
        &["trust", "maintainer", "remove", "--key-id", "kept"],
        &["trust", "maintainer", "retire", "--key-id", "kept"],
        &[
            "trust",
            "maintainer",
            "rotate",
            "--from",
            "kept",
            "--to",
            "new",
            "--public-key",
            &key,
        ],
    ];
    let before = (
        std::fs::read(chain(repo)).unwrap_or_default(),
        std::fs::read(witness(repo)).unwrap_or_default(),
    );
    for args in commands {
        refused_as_broken(repo, args);
    }
    assert_eq!(
        (
            std::fs::read(chain(repo)).unwrap_or_default(),
            std::fs::read(witness(repo)).unwrap_or_default()
        ),
        before,
        "nothing written"
    );
}

#[test]
fn a_cut_or_absent_chain_is_broken_for_every_reader_and_writer() {
    let (repo, chain_before, witness_before) = nine_with_an_anchor("v064-a2-cut");
    std::fs::write(chain(&repo), chain_before).unwrap();
    std::fs::write(witness(&repo), witness_before).unwrap();
    every_reader_and_writer_refuses(&repo);
    std::fs::remove_file(chain(&repo)).unwrap();
    std::fs::remove_file(witness(&repo)).unwrap();
    every_reader_and_writer_refuses(&repo);
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn a_record_of_the_anchor_that_does_not_read_is_broken() {
    let (repo, _, _) = nine_with_an_anchor("v064-a2-damaged");
    let mut bytes = std::fs::read(anchor(&repo)).unwrap();
    bytes[40] ^= 1;
    std::fs::write(anchor(&repo), bytes).unwrap();
    every_reader_and_writer_refuses(&repo);
    let _ = std::fs::remove_dir_all(repo);
}

/// The chain more than one record ahead (what writers at 9 leave), an empty anchor and a torn tail hold nothing the chain lacks: sound, and the writers go on.
#[test]
fn a_chain_ahead_of_the_anchor_is_sound_at_9() {
    for what in ["one record", "empty", "torn tail"] {
        let (repo, _, _) = nine_with_an_anchor("v064-a2-ahead");
        let bytes = std::fs::read(anchor(&repo)).unwrap();
        let one = bytes.len() / 3;
        let held = match what {
            "one record" => bytes[..one].to_vec(),
            "empty" => Vec::new(),
            _ => [&bytes[..], &bytes[..one / 2]].concat(),
        };
        std::fs::write(anchor(&repo), &held).unwrap();
        support::ok(&run(&repo, &["verify"]), what);
        support::ok(&run(&repo, &["doctor"]), what);
        support::ok(&add(&repo, "new", 0x34), what);
        assert_eq!(
            std::fs::read(anchor(&repo)).unwrap(),
            held,
            "{what}: nothing at 9 adds to it"
        );
        support::ok(&run(&repo, &["verify"]), what);
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// `trust import` writes into a repository without deriving its set, so it holds the anchor itself.
#[test]
fn trust_import_holds_the_anchor_before_it_writes() {
    let (source, _, _) = nine_with_an_anchor("v064-a2-source");
    let record = source.join("record.ptrust");
    let record = record.to_str().unwrap();
    std::fs::write(source.join(".prikk/FORMAT"), b"10\n").unwrap();
    support::ok(&run(&source, &["trust", "export", record]), "export");
    let stage = support::unique_repo("v064-a2-stage");
    support::init_at_format(&stage, 9);
    std::fs::create_dir_all(anchor(&stage).parent().unwrap()).unwrap();
    std::fs::copy(anchor(&source), anchor(&stage)).unwrap();
    refused_as_broken(&stage, &["trust", "import", record]);
    assert!(std::fs::read(chain(&stage)).unwrap_or_default().is_empty());
    std::fs::remove_file(anchor(&stage)).unwrap();
    support::ok(
        &run(&stage, &["trust", "import", record]),
        "import without it",
    );
    let _ = std::fs::remove_dir_all(source);
    let _ = std::fs::remove_dir_all(stage);
}

//! 0.63.0 Series 2c (review of Series 2b, F4), through the compiled binary: **each anchor check's tip comparison is held by a test.**
//!
//! Both checks compare, for every record the anchor holds, the chain's record at that place **and its tip**. Every other case in the suite shortens the chain, and a changed
//! byte of the anchor is caught earlier by the frame's checksum, so a check that compared lengths only would have passed all of them. Two reachable states need the tip:
//!
//! - **At format 10, the derivation:** two copies of one repository each add a different key; their chains are as long as each other and differ in the last record; the wrong
//!   copy's `trust/` is restored into the other.
//! - **At the upgrade, the held check:** a format-9 repository holds the anchor a killed upgrade left, `trust/` is restored older, and a format-9 writer adds a different key,
//!   so the chain is as long as the anchor and differs from it.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use super::v063s2a5_the_trust_anchor::{
    add, adopted_now, anchor, boundaries, chain, key_hex, run, text, the_repository, witness,
};
use super::v063s2b1_the_upgrade_holds_the_anchor::{
    assert_refused_naming_the_anchor, stored, the_anchor_an_upgrade_of_this_repository_writes,
};
use crate::support;

/// A new directory holding a whole copy of `repo`'s `.prikk`.
fn copy_of(repo: &Path, tag: &str) -> PathBuf {
    let copy = support::unique_repo(tag);
    let _ = std::fs::remove_dir_all(copy.join(".prikk"));
    let status = std::process::Command::new("cp")
        .arg("-a")
        .arg(repo.join(".prikk"))
        .arg(copy.join(".prikk"))
        .status()
        .unwrap();
    assert!(status.success());
    copy
}

fn replace_dir(from: &Path, over: &Path) {
    std::fs::remove_dir_all(over).unwrap();
    let status = std::process::Command::new("cp")
        .arg("-a")
        .arg(from)
        .arg(over)
        .status()
        .unwrap();
    assert!(status.success());
}

/// **C1: the derivation's tip.** One format-10 repository, copied whole into A and B. A adds `ka`, B adds `kb`: the chains are as long as each other and differ in their last
/// record. A's `trust/` is copied over B's (the wrong backup); the chain and the witness agree with each other, and B's anchor holds B's tip.
///
/// In B, `verify` fails with the anchor's sentence; the trust list refuses; **`ka` is never adopted.**
#[test]
fn a_chain_as_long_as_its_anchor_but_another_is_refused_at_format_10() {
    let base = the_repository("c1-base", 10);
    let a = copy_of(&base, "c1-a");
    let b = copy_of(&base, "c1-b");
    support::ok(&add(&a, "ka", 0x31), "A adds ka");
    support::ok(&add(&b, "kb", 0x32), "B adds kb");
    let (chain_a, chain_b) = (
        std::fs::read(chain(&a)).unwrap(),
        std::fs::read(chain(&b)).unwrap(),
    );
    assert_eq!(
        boundaries(&chain_a).len(),
        boundaries(&chain_b).len(),
        "the premise: the same length"
    );
    assert_ne!(chain_a, chain_b, "the premise: another last record");
    assert_eq!(
        run(&b, &["verify"]).status.code(),
        Some(0),
        "B is sound before the wrong copy comes in"
    );

    replace_dir(&a.join(".prikk/trust"), &b.join(".prikk/trust"));
    assert_eq!(std::fs::read(chain(&b)).unwrap(), chain_a);
    assert_eq!(
        std::fs::read(witness(&b)).unwrap(),
        std::fs::read(witness(&a)).unwrap(),
        "the chain and its witness agree: only the anchor can tell"
    );

    let verify = run(&b, &["verify"]);
    assert_eq!(verify.status.code(), Some(1), "{}", text(&verify));
    assert!(
        text(&verify).contains("PRIKK-TRUST-CHAIN-BROKEN"),
        "{}",
        text(&verify)
    );
    assert!(
        text(&verify).contains("is not the one its anchor recorded"),
        "{}",
        text(&verify)
    );
    let list = run(&b, &["trust", "maintainer", "list"]);
    assert_ne!(list.status.code(), Some(0), "{}", text(&list));
    assert!(!text(&list).contains("ka"), "{}", text(&list));
    assert!(adopted_now(&b).is_none(), "ka is never adopted in B");
    let _ = std::fs::remove_dir_all(a);
    let _ = std::fs::remove_dir_all(b);
    let _ = std::fs::remove_dir_all(base);
}

/// A format-9 repository built as `the_repository(…, 9)` builds one, and the `.prikk/trust` it held **one record before its last** (the copy a backup would hold).
fn format_9_repository_and_its_trust_one_record_earlier(tag: &str) -> (PathBuf, PathBuf) {
    let repo = support::unique_repo(tag);
    support::init_at_format(&repo, 9);
    let layout = prikk_store::RepositoryLayout::open(repo.clone()).unwrap();
    prikk_store::add_trusted_maintainer_at_setup(
        &layout,
        support::MAINTAINER_KEY_ID,
        &support::maintainer_public_key_hex(),
    )
    .unwrap();
    prikk_store::add_trusted_maintainer_at_setup(&layout, "first", &key_hex(0x11)).unwrap();
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    support::ok(&add(&repo, "second", 0x22), "add second");
    let earlier = repo.with_file_name(format!(
        "{}-trust-earlier",
        repo.file_name().unwrap().to_string_lossy()
    ));
    let _ = std::fs::remove_dir_all(&earlier);
    let status = std::process::Command::new("cp")
        .arg("-a")
        .arg(repo.join(".prikk/trust"))
        .arg(&earlier)
        .status()
        .unwrap();
    assert!(status.success());
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "retire",
                "--key-id",
                "first",
                "--reason",
                "key lost",
            ],
        ),
        "retire",
    );
    (repo, earlier)
}

/// **C2: the upgrade's tip (the held check).** A format-9 repository holds the anchor a killed upgrade leaves, at chain length *n*; `trust/` is restored from a copy at length
/// *n - 1*; a format-9 writer that does not read the anchor adds a key the original did not add: the chain is length *n* again and its record *n* differs from the anchor's.
///
/// `format upgrade`: refused, naming the anchor; **the marker stays `9`, and nothing is written.**
#[test]
fn a_chain_as_long_as_the_held_anchor_but_another_is_refused_by_the_upgrade() {
    let (repo, earlier) = format_9_repository_and_its_trust_one_record_earlier("c2");
    let whole_anchor = the_anchor_an_upgrade_of_this_repository_writes(&repo);
    std::fs::create_dir_all(repo.join(".prikk/anchor")).unwrap();
    std::fs::write(anchor(&repo), &whole_anchor).unwrap();
    let anchor_records = boundaries(&whole_anchor).len();
    assert_eq!(
        std::fs::read(repo.join(".prikk/FORMAT")).unwrap(),
        b"9\n",
        "the killed upgrade's state: the anchor there, the marker 9"
    );

    replace_dir(&earlier, &repo.join(".prikk/trust"));
    assert_eq!(
        boundaries(&std::fs::read(chain(&repo)).unwrap()).len(),
        anchor_records - 1
    );
    // A writer that does not read the anchor (0.62.0; since 0.64.0 this build holds it at 9 and would refuse here), stood in for by taking the file away around the append.
    std::fs::remove_file(anchor(&repo)).unwrap();
    support::ok(
        &add(&repo, "other", 0x41),
        "a format-9 writer adds a key the original did not",
    );
    std::fs::write(anchor(&repo), &whole_anchor).unwrap();
    assert_eq!(
        boundaries(&std::fs::read(chain(&repo)).unwrap()).len(),
        anchor_records,
        "the chain is as long as the anchor again"
    );

    let before = stored(&repo);
    let upgrade = run(&repo, &["format", "upgrade"]);
    assert_refused_naming_the_anchor(
        &upgrade,
        "9 -> 10 over another chain of the anchor's length",
    );
    assert!(
        text(&upgrade).contains("is not the one its anchor recorded"),
        "{}",
        text(&upgrade)
    );
    assert_eq!(std::fs::read(repo.join(".prikk/FORMAT")).unwrap(), b"9\n");
    assert!(stored(&repo) == before, "nothing was written");
    assert_eq!(
        std::fs::read(anchor(&repo)).unwrap(),
        whole_anchor,
        "the anchor is as it was"
    );
    let _ = std::fs::remove_dir_all(repo);
    let _ = std::fs::remove_dir_all(earlier);
}

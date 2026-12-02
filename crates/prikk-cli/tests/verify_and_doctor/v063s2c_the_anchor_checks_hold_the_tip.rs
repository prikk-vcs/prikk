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
    add, adopted_now, boundaries, chain, run, text, the_repository, witness,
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

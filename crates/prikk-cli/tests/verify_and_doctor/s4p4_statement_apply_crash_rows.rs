//! 0.61.0 Series 4 part 4: RFC 172 §4's four rows for **`trust apply`'s append**, each through the compiled binary. A statement's record is one append to `trust/transitions.container`.
//!
//! | killed | state | way out | held by |
//! |---|---|---|---|
//! | before the append | unchanged | repeat the command | the real-kill sweep (`trust_apply`: every ordinal) |
//! | inside the append | a torn tail | `apply` refuses naming `doctor --repair-tails`, which truncates it | [`a_torn_tail_is_refused_and_truncated_and_the_same_statement_then_applies`] |
//! | after the append | done | a repeat finds the statement's own record last and writes nothing | [`a_repeat_after_the_append_writes_nothing`], and the sweep |
//! | a damaged record inside the chain | `PRIKK-TRUST-CHAIN-BROKEN` | `apply` fails closed; nothing repairs it | [`a_damaged_chain_refuses_apply`] |
//!
//! **The sweep kills at a syscall boundary and never tears a write**, so the torn tail is planted here as bytes: a real frame of the statement's own record, cut.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;
use crate::support::json::parse;

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn container(repo: &Path) -> PathBuf {
    repo.join(".prikk/trust/transitions.container")
}

fn key_hex(seed: u8) -> String {
    support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
}

/// A repository with a sealed block, the fixed maintainer adopted, and a statement (made by it, in a directory that is no repository) adding `newcomer`.
fn repository_and_statement(tag: &str) -> (PathBuf, PathBuf) {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"hello\n", "genesis");
    let listed = run(&repo, &["trust", "maintainer", "list", "--format", "json"]);
    let doc = parse(&String::from_utf8_lossy(&listed.stdout));
    let tip = doc
        .get("for_a_statement")
        .get("trust_tip")
        .as_str()
        .to_string();
    let block = doc
        .get("for_a_statement")
        .get("in_history")
        .as_str()
        .to_string();
    let dir = support::unique_repo(&format!("{tag}-maker"));
    let file = dir.join("x.statement");
    let made = support::prikk(&dir)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args([
            "trust",
            "statement",
            "add",
            "--key-id",
            "newcomer",
            "--public-key",
            &key_hex(0x55),
            "--trust-tip",
            &tip,
            "--in-history",
            &block,
            "--out",
            file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    support::ok(&made, "statement");
    (repo, file)
}

fn apply(repo: &Path, file: &Path) -> Output {
    run(repo, &["trust", "apply", file.to_str().unwrap()])
}

/// **Inside the append: a torn tail.** `apply` refuses naming the offset and `doctor --repair-tails`, writing nothing; the repair truncates only the torn bytes; the same statement then applies.
#[test]
fn a_torn_tail_is_refused_and_truncated_and_the_same_statement_then_applies() {
    let (repo, file) = repository_and_statement("s4p4-torn");
    let sound = std::fs::read(container(&repo)).unwrap();
    // A real frame of the statement's own record, cut: apply it in a donor copy.
    let (donor, donor_file) = repository_and_statement("s4p4-torn-donor");
    support::ok(&apply(&donor, &donor_file), "the donor's apply");
    let donor_bytes = std::fs::read(container(&donor)).unwrap();
    let last = &donor_bytes[sound.len()..];
    let mut torn = sound.clone();
    torn.extend_from_slice(&last[..last.len() / 2]);
    std::fs::write(container(&repo), &torn).unwrap();
    let refused = apply(&repo, &file);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    let said = text(&refused);
    assert!(
        said.contains("the trust chain has an incomplete tail"),
        "{said}"
    );
    assert!(said.contains("prikk doctor --repair-tails"), "{said}");
    assert!(said.contains("nothing was applied"), "{said}");
    assert_eq!(
        std::fs::read(container(&repo)).unwrap(),
        torn,
        "a refusal writes nothing"
    );
    support::ok(&run(&repo, &["doctor", "--repair-tails"]), "repair");
    assert_eq!(
        std::fs::read(container(&repo)).unwrap(),
        sound,
        "only the torn bytes were cut"
    );
    support::ok(&apply(&repo, &file), "the same statement, after the repair");
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(0));
}

/// **After the append: done.** A repeat finds the statement's own record last and writes nothing.
#[test]
fn a_repeat_after_the_append_writes_nothing() {
    let (repo, file) = repository_and_statement("s4p4-repeat");
    support::ok(&apply(&repo, &file), "apply");
    let after = std::fs::read(container(&repo)).unwrap();
    let again = apply(&repo, &file);
    support::ok(&again, "the repeat");
    assert!(text(&again).contains("already applied"), "{}", text(&again));
    assert_eq!(
        std::fs::read(container(&repo)).unwrap(),
        after,
        "a repeat writes nothing"
    );
}

/// **A damaged record inside the chain**: `apply` fails closed, naming the sound-copy sequence, and writes nothing.
#[test]
fn a_damaged_chain_refuses_apply() {
    let (repo, file) = repository_and_statement("s4p4-damaged");
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "extra",
                "--public-key",
                &key_hex(0x56),
            ],
        ),
        "a later transition (so a sound frame follows the damage)",
    );
    // The statement was made for the tip before `extra`; make a fresh one is not needed: the damage is refused before the tip is read.
    let mut bytes = std::fs::read(container(&repo)).unwrap();
    bytes[60] ^= 0xFF;
    std::fs::write(container(&repo), &bytes).unwrap();
    let before = support::store_bytes(&repo);
    let refused = apply(&repo, &file);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(
        text(&refused).contains("the trust chain is damaged"),
        "{}",
        text(&refused)
    );
    assert!(
        text(&refused).contains("sound-copy sequence"),
        "{}",
        text(&refused)
    );
    assert!(support::store_bytes(&repo) == before, "nothing was written");
}

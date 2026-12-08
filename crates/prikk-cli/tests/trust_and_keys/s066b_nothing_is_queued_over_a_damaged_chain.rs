//! 0.66.0 Series 4b (owner ruling Q3), through the compiled binary: **`commit` and `rollback-draft --append-inverse` refuse on a damaged
//! trust chain**, in `seal`'s own sentence, writing nothing, and the file stays in the worktree. Through 0.65.0 both queued a patch that
//! `seal` then refused. **The chain only:** a damaged policy container does not stop a commit.
//!
//! **Red controls:** remove `ensure_trust_chain_sound` from either writer; let a damaged policy or key container end the gate before the chain
//! is judged, and `a_damaged_chain_refuses_whatever_else_is_damaged` goes red.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

const SENTENCE: &str = "no writer trusts a damaged chain, and nothing repairs one automatically";

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

/// One sealed block, and a chain of two records (a key adopted, then retired).
fn repository(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
    let ops =
        support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[0x22; 32]).public_key_bytes());
    for args in [
        &["add", "--key-id", "ops", "--public-key", ops.as_str()][..],
        &["retire", "--key-id", "ops"][..],
    ] {
        support::ok(
            &support::prikk(&repo)
                .args(["trust", "maintainer"])
                .args(args)
                .output()
                .unwrap(),
            "trust maintainer",
        );
    }
    repo
}

fn commit(repo: &Path) -> Output {
    std::fs::write(repo.join("b.txt"), b"b\n").unwrap();
    support::commit(repo, "heads/main", "two")
}

fn cut(path: &Path) {
    let bytes = std::fs::read(path).unwrap();
    std::fs::write(path, &bytes[..40]).unwrap();
}

fn flip_a_byte(path: &Path) {
    let mut bytes = std::fs::read(path).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xff;
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn commit_and_rollback_draft_refuse_on_a_damaged_chain_and_write_nothing() {
    type Damage = fn(&Path);
    for (name, damage) in [("cut", cut as Damage), ("flipped", flip_a_byte as Damage)] {
        let repo = repository(&format!("s066b-chain-{name}"));
        damage(&repo.join(".prikk/trust/transitions.container"));

        std::fs::write(repo.join("b.txt"), b"b\n").unwrap();
        let before = support::store_bytes(&repo);
        for output in [
            commit(&repo),
            support::prikk(&repo)
                .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
                .env(
                    "PRIKK_AUTHOR_SEED_FILE",
                    support::seed_file(support::AUTHOR_SEED_HEX),
                )
                .args(["rollback-draft", "--append-inverse", "-m", "undo"])
                .output()
                .unwrap(),
        ] {
            assert_eq!(output.status.code(), Some(1), "{name}: {}", stderr(&output));
            let said = stderr(&output);
            assert!(
                said.contains("integrity error: the trust chain is damaged (")
                    && said.contains(SENTENCE),
                "{name}: {said}"
            );
        }
        assert_eq!(
            support::store_bytes(&repo),
            before,
            "{name}: a refusal writes nothing"
        );
        assert_eq!(std::fs::read(repo.join("b.txt")).unwrap(), b"b\n");
        let _ = std::fs::remove_dir_all(&repo);
    }
}

/// The ruling is the chain only: a damaged policy container does not stop a commit, as before.
#[test]
fn a_damaged_policy_container_does_not_stop_a_commit() {
    // `setup` writes a policy snapshot; `init` followed by `add` keeps the keys in the chain alone.
    let repo = support::unique_repo("s066b-policy");
    support::ok(
        &support::prikk(&repo).arg("setup").output().unwrap(),
        "setup",
    );
    let policy = repo.join(".prikk/trust/policy-a.container");
    flip_a_byte(&policy);
    let verified = support::verify(&repo);
    assert_ne!(
        verified.status.code(),
        Some(0),
        "the fixture's policy must be damaged"
    );
    let output = commit(&repo);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let _ = std::fs::remove_dir_all(&repo);
}

/// `setup` (a policy snapshot and a key container), one sealed block, and a chain of two records over them.
fn with_policy_and_chain(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::ok(
        &support::prikk(&repo).arg("setup").output().unwrap(),
        "setup",
    );
    std::fs::write(repo.join("a.txt"), b"a\n").unwrap();
    for args in [
        &["commit", "-m", "one"][..],
        &["seal", "--allow-no-audit"][..],
    ] {
        support::ok(
            &support::prikk(&repo).args(args).output().unwrap(),
            "commit and seal",
        );
    }
    let ops =
        support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[0x22; 32]).public_key_bytes());
    for args in [
        &["add", "--key-id", "ops", "--public-key", ops.as_str()][..],
        &["retire", "--key-id", "ops"][..],
    ] {
        support::ok(
            &support::prikk(&repo)
                .args(["trust", "maintainer"])
                .args(args)
                .output()
                .unwrap(),
            "trust maintainer",
        );
    }
    repo
}

type Damage = fn(&Path);

fn shorten(path: &Path) {
    let bytes = std::fs::read(path).unwrap();
    std::fs::write(path, &bytes[..bytes.len() - 5]).unwrap();
}

fn empty(path: &Path) {
    std::fs::write(path, b"").unwrap();
}

const OTHERS: [(&str, &str, Damage); 5] = [
    ("policy-flipped", "policy-a.container", flip_a_byte),
    ("policy-cut", "policy-a.container", shorten),
    ("policy-emptied", "policy-a.container", empty),
    ("keys-flipped", "keys.container", flip_a_byte),
    ("keys-cut", "keys.container", shorten),
];

/// The ruling is the chain only: damage to the policy or key container, alone, stops no commit, in a repository with a chain too.
#[test]
fn a_damaged_policy_or_key_container_alone_does_not_stop_a_commit_over_a_chain() {
    for (name, file, damage) in OTHERS {
        let repo = with_policy_and_chain(&format!("s066b-alone-{name}"));
        damage(&repo.join(".prikk/trust").join(file));
        assert_ne!(
            support::verify(&repo).status.code(),
            Some(0),
            "{name}: the fixture must be damaged"
        );
        std::fs::write(repo.join("b.txt"), b"b\n").unwrap();
        let output = support::prikk(&repo)
            .args(["commit", "-m", "two"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0), "{name}: {}", stderr(&output));
        let _ = std::fs::remove_dir_all(&repo);
    }
}

/// **A second defect does not hide the first.**
#[test]
fn a_damaged_chain_refuses_whatever_else_is_damaged() {
    for (chain, damage_chain) in [("cut", cut as Damage), ("flipped", flip_a_byte)] {
        for (name, file, damage) in OTHERS {
            let repo = with_policy_and_chain(&format!("s066b-both-{chain}-{name}"));
            damage_chain(&repo.join(".prikk/trust/transitions.container"));
            damage(&repo.join(".prikk/trust").join(file));
            std::fs::write(repo.join("b.txt"), b"b\n").unwrap();
            let before = support::store_bytes(&repo);
            for args in [
                &["commit", "-m", "two"][..],
                &["rollback-draft", "--append-inverse", "-m", "undo"][..],
            ] {
                let output = support::prikk(&repo).args(args).output().unwrap();
                let said = stderr(&output);
                assert_eq!(output.status.code(), Some(1), "{chain}+{name}: {said}");
                assert!(
                    said.contains("integrity error: the trust chain is damaged (")
                        && said.contains(SENTENCE),
                    "{chain}+{name} {args:?}: {said}"
                );
            }
            assert_eq!(support::store_bytes(&repo), before, "{chain}+{name}");
            let _ = std::fs::remove_dir_all(&repo);
        }
    }
}

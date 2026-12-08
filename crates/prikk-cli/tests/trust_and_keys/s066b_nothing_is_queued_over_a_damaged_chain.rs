//! 0.66.0 Series 4b (owner ruling Q3), through the compiled binary: **`commit` and `rollback-draft --append-inverse` refuse on a damaged
//! trust chain**, in `seal`'s own sentence, writing nothing, and the file stays in the worktree. Through 0.65.0 both queued a patch that
//! `seal` then refused. **The chain only:** a damaged policy container does not stop a commit.
//!
//! **Red control:** remove `ensure_trust_chain_sound` from either writer.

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

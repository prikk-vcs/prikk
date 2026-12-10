//! 0.67.0 fix round 1 F3: **a departure plan derives the trust set once.** `plan_departure` (`trust maintainer remove --plan-only`, `retire
//! --plan-only`, `rotate --plan-only`) derived the set to check the key, then loaded the policy, which derived it again. It takes no lock, so a
//! trust change between the two made a plan of two states: the key checked in the state before, the policy of the state after.
//!
//! The window is held open by `PRIKK_TEST_PAUSE_AFTER_DEPARTURE_DERIVED` (a `test-support` hook, in no shipped build), right after the plan's
//! derivation; the maintainer key the plan is about is removed in the pause. **Red control** (the report): the second load restored, and the plan
//! counts nothing (the policy it judged by had no such key).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Child, Output, Stdio};
use std::time::{Duration, Instant};

use crate::support;

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn key_hex(seed: u8) -> String {
    support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
}

/// Two blocks sealed by the maintainer, and a second key adopted beside it (so the maintainer is not the last key).
fn the_repository(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
    support::generation(&repo, "heads/main", "b.txt", b"b\n", "two");
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "second",
                "--public-key",
                &key_hex(0x22),
            ],
        ),
        "add second",
    );
    repo
}

fn plan_args() -> [&'static str; 6] {
    [
        "trust",
        "maintainer",
        "remove",
        "--key-id",
        support::MAINTAINER_KEY_ID,
        "--plan-only",
    ]
}

#[test]
fn a_plan_is_of_one_trust_state() {
    let repo = the_repository("v067f-plan");
    let alone = run(&repo, &plan_args());
    support::ok(&alone, "the plan alone");
    let alone = String::from_utf8_lossy(&alone.stdout).to_string();
    assert!(
        alone.contains("block"),
        "the plan alone counts the blocks: {alone}"
    );

    let go = std::env::temp_dir().join(format!("v067f-go-{}", support::unique_suffix()));
    let mut waiting = go.clone().into_os_string();
    waiting.push(".waiting");
    let waiting = PathBuf::from(waiting);
    let child: Child = support::prikk(&repo)
        .env("PRIKK_TEST_PAUSE_AFTER_DEPARTURE_DERIVED", &go)
        .args(plan_args())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while !waiting.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the plan never reached its pause"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "remove",
                "--key-id",
                support::MAINTAINER_KEY_ID,
            ],
        ),
        "the removal, in the pause",
    );
    std::fs::write(&go, b"go").unwrap();
    let beside = child.wait_with_output().unwrap();
    let _ = std::fs::remove_file(&go);
    let _ = std::fs::remove_file(&waiting);
    support::ok(&beside, "the plan beside the removal");
    assert_eq!(
        String::from_utf8_lossy(&beside.stdout),
        alone,
        "the plan is of the state it derived, as it is alone"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

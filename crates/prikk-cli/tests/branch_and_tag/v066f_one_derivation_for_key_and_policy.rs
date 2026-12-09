//! 0.66.0 candidate fix 3 (F1, the external architect's reply 082 §2): **the history cache's key and the policy a judgement is made under come from
//! one derivation of the trust set.**
//!
//! Before the fix `judge_all` took the key from one derivation and the verifier read the policy later, lazily, from a second. `tag create` and
//! `sync adopt-tag` hold no active lock across them, so a trust change could land between: a judgement made under {one, two} was kept under {one}'s
//! key. On format 8 a set's key comes back after "add two, remove two", so once two was removed again the cache **granted** what {one} refuses.
//!
//! The window is held open deterministically: `PRIKK_TEST_PAUSE_AFTER_TRUST_DERIVED` (a `test-support` hook, in no shipped build) stops the
//! judgement right after its derivation, and the trust change runs then.
//!
//! **Red control:** the key from `derive_trust_set` and the verifier back on `load_maintainer_trust_policy` (the hook kept after the key's
//! derivation): both tests go red.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Child, Output, Stdio};
use std::time::{Duration, Instant};

use super::v065s3_branch_reopen::{
    SEED_ONE, adopt, commit_on_main, ok, one, prikk, seal_main, stderr, unique_repo,
};
use crate::support;

const SEED_TWO: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const KEPT: &str = ".prikk/cache/trusted-history.v1";

/// Format 8. `heads/main`: a block by key one, a block by key two, a block by key one. Key two is adopted when `two_adopted`.
fn format_8_with_a_middle_by_key_two(tag: &str, two_adopted: bool) -> PathBuf {
    let repo = unique_repo(tag);
    ok(
        &prikk(&repo)
            .args(["init", "--repository-format", "8"])
            .output()
            .unwrap(),
        "init at format 8",
    );
    adopt(&repo, "key-one", SEED_ONE);
    commit_on_main(&repo, "one\n");
    seal_main(&repo, "key-one", SEED_ONE);
    adopt(&repo, "key-two", SEED_TWO);
    commit_on_main(&repo, "two\n");
    seal_main(&repo, "key-two", SEED_TWO);
    commit_on_main(&repo, "three\n");
    seal_main(&repo, "key-one", SEED_ONE);
    if !two_adopted {
        remove_two(&repo);
    }
    repo
}

fn remove_two(repo: &Path) {
    ok(
        &one(
            repo,
            &["trust", "maintainer", "remove", "--key-id", "key-two"],
        ),
        "remove key two",
    );
}

/// `tag create <name> --target heads/main`, stopped right after the judgement derived the trust set.
fn paused_tag_create(repo: &Path, name: &str) -> (Child, PathBuf) {
    let go = std::env::temp_dir().join(format!("v066f-go-{}", support::unique_suffix()));
    let mut waiting = go.clone().into_os_string();
    waiting.push(".waiting");
    let waiting = PathBuf::from(waiting);
    let child = prikk(repo)
        .env("PRIKK_TEST_PAUSE_AFTER_TRUST_DERIVED", &go)
        .env("PRIKK_MAINTAINER_KEY_ID", "key-one")
        .env("PRIKK_MAINTAINER_SEED_FILE", support::seed_file(SEED_ONE))
        .args(["tag", "create", name, "--target", "heads/main"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while !waiting.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the tag create never reached the pause"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    (child, go)
}

fn resume(child: Child, go: &Path) -> Output {
    std::fs::write(go, b"go").unwrap();
    child.wait_with_output().unwrap()
}

fn tag_create(repo: &Path, name: &str) -> Output {
    one(repo, &["tag", "create", name, "--target", "heads/main"])
}

/// The property: **the cache changes no answer.** The same writer, with the cache file and then without it, answers the same.
fn cache_changes_no_answer(repo: &Path, label: &str) -> Option<i32> {
    let with_cache = tag_create(repo, &format!("tags/{label}-with"))
        .status
        .code();
    let _ = std::fs::remove_file(repo.join(KEPT));
    let without = tag_create(repo, &format!("tags/{label}-without"))
        .status
        .code();
    assert_eq!(
        with_cache, without,
        "{label}: the cache changed the answer (with it {with_cache:?}, judged afresh {without:?})"
    );
    without
}

/// **The grant, reproduced and closed:** add key two while a judgement under {one} is paused, then remove it again. A later judgement under {one}
/// refuses: `tag create`, and `branch create --from`. Perturb: the policy read lazily after the key's derivation: the later ones exit 0.
#[test]
fn a_trust_change_beside_a_judgement_does_not_let_the_cache_grant_on_format_8() {
    let repo = format_8_with_a_middle_by_key_two("v066f-grant", false);
    let refused = tag_create(&repo, "tags/before");
    assert_eq!(refused.status.code(), Some(1), "{}", stderr(&refused));

    let (child, go) = paused_tag_create(&repo, "tags/paused");
    adopt(&repo, "key-two", SEED_TWO);
    let paused = resume(child, &go);
    remove_two(&repo);
    // Judged under {one}, the set its key was derived from: it refuses too.
    assert_eq!(paused.status.code(), Some(1), "{}", stderr(&paused));

    let after = tag_create(&repo, "tags/after");
    assert_eq!(
        after.status.code(),
        Some(1),
        "a later tag create under {{one}} must refuse: {}",
        stderr(&after)
    );
    assert!(
        stderr(&after).contains("holds records this repository does not trust"),
        "{}",
        stderr(&after)
    );
    let branch = one(
        &repo,
        &["branch", "create", "heads/b", "--from", "heads/main"],
    );
    assert_eq!(branch.status.code(), Some(1), "{}", stderr(&branch));
    assert_eq!(super::v065s3_branch_reopen::verify_exit(&repo), Some(1));
    let _ = std::fs::remove_dir_all(&repo);
}

/// **What is kept under a key was judged under that key's policy**, both ways round: a change that lands during a judgement leaves no set, reached
/// later, in which the cache answers otherwise than a judgement made afresh. Perturb: as above: the first comparison differs (0 with the cache, 1
/// afresh).
#[test]
fn what_is_kept_under_a_key_was_judged_under_that_keys_policy() {
    // Two added while a judgement under {one} is paused, then removed.
    let repo = format_8_with_a_middle_by_key_two("v066f-property-add", false);
    let (child, go) = paused_tag_create(&repo, "tags/paused");
    adopt(&repo, "key-two", SEED_TWO);
    let _ = resume(child, &go);
    remove_two(&repo);
    assert_eq!(cache_changes_no_answer(&repo, "one-a"), Some(1));
    adopt(&repo, "key-two", SEED_TWO);
    assert_eq!(cache_changes_no_answer(&repo, "both-a"), Some(0));
    remove_two(&repo);
    assert_eq!(cache_changes_no_answer(&repo, "one-b"), Some(1));
    let _ = std::fs::remove_dir_all(&repo);

    // Two removed while a judgement under {one, two} is paused, then added back.
    let repo = format_8_with_a_middle_by_key_two("v066f-property-remove", true);
    let (child, go) = paused_tag_create(&repo, "tags/paused");
    remove_two(&repo);
    let _ = resume(child, &go);
    assert_eq!(cache_changes_no_answer(&repo, "one-c"), Some(1));
    adopt(&repo, "key-two", SEED_TWO);
    assert_eq!(cache_changes_no_answer(&repo, "both-c"), Some(0));
    let _ = std::fs::remove_dir_all(&repo);
}

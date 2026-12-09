//! 0.66.0 candidate fix 2 (D1): **`tag create` and `sync adopt-tag` take the active lock after publishing only if it is free, and never wait for it.**
//!
//! The tag's history judgement is kept after the tag is published, under the active lock, so that the next writer need not judge again. A
//! lock that is taken costs that one judgement later; it must not cost the command a wait, nor a word. Before this fix the keep went through
//! the waiting acquire: beside a writer that appears to be running, the tag was created, the command then stalled up to the bound (5 s by
//! default), printed *"waiting for the active lock held by pid …; giving up after 5 s"*, and exited 0.
//!
//! The holder is a real `sleep` process whose lock body is written by `prikk-store` as a running command writes it (the pattern of
//! `p5b3b_a_live_holder_is_waited_for`): the judge says "appears running", which is the only holder a wait applies to. **A lock this test's own
//! process holds is refused at once and would show nothing**, which is why the earlier tests passed. Each test sets the wait to the default (5),
//! because the harness sets it to 0 for every `prikk` it starts.
//!
//! **Red control:** `Judged::published_unlocked` back on `ActiveLock::acquire`: both tests below go red (about 5 s, and the *waiting for* line).
//! Linux and macOS only (the liveness judge reads `/proc` or `ps`).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output};
use std::time::{Duration, Instant};

use super::rfc117_stage3_tag_travel_cli::tag_received_and_sealed;
use crate::support;

const KEPT: &str = ".prikk/cache/trusted-history.v1";

fn active_lock(repo: &Path) -> PathBuf {
    repo.join(".prikk/active/default/active.lock")
}

/// A live process that is not this one, holding the active lock the way a running writer does.
fn hold_the_active_lock(repo: &Path) -> (Child, String) {
    let child = Command::new("sleep").arg("60").spawn().unwrap();
    let body = prikk_store::lock_body_naming_running_process_for_test("active", child.id());
    std::fs::write(active_lock(repo), &body).unwrap();
    (child, body)
}

fn release(mut holder: Child, repo: &Path) {
    let _ = holder.kill();
    let _ = holder.wait();
    let _ = std::fs::remove_file(active_lock(repo));
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn timed(command: &mut Command) -> (Output, Duration) {
    let started = Instant::now();
    let output = command.output().unwrap();
    (output, started.elapsed())
}

fn tag_create(repo: &Path, name: &str) -> Command {
    let mut command = support::prikk(repo);
    command
        .env("PRIKK_LOCK_WAIT_SECONDS", "5")
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["tag", "create", name, "--target", "heads/main"]);
    command
}

/// What a user must see of a command that was not asked to wait: nothing about a lock. A repository whose judgement is not kept yet says,
/// before it judges, the one line `history_gate` always says (it is about the history, not the lock); no other line may be there.
fn assert_no_word_about_a_lock(output: &Output) {
    let text = stderr(output);
    for line in text.lines() {
        assert!(
            line.starts_with("note: judging the whole history this write builds on"),
            "a line that is neither the judgement's note nor silence: {text}"
        );
    }
    assert!(!text.contains("waiting for"), "{text}");
    assert!(!text.contains("giving up"), "{text}");
    assert!(!text.contains("PRIKK_LOCK_WAIT_SECONDS"), "{text}");
}

/// **`tag create` beside a running writer:** the tag exists, the command ends at once with exit 0 and no word about a lock, the holder's
/// lock is as it was (not taken, not removed), and nothing was kept. Without a holder the same command keeps the judgement. Perturb:
/// `published_unlocked` on the waiting acquire: it runs to the bound and prints the line.
#[test]
fn tag_create_beside_a_running_writer_does_not_wait() {
    let repo = support::unique_repo("v066e-tag-create");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "c1");

    // The control that can fail the other way: with the lock free, the judgement is kept.
    support::ok(
        &tag_create(&repo, "tags/free").output().unwrap(),
        "tag create, lock free",
    );
    assert!(
        repo.join(KEPT).is_file(),
        "with the lock free the judgement is kept"
    );
    std::fs::remove_file(repo.join(KEPT)).unwrap();

    let (holder, body) = hold_the_active_lock(&repo);
    let (output, took) = timed(&mut tag_create(&repo, "tags/held"));
    support::ok(&output, "tag create beside a running writer");
    assert_no_word_about_a_lock(&output);
    assert!(
        took < Duration::from_secs(1),
        "ended at once, not at the wait's bound: {took:?}"
    );
    assert_eq!(
        std::fs::read_to_string(active_lock(&repo)).unwrap(),
        body,
        "the holder's lock is untouched"
    );
    assert!(
        !repo.join(KEPT).exists(),
        "a lock that is taken keeps nothing"
    );
    release(holder, &repo);

    let listing = support::prikk(&repo)
        .args(["tag", "list"])
        .output()
        .unwrap();
    support::ok(&listing, "tag list");
    assert!(
        String::from_utf8_lossy(&listing.stdout).contains("tags/held"),
        "the tag exists"
    );
    assert_eq!(support::verify(&repo).status.code(), Some(0));
    let _ = std::fs::remove_dir_all(&repo);
}

/// **`sync adopt-tag` beside a running writer**, the same: the tag is adopted, at once, with no word about a lock.
#[test]
fn sync_adopt_tag_beside_a_running_writer_does_not_wait() {
    let (repo_a, repo_b) = tag_received_and_sealed();
    let (holder, body) = hold_the_active_lock(&repo_b);
    let mut adopt = support::prikk(&repo_b);
    adopt
        .env("PRIKK_LOCK_WAIT_SECONDS", "5")
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["sync", "adopt-tag", "tags/v1"]);
    let (output, took) = timed(&mut adopt);
    support::ok(&output, "sync adopt-tag beside a running writer");
    assert!(
        took < Duration::from_secs(1),
        "ended at once, not at the wait's bound: {took:?}"
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("adopted tag tags/v1"));
    assert_no_word_about_a_lock(&output);
    assert_eq!(
        std::fs::read_to_string(active_lock(&repo_b)).unwrap(),
        body,
        "the holder's lock is untouched"
    );
    release(holder, &repo_b);

    let listing = support::prikk(&repo_b)
        .args(["tag", "list"])
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&listing.stdout).contains("tags/v1 "),
        "the tag exists"
    );
    assert_eq!(support::verify(&repo_b).status.code(), Some(0));
    let _ = std::fs::remove_dir_all(&repo_a);
    let _ = std::fs::remove_dir_all(&repo_b);
}

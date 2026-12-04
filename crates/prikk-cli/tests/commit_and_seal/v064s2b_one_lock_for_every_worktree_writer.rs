//! 0.64.0 Series 2b: **one lock for every worktree writer.** `checkout --patch-materialize[-delete]` took no lock, `mv` renamed before it took one,
//! and `branch close` held none: a `commit` running beside a checkout recorded the other branch's files and deletions as the user's, on the current
//! branch, and sealed them with `verify` silent. Each now takes the one active lock before its first read it acts on.
//!
//! The held lock stands for the other writer. Where its holder is a lock body no running process owns, a taker is refused at once (every platform);
//! where it must be seen **waiting**, the holder is a live `sleep` process, as `p5b3b_a_live_holder_is_waited_for` does it.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

fn active_lock(repo: &Path) -> PathBuf {
    repo.join(".prikk/active/default/active.lock")
}

/// `heads/main`: `a.txt`, `d.txt`. `heads/other`: `d.txt` deleted, `e.txt` added. The worktree and the pointer are on `main`, clean.
fn two_branches(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    std::fs::write(repo.join("a.txt"), "a\n").unwrap();
    support::generation(&repo, "heads/main", "d.txt", b"d\n", "base");
    support::ok(
        &support::branch_create(&repo, "heads/other", "heads/main"),
        "branch create",
    );
    run_ok(&repo, &["branch", "switch", "heads/other"]);
    std::fs::remove_file(repo.join("d.txt")).unwrap();
    support::generation(&repo, "heads/other", "e.txt", b"e\n", "other");
    run_ok(&repo, &["branch", "switch", "heads/main"]);
    assert_eq!(files(&repo).keys().collect::<Vec<_>>(), ["a.txt", "d.txt"]);
    repo
}

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(args)
        .output()
        .unwrap()
}

fn run_ok(repo: &Path, args: &[&str]) {
    support::ok(&run(repo, args), &args.join(" "));
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The worktree's files and their bytes.
fn files(repo: &Path) -> BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(repo)
        .unwrap()
        .map(Result::unwrap)
        .filter(|entry| entry.file_type().unwrap().is_file())
        .map(|entry| {
            (
                entry.file_name().into_string().unwrap(),
                std::fs::read(entry.path()).unwrap(),
            )
        })
        .collect()
}

/// Perturb: take the lock out of the patch checkout (both forms go through), out of `branch close` (it closes), or after `mv`'s rename (the file
/// has moved): red, each at its own row.
#[test]
fn a_writer_beside_a_held_active_lock_refuses_and_changes_nothing() {
    let repo = two_branches("v064s2b-held");
    for args in [
        &["checkout", "--patch-materialize", "--ref", "heads/other"][..],
        &[
            "checkout",
            "--patch-materialize-delete",
            "--ref",
            "heads/other",
        ],
        &["checkout", "--snapshot-materialize", "--ref", "heads/main"],
        &["mv", "a.txt", "z.txt"],
        &["branch", "close", "heads/other"],
    ] {
        std::fs::write(active_lock(&repo), "held\n").unwrap();
        let before = (files(&repo), support::store_bytes(&repo));
        let out = run(&repo, args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", stderr(&out));
        assert!(
            stderr(&out).contains("active lock already exists"),
            "{args:?}: {}",
            stderr(&out)
        );
        assert!(
            stderr(&out).contains("run `prikk unlock`"),
            "{args:?}: {}",
            stderr(&out)
        );
        if args[0] == "mv" {
            assert!(
                stderr(&out).contains("; nothing was moved or declared"),
                "{}",
                stderr(&out)
            );
        }
        assert_eq!(
            (files(&repo), support::store_bytes(&repo)),
            before,
            "{args:?}"
        );
        std::fs::remove_file(active_lock(&repo)).unwrap();
    }
    let _ = std::fs::remove_dir_all(repo);
}

/// **What each acts on is read under the lock.** Beside a held lock, a request that would be refused for what the repository holds is refused for the
/// lock instead: nothing was looked at. Perturb: the snapshot loaded before the lock (E2), `branch close`'s checks before it (E4) or `mv`'s look at
/// the two paths before it (E3): that row answers with its own refusal, and is red.
#[test]
fn what_a_writer_acts_on_is_read_under_the_lock() {
    let repo = two_branches("v064s2b-read-under");
    std::fs::write(active_lock(&repo), "held\n").unwrap();
    for args in [
        &["checkout", "--snapshot-materialize", "--ref", "heads/other"][..],
        &["branch", "close", "heads/absent"],
        &["mv", "absent.txt", "z.txt"],
    ] {
        let out = run(&repo, args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", stderr(&out));
        assert!(
            stderr(&out).contains("active lock already exists"),
            "{args:?}: {}",
            stderr(&out)
        );
    }
    let _ = std::fs::remove_dir_all(repo);
}

/// **The plan is made after the wait, not before it:** a file edited while a `-delete` checkout waits for the lock is the user's, and the checkout
/// refuses it. Perturb: take the lock after the deletion analysis: it deletes the edited file and exits 0: red.
#[cfg(unix)]
#[test]
fn a_checkout_that_waited_judges_the_worktree_as_it_is_after_the_wait() {
    use std::io::{BufRead, BufReader, Read};
    use std::process::{Command, Stdio};

    let repo = two_branches("v064s2b-waited");
    let mut holder = Command::new("sleep").arg("60").spawn().unwrap();
    std::fs::write(
        active_lock(&repo),
        prikk_store::lock_body_naming_running_process_for_test("active", holder.id()),
    )
    .unwrap();
    let mut waiter = support::prikk(&repo)
        .env("PRIKK_LOCK_WAIT_SECONDS", "30")
        .args([
            "checkout",
            "--patch-materialize-delete",
            "--ref",
            "heads/other",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = BufReader::new(waiter.stderr.take().unwrap());
    let mut line = String::new();
    said.read_line(&mut line).unwrap();
    assert!(line.contains("waiting for the active lock"), "{line}");
    std::fs::write(repo.join("d.txt"), "the user's own\n").unwrap();
    std::fs::remove_file(active_lock(&repo)).unwrap();
    let mut rest = String::new();
    said.read_to_string(&mut rest).unwrap();
    let status = waiter.wait().unwrap();
    let _ = holder.kill();
    let _ = holder.wait();

    assert_eq!(status.code(), Some(1), "{rest}");
    assert!(rest.contains("d.txt"), "{rest}");
    assert!(rest.contains("nothing was written"), "{rest}");
    let now = files(&repo);
    assert_eq!(now["d.txt"], b"the user's own\n");
    assert!(!now.contains_key("e.txt"), "{now:?}");
    let _ = std::fs::remove_dir_all(repo);
}

/// **`mv` over a snapshot that is not replay-verified refuses before the rename** (E3: the derivation gate came only with the declaration, after it).
/// Perturb: no gate in `run_mv` before the rename: the file has moved: red.
#[test]
fn mv_runs_the_derivation_gate_before_the_rename() {
    let repo = two_branches("v064s2b-gate");
    // A locally sealed tip is replay-verified; without the record it reads as a received one and the marker is written.
    std::fs::remove_file(repo.join(".prikk/cache/replay-verified-blocks.v1")).unwrap();
    run_ok(
        &repo,
        &["checkout", "--snapshot-materialize", "--ref", "heads/main"],
    );
    let before = (files(&repo), support::store_bytes(&repo));
    let out = run(&repo, &["mv", "a.txt", "z.txt"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(
        stderr(&out).contains("not replay-verified"),
        "{}",
        stderr(&out)
    );
    assert_eq!((files(&repo), support::store_bytes(&repo)), before);
    let _ = std::fs::remove_dir_all(repo);
}

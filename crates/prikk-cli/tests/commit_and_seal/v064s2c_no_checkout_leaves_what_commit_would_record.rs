//! 0.64.0 Series 2c: **no checkout leaves what `commit` would record.** A checkout, or a switch away from a closed branch, left files of
//! the branch it came from beside the files it wrote, and the next `commit` signed them as the user's.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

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

/// **G0: without `--ref`, the current branch is read under the lock.** The pointer moves while the checkout waits, as a switch finishing
/// then would move it, and the checkout writes the branch that is current when it writes. Perturb: resolve before the lock: it writes
/// `heads/main`, the branch left: red.
#[cfg(unix)]
#[test]
fn a_checkout_without_ref_reads_the_current_branch_under_the_lock() {
    use std::io::{BufRead, BufReader, Read};
    use std::process::{Command, Stdio};

    let repo = two_branches("v064s2c-noref");
    let lock = repo.join(".prikk/active/default/active.lock");
    let mut holder = Command::new("sleep").arg("60").spawn().unwrap();
    std::fs::write(
        &lock,
        prikk_store::lock_body_naming_running_process_for_test("active", holder.id()),
    )
    .unwrap();
    let mut waiter = support::prikk(&repo)
        .env("PRIKK_LOCK_WAIT_SECONDS", "30")
        .args(["checkout", "--patch-materialize-delete"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = BufReader::new(waiter.stderr.take().unwrap());
    let mut line = String::new();
    said.read_line(&mut line).unwrap();
    assert!(line.contains("waiting for the active lock"), "{line}");
    std::fs::write(repo.join(".prikk/current-branch"), "heads/other\n").unwrap();
    std::fs::remove_file(&lock).unwrap();
    let mut rest = String::new();
    said.read_to_string(&mut rest).unwrap();
    let status = waiter.wait().unwrap();
    let _ = holder.kill();
    let _ = holder.wait();

    assert_eq!(status.code(), Some(0), "{rest}");
    assert_eq!(files(&repo).keys().collect::<Vec<_>>(), ["a.txt", "e.txt"]);
    let _ = std::fs::remove_dir_all(repo);
}

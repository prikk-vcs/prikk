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
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        )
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

/// Every worktree writing mode, and what it must say where it would leave `d.txt`.
const FORMS: [&str; 2] = ["--patch-materialize", "--patch-materialize-delete"];

fn store_and_files(repo: &Path) -> (BTreeMap<String, Vec<u8>>, BTreeMap<PathBuf, Vec<u8>>) {
    (files(repo), support::store_bytes(repo))
}

/// A refusal that names `left`, the switch, and (`delete_too`) the `-delete` form, and wrote nothing.
fn refused_naming(repo: &Path, args: &[&str], left: &str, delete_too: bool) {
    let before = store_and_files(repo);
    let out = run(repo, args);
    let said = stderr(&out);
    assert_eq!(out.status.code(), Some(1), "{args:?}: {said}");
    assert!(
        said.contains("would leave them") && said.contains(left),
        "{args:?}: {said}"
    );
    assert!(said.contains("(nothing was written)"), "{args:?}: {said}");
    assert!(said.contains("`prikk branch switch "), "{args:?}: {said}");
    assert_eq!(
        said.contains("run `prikk checkout --patch-materialize-delete --ref "),
        delete_too,
        "{args:?}: {said}"
    );
    assert_eq!(store_and_files(repo), before, "{args:?}");
}

/// **G1, both kinds.** A file `other` deleted (`d.txt`, on `main`'s worktree) and a file `main` never had (`e.txt`, on `other`'s): the checkout
/// that would leave it refuses before any write, and the switch it names reaches a `commit` that records only the user's own change. Perturb:
/// skip the check: the checkout exits 0: red.
#[test]
fn a_checkout_that_would_leave_a_file_its_target_does_not_have_writes_nothing() {
    let repo = two_branches("v064s2c-left");
    refused_naming(
        &repo,
        &["checkout", "--patch-materialize", "--ref", "heads/other"],
        "d.txt",
        true,
    );
    // The `-delete` form removes `d.txt`, so it is not refused; from there `main` has `d.txt` and `other` never had `e.txt`'s absence to delete.
    run_ok(
        &repo,
        &[
            "checkout",
            "--patch-materialize-delete",
            "--ref",
            "heads/other",
        ],
    );
    assert_eq!(files(&repo).keys().collect::<Vec<_>>(), ["a.txt", "e.txt"]);
    for form in FORMS {
        refused_naming(
            &repo,
            &["checkout", form, "--ref", "heads/main"],
            "e.txt",
            false,
        );
    }
    run_ok(&repo, &["branch", "switch", "heads/other"]);
    run_ok(&repo, &["branch", "switch", "heads/main"]);
    std::fs::write(repo.join("u.txt"), "mine\n").unwrap();
    let out = run(&repo, &["commit", "-m", "mine"]);
    support::ok(&out, "commit");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.contains("u.txt") && !said.contains("e.txt") && !said.contains("d.txt"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(repo);
}

/// **A worktree with nothing to leave is unaffected:** an empty one, and one already at the target, a deleted file restored included.
#[test]
fn a_checkout_over_an_empty_worktree_or_one_at_the_target_is_as_before() {
    let repo = two_branches("v064s2c-plain");
    for form in FORMS {
        for name in files(&repo).keys() {
            std::fs::remove_file(repo.join(name)).unwrap();
        }
        run_ok(&repo, &["checkout", form, "--ref", "heads/other"]);
        assert_eq!(files(&repo).keys().collect::<Vec<_>>(), ["a.txt", "e.txt"]);
        std::fs::remove_file(repo.join("a.txt")).unwrap();
        run_ok(&repo, &["checkout", form, "--ref", "heads/other"]);
        assert_eq!(files(&repo).keys().collect::<Vec<_>>(), ["a.txt", "e.txt"]);
    }
    let _ = std::fs::remove_dir_all(repo);
}

/// **The same ref, where only its queued commits hold the file:** the checkout writes the sealed tip, so it names `seal`, not a switch that
/// would do nothing, and after the `seal` the same checkout succeeds.
#[test]
fn a_checkout_over_queued_work_of_its_target_names_seal() {
    let repo = two_branches("v064s2c-queued");
    std::fs::write(repo.join("u.txt"), "queued\n").unwrap();
    run_ok(&repo, &["commit", "-m", "queued"]);
    std::fs::remove_file(repo.join("a.txt")).unwrap();
    let before = store_and_files(&repo);
    let out = run(
        &repo,
        &["checkout", "--patch-materialize", "--ref", "heads/main"],
    );
    let said = stderr(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains("queued for heads/main")
            && said.contains("u.txt")
            && said.contains("prikk seal --allow-no-audit --ref heads/main")
            && !said.contains("branch switch"),
        "{said}"
    );
    assert_eq!(store_and_files(&repo), before);
    run_ok(&repo, &["seal", "--allow-no-audit", "--ref", "heads/main"]);
    run_ok(
        &repo,
        &["checkout", "--patch-materialize", "--ref", "heads/main"],
    );
    assert_eq!(
        files(&repo).keys().collect::<Vec<_>>(),
        ["a.txt", "d.txt", "u.txt"]
    );
    let _ = std::fs::remove_dir_all(repo);
}

/// `heads/side`, current and closed: it changed `a.txt` and added `s.txt`.
fn closed_current(tag: &str) -> PathBuf {
    let repo = two_branches(tag);
    support::ok(
        &support::branch_create(&repo, "heads/side", "heads/main"),
        "branch create",
    );
    run_ok(&repo, &["branch", "switch", "heads/side"]);
    std::fs::write(repo.join("a.txt"), "a on side\n").unwrap();
    support::generation(&repo, "heads/side", "s.txt", b"s\n", "side");
    run_ok(&repo, &["branch", "close", "heads/side"]);
    repo
}

/// **F3: a switch away from a closed current branch removes what it removes from an open one**, and the next `commit` records only the
/// user's change. Perturb: leave the closed branch unknown to the switch (`from` = `None`): `s.txt` stays and `a.txt` is in the way: red.
#[test]
fn a_switch_away_from_a_closed_current_branch_removes_its_files() {
    let repo = closed_current("v064s2c-closed");
    let out = run(&repo, &["branch", "switch", "heads/side"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(
        stderr(&out).contains("heads/side is closed"),
        "{}",
        stderr(&out)
    );
    let out = run(&repo, &["branch", "switch", "heads/absent"]);
    assert!(
        // 0.66.0 W5b: the current branch here is closed, and the message says so (it said it cannot be resolved).
        stderr(&out).contains("the current branch heads/side is closed"),
        "{}",
        stderr(&out)
    );
    run_ok(&repo, &["branch", "switch", "heads/main"]);
    assert_eq!(files(&repo).keys().collect::<Vec<_>>(), ["a.txt", "d.txt"]);
    assert_eq!(files(&repo)["a.txt"], b"a\n");
    std::fs::write(repo.join("u.txt"), "mine\n").unwrap();
    let out = run(&repo, &["commit", "-m", "mine"]);
    support::ok(&out, "commit");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("u.txt") && !said.contains("s.txt"), "{said}");
    let _ = std::fs::remove_dir_all(repo);
}

/// **A user's change on the closed branch refuses the switch, and the way it names works** (nothing commits onto a closed branch without
/// `--ref`, so "commit it" is not offered).
#[test]
fn a_change_on_a_closed_current_branch_is_named_with_a_way_that_works() {
    let repo = closed_current("v064s2c-closed-dirty");
    std::fs::write(repo.join("s.txt"), "my edit\n").unwrap();
    // The worktree, the pointer and the record; the switch's clean check refreshes a rebuildable cache, as it does for an open branch.
    let state = |repo: &Path| {
        let at = |name: &str| std::fs::read(repo.join(".prikk").join(name)).unwrap();
        (files(repo), at("current-branch"), at("worktree.baseline"))
    };
    let before = state(&repo);
    let out = run(&repo, &["branch", "switch", "heads/main"]);
    let said = stderr(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains("which is closed: s.txt (modified)")
            && said.contains("prikk cat --path <path> --ref heads/side --output <path> --force")
            && !said.contains("commit it"),
        "{said}"
    );
    assert_eq!(state(&repo), before);
    run_ok(
        &repo,
        &[
            "cat",
            "--path",
            "s.txt",
            "--ref",
            "heads/side",
            "--output",
            "s.txt",
            "--force",
        ],
    );
    run_ok(&repo, &["branch", "switch", "heads/main"]);
    assert_eq!(files(&repo).keys().collect::<Vec<_>>(), ["a.txt", "d.txt"]);
    let _ = std::fs::remove_dir_all(repo);
}

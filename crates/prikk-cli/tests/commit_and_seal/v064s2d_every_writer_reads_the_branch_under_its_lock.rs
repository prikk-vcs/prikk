//! 0.64.0 Series 2d C1: **every writer that decides from the current branch decides under its lock.** `commit`, `rollback-draft`, `merge`
//! and the `--adopt` imports read the pointer before they locked, so a `branch switch` between the two left an end state neither order of
//! the two commands produces: a patch queued for the branch left, or its files written into the other branch's worktree.
//!
//! `branch switch` itself named the branch it left from before the lock (0.64.0 Series 2e K1).
//!
//! Each test holds the first lock the command waits for under a running process, waits for the command to say it is waiting, moves the
//! pointer as a switch finishing then would, and releases. Perturb: read the branch before the lock: red.

#![cfg(unix)]
#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use prikk_object::{ObjectType, RefStatePayload};
use prikk_store::{FileObjectStore, ObjectReader, RefStore, RepositoryLayout};

use crate::support;

fn prikk(repo: &Path, args: &[&str]) -> Command {
    let mut command = support::prikk(repo);
    command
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
        .args(args);
    command
}

fn run_ok(repo: &Path, args: &[&str]) {
    support::ok(&prikk(repo, args).output().unwrap(), &args.join(" "));
}

fn active_lock(repo: &Path) -> PathBuf {
    repo.join(".prikk/active/default/active.lock")
}

/// Run `args` while a running process holds `lock`; once the command says it waits, point the repository at `branch`, then release.
/// Returns the command's stdout; it must exit 0.
fn run_with_the_pointer_moved_while_it_waits(
    repo: &Path,
    lock: &Path,
    args: &[&str],
    branch: &str,
) -> String {
    let mut holder = Command::new("sleep").arg("60").spawn().unwrap();
    std::fs::write(
        lock,
        prikk_store::lock_body_naming_running_process_for_test("active", holder.id()),
    )
    .unwrap();
    let mut waiter = prikk(repo, args)
        .env("PRIKK_LOCK_WAIT_SECONDS", "30")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = BufReader::new(waiter.stderr.take().unwrap());
    let mut line = String::new();
    said.read_line(&mut line).unwrap();
    assert!(line.contains("waiting for the "), "{line}");
    std::fs::write(repo.join(".prikk/current-branch"), format!("{branch}\n")).unwrap();
    std::fs::remove_file(lock).unwrap();
    let mut rest = String::new();
    said.read_to_string(&mut rest).unwrap();
    let done = waiter.wait_with_output().unwrap();
    let _ = holder.kill();
    let _ = holder.wait();
    assert_eq!(done.status.code(), Some(0), "{args:?}: {rest}");
    String::from_utf8(done.stdout).unwrap()
}

/// `heads/main`: `a.txt`, sealed; the current branch, clean.
fn one_branch(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    repo
}

/// [`one_branch`] and `heads/twin` at the same tip, so a worktree of one is a worktree of the other.
fn twins(tag: &str) -> PathBuf {
    let repo = one_branch(tag);
    support::ok(
        &support::branch_create(&repo, "heads/twin", "heads/main"),
        "branch create",
    );
    repo
}

#[test]
fn commit_queues_for_the_branch_that_is_current_when_it_writes() {
    let repo = twins("v064s2d-commit");
    std::fs::write(repo.join("u.txt"), "u\n").unwrap();
    let said = run_with_the_pointer_moved_while_it_waits(
        &repo,
        &active_lock(&repo),
        &["commit", "-m", "u"],
        "heads/twin",
    );
    assert!(said.contains("baseline ref: heads/twin"), "{said}");
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn rollback_draft_queues_for_the_branch_that_is_current_when_it_writes() {
    let repo = twins("v064s2d-rollback");
    let said = run_with_the_pointer_moved_while_it_waits(
        &repo,
        &active_lock(&repo),
        &["rollback-draft", "--append-inverse", "-m", "undo"],
        "heads/twin",
    );
    assert!(said.contains("heads/twin"), "{said}");
    assert!(!said.contains("heads/main"), "{said}");
    let _ = std::fs::remove_dir_all(repo);
}

/// A merge into the branch that stopped being current while it waited publishes, and leaves the worktree.
#[test]
fn merge_writes_no_files_into_a_worktree_that_left_its_branch() {
    let repo = one_branch("v064s2d-merge");
    let layout = RepositoryLayout::open(repo.clone()).unwrap();
    let tip = RefStore::new(layout.clone())
        .read_current_ref_state_id("heads/main")
        .unwrap()
        .unwrap();
    let envelope = FileObjectStore::new(layout)
        .read_typed(tip, ObjectType::RefState)
        .unwrap()
        .unwrap();
    let base =
        RefStatePayload::decode_canonical(&envelope.canonical_payload, envelope.schema_version)
            .unwrap()
            .target_object_id
            .to_string();
    support::ok(
        &support::branch_create(&repo, "heads/side", "heads/main"),
        "branch create",
    );
    run_ok(&repo, &["branch", "switch", "heads/side"]);
    support::generation(&repo, "heads/side", "c.txt", b"c\n", "side");
    run_ok(&repo, &["branch", "switch", "heads/main"]);
    support::trust_maintainer(&repo);

    let args = [
        "merge",
        "--allow-no-audit",
        "--baseline-block",
        &base,
        "--into",
        "heads/main",
        "--from",
        "heads/side",
    ];
    let said =
        run_with_the_pointer_moved_while_it_waits(&repo, &active_lock(&repo), &args, "heads/other");
    assert!(!said.contains("materialized into the worktree"), "{said}");
    assert!(!repo.join("c.txt").exists(), "{said}");
    let _ = std::fs::remove_dir_all(repo);
}

/// An import that adopts the unborn current branch writes its files. The pointer moves while it waits for `lock`: the branch is adopted
/// and the worktree, which is no longer its, is left.
fn adopt_with_the_pointer_moved(
    tag: &str,
    export: &[&str],
    import: &[&str],
    lock: fn(&Path) -> PathBuf,
) {
    let source = one_branch(&format!("{tag}-source"));
    let artifact = source.join(".prikk/artifact");
    let artifact = artifact.to_str().unwrap();
    let mut export = export.to_vec();
    export.push(artifact);
    run_ok(&source, &export);

    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    let mut import = import.to_vec();
    import.extend([artifact, "--adopt"]);
    let said = run_with_the_pointer_moved_while_it_waits(&repo, &lock(&repo), &import, "heads/alt");
    assert!(!repo.join("a.txt").exists(), "{said}");
    let branches = prikk(&repo, &["branch", "list"]).output().unwrap();
    assert!(
        String::from_utf8_lossy(&branches.stdout).contains("heads/main"),
        "the import adopted the branch: {said}"
    );
    let _ = std::fs::remove_dir_all(source);
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn bundle_import_adopt_reads_the_current_branch_under_its_lock() {
    adopt_with_the_pointer_moved(
        "v064s2d-bundle",
        &["bundle", "export", "--ref", "heads/main", "--output"],
        &["bundle", "import", "--input"],
        active_lock,
    );
}

/// `archive import` takes its container locks before the active lock, and refuses at once where it finds the latter held, so it is held
/// here at the first of them.
#[test]
fn archive_import_adopt_reads_the_current_branch_under_its_lock() {
    adopt_with_the_pointer_moved(
        "v064s2d-archive",
        &["archive", "export"],
        &["archive", "import"],
        |repo| {
            RepositoryLayout::open(repo.to_path_buf())
                .unwrap()
                .lockable_container_lock_path(prikk_store::LockableContainer::RefPointerIndex)
        },
    );
}

/// 0.64.0 Series 2e K1: the branch a switch says it left is the one that was current when it wrote, not the one that was when it was
/// typed.
#[test]
fn a_switch_names_the_branch_it_leaves_when_it_writes() {
    let repo = twins("v064s2e-switch");
    support::ok(
        &support::branch_create(&repo, "heads/third", "heads/main"),
        "branch create",
    );
    let said = run_with_the_pointer_moved_while_it_waits(
        &repo,
        &active_lock(&repo),
        &["branch", "switch", "heads/third"],
        "heads/twin",
    );
    assert!(
        said.contains("switched from heads/twin to heads/third"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(repo);
}

//! 0.63.0 Series 3c G1, through the compiled binary: **a command that publishes the current branch, stopped before it published, leaves a way out.** It marks the
//! worktree first, so a kill there leaves a switch marker naming a branch with no published history; `branch switch <it>` clears the marker and the command is run
//! again. The state is written here as bytes (the real kill of the first adoption is `real_kill_sweep`'s). The three conditions of the clear each have a test or a
//! sweep that fails without them: the marker names the target (here), the target is unpublished (here), and the record does not show the worktree behind it
//! (`real_kill_sweep`'s self-switch).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use super::v063s2a5_the_trust_anchor::text;
use super::v063s3b_every_named_way_out_works::{
    Made, named_commands, pointer, repository, run, write_and_commit,
};
use crate::support;

const MADE: Made = Made::ByInit;
const CLEARED: &str = "an interrupted command published nothing for heads/main, and nothing is left to write to the worktree; the marker is cleared. If that command was publishing heads/main, run it again";

fn marker(repo: &Path) -> PathBuf {
    repo.join(".prikk/worktree.marker")
}

fn record(repo: &Path) -> PathBuf {
    repo.join(".prikk/worktree.baseline")
}

fn set_switch_marker(repo: &Path, target: &str) -> Vec<u8> {
    let bytes = format!("PRIKK-WORKTREE-DIRTY\ntarget switch {target}\n").into_bytes();
    std::fs::write(marker(repo), &bytes).unwrap();
    bytes
}

fn ok(repo: &Path, args: &[&str]) -> String {
    let out = run(repo, MADE, args);
    assert_eq!(out.status.code(), Some(0), "{args:?}: {}", text(&out));
    text(&out)
}

fn sealed(repo: &Path, name: &str, on: &str) {
    let queued = write_and_commit(repo, MADE, name, &["--ref", on]);
    assert_eq!(queued.status.code(), Some(0), "{}", text(&queued));
    ok(repo, &["seal", "--allow-no-audit", "--ref", on]);
}

/// A bundle of `branch`, holding `n.txt`, from another repository.
fn bundle_of(branch: &str) -> (PathBuf, String) {
    let source = repository("s3c-source", MADE);
    sealed(&source, "n.txt", branch);
    let file = source.join("branch.bundle");
    let path = file.to_str().unwrap().to_string();
    ok(
        &source,
        &["bundle", "export", "--ref", branch, "--output", &path],
    );
    (source, path)
}

/// Under the marker: `commit`, `doctor` and `status` name the switch and not a checkout (which refuses on an unpublished branch); the switch clears the marker,
/// says so, and writes no worktree file.
fn cleared_by_the_switch(repo: &Path) -> String {
    let refused = text(&write_and_commit(repo, MADE, "refused.txt", &[]));
    assert_eq!(
        named_commands(&refused),
        [["branch", "switch", "heads/main"]],
        "{refused}"
    );
    std::fs::remove_file(repo.join("refused.txt")).unwrap();
    for args in [&["doctor"][..], &["status"]] {
        let said = ok(repo, args);
        assert!(
            said.contains("prikk branch switch heads/main"),
            "{args:?}: {said}"
        );
        assert!(
            !said.contains("checkout --patch-materialize"),
            "{args:?} names a command that refuses here: {said}"
        );
    }
    let said = ok(repo, &["branch", "switch", "heads/main"]);
    assert!(said.contains(CLEARED), "{said}");
    assert_eq!(std::fs::read(marker(repo)).unwrap(), b"", "{said}");
    assert!(!repo.join("n.txt").exists(), "{said}");
    said
}

fn a_commit_works(repo: &Path) {
    let committed = write_and_commit(repo, MADE, "after.txt", &[]);
    assert_eq!(committed.status.code(), Some(0), "{}", text(&committed));
}

#[test]
fn an_interrupted_adoption_is_cleared_and_run_again() {
    let (source, bundle) = bundle_of("heads/main");
    for record_held in [false, true] {
        let repo = repository("s3c-adopt", MADE);
        if record_held {
            ok(&repo, &["branch", "switch", "heads/main"]);
            assert!(record(&repo).exists());
        } else {
            let _ = std::fs::remove_file(record(&repo));
        }
        let before = std::fs::read(record(&repo)).ok();
        set_switch_marker(&repo, "heads/main");
        let said = cleared_by_the_switch(&repo);
        // With no record, the no-op path restores it over the clean worktree; with one, it is left as it is.
        assert_eq!(
            said.contains("recorded the worktree's baseline"),
            !record_held,
            "{said}"
        );
        if record_held {
            assert_eq!(std::fs::read(record(&repo)).ok(), before);
        } else {
            assert!(record(&repo).exists(), "{said}");
        }
        ok(&repo, &["bundle", "import", "--input", &bundle, "--adopt"]);
        assert_eq!(std::fs::read(repo.join("n.txt")).unwrap(), b"n.txt");
        a_commit_works(&repo);
        let _ = std::fs::remove_dir_all(repo);
    }
    let _ = std::fs::remove_dir_all(source);
}

#[test]
fn an_interrupted_sync_seal_is_cleared_and_run_again() {
    let source = repository("s3c-sync-source", MADE);
    sealed(&source, "n.txt", "heads/main");
    let repo = repository("s3c-sync", MADE);
    support::trust_maintainer(&repo);
    let file = |name: &str| source.join(name).to_str().unwrap().to_string();
    let (have, artifact, claims) = (file("have.bin"), file("art.bin"), file("claims.txt"));
    ok(&repo, &["sync", "have", "heads/main", "--output", &have]);
    ok(
        &source,
        &[
            "sync",
            "build",
            "heads/main",
            "--have",
            &have,
            "--output",
            &artifact,
        ],
    );
    ok(
        &repo,
        &["sync", "accept", &artifact, "--claims-out", &claims],
    );
    set_switch_marker(&repo, "heads/main");
    cleared_by_the_switch(&repo);
    ok(&repo, &["sync", "seal", "heads/main", "--claims", &claims]);
    assert_eq!(std::fs::read(repo.join("n.txt")).unwrap(), b"n.txt");
    a_commit_works(&repo);
    let _ = std::fs::remove_dir_all(repo);
    let _ = std::fs::remove_dir_all(source);
}

#[test]
fn an_interrupted_branch_create_is_cleared_and_run_again() {
    let (source, bundle) = bundle_of("heads/other");
    let repo = repository("s3c-create", MADE);
    // `heads/other` lands without touching the worktree: it is not the current branch.
    ok(&repo, &["bundle", "import", "--input", &bundle, "--adopt"]);
    set_switch_marker(&repo, "heads/main");
    cleared_by_the_switch(&repo);
    ok(
        &repo,
        &["branch", "create", "heads/main", "--from", "heads/other"],
    );
    assert_eq!(std::fs::read(repo.join("n.txt")).unwrap(), b"n.txt");
    a_commit_works(&repo);
    let _ = std::fs::remove_dir_all(repo);
    let _ = std::fs::remove_dir_all(source);
}

/// A marker that names another branch than the one switched to is not this clear's: the switch refuses and the marker stays.
#[test]
fn a_marker_naming_another_branch_is_not_cleared() {
    let repo = repository("s3c-other", MADE);
    let held = set_switch_marker(&repo, "heads/other");
    let out = run(&repo, MADE, &["branch", "switch", "heads/main"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(
        !text(&out).contains("published nothing for heads/main, and"),
        "{}",
        text(&out)
    );
    assert_eq!(std::fs::read(marker(&repo)).unwrap(), held);
    let _ = std::fs::remove_dir_all(repo);
}

/// **A published branch's interrupted switch is finished, not cleared.** The state a switch from `heads/main` to `heads/topic` stopped after the pointer's write
/// leaves, where both hold the same content (so the record, still naming `heads/main`, does not read behind): the switch runs and records `heads/topic`.
#[test]
fn a_published_branch_finishes_its_interrupted_switch() {
    let repo = repository("s3c-published", MADE);
    sealed(&repo, "a.txt", "heads/main");
    ok(
        &repo,
        &["branch", "create", "heads/topic", "--from", "heads/main"],
    );
    std::fs::write(pointer(&repo), b"heads/topic\n").unwrap();
    set_switch_marker(&repo, "heads/topic");
    let said = ok(&repo, &["branch", "switch", "heads/topic"]);
    assert!(!said.contains("published nothing"), "{said}");
    assert_eq!(std::fs::read(marker(&repo)).unwrap(), b"", "{said}");
    let held = String::from_utf8(std::fs::read(record(&repo)).unwrap()).unwrap();
    assert!(held.contains("heads/topic"), "{said}: {held}");
    let _ = std::fs::remove_dir_all(repo);
}

//! 0.63.0 release preparation F2, through the compiled binary: **a refusal over an unusable current branch says that `--ref` given explicitly still works only when
//! the refusing command takes `--ref`.** The two tables below are the whole class: every command that reads the current branch as a default, by whether it takes
//! the flag. `doctor` and `verify` report the pointer and say it too. Walked to the end for one command of each kind.
//!
//! **And only where something is published** (G1): with nothing published, most commands given `--ref` answer that the ref does not exist, so no reader is told.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;

use super::v063s2a5_the_trust_anchor::text;
use super::v063s3b_every_named_way_out_works::{Made, pointer, repository, run, write_and_commit};

const CLAUSE: &str = "`--ref` given explicitly still works meanwhile";
const CLOSED: &str = ".prikk/current-branch names heads/main, which is closed";
/// Since 0.67.0 (A1) a reader reads a closed current branch, so a reader's refusal is held over a pointer naming a branch that does not exist.
const ABSENT: &str = ".prikk/current-branch names heads/absent, which does not exist";
/// What a **writer** (`commit`, `seal`, `rollback-draft`) says in its place (0.65.0 Series 3b): the one sentence of every refusal onto a closed branch, then the way out.
const CLOSED_WRITER: &str = "heads/main is closed; `prikk branch reopen heads/main` opens it again";

fn ok(repo: &Path, args: &[&str]) {
    let out = run(repo, Made::BySetup, args);
    assert_eq!(out.status.code(), Some(0), "{args:?}: {}", text(&out));
}

/// `heads/main` current and closed, `heads/x` published and open; `out.bundle` beside it for `bundle preview`.
fn closed_current_branch(tag: &str) -> std::path::PathBuf {
    let repo = repository(tag, Made::BySetup);
    let committed = write_and_commit(&repo, Made::BySetup, "a.txt", &[]);
    assert_eq!(committed.status.code(), Some(0), "{}", text(&committed));
    ok(&repo, &["seal", "--allow-no-audit"]);
    ok(
        &repo,
        &["branch", "create", "heads/x", "--from", "heads/main"],
    );
    ok(
        &repo,
        &[
            "bundle",
            "export",
            "--ref",
            "heads/x",
            "--output",
            ".prikk/out.bundle",
        ],
    );
    ok(&repo, &["branch", "close", "heads/main"]);
    repo
}

/// The refusal of `args`, which must be the pointer's.
fn refused(repo: &Path, args: &[&str]) -> String {
    let out = run(repo, Made::BySetup, args);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{args:?}: {said}");
    assert!(
        said.contains(CLOSED) || said.contains(CLOSED_WRITER) || said.contains(ABSENT),
        "{args:?}: {said}"
    );
    assert!(
        said.contains("run `prikk branch switch heads/<name>`"),
        "{args:?}: {said}"
    );
    said
}

#[test]
fn a_command_that_takes_ref_says_it_still_works() {
    let repo = closed_current_branch("f2-takes-ref");
    // The writers, over the closed current branch.
    for args in [
        &["commit", "-m", "m"][..],
        &["seal", "--allow-no-audit"],
        &["rollback-draft", "--append-inverse", "-m", "m"],
    ] {
        let said = refused(&repo, args);
        // 0.65.0 Series 3c, W1: a **writer** onto the closed branch does not say `--ref` still works (it invites `--ref <this branch>`, which refuses in the same
        // sentence).
        assert!(!said.contains(CLAUSE), "{args:?}: {said}");
    }
    // The readers, over a pointer naming a branch that does not exist: they say it.
    let kept = std::fs::read(pointer(&repo)).unwrap();
    std::fs::write(pointer(&repo), b"heads/absent\n").unwrap();
    for args in [
        &["log"][..],
        &["tree"],
        &["cat", "--path", "a.txt"],
        &["extract", "../f2-extract-never-written"],
        &["checkout", "--plan-only"],
        &["worktree-status"],
        &["inverse-plan"],
        &["rollback-preview"],
        &["rollback-draft-verify"],
        &["bundle", "preview", "--input", ".prikk/out.bundle"],
    ] {
        let said = refused(&repo, args);
        assert!(said.contains(ABSENT), "{args:?}: {said}");
        assert!(said.contains(CLAUSE), "{args:?}: {said}");
    }
    std::fs::write(pointer(&repo), kept).unwrap();
    // To the end: the flag works meanwhile, and the switch ends it.
    ok(&repo, &["log", "--ref", "heads/x"]);
    ok(&repo, &["log", "--ref", "heads/main"]);
    ok(&repo, &["branch", "switch", "heads/x"]);
    ok(&repo, &["log"]);
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn a_command_that_takes_no_ref_does_not_offer_it() {
    let repo = closed_current_branch("f2-no-ref");
    // `diff` (0.67.0 A1), `branch create` without `--from` and `doctor --rebuild-caches` (fix round 1 F1) read a closed current branch; over a pointer
    // naming a branch that does not exist they refuse, and offer no `--ref`.
    let kept = std::fs::read(pointer(&repo)).unwrap();
    std::fs::write(pointer(&repo), b"heads/absent\n").unwrap();
    for args in [
        &["branch", "create", "heads/new"][..],
        &["doctor", "--rebuild-caches", "--plan-only"],
        &["diff"],
    ] {
        let said = refused(&repo, args);
        assert!(
            said.contains(ABSENT) && !said.contains("--ref"),
            "{args:?}: {said}"
        );
    }
    std::fs::write(pointer(&repo), kept).unwrap();
    // `branch switch` to a branch that is not there words the same way out inside its own sentence.
    let absent = run(&repo, Made::BySetup, &["branch", "switch", "heads/absent"]);
    let said = text(&absent);
    assert_eq!(absent.status.code(), Some(1), "{said}");
    assert!(
        // 0.66.0 W5b: the current branch is closed here, and the sentence says so (it said it cannot be resolved).
        said.contains("the current branch heads/main is closed: run"),
        "{said}"
    );
    assert!(!said.contains("--ref"), "{said}");
    // To the end: the switch it names, and the command answers.
    ok(&repo, &["branch", "switch", "heads/x"]);
    ok(&repo, &["diff"]);
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn doctor_and_verify_say_it_where_something_is_published() {
    let repo = closed_current_branch("f2-reports");
    // 0.67.0 fix round 1 F1: over a **closed** current branch the reports say that every command reads it, and offer no `--ref` (a reader needs none, and a
    // writer given `--ref <it>` refuses alike).
    for args in [&["doctor"][..], &["verify"]] {
        let said = text(&run(&repo, Made::BySetup, args));
        assert!(
            said.contains("every command reads heads/main"),
            "{args:?}: {said}"
        );
        assert!(!said.contains(CLAUSE), "{args:?}: {said}");
    }
    // Over a pointer naming a branch that does not exist, they say it.
    std::fs::write(pointer(&repo), b"heads/absent\n").unwrap();
    for args in [&["doctor"][..], &["verify"]] {
        let said = text(&run(&repo, Made::BySetup, args));
        assert!(said.contains(ABSENT), "{args:?}: {said}");
        assert!(said.contains(CLAUSE), "{args:?}: {said}");
    }
    let _ = std::fs::remove_dir_all(repo);
}

/// G1: every command that reads the current branch as a default, `doctor` and `verify`, over a repository with nothing published: an emptied pointer with nothing
/// queued, with a queue of `heads/main`'s own, with another ref's queue, and with a torn queue (which gets the general sentence, not the unborn default's).
#[test]
fn nothing_published_and_no_reader_is_told_that_ref_works() {
    for state in [
        "nothing queued",
        "the default's queue",
        "another ref's queue",
        "a torn queue",
    ] {
        let repo = repository("g1-unpublished", Made::BySetup);
        let queued: &[&str] = match state {
            "another ref's queue" => &["--ref", "heads/t"],
            _ => &[],
        };
        if state != "nothing queued" {
            let committed = write_and_commit(&repo, Made::BySetup, "a.txt", queued);
            assert_eq!(committed.status.code(), Some(0), "{}", text(&committed));
        }
        if state == "a torn queue" {
            let wal = repo.join(".prikk/active/default/queue.wal");
            let mut bytes = std::fs::read(&wal).unwrap();
            bytes.extend_from_slice(b"PRIKKtorn");
            std::fs::write(&wal, bytes).unwrap();
        }
        std::fs::write(repo.join("b.txt"), "b\n").unwrap();
        std::fs::write(pointer(&repo), b"").unwrap();
        for args in [
            &["commit", "-m", "m"][..],
            &["seal", "--allow-no-audit"],
            &["log"],
            &["tree"],
            &["cat", "--path", "a.txt"],
            &["extract", "../g1-extract-never-written"],
            &["checkout", "--plan-only"],
            &["worktree-status"],
            &["inverse-plan"],
            &["rollback-preview"],
            &["rollback-draft", "--append-inverse", "-m", "m"],
            &["rollback-draft-verify"],
            &["diff"],
            &["branch", "create", "heads/new"],
            &["branch", "switch", "heads/absent"],
            &["doctor", "--rebuild-caches", "--plan-only"],
        ] {
            let out = run(&repo, Made::BySetup, args);
            let said = text(&out);
            assert_eq!(out.status.code(), Some(1), "{state} {args:?}: {said}");
            assert!(
                !said.contains("still works meanwhile"),
                "{state} {args:?}: {said}"
            );
        }
        for args in [
            &["doctor"][..],
            &["doctor", "--format", "json"],
            &["verify"],
        ] {
            let said = text(&run(&repo, Made::BySetup, args));
            assert!(said.contains("current-branch"), "{state} {args:?}: {said}");
            assert!(
                !said.contains("still works meanwhile"),
                "{state} {args:?}: {said}"
            );
        }
        let _ = std::fs::remove_dir_all(repo);
    }
}

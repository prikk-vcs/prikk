//! 0.63.0 release preparation F2, through the compiled binary: **a refusal over an unusable current branch says that `--ref` given explicitly still works only when
//! the refusing command takes `--ref`.** The two tables below are the whole class: every command that reads the current branch as a default, by whether it takes
//! the flag. `doctor` and `verify` report the pointer and say what 0.62.0 said. Walked to the end for one command of each kind.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;

use super::v063s2a5_the_trust_anchor::text;
use super::v063s3b_every_named_way_out_works::{Made, repository, run, write_and_commit};

const CLAUSE: &str = "`--ref` given explicitly still works meanwhile";
const CLOSED: &str = ".prikk/current-branch names heads/main, which is closed";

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
    assert!(said.contains(CLOSED), "{args:?}: {said}");
    assert!(
        said.contains("run `prikk branch switch heads/<name>`"),
        "{args:?}: {said}"
    );
    said
}

#[test]
fn a_command_that_takes_ref_says_it_still_works() {
    let repo = closed_current_branch("f2-takes-ref");
    for args in [
        &["commit", "-m", "m"][..],
        &["seal", "--allow-no-audit"],
        &["log"],
        &["tree"],
        &["cat", "--path", "a.txt"],
        &["extract", "../f2-extract-never-written"],
        &["checkout", "--plan-only"],
        &["worktree-status"],
        &["inverse-plan"],
        &["rollback-preview"],
        &["rollback-draft", "--append-inverse", "-m", "m"],
        &["rollback-draft-verify"],
        &["bundle", "preview", "--input", ".prikk/out.bundle"],
    ] {
        let said = refused(&repo, args);
        assert!(said.contains(CLAUSE), "{args:?}: {said}");
    }
    // To the end: the flag works meanwhile, and the switch ends it.
    ok(&repo, &["log", "--ref", "heads/x"]);
    ok(&repo, &["branch", "switch", "heads/x"]);
    ok(&repo, &["log"]);
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn a_command_that_takes_no_ref_does_not_offer_it() {
    let repo = closed_current_branch("f2-no-ref");
    for args in [
        &["diff"][..],
        &["branch", "create", "heads/new"],
        &["doctor", "--rebuild-caches", "--plan-only"],
        &["trust", "maintainer", "list"],
    ] {
        let said = refused(&repo, args);
        assert!(!said.contains("--ref"), "{args:?}: {said}");
    }
    // `branch switch` to a branch that is not there words the same way out inside its own sentence.
    let absent = run(&repo, Made::BySetup, &["branch", "switch", "heads/absent"]);
    let said = text(&absent);
    assert_eq!(absent.status.code(), Some(1), "{said}");
    assert!(
        said.contains("the current branch cannot be resolved: run"),
        "{said}"
    );
    assert!(!said.contains("--ref"), "{said}");
    // To the end: the switch it names, and the command answers.
    ok(&repo, &["branch", "switch", "heads/x"]);
    ok(&repo, &["diff"]);
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn doctor_and_verify_say_what_they_said() {
    let repo = closed_current_branch("f2-reports");
    for args in [&["doctor"][..], &["verify"]] {
        let said = text(&run(&repo, Made::BySetup, args));
        assert!(said.contains(CLOSED), "{args:?}: {said}");
        assert!(said.contains(CLAUSE), "{args:?}: {said}");
    }
    let _ = std::fs::remove_dir_all(repo);
}

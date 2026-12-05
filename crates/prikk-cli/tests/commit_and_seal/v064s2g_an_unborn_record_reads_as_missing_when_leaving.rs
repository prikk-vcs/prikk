//! 0.64.0 Series 2g: **an unborn record of the current branch, over its history, reads as missing for a run that leaves the branch**, and as it
//! is for one that finishes it. `init` of 0.56.0 through 0.63.0 left such a record over history; a switch elsewhere then kept the current
//! branch's files for the next `commit` to record on the other branch. Through the compiled binary.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use crate::support;
use crate::v064s2e_init_over_history_writes_no_record::{record_path, run, text};

/// `main`: `a.txt` and `d.txt`; `base`: `a.txt`. On `main`, the record the bytes `init` wrote into the empty repository.
fn unborn_record_over_history(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    let unborn = std::fs::read(record_path(&repo)).unwrap();
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    support::ok(
        &support::branch_create(&repo, "heads/base", "heads/main"),
        "branch create",
    );
    support::generation(&repo, "heads/main", "d.txt", b"d\n", "main");
    std::fs::write(record_path(&repo), unborn).unwrap();
    repo
}

fn refused(repo: &Path, args: &[&str]) -> String {
    let out = run(repo, args);
    assert_eq!(out.status.code(), Some(1), "{args:?}: {}", text(&out));
    text(&out)
}

fn done(repo: &Path, args: &[&str]) -> String {
    let out = run(repo, args);
    support::ok(&out, "command");
    text(&out)
}

/// Perturb: read the record as it is for a run that leaves, and `d.txt` stays: the switch's half red, and the checkout's.
#[test]
fn a_switch_or_a_checkout_elsewhere_reads_the_current_branch() {
    let repo = unborn_record_over_history("v064s2g-clean");
    let said = refused(
        &repo,
        &["checkout", "--patch-materialize", "--ref", "heads/base"],
    );
    assert!(
        said.contains(
            "heads/base does not have 1 file(s) of heads/main, the current branch (this worktree's record says nothing was written here)"
        ),
        "{said}"
    );
    assert!(said.contains("d.txt"), "{said}");
    assert!(repo.join("d.txt").exists());

    done(&repo, &["branch", "switch", "heads/base"]);
    assert!(!repo.join("d.txt").exists(), "d.txt is main's");
    std::fs::write(repo.join("u.txt"), "u\n").unwrap();
    let said = done(&repo, &["commit", "-m", "u"]);
    assert!(said.contains("create-file u.txt"), "{said}");
    assert!(!said.contains("d.txt"), "{said}");
    let _ = std::fs::remove_dir_all(repo);
}

/// The refusal over a change, and its words followed to a working `commit`. Perturb: the words of any other state, "commit it, or restore
/// those files": red.
#[test]
fn the_refusal_over_a_change_leads_to_a_working_commit() {
    let repo = unborn_record_over_history("v064s2g-edited");
    std::fs::write(repo.join("d.txt"), "mine\n").unwrap();
    std::fs::remove_file(repo.join("a.txt")).unwrap();
    let said = refused(&repo, &["branch", "switch", "heads/base"]);
    assert!(
        said.contains(
            "not clean against heads/main: a.txt (missing), d.txt (modified); its record says nothing was written here, so `commit` \
             cannot record these yet: move aside the files you changed, run `prikk branch switch heads/main` (it writes the record, \
             and a file you deleted comes back), redo your changes and commit; or give the changes up: restore the files and switch"
        ),
        "{said}"
    );
    assert!(!said.contains("commit it"), "{said}");
    assert!(!said.contains("declared rename"), "{said}");
    assert_eq!(std::fs::read(repo.join("d.txt")).unwrap(), b"mine\n");
    assert!(!repo.join("a.txt").exists());
    refused(&repo, &["commit", "-m", "x"]);

    std::fs::rename(repo.join("d.txt"), repo.join("d.mine")).unwrap();
    done(&repo, &["branch", "switch", "heads/main"]);
    std::fs::rename(repo.join("d.mine"), repo.join("d.txt")).unwrap();
    std::fs::remove_file(repo.join("a.txt")).unwrap();
    let said = done(&repo, &["commit", "-m", "mine"]);
    assert!(said.contains("delete-file a.txt"), "{said}");
    assert!(said.contains("edit-text d.txt"), "{said}");
    let _ = std::fs::remove_dir_all(repo);
}

/// A declared rename is taken back first: the switch the words name refuses over it. Perturb: drop the clause, red.
#[test]
fn the_refusal_over_a_declared_rename_says_to_take_it_back_first() {
    let repo = unborn_record_over_history("v064s2g-renamed");
    done(&repo, &["mv", "d.txt", "x.txt"]);
    let said = refused(&repo, &["branch", "switch", "heads/base"]);
    assert!(
        said.contains(
            "take back each declared rename with `prikk mv <new> <old>`, then move aside"
        ),
        "{said}"
    );
    refused(&repo, &["branch", "switch", "heads/main"]);

    done(&repo, &["mv", "x.txt", "d.txt"]);
    done(&repo, &["branch", "switch", "heads/main"]);
    done(&repo, &["mv", "d.txt", "x.txt"]);
    let said = done(&repo, &["commit", "-m", "mine"]);
    assert!(said.contains("rename-path d.txt -> x.txt"), "{said}");
    let _ = std::fs::remove_dir_all(repo);
}

/// The one true unborn record over history: a command stopped before its first worktree write, under its marker. The switch the marker names
/// finishes it, and no other does. Perturb: read the record as missing for the self-switch too, red.
#[test]
fn the_switch_a_marker_names_still_finishes_over_a_true_unborn_record() {
    let repo = unborn_record_over_history("v064s2g-true");
    std::fs::remove_file(repo.join("a.txt")).unwrap();
    std::fs::remove_file(repo.join("d.txt")).unwrap();
    std::fs::write(
        repo.join(".prikk/worktree.marker"),
        b"PRIKK-WORKTREE-DIRTY\ntarget switch heads/main\n",
    )
    .unwrap();
    let said = refused(&repo, &["branch", "switch", "heads/base"]);
    assert!(
        said.contains("run `prikk branch switch heads/main` to finish it first"),
        "{said}"
    );

    done(&repo, &["branch", "switch", "heads/main"]);
    assert_eq!(std::fs::read(repo.join("a.txt")).unwrap(), b"a\n");
    assert_eq!(std::fs::read(repo.join("d.txt")).unwrap(), b"d\n");
    assert!(
        std::fs::read(repo.join(".prikk/worktree.marker"))
            .unwrap()
            .is_empty()
    );
    let _ = std::fs::remove_dir_all(repo);
}

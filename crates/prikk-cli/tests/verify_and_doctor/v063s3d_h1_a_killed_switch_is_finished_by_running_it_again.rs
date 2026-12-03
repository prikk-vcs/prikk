//! 0.63.0 Series 3d H1, through the compiled binary: **`branch switch` stopped after its files and before its record is finished by running it again, and no
//! advice records what prikk wrote as the user's change.** The window leaves the pointer on the target, no marker, the target's files and the record of the branch
//! left; the state is made here by putting the old record back after a whole switch (the real kill is `real_kill_sweep`'s).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use super::v063s2a5_the_trust_anchor::text;
use super::v063s3b_every_named_way_out_works::{Made, repository, run, write_and_commit};

const MADE: Made = Made::ByInit;
const NOTICE: &str = "PRIKK-DOCTOR-WORKTREE-RECORD-BEHIND";
const NEVER: &str = "prikk commit --ref";

fn record(repo: &Path) -> PathBuf {
    repo.join(".prikk/worktree.baseline")
}

fn ok(repo: &Path, args: &[&str]) -> String {
    let out = run(repo, MADE, args);
    assert_eq!(out.status.code(), Some(0), "{args:?}: {}", text(&out));
    text(&out)
}

fn refused(repo: &Path, args: &[&str]) -> String {
    let out = run(repo, MADE, args);
    assert_ne!(out.status.code(), Some(0), "{args:?}: {}", text(&out));
    text(&out)
}

fn commit(repo: &Path) -> std::process::Output {
    run(repo, MADE, &["commit", "--from-worktree", "-m", "mine"])
}

fn seal(repo: &Path, on: &str) {
    ok(repo, &["seal", "--allow-no-audit", "--ref", on]);
}

fn write(repo: &Path, name: &str, bytes: &str) {
    std::fs::write(repo.join(name), bytes).unwrap();
}

/// `heads/main` (current): `a.txt` "one", `s.txt`. `heads/topic`: `a.txt` "two", `s.txt` the same, `t.txt`.
fn two_branches() -> PathBuf {
    let repo = repository("s3d-pair", MADE);
    write(&repo, "a.txt", "one\n");
    write(&repo, "s.txt", "same\n");
    assert_eq!(commit(&repo).status.code(), Some(0));
    seal(&repo, "heads/main");
    ok(
        &repo,
        &["branch", "create", "heads/topic", "--from", "heads/main"],
    );
    ok(&repo, &["branch", "switch", "heads/topic"]);
    write(&repo, "a.txt", "two\n");
    write(&repo, "t.txt", "topic only\n");
    assert_eq!(commit(&repo).status.code(), Some(0));
    seal(&repo, "heads/topic");
    ok(&repo, &["branch", "switch", "heads/main"]);
    repo
}

/// The window: a whole switch to `target`, then the record it had before.
fn stopped_before_the_record(repo: &Path, target: &str) {
    let before = std::fs::read(record(repo)).unwrap();
    ok(repo, &["branch", "switch", target]);
    std::fs::write(record(repo), before).unwrap();
}

/// The operations a commit says it queued, as `kind path` lines.
fn queued(said: &str) -> Vec<String> {
    said.lines()
        .filter_map(|line| line.strip_prefix("  "))
        .filter(|line| {
            [
                "create-file ",
                "edit-text ",
                "delete-file ",
                "replace-binary ",
                "change-perm ",
            ]
            .iter()
            .any(|kind| line.starts_with(kind))
        })
        .map(str::to_string)
        .collect()
}

/// The `prikk cat ...` command a refusal names, as arguments.
fn named_cat(sentence: &str) -> Option<Vec<String>> {
    let start = sentence.find("`prikk cat ")? + "`prikk ".len();
    let end = start + sentence[start..].find('`')?;
    Some(
        sentence[start..end]
            .split(' ')
            .map(str::to_string)
            .collect(),
    )
}

#[test]
fn with_nothing_edited_every_advice_names_the_switch_that_finishes_it() {
    let repo = two_branches();
    stopped_before_the_record(&repo, "heads/topic");

    let said = refused(&repo, &["commit", "--from-worktree", "-m", "mine"]);
    assert!(said.contains("no node-addressed changes"), "{said}");
    assert!(
        said.contains("run `prikk branch switch heads/topic` to write it"),
        "{said}"
    );
    let said = ok(&repo, &["doctor"]);
    assert!(said.contains(NOTICE), "{said}");
    assert!(
        said.contains("run `prikk branch switch heads/topic`"),
        "{said}"
    );
    // A switch elsewhere, and a command that publishes the current branch, name that switch first and no commit.
    let said = refused(&repo, &["branch", "switch", "heads/main"]);
    assert!(
        said.contains("run `prikk branch switch heads/topic`, which writes it, before switching"),
        "{said}"
    );
    assert!(!said.contains("commit"), "{said}");

    let said = ok(&repo, &["branch", "switch", "heads/topic"]);
    assert!(said.contains("brought the worktree up to date"), "{said}");
    assert!(said.contains("files written: 0"), "{said}");
    assert!(!ok(&repo, &["doctor"]).contains(NOTICE));
    ok(&repo, &["branch", "switch", "heads/main"]);
    assert_eq!(std::fs::read(repo.join("a.txt")).unwrap(), b"one\n");
    assert!(!repo.join("t.txt").exists());
    let _ = std::fs::remove_dir_all(repo);
}

/// One edit after the window, then every advice followed: the commit that comes out records that edit and nothing prikk wrote.
#[test]
fn one_edit_beside_the_switchs_writes_is_all_that_any_advice_commits() {
    // (the file, what the user makes of it, what must be queued)
    let edits: [(&str, Option<&str>, &str); 7] = [
        ("s.txt", Some("mine\n"), "edit-text s.txt"),
        ("a.txt", Some("mine\n"), "edit-text a.txt"),
        ("t.txt", Some("mine\n"), "edit-text t.txt"),
        ("a.txt", None, "delete-file a.txt"),
        ("s.txt", None, "delete-file s.txt"),
        ("t.txt", None, "delete-file t.txt"),
        ("u.txt", Some("mine\n"), "create-file u.txt"),
    ];
    for (name, becomes, expected) in edits {
        let repo = two_branches();
        stopped_before_the_record(&repo, "heads/topic");
        let edit = |repo: &Path| match becomes {
            Some(bytes) => write(repo, name, bytes),
            None => std::fs::remove_file(repo.join(name)).unwrap(),
        };
        edit(&repo);
        let doctor = ok(&repo, &["doctor"]);
        assert!(!doctor.contains(NEVER), "{name}: {doctor}");
        let elsewhere = refused(&repo, &["branch", "switch", "heads/main"]);
        assert!(!elsewhere.contains(NEVER), "{name}: {elsewhere}");

        let mut out = commit(&repo);
        if out.status.code() != Some(0) {
            // The refusal names the switch to the current branch; follow it, and what it names in turn.
            let said = text(&out);
            assert!(
                said.contains("prikk branch switch heads/topic"),
                "{name}: {said}"
            );
            assert!(!said.contains(NEVER), "{name}: {said}");
            assert!(
                !said.contains("prikk branch switch heads/main"),
                "{name}: {said}"
            );
            let switched = run(&repo, MADE, &["branch", "switch", "heads/topic"]);
            if switched.status.code() != Some(0) {
                let said = text(&switched);
                assert!(!said.contains(NEVER), "{name}: {said}");
                assert!(!said.contains("commit it"), "{name}: {said}");
                match named_cat(&said) {
                    Some(cat) => {
                        let cat: Vec<&str> = cat.iter().map(String::as_str).collect();
                        ok(&repo, &cat);
                    }
                    None => {
                        assert!(said.contains("move them aside"), "{name}: {said}");
                        std::fs::remove_file(repo.join(name)).unwrap();
                    }
                }
                ok(&repo, &["branch", "switch", "heads/topic"]);
            }
            edit(&repo);
            out = commit(&repo);
        }
        let said = text(&out);
        assert_eq!(out.status.code(), Some(0), "{name}: {said}");
        assert_eq!(queued(&said), [expected], "{name}: {said}");
        let _ = std::fs::remove_dir_all(repo);
    }
}

#[test]
fn a_stopped_self_switch_of_an_unpublished_branch_is_finished_too() {
    let repo = repository("s3d-unborn", MADE);
    for name in ["a.txt", "b.txt"] {
        let out = write_and_commit(&repo, MADE, name, &["--ref", "heads/topic"]);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    }
    seal(&repo, "heads/topic");
    stopped_before_the_record(&repo, "heads/main");
    assert!(!repo.join("a.txt").exists());

    for args in [
        &["branch", "switch", "heads/topic"][..],
        &["branch", "create", "heads/main", "--from", "heads/topic"],
    ] {
        let said = refused(&repo, args);
        assert!(
            said.contains("run `prikk branch switch heads/main`, which writes it"),
            "{args:?}: {said}"
        );
        assert!(!said.contains("commit"), "{args:?}: {said}");
    }
    assert!(ok(&repo, &["doctor"]).contains(NOTICE));
    let said = refused(&repo, &["commit", "--from-worktree", "-m", "mine"]);
    assert!(
        said.contains("run `prikk branch switch heads/main` to write it"),
        "{said}"
    );
    ok(&repo, &["branch", "switch", "heads/main"]);
    ok(&repo, &["branch", "switch", "heads/topic"]);
    assert!(repo.join("a.txt").exists() && repo.join("b.txt").exists());
    let _ = std::fs::remove_dir_all(repo);
}

/// The acceptance is for the switch to the current branch only: a switch between two branches refuses a file the user changed into the target's bytes,
/// with a current record and with a stale one.
#[test]
fn a_switch_between_branches_still_refuses_a_file_changed_into_the_targets_bytes() {
    for record_is_stale in [false, true] {
        let repo = two_branches();
        if record_is_stale {
            ok(
                &repo,
                &["branch", "create", "heads/other", "--from", "heads/main"],
            );
            write(&repo, "o.txt", "elsewhere\n");
            ok(
                &repo,
                &[
                    "commit",
                    "--from-worktree",
                    "--ref",
                    "heads/other",
                    "-m",
                    "o",
                ],
            );
            seal(&repo, "heads/other");
            // The record is of heads/other, the worktree holds its files: nothing to say about heads/main's.
            assert!(!ok(&repo, &["doctor"]).contains(NOTICE));
        }
        write(&repo, "a.txt", "two\n");
        let said = refused(&repo, &["branch", "switch", "heads/topic"]);
        assert!(
            said.contains("not clean against heads/main: a.txt (modified)"),
            "stale={record_is_stale}: {said}"
        );
        // Nothing of prikk's is on disk where the record and heads/main differ, so the commit where it was last written is still offered.
        assert_eq!(
            said.contains(NEVER),
            record_is_stale,
            "stale={record_is_stale}: {said}"
        );
        assert!(!repo.join("t.txt").exists(), "{said}");
        let _ = std::fs::remove_dir_all(repo);
    }
}

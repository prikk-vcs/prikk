//! 0.64.0 Series 2d S1 and S2: **the two routes a `branch switch` still had to leave another branch's files for `commit`.** Through the
//! compiled binary.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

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

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// The worktree's files, sorted.
fn files(repo: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(repo)
        .unwrap()
        .map(Result::unwrap)
        .filter(|entry| entry.file_type().unwrap().is_file())
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// `commit` finds nothing: the worktree holds what its record says.
fn nothing_to_commit(repo: &Path) {
    let out = run(repo, &["commit", "-m", "next"]);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(
        said(&out).contains("no node-addressed changes"),
        "{}",
        said(&out)
    );
}

/// `heads/main`: `a.txt`. `heads/other`: `a.txt`, `e.txt`. The worktree is on `heads/other`, clean, and the pointer then holds `bytes`.
fn on_other_with_the_pointer(tag: &str, bytes: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "base");
    support::ok(
        &support::branch_create(&repo, "heads/other", "heads/main"),
        "branch create",
    );
    run_ok(&repo, &["branch", "switch", "heads/other"]);
    support::generation(&repo, "heads/other", "e.txt", b"e\n", "other");
    std::fs::write(repo.join(".prikk/current-branch"), bytes).unwrap();
    repo
}

/// **S1: over a pointer that names no branch, or is no ref name, the record's tree is the one left.** Perturb: no tree being left: `e.txt`
/// stays and `commit` records it, red.
#[test]
fn a_switch_over_an_unresolvable_pointer_removes_the_records_files() {
    for (tag, bytes) in [("nowhere", "heads/nowhere\n"), ("not-a-ref", "x y\n")] {
        let repo = on_other_with_the_pointer(&format!("v064s2d-s1-{tag}"), bytes);
        std::fs::write(repo.join("u.txt"), "mine\n").unwrap();
        let out = run(&repo, &["branch", "switch", "heads/main"]);
        assert_eq!(out.status.code(), Some(0), "{tag}: {}", said(&out));
        assert!(
            said(&out).contains("the worktree record names heads/other"),
            "{tag}: {}",
            said(&out)
        );
        assert_eq!(files(&repo), ["a.txt", "u.txt"], "{tag}");
        std::fs::remove_file(repo.join("u.txt")).unwrap();
        nothing_to_commit(&repo);
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// A file of the record's tree the user changed is refused as in the way, nothing written: whether the target has it or not.
#[test]
fn a_changed_file_over_an_unresolvable_pointer_is_in_the_way() {
    for (tag, path) in [("target-lacks", "e.txt"), ("target-has", "a.txt")] {
        let repo = on_other_with_the_pointer(&format!("v064s2d-s1-{tag}"), "heads/nowhere\n");
        std::fs::write(repo.join(path), "mine\n").unwrap();
        let out = run(&repo, &["branch", "switch", "heads/main"]);
        assert_eq!(out.status.code(), Some(1), "{tag}: {}", said(&out));
        assert!(
            said(&out).contains("in the way")
                && said(&out).contains(&format!("{path} (changed since the branch being left)")),
            "{tag}: {}",
            said(&out)
        );
        assert_eq!(files(&repo), ["a.txt", "e.txt"], "{tag}");
        std::fs::rename(repo.join(path), repo.join("kept.txt")).unwrap();
        run_ok(&repo, &["branch", "switch", "heads/main"]);
        assert_eq!(files(&repo), ["a.txt", "kept.txt"], "{tag}");
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// With no record either there is nothing to say what the worktree holds: nothing is removed, as before.
#[test]
fn with_no_record_either_nothing_is_removed() {
    let repo = on_other_with_the_pointer("v064s2d-s1-no-record", "heads/nowhere\n");
    std::fs::remove_file(repo.join(".prikk/worktree.baseline")).unwrap();
    let out = run(&repo, &["branch", "switch", "heads/main"]);
    assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    assert!(
        said(&out).contains("there is no worktree record"),
        "{}",
        said(&out)
    );
    assert_eq!(files(&repo), ["a.txt", "e.txt"]);
    let _ = std::fs::remove_dir_all(repo);
}

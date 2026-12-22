//! 0.70.0 Series 4c (4.4): **a nested `sub/.prikk/` repository is named as skipped, by `worktree-status` and by `commit`.** `commit` never reads a `.prikk` below the worktree root (it skips it at
//! any depth); `worktree-status` listed that directory's files as untracked (0.69.0), so the two disagreed and a worktree whose only difference was a nested repository was `changed` for one and
//! *no node-addressed changes* for the other. Now both skip it, and say so: `worktree-status` prints `skipped <path> -- ...` (text) and carries `skipped[]` (JSON, additive, always written, `[]` with none);
//! `commit`'s *no node-addressed changes* sentence names the paths when there are any. With no nested repository the text prints no `skipped` line, the JSON has `skipped: []` and the sentence is the one it was.
//!
//! **Red control** (on the commit sent, in the report): `scan_untracked` not recording a `.prikk` below the root (the files are listed again and `skipped` stays empty): the nested cases fail.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;
use crate::support::json::parse;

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

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// A repository with one committed file, `a.txt`.
fn repository(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    std::fs::write(repo.join("a.txt"), "a\n").unwrap();
    support::ok(
        &run(&repo, &["commit", "--from-worktree", "-m", "a"]),
        "commit",
    );
    support::ok(&run(&repo, &["seal", "--allow-no-audit"]), "seal");
    repo
}

/// What a nested repository leaves: `sub/.prikk/FORMAT` and a file or two beside it.
fn nest(repo: &Path, at: &str) {
    let dir = repo.join(at).join(".prikk");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("FORMAT"), "10\n").unwrap();
    std::fs::write(dir.join("other"), "x\n").unwrap();
}

const WORDS: &str = "a nested repository's own `.prikk`";

/// **With no nested repository nothing is said:** no `skipped` line, `skipped: []`, and the sentence of a clean worktree is the one it was.
#[test]
fn with_no_nested_repository_nothing_is_skipped() {
    let repo = repository("s4c-nest-none");
    let text = run(&repo, &["worktree-status"]);
    assert_eq!(text.status.code(), Some(0), "{}", said(&text));
    assert!(!said(&text).contains("skipped"), "{}", said(&text));
    let json = run(&repo, &["worktree-status", "--format", "json"]);
    let value = parse(&String::from_utf8_lossy(&json.stdout));
    assert!(value.get("skipped").as_array().is_empty());
    let commit = run(&repo, &["commit", "--from-worktree", "-m", "nothing"]);
    assert_eq!(commit.status.code(), Some(1), "{}", said(&commit));
    assert!(
        said(&commit).contains("worktree has no node-addressed changes to commit")
            && !said(&commit).contains("skipped"),
        "{}",
        said(&commit)
    );
}

/// **A nested repository is named as skipped, in text and in JSON, and the worktree is clean:** its files are not listed as untracked, and `commit` agrees (*no node-addressed changes*, naming it).
#[test]
fn a_nested_repository_is_named_as_skipped_and_its_files_are_not_untracked() {
    let repo = repository("s4c-nest-one");
    nest(&repo, "sub");

    let text = run(&repo, &["worktree-status"]);
    let out = said(&text);
    assert_eq!(text.status.code(), Some(0), "{out}");
    assert!(
        out.contains("worktree: clean against baseline")
            && out.contains("skipped paths: 1")
            && out.contains(&format!("  skipped sub/.prikk — {WORDS}")),
        "{out}"
    );
    assert!(!out.contains("untracked sub/"), "{out}");

    let json = run(&repo, &["worktree-status", "--format", "json"]);
    assert_eq!(json.status.code(), Some(0), "{}", said(&json));
    let value = parse(&String::from_utf8_lossy(&json.stdout));
    let skipped = value.get("skipped").as_array();
    assert_eq!(skipped.len(), 1, "{value:?}");
    assert_eq!(skipped[0].get("path").as_str(), "sub/.prikk");
    assert_eq!(skipped[0].get("kind").as_str(), "nested-repository");
    assert!(skipped[0].get("detail").as_str().contains(WORDS));
    assert!(value.get("changes").as_array().is_empty(), "{value:?}");

    let commit = run(&repo, &["commit", "--from-worktree", "-m", "nothing"]);
    assert_eq!(commit.status.code(), Some(1), "{}", said(&commit));
    assert!(
        said(&commit).contains("worktree has no node-addressed changes to commit; skipped, because commit never reads a nested repository's own `.prikk`: sub/.prikk"),
        "{}",
        said(&commit)
    );
}

/// **The nested repository's own worktree files are not hidden:** `sub/a.txt` beside `sub/.prikk/` is an ordinary untracked file, and the nested directory is still named.
#[test]
fn files_beside_a_nested_repository_are_still_listed() {
    let repo = repository("s4c-nest-beside");
    nest(&repo, "sub");
    std::fs::write(repo.join("sub").join("a.txt"), "inner\n").unwrap();
    let text = said(&run(&repo, &["worktree-status"]));
    assert!(
        text.contains("untracked sub/a.txt")
            && text.contains("skipped sub/.prikk")
            && !text.contains("sub/.prikk/FORMAT"),
        "{text}"
    );
}

/// **Any depth, every one, in order:** `a/b/.prikk/` and `sub/.prikk/` are both named, sorted, in text and in JSON.
#[test]
fn nested_repositories_at_any_depth_are_named_in_order() {
    let repo = repository("s4c-nest-deep");
    nest(&repo, "sub");
    nest(&repo, "a/b");
    let json = run(&repo, &["worktree-status", "--format", "json"]);
    let value = parse(&String::from_utf8_lossy(&json.stdout));
    let paths: Vec<&str> = value
        .get("skipped")
        .as_array()
        .iter()
        .map(|entry| entry.get("path").as_str())
        .collect();
    assert_eq!(paths, ["a/b/.prikk", "sub/.prikk"]);
    let commit = said(&run(&repo, &["commit", "--from-worktree", "-m", "nothing"]));
    assert!(
        commit.contains("own `.prikk` entries: a/b/.prikk, sub/.prikk"),
        "{commit}"
    );
}

/// **A change elsewhere still commits, with the nested repository left out:** `commit` records the new file and not the nested directory, as it always did.
#[test]
fn commit_with_a_change_ignores_the_nested_repository_as_before() {
    let repo = repository("s4c-nest-commit");
    nest(&repo, "sub");
    std::fs::write(repo.join("b.txt"), "b\n").unwrap();
    let commit = run(&repo, &["commit", "--from-worktree", "-m", "b"]);
    assert_eq!(commit.status.code(), Some(0), "{}", said(&commit));
    assert!(!said(&commit).contains("sub/.prikk"), "{}", said(&commit));
}

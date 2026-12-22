//! 0.70.0 Series 4c-fix (3.2): **an ignore rule silences a skipped nested repository's name.** 0.69.0's `worktree-status` said nothing about `sub/.prikk` when `.prikkignore` named it; 4c printed
//! *skipped sub/.prikk* on every run, because both walks tested for `.prikk` before the ignore rules, so a person who had said *ignore this* could not make the line go away.
//!
//! With a rule that covers the nested directory (`sub/.prikk`, or `sub/`), `worktree-status` (text and JSON `skipped`) and `commit`'s *no node-addressed changes* name nothing; the directory is
//! still never read (none of its files is listed). A rule for **another** path leaves the name where it was. Without a rule it is named (4c's own test).
//!
//! **Red control** (on the commit sent, in the report): the `.prikk` test before the ignore rule again, in each walk.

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

/// A repository whose committed files are `a.txt` and a `.prikkignore` with `rules`, and a nested repository `sub/.prikk/`.
fn repository(tag: &str, rules: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    std::fs::write(repo.join("a.txt"), "a\n").unwrap();
    std::fs::write(repo.join(".prikkignore"), rules).unwrap();
    support::ok(
        &run(&repo, &["commit", "--from-worktree", "-m", "a"]),
        "commit",
    );
    support::ok(&run(&repo, &["seal", "--allow-no-audit"]), "seal");
    let dir = repo.join("sub").join(".prikk");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("FORMAT"), "10\n").unwrap();
    repo
}

/// What the three surfaces say about the nested directory: `(text names it, JSON `skipped` paths, commit's sentence names it)`.
fn named(repo: &Path) -> (bool, Vec<String>, bool) {
    let text = run(repo, &["worktree-status"]);
    let out = said(&text);
    // Never read: none of its files is a change, whatever the rules say.
    assert!(!out.contains("untracked sub/"), "{out}");
    assert_eq!(text.status.code(), Some(0), "{out}");
    let json = run(repo, &["worktree-status", "--format", "json"]);
    let value = parse(&String::from_utf8_lossy(&json.stdout));
    assert!(value.get("changes").as_array().is_empty(), "{value:?}");
    let paths = value
        .get("skipped")
        .as_array()
        .iter()
        .map(|entry| entry.get("path").as_str().to_string())
        .collect();
    let commit = run(repo, &["commit", "--from-worktree", "-m", "nothing"]);
    let sentence = said(&commit);
    assert_eq!(commit.status.code(), Some(1), "{sentence}");
    assert!(
        sentence.contains("worktree has no node-addressed changes to commit"),
        "{sentence}"
    );
    (
        out.contains("skipped sub/.prikk"),
        paths,
        sentence.contains("sub/.prikk"),
    )
}

/// **A rule that names the directory silences it, on both commands and in the JSON.**
#[test]
fn a_rule_naming_the_nested_directory_silences_its_name() {
    let repo = repository("s4cfix-ign-exact", "sub/.prikk\n");
    assert_eq!(named(&repo), (false, vec![], false));
}

/// **A rule that covers a parent does too** (`sub/`: the walk never enters it).
#[test]
fn a_rule_naming_the_parent_silences_its_name() {
    let repo = repository("s4cfix-ign-parent", "sub/\n");
    assert_eq!(named(&repo), (false, vec![], false));
}

/// **A rule for another path does not**: the name is where 4c put it.
#[test]
fn a_rule_for_another_path_leaves_the_name() {
    let repo = repository("s4cfix-ign-other", "other/.prikk\n");
    assert_eq!(named(&repo), (true, vec!["sub/.prikk".to_string()], true));
}

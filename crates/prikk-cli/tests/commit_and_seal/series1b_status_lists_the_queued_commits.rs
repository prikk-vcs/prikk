//! 0.71.0 Series 1b, item 1: the text of `prikk status` lists the queued commits, oldest first (short id, the first line of the message, how many operations), at most 10, then
//! *and N more: `prikk status --format json` lists all of them*. Nothing for an empty queue; control characters shown escaped; the JSON is the one it was.
//!
//! Perturb: list the newest first, or all of them, or print the whole message, or leave the control characters raw: each test below goes red.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;
use std::path::PathBuf;

fn repo(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("prikk-cli-s1b-{tag}-{}", support::unique_suffix()));
    std::fs::create_dir_all(&dir).unwrap();
    support::init(&dir);
    dir
}

fn commit(repo: &std::path::Path, file: &str, message: &str) {
    std::fs::write(repo.join(file), format!("{file}\n")).unwrap();
    support::ok(
        &support::commit(repo, "heads/main", message),
        &format!("commit {file}"),
    );
}

fn status(repo: &std::path::Path) -> String {
    let out = support::prikk(repo).arg("status").output().unwrap();
    support::ok(&out, "status");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The lines `status` prints after `queued patches:` that belong to the list (two spaces in).
fn listed(text: &str) -> Vec<&str> {
    text.lines()
        .skip_while(|line| !line.starts_with("queued patches:"))
        .skip(1)
        .take_while(|line| line.starts_with("  "))
        .collect()
}

#[test]
fn an_empty_queue_prints_no_list() {
    let repo = repo("empty");
    let text = status(&repo);
    assert!(text.contains("queued patches: 0"), "{text}");
    assert!(listed(&text).is_empty(), "{text}");
}

#[test]
fn three_commits_are_listed_oldest_first_with_the_first_line_of_the_message_and_the_operations() {
    let repo = repo("three");
    commit(&repo, "a.txt", "first one\nits second line");
    commit(&repo, "b.txt", "second one");
    commit(&repo, "c.txt", "third one");
    let text = status(&repo);
    let lines = listed(&text);
    assert_eq!(lines.len(), 3, "{text}");
    for (line, message) in lines.iter().zip(["first one", "second one", "third one"]) {
        assert!(
            line.ends_with(&format!("{message}  (1 operation)")),
            "{line}"
        );
        assert!(!line.contains("second line"), "{line}");
    }
    // The short id is the first 8 hex digits of the patch id that `status --format json` names, in the same order.
    let json = support::prikk(&repo)
        .args(["status", "--format", "json"])
        .output()
        .unwrap();
    let json = String::from_utf8_lossy(&json.stdout).into_owned();
    let mut at = 0;
    for line in &lines {
        let short = line.trim_start().split(' ').next().unwrap();
        assert_eq!(short.len(), 8, "{line}");
        let found = json[at..]
            .find(&format!("\"patch_id\": \"{short}"))
            .unwrap_or_else(|| panic!("{short} is not the next patch of the JSON:\n{json}"));
        at += found + 1;
    }
    assert!(!text.contains("and "), "{text}");
}

#[test]
fn twelve_commits_list_ten_and_say_how_to_list_the_rest() {
    let repo = repo("twelve");
    for index in 1..=12 {
        commit(&repo, &format!("f{index}.txt"), &format!("commit {index}"));
    }
    let text = status(&repo);
    let lines = listed(&text);
    assert_eq!(lines.len(), 11, "{text}");
    assert!(lines[0].contains("commit 1  "), "{}", lines[0]);
    assert!(lines[9].contains("commit 10  "), "{}", lines[9]);
    assert_eq!(
        lines[10],
        "  and 2 more: `prikk status --format json` lists all of them"
    );
}

#[test]
fn a_control_character_in_a_message_is_shown_escaped() {
    let repo = repo("control");
    commit(&repo, "a.txt", "red \u{1b}[31m text");
    let text = status(&repo);
    assert!(!text.contains('\u{1b}'), "{text:?}");
    assert!(text.contains("red \\u{1b}[31m text"), "{text}");
}

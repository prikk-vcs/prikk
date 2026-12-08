//! 0.66.0 Series 3 fix 1: **a checkpoint copy a read needs and cannot read costs that read the shortcut, not the answer.** A checkpoint stores
//! every file's content; for an edited text file no patch's replay reads that stored copy, since an edit replays from spans. So with one byte of
//! it flipped, the history still holds the file: `cat` of it and `tree` warn that the snapshot failed validation, replay the whole history and
//! answer, as before 0.66.0. A read that never needs the copy succeeds without a warning, and `verify` finds the damage.
//!
//! Two places read a checkpoint file, one test each: the reader that prints it (no block after the checkpoint names the file), and the replay of a
//! later block that edits it.
//!
//! **Red controls:** remove the fallback in `point_reading::over_point_files` and the first test goes red; remove the one in
//! `anchor::replay_chain_capturing` and the second does.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

const WARNING: &str = "this report replayed the whole history instead";
const MARKER: &str = "EDITED-MARKER-0123456789";

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn ok(repo: &Path, args: &[&str]) {
    let output = run(repo, args);
    support::ok(&output, &args.join(" "));
}

fn text_of(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn edited() -> String {
    format!("{MARKER}-ABCDEFGHIJKLMNOPQRSTUV text\n")
}

/// `a.txt` and `t.txt`, `t.txt` then edited, sealed into the root block, which carries a checkpoint holding the edited text.
fn repo_with_an_edited_file_in_a_checkpoint(name: &str) -> PathBuf {
    let repo = support::unique_repo(name);
    ok(&repo, &["setup", "."]);
    std::fs::write(repo.join("a.txt"), b"intact\n").unwrap();
    std::fs::write(repo.join("t.txt"), b"original text\n").unwrap();
    ok(&repo, &["commit", "-m", "two files"]);
    std::fs::write(repo.join("t.txt"), edited()).unwrap();
    ok(&repo, &["commit", "-m", "edit t"]);
    ok(&repo, &["seal", "--allow-no-audit"]);
    repo
}

/// One byte of the checkpoint's copy of the edited text. The Blob container holds the marker once: the checkpoint's copy.
fn damage_the_checkpoint_copy(repo: &Path) {
    let container = repo.join(".prikk/containers/blob/a.container");
    let mut bytes = std::fs::read(&container).unwrap();
    let found: Vec<usize> = bytes
        .windows(MARKER.len())
        .enumerate()
        .filter_map(|(at, window)| (window == MARKER.as_bytes()).then_some(at))
        .collect();
    assert_eq!(found.len(), 1, "one stored copy of the edited text");
    bytes[found[0] + 30] ^= 0x01;
    std::fs::write(&container, &bytes).unwrap();
}

fn answers_with_the_warning(repo: &Path, args: &[&str]) -> Output {
    let output = run(repo, args);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}: {}",
        args.join(" "),
        text_of(&output)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(WARNING) && stderr.contains("failed validation"),
        "{}: {stderr}",
        args.join(" ")
    );
    output
}

fn answers_without_a_warning(repo: &Path, args: &[&str]) -> Output {
    let output = run(repo, args);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}: {}",
        args.join(" "),
        text_of(&output)
    );
    assert!(
        output.stderr.is_empty(),
        "{}: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn verify_finds_it(repo: &Path) {
    let verify = run(repo, &["verify"]);
    assert_eq!(verify.status.code(), Some(1), "{}", text_of(&verify));
}

#[test]
fn a_read_of_a_file_with_a_damaged_checkpoint_copy_replays_the_history() {
    let repo = repo_with_an_edited_file_in_a_checkpoint("s066f1-reader");
    let sound_tree = run(&repo, &["tree"]).stdout;
    let sound_tree_json = run(&repo, &["tree", "--format", "json"]).stdout;
    let sound_cat_json = run(&repo, &["cat", "--path", "t.txt", "--format", "json"]).stdout;
    damage_the_checkpoint_copy(&repo);

    let cat = answers_with_the_warning(&repo, &["cat", "--path", "t.txt"]);
    assert_eq!(cat.stdout, edited().as_bytes());
    let json = answers_with_the_warning(&repo, &["cat", "--path", "t.txt", "--format", "json"]);
    assert_eq!(json.stdout, sound_cat_json);
    let tree = answers_with_the_warning(&repo, &["tree"]);
    assert_eq!(tree.stdout, sound_tree);
    let tree_json = answers_with_the_warning(&repo, &["tree", "--format", "json"]);
    assert_eq!(tree_json.stdout, sound_tree_json);
    // The bound is judged on the answer, after the fallback.
    let bounded = run(&repo, &["cat", "--path", "t.txt", "--max-bytes", "3"]);
    assert_eq!(bounded.status.code(), Some(1), "{}", text_of(&bounded));
    assert!(bounded.stdout.is_empty(), "{:?}", bounded.stdout);

    // Neither call needs the damaged copy.
    let other = answers_without_a_warning(&repo, &["cat", "--path", "a.txt"]);
    assert_eq!(other.stdout, b"intact\n");
    answers_without_a_warning(&repo, &["tree", "--prefix", "a.txt"]);

    verify_finds_it(&repo);
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_later_block_that_edits_a_file_with_a_damaged_checkpoint_copy_replays_the_history() {
    let repo = repo_with_an_edited_file_in_a_checkpoint("s066f1-replay");
    let after = format!("{}a line the second block added\n", edited());
    std::fs::write(repo.join("t.txt"), &after).unwrap();
    ok(&repo, &["commit", "-m", "edit t again"]);
    ok(&repo, &["seal", "--allow-no-audit"]);
    let sound_tree = run(&repo, &["tree"]).stdout;
    damage_the_checkpoint_copy(&repo);

    let cat = answers_with_the_warning(&repo, &["cat", "--path", "t.txt"]);
    assert_eq!(cat.stdout, after.as_bytes());
    // The replay of the second block needs the copy, so every read of this point does, whatever it prints.
    let other = answers_with_the_warning(&repo, &["cat", "--path", "a.txt"]);
    assert_eq!(other.stdout, b"intact\n");
    let tree = answers_with_the_warning(&repo, &["tree"]);
    assert_eq!(tree.stdout, sound_tree);

    verify_finds_it(&repo);
    let _ = std::fs::remove_dir_all(&repo);
}

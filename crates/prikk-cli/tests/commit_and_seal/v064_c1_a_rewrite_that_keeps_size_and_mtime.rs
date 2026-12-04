//! 0.64.0 C1, through the compiled binary: **`commit` does not trust a rewrite that keeps the size and the modification time.** Through 0.63.0 the commit index trusted both alone,
//! so a file rewritten with the same length and the same time (an archive extracted again with fixed timestamps, `cp -p`) was left out of the commit while `worktree-status`
//! said it was modified. The entry now also holds the change time and the file's identity.
//!
//! **Red control** (`.git-exclude/logs/0.64.0-series-1b/c1-red.log`): the change stamp dropped from the comparison.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::support;

const FIXED: u64 = 1_700_000_000;

fn set_mtime(path: &Path, time: SystemTime) {
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}

fn write_with_fixed_time(path: &Path, bytes: &[u8]) {
    std::fs::write(path, bytes).unwrap();
    set_mtime(path, UNIX_EPOCH + Duration::from_secs(FIXED));
}

fn said(repo: &Path, args: &[&str]) -> String {
    let out = support::prikk(repo).args(args).output().unwrap();
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// A repository with `b.txt` committed under a fixed modification time, and its entry in the cache.
fn with_b_cached(tag: &str) -> std::path::PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    write_with_fixed_time(&repo.join("b.txt"), b"one\n");
    // So that the entry is recorded: the racy-entry rule leaves out a file changed in the commit's own tick.
    std::thread::sleep(Duration::from_millis(50));
    support::ok(&support::commit(&repo, "heads/main", "b"), "commit b");
    let cache = std::fs::read_to_string(repo.join(".prikk/cache/commit-index.v2")).unwrap();
    assert!(cache.contains("b.txt\t4\t1700000000\t"), "{cache}");
    repo
}

fn commit_takes_the_edit(repo: &Path) {
    assert!(said(repo, &["worktree-status"]).contains("b.txt"));
    std::fs::write(repo.join("n.txt"), b"new\n").unwrap();
    let out = support::commit(repo, "heads/main", "edit");
    support::ok(&out, "commit");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(text.contains("b.txt"), "the edit is recorded: {text}");
    let status = said(repo, &["worktree-status"]);
    assert!(!status.contains("b.txt"), "{status}");
    support::ok(
        &support::prikk(repo).arg("verify").output().unwrap(),
        "verify",
    );
}

#[test]
fn the_same_size_and_mtime_set_again_is_read() {
    let repo = with_b_cached("v064-c1-normalized");
    write_with_fixed_time(&repo.join("b.txt"), b"two\n");
    commit_takes_the_edit(&repo);
    let _ = std::fs::remove_dir_all(repo);
}

/// Another file of the same size and time moved over the name: another identity as well.
#[test]
fn another_file_with_the_same_size_and_mtime_at_the_name_is_read() {
    let repo = with_b_cached("v064-c1-moved");
    write_with_fixed_time(&repo.join(".other"), b"two\n");
    std::fs::rename(repo.join(".other"), repo.join("b.txt")).unwrap();
    commit_takes_the_edit(&repo);
    let _ = std::fs::remove_dir_all(repo);
}

/// The retired cache of 0.63.0 and earlier is not read, and goes when the new one is written.
#[test]
fn the_retired_cache_file_is_not_read_and_is_removed() {
    let repo = with_b_cached("v064-c1-retired");
    let retired = repo.join(".prikk/cache/commit-index.v1");
    std::fs::write(&retired, "PRIKK-COMMIT-INDEX-V1\n").unwrap();
    std::fs::write(repo.join("n.txt"), b"new\n").unwrap();
    support::ok(&support::commit(&repo, "heads/main", "n"), "commit");
    assert!(!retired.exists());
    let _ = std::fs::remove_dir_all(repo);
}

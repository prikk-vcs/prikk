//! 0.65.0 Series 1 F: **`.prikk` is a symbolic link.** The repository root is opened with `O_NOFOLLOW | O_DIRECTORY`, so a link has always been refused, as
//! `i/o error: Not a directory (os error 20)`. Every command meets it at the one open, and every command now says what it is: *`.prikk` is a symbolic link
//! (to <target>); prikk does not follow one for its repository directory: use the directory itself*. Exit 1, nothing written, and nothing followed: the
//! repository the link points at is byte for byte what it was.
//!
//! **Red control:** removing the helper's call at any of the four open sites in `layout.rs` and `init_run.rs` (`new`, `open_allowing_lost_marker`, the unread-marker open
//! `setup` uses, and `init`'s own) brings back the `Not a directory` words for the commands that open there, and this test goes red for them.

#![cfg(unix)]
#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::os::unix::fs::symlink;
use std::path::Path;

use crate::support;

const SENTENCE: &str = ".prikk is a symbolic link";
const NOT_FOLLOWED: &str = "prikk does not follow one for its repository directory";

fn sound_repository(tag: &str) -> std::path::PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    std::fs::write(repo.join("a.md"), "a\n").unwrap();
    assert!(support::commit(&repo, "heads/main", "a").status.success());
    assert!(support::seal(&repo, "heads/main").status.success());
    repo
}

fn run(dir: &Path, args: &[&str]) -> std::process::Output {
    support::prikk(dir).args(args).output().unwrap()
}

/// Every command that opens a repository, beside a `.prikk` that is a link to a sound repository (absolute, then relative): each refuses in words,
/// exits 1, writes nothing to the repository the link points at, and creates nothing in the linking directory.
#[test]
fn every_command_names_a_symlinked_prikk_and_follows_nothing() {
    let sound = sound_repository("s065f-sound");
    let before = support::store_bytes(&sound);
    for relative in [false, true] {
        let dir = support::unique_repo("s065f-link");
        let target = if relative {
            let dir_name = sound.file_name().unwrap().to_string_lossy().into_owned();
            // `dir` and `sound` share a parent (the temp directory), so the relative target is one level up.
            std::path::PathBuf::from(format!("../{dir_name}/.prikk"))
        } else {
            sound.join(".prikk")
        };
        symlink(&target, dir.join(".prikk")).unwrap();
        let listing = |d: &Path| {
            let mut names: Vec<_> = std::fs::read_dir(d)
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect();
            names.sort();
            names
        };
        let listed = listing(&dir);
        for args in [
            &["init"][..],
            &["status"],
            &["log"],
            &["verify"],
            &["doctor"],
            &["worktree-status"],
            &["commit", "-m", "z"],
            &["branch", "list"],
            &["tag", "list"],
            &["tree"],
            &["format", "show"],
        ] {
            let out = run(&dir, args);
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert_eq!(out.status.code(), Some(1), "{args:?}: {stderr}");
            assert!(
                stderr.contains(SENTENCE) && stderr.contains(NOT_FOLLOWED),
                "{args:?} (relative: {relative}) must say what it is: {stderr}"
            );
            assert!(
                !stderr.contains("Not a directory"),
                "{args:?}: the bare errno is not the answer: {stderr}"
            );
        }
        let setup = support::prikk(&dir)
            .arg("setup")
            .arg(&dir)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&setup.stderr);
        assert_eq!(setup.status.code(), Some(1), "setup: {stderr}");
        assert!(stderr.contains(SENTENCE), "setup: {stderr}");
        assert_eq!(listing(&dir), listed, "a refusal created something here");
        assert_eq!(
            support::store_bytes(&sound),
            before,
            "the repository the link points at must be byte for byte what it was (relative: {relative})"
        );
    }
}

/// A link to nothing reads the same, and `.prikk` is still the link afterwards (nothing replaced it).
#[test]
fn a_dangling_symlinked_prikk_reads_the_same() {
    let dir = support::unique_repo("s065f-dangling");
    symlink(dir.join("nowhere"), dir.join(".prikk")).unwrap();
    for args in [&["init"][..], &["status"]] {
        let out = run(&dir, args);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {stderr}");
        assert!(stderr.contains(SENTENCE), "{args:?}: {stderr}");
    }
    assert!(
        std::fs::symlink_metadata(dir.join(".prikk"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

/// A `.prikk` that is a real directory is not this: nothing changes for it.
#[test]
fn a_real_prikk_directory_is_not_refused() {
    let repo = sound_repository("s065f-real");
    let out = run(&repo, &["status"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(!String::from_utf8_lossy(&out.stderr).contains(SENTENCE));
}

//! 0.66.0 Series 1 W4: **`.prikk` is a regular file** (or a FIFO, or anything else that is not a directory and not a link). The repository root is opened with
//! `O_NOFOLLOW | O_DIRECTORY`, so it has always been refused, as `i/o error: Not a directory (os error 20)`: the words 0.65.0 replaced for a link. Every command that
//! opens a repository, and `init` and `setup`, now says what it is: *`.prikk` is not a directory (it is a regular file); prikk keeps a repository in a directory
//! named `.prikk`: move the file out of the way to use prikk here*. Exit 1, nothing written, and the file is never read or changed: it is the user's.
//!
//! **The ids:** the forms that answer `refused` for a link answer `refused` here; `cat` and `extract` keep `not-a-repository`, the id they give for every repository
//! they cannot open.
//!
//! **Red control:** making the helper return `Ok` for anything that is not a symbolic link (the regular-file half deleted) brings back `Not a directory` for every
//! command here, and this test goes red; so does removing its call at any one of the four open sites in `layout.rs` and `init_run.rs` (`new`,
//! `open_allowing_lost_marker`, the unread-marker open `setup` uses, and `init`'s own), for the commands that open there.
//!
//! **Windows:** a regular file named `.prikk` is the same case there, so the regular-file test runs there too. Before this round, by reading the code (not
//! measured: no Windows machine ran it), `validate_directory_not_reparse_point` refused it as `i/o error: expected a directory: <path>`.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;

use crate::support;

const SENTENCE_FILE: &str = ".prikk is not a directory (it is a regular file)";
const WAY_OUT: &str = "prikk keeps a repository in a directory named .prikk: move the file out of the way to use prikk here";

fn run(dir: &Path, args: &[&str]) -> std::process::Output {
    support::prikk(dir).args(args).output().unwrap()
}

fn listing(dir: &Path) -> Vec<std::ffi::OsString> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    names.sort();
    names
}

/// Every command that opens a repository, beside a `.prikk` that is a regular file: each refuses in words, exits 1, creates nothing in the directory, and leaves the
/// file's bytes as they were. The forms with a `--format json` refusal carry the same ids as for a link.
#[test]
fn every_command_names_a_prikk_that_is_a_file_and_touches_nothing() {
    let dir = support::unique_repo("s066w4-file");
    let bytes = b"not a repository: somebody's notes\n";
    std::fs::write(dir.join(".prikk"), bytes).unwrap();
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
        &["branch", "create", "heads/x"],
        &["branch", "reopen", "heads/x"],
        &["tag", "list"],
        &["tree"],
        &["format", "show"],
        &["format", "upgrade"],
        // `unlock` opens the repository allowing a lost format marker: the one command here that reaches `open_allowing_lost_marker`.
        &["unlock"],
        &["mv", "a.md", "b.md"],
    ] {
        let out = run(&dir, args);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {stderr}");
        assert!(
            stderr.contains(SENTENCE_FILE) && stderr.contains(WAY_OUT),
            "{args:?} must say what it is and how to get out: {stderr}"
        );
        assert!(
            !stderr.contains("Not a directory") && !stderr.contains("expected a directory"),
            "{args:?}: the bare operating-system error is not the answer: {stderr}"
        );
        assert!(
            !stderr.contains("delete") && !stderr.contains("remove"),
            "{args:?}: the file is the user's, so the advice is to move it, never to delete it: {stderr}"
        );
    }
    let setup = support::prikk(&dir)
        .arg("setup")
        .arg(&dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&setup.stderr);
    assert_eq!(setup.status.code(), Some(1), "setup: {stderr}");
    assert!(stderr.contains(SENTENCE_FILE), "setup: {stderr}");
    assert_eq!(
        std::fs::read(dir.join(".prikk")).unwrap(),
        bytes,
        "the file's bytes must be what they were"
    );
    assert!(
        std::fs::symlink_metadata(dir.join(".prikk"))
            .unwrap()
            .is_file(),
        "`.prikk` must still be the regular file"
    );
    assert_eq!(listing(&dir), listed, "a refusal created something here");
}

/// The ids, as for a link: `status`, `log`, `tree` and the other forms answer `refused`; `cat` and `extract` answer `not-a-repository`, with the new words.
#[test]
fn the_json_ids_are_a_links_and_cat_and_extract_keep_theirs() {
    let dir = support::unique_repo("s066w4-ids");
    std::fs::write(dir.join(".prikk"), b"x").unwrap();
    for args in [
        &["status", "--format", "json"][..],
        &["log", "--format", "json"],
        &["tree", "--format", "json"],
        &["verify", "--format", "json"],
        &["init", "--format", "json"],
        // 0.66.0 fix 1: the one of the three forms the first table missed (`trust maintainer check`, `trust import`, `trust apply`) that takes no file.
        &[
            "trust",
            "maintainer",
            "check",
            "--key-id",
            "k",
            "--format",
            "json",
        ],
    ] {
        let out = run(&dir, args);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {stdout}");
        assert!(
            stdout.contains("\"refusal\": \"refused\"") && stdout.contains(SENTENCE_FILE),
            "{args:?} must be refusal-v1's `refused`, in the new words: {stdout}"
        );
    }
    let extract_to = dir.join("out");
    let extract_to = extract_to.to_str().unwrap();
    for args in [
        &["cat", "--path", "a.md", "--format", "json"][..],
        &["extract", "--format", "json", extract_to],
    ] {
        let out = run(&dir, args);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {stdout}");
        assert!(
            stdout.contains("\"refusal\": \"not-a-repository\"") && stdout.contains(SENTENCE_FILE),
            "{args:?} keeps `not-a-repository`, in the new words: {stdout}"
        );
    }
    assert!(!dir.join("out").exists(), "`extract` wrote its target");
}

/// A FIFO named `.prikk` is the same case, and the refusal names the kind. Nothing opens it (an open of a FIFO for reading would wait for a writer).
#[cfg(unix)]
#[test]
fn a_prikk_that_is_a_fifo_is_named_as_one() {
    let dir = support::unique_repo("s066w4-fifo");
    let made = std::process::Command::new("mkfifo")
        .arg(dir.join(".prikk"))
        .status()
        .unwrap();
    assert!(made.success(), "mkfifo");
    for args in [&["status"][..], &["init"], &["commit", "-m", "z"]] {
        let out = run(&dir, args);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {stderr}");
        assert!(
            stderr.contains(".prikk is not a directory (it is a FIFO)") && stderr.contains(WAY_OUT),
            "{args:?}: {stderr}"
        );
    }
    let setup = support::prikk(&dir)
        .arg("setup")
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(setup.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&setup.stderr).contains("(it is a FIFO)"),
        "setup: {}",
        String::from_utf8_lossy(&setup.stderr)
    );
    use std::os::unix::fs::FileTypeExt;
    assert!(
        std::fs::symlink_metadata(dir.join(".prikk"))
            .unwrap()
            .file_type()
            .is_fifo(),
        "`.prikk` must still be the FIFO"
    );
}

/// A link keeps its own sentence (F's), and a real directory is not this.
#[cfg(unix)]
#[test]
fn a_link_keeps_its_own_words_and_a_directory_is_not_refused() {
    let dir = support::unique_repo("s066w4-link");
    std::os::unix::fs::symlink(dir.join("nowhere"), dir.join(".prikk")).unwrap();
    let out = run(&dir, &["status"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains(".prikk is a symbolic link"), "{stderr}");
    assert!(!stderr.contains("is not a directory"), "{stderr}");

    let repo = support::unique_repo("s066w4-real");
    support::init(&repo);
    let out = run(&repo, &["status"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(!String::from_utf8_lossy(&out.stderr).contains("is not a directory"));
}

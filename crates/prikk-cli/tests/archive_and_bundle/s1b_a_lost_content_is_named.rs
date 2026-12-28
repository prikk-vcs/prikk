//! 0.72.0 Series 1b, through the compiled binary: **a content the history needs and an archive does not carry is named.**
//!
//! A repository that lost a blob its history needs (the blob container cut short, the object index rebuilt: `doctor --repair-index`) still exports an archive, and the archive was
//! "internally consistent" without a word of it: a sealed patch's own blob references are never existence-checked, by the store's standing design. `archive verify` now names the
//! object, what needs it, and the way out; a plain `archive import` of it **still succeeds** (it may be somebody's only backup) and says the same on stderr; the way out, walked here, is a sound
//! archive of the history imported over it, then `verify` 0. **Not a hole, and not listed:** the old content a file delete names (0.71.0), which no object holds.
//!
//! Red on 0.71.0: `archive verify` says nothing of it, and the import prints no word.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;
use std::path::{Path, PathBuf};
use std::process::Output;

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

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

fn commit_and_seal(repo: &Path, message: &str) {
    support::ok(&support::commit(repo, "heads/main", message), message);
    support::ok(&support::seal(repo, "heads/main"), "seal");
}

fn receiver(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    repo
}

fn blob_container(repo: &Path) -> PathBuf {
    repo.join(".prikk/containers/blob/a.container")
}

/// A repository whose history needs the blob of `t.txt` (and, `with_delete`, deletes the file after), a sound archive of it (`good`), the blob lost and the index rebuilt, and the archive
/// of that (`lost`).
fn lost_content(tag: &str, with_delete: bool) -> (PathBuf, PathBuf, PathBuf) {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    std::fs::write(repo.join("k.txt"), b"k\n").unwrap();
    commit_and_seal(&repo, "k");
    let container = blob_container(&repo);
    let kept = std::fs::metadata(&container).unwrap().len();
    std::fs::write(repo.join("t.txt"), b"one\n").unwrap();
    commit_and_seal(&repo, "t");
    if with_delete {
        std::fs::remove_file(repo.join("t.txt")).unwrap();
        commit_and_seal(&repo, "delete t");
    }
    let good = repo.join("good.prepo");
    support::ok(
        &run(&repo, &["archive", "export", good.to_str().unwrap()]),
        "the sound archive",
    );
    std::fs::OpenOptions::new()
        .write(true)
        .open(&container)
        .unwrap()
        .set_len(kept)
        .unwrap();
    std::fs::remove_file(repo.join(".prikk/containers/index.container")).unwrap();
    let repair = run(&repo, &["doctor", "--repair-index"]);
    assert!(
        said(&repair).contains("object index: rebuilt from containers"),
        "{}",
        said(&repair)
    );
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(1));
    let lost = repo.join("lost.prepo");
    support::ok(
        &run(&repo, &["archive", "export", lost.to_str().unwrap()]),
        "the archive of the repository that lost it",
    );
    (repo, good, lost)
}

#[test]
fn archive_verify_names_the_lost_content_what_needs_it_and_the_way_out() {
    for with_delete in [false, true] {
        let tag = if with_delete {
            "s1b-verify-delete"
        } else {
            "s1b-verify"
        };
        let (repo, good, lost) = lost_content(tag, with_delete);
        let verify = run(&repo, &["archive", "verify", lost.to_str().unwrap()]);
        let text = said(&verify);
        // Round 1 review, F1: the archive agrees with itself and is not one to rely on, so the exit is 1 and the last line says what to do.
        assert_eq!(verify.status.code(), Some(1), "{tag}: {text}");
        assert!(
            text.contains("error: the history this archive was made from needs ")
                && text.contains("keep any older backup")
                && text.contains("`prikk archive import` still takes this one"),
            "{tag}: the error: {text}"
        );
        assert!(
            text.contains("missing content: blob ")
                && text.contains(" is needed by patch ")
                && text.contains("is not in this archive"),
            "{tag}: names the object and what needs it: {text}"
        );
        assert!(
            text.contains("is not damage of the archive")
                && text.contains("`prikk archive import <a sound archive>`")
                && text.contains("`prikk verify` must exit 0"),
            "{tag}: the way out: {text}"
        );
        let json = said(&run(
            &repo,
            &[
                "archive",
                "verify",
                lost.to_str().unwrap(),
                "--format",
                "json",
            ],
        ));
        assert!(
            json.contains("\"missing_content\": [{ \"object_id\": \"")
                && json.contains("\"object_type\": \"blob\""),
            "{tag}: {json}"
        );
        // `ok` is the exit code's answer, and `structure` and `closure` say the archive agrees with itself.
        assert!(
            json.contains("\"ok\": false")
                && json.contains("\"structure\": { \"ok\": true }")
                && json.contains("\"closure\": { \"ok\": true }"),
            "{tag}: {json}"
        );
        // The sound archive of the same history says nothing of it.
        let sound_run = run(&repo, &["archive", "verify", good.to_str().unwrap()]);
        let sound = said(&sound_run);
        assert!(sound_run.status.success(), "{tag}: {sound}");
        assert!(!sound.contains("missing content"), "{tag}: {sound}");
        let _ = std::fs::remove_dir_all(&repo);
    }
}

#[test]
fn a_plain_import_still_succeeds_says_the_same_and_the_way_out_ends_in_verify_zero() {
    let (repo, good, lost) = lost_content("s1b-import", false);
    let receiver = receiver("s1b-import-receiver");
    let import = run(&receiver, &["archive", "import", lost.to_str().unwrap()]);
    let text = said(&import);
    assert!(
        import.status.success(),
        "an archive may be somebody's only backup: {text}"
    );
    assert!(
        String::from_utf8_lossy(&import.stderr).contains("missing content: blob ")
            && text.contains("the import succeeded, and `prikk verify` here fails until"),
        "{text}"
    );
    let json = said(&run(
        &receiver,
        &[
            "archive",
            "import",
            lost.to_str().unwrap(),
            "--format",
            "json",
        ],
    ));
    assert!(
        json.contains("\"missing_content\": [{ \"object_id\": \""),
        "{json}"
    );
    // What it said is true: `verify` fails, and names the file.
    let verify = run(&receiver, &["verify"]);
    assert_eq!(verify.status.code(), Some(1), "{}", said(&verify));
    assert!(said(&verify).contains("is missing"), "{}", said(&verify));
    // The way out, walked: a sound archive of the history over it, then `verify` is 0.
    let way_out = run(&receiver, &["archive", "import", good.to_str().unwrap()]);
    assert!(way_out.status.success(), "{}", said(&way_out));
    assert!(!said(&way_out).contains("missing content"));
    support::ok(&run(&receiver, &["verify"]), "verify after the way out");
    for repo in [repo, receiver] {
        let _ = std::fs::remove_dir_all(&repo);
    }
}

/// **Not a hole** (0.71.0, F1): a history with an edit and then a delete has a delete whose old content no object holds. Nothing is listed, in text or in JSON.
#[test]
fn the_old_content_a_delete_names_is_not_listed() {
    let repo = support::unique_repo("s1b-delete-not-a-hole");
    support::init(&repo);
    support::trust_maintainer(&repo);
    std::fs::write(repo.join("notes.txt"), b"line one\nline two\n").unwrap();
    commit_and_seal(&repo, "create");
    std::fs::write(repo.join("notes.txt"), b"line one\nline two, edited\n").unwrap();
    commit_and_seal(&repo, "edit");
    std::fs::remove_file(repo.join("notes.txt")).unwrap();
    commit_and_seal(&repo, "delete");
    let archive = repo.join("a.prepo");
    support::ok(
        &run(&repo, &["archive", "export", archive.to_str().unwrap()]),
        "archive export",
    );
    let verify = run(&repo, &["archive", "verify", archive.to_str().unwrap()]);
    assert!(verify.status.success(), "{}", said(&verify));
    assert!(
        !said(&verify).contains("missing content"),
        "{}",
        said(&verify)
    );
    let json = said(&run(
        &repo,
        &[
            "archive",
            "verify",
            archive.to_str().unwrap(),
            "--format",
            "json",
        ],
    ));
    assert!(json.contains("\"missing_content\": []"), "{json}");
    let _ = std::fs::remove_dir_all(&repo);
}

//! 0.73.0, round 2 item 3.1: **a way out whose command takes the active lock says the stopped import comes first.** Where an archive import's journal is present every writer refuses; a
//! finding whose way out is such a command (`prikk doctor --rebuild-pointer-index`, `branch switch`, `--repair-index`, `--repair-pointer-index-tail`) names the import first (the same import
//! again, or `prikk doctor --cancel-import <id>`), then its command, in `verify`, in `doctor` and in the JSON of both; and `doctor` prints the import's finding first. The decision of what takes
//! the lock is one function (`import_journal_marker::names_a_writer`); the walk over a real stopped import, killed at each write, is `real_kill_sweep`'s
//! `a_stopped_import_comes_first_in_every_sentence_that_names_a_writer`.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn prikk(home: &Path, cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_prikk"))
        .current_dir(cwd)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home)
        .env("APPDATA", home)
        .env_remove("PRIKK_AUTHOR_SEED")
        .env_remove("PRIKK_MAINTAINER_SEED")
        .env_remove("PRIKK_AUTHOR_SEED_FILE")
        .env_remove("PRIKK_MAINTAINER_SEED_FILE")
        .env_remove("PRIKK_AUTHOR_KEY_ID")
        .env_remove("PRIKK_MAINTAINER_KEY_ID")
        .args(args)
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// A repository whose ref pointer index is damaged (`verify` names `prikk doctor --rebuild-pointer-index`, which takes the active lock) and an import journal that does not read, planted.
fn damaged_beside_a_stopped_import(tag: &str) -> (PathBuf, PathBuf) {
    let home = support::unique_repo(&format!("p9-first-{tag}-home"));
    let repo = support::unique_repo(&format!("p9-first-{tag}"));
    let parent = repo.parent().unwrap().to_path_buf();
    let _ = std::fs::remove_dir_all(&repo);
    assert!(
        prikk(&home, &parent, &["setup", repo.to_str().unwrap()])
            .status
            .success()
    );
    std::fs::write(repo.join("a.txt"), "alpha\n").unwrap();
    assert!(
        prikk(&home, &repo, &["commit", "-m", "one"])
            .status
            .success()
    );
    assert!(
        prikk(&home, &repo, &["seal", "--allow-no-audit"])
            .status
            .success()
    );
    for (name, body) in [("b.txt", "bravo\n"), ("c.txt", "charlie\n")] {
        std::fs::write(repo.join(name), body).unwrap();
        assert!(
            prikk(&home, &repo, &["commit", "-m", name])
                .status
                .success()
        );
    }
    let pointer_index = repo.join(".prikk/refs/containers/pointer-index-a.container");
    let mut bytes = std::fs::read(&pointer_index).unwrap();
    let at = bytes.len() / 2;
    bytes[at] ^= 0xFF;
    std::fs::write(&pointer_index, bytes).unwrap();
    (home, repo)
}

#[test]
fn a_way_out_that_needs_the_lock_says_the_stopped_import_comes_first() {
    let (home, repo) = damaged_beside_a_stopped_import("text");
    // Before the journal: the command is named as it always was, with nothing before it.
    let before = text(&prikk(&home, &repo, &["verify"]));
    assert!(
        before.contains("prikk doctor --rebuild-pointer-index")
            && !before.contains("the stopped import comes first"),
        "{before}"
    );
    std::fs::create_dir_all(repo.join(".prikk/import")).unwrap();
    std::fs::write(repo.join(".prikk/import/journal"), b"not a journal").unwrap();

    let verify = text(&prikk(&home, &repo, &["verify"]));
    let way = verify
        .lines()
        .find(|line| line.starts_with("way out [") && line.contains("rebuild-pointer-index"))
        .unwrap_or_else(|| panic!("verify names the command: {verify}"));
    let (comes_first, then) = way
        .split_once("the stopped import comes first")
        .map(|(_, rest)| rest.split_once("Then:").unwrap())
        .unwrap_or_else(|| panic!("verify says the import comes first: {way}"));
    assert!(
        comes_first.contains("prikk doctor --cancel-import"),
        "{way}"
    );
    assert!(
        then.contains("prikk doctor --rebuild-pointer-index"),
        "{way}"
    );

    let doctor = text(&prikk(&home, &repo, &["doctor"]));
    let first_issue = doctor
        .lines()
        .find(|line| line.contains("[PRIKK-DOCTOR-"))
        .unwrap();
    assert!(
        first_issue.contains("PRIKK-DOCTOR-INTERRUPTED-IMPORT"),
        "{doctor}"
    );
    assert!(
        doctor
            .lines()
            .any(|line| line.starts_with("  recommendation: ")
                && line.contains("the stopped import comes first")
                && line.contains("prikk doctor --rebuild-pointer-index")),
        "{doctor}"
    );

    // What the sentence names, typed: the cancel works; the writer then does what it says.
    let refused = prikk(&home, &repo, &["doctor", "--rebuild-pointer-index"]);
    assert!(
        !refused.status.success(),
        "the writer refuses beside the journal: {}",
        text(&refused)
    );
    let id = comes_first
        .split("--cancel-import ")
        .nth(1)
        .and_then(|rest| rest.split(|c: char| !c.is_ascii_hexdigit()).next())
        .unwrap_or("");
    assert!(!id.is_empty(), "{way}");
    let cancelled = prikk(&home, &repo, &["doctor", "--cancel-import", id]);
    assert!(cancelled.status.success(), "{}", text(&cancelled));
    let done = prikk(&home, &repo, &["doctor", "--rebuild-pointer-index"]);
    assert!(done.status.success(), "{}", text(&done));
    assert_eq!(prikk(&home, &repo, &["verify"]).status.code(), Some(0));
}

#[test]
fn the_json_of_verify_and_doctor_says_what_the_text_says() {
    let (home, repo) = damaged_beside_a_stopped_import("json");
    std::fs::create_dir_all(repo.join(".prikk/import")).unwrap();
    std::fs::write(repo.join(".prikk/import/journal"), b"not a journal").unwrap();
    let verify = text(&prikk(&home, &repo, &["verify", "--format", "json"]));
    assert!(
        verify.contains("the stopped import comes first")
            && verify.contains("\"action\": \"manual\"")
            || verify.contains("the stopped import comes first")
                && verify.contains("\"action\":\"manual\""),
        "{verify}"
    );
    let doctor = text(&prikk(&home, &repo, &["doctor", "--format", "json"]));
    assert!(
        doctor.contains("the stopped import comes first")
            && doctor.find("PRIKK-DOCTOR-INTERRUPTED-IMPORT")
                < doctor.find("PRIKK-DOCTOR-VERIFY-STAGE-INCOMPLETE"),
        "{doctor}"
    );
}

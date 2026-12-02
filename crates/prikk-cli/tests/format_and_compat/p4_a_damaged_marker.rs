//! 0.61.0 release prep P4 item 1: **a present marker that is not a well-formed number is a lost marker**, and `prikk format upgrade` restores it.
//!
//! * `8`, `8\r`, ` 8`, `x`, `9` (a number this version reads, without its newline) and the like: every command refuses with the sentence that names the way out, the kind is
//!   `damaged-repository`, and `format upgrade` (the writer lock, `verify` must pass, the current format written, no earlier number claimed) restores it: the marker reads
//!   `9\n`, `verify` exits 0, and no stored file but the marker and the replay-verified cache changed.
//! * **A well-formed number this version does not read** (`10`, `10\n`, `11\n`) **is never touched:** it may be a newer prikk's repository. It stays `unsupported format
//!   version`, and `format upgrade` refuses it writing nothing.
//! * A damaged marker over a repository that does not verify is **not** restored, and nothing is written.
//!
//! **Red control** (`.git-exclude/logs/release-0.61.0-prep-P4/red-control-p4-1-*.log`): `format upgrade` treating `10` as damaged.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn marker(repo: &Path) -> PathBuf {
    repo.join(".prikk/FORMAT")
}

fn populated(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    repo
}

/// Every file under `.prikk` but the marker and the replay-verified cache, by path.
fn stored(repo: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![repo.join(".prikk")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().unwrap() != "FORMAT"
                && !path.to_string_lossy().contains("/cache/replay-verified")
                && path.extension().is_none_or(|ext| ext != "lock")
            {
                out.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
    }
    out
}

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

/// **A damaged marker names its way out, and `format upgrade` is that way.**
#[test]
fn a_damaged_marker_is_restored_by_format_upgrade() {
    for held in [
        &b"8"[..],
        b"6",
        b"9",
        b"10",
        b"8\r",
        b"8\r\n",
        b" 8",
        b"8\n\n",
        b"x",
        b"not a format number at all\n",
        b"\xff\xfe",
    ] {
        let repo = populated("p4-damaged");
        std::fs::write(marker(&repo), held).unwrap();
        for args in [vec!["status"], vec!["verify"], vec!["log"]] {
            let refused = run(&repo, &args);
            assert_eq!(
                refused.status.code(),
                Some(1),
                "{held:?} prikk {}: {}",
                args.join(" "),
                text(&refused)
            );
            let said = text(&refused);
            assert!(
                said.contains("which is not a well-formed format marker (one of 6, 7, 8, 9 or 10 followed by a newline)"),
                "{held:?}: {said}"
            );
            assert!(
                said.contains("`prikk format upgrade` verifies the repository and writes format 9"),
                "{held:?} names the way out: {said}"
            );
            assert!(
                !said.contains("unsupported format version"),
                "{held:?}: {said}"
            );
        }
        let json = run(&repo, &["status", "--format", "json"]);
        assert!(
            String::from_utf8_lossy(&json.stdout).contains("\"refusal\": \"damaged-repository\""),
            "{held:?}: {}",
            text(&json)
        );
        let before = stored(&repo);
        let upgraded = run(&repo, &["format", "upgrade"]);
        assert_eq!(
            upgraded.status.code(),
            Some(0),
            "{held:?}: {}",
            text(&upgraded)
        );
        assert!(
            text(&upgraded)
                .contains("the number it held is not known, and the repository is now format 9"),
            "{held:?}: {}",
            text(&upgraded)
        );
        assert_eq!(std::fs::read(marker(&repo)).unwrap(), b"9\n", "{held:?}");
        assert!(stored(&repo) == before, "{held:?}: nothing stored changed");
        let verified = run(&repo, &["verify"]);
        assert_eq!(
            verified.status.code(),
            Some(0),
            "{held:?}: {}",
            text(&verified)
        );
        // Restored as 9 (0.63.0): the run again is the ordinary upgrade from 9 to 10, and the one after it changes nothing.
        let again = run(&repo, &["format", "upgrade"]);
        assert!(
            text(&again).contains("repository format: upgraded from 9 to 10"),
            "{held:?}: {}",
            text(&again)
        );
        let last = run(&repo, &["format", "upgrade"]);
        assert!(
            text(&last).contains("already 10; nothing changed"),
            "{held:?}: {}",
            text(&last)
        );
        let _ = std::fs::remove_dir_all(&repo);
    }
}

/// **P5: the sentence quotes the marker's bytes untrimmed and escaped, and says what a marker must be.** It never says a number this version reads is a number it does not
/// read (`8` without its newline is not "not a format number this version reads"), and `8` and `8\n\n` read differently.
#[test]
fn the_sentence_quotes_the_marker_untrimmed_and_escaped() {
    let long = "x".repeat(100);
    let long_shown = format!("\"{}...\"", "x".repeat(64));
    for (held, shown) in [
        (&b"8"[..], "\"8\"".to_string()),
        (b"8\n\n", "\"8\\n\\n\"".to_string()),
        (b"8\r\n", "\"8\\r\\n\"".to_string()),
        (b" 8", "\" 8\"".to_string()),
        (b"x\"y\\z", "\"x\\\"y\\\\z\"".to_string()),
        (b"\xff\x00", "\"\\xff\\x00\"".to_string()),
        (long.as_bytes(), long_shown),
    ] {
        let repo = populated("p4-quoted");
        std::fs::write(marker(&repo), held).unwrap();
        let refused = run(&repo, &["verify"]);
        let said = text(&refused);
        assert!(
            said.contains(&format!(
                "the repository format marker .prikk/FORMAT holds {shown}, which is not a well-formed format marker (one of 6, 7, 8, 9 or 10 followed by a newline): `prikk format upgrade` verifies the repository and writes format 9"
            )),
            "{held:?}: {said}"
        );
        assert!(
            !said.contains("not a format number this version reads"),
            "{held:?} must not contradict itself: {said}"
        );
        let _ = std::fs::remove_dir_all(&repo);
    }
}

/// **A well-formed number this version does not read is never touched.**
#[test]
fn an_unreadable_number_is_never_touched() {
    for (held, version) in [
        (&b"11\n"[..], "11"),
        (b"11", "11"),
        (b"12\n", "12"),
        (b"13", "13"),
    ] {
        let repo = populated("p4-newer");
        std::fs::write(marker(&repo), held).unwrap();
        let before = stored(&repo);
        for args in [vec!["status"], vec!["verify"], vec!["format", "upgrade"]] {
            let refused = run(&repo, &args);
            assert_eq!(
                refused.status.code(),
                Some(1),
                "{held:?} prikk {}: {}",
                args.join(" "),
                text(&refused)
            );
            assert!(
                text(&refused).contains(&format!("unsupported format version: {version}")),
                "{held:?} prikk {}: {}",
                args.join(" "),
                text(&refused)
            );
        }
        assert_eq!(
            std::fs::read(marker(&repo)).unwrap(),
            held,
            "the marker is as it was"
        );
        assert!(stored(&repo) == before, "nothing else changed");
        let _ = std::fs::remove_dir_all(&repo);
    }
}

/// **A damaged marker over a repository that does not verify is not restored:** the refusal is the lost marker's own, and nothing is written.
#[test]
fn a_damaged_marker_over_a_repository_that_does_not_verify_is_not_restored() {
    let repo = populated("p4-unverifiable");
    // Damage a sealed object container beyond a torn tail: a flipped byte in the middle of the block container that holds the block.
    let victim = std::fs::read_dir(repo.join(".prikk/containers/block"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| std::fs::metadata(path).unwrap().len() > 0)
        .expect("a block container with a record");
    let mut bytes = std::fs::read(&victim).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xff;
    std::fs::write(&victim, &bytes).unwrap();
    std::fs::write(marker(&repo), b"8").unwrap();
    let before_files = stored(&repo);
    let refused = run(&repo, &["format", "upgrade"]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(
        text(&refused).contains("refusing to restore the format marker"),
        "{}",
        text(&refused)
    );
    assert_eq!(
        std::fs::read(marker(&repo)).unwrap(),
        b"8",
        "the marker is as it was"
    );
    assert!(stored(&repo) == before_files, "nothing else changed");
    let _ = std::fs::remove_dir_all(&repo);
}

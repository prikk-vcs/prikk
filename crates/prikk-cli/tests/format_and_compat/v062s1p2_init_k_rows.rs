//! 0.62.0 Series 1 part 2: RFC 172's rows for **`init --repository-format`**, through the compiled binary. The real-kill sweep (`init_at_format_8`) covers every ordinal; these
//! tests hold the states a kill leaves, **the marker's temporary at either format**, and the remnant class.
//!
//! | killed | state | way out | held by |
//! |---|---|---|---|
//! | before the marker's temp | `init`'s entries, no marker | **`init` again, with the flag it means:** the rerun's flag decides; nothing was ever labelled | [`the_rerun_flag_decides_after_a_kill_before_the_marker`] |
//! | inside the marker's temp, at 8 | a `FORMAT.tmp.*` holding a prefix of `8\n` | the same; **not a lost marker** (ruling 5) | [`a_killed_inits_temporary_is_not_a_lost_marker_at_either_format`] |
//! | after the rename | done | a repeat with the same flag: no-op; with the other: the refusal | `v062s1p1_init_at_a_format` |
//!
//! **A temp left by a kill is 0.61.0's temp-remnant class:** `verify` counts it and `doctor --remove-stale-temps` clears it ([`a_format_8_inits_temporary_is_the_remnant_class`]).
//! **Red control** (`.git-exclude/logs/0.62.0-series-1/red-control-part0-killed-init-list-is-9-only.log`): the killed-init list reduced to format 9 fails the second row.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::support;
use crate::support::json::parse;

const RANDOM: &str = "0123456789abcdef0123456789abcdef";

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn marker(repo: &Path) -> Vec<u8> {
    std::fs::read(repo.join(".prikk/FORMAT")).unwrap()
}

/// A pid that is not running: a child that has exited and been waited for.
fn gone_pid() -> u32 {
    let mut child = Command::new(env!("CARGO_BIN_EXE_prikk"))
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    child.wait().unwrap();
    pid
}

/// What a kill before the marker leaves: a repository `init` made, with the marker (and the baseline, which `prikk init` records after it) gone.
fn killed_before_the_marker(tag: &str, made_at: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::ok(
        &run(&repo, &["init", "--repository-format", made_at]),
        "init",
    );
    std::fs::remove_file(repo.join(".prikk/FORMAT")).unwrap();
    std::fs::remove_file(repo.join(".prikk/worktree.baseline")).unwrap();
    repo
}

/// **Before the marker's temp: `init` again, with the flag it means.**
#[test]
fn the_rerun_flag_decides_after_a_kill_before_the_marker() {
    let mut rows: Vec<(&str, Vec<&str>, &[u8])> = Vec::new();
    for made_at in ["8", "9", "10"] {
        rows.push((made_at, vec!["init", "--repository-format", "8"], b"8\n"));
        rows.push((made_at, vec!["init", "--repository-format", "9"], b"9\n"));
        rows.push((made_at, vec!["init", "--repository-format", "10"], b"10\n"));
        rows.push((made_at, vec!["init"], b"10\n"));
    }
    for (made_at, rerun_args, expected) in rows {
        let repo = killed_before_the_marker("v062s1p2-before", made_at);
        // Every command refuses the unfinished state, naming `prikk init`.
        let refused = run(&repo, &["format", "show"]);
        assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
        assert!(
            text(&refused).contains("an `init` did not finish here"),
            "{}",
            text(&refused)
        );
        assert!(text(&refused).contains("prikk init"), "{}", text(&refused));
        support::ok(&run(&repo, &rerun_args), "the rerun");
        assert_eq!(
            marker(&repo),
            expected,
            "made at {made_at}, rerun {rerun_args:?}"
        );
        assert_eq!(run(&repo, &["verify"]).status.code(), Some(0));
    }
}

/// **Inside the marker's temp, at either format: a killed `init`'s state, not a lost marker** (ruling 5).
#[test]
fn a_killed_inits_temporary_is_not_a_lost_marker_at_either_format() {
    for held in [&b""[..], b"8", b"8\n", b"9", b"9\n", b"1", b"10", b"10\n"] {
        for made_at in ["8", "9", "10"] {
            let repo = killed_before_the_marker("v062s1p2-inside", made_at);
            std::fs::write(
                repo.join(format!(".prikk/FORMAT.tmp.{}.{RANDOM}", gone_pid())),
                held,
            )
            .unwrap();
            // Not a repository that lost its marker: the sentence is the unfinished `init`'s.
            let refused = run(&repo, &["status"]);
            assert_eq!(
                refused.status.code(),
                Some(1),
                "{held:?}: {}",
                text(&refused)
            );
            assert!(
                text(&refused).contains("an `init` did not finish here"),
                "{held:?}: {}",
                text(&refused)
            );
            assert!(
                !text(&refused).contains("the format marker is lost"),
                "{held:?}"
            );
            for (flag, expected) in [("8", &b"8\n"[..]), ("9", &b"9\n"[..]), ("10", &b"10\n"[..])] {
                let copy = support::unique_repo("v062s1p2-inside-copy");
                let status = Command::new("cp")
                    .arg("-a")
                    .arg(repo.join(".prikk"))
                    .arg(copy.join(".prikk"))
                    .status()
                    .unwrap();
                assert!(status.success());
                support::ok(
                    &run(&copy, &["init", "--repository-format", flag]),
                    &format!("rerun at {flag} over a temporary holding {held:?}"),
                );
                assert_eq!(marker(&copy), expected, "{held:?} {flag}");
                assert_eq!(run(&copy, &["verify"]).status.code(), Some(0));
            }
        }
    }
}

/// **A temp left by a kill is the temp-remnant class**: `verify` counts it, and `doctor --remove-stale-temps` clears it, for a format-8 repository too.
#[test]
fn a_format_8_inits_temporary_is_the_remnant_class() {
    let repo = support::unique_repo("v062s1p2-remnant");
    support::ok(&run(&repo, &["init", "--repository-format", "8"]), "init");
    let token = prikk_store::writer_token_for_test_support().expect("this machine has an identity");
    let name = format!("FORMAT.tmp.{}.{token}.{RANDOM}", gone_pid());
    let leftover = repo.join(".prikk").join(&name);
    std::fs::write(&leftover, b"8").unwrap();
    let verified = run(&repo, &["verify", "--format", "json"]);
    assert_eq!(verified.status.code(), Some(0), "{}", text(&verified));
    let doc = parse(&String::from_utf8_lossy(&verified.stdout));
    let stale: Vec<String> = doc
        .get("temp_files")
        .get("stale")
        .as_array()
        .iter()
        .map(|file| file.get("path").as_str().to_string())
        .collect();
    assert_eq!(stale, vec![format!(".prikk/{name}")], "verify counts it");
    assert_eq!(marker(&repo), b"8\n", "the marker is whole beside it");
    let cleared = run(&repo, &["doctor", "--remove-stale-temps"]);
    assert_eq!(cleared.status.code(), Some(0), "{}", text(&cleared));
    assert!(!leftover.exists(), "doctor --remove-stale-temps removed it");
    assert_eq!(marker(&repo), b"8\n", "and left the marker as it was");
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(0));
}

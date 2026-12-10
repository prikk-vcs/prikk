//! 0.63.0 release preparation F3, through the compiled binary: **`trust maintainer list` answers whatever the current branch is.** In a key compromise the key
//! that closed the branch can be the one being retired, and the operator must still see what is trusted. The keys, the chain and the trust tip are those of the
//! same repository with an open current branch; only the `for a statement:` line (JSON `for_a_statement.in_history`) says that the current branch gives no block.
//! **A closed current branch gives its tip** (0.67.0 fix round 2 G3): it is read, as every reader reads it, and a statement made from it applies.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use super::v063s2a5_the_trust_anchor::text;
use super::v063s3b_every_named_way_out_works::{Made, pointer, run, write_and_commit};
use crate::support;

const STATEMENT: &str = "for a statement: ";

fn ok(repo: &Path, args: &[&str]) -> String {
    let out = run(repo, Made::BySetup, args);
    assert_eq!(out.status.code(), Some(0), "{args:?}: {}", text(&out));
    String::from_utf8(out.stdout).unwrap()
}

/// A repository of `format` with keys adopted and one block sealed on `branch`.
fn sealed_on(tag: &str, format: u32, branch: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    let format = format.to_string();
    ok(&repo, &["init", "--repository-format", &format]);
    ok(&repo, &["setup", "."]);
    let committed = write_and_commit(&repo, Made::BySetup, "a.txt", &["--ref", branch]);
    assert_eq!(committed.status.code(), Some(0), "{}", text(&committed));
    ok(&repo, &["seal", "--allow-no-audit", "--ref", branch]);
    repo
}

/// The list, text and JSON, each split into the statement line and everything else.
fn list(repo: &Path) -> ((String, Vec<String>), (String, Vec<String>)) {
    let split = |out: String, needle: &str| {
        let (mut line, mut rest) = (String::new(), Vec::new());
        for each in out.lines() {
            if each.contains(needle) {
                line = each.to_string();
            } else {
                rest.push(each.to_string());
            }
        }
        (line, rest)
    };
    (
        split(ok(repo, &["trust", "maintainer", "list"]), STATEMENT),
        split(
            ok(repo, &["trust", "maintainer", "list", "--format", "json"]),
            "\"for_a_statement\"",
        ),
    )
}

#[derive(Clone, Copy, Debug)]
enum State {
    Closed,
    Empty,
    Unusable,
    Missing,
}

/// The state, and the words its `for a statement:` line gives as the reason.
fn put(repo: &Path, state: State) -> &'static str {
    match state {
        State::Closed => {
            ok(
                repo,
                &["branch", "create", "heads/x", "--from", "heads/main"],
            );
            ok(repo, &["branch", "close", "heads/main"]);
            "names heads/main, which is closed"
        }
        State::Empty => {
            std::fs::write(pointer(repo), b"").unwrap();
            "is malformed (no trailing newline)"
        }
        State::Unusable => {
            std::fs::write(pointer(repo), b"not a ref\n").unwrap();
            "is not a local branch ref"
        }
        State::Missing => {
            std::fs::write(pointer(repo), b"heads/gone\n").unwrap();
            "names heads/gone, which does not exist"
        }
    }
}

#[test]
fn every_pointer_state_at_formats_9_and_10() {
    for format in [9, 10] {
        for state in [State::Closed, State::Empty, State::Unusable, State::Missing] {
            let what = format!("format {format} {state:?}");
            let repo = sealed_on("f3-states", format, "heads/main");
            let ((open_line, open_rest), (open_json_line, open_json_rest)) = list(&repo);
            assert!(open_line.contains("--in-history"), "{what}: {open_line}");
            assert!(!open_json_line.contains("\"in_history\": null"), "{what}");

            let why = put(&repo, state);
            let ((line, rest), (json_line, json_rest)) = list(&repo);
            assert_eq!(rest, open_rest, "{what}: keys, chain and trust tip");
            assert_eq!(json_rest, open_json_rest, "{what}");
            if matches!(state, State::Closed) {
                // 0.67.0 fix round 2 G3: a closed current branch is read, as every reader reads it (A1): the line names its tip, as it did open.
                let _ = why;
                assert_eq!(line, open_line, "{what}");
                assert_eq!(json_line, open_json_line, "{what}");
                let _ = std::fs::remove_dir_all(repo);
                continue;
            }
            assert!(
                line.contains("(a statement cannot be made here: .prikk/current-branch"),
                "{what}: {line}"
            );
            assert!(line.contains(why), "{what}: {line}");
            assert!(
                line.contains("run `prikk branch switch heads/<name>`"),
                "{what}: {line}"
            );
            assert!(
                !line.contains("--in-history") && !line.contains("--ref"),
                "{what}: no block, and no flag this command does not take: {line}"
            );
            assert!(json_line.contains("\"in_history\": null"), "{what}");

            // The way out, to the end.
            ok(
                &repo,
                &["branch", "create", "heads/x", "--from", "heads/main"],
            );
            ok(&repo, &["branch", "switch", "heads/x"]);
            let ((after, _), _) = list(&repo);
            assert!(after.contains("--in-history"), "{what}: {after}");
            let _ = std::fs::remove_dir_all(repo);
        }
    }
}

/// `heads/main` has no block and another branch has one: the line says which branch has none, not that none has one (as 0.61.0 and 0.62.0 did).
#[test]
fn a_current_branch_with_no_block_is_not_a_repository_with_none() {
    for format in [9, 10] {
        let repo = sealed_on("f3-unborn", format, "heads/x");
        let ((line, _), (json_line, _)) = list(&repo);
        assert!(
            line.contains("the current branch heads/main has no block yet"),
            "{line}"
        );
        assert!(!line.contains("no branch has one"), "{line}");
        assert!(json_line.contains("\"in_history\": null"));
        ok(&repo, &["branch", "switch", "heads/x"]);
        let ((after, _), _) = list(&repo);
        assert!(after.contains("--in-history"), "{after}");
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// A repository with no block at all says what it said; format 8 reads no pointer and is unchanged by one it cannot use.
#[test]
fn no_block_anywhere_and_format_8_are_unchanged() {
    let repo = support::unique_repo("f3-none");
    ok(&repo, &["setup", "."]);
    let ((line, _), _) = list(&repo);
    assert!(line.contains("and no branch has one"), "{line}");
    let _ = std::fs::remove_dir_all(repo);

    let repo = sealed_on("f3-format8", 8, "heads/main");
    let before = list(&repo);
    put(&repo, State::Closed);
    assert_eq!(list(&repo), before);
    assert!(before.0.0.is_empty(), "format 8 has no statement line");
    let _ = std::fs::remove_dir_all(repo);
}

/// The current branch cannot be read because the refs are damaged: the adopted set is not, so the list answers, its line carries the damage's own sentence, and
/// `verify` still fails.
#[test]
fn a_damaged_pointer_index_does_not_hide_the_adopted_set() {
    let repo = sealed_on("f3-damaged-index", 10, "heads/main");
    let ((_, open_rest), _) = list(&repo);
    let index = repo.join(".prikk/refs/containers/pointer-index-a.container");
    let mut bytes = std::fs::read(&index).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xFF;
    std::fs::write(&index, bytes).unwrap();
    let ((line, rest), (json_line, _)) = list(&repo);
    assert_eq!(rest, open_rest);
    assert!(
        line.contains("a statement cannot be made here") && line.contains("pointer index"),
        "{line}"
    );
    assert!(json_line.contains("\"in_history\": null"));
    assert_eq!(
        run(&repo, Made::BySetup, &["verify"]).status.code(),
        Some(1)
    );
    let _ = std::fs::remove_dir_all(repo);
}

/// 0.67.0 fix round 2 G3, **walked to the end:** on a closed current branch the line names the branch's tip, and a statement made from it
/// applies, and `verify` passes. Through `c3623556` the line said *a statement cannot be made here: … which is closed; …*, which was not so.
/// Red control (the report): `current_branch_or_why_not` refusing a closed branch again.
#[test]
fn a_statement_made_from_a_closed_current_branch_applies() {
    for format in [9, 10] {
        let repo = sealed_on("f3-closed-walk", format, "heads/main");
        put(&repo, State::Closed);
        let ((line, _), _) = list(&repo);
        let words: Vec<&str> = line.split_whitespace().collect();
        let after = |flag: &str| {
            words
                .iter()
                .position(|word| *word == flag)
                .and_then(|at| words.get(at + 1))
                .unwrap_or_else(|| panic!("format {format}: no {flag} on {line}"))
                .to_string()
        };
        let (trust_tip, in_history) = (after("--trust-tip"), after("--in-history"));
        let tip = ok(&repo, &["log", "--ref", "heads/main", "--format", "json"]);
        assert!(
            tip.contains(&in_history),
            "format {format}: the closed branch's tip: {line}"
        );
        let statement = repo.with_extension("stmt");
        let public =
            support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[0x5a; 32]).public_key_bytes());
        ok(
            &repo,
            &[
                "trust",
                "statement",
                "add",
                "--key-id",
                "walked",
                "--public-key",
                &public,
                "--trust-tip",
                &trust_tip,
                "--in-history",
                &in_history,
                "--out",
                statement.to_str().unwrap(),
            ],
        );
        ok(&repo, &["trust", "apply", statement.to_str().unwrap()]);
        ok(&repo, &["verify"]);
        assert!(
            ok(
                &repo,
                &["trust", "maintainer", "check", "--key-id", "walked"]
            )
            .contains("trusted: walked"),
            "format {format}"
        );
        let _ = std::fs::remove_file(statement);
        let _ = std::fs::remove_dir_all(repo);
    }
}

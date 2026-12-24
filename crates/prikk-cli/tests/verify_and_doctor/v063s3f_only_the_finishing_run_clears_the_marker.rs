//! 0.63.0 Series 3f, through the compiled binary. **K1: one route, printed everywhere:** `status` (text and `routes`), `doctor` and every refusal over a
//! set marker name the marker's own command, the one `commit` names; the current branch only where the marker names no target. **K2: only the run that
//! finishes a marker clears it.** The states are made here by writing the marker over a whole repository, so every run would succeed without it; the
//! real kills are `real_kill_sweep`'s, and the producers' own cases are beside their other refusals (`commit_and_seal`).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Output;

use super::v063s2a5_the_trust_anchor::text;
use super::v063s3b_every_named_way_out_works::{Made, repository, run};

const MADE: Made = Made::ByInit;

fn ok(repo: &Path, args: &[&str]) -> Output {
    let out = run(repo, MADE, args);
    assert_eq!(out.status.code(), Some(0), "{args:?}: {}", text(&out));
    out
}

fn said(repo: &Path, args: &[&str]) -> String {
    text(&run(repo, MADE, args))
}

fn record(repo: &Path, message: &str) {
    ok(repo, &["commit", "--from-worktree", "-m", message]);
    ok(repo, &["seal", "--allow-no-audit"]);
}

/// `heads/main` (current): `a.txt`, `m.txt`. `heads/topic`, from it before `m.txt`: `t.txt` added.
fn two_branches(tag: &str) -> PathBuf {
    let repo = repository(tag, MADE);
    std::fs::write(repo.join("a.txt"), "one\n").unwrap();
    record(&repo, "base");
    ok(
        &repo,
        &["branch", "create", "heads/topic", "--from", "heads/main"],
    );
    ok(&repo, &["branch", "switch", "heads/topic"]);
    std::fs::write(repo.join("t.txt"), "topic only\n").unwrap();
    record(&repo, "topic");
    ok(&repo, &["branch", "switch", "heads/main"]);
    std::fs::write(repo.join("m.txt"), "main only\n").unwrap();
    record(&repo, "main");
    repo
}

/// The marker as a stopped run leaves it; `target` is `switch heads/x` or `checkout heads/x`, or empty for a marker that names nothing.
fn mark(repo: &Path, target: &str) {
    let line = if target.is_empty() {
        String::new()
    } else {
        format!("target {target}\n")
    };
    std::fs::write(
        repo.join(".prikk/worktree.marker"),
        format!("PRIKK-WORKTREE-DIRTY\n{line}"),
    )
    .unwrap();
}

#[test]
fn every_printer_names_the_markers_command_and_nothing_else() {
    for (target, command) in [
        ("switch heads/topic", "prikk branch switch heads/topic"),
        (
            "checkout heads/topic",
            "prikk checkout --patch-materialize --ref heads/topic",
        ),
    ] {
        let repo = two_branches("s3f-printers");
        mark(&repo, target);
        let status = said(&repo, &["status"]);
        assert!(
            status.contains(&format!(
                "move aside any file it named, then run {command}\n"
            )),
            "{status}"
        );
        let json = said(&repo, &["status", "--format", "json"]);
        assert!(
            json.contains(&format!(
                "\"interrupted_materialization\": {{\"routes\": [\"{command}\"]}}"
            )),
            "{json}"
        );
        for args in [
            &["doctor"][..],
            &["doctor", "--format", "json"],
            &["commit", "--from-worktree", "-m", "x"],
        ] {
            let out = said(&repo, args);
            assert!(
                out.contains(&format!("run `{command}` to finish it")),
                "{args:?}: {out}"
            );
            assert!(!out.contains("heads/main`"), "{args:?}: {out}");
        }
        let _ = std::fs::remove_dir_all(repo);
    }
}

#[test]
fn a_marker_that_names_nothing_keeps_the_current_branchs_commands() {
    let repo = two_branches("s3f-unnamed");
    // A target line without its newline is torn, and names nothing.
    for target in ["", "switch heads/to"] {
        mark(&repo, "");
        if !target.is_empty() {
            std::fs::write(
                repo.join(".prikk/worktree.marker"),
                format!("PRIKK-WORKTREE-DIRTY\ntarget {target}"),
            )
            .unwrap();
        }
        let json = said(&repo, &["status", "--format", "json"]);
        assert!(
            json.contains("\"routes\": [\"prikk checkout --patch-materialize --ref heads/main\", \"prikk branch switch heads/main\"]"),
            "{json}"
        );
        let doctor = said(&repo, &["doctor"]);
        assert!(
            doctor.contains("`prikk checkout --patch-materialize --ref heads/main` or `prikk branch switch heads/main`"),
            "{doctor}"
        );
    }
    let _ = std::fs::remove_dir_all(repo);
}

/// A not-clean refusal over a set marker offers neither `commit`, which refuses there, nor another switch: it names the marker's command, and that works.
#[test]
fn a_not_clean_refusal_over_a_marker_names_the_markers_command() {
    let repo = two_branches("s3f-not-clean");
    std::fs::remove_file(repo.join("m.txt")).unwrap();
    mark(&repo, "checkout heads/main");
    let out = run(&repo, MADE, &["branch", "switch", "heads/main"]);
    let refused = text(&out);
    assert_ne!(out.status.code(), Some(0), "{refused}");
    assert!(
        refused.contains("m.txt (missing); a run stopped part-way: for each of these files that you changed, keep a copy of your changes elsewhere and put the file back as heads/main holds it (`prikk cat --path <path> --ref heads/main --output <path> --force`; a file moved aside reads as missing, and the next run refuses it, unless heads/main has no such file), then run `prikk checkout --patch-materialize --ref heads/main` to finish it"),
        "{refused}"
    );
    assert!(!refused.contains("commit it"), "{refused}");
    ok(
        &repo,
        &["checkout", "--patch-materialize", "--ref", "heads/main"],
    );
    ok(&repo, &["branch", "switch", "heads/topic"]);
    let _ = std::fs::remove_dir_all(repo);
}

/// Every byte of the repository, worktree and `.prikk`, but the caches and the locks: what a run that refuses before its first write leaves.
fn whole(repo: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(dir: &Path, found: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                if !path.ends_with(".prikk/cache") {
                    walk(&path, found);
                }
            } else if !path.to_string_lossy().ends_with(".lock") {
                found.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
    }
    let mut found = BTreeMap::new();
    walk(repo, &mut found);
    found
}

/// `heads/old` at the first block (a checkpoint, so a snapshot checkout of it works), beside [`two_branches`]'s two.
fn three_refs(tag: &str) -> PathBuf {
    let repo = repository(tag, MADE);
    std::fs::write(repo.join("a.txt"), "one\n").unwrap();
    record(&repo, "base");
    for name in ["heads/old", "heads/topic"] {
        ok(&repo, &["branch", "create", name, "--from", "heads/main"]);
    }
    ok(&repo, &["branch", "switch", "heads/topic"]);
    std::fs::write(repo.join("t.txt"), "topic only\n").unwrap();
    record(&repo, "topic");
    ok(&repo, &["branch", "switch", "heads/main"]);
    repo
}

const SNAPSHOT: &str = "--snapshot-materialize";
const PATCH: &str = "--patch-materialize";
const DELETE: &str = "--patch-materialize-delete";

fn runs_of(name: &str) -> [Vec<String>; 3] {
    let words = |args: &[&str]| args.iter().map(|word| word.to_string()).collect();
    [
        words(&["branch", "switch", name]),
        words(&["checkout", PATCH, "--ref", name]),
        words(&["checkout", DELETE, "--ref", name]),
    ]
}

fn refuses_and_writes_nothing(repo: &Path, args: &[&str], sentence: &str) {
    let before = whole(repo);
    let out = run(repo, MADE, args);
    let refused = text(&out);
    assert_eq!(out.status.code(), Some(1), "{args:?}: {refused}");
    assert!(refused.contains(sentence), "{args:?}: {refused}");
    assert!(
        before == whole(repo),
        "{args:?}: the refusal wrote something"
    );
}

#[test]
fn a_switch_or_checkout_of_another_ref_refuses_before_any_write_and_names_the_markers_command() {
    for (target, sentence) in [
        (
            "switch heads/topic",
            "a switch of heads/topic stopped part-way; run `prikk branch switch heads/topic` to finish it first, then run this command again",
        ),
        (
            "checkout heads/topic",
            "a checkout of heads/topic stopped part-way; run `prikk checkout --patch-materialize --ref heads/topic` to finish it first, then run this command again",
        ),
    ] {
        let repo = three_refs("s3f-other-target");
        mark(&repo, target);
        for name in ["heads/main", "heads/old"] {
            for args in runs_of(name) {
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                refuses_and_writes_nothing(&repo, &args, sentence);
            }
        }
        refuses_and_writes_nothing(
            &repo,
            &["checkout", SNAPSHOT, "--ref", "heads/old"],
            sentence,
        );
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// A stopped switch is finished by the switch or by the deleting checkout of its ref. A checkout that removes nothing would clear the marker over the
/// files the switch had not removed, so it refuses, the same ref or not.
#[test]
fn a_checkout_that_removes_nothing_does_not_finish_a_stopped_switch() {
    let sentence = "a switch of heads/old stopped part-way; run `prikk branch switch heads/old` to finish it first";
    let repo = three_refs("s3f-nothing-removed");
    mark(&repo, "switch heads/old");
    for mode in [PATCH, SNAPSHOT] {
        refuses_and_writes_nothing(&repo, &["checkout", mode, "--ref", "heads/old"], sentence);
    }
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn the_runs_that_finish_a_marker_are_unchanged() {
    for target in ["switch heads/topic", "checkout heads/topic"] {
        let finishing: Vec<Vec<String>> = runs_of("heads/topic")
            .into_iter()
            .filter(|args| !(target.starts_with("switch") && args[1] == PATCH))
            .collect();
        for args in finishing {
            let repo = three_refs("s3f-same-target");
            mark(&repo, target);
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            ok(&repo, &args);
            assert_eq!(
                std::fs::read(repo.join(".prikk/worktree.marker")).unwrap(),
                b"",
                "{target}: {args:?}"
            );
            let _ = std::fs::remove_dir_all(repo);
        }
    }
    // A marker that names nothing refuses nothing.
    let repo = three_refs("s3f-names-nothing");
    mark(&repo, "");
    ok(&repo, &["branch", "switch", "heads/main"]);
    let _ = std::fs::remove_dir_all(repo);
}

/// K3: while a stopped run is unfinished, no command closes or moves the ref it was writing: the switch it names would refuse a closed branch, and
/// after a move the finishing run would leave the files the stopped run wrote to be committed. Another ref is untouched by the rule.
#[test]
fn the_ref_of_an_unfinished_run_is_neither_closed_nor_moved() {
    for (target, sentence) in [
        (
            "switch heads/topic",
            "a switch of heads/topic stopped part-way; run `prikk branch switch heads/topic` to finish it first, then run this command again",
        ),
        (
            "checkout heads/topic",
            "a checkout of heads/topic stopped part-way; run `prikk checkout --patch-materialize --ref heads/topic` to finish it first, then run this command again",
        ),
    ] {
        let repo = three_refs("s3f-moved");
        let log = text(&ok(
            &repo,
            &["log", "--ref", "heads/topic", "--format", "json"],
        ));
        let (_, rest) = log.split_once("\"block_id\": \"").expect("a block");
        let topic = &rest[..64];
        mark(&repo, target);
        for args in [
            &["branch", "close", "heads/topic"][..],
            &[
                "rollback-draft",
                "--append-inverse",
                "--ref",
                "heads/topic",
                "-m",
                "undo",
            ],
            &[
                "merge",
                "--allow-no-audit",
                "--baseline-block",
                topic,
                "--into",
                "heads/topic",
                "--from",
                "heads/old",
            ],
        ] {
            refuses_and_writes_nothing(&repo, args, sentence);
        }
        ok(&repo, &["branch", "close", "heads/old"]);
        let _ = std::fs::remove_dir_all(repo);
    }
    // The current branch too: a command that publishes it marks it, and its switch refuses a closed branch.
    let repo = three_refs("s3f-moved-current");
    mark(&repo, "switch heads/main");
    refuses_and_writes_nothing(
        &repo,
        &["branch", "close", "heads/main"],
        "a switch of heads/main stopped part-way",
    );
    let _ = std::fs::remove_dir_all(repo);
}

/// 0.64.0 Series 2d W2b: **into the current branch, a `merge` finishes a stopped switch of that branch** -- it writes the new tip, removes what
/// the tip lacks and clears the marker -- **and refuses where the worktree changed against its record.** `rollback-draft`, which writes no
/// worktree file, refuses there. Perturb: `refuse_while_a_stopped_run_names` for the current branch too in `merge`: red.
#[test]
fn a_merge_into_the_current_branch_finishes_a_stopped_switch_of_it() {
    // `heads/less`, from `heads/main`: `m.txt` removed, `n.txt` added.
    let build = |tag: &str| {
        let repo = two_branches(tag);
        let log = text(&ok(
            &repo,
            &["log", "--ref", "heads/main", "--format", "json"],
        ));
        let (_, rest) = log.split_once("\"block_id\": \"").expect("a block");
        let tip = rest[..64].to_string();
        ok(
            &repo,
            &["branch", "create", "heads/less", "--from", "heads/main"],
        );
        ok(&repo, &["branch", "switch", "heads/less"]);
        std::fs::remove_file(repo.join("m.txt")).unwrap();
        std::fs::write(repo.join("n.txt"), "less only\n").unwrap();
        record(&repo, "less");
        ok(&repo, &["branch", "switch", "heads/main"]);
        mark(&repo, "switch heads/main");
        (repo, tip)
    };
    let merge = |tip: &str| {
        [
            "merge",
            "--allow-no-audit",
            "--baseline-block",
            tip,
            "--into",
            "heads/main",
            "--from",
            "heads/less",
        ]
        .map(str::to_string)
    };
    let marker = |repo: &Path| std::fs::read(repo.join(".prikk/worktree.marker")).unwrap();

    let (repo, tip) = build("v064s2d-w2b-finishes");
    refuses_and_writes_nothing(
        &repo,
        &[
            "rollback-draft",
            "--append-inverse",
            "--ref",
            "heads/main",
            "-m",
            "undo",
        ],
        "a switch of heads/main stopped part-way",
    );
    let args = merge(&tip);
    ok(&repo, &args.each_ref().map(String::as_str));
    assert_eq!(marker(&repo), b"");
    assert!(repo.join("n.txt").exists() && !repo.join("m.txt").exists());
    let after = run(&repo, MADE, &["commit", "--from-worktree", "-m", "next"]);
    assert!(
        text(&after).contains("no node-addressed changes"),
        "{}",
        text(&after)
    );
    let _ = std::fs::remove_dir_all(repo);

    let (repo, tip) = build("v064s2d-w2b-changed");
    std::fs::write(repo.join("a.txt"), "mine\n").unwrap();
    let args = merge(&tip);
    refuses_and_writes_nothing(
        &repo,
        &args.each_ref().map(String::as_str),
        "run `prikk branch switch heads/main` to finish it",
    );
    assert_ne!(marker(&repo), b"");
    let _ = std::fs::remove_dir_all(repo);
}

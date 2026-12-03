//! 0.63.0 Series 3f, through the compiled binary. **K1: one route, printed everywhere:** `status` (text and `routes`), `doctor` and every refusal over a
//! set marker name the marker's own command, the one `commit` names; the current branch only where the marker names no target. **K2: only the run that
//! finishes a marker clears it.** The states are made here by writing the marker over a whole repository, so every run would succeed without it; the
//! real kills are `real_kill_sweep`'s, and the producers' own cases are beside their other refusals (`commit_and_seal`).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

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
        refused.contains("m.txt (missing); a run stopped part-way: restore or move aside any of these that you changed, then run `prikk checkout --patch-materialize --ref heads/main` to finish it"),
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

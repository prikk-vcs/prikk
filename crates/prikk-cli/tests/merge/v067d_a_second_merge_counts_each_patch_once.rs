//! 0.67.0 Series 1 M2 (the external architect's reply 082 §10): **a second merge into a branch that already holds one.** Branches from one base,
//! each adding its own files (or each editing its own one file): `merge b1 into b0`, then `merge b2 into b0` from the same baseline. A merge block
//! adopts b1's patches verbatim, so b0's side reached each of them twice (the block that sealed it, and the merge block); counted twice, the
//! second merge was refused as *EvidenceFailure, reason: malformed_required_evidence* (or *Deferred* for the edit shape) while `verify` passed.
//! Now each patch is counted once, at the block that sealed it: both merges seal, the merged branch holds every file, and `verify` passes. The same
//! holds when the merged-in side holds a merge (`b3` into `b2`, then `b2` into `b0` from `b2`'s earlier tip).
//!
//! **Red control** (the report): each patch counted at every block that carries it again: these tests go red.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;
use std::process::Output;

use crate::support;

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

fn ok(repo: &Path, args: &[&str]) -> Output {
    let out = run(repo, args);
    support::ok(&out, &args.join(" "));
    out
}

fn tips(repo: &Path, name: &str) -> Vec<String> {
    let log = run(repo, &["log", "--ref", name, "--format", "json"]);
    support::json::parse(&String::from_utf8_lossy(&log.stdout))
        .get("blocks")
        .as_array()
        .iter()
        .map(|block| block.get("block_id").as_str().to_string())
        .collect()
}

/// `heads/b0` … `heads/b<lines - 1>` from one base, each with two blocks: a new file each (`edit` false) or two edits of its own one file.
fn lines(tag: &str, lines: usize, edit: bool) -> (std::path::PathBuf, String) {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    std::fs::write(repo.join("base.txt"), "base\n").unwrap();
    ok(&repo, &["commit", "-m", "base"]);
    ok(&repo, &["seal", "--allow-no-audit"]);
    let base = tips(&repo, "heads/main")[0].clone();
    for line in 0..lines {
        ok(
            &repo,
            &[
                "branch",
                "create",
                &format!("heads/b{line}"),
                "--from",
                &base,
            ],
        );
    }
    for line in 0..lines {
        ok(&repo, &["branch", "switch", &format!("heads/b{line}")]);
        for step in 1..=2 {
            let file = if edit {
                format!("s{line}.txt")
            } else {
                format!("s{line}-{step}.txt")
            };
            std::fs::write(repo.join(file), format!("step {step}\n")).unwrap();
            ok(&repo, &["commit", "-m", &format!("b{line} {step}")]);
            ok(&repo, &["seal", "--allow-no-audit"]);
        }
    }
    ok(&repo, &["branch", "switch", "heads/b0"]);
    (repo, base)
}

fn merge(repo: &Path, baseline: &str, into: &str, from: &str) -> Output {
    run(
        repo,
        &[
            "merge",
            "--allow-no-audit",
            "--baseline-block",
            baseline,
            "--into",
            into,
            "--from",
            from,
        ],
    )
}

fn second_merge(tag: &str, edit: bool) {
    let (repo, base) = lines(tag, 3, edit);
    support::ok(&merge(&repo, &base, "heads/b0", "heads/b1"), "b1 into b0");
    let second = merge(&repo, &base, "heads/b0", "heads/b2");
    support::ok(&second, "b2 into b0, from the same baseline");
    ok(&repo, &["verify"]);
    // The merged branch holds every line's files, each once, as the lines left them.
    let tree =
        String::from_utf8_lossy(&ok(&repo, &["tree", "--ref", "heads/b0"]).stdout).to_string();
    let files: Vec<String> = if edit {
        (0..3).map(|line| format!("s{line}.txt")).collect()
    } else {
        (0..3)
            .flat_map(|line| (1..=2).map(move |step| format!("s{line}-{step}.txt")))
            .collect()
    };
    for file in files {
        assert_eq!(tree.matches(&file).count(), 1, "{file}: {tree}");
    }
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_second_merge_from_the_same_baseline_seals_when_each_block_adds_a_file() {
    second_merge("v067d-newfile", false);
}

#[test]
fn a_second_merge_from_the_same_baseline_seals_when_each_block_edits_its_file() {
    second_merge("v067d-edit", true);
}

/// The merged-in side holds a merge: `b3` into `b2`, then `b2` into `b0` from the tip of `b2` that `b0` already holds.
#[test]
fn a_side_that_holds_a_merge_is_merged_with_each_patch_once() {
    let (repo, base) = lines("v067d-from-a-merge", 4, false);
    support::ok(&merge(&repo, &base, "heads/b0", "heads/b2"), "b2 into b0");
    let earlier_b2 = tips(&repo, "heads/b2")[0].clone();
    support::ok(&merge(&repo, &base, "heads/b2", "heads/b3"), "b3 into b2");
    support::ok(
        &merge(&repo, &earlier_b2, "heads/b0", "heads/b2"),
        "b2 into b0 again, from the tip it already holds",
    );
    ok(&repo, &["verify"]);
    let tree =
        String::from_utf8_lossy(&ok(&repo, &["tree", "--ref", "heads/b0"]).stdout).to_string();
    for file in ["s3-1.txt", "s3-2.txt", "s2-1.txt", "s0-2.txt"] {
        assert_eq!(tree.matches(file).count(), 1, "{file}: {tree}");
    }
    let _ = std::fs::remove_dir_all(&repo);
}

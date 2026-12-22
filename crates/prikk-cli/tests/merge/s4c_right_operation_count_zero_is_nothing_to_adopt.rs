//! 0.70.0 Series 4c (4.6): **`merge-plan`'s `right.operation_count` is `0` exactly when the right side has nothing to adopt** (`json.md`). A test pins it over the shapes a history gives: the right
//! side with no patch of its own (0), one operation (1), several (more than 1, in one patch and in two), a patch both sides hold beside one of the right's own (counted once, not twice), and a
//! criss-cross, where each side holds the other's patches: `0` when the right adds nothing, `1` with one operation of its own.
//!
//! In each case the count, the action sentence (`nothing to merge: …` when it is `0`) and a `merge` of it agree. **No new `action` value**: the id is `review-then-merge` throughout.
//!
//! **Perturbations** (on the commit sent, in the report): the right's count held at 1 or more, and `right_adopts_nothing` never set: the `0` cases fail.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;
use crate::support::json::{Value, parse};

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

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn seal_file(repo: &Path, file: &str, message: &str) {
    std::fs::write(repo.join(file), format!("{message}\n")).unwrap();
    ok(repo, &["commit", "-m", message]);
    ok(repo, &["seal", "--allow-no-audit"]);
}

fn tip(repo: &Path, name: &str) -> String {
    let log = ok(repo, &["log", "--ref", name, "--format", "json"]);
    parse(&String::from_utf8_lossy(&log.stdout))
        .get("blocks")
        .as_array()[0]
        .get("block_id")
        .as_str()
        .to_string()
}

/// A repository with `base` on `heads/main` and the branches `heads/left` and `heads/right` cut there; `heads/left` is current. `heads/left` holds one block of its own, so the two
/// have diverged (a branch that is merely behind is the first case's own).
fn repo_with_two_branches(tag: &str) -> (PathBuf, String) {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    seal_file(&repo, "base.txt", "base");
    let base = tip(&repo, "heads/main");
    for name in ["left", "right"] {
        ok(
            &repo,
            &[
                "branch",
                "create",
                &format!("heads/{name}"),
                "--from",
                &base,
            ],
        );
    }
    ok(&repo, &["branch", "switch", "heads/left"]);
    seal_file(&repo, "left.txt", "left's own");
    (repo, base)
}

fn plan(repo: &Path, baseline: Option<&str>) -> (Value, String) {
    let mut args = vec!["merge-plan"];
    if let Some(baseline) = baseline {
        args.extend(["--baseline-block", baseline]);
    }
    args.extend(["--left-ref", "heads/left", "--right-ref", "heads/right"]);
    let text = said(&ok(repo, &args));
    args.extend(["--format", "json"]);
    let json = parse(&String::from_utf8_lossy(&ok(repo, &args).stdout));
    (json, text)
}

fn count(json: &Value) -> usize {
    match json.get("right").get("operation_count") {
        Value::Number(n) => n.parse().unwrap(),
        other => panic!("operation_count is {other:?}"),
    }
}

/// What a plan with a right side that adds nothing says, in text and JSON, and what `merge` does.
fn assert_nothing_to_adopt(repo: &Path, baseline: Option<&str>, case: &str) {
    let (json, text) = plan(repo, baseline);
    assert_eq!(count(&json), 0, "{case}: {json:?}");
    assert_eq!(
        json.get("action_message").as_str(),
        prikk_store::NOTHING_TO_ADOPT_ACTION,
        "{case}: {text}"
    );
    // No new action id.
    assert_eq!(
        json.get("action").as_str(),
        "review-then-merge",
        "{case}: {json:?}"
    );
    assert!(text.contains("right operations: 0"), "{case}: {text}");
    let mut args = vec!["merge", "--allow-no-audit"];
    if let Some(baseline) = baseline {
        args.extend(["--baseline-block", baseline]);
    }
    args.extend(["--into", "heads/left", "--from", "heads/right"]);
    let merged = run(repo, &args);
    assert_eq!(
        merged.status.code(),
        Some(1),
        "{case}: a merge of it has nothing to adopt: {}",
        said(&merged)
    );
}

/// A plan with a right side that adds something: the count is above 0 and the action sentence is the row's own.
fn assert_something_to_adopt(repo: &Path, baseline: Option<&str>, expected: usize, case: &str) {
    let (json, text) = plan(repo, baseline);
    assert_eq!(count(&json), expected, "{case}: {json:?}");
    assert_ne!(
        json.get("action_message").as_str(),
        prikk_store::NOTHING_TO_ADOPT_ACTION,
        "{case}: {text}"
    );
    assert_eq!(
        json.get("action").as_str(),
        "review-then-merge",
        "{case}: {json:?}"
    );
    assert!(
        text.contains(&format!("right operations: {expected}")),
        "{case}: {text}"
    );
}

/// **0: the right side holds nothing of its own** (it is cut at the baseline and has not moved).
#[test]
fn a_right_side_with_no_patch_of_its_own_counts_zero_and_has_nothing_to_adopt() {
    let (repo, _) = repo_with_two_branches("s4c-op-zero");
    assert_nothing_to_adopt(&repo, None, "right cut at the baseline");
}

/// **1: one operation** (one file created).
#[test]
fn a_right_side_with_one_operation_counts_one() {
    let (repo, _) = repo_with_two_branches("s4c-op-one");
    ok(&repo, &["branch", "switch", "heads/right"]);
    seal_file(&repo, "right.txt", "right's own");
    ok(&repo, &["branch", "switch", "heads/left"]);
    assert_something_to_adopt(&repo, None, 1, "one operation");
}

/// **More than 1: operations, not patches.** Two files in one patch is `2`, and so are two patches of one operation each.
#[test]
fn a_right_side_with_several_operations_counts_them_all() {
    let (repo, _) = repo_with_two_branches("s4c-op-many-one-patch");
    ok(&repo, &["branch", "switch", "heads/right"]);
    std::fs::write(repo.join("r1.txt"), "r1\n").unwrap();
    std::fs::write(repo.join("r2.txt"), "r2\n").unwrap();
    ok(&repo, &["commit", "-m", "two files"]);
    ok(&repo, &["seal", "--allow-no-audit"]);
    ok(&repo, &["branch", "switch", "heads/left"]);
    assert_something_to_adopt(&repo, None, 2, "two operations in one patch");

    let (repo, _) = repo_with_two_branches("s4c-op-many-two-patches");
    ok(&repo, &["branch", "switch", "heads/right"]);
    seal_file(&repo, "r1.txt", "first");
    seal_file(&repo, "r2.txt", "second");
    ok(&repo, &["branch", "switch", "heads/left"]);
    assert_something_to_adopt(&repo, None, 2, "one operation in each of two patches");
}

/// **A shared patch is not the right side's own:** both sides hold the same edit (one patch id) beside one operation of their own (the right's own comes first, so the two blocks that
/// carry the edit are different blocks, which is when it is a *shared patch* and not part of the baseline): the right counts its one operation, not two.
#[test]
fn a_patch_both_sides_hold_is_not_counted() {
    let repo = support::unique_repo("s4c-op-shared");
    support::init(&repo);
    support::trust_maintainer(&repo);
    std::fs::write(repo.join("t.txt"), "one\ntwo\nthree\nfour\nfive\n").unwrap();
    ok(&repo, &["commit", "--from-worktree", "-m", "base"]);
    ok(&repo, &["seal", "--allow-no-audit"]);
    for name in ["left", "right"] {
        ok(
            &repo,
            &[
                "branch",
                "create",
                &format!("heads/{name}"),
                "--from",
                "heads/main",
            ],
        );
    }
    let edit = |repo: &Path| {
        std::fs::write(repo.join("t.txt"), "one\ntwo\nthree\nfour\nFIVE\n").unwrap();
        ok(repo, &["commit", "--from-worktree", "-m", "shared edit"]);
        ok(repo, &["seal", "--allow-no-audit"]);
    };
    ok(&repo, &["branch", "switch", "heads/left"]);
    edit(&repo);
    seal_file(&repo, "left.txt", "left's own");
    ok(&repo, &["branch", "switch", "heads/right"]);
    seal_file(&repo, "right.txt", "right's own");
    edit(&repo);
    ok(&repo, &["branch", "switch", "heads/left"]);

    let (json, text) = plan(&repo, None);
    assert!(
        text.contains("shared patches: 1, held by both branches since the baseline"),
        "the edit is one patch on both sides: {text}"
    );
    assert_eq!(
        count(&json),
        1,
        "the right's own file, and not the shared edit: {json:?}"
    );
    assert_something_to_adopt(&repo, None, 1, "a shared patch and one of its own");
}

/// **A criss-cross:** each side has merged the other's earlier tip, so each holds both sides' patches (the same patch ids, in new blocks). With the baseline given (the newest
/// common block is not one), the right holds nothing of its own: `0`; with a file of its own: `1`, the shared patches not counted.
#[test]
fn in_a_criss_cross_the_patches_both_sides_hold_are_not_counted() {
    let (repo, base) = repo_with_two_branches("s4c-op-criss-cross");
    // The right's own block, then the criss-cross: the left merges the right; the right merges the left's earlier tip.
    ok(&repo, &["branch", "switch", "heads/right"]);
    seal_file(&repo, "right.txt", "right's own");
    ok(&repo, &["branch", "switch", "heads/left"]);
    let left_before = tip(&repo, "heads/left");
    ok(
        &repo,
        &[
            "branch",
            "create",
            "heads/left-before",
            "--from",
            &left_before,
        ],
    );
    ok(
        &repo,
        &[
            "merge",
            "--allow-no-audit",
            "--baseline-block",
            &base,
            "--into",
            "heads/left",
            "--from",
            "heads/right",
        ],
    );
    ok(&repo, &["branch", "switch", "heads/right"]);
    ok(
        &repo,
        &[
            "merge",
            "--allow-no-audit",
            "--baseline-block",
            &base,
            "--into",
            "heads/right",
            "--from",
            "heads/left-before",
        ],
    );
    ok(&repo, &["branch", "switch", "heads/left"]);

    let (_, text) = plan(&repo, Some(&base));
    assert!(
        text.contains("shared patches: 2"),
        "each side holds both patches: {text}"
    );
    assert_nothing_to_adopt(&repo, Some(&base), "a criss-cross, the right adds nothing");

    ok(&repo, &["branch", "switch", "heads/right"]);
    seal_file(&repo, "right-two.txt", "right's second");
    ok(&repo, &["branch", "switch", "heads/left"]);
    assert_something_to_adopt(&repo, Some(&base), 1, "a criss-cross and one of its own");
}

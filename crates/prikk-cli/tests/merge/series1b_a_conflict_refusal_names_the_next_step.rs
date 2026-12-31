//! 0.71.0 Series 1b, item 4: **`prikk merge`'s refusal of a conflict names a next step.** It said *merge refused: X is not confluent with Y from baseline B (outcome: Conflict, reason:
//! pair_conflict)* and stopped. It now says that nothing was written, names `prikk diff --from B --to <ref>` for each side, and names the guide's section *When the two edits conflict*, without the
//! recipe. Each command it names is run here, **for two local branches, to one branch and `verify` 0** (the two-machines route is the guide's own, walked by hand: `.git-exclude/logs/0.71.0-series-1/`).
//!
//! **Red control:** the sentence cut back to the old words: the first assertion is red.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support::{self, MAINTAINER_KEY_ID, MAINTAINER_SEED};
use std::path::Path;
use std::process::{Command, Output};

fn signed(repo: &Path) -> Command {
    let mut cmd = support::prikk(repo);
    cmd.env("PRIKK_MAINTAINER_KEY_ID", MAINTAINER_KEY_ID).env(
        "PRIKK_MAINTAINER_SEED_FILE",
        support::seed_file(&support::hex(&MAINTAINER_SEED)),
    );
    cmd
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn a_conflict_refusal_says_nothing_was_written_and_names_diff_and_the_guide_and_the_route_runs() {
    let repo = support::unique_repo("s1b-conflict");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"1\n2\n3\n", "base");
    support::ok(
        &signed(&repo)
            .args(["branch", "create", "heads/other", "--from", "heads/main"])
            .output()
            .unwrap(),
        "branch create heads/other",
    );
    support::generation(&repo, "heads/main", "a.txt", b"main\n2\n3\n", "on main");
    support::ok(
        &signed(&repo)
            .args(["branch", "switch", "heads/other"])
            .output()
            .unwrap(),
        "branch switch heads/other",
    );
    support::generation(&repo, "heads/other", "a.txt", b"other\n2\n3\n", "on other");

    let before = support::store_bytes(&repo);
    let merged = signed(&repo)
        .args([
            "merge",
            "--allow-no-audit",
            "--into",
            "heads/other",
            "--from",
            "heads/main",
        ])
        .output()
        .unwrap();
    let words = said(&merged);
    assert!(!merged.status.success(), "{words}");
    assert!(
        words.contains("is not confluent with heads/other from baseline"),
        "{words}"
    );
    assert!(words.contains("Nothing was written"), "{words}");
    assert!(
        words.contains("\"When the two edits conflict\"")
            && words.contains("\"More Than One Machine\""),
        "{words}"
    );
    // The refusal names the guide and its section by title; the page holds that title (0.73.0).
    let page = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/src/guide/more-than-one-machine.md"),
    )
    .expect("the guide page");
    assert_eq!(page.lines().next(), Some("# More Than One Machine"));
    assert!(
        page.lines()
            .any(|line| line.starts_with('#') && line.ends_with(" When the two edits conflict")),
        "the section the refusal names is on the page"
    );
    assert_eq!(
        support::store_bytes(&repo),
        before,
        "the refusal wrote nothing"
    );
    let baseline = words
        .split("from baseline ")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .expect("the baseline is named")
        .to_string();
    assert!(
        words.contains(&format!("`prikk diff --from {baseline} --to heads/other`")),
        "{words}"
    );
    for side in ["heads/other", "heads/main"] {
        let diff = support::prikk(&repo)
            .args(["diff", "--from", &baseline, "--to", side])
            .output()
            .unwrap();
        support::ok(&diff, &format!("diff --to {side}"));
        assert!(said(&diff).contains("modified a.txt"), "{}", said(&diff));
    }
    assert!(words.contains("`--to heads/main`"), "{words}");

    // The guide's route, with two local branches: one side's line becomes the common one (heads/main's), the other's text is written on top of it, and the old branch is closed.
    support::ok(
        &signed(&repo)
            .args(["branch", "create", "heads/shared", "--from", "heads/main"])
            .output()
            .unwrap(),
        "branch create heads/shared",
    );
    support::ok(
        &signed(&repo)
            .args(["branch", "switch", "heads/shared"])
            .output()
            .unwrap(),
        "branch switch heads/shared",
    );
    support::generation(
        &repo,
        "heads/shared",
        "a.txt",
        b"main and other\n2\n3\n",
        "the work of heads/other, again",
    );
    support::ok(
        &signed(&repo)
            .args(["branch", "close", "heads/other"])
            .output()
            .unwrap(),
        "branch close heads/other",
    );
    support::ok(
        &signed(&repo)
            .args(["branch", "close", "heads/main"])
            .output()
            .unwrap(),
        "branch close heads/main",
    );
    assert_eq!(support::verify(&repo).status.code(), Some(0));
}

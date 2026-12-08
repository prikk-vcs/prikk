//! 0.66.0 Series 4d, through the compiled binary: **a distrusted record that only closed branches reach is a note, and `verify` exits `0`**;
//! one that anything else reaches stays a failure.
//!
//! **Red controls:** count a branch closed whoever signed the close, and `a_close_by_the_removed_key_sets_nothing_aside` goes red; walk the closed branches before the open roots, and `a_tag_or_a_received_ref_that_reaches_it_keeps_the_failure` goes
//! red; do not take a received ref's history out of the set, and its second half goes red.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use super::v065s3_branch_reopen::{
    adopt, as_maintainer, commit_on, ok, one, seal_main, seeded, stderr,
};

const SEED_TWO: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const CODE: &str = "PRIKK-TRUST-CLOSED-BRANCH-SET-ASIDE";

/// `heads/keep` at the root (trusted, current), and `heads/main` holding a block by key two. The key is not removed yet.
fn two_branches(tag: &str) -> PathBuf {
    let repo = seeded(tag);
    ok(
        &one(
            &repo,
            &["branch", "create", "heads/keep", "--from", "heads/main"],
        ),
        "branch create",
    );
    adopt(&repo, "key-two", SEED_TWO);
    commit_on(&repo, "heads/main", "main.txt", "main\n");
    seal_main(&repo, "key-two", SEED_TWO);
    repo
}

fn remove_key_two(repo: &Path) {
    ok(
        &one(
            repo,
            &["trust", "maintainer", "remove", "--key-id", "key-two"],
        ),
        "remove key-two",
    );
}

fn close_main(repo: &Path) {
    ok(&one(repo, &["branch", "switch", "heads/keep"]), "switch");
    ok(&one(repo, &["branch", "close", "heads/main"]), "close");
}

/// The exit code, the text and the JSON of `verify`.
fn verify(repo: &Path) -> (Option<i32>, String, String) {
    let text = one(repo, &["verify"]);
    let json = one(repo, &["verify", "--format", "json"]);
    assert_eq!(text.status.code(), json.status.code(), "{}", stderr(&text));
    (
        text.status.code(),
        String::from_utf8_lossy(&text.stdout).to_string(),
        String::from_utf8_lossy(&json.stdout).to_string(),
    )
}

#[test]
fn open_it_fails_and_closed_it_is_a_note() {
    let repo = two_branches("v066d-note");
    remove_key_two(&repo);
    let (code, text, json) = verify(&repo);
    assert_eq!(code, Some(1), "{text}");
    assert!(!text.contains(CODE), "{text}");
    assert!(json.contains("\"closed_branch_set_aside\": []"), "{json}");

    close_main(&repo);
    let (code, text, json) = verify(&repo);
    assert_eq!(code, Some(0), "{text}");
    // The block, the RefState that published it and that RefState's log record.
    assert!(
        text.contains("records set aside on closed branches: 3\n"),
        "{text}"
    );
    assert!(text.contains(&format!("set-aside [{CODE}]: ")), "{text}");
    assert!(
        text.contains("is reached only by closed branches (heads/main): set aside, still readable"),
        "{text}"
    );
    for kind in ["block", "ref-state", "ref-update"] {
        assert!(
            json.contains(&format!(
                "\"code\": \"{CODE}\", \"object_type\": \"{kind}\""
            )),
            "{kind}: {json}"
        );
    }
    assert!(json.contains("\"publication_trust_issues\": []"), "{json}");

    // `doctor` says it in the same words.
    let doctor = one(&repo, &["doctor"]);
    ok(&doctor, "doctor");
    let doctor = String::from_utf8_lossy(&doctor.stdout).to_string();
    assert!(doctor.contains(CODE), "{doctor}");
    assert!(doctor.contains("set aside, still readable"), "{doctor}");

    // Still readable, and still not to be built on.
    let out_dir = repo.with_extension("extracted");
    ok(
        &one(
            &repo,
            &["extract", "--ref", "heads/main", out_dir.to_str().unwrap()],
        ),
        "extract",
    );
    assert_eq!(
        std::fs::read_to_string(out_dir.join("main.txt")).unwrap(),
        "main\n"
    );
    let merge = one(
        &repo,
        &["branch", "create", "heads/n", "--from", "heads/main"],
    );
    assert_eq!(merge.status.code(), Some(1), "{}", stderr(&merge));
    let _ = std::fs::remove_dir_all(&out_dir);
    let _ = std::fs::remove_dir_all(&repo);
}

/// A distrusted record does not decide how distrusted records are judged: the removed key's own close sets nothing aside. Red control:
/// count every closed branch, whoever signed the close.
#[test]
fn a_close_by_the_removed_key_sets_nothing_aside() {
    let repo = two_branches("v066d-own-close");
    ok(&one(&repo, &["branch", "switch", "heads/keep"]), "switch");
    ok(
        &as_maintainer(
            &repo,
            "key-two",
            SEED_TWO,
            &["branch", "close", "heads/main"],
        ),
        "key two closes",
    );
    remove_key_two(&repo);
    let (code, text, json) = verify(&repo);
    assert_eq!(code, Some(1), "{text}");
    // The block, both RefStates it signed and their two log records.
    assert!(text.contains("publication trust issues: 5\n"), "{text}");
    assert!(json.contains("\"closed_branch_set_aside\": []"), "{json}");
    // And a closed branch cannot be closed again by a key that counts.
    let again = one(&repo, &["branch", "close", "heads/main"]);
    assert!(
        stderr(&again).contains("already closed"),
        "{}",
        stderr(&again)
    );
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_tag_or_a_received_ref_that_reaches_it_keeps_the_failure() {
    let repo = two_branches("v066d-tag");
    ok(
        &one(
            &repo,
            &["tag", "create", "tags/t", "--target", "heads/main"],
        ),
        "tag",
    );
    remove_key_two(&repo);
    close_main(&repo);
    let (code, text, _) = verify(&repo);
    assert_eq!(code, Some(1), "the tag reaches the block: {text}");
    assert!(text.contains("PRIKK-TRUST-PUBLICATION-UNTRUSTED"), "{text}");

    let repo2 = two_branches("v066d-received");
    let bundle = repo2.join("main.bundle");
    let bundle = bundle.to_str().unwrap();
    ok(
        &one(
            &repo2,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                bundle,
            ],
        ),
        "export",
    );
    ok(
        &one(&repo2, &["bundle", "import", "--input", bundle]),
        "import",
    );
    remove_key_two(&repo2);
    close_main(&repo2);
    let (code, text, _) = verify(&repo2);
    assert_eq!(
        code,
        Some(1),
        "remotes/heads/main reaches the block: {text}"
    );
    // The log record is the closed branch's alone: it is set aside while the block and the RefState fail.
    assert!(
        text.contains("records set aside on closed branches: 1\n"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_dir_all(&repo2);
}

#[test]
fn another_open_branch_that_reaches_it_keeps_the_failure() {
    let repo = two_branches("v066d-open");
    ok(
        &one(
            &repo,
            &["branch", "create", "heads/other", "--from", "heads/main"],
        ),
        "branch create",
    );
    remove_key_two(&repo);
    close_main(&repo);
    let (code, text, _) = verify(&repo);
    assert_eq!(code, Some(1), "{text}");
    let _ = std::fs::remove_dir_all(&repo);
}

/// The number after `before` in `text`, or zero when `before` is not there.
fn number_after(text: &str, before: &str) -> usize {
    text.split(before)
        .nth(1)
        .and_then(|rest| rest.split(|c: char| !c.is_ascii_digit()).next())
        .map_or(0, |digits| digits.parse().unwrap())
}

/// **`remove --plan-only` says how many of what it stops `verify` will note**: the plan's total is `verify`'s failures and notes together, and
/// the number it calls closed-only is the number of notes. Red control: report that number as zero.
#[test]
fn the_plan_counts_what_verify_will_note() {
    type Setup = fn(&Path);
    let cases: [(&str, Setup, (usize, usize)); 5] = [
        ("open", |_| {}, (3, 0)),
        ("closed", close_main, (3, 3)),
        (
            "closed-by-the-departing-key",
            |repo| {
                ok(&one(repo, &["branch", "switch", "heads/keep"]), "switch");
                ok(
                    &as_maintainer(
                        repo,
                        "key-two",
                        SEED_TWO,
                        &["branch", "close", "heads/main"],
                    ),
                    "close",
                );
            },
            (5, 0),
        ),
        (
            "closed-and-tagged",
            |repo| {
                ok(
                    &one(repo, &["tag", "create", "tags/t", "--target", "heads/main"]),
                    "tag",
                );
                close_main(repo);
            },
            (3, 2),
        ),
        (
            "closed-and-received",
            |repo| {
                let bundle = repo.join("main.bundle");
                let bundle = bundle.to_str().unwrap();
                ok(
                    &one(
                        repo,
                        &[
                            "bundle",
                            "export",
                            "--ref",
                            "heads/main",
                            "--output",
                            bundle,
                        ],
                    ),
                    "export",
                );
                ok(
                    &one(repo, &["bundle", "import", "--input", bundle]),
                    "import",
                );
                close_main(repo);
            },
            (3, 1),
        ),
    ];
    for (name, setup, (stops, noted)) in cases {
        let repo = two_branches(&format!("v066d-plan-{name}"));
        setup(&repo);
        let plan = one(
            &repo,
            &[
                "trust",
                "maintainer",
                "remove",
                "--key-id",
                "key-two",
                "--plan-only",
            ],
        );
        ok(&plan, name);
        let plan = String::from_utf8_lossy(&plan.stdout).to_string();
        assert_eq!(number_after(&plan, " stops "), stops, "{name}: {plan}");
        assert_eq!(number_after(&plan, "of these, "), noted, "{name}: {plan}");
        remove_key_two(&repo);
        let (_, text, _) = verify(&repo);
        let failed = number_after(&text, "publication trust issues: ");
        let aside = number_after(&text, "records set aside on closed branches: ");
        assert_eq!((failed + aside, aside), (stops, noted), "{name}: {text}");
        let _ = std::fs::remove_dir_all(&repo);
    }
}

//! 0.64.0 Series 2e I2: **`init` writes the worktree record only where the repository holds nothing.** Over published history it wrote an
//! unborn `heads/main` record over a missing one: the next `branch switch` then left `main`'s files, and the next `commit` recorded
//! them as the user's. Through the compiled binary.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

fn record_path(repo: &Path) -> PathBuf {
    repo.join(".prikk/worktree.baseline")
}

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        )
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

/// `heads/main`: `a.txt` and `d.txt`; `heads/other`: `a.txt` and `e.txt`; on `main`, its record removed.
fn two_branches_and_no_record(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    support::ok(
        &support::branch_create(&repo, "heads/other", "heads/main"),
        "branch create",
    );
    support::ok(
        &run(&repo, &["branch", "switch", "heads/other"]),
        "switch to other",
    );
    support::generation(&repo, "heads/other", "e.txt", b"e\n", "other");
    support::ok(
        &run(&repo, &["branch", "switch", "heads/main"]),
        "switch to main",
    );
    support::generation(&repo, "heads/main", "d.txt", b"d\n", "main");
    std::fs::remove_file(record_path(&repo)).unwrap();
    repo
}

/// Perturb: write the unborn record where anything is published: `d.txt` stays and the commit records it, red.
#[test]
fn a_switch_after_init_over_history_leaves_nothing_of_main_to_commit() {
    for torn in [false, true] {
        let repo = two_branches_and_no_record("v064s2e-init-history");
        if torn {
            // What a write cut part-way leaves; it reads as no record.
            std::fs::write(record_path(&repo), "").unwrap();
        }
        support::ok(&run(&repo, &["init"]), "init");
        let after_init = std::fs::read(record_path(&repo)).unwrap_or_default();
        support::ok(
            &run(&repo, &["branch", "switch", "heads/other"]),
            "switch to other",
        );
        assert!(!repo.join("d.txt").exists(), "torn={torn}: d.txt is main's");
        std::fs::write(repo.join("u.txt"), "u\n").unwrap();
        let committed = run(&repo, &["commit", "-m", "u"]);
        support::ok(&committed, "commit");
        let said = text(&committed);
        assert!(said.contains("create-file u.txt"), "torn={torn}: {said}");
        assert!(!said.contains("d.txt"), "torn={torn}: {said}");
        assert_eq!(after_init, b"", "torn={torn}: `init` wrote no record");
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// A queued commit with nothing published is history too; with it gone, `init` writes the record again.
#[test]
fn init_writes_no_record_over_a_queued_commit_and_writes_one_over_nothing() {
    let repo = support::unique_repo("v064s2e-init-queued");
    support::init(&repo);
    std::fs::remove_file(record_path(&repo)).unwrap();
    support::ok(&run(&repo, &["init"]), "init over nothing");
    assert!(record_path(&repo).exists(), "nothing held: written");

    std::fs::write(repo.join("a.txt"), "a\n").unwrap();
    support::ok(&run(&repo, &["commit", "-m", "a"]), "commit");
    std::fs::remove_file(record_path(&repo)).unwrap();
    support::ok(&run(&repo, &["init"]), "init over a queued commit");
    assert!(!record_path(&repo).exists(), "a queued commit: none");
    let _ = std::fs::remove_dir_all(repo);
}

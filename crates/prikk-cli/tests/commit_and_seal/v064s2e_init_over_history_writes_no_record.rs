//! 0.64.0 Series 2e I2: **`init` writes the worktree record only where the repository holds nothing.** Over published history it wrote an
//! unborn `heads/main` record over a missing one: the next `branch switch` then left `main`'s files, and the next `commit` recorded
//! them as the user's. Through the compiled binary.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

pub(crate) fn record_path(repo: &Path) -> PathBuf {
    repo.join(".prikk/worktree.baseline")
}

pub(crate) fn run(repo: &Path, args: &[&str]) -> Output {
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

pub(crate) fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// `heads/main`: `a.txt` and `d.txt`; `heads/other`: `a.txt` and `e.txt`; on `main`, its record removed.
pub(crate) fn two_branches_and_no_record(tag: &str) -> PathBuf {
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

/// 0.64.0 Series 2e W3: the record 0.63.0's `init` left. `doctor` says what the record says, and the switch it names is walked: over
/// an edit it refuses, and with the file moved aside it finishes. Perturb: word it as any stale record, red.
#[test]
fn doctor_words_an_unborn_record_over_history_and_its_way_on_works() {
    let repo = support::unique_repo("v064s2e-doctor-unborn");
    support::init(&repo);
    let unborn = std::fs::read(record_path(&repo)).unwrap();
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    std::fs::write(record_path(&repo), &unborn).unwrap();
    std::fs::write(repo.join("b.txt"), "b\n").unwrap();

    let said = text(&run(&repo, &["doctor"]));
    assert!(
        said.contains("nothing was written to this worktree, but heads/main has history"),
        "{said}"
    );
    assert!(!said.contains("a switch stopped"), "{said}");
    assert!(
        said.contains("run `prikk branch switch heads/main`"),
        "{said}"
    );

    std::fs::write(repo.join("c.txt"), "c\n").unwrap();
    support::generation(&repo, "heads/main", "c.txt", b"c\n", "second");
    std::fs::write(record_path(&repo), &unborn).unwrap();
    std::fs::write(repo.join("a.txt"), "mine\n").unwrap();
    let refused = run(&repo, &["branch", "switch", "heads/main"]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(text(&refused).contains("a.txt"), "{}", text(&refused));
    std::fs::rename(repo.join("a.txt"), repo.join("a.mine")).unwrap();
    support::ok(
        &run(&repo, &["branch", "switch", "heads/main"]),
        "switch with the file aside",
    );
    assert!(!text(&run(&repo, &["doctor"])).contains("WORKTREE-RECORD"));
    let _ = std::fs::remove_dir_all(repo);
}

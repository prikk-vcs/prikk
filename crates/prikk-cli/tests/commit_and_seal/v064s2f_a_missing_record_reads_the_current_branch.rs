//! 0.64.0 Series 2f U1(a): **with no worktree record, a writing checkout reads the current branch as what is being left**, as `branch switch`
//! and `commit` do. It asked nothing there: `main`'s files stayed beside the target's. Through the compiled binary.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use crate::support;
use crate::v064s2e_init_over_history_writes_no_record::{
    record_path, run, text, two_branches_and_no_record,
};

/// `heads/base` stays at `main`'s first Block (a checkpoint, so it has a snapshot) and holds `a.txt`; `main` then adds `d.txt`. Perturb:
/// ask nothing where there is no record: the checkout exits 0, red.
#[test]
fn a_checkout_with_no_record_refuses_to_leave_the_current_branchs_files() {
    for mode in [
        "--patch-materialize",
        "--patch-materialize-delete",
        "--snapshot-materialize",
    ] {
        let repo = support::unique_repo("v064s2f-checkout-norec");
        support::init(&repo);
        support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
        support::ok(
            &support::branch_create(&repo, "heads/base", "heads/main"),
            "branch create",
        );
        support::generation(&repo, "heads/main", "d.txt", b"d\n", "main");
        std::fs::remove_file(record_path(&repo)).unwrap();

        let refused = run(&repo, &["checkout", mode, "--ref", "heads/base"]);
        let said = text(&refused);
        assert_eq!(refused.status.code(), Some(1), "{mode}: {said}");
        assert!(
            said.contains(
                "does not have 1 file(s) of heads/main, the current branch (this worktree has no record)"
            ),
            "{mode}: {said}"
        );
        assert!(said.contains("d.txt"), "{mode}: {said}");
        assert!(!record_path(&repo).exists(), "{mode}: nothing was written");
        assert!(
            said.contains("prikk branch switch heads/base"),
            "{mode}: {said}"
        );
        support::ok(
            &run(&repo, &["branch", "switch", "heads/base"]),
            "the named switch",
        );
        assert!(!repo.join("d.txt").exists(), "{mode}");
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// A queued commit on the current branch is part of what is being left, as `branch switch` reads it.
#[test]
fn a_queued_files_is_part_of_what_is_left() {
    let repo = two_branches_and_no_record("v064s2f-checkout-norec-queued");
    std::fs::remove_file(repo.join("d.txt")).unwrap();
    std::fs::write(repo.join("q.txt"), "q\n").unwrap();
    support::ok(&run(&repo, &["commit", "-m", "d goes, q comes"]), "commit");
    let _ = std::fs::remove_file(record_path(&repo));
    let refused = run(
        &repo,
        &["checkout", "--patch-materialize", "--ref", "heads/other"],
    );
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(said.contains("q.txt"), "{said}");
    let _ = std::fs::remove_dir_all(repo);
}

/// Where the pointer says nothing either, there is no branch to read: nothing is asked, as before.
#[test]
fn with_no_record_and_no_current_branch_nothing_is_asked() {
    let repo = two_branches_and_no_record("v064s2f-checkout-norec-nopointer");
    std::fs::write(repo.join(".prikk/current-branch"), "garbage\n").unwrap();
    let out = run(
        &repo,
        &["checkout", "--patch-materialize", "--ref", "heads/other"],
    );
    support::ok(&out, "checkout");
    assert!(repo.join("d.txt").exists() && repo.join("e.txt").exists());
    let _ = std::fs::remove_dir_all(repo);
}

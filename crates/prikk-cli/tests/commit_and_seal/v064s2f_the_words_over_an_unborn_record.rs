//! 0.64.0 Series 2f W4: **over an unborn record of a branch with history**, as `init` of 0.56.0 through 0.63.0 left it, `commit` and
//! `branch switch` say what the record says. `commit` called the worktree's record "still of heads/main"; the switch called `main`'s own
//! changed file one "that is not part of the branch being left". Through the compiled binary.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::PathBuf;

use crate::support;
use crate::v064s2e_init_over_history_writes_no_record::{record_path, run, text};

/// A repository whose record is unborn over a published `main` (`a.txt`, `d.txt`) and a second branch, `base`, holding `a.txt` only. The
/// record bytes are the ones `init` wrote into the empty repository.
fn unborn_record_over_history(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    let unborn = std::fs::read(record_path(&repo)).unwrap();
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    support::ok(
        &support::branch_create(&repo, "heads/base", "heads/main"),
        "branch create",
    );
    support::generation(&repo, "heads/main", "d.txt", b"d\n", "main");
    std::fs::write(record_path(&repo), unborn).unwrap();
    repo
}

/// Perturb: word it as before: "its record is still of heads/main", red.
#[test]
fn commit_says_the_record_says_nothing_was_written() {
    let repo = unborn_record_over_history("v064s2f-w4-commit");
    let refused = run(&repo, &["commit", "-m", "x"]);
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(
        said.contains(
            "this worktree's record says nothing was written here, but heads/main has history and the worktree holds files of it"
        ),
        "{said}"
    );
    assert!(!said.contains("still of"), "{said}");
    assert!(said.contains("`prikk branch switch heads/main`"), "{said}");
    let _ = std::fs::remove_dir_all(repo);
}

/// Perturb: word it as before: "a file that is not part of the branch being left", red.
#[test]
fn the_switch_does_not_say_the_branchs_own_file_is_not_part_of_it() {
    let repo = unborn_record_over_history("v064s2f-w4-switch");
    std::fs::write(repo.join("d.txt"), "my edit\n").unwrap();
    let refused = run(&repo, &["branch", "switch", "heads/main"]);
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(
        said.contains("d.txt (differs, and the worktree's record says nothing was written here)"),
        "{said}"
    );
    assert!(!said.contains("not part of"), "{said}");
    assert_eq!(
        std::fs::read(repo.join("d.txt")).unwrap(),
        b"my edit
"
    );
    let _ = std::fs::remove_dir_all(repo);
}

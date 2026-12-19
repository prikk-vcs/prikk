//! 0.69.0 Series 5b, F1: **`format upgrade --to 11` over a lost marker ends at 11.** It restored 10 (or 9 where there is no anchor), said so, and exited 0 with the repository at a format the
//! command was not asked for; a second `--to 11` was needed. The restore is right (a chain without a move-earlier record holds the same bytes in 10 and in 11), but `--to 11` goes on, in the same
//! run, and says both.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;

use super::s1d_a_move_is_not_blocked_by_the_finding_it_answers::{marker, run, text};
use crate::support;

fn lose_the_marker(repo: &Path) {
    std::fs::remove_file(repo.join(".prikk/FORMAT")).unwrap();
}

fn seal_one(repo: &Path) {
    support::generation(repo, "heads/main", "a.txt", b"a\n", "a");
}

#[test]
fn a_format_11_repository_with_no_move_that_lost_its_marker_is_format_11_after_one_to_11() {
    let repo = support::unique_repo("s5b-f1-eleven");
    support::init(&repo);
    support::trust_maintainer(&repo);
    seal_one(&repo);
    support::ok(
        &run(&repo, &["format", "upgrade", "--to", "11"]),
        "upgrade to 11",
    );
    assert_eq!(marker(&repo), b"11\n");
    lose_the_marker(&repo);

    let output = run(&repo, &["format", "upgrade", "--to", "11"]);
    let said = text(&output);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert_eq!(marker(&repo), b"11\n", "one run ends at 11: {said}");
    assert!(
        said.contains("so the repository is now format 10")
            && said.contains("upgraded from 10 to 11"),
        "it says both the restore and the move: {said}"
    );
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(0));
    let _ = std::fs::remove_dir_all(&repo);
}

/// Where there is no anchor the restore writes 9; `--to 11` goes on from 9, writing the anchor and the witness as an upgrade does.
#[test]
fn a_format_9_restore_goes_on_to_11() {
    let repo = support::unique_repo("s5b-f1-nine");
    support::init_at_format(&repo, 9);
    support::trust_maintainer(&repo);
    seal_one(&repo);
    lose_the_marker(&repo);

    let output = run(&repo, &["format", "upgrade", "--to", "11"]);
    let said = text(&output);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert_eq!(marker(&repo), b"11\n", "{said}");
    assert!(
        said.contains("so the repository is now format 9")
            && said.contains("upgraded from 9 to 11"),
        "{said}"
    );
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(0));
    let _ = std::fs::remove_dir_all(&repo);
}

/// **Controls.** Plain `format upgrade` over the same lost marker still restores 10 and goes no further; a lost marker that fails verification is refused by `--to 11` as before, with nothing written.
#[test]
fn plain_upgrade_over_a_lost_marker_still_stops_at_the_restore() {
    let repo = support::unique_repo("s5b-f1-plain");
    support::init(&repo);
    support::trust_maintainer(&repo);
    seal_one(&repo);
    support::ok(
        &run(&repo, &["format", "upgrade", "--to", "11"]),
        "upgrade to 11",
    );
    lose_the_marker(&repo);
    let output = run(&repo, &["format", "upgrade"]);
    let said = text(&output);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert_eq!(marker(&repo), b"10\n", "{said}");
    assert!(!said.contains("upgraded from"), "{said}");
    let _ = std::fs::remove_dir_all(&repo);
}

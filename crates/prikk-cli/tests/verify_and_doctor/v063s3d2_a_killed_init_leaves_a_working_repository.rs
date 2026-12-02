//! 0.63.0 Series 3 D2, through the compiled binary: **the current-branch pointer is written whole, and an empty one a killed `init` left is completed.**
//!
//! A kill between `init` creating `.prikk/current-branch` and writing `heads/main\n` left it EMPTY; `verify` and `doctor` passed, `commit` refused (*malformed (no trailing
//! newline)*), and a rerun of `init` said it had finished and left it empty. The real-kill sweep holds the first half (the file is absent or whole right after a kill); these
//! tests hold the rerun and the ways out.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;
use std::process::Output;

use super::v063s2a5_the_trust_anchor::text;
use crate::support;

fn pointer(repo: &Path) -> PathBuf {
    repo.join(".prikk/current-branch")
}

use std::path::PathBuf;

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

/// `commit` on the pointer's own default (no `--ref`), with the fixed test author key.
fn commit_on_the_default(repo: &Path, message: &str) -> Output {
    std::fs::write(repo.join("d2.txt"), message).unwrap();
    support::prikk(repo)
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        )
        .args(["commit", "--from-worktree", "-m", message])
        .output()
        .unwrap()
}

/// **A rerun of `init` completes an EMPTY pointer** over what a killed `init` (0.62.0 and earlier) left, and `commit` then works.
#[test]
fn a_rerun_of_init_completes_an_empty_pointer() {
    let repo = support::unique_repo("s3d2-complete");
    support::init(&repo);
    std::fs::write(pointer(&repo), b"").unwrap();
    let refused = commit_on_the_default(&repo, "before");
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(
        text(&refused).contains("no trailing newline"),
        "{}",
        text(&refused)
    );

    support::ok(&run(&repo, &["init"]), "the rerun");
    assert_eq!(std::fs::read(pointer(&repo)).unwrap(), b"heads/main\n");
    let committed = commit_on_the_default(&repo, "after");
    assert_eq!(committed.status.code(), Some(0), "{}", text(&committed));
    let _ = std::fs::remove_dir_all(repo);
}

/// **A pointer that holds anything is never touched by a rerun of `init`**: a branch someone switched to, a hand-written `x`, a pointer with no newline.
#[test]
fn a_rerun_of_init_never_moves_a_pointer_that_holds_anything() {
    for held in [&b"heads/other\n"[..], b"x", b"heads/main", b"\n"] {
        let repo = support::unique_repo("s3d2-untouched");
        support::init(&repo);
        std::fs::write(pointer(&repo), held).unwrap();
        support::ok(&run(&repo, &["init"]), "the rerun");
        assert_eq!(std::fs::read(pointer(&repo)).unwrap(), held, "{held:?}");
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// **An empty pointer in a repository that holds more than `init` makes is not completed by `init`**: it is `doctor`'s warning, and the warning's way out is the switch
/// (the next test). A published branch is the "more".
#[test]
fn a_rerun_of_init_leaves_an_empty_pointer_in_a_populated_repository() {
    let repo = support::unique_repo("s3d2-populated-untouched");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    std::fs::write(pointer(&repo), b"").unwrap();
    support::ok(&run(&repo, &["init"]), "the rerun");
    assert_eq!(
        std::fs::read(pointer(&repo)).unwrap(),
        b"",
        "left as it was"
    );
    let _ = std::fs::remove_dir_all(repo);
}

/// **In a populated repository the warning's way out works** (measured, D2.3): for an empty pointer and for `x` with no newline, `branch switch heads/main` succeeds, rewrites the
/// pointer, and `commit` works after it.
#[test]
fn the_warnings_switch_clears_an_empty_or_malformed_pointer_in_a_populated_repository() {
    for held in [&b""[..], b"x"] {
        let repo = support::unique_repo("s3d2-switch");
        support::init(&repo);
        support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
        std::fs::write(pointer(&repo), held).unwrap();
        let doctor = run(&repo, &["doctor"]);
        assert!(
            text(&doctor).contains("PRIKK-DOCTOR-CURRENT-BRANCH"),
            "{held:?}: {}",
            text(&doctor)
        );
        let switched = run(&repo, &["branch", "switch", "heads/main"]);
        assert_eq!(
            switched.status.code(),
            Some(0),
            "{held:?}: {}",
            text(&switched)
        );
        assert_eq!(std::fs::read(pointer(&repo)).unwrap(), b"heads/main\n");
        let committed = commit_on_the_default(&repo, "after the switch");
        assert_eq!(
            committed.status.code(),
            Some(0),
            "{held:?}: {}",
            text(&committed)
        );
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// **A killed `init`'s temporary does not make the repository "populated"**: a `current-branch.tmp.*` holding a prefix of the pointer, beside an absent marker, is a killed `init`'s
/// (the rerun finishes it); one holding anything else is not, and the lost-marker refusal stands.
#[test]
fn a_current_branch_temporary_is_a_killed_inits_only_while_it_holds_a_prefix_of_the_pointer() {
    let repo = support::unique_repo("s3d2-temp");
    support::init(&repo);
    // A killed `init` has not recorded the worktree yet (the CLI does that after the library's `init`).
    let _ = std::fs::remove_file(repo.join(".prikk/worktree.baseline"));
    std::fs::remove_file(repo.join(".prikk/FORMAT")).unwrap();
    std::fs::remove_file(pointer(&repo)).unwrap();
    std::fs::write(repo.join(".prikk/current-branch.tmp.1.2.3"), b"heads/").unwrap();
    support::ok(&run(&repo, &["init"]), "a prefix is a killed init's");
    assert_eq!(std::fs::read(pointer(&repo)).unwrap(), b"heads/main\n");

    let other = support::unique_repo("s3d2-temp-foreign");
    support::init(&other);
    let _ = std::fs::remove_file(other.join(".prikk/worktree.baseline"));
    std::fs::remove_file(other.join(".prikk/FORMAT")).unwrap();
    std::fs::remove_file(pointer(&other)).unwrap();
    std::fs::write(other.join(".prikk/current-branch.tmp.1.2.3"), b"zzz").unwrap();
    let refused = run(&other, &["init"]);
    assert_ne!(refused.status.code(), Some(0), "{}", text(&refused));
    assert!(
        text(&refused).contains("format upgrade"),
        "the lost-marker refusal: {}",
        text(&refused)
    );
    let _ = std::fs::remove_dir_all(repo);
    let _ = std::fs::remove_dir_all(other);
}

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

// ---- D2.3 (the ruling, `0.63.0-series-3-ruling-the-unborn-default-way-out-v1.md`): the way out of an empty repository's broken pointer ----

/// How the repository was made: `init` (no key adopted) or `setup` (a key adopted, no commit).
#[derive(Clone, Copy, Debug)]
enum Made {
    ByInit,
    BySetup,
}

fn empty_repository(tag: &str, made: Made) -> PathBuf {
    let repo = support::unique_repo(tag);
    match made {
        Made::ByInit => support::init(&repo),
        Made::BySetup => support::ok(&run(&repo, &["setup", "."]), "setup"),
    }
    repo
}

/// A commit that works in the repository as it was made: `init`'s takes the fixed test author key, `setup`'s the key it adopted.
fn commit_after(repo: &Path, made: Made, message: &str) -> Output {
    match made {
        Made::ByInit => commit_on_the_default(repo, message),
        Made::BySetup => {
            std::fs::write(repo.join("d2.txt"), message).unwrap();
            run(repo, &["commit", "--from-worktree", "-m", message])
        }
    }
}

const HELD: [(&str, &[u8]); 3] = [
    ("empty", b""),
    ("x without a newline", b"x"),
    ("a branch that does not exist", b"heads/gone\n"),
];

/// **A: in an empty repository the warning names `branch switch heads/main` only, and that command works** -- for each pointer the sweep and the field leave
/// (empty, `x`, a missing branch), in a repository `init` made and one `setup` made. It says the previous pointer could not be resolved, and `commit` works after it.
/// The advice is **run as `doctor` and `verify` print it**, so a reverted sentence or a switch that refuses goes red here.
#[test]
fn in_an_empty_repository_the_advice_is_the_switch_and_it_works() {
    for made in [Made::ByInit, Made::BySetup] {
        for (what, held) in HELD {
            let repo = empty_repository("s3d23-advice", made);
            std::fs::write(pointer(&repo), held).unwrap();
            let doctor = text(&run(&repo, &["doctor"]));
            let verify = text(&run(&repo, &["verify"]));
            for (who, report) in [("doctor", &doctor), ("verify", &verify)] {
                assert!(
                    report.contains("prikk branch switch heads/main"),
                    "{made:?} {what}: {who} names the switch: {report}"
                );
                assert!(
                    !report.contains("branch create"),
                    "{made:?} {what}: {who} must not name `branch create`, which cannot make the unborn default: {report}"
                );
            }
            // The command the advice names, exactly.
            let switched = run(&repo, &["branch", "switch", "heads/main"]);
            let said = text(&switched);
            assert_eq!(switched.status.code(), Some(0), "{made:?} {what}: {said}");
            assert!(
                said.contains("could not be resolved") && said.contains("heads/main"),
                "{made:?} {what}: {said}"
            );
            assert!(
                !said.contains("run `prikk branch create"),
                "{made:?} {what}: {said}"
            );
            assert_eq!(std::fs::read(pointer(&repo)).unwrap(), b"heads/main\n");
            let committed = commit_after(&repo, made, "after the switch");
            assert_eq!(
                committed.status.code(),
                Some(0),
                "{made:?} {what}: {}",
                text(&committed)
            );
            let _ = std::fs::remove_dir_all(repo);
        }
    }
}

/// **B: a rerun of `init` completes an EMPTY pointer in a repository where a key is adopted**: no published ref, nothing queued, no switch marker. That is what
/// 0.60.0 to 0.62.0 left when a killed `setup` was run again (the rerun adopted the key and left the pointer empty). `setup` itself still refuses a repository with a key
/// adopted ("already holds a repository"); the verb that completes the pointer there is `init`, or A's switch.
#[test]
fn a_rerun_of_init_completes_an_empty_pointer_in_a_repository_with_a_key_adopted() {
    let repo = empty_repository("s3d23-b", Made::BySetup);
    std::fs::write(pointer(&repo), b"").unwrap();
    support::ok(&run(&repo, &["init"]), "the rerun");
    assert_eq!(std::fs::read(pointer(&repo)).unwrap(), b"heads/main\n");
    let committed = commit_after(&repo, Made::BySetup, "after the rerun");
    assert_eq!(committed.status.code(), Some(0), "{}", text(&committed));
    let _ = std::fs::remove_dir_all(repo);
}

/// **`setup`'s own rerun, where no key is adopted yet, completes an empty pointer** (D2.2): "setup finishes it" is true.
#[test]
fn a_rerun_of_setup_completes_an_empty_pointer_where_no_key_is_adopted() {
    let repo = empty_repository("s3d23-setup-rerun", Made::ByInit);
    std::fs::write(pointer(&repo), b"").unwrap();
    support::ok(&run(&repo, &["setup", "."]), "the rerun");
    assert_eq!(std::fs::read(pointer(&repo)).unwrap(), b"heads/main\n");
    let _ = std::fs::remove_dir_all(repo);
}

/// **B never touches a pointer that holds anything**, a key adopted or not: `x` and a missing branch are A's.
#[test]
fn a_rerun_leaves_a_pointer_that_holds_anything_in_a_repository_with_a_key_adopted() {
    for (what, held) in &HELD[1..] {
        let repo = empty_repository("s3d23-b-holds", Made::BySetup);
        std::fs::write(pointer(&repo), held).unwrap();
        let _ = run(&repo, &["init"]);
        assert_eq!(std::fs::read(pointer(&repo)).unwrap(), *held, "{what}");
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// **A pending switch marker is not overridden** by A or by B: the pointer stays as it was, the switch to the unborn default still refuses as it did, and the marker names
/// its own way out.
#[test]
fn a_pending_switch_marker_keeps_its_own_way_out() {
    for made in [Made::ByInit, Made::BySetup] {
        for (what, held) in HELD {
            let repo = empty_repository("s3d23-marker", made);
            std::fs::write(pointer(&repo), held).unwrap();
            let marker = repo.join(".prikk/worktree.marker");
            std::fs::write(
                &marker,
                b"PRIKK-WORKTREE-DIRTY\ntarget switch heads/other\n",
            )
            .unwrap();

            let switched = run(&repo, &["branch", "switch", "heads/main"]);
            assert_ne!(
                switched.status.code(),
                Some(0),
                "{made:?} {what}: {}",
                text(&switched)
            );
            assert_eq!(
                std::fs::read(pointer(&repo)).unwrap(),
                held,
                "{made:?} {what}: A leaves the pointer"
            );

            let _ = run(&repo, &["init"]);
            let _ = run(&repo, &["setup", "."]);
            assert_eq!(
                std::fs::read(pointer(&repo)).unwrap(),
                held,
                "{made:?} {what}: B leaves the pointer"
            );
            assert!(
                std::fs::read(&marker)
                    .unwrap()
                    .starts_with(b"PRIKK-WORKTREE-DIRTY"),
                "{made:?} {what}: the marker is untouched"
            );
            let _ = std::fs::remove_dir_all(repo);
        }
    }
}

/// **A populated repository behaves as it did**: the advice is the general sentence (it may name `branch create`), and nothing is queued-over -- with work queued for the
/// default, `switch` to it is not A's, so an unresolvable pointer is not written by it.
#[test]
fn a_populated_repository_keeps_the_general_advice() {
    let repo = support::unique_repo("s3d23-populated");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    std::fs::write(pointer(&repo), b"").unwrap();
    let doctor = text(&run(&repo, &["doctor"]));
    assert!(
        doctor.contains("branch switch heads/<name>") && doctor.contains("branch create"),
        "{doctor}"
    );
    let _ = std::fs::remove_dir_all(repo);
}

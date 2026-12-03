//! 0.63.0 Series 3d H2, through the compiled binary: **the self-switch of an unpublished branch, stopped while it wrote the pointer, is finished by running it
//! again.** It leaves an empty pointer, its marker, its worktree writes and the old record. The state is written here as bytes (the real kill is
//! `real_kill_sweep`'s).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::PathBuf;

use super::v063s2a5_the_trust_anchor::text;
use super::v063s3b_every_named_way_out_works::{
    Made, named_commands, pointer, repository, run, write_and_commit,
};

const MADE: Made = Made::ByInit;

/// `heads/topic` holds `a.txt`, `b.txt`; `heads/main` is unborn and current, and the record is for `heads/topic`. Then the state a self-switch to
/// `heads/main` leaves at its pointer write: `a.txt` gone, `b.txt` still there, an empty pointer, a marker naming `marked`.
fn stopped(marked: &str) -> PathBuf {
    let repo = repository("s3d-torn", MADE);
    for name in ["a.txt", "b.txt"] {
        let out = write_and_commit(&repo, MADE, name, &["--ref", "heads/topic"]);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    }
    let sealed = run(
        &repo,
        MADE,
        &["seal", "--allow-no-audit", "--ref", "heads/topic"],
    );
    assert_eq!(sealed.status.code(), Some(0), "{}", text(&sealed));
    std::fs::remove_file(repo.join("a.txt")).unwrap();
    std::fs::write(pointer(&repo), b"").unwrap();
    std::fs::write(
        repo.join(".prikk/worktree.marker"),
        format!("PRIKK-WORKTREE-DIRTY\ntarget switch {marked}\n"),
    )
    .unwrap();
    repo
}

#[test]
fn the_named_switch_finishes_it() {
    let repo = stopped("heads/main");
    let refused = text(&write_and_commit(&repo, MADE, "refused.txt", &[]));
    assert_eq!(
        named_commands(&refused),
        [["branch", "switch", "heads/main"]],
        "{refused}"
    );
    std::fs::remove_file(repo.join("refused.txt")).unwrap();
    let out = run(&repo, MADE, &["branch", "switch", "heads/main"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(said.contains("now names heads/main"), "{said}");
    assert!(said.contains("files deleted: 1"), "{said}");
    assert_eq!(std::fs::read(pointer(&repo)).unwrap(), b"heads/main\n");
    assert_eq!(
        std::fs::read(repo.join(".prikk/worktree.marker")).unwrap(),
        b""
    );
    assert!(!repo.join("b.txt").exists(), "{said}");
    let committed = write_and_commit(&repo, MADE, "after.txt", &[]);
    assert_eq!(committed.status.code(), Some(0), "{}", text(&committed));
    let _ = std::fs::remove_dir_all(repo);
}

/// The marker stands in for the pointer only for the branch it names.
#[test]
fn a_marker_naming_another_branch_is_not_acted_on() {
    let repo = stopped("heads/elsewhere");
    let out = run(&repo, MADE, &["branch", "switch", "heads/main"]);
    let said = text(&out);
    assert_ne!(out.status.code(), Some(0), "{said}");
    assert_eq!(std::fs::read(pointer(&repo)).unwrap(), b"", "{said}");
    assert!(repo.join("b.txt").exists(), "{said}");
    let _ = std::fs::remove_dir_all(repo);
}

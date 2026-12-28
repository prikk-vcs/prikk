//! 0.69.0 Series 5, D3: **a format-11 repository that lost its marker is restored as 11 where its chain holds the record that moves a retired key's point earlier.**
//!
//! A lost marker opens as format 9, where that record (tag 5) reads as damage: `format upgrade` and `--to 11` refused with *verification did not pass (publication-trust)*, and no
//! command cleared the state. The chain proves the format (only 11 holds the record), so the restore judges the repository as 11 and by the verdict for the move to 11 (findings of what
//! keys signed do not wait it: the state a move leaves holds them).
//!
//! * a state with the way on done (`verify` 0), the marker lost: `format upgrade` writes `11`, `verify` 0; the same with `--to 11`;
//! * the state a move leaves (findings of what keys signed present), the marker lost: restored as 11, `verify` as it was;
//! * **controls:** a chain with no tag 5 is restored as before (10, and refused while a finding is there); a damaged chain with tag 5 is refused, nothing written.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use super::s1d_a_move_is_not_blocked_by_the_finding_it_answers::{
    as_ops, blocks, marker, retired_behind_the_third_block, run, text,
};
use crate::support;

const K: &str = support::MAINTAINER_KEY_ID;

/// The measured state: K retired at the second of three blocks, `--to 11`, the point moved to the first block. Returns the repository and its blocks, newest first. `verify` is 1.
pub(crate) fn moved_earlier(tag: &str) -> (PathBuf, Vec<String>) {
    let (repo, log) = retired_behind_the_third_block(tag, "10");
    support::ok(
        &run(&repo, &["format", "upgrade", "--to", "11"]),
        "upgrade to 11",
    );
    let at = format!("heads/main={}", log[2]);
    support::ok(
        &run(
            &repo,
            &["trust", "maintainer", "retire", "--key-id", K, "--at", &at],
        ),
        "move the point earlier",
    );
    assert_eq!(marker(&repo), b"11\n");
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(1));
    (repo, log)
}

/// The way on, done: a branch from the new point, the stopped branch closed. `verify` exits 0.
pub(crate) fn the_way_on(repo: &Path, log: &[String]) {
    support::ok(
        &as_ops(repo, &["branch", "create", "heads/new", "--from", &log[2]]),
        "the way on, 1",
    );
    support::ok(
        &as_ops(repo, &["branch", "close", "heads/main"]),
        "the way on, 2",
    );
    let verify = run(repo, &["verify"]);
    assert_eq!(verify.status.code(), Some(0), "{}", text(&verify));
}

pub(crate) fn lose_the_marker(repo: &Path) {
    std::fs::remove_file(repo.join(".prikk/FORMAT")).unwrap();
}

#[test]
fn a_lost_marker_over_a_move_is_restored_as_11_and_verify_is_clean() {
    for args in [
        vec!["format", "upgrade"],
        vec!["format", "upgrade", "--to", "11"],
    ] {
        let (repo, log) = moved_earlier("s5-d3-clean");
        the_way_on(&repo, &log);
        let blocks_before = blocks(&repo);
        lose_the_marker(&repo);
        let restored = run(&repo, &args);
        assert_eq!(
            restored.status.code(),
            Some(0),
            "{args:?}: {}",
            text(&restored)
        );
        assert!(
            text(&restored).contains("so the repository is now format 11"),
            "{}",
            text(&restored)
        );
        assert_eq!(marker(&repo), b"11\n", "{args:?}");
        let verify = run(&repo, &["verify"]);
        assert_eq!(verify.status.code(), Some(0), "{args:?}: {}", text(&verify));
        assert_eq!(blocks(&repo), blocks_before, "the history is as it was");
        let _ = std::fs::remove_dir_all(&repo);
    }
}

#[test]
fn a_lost_marker_over_a_move_with_findings_still_there_is_restored_as_11() {
    for args in [
        vec!["format", "upgrade"],
        vec!["format", "upgrade", "--to", "11"],
    ] {
        let (repo, _) = moved_earlier("s5-d3-findings");
        let before = text(&run(&repo, &["verify"]));
        lose_the_marker(&repo);
        let restored = run(&repo, &args);
        assert_eq!(
            restored.status.code(),
            Some(0),
            "{args:?}: {}",
            text(&restored)
        );
        assert_eq!(marker(&repo), b"11\n", "{args:?}");
        // The finding is the one it was (the way on is the user's to walk), and the repository reads again.
        let after = run(&repo, &["verify"]);
        assert_eq!(after.status.code(), Some(1));
        assert!(
            text(&after).contains("moved earlier by transition"),
            "{}",
            text(&after)
        );
        assert!(before.contains("PRIKK-TRUST-SIGNED-AFTER-RETIREMENT"));
        assert!(text(&after).contains("PRIKK-TRUST-SIGNED-AFTER-RETIREMENT"));
        let _ = std::fs::remove_dir_all(&repo);
    }
}

/// **Controls.** Without the record the restore is what it was: a format-10 chain with a finding is refused (the plain verdict), and a damaged chain that holds the record is
/// refused with nothing written.
#[test]
fn what_is_not_a_move_is_restored_or_refused_as_before() {
    // No tag 5 (K retired, the point not moved): the finding blocks the restore, as the 1d control holds.
    let (repo, _) = retired_behind_the_third_block("s5-d3-control-no-move", "10");
    lose_the_marker(&repo);
    let refused = run(&repo, &["format", "upgrade"]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(!repo.join(".prikk/FORMAT").exists());
    let _ = std::fs::remove_dir_all(&repo);

    // Tag 5, the chain cut: refused, the marker still lost.
    let (repo, _) = moved_earlier("s5-d3-control-cut");
    lose_the_marker(&repo);
    let chain = repo.join(".prikk/trust/transitions.container");
    let bytes = std::fs::read(&chain).unwrap();
    std::fs::write(&chain, &bytes[..bytes.len() - 20]).unwrap();
    let refused = run(&repo, &["format", "upgrade"]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(
        !repo.join(".prikk/FORMAT").exists(),
        "no marker was written"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// Fix 1 of the 0.69.0 preparation review: the sentence `verify` and `doctor` give over a lost marker said `format upgrade` writes *9, or 10 where the chain's anchor is there*, and over a
/// move it writes 11. It names all three, and the command it names then writes the third.
#[test]
fn the_lost_marker_sentence_names_11_and_the_upgrade_it_names_writes_it() {
    let (repo, _) = moved_earlier("s5-d3-sentence");
    lose_the_marker(&repo);
    for command in [vec!["verify"], vec!["doctor"]] {
        let refused = run(&repo, &command);
        let said = text(&refused);
        assert_eq!(refused.status.code(), Some(1), "{command:?}: {said}");
        assert!(
            said.contains(
                "writes format 9, format 10 where the chain's anchor (`.prikk/anchor/trust.container`) is there, format 11 where the chain holds a record that moves a retired key's point earlier, or format 12 where it holds a retirement of an AUTHOR key"
            ),
            "{command:?}: {said}"
        );
        assert!(
            !said.contains("writes format 9, or 10"),
            "{command:?}: {said}"
        );
    }
    let restored = run(&repo, &["format", "upgrade"]);
    assert_eq!(restored.status.code(), Some(0), "{}", text(&restored));
    assert_eq!(
        marker(&repo),
        b"11\n",
        "the upgrade the sentence names writes 11"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

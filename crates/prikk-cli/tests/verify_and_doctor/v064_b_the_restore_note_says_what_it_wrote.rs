//! 0.64.0 B (the external architect's reply to 069 §3.1), through the compiled binary: **the lost-marker restore's note says whether it wrote the chain's anchor, and by how many
//! records.** Before, one sentence served both: *"and, only where the anchor was more than one record behind the chain, the anchor"*.
//!
//! **Red control** (`.git-exclude/logs/0.64.0-series-1/b-red.log`): the note saying it wrote no anchor whatever the restore wrote.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::v063s2a5_the_trust_anchor::{add, anchor, boundaries, run, text};
use crate::support;

const NOTHING_ELSE: &str = "note: it wrote the marker and, through the verification it ran, the replay-verified cache (.prikk/cache/replay-verified-blocks.v1), and nothing else. prikk 0.62.0 and earlier refuse a format-10 repository at open, and there is no downgrade";

/// A chain of three records, the anchor cut to its first `keep` records, the marker lost, then the restore.
fn restored_with_an_anchor_of(keep: usize) -> String {
    let repo = support::unique_repo("v064-b");
    support::init(&repo);
    for (n, id) in ["one", "two", "three"].into_iter().enumerate() {
        support::ok(&add(&repo, id, 0x21 + u8::try_from(n).unwrap()), "add");
    }
    let held = std::fs::read(anchor(&repo)).unwrap();
    let ends = boundaries(&held);
    assert_eq!(ends.len(), 4, "three records, and the end");
    let cut = ends[keep];
    std::fs::write(anchor(&repo), &held[..cut]).unwrap();
    std::fs::remove_file(repo.join(".prikk/FORMAT")).unwrap();
    let restored = run(&repo, &["format", "upgrade"]);
    assert_eq!(restored.status.code(), Some(0), "{}", text(&restored));
    let after = std::fs::read(anchor(&repo)).unwrap();
    if keep + 1 >= 3 {
        assert_eq!(after, held[..cut], "the anchor is as it was");
    } else {
        assert_eq!(after, held, "the anchor is level again");
    }
    let _ = std::fs::remove_dir_all(repo);
    text(&restored)
}

#[test]
fn a_levelled_anchor_is_named_with_its_record_counts() {
    for (keep, from) in [(0, "0 records"), (1, "1 record")] {
        let said = restored_with_an_anchor_of(keep);
        assert!(
            said.contains(&format!(
                "note: it wrote the marker, through the verification it ran the replay-verified cache (.prikk/cache/replay-verified-blocks.v1), and the chain's anchor, which it brought from {from} to 3; nothing else. prikk 0.62.0 and earlier"
            )),
            "keep {keep}: {said}"
        );
    }
}

/// One record behind is a state format 10 accepts and is left; a whole anchor needs nothing.
#[test]
fn an_anchor_the_restore_did_not_write_is_not_named() {
    for keep in [2, 3] {
        let said = restored_with_an_anchor_of(keep);
        assert!(said.contains(NOTHING_ELSE), "keep {keep}: {said}");
        let note = said.lines().find(|line| line.starts_with("note:")).unwrap();
        assert!(!note.contains("anchor"), "keep {keep}: {note}");
    }
}

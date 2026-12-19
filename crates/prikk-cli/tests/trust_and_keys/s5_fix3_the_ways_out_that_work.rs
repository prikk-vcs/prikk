//! 0.69.0 fix 3 (the external architect's reply 090, §2.4 and §2.2/§5.x of its review): **a sentence that names a way out names one that works**, walked to its end.
//!
//! * the way on after a retirement's point says where the point block can be read: in the finding, and in `trust maintainer list --format json`'s `chain[].point[].tip_block`
//!   (the text listing does not print it); the block it names is the one the branch is created from, and `verify` is 0 after the way on;
//! * a `move-earlier` record under a 9 or 10 marker is read as damage: the sentence names the marker as the damaged part, and the way it names (move `FORMAT` aside, `format upgrade`)
//!   restores 11, `verify` as it was, and the stopped block still does not count.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::s1d_a_move_is_not_blocked_by_the_finding_it_answers::{blocks, marker, run, text};
use super::s5_d3_a_lost_marker_over_a_move_is_restored_as_11::{moved_earlier, the_way_on};
use crate::support::json::parse;

#[test]
fn the_point_block_the_way_on_names_is_where_it_says_and_the_way_on_works() {
    let (repo, log) = moved_earlier("s5-fix3-point");
    let verify = text(&run(&repo, &["verify"]));
    assert!(
        verify.contains(&format!("heads/main={}", log[2])),
        "the finding names the point: {verify}"
    );
    assert!(
        verify.contains("`prikk trust maintainer list --format json` holds the point, as `tip_block` under `point`"),
        "{verify}"
    );
    assert!(
        !verify.contains("`prikk trust maintainer list` shows it"),
        "the text listing does not print the point: {verify}"
    );
    // The listing the sentence names holds it where it says.
    let text_list = text(&run(&repo, &["trust", "maintainer", "list"]));
    assert!(
        !text_list.contains(&log[2]),
        "the text listing prints no point block: {text_list}"
    );
    let list = run(&repo, &["trust", "maintainer", "list", "--format", "json"]);
    let doc = parse(&String::from_utf8_lossy(&list.stdout));
    let last = doc
        .get("chain")
        .as_array()
        .iter()
        .rev()
        .find(|record| matches!(record.get("action").as_str(), "retire" | "move-earlier"))
        .expect("a retire or move-earlier entry")
        .clone();
    assert_eq!(last.get("action").as_str(), "move-earlier");
    assert_eq!(
        last.get("point").as_array()[0].get("tip_block").as_str(),
        log[2]
    );
    // And the way on from that block works to `verify` 0.
    the_way_on(&repo, &log);
    let _ = std::fs::remove_dir_all(&repo);
}

/// **Item 6.** A format-11 repository whose marker reads 10 holds a record (tag 5) that a format-10 chain may not: the chain reads as damaged. The sentence names the marker as the damaged part, and the way
/// it names is walked: `.prikk/FORMAT` moved aside (not deleted), `prikk format upgrade`: the marker reads `11` again, `verify` gives what it gave before the flip, and the stopped block still does not count.
#[test]
fn a_marker_changed_to_10_over_a_move_is_restored_by_the_way_the_sentence_names() {
    for way_on_done in [false, true] {
        let (repo, log) = moved_earlier("s5-fix3-marker");
        if way_on_done {
            the_way_on(&repo, &log);
        }
        let before = run(&repo, &["verify"]);
        let before_text = text(&before);
        let blocks_before = blocks(&repo);
        std::fs::write(repo.join(".prikk/FORMAT"), b"10\n").unwrap();
        assert_eq!(marker(&repo), b"10\n");
        // The damage, and the sentence that carries it.
        let damaged = run(&repo, &["verify"]);
        let said = text(&damaged);
        assert_eq!(damaged.status.code(), Some(1), "{said}");
        assert!(
            said.contains("it moves")
                && said.contains("which only a format-11 repository's chain may hold"),
            "{said}"
        );
        assert!(
            said.contains("move `.prikk/FORMAT` aside, do not delete it, and run `prikk format upgrade`, which verifies the repository and restores 11"),
            "{said}"
        );
        assert!(
            said.find("move `.prikk/FORMAT` aside") < said.find("sound-copy sequence"),
            "the way that works comes before the sound-copy sequence: {said}"
        );
        // Follow it.
        std::fs::rename(repo.join(".prikk/FORMAT"), repo.join(".prikk/FORMAT.aside")).unwrap();
        let upgraded = run(&repo, &["format", "upgrade"]);
        assert_eq!(upgraded.status.code(), Some(0), "{}", text(&upgraded));
        assert_eq!(marker(&repo), b"11\n");
        let after = run(&repo, &["verify"]);
        assert_eq!(
            after.status.code(),
            before.status.code(),
            "{}",
            text(&after)
        );
        assert_eq!(
            text(&after),
            before_text,
            "verify gives what it gave before the flip"
        );
        assert_eq!(blocks(&repo), blocks_before, "the history is as it was");
        if !way_on_done {
            // The stopped block still does not count: the finding is there, and the branch is still stopped.
            assert!(
                text(&after).contains("PRIKK-TRUST-SIGNED-AFTER-RETIREMENT"),
                "{}",
                text(&after)
            );
        }
        let _ = std::fs::remove_dir_all(&repo);
    }
}

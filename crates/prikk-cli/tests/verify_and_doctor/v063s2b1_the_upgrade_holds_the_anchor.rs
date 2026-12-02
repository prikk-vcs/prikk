//! 0.63.0 Series 2b B1 (review of Series 2, F1), through the compiled binary: **`format upgrade` holds an anchor already there to the chain before it writes anything.**
//!
//! The upgrade writes the anchor whole from the witness. Without this, a format-10 repository whose `trust/` was cut back (the anchor catches it: `CHAIN-BROKEN`) and whose marker
//! was then lost could be "upgraded" by the marker's own sentence: restored as 9, then 9 -> 10 replacing the anchor from the cut witness, and the retired key adopted again.
//!
//! **The rule is a prefix, not the one-ahead rule:** every whole record the anchor holds names the chain's record at that place with that tip; the chain may be any number of
//! records ahead (a format-9 writer after a killed upgrade appends without the anchor). A record the chain lacks or has another of, or one that does not read, is refused, and
//! nothing is written (the marker included). A torn tail holds no whole record and is no loss.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;

use super::v063s2a5_the_trust_anchor::{
    add, adopted_now, anchor, boundaries, chain, run, text, the_repository, witness,
};
use crate::support;

/// Every file under `.prikk` but locks and the replay-verified cache (which the verification an upgrade runs may write), by path.
pub(super) fn stored(repo: &Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    support::store_bytes(repo)
        .into_iter()
        .filter(|(path, _)| !path.to_string_lossy().contains("/cache/"))
        .collect()
}

/// The anchor a killed upgrade of `repo` (format 9) would have left: the upgrade run on a copy of the repository, whose anchor file is returned. (Two repositories built the same way
/// do not hold the same chain, so the file must come from the repository's own copy.)
pub(super) fn the_anchor_an_upgrade_of_this_repository_writes(repo: &Path) -> Vec<u8> {
    let copy = repo.with_file_name(format!(
        "{}-upgraded",
        repo.file_name().unwrap().to_string_lossy()
    ));
    let _ = std::fs::remove_dir_all(&copy);
    std::fs::create_dir_all(&copy).unwrap();
    let status = std::process::Command::new("cp")
        .arg("-a")
        .arg(repo.join(".prikk"))
        .arg(copy.join(".prikk"))
        .status()
        .unwrap();
    assert!(status.success());
    support::ok(&run(&copy, &["format", "upgrade"]), "upgrade the copy");
    let bytes = std::fs::read(anchor(&copy)).unwrap();
    let _ = std::fs::remove_dir_all(copy);
    bytes
}

/// Cut `trust/` back by one record, chain and witness consistently (the P4 loss).
fn cut_trust_back_by_one_record(repo: &Path) {
    for path in [chain(repo), witness(repo)] {
        let bytes = std::fs::read(&path).unwrap();
        let cuts = boundaries(&bytes);
        std::fs::write(&path, &bytes[..cuts[cuts.len() - 2]]).unwrap();
    }
}

pub(super) fn assert_refused_naming_the_anchor(output: &std::process::Output, what: &str) {
    assert_eq!(output.status.code(), Some(1), "{what}: {}", text(output));
    let said = text(output);
    assert!(
        said.contains("the trust chain is damaged"),
        "{what}: {said}"
    );
    assert!(said.contains("anchor"), "{what}: {said}");
    assert!(said.contains("sound-copy sequence"), "{what}: {said}");
}

/// **The review's P4, exactly.** `first` in the root epoch, `second` added, `first` retired; `trust/` cut back one record, consistently; the marker emptied; then `format upgrade`:
/// **refused, nothing written, and `first` stays retired** (the anchor still says what the chain lost, and `verify` still says so once the marker is back).
#[test]
fn the_p4_sequence_is_refused_and_the_loss_stays_visible() {
    let repo = the_repository("b1-p4", 10);
    assert_eq!(
        adopted_now(&repo)
            .as_deref()
            .map(|ids| ids.contains("first")),
        Some(false)
    );
    cut_trust_back_by_one_record(&repo);
    let verify = run(&repo, &["verify"]);
    assert_eq!(verify.status.code(), Some(1), "{}", text(&verify));
    assert!(
        text(&verify).contains("PRIKK-TRUST-CHAIN-BROKEN"),
        "{}",
        text(&verify)
    );
    // The marker lost: prikk's own way out names `format upgrade`.
    std::fs::write(repo.join(".prikk/FORMAT"), b"").unwrap();
    let refusal = run(&repo, &["verify"]);
    assert!(
        text(&refusal).contains("prikk format upgrade"),
        "{}",
        text(&refusal)
    );
    let before = stored(&repo);
    for attempt in 1..=2 {
        let upgrade = run(&repo, &["format", "upgrade"]);
        assert_refused_naming_the_anchor(&upgrade, &format!("attempt {attempt}"));
        assert_eq!(
            std::fs::read(repo.join(".prikk/FORMAT")).unwrap(),
            b"",
            "the marker is as it was"
        );
        assert!(
            stored(&repo) == before,
            "attempt {attempt}: nothing was written"
        );
    }
    // The loss is still visible: with the marker put back by hand, the anchor still catches it, and the retired key is not adopted.
    std::fs::write(repo.join(".prikk/FORMAT"), b"10\n").unwrap();
    let verify = run(&repo, &["verify"]);
    assert_eq!(verify.status.code(), Some(1), "{}", text(&verify));
    assert!(
        text(&verify).contains("PRIKK-TRUST-CHAIN-BROKEN"),
        "{}",
        text(&verify)
    );
    assert!(
        adopted_now(&repo).is_none(),
        "every trust reader still fails closed"
    );
    let _ = std::fs::remove_dir_all(repo);
}

/// **The 9 -> 10 path with no marker loss:** a format-9 repository holding an anchor longer than its chain (a copy of an anchor from a longer chain) is refused, nothing written.
#[test]
fn a_format_9_repository_holding_an_anchor_longer_than_its_chain_is_refused() {
    let repo = the_repository("b1-nine-longer", 9);
    // The anchor a killed upgrade would have written, then `trust/` is cut back, consistently: the anchor is longer than the chain.
    let whole_anchor = the_anchor_an_upgrade_of_this_repository_writes(&repo);
    std::fs::create_dir_all(repo.join(".prikk/anchor")).unwrap();
    std::fs::write(anchor(&repo), &whole_anchor).unwrap();
    cut_trust_back_by_one_record(&repo);
    assert_eq!(
        run(&repo, &["verify"]).status.code(),
        Some(0),
        "at format 9 the anchor is not read"
    );
    let before = stored(&repo);
    let upgrade = run(&repo, &["format", "upgrade"]);
    assert_refused_naming_the_anchor(&upgrade, "9 -> 10");
    assert_eq!(std::fs::read(repo.join(".prikk/FORMAT")).unwrap(), b"9\n");
    assert!(stored(&repo) == before, "nothing was written");
    // A record of the anchor that is another than the chain's: refused too.
    let repo = the_repository("b1-nine-other", 9);
    let mut bytes = the_anchor_an_upgrade_of_this_repository_writes(&repo);
    let last = bytes.len() - 1;
    bytes[last] ^= 0x01;
    std::fs::create_dir_all(repo.join(".prikk/anchor")).unwrap();
    std::fs::write(anchor(&repo), &bytes).unwrap();
    let upgrade = run(&repo, &["format", "upgrade"]);
    assert_eq!(upgrade.status.code(), Some(1), "{}", text(&upgrade));
    assert!(text(&upgrade).contains("anchor"), "{}", text(&upgrade));
    assert_eq!(std::fs::read(repo.join(".prikk/FORMAT")).unwrap(), b"9\n");
}

/// **No false refusal.** A killed upgrade (the anchor written, the marker still 9), then **format-9 writers** append to the chain (two `trust maintainer add`), then `format upgrade`:
/// 10, `verify` 0, and the anchor holds every record of the chain. A torn tail on the old anchor is no loss either.
#[test]
fn a_killed_upgrade_then_format_9_writers_then_the_upgrade_is_not_refused() {
    for torn_tail in [false, true] {
        let repo = the_repository("b1-killed", 9);
        // The state a killed upgrade leaves: the anchor there, the marker 9.
        std::fs::create_dir_all(repo.join(".prikk/anchor")).unwrap();
        let mut bytes = the_anchor_an_upgrade_of_this_repository_writes(&repo);
        if torn_tail {
            let head = bytes[..20].to_vec();
            bytes.extend_from_slice(&head);
        }
        std::fs::write(anchor(&repo), &bytes).unwrap();
        assert_eq!(std::fs::read(repo.join(".prikk/FORMAT")).unwrap(), b"9\n");
        // Format-9 writers append without the anchor.
        support::ok(&add(&repo, "after-one", 0x61), "add one");
        support::ok(&add(&repo, "after-two", 0x62), "add two");
        assert_eq!(
            boundaries(&std::fs::read(chain(&repo)).unwrap()).len(),
            5,
            "four records"
        );
        let upgrade = run(&repo, &["format", "upgrade"]);
        assert_eq!(
            upgrade.status.code(),
            Some(0),
            "torn {torn_tail}: {}",
            text(&upgrade)
        );
        assert!(
            text(&upgrade).contains("upgraded from 9 to 10"),
            "{}",
            text(&upgrade)
        );
        assert_eq!(std::fs::read(repo.join(".prikk/FORMAT")).unwrap(), b"10\n");
        let verify = run(&repo, &["verify"]);
        assert_eq!(
            verify.status.code(),
            Some(0),
            "torn {torn_tail}: {}",
            text(&verify)
        );
        let whole = std::fs::read(anchor(&repo)).unwrap();
        assert_eq!(
            boundaries(&whole).len(),
            5,
            "an anchor record per chain record, no tail"
        );
        assert_eq!(whole.len(), std::fs::read(witness(&repo)).unwrap().len());
    }
}

/// **The same rule on the lost-marker path, for a repository that is sound:** the marker is restored (as 9), and the run again upgrades; neither refuses.
#[test]
fn a_sound_format_10_repository_with_a_lost_marker_is_restored_and_upgraded() {
    let repo = the_repository("b1-sound-lost", 10);
    std::fs::write(repo.join(".prikk/FORMAT"), b"").unwrap();
    let restored = run(&repo, &["format", "upgrade"]);
    assert_eq!(restored.status.code(), Some(0), "{}", text(&restored));
    assert_eq!(std::fs::read(repo.join(".prikk/FORMAT")).unwrap(), b"9\n");
    let upgraded = run(&repo, &["format", "upgrade"]);
    assert_eq!(upgraded.status.code(), Some(0), "{}", text(&upgraded));
    assert_eq!(std::fs::read(repo.join(".prikk/FORMAT")).unwrap(), b"10\n");
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(0));
}

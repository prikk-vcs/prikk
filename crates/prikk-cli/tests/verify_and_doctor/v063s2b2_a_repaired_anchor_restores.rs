//! 0.63.0 Series 2b B2 (review of Series 2, F2), through the compiled binary: **a repaired anchor tail can be restored**, and what else a file of the chain's family must be on.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::v063s2a5_the_trust_anchor::{anchor, run, text, the_repository, witness};

/// **A torn anchor tail, `--repair-tails`, `--recovery-restore <run>`: the bytes are as before the repair, and `verify` reports the torn tail again.** (The restore was refused:
/// *"a restore does not write anchor/trust.container: it is not on the repair list"*, though the witness, the same steps, restored.)
#[test]
fn a_repaired_anchor_tail_is_restored_by_recovery_restore() {
    let repo = the_repository("b2-restore", 10);
    let whole = std::fs::read(anchor(&repo)).unwrap();
    let mut torn = whole.clone();
    torn.extend_from_slice(&whole[..14]);
    std::fs::write(anchor(&repo), &torn).unwrap();
    let repaired = run(&repo, &["doctor", "--repair-tails"]);
    assert_eq!(repaired.status.code(), Some(0), "{}", text(&repaired));
    assert_eq!(
        std::fs::read(anchor(&repo)).unwrap(),
        whole,
        "cut to the whole records"
    );
    let said = text(&repaired);
    let start = said
        .find("recovery/log, run ")
        .unwrap_or_else(|| panic!("the repair names its run\n{said}"))
        + "recovery/log, run ".len();
    let id: String = said[start..].chars().take(16).collect();
    let restored = run(&repo, &["doctor", "--recovery-restore", &id]);
    assert_eq!(restored.status.code(), Some(0), "{}", text(&restored));
    assert_eq!(
        std::fs::read(anchor(&repo)).unwrap(),
        torn,
        "the bytes are as before the repair"
    );
    let verify = run(&repo, &["verify"]);
    assert!(
        text(&verify).contains("trailing partial trust anchor bytes: 14"),
        "{}",
        text(&verify)
    );
    // The witness, the control: the same steps restore too.
    let mut torn_witness = std::fs::read(witness(&repo)).unwrap();
    let whole_witness = torn_witness.clone();
    torn_witness.extend_from_slice(&whole_witness[..14]);
    std::fs::write(witness(&repo), &torn_witness).unwrap();
    std::fs::write(anchor(&repo), &whole).unwrap();
    let repaired = run(&repo, &["doctor", "--repair-tails"]);
    assert_eq!(repaired.status.code(), Some(0), "{}", text(&repaired));
    let said = text(&repaired);
    let start = said.find("recovery/log, run ").unwrap() + "recovery/log, run ".len();
    let id: String = said[start..].chars().take(16).collect();
    let restored = run(&repo, &["doctor", "--recovery-restore", &id]);
    assert_eq!(restored.status.code(), Some(0), "{}", text(&restored));
    assert_eq!(std::fs::read(witness(&repo)).unwrap(), torn_witness);
    let _ = std::fs::remove_dir_all(repo);
}

/// **A clean format-10 repository's `verify` prints nothing about the anchor** (nor the chain's witness): the chain's family of rows speaks only for a torn tail or damage, so a
/// clean format-10 `verify` text is a clean format-9 one's. (Series 2's first cut printed `trailing partial trust anchor bytes: 0`: the anchor was missing from the
/// CLI's quiet-while-whole list.)
#[test]
fn a_clean_verify_says_nothing_about_the_anchor_and_a_torn_one_does() {
    let repo = the_repository("b2-quiet", 10);
    let clean = run(&repo, &["verify"]);
    assert_eq!(clean.status.code(), Some(0), "{}", text(&clean));
    for noun in ["trust anchor", "trust witness", "trust chain"] {
        assert!(!text(&clean).contains(noun), "{noun}: {}", text(&clean));
    }
    let mut bytes = std::fs::read(anchor(&repo)).unwrap();
    bytes.extend_from_slice(&[1, 2, 3]);
    std::fs::write(anchor(&repo), &bytes).unwrap();
    let torn = run(&repo, &["verify"]);
    assert!(
        text(&torn).contains("trailing partial trust anchor bytes: 3"),
        "{}",
        text(&torn)
    );
    let _ = std::fs::remove_dir_all(repo);
}

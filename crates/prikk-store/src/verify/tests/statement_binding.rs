//! 0.61.0 Series 4 part 2: **`verify` checks a signed record's signature, the block id included, and never re-checks that the block is still held** (RFC 172 §7 item 4).
//!
//! A statement binds a trust change to a block a local ref held **when it was applied**. If that block later stops being in any ref's history (a ref moved back; the
//! nearest thing the store has to the block being uncommitted), the record stays what it was: `verify` must not turn a past binding into a finding no command clears.
//!
//! **Red control** (`.git-exclude/logs/0.61.0-series-4/red-control-part2-verify-rechecks-the-block.log`): the derivation requiring the block to be held now.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use prikk_error::Result;

use super::retirement::{adopt, block, publish};
use super::unique_temp_dir;
use crate::maintainer_signing::MaintainerSigner;
use crate::{
    Ed25519MaintainerSigner, FileObjectStore, RepositoryLayout, StatementFile, TransitionAction,
    apply_statement, verify_repository,
};

#[test]
fn verify_stays_clean_after_the_bound_block_is_no_longer_held() -> Result<()> {
    let root = unique_temp_dir("statement-binding");
    let layout = RepositoryLayout::init(root.clone())?;
    let k = Ed25519MaintainerSigner::from_seed("k", &[0x71; 32])?;
    adopt(&layout, &k)?;
    let mut store = FileObjectStore::new(layout.clone());
    let b1 = block(&mut store, &k, None, "a.txt", 1)?;
    let b2 = block(&mut store, &k, Some(b1), "b.txt", 2)?;
    let s1 = publish(&layout, &k, None, b1, 1)?;
    let s2 = publish(&layout, &k, Some(s1), b2, 2)?;
    // K signs a statement adding a key, bound to b2 (the ref's tip block) and to the trust tip.
    let tip = crate::trust_chain::derive::derive_trust_set(&layout)?.trust_tip;
    let file = StatementFile::sign(
        TransitionAction::Add {
            key_id: "newcomer".to_string(),
            public_key: Ed25519MaintainerSigner::from_seed("n", &[0x72; 32])?.public_key_bytes(),
        },
        "k",
        &[0x71; 32],
        tip,
        b2,
    )?;
    let applied = apply_statement(&layout, &file.encode()?)?;
    assert!(applied.applied);
    let before = verify_repository(&layout)?;
    assert!(
        before.publication_trust_issues.is_empty(),
        "{:?}",
        before.publication_trust_issues
    );
    // The ref moves back to b1: b2 is in no ref's history any more.
    publish(&layout, &k, Some(s2), b1, 3)?;
    let after = verify_repository(&layout)?;
    assert!(
        after.publication_trust_issues.is_empty(),
        "a record bound to a block that is no longer held is still sound: {:?}",
        after.publication_trust_issues
    );
    assert!(!after.has_stage_failure(), "{after:?}");
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

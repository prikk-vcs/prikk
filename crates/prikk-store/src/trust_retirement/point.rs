//! **The point a `retire` or a `rotate` counts from** (RFC 172 §3C; 0.61.0 Series 3 part 1): a snapshot of ref tips, taken from the live refs or named by
//! `--at <ref>=<block>`.
//!
//! * **The default is every local ref's current tip** (heads and tags, never `remotes/`): its tip block and its tip ref-state. At that point nothing already in the
//!   repository stops verifying.
//! * **`--at <ref>=<block>` names a block, and the written point carries the ref-state too:** the latest ref-state in that ref's own history whose target is
//!   `<block>`. A block that was never a tip of the ref is refused, naming `prikk log --positions --ref <ref>`, which lists the blocks it was (0.73.0: `prikk log` lists the history, which is another list: a block of a merged side was a tip and is no entry of it). So a point **this version writes**
//!   always carries its ref-state (the decoder still reads one without, which counts no ref-state of that ref: the safe reading).
//! * **Only the named refs are in an `--at` point.** What a ref the point does not name holds counts only where another named ref's history reaches it.

use std::collections::BTreeSet;

use prikk_error::{PrikkError, Result};
use prikk_object::ObjectId;

use crate::foundation::layout::RepositoryLayout;
use crate::history::load_ref_positions;
use crate::refs::RefStore;
use crate::trust_chain::{MAX_POINT_REFS, PointRef, TrustPoint};

/// Whether `ref_name` is one this repository made (a head or a tag), as opposed to a received ref.
fn is_local(ref_name: &str) -> bool {
    !ref_name.starts_with("remotes/")
}

/// The point of every local ref's current tip. Sorted by ref name, so the same repository state gives the same bytes.
///
/// # Errors
/// A ref whose history cannot be read.
pub fn current_point(layout: &RepositoryLayout) -> Result<TrustPoint> {
    let mut pointers = RefStore::new(layout.clone()).list_ref_pointers()?;
    pointers.retain(|summary| is_local(&summary.ref_name));
    // 0.67.0 N2: one read of the pointers and one object snapshot for every ref (each ref read its pointer again and opened the object index).
    let object_store = crate::object_store::ObjectReadSnapshot::open(layout)?;
    let tips = crate::history::tip_entries(&object_store, &pointers)?;
    let refs: Vec<PointRef> = pointers
        .into_iter()
        .zip(tips)
        .map(|(summary, tip)| PointRef {
            ref_name: summary.ref_name,
            tip_block: tip.block_id,
            tip_ref_state: Some(tip.ref_state_id),
        })
        .collect();
    if refs.len() > MAX_POINT_REFS {
        return Err(PrikkError::Precondition(format!(
            "this repository has {} refs, more than the {MAX_POINT_REFS} a trust point may list; name the refs that matter with `--at <ref>=<block>`",
            refs.len()
        )));
    }
    Ok(TrustPoint { refs })
}

/// The point of the named refs: each `<ref>=<block>` resolved to the **latest** ref-state in that ref's own history whose target is `<block>`.
///
/// # Errors
/// [`PrikkError::Precondition`] for a received ref, a ref named twice, a ref with no history, and a block that was never the tip of its ref.
pub fn point_at(layout: &RepositoryLayout, at: &[(String, ObjectId)]) -> Result<TrustPoint> {
    let mut named = BTreeSet::new();
    let mut refs = Vec::new();
    for (ref_name, block) in at {
        if !is_local(ref_name) {
            return Err(PrikkError::Precondition(format!(
                "{ref_name} is a received ref: a trust point lists the refs this repository made (heads and tags)"
            )));
        }
        if !named.insert(ref_name.clone()) {
            return Err(PrikkError::Precondition(format!(
                "--at names {ref_name} twice; a point holds one block per ref"
            )));
        }
        let history = load_ref_positions(layout, ref_name, usize::MAX)?;
        if history.is_empty() {
            return Err(PrikkError::Precondition(format!(
                "{ref_name} has no published history, so no block was ever its tip"
            )));
        }
        // Newest first: the first match is the latest ref-state whose target is the block (a ref that went back to a block has two).
        let Some(entry) = history
            .entries
            .iter()
            .find(|entry| entry.block_id == *block)
        else {
            return Err(PrikkError::Precondition(format!(
                "{block} was never the tip of {ref_name}; `prikk log --positions --ref {ref_name}` lists the blocks it was"
            )));
        };
        refs.push(PointRef {
            ref_name: ref_name.clone(),
            tip_block: *block,
            tip_ref_state: Some(entry.ref_state_id),
        });
    }
    if refs.is_empty() {
        return Err(PrikkError::Precondition("--at names no ref".to_string()));
    }
    refs.sort_by(|a, b| a.ref_name.cmp(&b.ref_name));
    Ok(TrustPoint { refs })
}

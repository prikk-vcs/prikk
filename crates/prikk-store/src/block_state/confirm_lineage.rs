//! The root-checking walk of one lineage, for the callers that record what it confirmed (0.58.0 R2).
//!
//! `seal` walks a parent's lineage (`resolved_parent_state`: [`super::validate_v2_lineage`] then [`super::verify_v2_lineage_roots`]) and
//! records what the walk confirmed in `verified_blocks`; a repository that received its history has not walked it, so nothing anchors
//! (R1's cause). This is the same walk -- the same lineage collection, the same per-Block check ([`super::confirm_block_root`]) -- but it
//! keeps **one** state instead of one per Block, stops at the first Block that fails and says which, and hands back the tip's state and
//! text cache. It is used by the adopting imports (they record the ids) and by the commit's miss (it records the ids and takes the text).
//! Neither runs it beside the replay it replaces.

use std::collections::BTreeSet;

use prikk_error::PrikkError;
use prikk_object::ObjectId;

use super::{LineageStateMemo, collect_v2_lineage, confirm_block_root};
use crate::lifecycle_cache::replay::TextCache;
use crate::node::node_lifecycle::NodeLifecycleState;
use crate::object_store::ObjectReader;

/// What walking a lineage confirmed.
#[derive(Debug)]
pub(crate) struct LineageConfirmation {
    /// Every Block whose state root the walk recomputed and found equal to the root it signs, oldest first. A failure leaves the
    /// Blocks before the failing one here and nothing from it on.
    pub(crate) confirmed: Vec<ObjectId>,
    /// The tip's state and text cache; `Some` only when the whole lineage was confirmed.
    pub(crate) tip: Option<(NodeLifecycleState, TextCache)>,
    /// The Block the walk stopped at, and why. `None` when the whole lineage was confirmed.
    pub(crate) failure: Option<(ObjectId, PrikkError)>,
}

#[cfg(test)]
std::thread_local! {
    static CONFIRM_LINEAGE_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Walks this thread has made (`cfg(test)`): the control that holds "a second text miss anchors, it does not walk again".
#[cfg(test)]
pub(crate) fn confirm_lineage_calls_for_test() -> usize {
    CONFIRM_LINEAGE_CALLS.with(std::cell::Cell::get)
}

/// Walk `tip`'s state-derivation lineage (the mainline of a merge) from genesis, checking every root. Never writes.
pub(crate) fn confirm_lineage(reader: &impl ObjectReader, tip: ObjectId) -> LineageConfirmation {
    confirm_lineage_visiting(reader, tip, |_| (), |(), _, _, _| {}).confirmation
}

/// [`confirm_lineage`] that also **shows each state to a visitor as the walk passes it** (0.70.0 fix round 4): `setup` is given the Blocks of the lineage, once it is collected, and
/// returns the visitor's own state; `visit` is then called after each Block whose root was confirmed, with that Block's state. The walk still holds one state; what a visitor keeps is
/// its own (an advance judges the side Blocks that derive from a Block when the walk is at it, and keeps nothing after).
pub(crate) struct VisitedConfirmation<S> {
    pub(crate) confirmation: LineageConfirmation,
    /// What `setup` returned, after the visits; `None` when the collection itself failed (no visit was made).
    pub(crate) visitor: Option<S>,
}

/// See [`VisitedConfirmation`].
pub(crate) fn confirm_lineage_visiting<S>(
    reader: &impl ObjectReader,
    tip: ObjectId,
    setup: impl FnOnce(&BTreeSet<ObjectId>) -> S,
    mut visit: impl FnMut(&mut S, ObjectId, &NodeLifecycleState, &TextCache),
) -> VisitedConfirmation<S> {
    #[cfg(test)]
    CONFIRM_LINEAGE_CALLS.with(|calls| calls.set(calls.get() + 1));
    let lineage = match collect_v2_lineage(reader, tip, &LineageStateMemo::new()) {
        Ok(lineage) => lineage,
        // A Block the walk cannot read or accept stops it before any root is checked; the Blocks older than it are not reached.
        Err(failure) => {
            return VisitedConfirmation {
                confirmation: LineageConfirmation {
                    confirmed: Vec::new(),
                    tip: None,
                    failure: Some(failure),
                },
                visitor: None,
            };
        }
    };
    let lineage_ids: BTreeSet<ObjectId> = lineage.iter().map(|(id, _)| *id).collect();
    let mut visitor = setup(&lineage_ids);
    let mut state = NodeLifecycleState::new();
    let mut text_cache = TextCache::new();
    let mut confirmed = Vec::with_capacity(lineage.len());
    for (block_id, payload) in lineage.iter().rev() {
        if let Err(err) =
            confirm_block_root(reader, *block_id, payload, &mut state, &mut text_cache)
        {
            return VisitedConfirmation {
                confirmation: LineageConfirmation {
                    confirmed,
                    tip: None,
                    failure: Some((*block_id, err)),
                },
                visitor: Some(visitor),
            };
        }
        confirmed.push(*block_id);
        visit(&mut visitor, *block_id, &state, &text_cache);
    }
    VisitedConfirmation {
        confirmation: LineageConfirmation {
            confirmed,
            tip: Some((state, text_cache)),
            failure: None,
        },
        visitor: Some(visitor),
    }
}

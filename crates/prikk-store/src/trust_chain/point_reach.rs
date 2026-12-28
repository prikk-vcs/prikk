//! **What a point reaches** (RFC 172 §3C; 0.61.0 Series 3 part 2): the objects a retired key signed that **still count**.
//!
//! An object signed by the retired key counts **if and only if the point's snapshot reaches it**:
//!
//! * **a block** that is an ancestor-or-equal of a recorded tip, **through every parent** (`parent_block_ids` and `mainline_parent_id`; a merge's baseline names no
//!   parent and is not followed: it is reached only where a parent reaches it);
//! * **a ref-state or ref-update** in that ref's own log **up to the recorded ref-state**: the recorded ref-state and every `previous_ref_state_id` behind it. A ref
//!   whose point entry has no ref-state (`--at` as an older decoder reads it) counts none of its ref-states, the safe reading;
//! * **a tag** the snapshot lists: the Tag object a listed ref-state up to the recorded one targets.
//!
//! **Nothing after the point counts**: a new block, a fork from a block the point holds, a new tag, and **a rollback record** (a ref-state after the recorded one
//! that moves a ref back), though the block it names does (it is an ancestor of the recorded tip).
//!
//! **One walk per point.** [`PointReach::compute`] reads every block under the point's tips once, and every ref-state under its recorded ones; the caller keeps the
//! result for the whole run. An unreadable or missing object is never expanded past, the rule `verify`'s own reachability walk follows.

use std::collections::BTreeSet;

use prikk_error::Result;
use prikk_object::{
    BlockPayload, ObjectEnvelope, ObjectId, ObjectType, RefKind, RefStatePayload, RefUpdatePayload,
};

use super::TrustPoint;
use crate::foundation::layout::RepositoryLayout;
use crate::object_store::{ObjectReadSnapshot, ObjectReader};

/// **A delivery's objects, then the repository's**: what a judgement of delivered objects walks a point over. An id is the hash of an object's content, so a delivered
/// object cannot make a point reach anything its recorded tip does not already name (the walk follows parents from tips the trust record holds), and a point that
/// only reaches an object the delivery itself carries is reached through it, as it is once the object is stored.
pub(crate) struct DeliveredAndStore<'a> {
    /// The delivery's own objects.
    pub(crate) delivered: &'a dyn ObjectReader,
    /// The repository's, read when the delivery does not carry the id.
    pub(crate) store: &'a dyn ObjectReader,
}

impl ObjectReader for DeliveredAndStore<'_> {
    fn repository_layout(&self) -> Option<&crate::foundation::layout::RepositoryLayout> {
        self.store.repository_layout()
    }

    fn read_object(&self, id: ObjectId) -> Result<Option<ObjectEnvelope>> {
        match self.delivered.read_object(id)? {
            Some(envelope) => Ok(Some(envelope)),
            None => self.store.read_object(id),
        }
    }
}

/// **Each object read is checked against the id it was asked for**: an object whose bytes do not hash to its id is not the object (a delivery that serves another
/// object's bytes under an id would otherwise make the walk follow edges the id does not name), and the walk ends at it, as at a missing one (nothing is reached
/// through it: the safe direction). **This is where a delivered object's id is checked against its bytes, for every walk over a delivery**: `RetiredAdoption::walk_over`
/// wraps its reader in this. The walk over the repository's own objects reads the store, which is not wrapped (its cost is unchanged).
pub(crate) struct IdChecked<'a>(pub(crate) &'a dyn ObjectReader);

impl ObjectReader for IdChecked<'_> {
    fn read_object(&self, id: ObjectId) -> Result<Option<ObjectEnvelope>> {
        Ok(self
            .0
            .read_object(id)?
            .filter(|envelope| envelope.object_id() == id))
    }
}

/// The objects a point reaches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PointReach {
    blocks: BTreeSet<ObjectId>,
    ref_states: BTreeSet<ObjectId>,
    tags: BTreeSet<ObjectId>,
    /// **What the walk could not read: an object the point names (a recorded tip, or something a held object names behind it) that the reader does not hold** (0.71.0 Series 1b).
    /// A walk that stopped there does not say the point does not reach an object: it says it is **not known here**. Empty when everything the point names was read.
    unheld: BTreeSet<ObjectId>,
}

impl PointReach {
    /// The one walk of `point`.
    ///
    /// # Errors
    /// An object read that fails (the store's own error); a missing or undecodable object is not an error, only the end of that branch of the walk.
    pub(crate) fn compute(layout: &RepositoryLayout, point: &TrustPoint) -> Result<Self> {
        Self::compute_over(&ObjectReadSnapshot::open(layout)?, point)
    }

    /// The one walk of `point` over `store`: the repository's own objects (what [`Self::compute`] reads), or **a delivery and the repository together**
    /// ([`DeliveredAndStore`], checked by [`IdChecked`]) for a judgement of objects that are not stored yet (0.70.0 Series 4b-fix).
    ///
    /// # Errors
    /// As [`Self::compute`].
    pub(crate) fn compute_over(
        store: &(impl ObjectReader + ?Sized),
        point: &TrustPoint,
    ) -> Result<Self> {
        let mut blocks = BTreeSet::new();
        let mut unheld = BTreeSet::new();
        let mut frontier: Vec<ObjectId> = point.refs.iter().map(|entry| entry.tip_block).collect();
        while let Some(id) = frontier.pop() {
            if !blocks.insert(id) {
                continue;
            }
            let Some(envelope) = store.read_object(id)? else {
                unheld.insert(id);
                continue;
            };
            if envelope.object_type != ObjectType::Block {
                continue;
            }
            let Ok(payload) = BlockPayload::decode_canonical(&envelope.canonical_payload) else {
                continue;
            };
            frontier.extend(payload.parent_block_ids.iter().copied());
            frontier.extend(payload.mainline_parent_id);
        }
        let mut ref_states = BTreeSet::new();
        let mut tags = BTreeSet::new();
        for entry in &point.refs {
            let mut next = entry.tip_ref_state;
            while let Some(id) = next.take() {
                if !ref_states.insert(id) {
                    break;
                }
                let Some(envelope) = store.read_object(id)? else {
                    unheld.insert(id);
                    break;
                };
                if envelope.object_type != ObjectType::RefState {
                    break;
                }
                let Ok(payload) = RefStatePayload::decode_canonical(
                    &envelope.canonical_payload,
                    envelope.schema_version,
                ) else {
                    break;
                };
                if payload.kind == RefKind::Tag {
                    tags.insert(payload.target_object_id);
                }
                next = payload.previous_ref_state_id;
            }
        }
        Ok(Self {
            blocks,
            ref_states,
            tags,
            unheld,
        })
    }

    /// The first object the point names that the reader does not hold, if any (the lowest id, so the sentence is the same on every run).
    pub(crate) fn first_unheld(&self) -> Option<ObjectId> {
        self.unheld.iter().next().copied()
    }

    /// Whether the walk could not read `id` (a block or a ref-state the point names that the reader does not hold).
    pub(crate) fn is_unheld(&self, id: &ObjectId) -> bool {
        self.unheld.contains(id)
    }

    /// Whether everything this reaches `other` reaches too.
    pub(crate) fn within(&self, other: &Self) -> bool {
        self.blocks.is_subset(&other.blocks)
            && self.ref_states.is_subset(&other.ref_states)
            && self.tags.is_subset(&other.tags)
    }

    /// Whether the point holds block `id` (an ancestor-or-equal of a recorded tip).
    pub(crate) fn holds_block(&self, id: &ObjectId) -> bool {
        self.blocks.contains(id)
    }

    /// Whether the point reaches `envelope`: a block, a ref-state, a ref-update or a tag it counts. **Any other object type is not reached** (no other object is
    /// judged by publication trust).
    pub(crate) fn reaches(&self, envelope: &ObjectEnvelope) -> bool {
        let id = envelope.object_id();
        match envelope.object_type {
            ObjectType::Block => self.blocks.contains(&id),
            ObjectType::RefState => self.ref_states.contains(&id),
            ObjectType::Tag => self.tags.contains(&id),
            ObjectType::RefUpdate => {
                RefUpdatePayload::decode_canonical(&envelope.canonical_payload)
                    .is_ok_and(|update| self.ref_states.contains(&update.new_ref_state_id))
            }
            _ => false,
        }
    }
}

/// **Every patch a block under the point's tips names** (0.72.0, retiring an AUTHOR key): the patches that were on a local branch when the point was taken. One walk over the blocks,
/// through every parent, with one `visited` set shared by every tip; an unreadable or missing block ends that branch of the walk (nothing is reached through it: the safe direction, which
/// here is *not on a branch*, so the patch reads `retired`).
///
/// # Errors
/// An object read that fails (the store's own error).
pub(crate) fn patches_named_under(
    store: &(impl ObjectReader + ?Sized),
    point: &TrustPoint,
) -> Result<BTreeSet<ObjectId>> {
    let mut blocks = BTreeSet::new();
    let mut patches = BTreeSet::new();
    let mut frontier: Vec<ObjectId> = point.refs.iter().map(|entry| entry.tip_block).collect();
    while let Some(id) = frontier.pop() {
        if !blocks.insert(id) {
            continue;
        }
        let Some(envelope) = store.read_object(id)? else {
            continue;
        };
        if envelope.object_type != ObjectType::Block {
            continue;
        }
        let Ok(payload) = BlockPayload::decode_canonical(&envelope.canonical_payload) else {
            continue;
        };
        patches.extend(payload.patch_ids.iter().copied());
        frontier.extend(payload.parent_block_ids.iter().copied());
        frontier.extend(payload.mainline_parent_id);
    }
    Ok(patches)
}

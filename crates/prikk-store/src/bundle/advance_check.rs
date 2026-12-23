//! 0.70.0 fix round 4 (RFC 154 §4 condition 3): **an advance brings only what `verify` accepts.**
//!
//! Before an adopting import advances a branch the receiver holds, everything the advance brings is judged by the checks `verify` makes, run over the delivery and the
//! repository together (`reader`), before the first write. What the advance **brings** is every Block reachable from the new tip through **all** parents and not reachable
//! from the branch's own tip, with its Patches: reachability decides, not whether an object is already stored (a plain import may have stored it before).
//!
//! The checks are `verify`'s own functions, not copies of them:
//!
//! - each Block and Patch: [`crate::format::validate_read_schema`] and the signature-envelope read;
//! - each Block: [`crate::verify::verify_block_payload`] (parents, patches and snapshot present, rollback patches sound, the snapshot manifest describes the Block, a merge's
//!   baseline is a common ancestor of its parents), with one ancestry memo for all the Blocks;
//! - each Patch: its operations decode, each Blob they name is present with a sound schema and signature envelope, and its AUTHOR signatures, judged against the key material recorded here and the delivery's own ([`verify_author_signatures_with`], as the exchange's accept path does);
//! - the state roots, by replay: the mainline of the new tip is walked once with a single state ([`confirm_lineage_capturing`]), keeping the state of the Blocks the side Blocks
//!   derive from; the side Blocks (a merge's other parent and what only it reaches) are then judged by [`verify_blocks_topological`] from those states. A Block already in the
//!   verified-blocks record is not replayed (the record speaks of roots only); every other check above is made for it all the same.
//!
//! **A failure in the branch's own history is not the delivery's** (as in round 3): the Blocks the branch already holds are not judged, and a Block that cannot be judged only
//! because one of them fails is not refused.

use std::collections::{BTreeMap, BTreeSet};

use prikk_error::Result;
use prikk_object::{BlockPayload, ObjectEnvelope, ObjectId, ObjectType};

use crate::author::author_key_index::{
    AuthorKeyEntry, lookup_author_key_entries, verify_author_signatures_with,
};
use crate::block_state::confirm_lineage::confirm_lineage_capturing;
use crate::block_state::{
    BlockStateStatus, LineageStateMemo, collect_lineage_payloads, state_derivation_parent,
    verify_blocks_topological,
};
use crate::foundation::layout::RepositoryLayout;
use crate::history_gate::walk_ancestors;
use crate::merge::evidence::AncestryMemo;
use crate::object_store::ObjectReader;
use crate::verify::{ReachabilityClassifier, verify_block_payload};

/// The first object the delivery brings that `verify` would fail, and `verify`'s own reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DeliveredFailure {
    pub(crate) object_type: ObjectType,
    pub(crate) object_id: ObjectId,
    pub(crate) reason: String,
}

/// What judging an advance came to.
#[derive(Debug)]
pub(crate) enum AdvanceVerdict {
    /// Nothing the advance brings fails. `confirmed` are the Blocks whose state root the walks recomputed and found equal to the root they sign, to be recorded once the branch
    /// is published (so the lineage is walked once). A branch whose own history fails leaves the Blocks it could not judge unjudged, and says nothing about them.
    Sound { confirmed: Vec<ObjectId> },
    /// An object the advance brings fails `verify`.
    Fails(DeliveredFailure),
}

fn fails(object_type: ObjectType, object_id: ObjectId, reason: impl ToString) -> AdvanceVerdict {
    AdvanceVerdict::Fails(DeliveredFailure {
        object_type,
        object_id,
        reason: reason.to_string(),
    })
}

/// Judge the advance from `local_tip` (the branch's own tip Block) to `new_tip`, over `reader` (the delivery and the repository), before anything is written. Never writes.
/// `bundle_author_keys` are the AUTHOR keys the delivery carries; they judge a Patch's signature beside the ones recorded here.
///
/// # Errors
/// A read that failed (not a Block that does not pass: that is [`AdvanceVerdict::Fails`]).
pub(crate) fn verify_advance(
    layout: &RepositoryLayout,
    reader: &impl ObjectReader,
    bundle_author_keys: &[AuthorKeyEntry],
    local_tip: ObjectId,
    new_tip: ObjectId,
) -> Result<AdvanceVerdict> {
    // What the branch already holds: every Block behind its own tip, by every parent.
    let mut own: BTreeSet<ObjectId> = BTreeSet::new();
    let own_readable = walk_ancestors(reader, local_tip, |id| own.insert(id), |_, _, _| {}).is_ok();

    // What the advance brings.
    let mut brought: BTreeMap<ObjectId, (ObjectEnvelope, BlockPayload)> = BTreeMap::new();
    let mut seen: BTreeSet<ObjectId> = BTreeSet::new();
    if let Err(error) = walk_ancestors(
        reader,
        new_tip,
        |id| !own.contains(&id) && seen.insert(id),
        |id, envelope, payload| {
            brought.insert(id, (envelope, payload));
        },
    ) {
        // A Block the walk could not read: the delivery's, unless the branch's own history is what could not be read.
        return Ok(if own_readable {
            fails(ObjectType::Block, new_tip, error)
        } else {
            AdvanceVerdict::Sound {
                confirmed: Vec::new(),
            }
        });
    }
    let format = layout.format();

    // Each Block: schema, signature envelope, and everything `verify_block_payload` reads.
    let reachable: BTreeSet<ObjectId> = brought.keys().copied().collect();
    let (locally_reached, closed_only) = (BTreeSet::new(), BTreeMap::new());
    let (mut remnants, mut unreached) = (Vec::new(), Vec::new());
    let mut classifier = ReachabilityClassifier {
        reachable: &reachable,
        locally_reached: &locally_reached,
        closed_only: &closed_only,
        remnants: &mut remnants,
        unreached: &mut unreached,
    };
    let mut ancestry = AncestryMemo::default();
    let mut batch: Vec<(ObjectId, BlockPayload)> = Vec::new();
    for (id, (envelope, _)) in &brought {
        if let Err(error) = crate::format::validate_read_schema(format, envelope)
            .and_then(|()| envelope.signature_issues().map(|_| ()))
        {
            return Ok(fails(ObjectType::Block, *id, error));
        }
        match verify_block_payload(
            reader,
            *id,
            format,
            &envelope.canonical_payload,
            &mut batch,
            &mut classifier,
            &mut ancestry,
        ) {
            Ok((_, None)) => {}
            Ok((_, Some(divergence))) => {
                return Ok(fails(
                    ObjectType::Block,
                    *id,
                    format!(
                        "a merge block's recorded baseline {} is not a common ancestor of its parents {} and {}",
                        divergence.recorded_baseline,
                        divergence.mainline_parent_id,
                        divergence.secondary_parent_id
                    ),
                ));
            }
            Err(error) => return Ok(fails(ObjectType::Block, *id, error)),
        }
    }

    // Each Patch: schema, signature envelope, AUTHOR signatures against the recorded key material and the delivery's.
    let patch_ids: BTreeSet<ObjectId> = brought
        .values()
        .flat_map(|(_, payload)| payload.patch_ids.iter().copied())
        .collect();
    for patch_id in &patch_ids {
        let Some(envelope) = reader.read_typed(*patch_id, ObjectType::Patch)? else {
            return Ok(fails(
                ObjectType::Patch,
                *patch_id,
                "the patch a delivered block names is missing",
            ));
        };
        if let Err(error) = crate::format::validate_read_schema(format, &envelope)
            .and_then(|()| envelope.signature_issues().map(|_| ()))
        {
            return Ok(fails(ObjectType::Patch, *patch_id, error));
        }
        // Each Blob its operations name (`verify`'s connectivity: every Blob a Patch references is present), and the Blob's own schema and signature envelope.
        match crate::patch_replay::decode::patch_referenced_blob_ids(
            &envelope.canonical_payload,
            envelope.schema_version,
        ) {
            Err(error) => return Ok(fails(ObjectType::Patch, *patch_id, error)),
            Ok(blob_ids) => {
                for blob_id in blob_ids {
                    let Some(blob) = reader.read_typed(blob_id, ObjectType::Blob)? else {
                        return Ok(fails(
                            ObjectType::Blob,
                            blob_id,
                            format!("the blob that patch {patch_id} names is missing"),
                        ));
                    };
                    if let Err(error) = crate::format::validate_read_schema(format, &blob)
                        .and_then(|()| blob.signature_issues().map(|_| ()))
                    {
                        return Ok(fails(ObjectType::Blob, blob_id, error));
                    }
                }
            }
        }
        if let Err(error) = verify_author_signatures_with(&envelope, |key_id| {
            let mut entries = lookup_author_key_entries(layout, key_id)?;
            for entry in bundle_author_keys
                .iter()
                .filter(|entry| entry.key_id == key_id)
            {
                if !entries
                    .iter()
                    .any(|held| held.public_key == entry.public_key)
                {
                    entries.push(entry.clone());
                }
            }
            Ok(entries)
        }) {
            return Ok(fails(ObjectType::Patch, *patch_id, error));
        }
    }

    roots(layout, reader, !own_readable, &brought, batch, new_tip)
}

/// The state roots: the mainline of `new_tip` walked once, then the side Blocks from the states the walk kept.
fn roots(
    layout: &RepositoryLayout,
    reader: &impl ObjectReader,
    own_unreadable: bool,
    brought: &BTreeMap<ObjectId, (ObjectEnvelope, BlockPayload)>,
    payloads: Vec<(ObjectId, BlockPayload)>,
    new_tip: ObjectId,
) -> Result<AdvanceVerdict> {
    let recorded = crate::verified_blocks::load_verified_blocks(layout);
    if brought.keys().all(|id| recorded.contains(id)) || own_unreadable {
        return Ok(AdvanceVerdict::Sound {
            confirmed: Vec::new(),
        });
    }
    // For each Block the delivery brings, its state-derivation parent; a Block whose parent is not on the mainline is a side Block.
    let mut children_of: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
    for (id, payload) in &payloads {
        if let Some(parent) = state_derivation_parent(payload) {
            children_of.entry(parent).or_default().push(*id);
        }
    }
    let (mut confirmed, mainline, captured) = if recorded.contains(&new_tip) {
        // Its whole mainline was confirmed when it was recorded: nothing to walk, and nothing to capture a state from.
        let mainline: BTreeSet<ObjectId> = brought
            .keys()
            .copied()
            .filter(|id| recorded.contains(id))
            .collect();
        (Vec::new(), mainline, BTreeMap::new())
    } else {
        let walked = confirm_lineage_capturing(reader, new_tip, |lineage| {
            children_of
                .iter()
                .filter(|(parent, children)| {
                    lineage.contains(parent)
                        && children.iter().any(|child| !lineage.contains(child))
                })
                .map(|(parent, _)| *parent)
                .collect()
        });
        if let Some((block, error)) = walked.confirmation.failure {
            return Ok(if brought.contains_key(&block) {
                fails(ObjectType::Block, block, error)
            } else {
                // The branch's own history fails there: what the delivery brings beyond it cannot be judged, and is not refused for that.
                AdvanceVerdict::Sound {
                    confirmed: walked.confirmation.confirmed,
                }
            });
        }
        (
            walked.confirmation.confirmed,
            walked.lineage,
            walked.captured,
        )
    };

    // The side Blocks: what only a merge's other parent reaches.
    let side: BTreeSet<ObjectId> = brought
        .keys()
        .copied()
        .filter(|id| !mainline.contains(id))
        .collect();
    if side.is_empty() {
        return Ok(AdvanceVerdict::Sound { confirmed });
    }
    let mut memo = LineageStateMemo::new();
    for (id, state) in captured.clone() {
        memo.seed(id, state);
    }
    let mut batch: BTreeMap<ObjectId, BlockPayload> = payloads
        .into_iter()
        .filter(|(id, _)| side.contains(id))
        .collect();
    // A side Block whose parent is neither a side Block nor a state the mainline walk kept: the parent's own lineage joins the batch, judged from genesis.
    let parents: BTreeSet<ObjectId> = batch
        .values()
        .filter_map(state_derivation_parent)
        .filter(|parent| !side.contains(parent) && !captured.contains_key(parent))
        .collect();
    for parent in parents {
        match collect_lineage_payloads(reader, parent, &memo) {
            Ok(lineage) => batch.extend(lineage),
            // The branch's own history cannot be read there: the side Blocks on top of it are not judged.
            Err(_) => return Ok(AdvanceVerdict::Sound { confirmed }),
        }
    }
    let batch: Vec<(ObjectId, BlockPayload)> = batch.into_iter().collect();
    let judged = verify_blocks_topological(reader, &batch, &mut memo)?;
    for outcome in &judged.outcomes {
        match &outcome.status {
            BlockStateStatus::Verified => confirmed.push(outcome.block_id),
            BlockStateStatus::Failed { message, .. } if side.contains(&outcome.block_id) => {
                return Ok(fails(ObjectType::Block, outcome.block_id, message));
            }
            _ => {}
        }
    }
    Ok(AdvanceVerdict::Sound { confirmed })
}

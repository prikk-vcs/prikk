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
//! - the state roots, by replay: the mainline of the new tip is walked once with a single state ([`confirm_lineage_visiting`]); the side Blocks (a merge's other parent and what only it
//!   reaches) are judged by [`verify_blocks_topological`] from the state of the mainline Block they derive from, **as the walk passes it** (no state is kept past its side Blocks). A Block already in the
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
use crate::block_state::confirm_lineage::confirm_lineage_visiting;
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

/// 0.71.0 Series 3c: the way that still reads the files of history that fails `verify`, named by every refusal of it that is not an advance of a branch the receiver holds: the delivery lands as a
/// received branch (`verify` notes it and does not fail), and `prikk extract` / `prikk cat` read it from there.
pub(crate) const THE_ROUTE_THAT_STILL_READS_FILES: &str = "to read its files anyway, run the same import without `--adopt`, which keeps the history as a received branch (`prikk verify` notes it and does not fail), \
     then `prikk extract --ref remotes/<ref> <dir>` or `prikk cat --ref remotes/<ref> --path <file>`";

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

/// Judge the advance from `local_tip` (the branch's own tip Block; `None` for a branch new here, a first adoption) to `new_tip`, over `reader` (the delivery and the repository), before anything is written. Never writes.
/// `bundle_author_keys` are the AUTHOR keys the delivery carries; they judge a Patch's signature beside the ones recorded here.
///
/// # Errors
/// A read that failed (not a Block that does not pass: that is [`AdvanceVerdict::Fails`]).
pub(crate) fn verify_advance(
    layout: &RepositoryLayout,
    reader: &impl ObjectReader,
    bundle_author_keys: &[AuthorKeyEntry],
    local_tip: Option<ObjectId>,
    new_tip: ObjectId,
) -> Result<AdvanceVerdict> {
    // What the branch already holds: every Block behind its own tip, by every parent. `None` is a **first adoption** (0.71.0 Series 3c): the branch is new here, it holds nothing, and the delivery brings everything.
    let mut own: BTreeSet<ObjectId> = BTreeSet::new();
    let own_readable = local_tip
        .is_none_or(|tip| walk_ancestors(reader, tip, |id| own.insert(id), |_, _, _| {}).is_ok());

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
        trust_reached: &BTreeSet::new(),
        walk_finished: false,
        received_notes: None,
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
    let mut unheld_named: BTreeSet<ObjectId> = BTreeSet::new();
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
        match crate::patch_replay::decode::patch_blob_ids(
            &envelope.canonical_payload,
            envelope.schema_version,
        ) {
            Err(error) => return Ok(fails(ObjectType::Patch, *patch_id, error)),
            Ok(blob_ids) => {
                // What the patch needs must be held. What a file delete only names (F1) is the same as in `verify`: judged when held, and not damage when not.
                for (blob_id, needed) in blob_ids
                    .needed
                    .iter()
                    .map(|id| (*id, true))
                    .chain(blob_ids.named.iter().map(|id| (*id, false)))
                {
                    let Some(blob) = reader.read_typed(blob_id, ObjectType::Blob)? else {
                        if needed {
                            return Ok(fails(
                                ObjectType::Blob,
                                blob_id,
                                format!("the blob that patch {patch_id} names is missing"),
                            ));
                        }
                        unheld_named.insert(blob_id);
                        continue;
                    };
                    if let Err(error) = crate::format::validate_read_schema(format, &blob)
                        .and_then(|()| blob.signature_issues().map(|_| ()))
                    {
                        return Ok(fails(ObjectType::Blob, blob_id, error));
                    }
                }
            }
        }
        // A failure to read this repository's own author keys is not a verdict on the patch (review 3): it is returned as it is, and the import says what could not be read.
        let mut own_keys_unreadable = false;
        if let Err(error) = verify_author_signatures_with(&envelope, |key_id| {
            let mut entries = lookup_author_key_entries(layout, key_id).inspect_err(|_| {
                own_keys_unreadable = true;
            })?;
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
            if own_keys_unreadable {
                return Err(error);
            }
            return Ok(fails(ObjectType::Patch, *patch_id, error));
        }
    }

    // F1: a blob only a file delete names, that nothing holds, is not damage -- but when this repository's own container holds a record of it, the index lost it, and `verify` says so. **One** search.
    if let (false, Some(own)) = (unheld_named.is_empty(), reader.repository_layout()) {
        if let Ok(found) = crate::object_store::blob_container_holds_records_of(own, &unheld_named)
        {
            if let Some(blob_id) = found.iter().next() {
                return Ok(fails(
                    ObjectType::Blob,
                    *blob_id,
                    format!(
                        "a patch names it, a container holds it and the object index does not list it: {}",
                        crate::object_store::INDEX_LOST_IT
                    ),
                ));
            }
        }
    }

    roots(layout, reader, !own_readable, &brought, batch, new_tip)
}

/// What the mainline walk keeps while it passes the Blocks: the side Blocks still to be judged, by the Block of the mainline they derive from, and what judging them found.
struct SideJudging {
    /// Side Blocks by the mainline Block their state derives from (through other side Blocks): judged when the walk is at that Block, from its state, and then forgotten.
    by_entry: BTreeMap<ObjectId, BTreeMap<ObjectId, BlockPayload>>,
    /// Side Blocks whose derivation does not meet the mainline: judged from genesis once the walk is done.
    from_genesis: BTreeMap<ObjectId, BlockPayload>,
    confirmed: Vec<ObjectId>,
    failure: Option<DeliveredFailure>,
    read_error: Option<prikk_error::PrikkError>,
}

/// The side Blocks of `side` (with their payloads), grouped by where their state derivation meets `mainline`.
fn group_side_blocks(
    side: &BTreeSet<ObjectId>,
    payloads: &BTreeMap<ObjectId, BlockPayload>,
    mainline: &BTreeSet<ObjectId>,
) -> SideJudging {
    let mut judging = SideJudging {
        by_entry: BTreeMap::new(),
        from_genesis: BTreeMap::new(),
        confirmed: Vec::new(),
        failure: None,
        read_error: None,
    };
    // **The entry of a side Block is found once** (0.71.0 Series 4a): the climb from a Block passes every side Block above it, and each of those has the same entry, so the climb
    // gives each Block it passed that entry and the next climb stops at the first one that has it. Linear in the side, where climbing from every Block again is quadratic
    // (10,000 side Blocks: 7.4 s, now 11 ms). The stopping rule is the old one: a parent outside `side` is the entry; a Block whose payload is not here, or that derives from
    // nothing, has none.
    let mut entry_of: BTreeMap<ObjectId, Option<ObjectId>> = BTreeMap::new();
    for id in side {
        let Some(payload) = payloads.get(id) else {
            continue;
        };
        let mut passed: Vec<ObjectId> = vec![*id];
        let mut parent = state_derivation_parent(payload);
        let entry = loop {
            let Some(next) = parent else {
                break None;
            };
            if !side.contains(&next) {
                break Some(next);
            }
            if let Some(known) = entry_of.get(&next) {
                break *known;
            }
            // More Blocks passed than the side holds: not a chain (a Block id hashes its parents, so this cannot happen; a loop here would never end).
            if passed.len() > side.len() {
                break None;
            }
            let Some(next_payload) = payloads.get(&next) else {
                break None;
            };
            passed.push(next);
            parent = state_derivation_parent(next_payload);
        };
        for block in passed {
            entry_of.insert(block, entry);
        }
        match entry {
            Some(entry) if mainline.contains(&entry) => {
                judging
                    .by_entry
                    .entry(entry)
                    .or_default()
                    .insert(*id, payload.clone());
            }
            _ => {
                judging.from_genesis.insert(*id, payload.clone());
            }
        }
    }
    judging
}

/// Judge `batch` (side Blocks, and what they need) from the states `memo` holds; `Verified` Blocks join `judging.confirmed`, and the first side Block that `Failed` is the failure.
fn judge_batch(
    reader: &impl ObjectReader,
    judging: &mut SideJudging,
    side: &BTreeSet<ObjectId>,
    batch: BTreeMap<ObjectId, BlockPayload>,
    memo: &mut LineageStateMemo,
) {
    let batch: Vec<(ObjectId, BlockPayload)> = batch.into_iter().collect();
    match verify_blocks_topological(reader, &batch, memo) {
        Err(error) => judging.read_error = Some(error),
        Ok(judged) => {
            for outcome in &judged.outcomes {
                match &outcome.status {
                    BlockStateStatus::Verified => judging.confirmed.push(outcome.block_id),
                    BlockStateStatus::Failed { message, .. }
                        if side.contains(&outcome.block_id) && judging.failure.is_none() =>
                    {
                        judging.failure = Some(DeliveredFailure {
                            object_type: ObjectType::Block,
                            object_id: outcome.block_id,
                            reason: message.to_string(),
                        });
                    }
                    _ => {}
                }
            }
        }
    }
}

/// The state roots: the mainline of `new_tip` walked once, each side Block judged from the state of the mainline Block it derives from **as the walk passes it** (so no state is kept past
/// its side Blocks), and what derives from nothing the walk reaches judged from genesis.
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
    let payloads: BTreeMap<ObjectId, BlockPayload> = payloads.into_iter().collect();
    let (mut confirmed, mut judging) = if recorded.contains(&new_tip) {
        // Its whole mainline was confirmed when it was recorded: nothing to walk, and no state to start a side Block from.
        let mainline: BTreeSet<ObjectId> = brought
            .keys()
            .copied()
            .filter(|id| recorded.contains(id))
            .collect();
        let side: BTreeSet<ObjectId> = brought
            .keys()
            .copied()
            .filter(|id| !mainline.contains(id))
            .collect();
        (
            Vec::new(),
            group_side_blocks(&side, &payloads, &BTreeSet::new()),
        )
    } else {
        let side_of = |lineage: &BTreeSet<ObjectId>| -> SideJudging {
            let side: BTreeSet<ObjectId> = brought
                .keys()
                .copied()
                .filter(|id| !lineage.contains(id))
                .collect();
            group_side_blocks(&side, &payloads, lineage)
        };
        let walked = confirm_lineage_visiting(
            reader,
            new_tip,
            side_of,
            |judging, block_id, state, text_cache| {
                if judging.failure.is_some() || judging.read_error.is_some() {
                    return;
                }
                let Some(group) = judging.by_entry.remove(&block_id) else {
                    return;
                };
                let side: BTreeSet<ObjectId> = group.keys().copied().collect();
                let mut memo = LineageStateMemo::new();
                memo.seed(block_id, (state.clone(), text_cache.clone()));
                judge_batch(reader, judging, &side, group, &mut memo);
            },
        );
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
        let Some(judging) = walked.visitor else {
            return Ok(AdvanceVerdict::Sound {
                confirmed: Vec::new(),
            });
        };
        (walked.confirmation.confirmed, judging)
    };

    // What derives from nothing the walk reached: the parent's own lineage joins the batch, judged from genesis.
    if !judging.from_genesis.is_empty() && judging.failure.is_none() && judging.read_error.is_none()
    {
        let side: BTreeSet<ObjectId> = judging.from_genesis.keys().copied().collect();
        let mut batch = std::mem::take(&mut judging.from_genesis);
        let memo_seen = LineageStateMemo::new();
        let parents: BTreeSet<ObjectId> = batch
            .values()
            .filter_map(state_derivation_parent)
            .filter(|parent| !side.contains(parent))
            .collect();
        for parent in parents {
            match collect_lineage_payloads(reader, parent, &memo_seen) {
                Ok(lineage) => batch.extend(lineage),
                // The branch's own history cannot be read there: the side Blocks on top of it are not judged.
                Err(_) => {
                    return Ok(AdvanceVerdict::Sound { confirmed });
                }
            }
        }
        let mut memo = LineageStateMemo::new();
        judge_batch(reader, &mut judging, &side, batch, &mut memo);
    }
    if let Some(error) = judging.read_error {
        return Err(error);
    }
    if let Some(failure) = judging.failure {
        return Ok(AdvanceVerdict::Fails(failure));
    }
    confirmed.extend(judging.confirmed);
    Ok(AdvanceVerdict::Sound { confirmed })
}

#[cfg(test)]
mod tests;

/// **0.71.0 Series 3c, for `merge`:** a merge that takes history from a **received** branch (`from_ref` is `remotes/…`) is refused, **before anything is written**, when a Block `from_ref` reaches that `into_ref`
/// does not, with its Patches, fails what `verify` checks: it would seal a Block on top of it, and `verify` would then fail. The refusal is `delivered-history-fails-verify` and names the way that still reads
/// the files. Any other `from_ref` passes. **The caller is the CLI's `merge`, which holds the active lock** (this lives in the exchange subsystem, which `merge` may not reach; the CLI reaches it).
/// **Only that refusal is raised here:** a ref that does not resolve, an object that cannot be read, is left for the merge, which names it in its own words and order.
///
/// # Errors
/// The refusal above.
pub fn refuse_a_received_branch_that_fails_verify(
    layout: &RepositoryLayout,
    from_ref: &str,
    into_ref: &str,
) -> Result<()> {
    if !from_ref.starts_with("remotes/") {
        return Ok(());
    }
    let judged = || -> prikk_error::Result<Option<DeliveredFailure>> {
        let object_store = crate::object_store::ObjectReadSnapshot::open(layout)?;
        let from_tip = crate::ref_resolution::resolve_point(
            layout,
            from_ref,
            crate::ref_resolution::ReceivedRefs::Read,
        )?
        .block_id;
        let into_tip = crate::ref_resolution::resolve_point(
            layout,
            into_ref,
            crate::ref_resolution::ReceivedRefs::Read,
        )?
        .block_id;
        Ok(
            match verify_advance(layout, &object_store, &[], Some(into_tip), from_tip)? {
                AdvanceVerdict::Fails(failure) => Some(failure),
                _ => None,
            },
        )
    };
    let Ok(Some(failure)) = judged() else {
        return Ok(());
    };
    Err(prikk_error::PrikkError::Refusal {
        kind: prikk_error::RefusalKind::Named {
            id: super::adopt::DELIVERED_HISTORY_FAILS_VERIFY,
        },
        message: format!(
            "merge refused: {} {} of {from_ref}'s history fails `prikk verify`: {}; nothing was written. A merge would seal on top of it, and `prikk verify` would then fail. \
             The received branch itself is kept and is read as it is: `prikk extract --ref {from_ref} <dir>` writes its files and `prikk cat --ref {from_ref} --path <file>` one of them; \
             `prikk received remove {from_ref}` takes the pointer",
            failure.object_type, failure.object_id, failure.reason
        ),
    })
}

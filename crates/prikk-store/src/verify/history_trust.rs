//! 0.65.0 Series 3, rule 3: **does the repository trust everything behind this RefState?** (`branch reopen`'s precondition.)
//!
//! One function of one RefState: it judges every Block, RefState and RefUpdate a branch's RefState reaches with [`PublicationTrustVerifier`], the verifier
//! `verify` itself uses (not a copy of it), so a branch this refuses is a branch `verify` would report. **A retired signer passes** (a retirement keeps what the
//! key signed before it), **and a removed signer's work anywhere in the history refuses**, a middle block's as much as the tip's (Series 2, columns 3 and 4).
//!
//! What it reads is exactly what `verify` reads for the same branch: the chain of RefStates through `previous_ref_state_id`, each RefState's RefUpdate in the
//! ref's own log, and every Block reachable from any of those RefStates' targets. It is a function of the RefState alone, so a cache keyed by it can go behind it
//! later without changing a caller. It reads each Block once, so it is linear in the history: on a 10,000-block branch `branch reopen` takes
//! one to two seconds (measured, release build). 0.65.0 read the whole ancestry once for every RefState and took five to six minutes there.

use std::collections::{BTreeMap, BTreeSet};

use prikk_error::{PrikkError, Result};
use prikk_object::{
    ObjectEnvelope, ObjectId, ObjectType, RefKind, RefStatePayload, RefUpdatePayload,
};

use super::trust::PublicationTrustVerifier;
use crate::foundation::layout::RepositoryLayout;
use crate::object_store::ObjectReader;
use crate::refs::RefStore;
use crate::trust::{PublicationTrustIssue, SIGNED_AFTER_RETIREMENT_CODE};

/// What the first record the repository does not trust came to, and how many there were.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct HistoryTrustFinding {
    /// The first issue, in `verify`'s own words and code (`PRIKK-TRUST-PUBLICATION-UNTRUSTED` for a removed signer).
    pub first: PublicationTrustIssue,
    /// How many issues the walk found in all.
    pub issue_count: usize,
    /// How many records the walk judged.
    pub checked_records: usize,
    /// **The newest block on the branch's mainline whose whole history this repository trusts** (0.65.0): the walk starts at the tip and follows its one parent,
    /// or a merge block's `mainline_parent_id`, and stops at the first block that is not itself untrusted and has no untrusted block among its ancestors (the
    /// whole parent graph, not the mainline only). `None` when the walk reaches the root without one, or when the tip's own history cannot be walked. It is the
    /// block a branch made to leave the untrusted work behind can start from (`branch create --from`). Judged from the verdicts of the walk above, with no new read.
    pub newest_trusted_block: Option<ObjectId>,
}

/// What the walk keeps of each Block it judges: whether the repository trusts it, and its parents (all of them, and the mainline one a merge names).
struct JudgedBlock {
    trusted: bool,
    parents: Vec<ObjectId>,
    mainline: Option<Option<ObjectId>>,
}

/// The newest block on the mainline from `tip` that is trusted and has no untrusted ancestor (the whole parent graph).
fn newest_trusted_on_mainline(
    judged: &BTreeMap<ObjectId, JudgedBlock>,
    tip: ObjectId,
) -> Option<ObjectId> {
    // `tainted[b]`: b is untrusted, or some ancestor of b is. Iterative post-order over the parent graph; each block is settled once.
    let mut tainted: BTreeMap<ObjectId, bool> = BTreeMap::new();
    let mut stack: Vec<(ObjectId, bool)> = vec![(tip, false)];
    while let Some((id, expanded)) = stack.pop() {
        if tainted.contains_key(&id) {
            continue;
        }
        let block = judged.get(&id)?;
        if expanded {
            let mut bad = !block.trusted;
            for parent in &block.parents {
                bad = bad || tainted.get(parent).copied().unwrap_or(true);
            }
            tainted.insert(id, bad);
        } else {
            stack.push((id, true));
            for parent in &block.parents {
                if !tainted.contains_key(parent) {
                    stack.push((*parent, false));
                }
            }
        }
    }
    let mut current = tip;
    let mut seen = BTreeSet::new();
    loop {
        if !seen.insert(current) {
            return None;
        }
        if !tainted.get(&current).copied().unwrap_or(true) {
            return Some(current);
        }
        match judged.get(&current)?.mainline {
            Some(Some(parent)) => current = parent,
            _ => return None,
        }
    }
}

impl HistoryTrustFinding {
    /// 0.66.0 (owner ruling Q6): **the ways out, chosen by the first finding's kind**: a removed signer can be added back and retired; a
    /// retirement is not undone; a record with no signature, or with one that does not verify, is not mended by any change of keys.
    /// `branch` is the branch to leave behind, `again` is what to run once the repository trusts its history.
    #[must_use]
    pub fn ways_out(&self, branch: &str, again: &str) -> String {
        let start_over = match self.newest_trusted_block {
            Some(block) => format!(
                "leave {branch} closed and start a new branch from {block}, the newest block of {branch} whose whole history this repository trusts: \
                 `prikk branch create heads/<new> --from {block}`"
            ),
            None => {
                format!("leave {branch} closed: no block of {branch} is free of that work")
            }
        };
        let unsigned = self.first.subject.as_ref().is_some_and(|subject| {
            subject
                .findings
                .iter()
                .all(|finding| finding.outcome == "unsigned")
        });
        match self.first.code {
            "PRIKK-TRUST-PUBLICATION-UNTRUSTED" if unsigned => format!(
                "the record carries no maintainer signature, so no change of keys makes it count: restore `.prikk/` from a sound copy, or \
                 {start_over}"
            ),
            "PRIKK-TRUST-PUBLICATION-UNTRUSTED" => format!(
                "if the key was removed by mistake, or its holder simply left, add it back (`prikk trust maintainer add`) and `prikk trust \
                 maintainer retire` it, which keeps what it signed and refuses what it signs next, then {again}; if the key was \
                 compromised, {start_over}"
            ),
            SIGNED_AFTER_RETIREMENT_CODE => format!(
                "a retirement is not undone, so no change of keys makes that work count: {start_over}"
            ),
            "PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE" => format!(
                "a signature that does not verify means the record was damaged or altered, and no change of keys mends it: restore \
                 `.prikk/` from a sound copy, or {start_over}"
            ),
            _ => "run `prikk verify`, which says what it found and the way out".to_string(),
        }
    }
}

/// Judge the whole history behind `ref_state_id` (a branch's RefState). `Ok(Ok(count))` is the number of records judged, all trusted; `Ok(Err(finding))` is a
/// history the repository does not trust (nothing is written either way); `Err` is a read that failed, which is neither.
///
/// # Errors
/// Returns an error when an object behind the RefState cannot be read or decoded, or when the RefState is not a branch's.
pub fn ensure_history_trusted(
    layout: &RepositoryLayout,
    object_store: &impl ObjectReader,
    ref_state_id: ObjectId,
) -> Result<std::result::Result<usize, HistoryTrustFinding>> {
    let mut verifier = PublicationTrustVerifier::new(layout);
    // `verify` checks the chain once, whether or not any signed object is ever judged.
    verifier.check_chain();

    // The RefState chain, newest first, and every target it names.
    let mut chain: Vec<(ObjectId, ObjectEnvelope)> = Vec::new();
    let mut roots: BTreeSet<ObjectId> = BTreeSet::new();
    let mut ref_name: Option<String> = None;
    // The newest RefState's target: the tip block the mainline walk starts from.
    let mut tip: Option<ObjectId> = None;
    // The RefState ids seen so far: a repeat is a cycle, and ends the walk at its first recurrence (not after a bound's worth of envelopes in memory).
    let mut in_chain: BTreeSet<ObjectId> = BTreeSet::new();
    let mut next = Some(ref_state_id);
    while let Some(id) = next {
        if !in_chain.insert(id) {
            return Err(PrikkError::Integrity(format!(
                "RefState chain behind {ref_state_id} does not end: {id} repeats"
            )));
        }
        let envelope = object_store
            .read_typed(id, ObjectType::RefState)?
            .ok_or_else(|| PrikkError::Integrity(format!("missing RefState {id}")))?;
        let payload = RefStatePayload::decode_canonical(
            &envelope.canonical_payload,
            envelope.schema_version,
        )?;
        if payload.kind != RefKind::Branch {
            return Err(PrikkError::Integrity(format!(
                "RefState {id} is not a branch's, so its history is not judged here"
            )));
        }
        match &ref_name {
            None => ref_name = Some(payload.ref_name.clone()),
            Some(name) if *name != payload.ref_name => {
                return Err(PrikkError::Integrity(format!(
                    "RefState {id} names {}, not {name}",
                    payload.ref_name
                )));
            }
            Some(_) => {}
        }
        if tip.is_none() {
            tip = Some(payload.target_object_id);
        }
        roots.insert(payload.target_object_id);
        next = payload.previous_ref_state_id;
        chain.push((id, envelope));
    }
    let Some(ref_name) = ref_name else {
        return Err(PrikkError::Integrity("no RefState to judge".to_string()));
    };

    for (_, envelope) in &chain {
        verifier.verify(envelope)?;
    }

    // Each RefUpdate of this ref's own log that publishes a RefState of the chain.
    let replay = RefStore::new(layout.clone()).replay_log(&ref_name)?;
    for record in &replay.records {
        let update = RefUpdatePayload::decode_canonical(&record.envelope.canonical_payload)?;
        if in_chain.contains(&update.new_ref_state_id) {
            verifier.verify(&record.envelope)?;
        }
    }

    // Every Block any of those RefStates reached, **each read once**: one set across the roots. The order of judgement, and so of the findings,
    // is root by root, the Blocks that root adds in id order.
    let mut judged: BTreeMap<ObjectId, JudgedBlock> = BTreeMap::new();
    let mut walked: BTreeSet<ObjectId> = BTreeSet::new();
    for root in roots {
        let mut added = BTreeMap::new();
        crate::merge::evidence::walk_ancestors(
            object_store,
            root,
            |id| walked.insert(id),
            |id, envelope, payload| {
                added.insert(id, (envelope, payload));
            },
        )?;
        for (block_id, (envelope, payload)) in added {
            let trusted = verifier.verify(&envelope)?.is_some();
            judged.insert(
                block_id,
                JudgedBlock {
                    trusted,
                    parents: payload.parent_block_ids.clone(),
                    mainline: crate::merge::evidence::mainline_or_sole_parent(&payload),
                },
            );
        }
    }

    let checked_records = verifier.checked_records;
    let issue_count = verifier.issues.len();
    match verifier.issues.into_iter().next() {
        None => Ok(Ok(checked_records)),
        Some(first) => {
            let newest_trusted_block = tip.and_then(|tip| newest_trusted_on_mainline(&judged, tip));
            Ok(Err(HistoryTrustFinding {
                first,
                issue_count,
                checked_records,
                newest_trusted_block,
            }))
        }
    }
}

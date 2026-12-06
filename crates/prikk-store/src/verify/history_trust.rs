//! 0.65.0 Series 3, rule 3: **does the repository trust everything behind this RefState?** (`branch reopen`'s precondition.)
//!
//! One function of one RefState: it judges every Block, RefState and RefUpdate a branch's RefState reaches with [`PublicationTrustVerifier`], the verifier
//! `verify` itself uses (not a copy of it), so a branch this refuses is a branch `verify` would report. **A retired signer passes** (a retirement keeps what the
//! key signed before it), **and a removed signer's work anywhere in the history refuses**, a middle block's as much as the tip's (Series 2, columns 3 and 4).
//!
//! What it reads is exactly what `verify` reads for the same branch: the chain of RefStates through `previous_ref_state_id`, each RefState's RefUpdate in the
//! ref's own log, and every Block reachable from any of those RefStates' targets. It is a function of the RefState alone, so a cache keyed by it can go behind it
//! later without changing a caller. It costs about 28 microseconds a record (Series 2, part 2) and is meant for rare commands.

use std::collections::BTreeSet;

use prikk_error::{PrikkError, Result};
use prikk_object::{
    ObjectEnvelope, ObjectId, ObjectType, RefKind, RefStatePayload, RefUpdatePayload,
};

use super::trust::PublicationTrustVerifier;
use crate::foundation::layout::RepositoryLayout;
use crate::object_store::ObjectReader;
use crate::refs::RefStore;
use crate::trust::PublicationTrustIssue;

/// What the first record the repository does not trust came to, and how many there were.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryTrustFinding {
    /// The first issue, in `verify`'s own words and code (`PRIKK-TRUST-PUBLICATION-UNTRUSTED` for a removed signer).
    pub first: PublicationTrustIssue,
    /// How many issues the walk found in all.
    pub issue_count: usize,
    /// How many records the walk judged.
    pub checked_records: usize,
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
    let mut next = Some(ref_state_id);
    while let Some(id) = next {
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
        roots.insert(payload.target_object_id);
        next = payload.previous_ref_state_id;
        chain.push((id, envelope));
        if chain.len() > MAX_CHAIN {
            return Err(PrikkError::Integrity(format!(
                "RefState chain behind {ref_state_id} does not end"
            )));
        }
    }
    let Some(ref_name) = ref_name else {
        return Err(PrikkError::Integrity("no RefState to judge".to_string()));
    };

    for (_, envelope) in &chain {
        verifier.verify(envelope)?;
    }

    // Each RefUpdate of this ref's own log that publishes a RefState of the chain.
    let in_chain: BTreeSet<ObjectId> = chain.iter().map(|(id, _)| *id).collect();
    let replay = RefStore::new(layout.clone()).replay_log(&ref_name)?;
    for record in &replay.records {
        let update = RefUpdatePayload::decode_canonical(&record.envelope.canonical_payload)?;
        if in_chain.contains(&update.new_ref_state_id) {
            verifier.verify(&record.envelope)?;
        }
    }

    // Every Block any of those RefStates reached, each once.
    let mut judged: BTreeSet<ObjectId> = BTreeSet::new();
    for root in roots {
        for block_id in crate::merge::evidence::ancestors_inclusive(object_store, root)?.into_keys()
        {
            if !judged.insert(block_id) {
                continue;
            }
            let envelope = object_store
                .read_typed(block_id, ObjectType::Block)?
                .ok_or_else(|| PrikkError::Integrity(format!("missing Block {block_id}")))?;
            verifier.verify(&envelope)?;
        }
    }

    let checked_records = verifier.checked_records;
    let issue_count = verifier.issues.len();
    match verifier.issues.into_iter().next() {
        None => Ok(Ok(checked_records)),
        Some(first) => Ok(Err(HistoryTrustFinding {
            first,
            issue_count,
            checked_records,
        })),
    }
}

/// A bound on the RefState chain's length, so a corrupt cycle ends in an error and not a loop. Content addressing makes a real cycle impossible; this is the
/// belt over that.
const MAX_CHAIN: usize = 100_000_000;

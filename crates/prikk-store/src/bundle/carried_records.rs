//! RFC 154 §6 (0.70.0): the ref-log records a `bundle export --with-ref-log` bundle carries.
//!
//! A record is the sender's own signed `RefUpdate`, one per state of the exported ref. It travels as an object in the bundle's list,
//! which a build before 0.70.0 cannot read (the manifest's scope tag is what refuses it first). The importer **never stores it as an
//! object** (a `RefUpdate` lives inline in a ref log); it is collected here while the frames are read, checked here, and kept for the
//! adopting import to republish unchanged.
//!
//! What this file decides is structural and needs no repository and no key: that records appear only in a bundle whose scope says so,
//! that each names this bundle's ref and a state the bundle carries, that no state has two, and that every field a record shares with
//! its own `RefState` agrees (`validate_coherent_publication`'s own test, applied to every record before anything is written). Who
//! signed a record, and whether this repository counts that key, is the adopting import's question (Part 2), not this file's.

use std::collections::{BTreeMap, BTreeSet};

use prikk_error::{PrikkError, Result};
use prikk_object::{ObjectEnvelope, ObjectId, ObjectType, RefUpdatePayload};

use super::{BundleScope, ClosureMetadata};

/// One carried record, decoded once.
#[derive(Debug, Clone)]
pub(crate) struct CarriedRecord {
    /// The record as the sender signed it, kept to be republished unchanged.
    pub(crate) envelope: ObjectEnvelope,
    /// Its decoded payload.
    pub(crate) update: RefUpdatePayload,
}

/// Take one `RefUpdate` frame while the object list is read. A record in a bundle whose scope does not carry them is refused whole
/// (and so is one in a bundle with no manifest, whose scope is `single-ref` by silence).
pub(super) fn collect(
    envelope: ObjectEnvelope,
    scope: Option<BundleScope>,
    records: &mut Vec<CarriedRecord>,
) -> Result<()> {
    if !scope.is_some_and(BundleScope::carries_ref_log_records) {
        return Err(PrikkError::MalformedData(
            "bundle carries a ref-log record (a RefUpdate) but its manifest does not declare the scope that carries them \
             (single-ref-with-ref-log) -- refusing the whole bundle"
                .to_string(),
        ));
    }
    let update = RefUpdatePayload::decode_canonical(&envelope.canonical_payload)?;
    records.push(CarriedRecord { envelope, update });
    Ok(())
}

/// Every record of the bundle against the bundle's own `RefState`s, before anything is written. See the module doc.
pub(super) fn validate(
    records: &[CarriedRecord],
    origin_ref_name: &str,
    membership: &BTreeMap<ObjectId, ObjectType>,
    closure_by_id: &BTreeMap<ObjectId, ClosureMetadata>,
) -> Result<()> {
    let mut seen: BTreeSet<ObjectId> = BTreeSet::new();
    for record in records {
        let update = &record.update;
        let state_id = update.new_ref_state_id;
        if record.envelope.signatures.is_empty() {
            return Err(PrikkError::MalformedData(format!(
                "bundle's ref-log record for RefState {state_id} carries no signature -- refusing the whole bundle"
            )));
        }
        if update.ref_name != origin_ref_name {
            return Err(PrikkError::MalformedData(format!(
                "bundle's ref-log record for RefState {state_id} names ref {}, but the bundle's ref is {origin_ref_name} -- \
                 refusing the whole bundle",
                update.ref_name
            )));
        }
        let state = match (membership.get(&state_id), closure_by_id.get(&state_id)) {
            (Some(ObjectType::RefState), Some(state)) => state,
            _ => {
                return Err(PrikkError::MalformedData(format!(
                    "bundle's ref-log record names RefState {state_id}, which the bundle does not carry -- refusing the whole bundle"
                )));
            }
        };
        if !seen.insert(state_id) {
            return Err(PrikkError::MalformedData(format!(
                "bundle carries two ref-log records for RefState {state_id} -- refusing the whole bundle"
            )));
        }
        disagree(
            state_id,
            "old_ref_state_id",
            update.old_ref_state_id.map(|id| id.to_string()),
            state.previous_ref_state_id.map(|id| id.to_string()),
        )?;
        disagree(
            state_id,
            "new_target_object_id",
            Some(update.new_target_object_id.to_string()),
            state.target_object_id.map(|id| id.to_string()),
        )?;
        disagree(
            state_id,
            "update_seq",
            Some(update.update_seq.to_string()),
            state.update_seq.map(|seq| seq.to_string()),
        )?;
        disagree(
            state_id,
            "created_at",
            Some(update.created_at.to_string()),
            Some("0".to_string()),
        )?;
    }
    Ok(())
}

fn disagree(
    state_id: ObjectId,
    field: &str,
    record: Option<String>,
    state: Option<String>,
) -> Result<()> {
    if record == state {
        return Ok(());
    }
    let say = |value: Option<String>| value.unwrap_or_else(|| "none".to_string());
    Err(PrikkError::MalformedData(format!(
        "bundle's ref-log record for RefState {state_id} says {field} {}, but the RefState says {} -- refusing the whole bundle",
        say(record),
        say(state)
    )))
}

/// The export's half: this repository's own record for each of `state_ids` (the exported chain, tip first), read from the ref's log.
/// A state with no record, or with two, refuses the export: the sender is then itself mid-publication (or damaged), and `prikk ref
/// complete <ref>` on **this** repository (which holds the key) is the way, then export again. Records the log holds for states
/// outside the chain are not carried.
pub(super) fn collect_for_export(
    ref_store: &crate::refs::RefStore,
    ref_name: &str,
    state_ids: &[ObjectId],
) -> Result<Vec<ObjectEnvelope>> {
    let replay = ref_store.replay_log(ref_name)?;
    if replay.has_item_failure() {
        return Err(PrikkError::Precondition(format!(
            "{ref_name}'s ref log has a damaged record, so its records cannot be carried; no repair removes a damaged record from the middle of the log. \
             The export without `--with-ref-log` does not read the log and works over it"
        )));
    }
    let mut by_state: BTreeMap<ObjectId, Vec<ObjectEnvelope>> = BTreeMap::new();
    for record in replay.records {
        let update = RefUpdatePayload::decode_canonical(&record.envelope.canonical_payload)?;
        by_state
            .entry(update.new_ref_state_id)
            .or_default()
            .push(record.envelope);
    }
    let mut records = Vec::with_capacity(state_ids.len());
    for state_id in state_ids {
        match by_state.remove(state_id) {
            Some(mut found) if found.len() == 1 => records.extend(found.pop()),
            Some(found) => {
                return Err(PrikkError::Precondition(format!(
                    "{ref_name}'s ref log holds {} records for RefState {state_id}, and a bundle carries exactly one: `prikk verify` says why",
                    found.len()
                )));
            }
            None => {
                return Err(PrikkError::Precondition(format!(
                    "{ref_name}'s ref log holds no record for RefState {state_id}, so a bundle with its records cannot be made: \
                     the interrupted publication is finished this way: {}; then export again. The export without `--with-ref-log` does not read the log and works now",
                    crate::ref_completion::complete_publication_step(ref_name, Some(*state_id))
                )));
            }
        }
    }
    Ok(records)
}

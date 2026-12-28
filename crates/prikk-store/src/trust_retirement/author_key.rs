//! **The verbs of retiring an AUTHOR key** (RFC 175 §3; 0.72.0 Series 3): `prikk trust author retire --key-id ID [--reason TEXT] [--plan-only]`, and the count of pending work an archive carries under a
//! retired key. They live with the other trust verbs (`trust_retirement`): they take the locks every trust verb takes, count against the refs and the pending set, and append the chain's record.
//! **What a retired key does to a patch's outcome, and the refusal of `commit` and `rollback-draft`, are in [`crate::author::author_retirement`]**, which reads the chain only, so that the
//! readers (`show`, `status`, `sync pending`) and the writers that author do not depend on the verbs.

use std::collections::{BTreeMap, BTreeSet};

use prikk_error::{PrikkError, Result};
use prikk_object::{ObjectEnvelope, ObjectId, ObjectType, SignerRole};

use crate::author::author_key_index::lookup_author_key_entries;
use crate::author::author_retirement::{RetirementJudge, Standing};
use crate::foundation::layout::{DEFAULT_ACTIVE_NAME, LockableContainer, RepositoryLayout};
use crate::lock::{ActiveLock, acquire_container_locks};
use crate::object_store::{ObjectReadSnapshot, ObjectReader};
use crate::trust::{ActionRefusal, append_transition, check_action};
use crate::trust_chain::derive::derive_trust_set;
use crate::trust_chain::point_reach::patches_named_under;
use crate::trust_chain::{TransitionAction, TrustPoint};

/// The AUTHOR key id an envelope names, if it has an AUTHOR signature.
fn author_key_id(envelope: &ObjectEnvelope) -> Option<&str> {
    envelope
        .signatures
        .iter()
        .find(|signature| signature.signer_role == SignerRole::Author)
        .map(|signature| signature.key_id.as_str())
}

/// What a retirement would do to the patches under one key, counted. **The numbers `--plan-only` prints and the run prints again** (each is a count of patches *under the key*).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AuthorRetirementPlan {
    /// The AUTHOR key id.
    pub key_id: String,
    /// The refs the point is taken from (every local ref: heads, closed ones and tags), in the order the point holds them.
    pub point_refs: Vec<String>,
    /// Patches under the key on a local branch now: they stay `sound`.
    pub stay_sound: usize,
    /// Patches under the key that are queued (committed, not sealed): they will read `retired`.
    pub queued: usize,
    /// Patches under the key that are pending (accepted, not sealed): they will read `retired`.
    pub pending: usize,
    /// Patches under the key that a received ref reaches and no local ref does: they will read `retired`.
    pub received: usize,
}

/// What `trust author retire` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AuthorRetirementOutcome {
    /// One `RetireAuthor` record was appended.
    Retired,
    /// The key was retired already: nothing was written.
    NothingToDo,
}

/// What `trust author retire` returns.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AuthorRetirementDone {
    /// What was written.
    pub outcome: AuthorRetirementOutcome,
    /// The counts, as `--plan-only` gives them (for `NothingToDo`, counted now against the key's own point).
    pub plan: AuthorRetirementPlan,
    /// The trust tip after the record (the hash of the record just written), or the tip as it stands for `NothingToDo`.
    pub trust_tip: String,
}

fn needs_format_12(layout: &RepositoryLayout) -> PrikkError {
    PrikkError::Precondition(format!(
        "retiring an AUTHOR key needs repository format 12, and this repository is format {}: `prikk format upgrade --to 12` moves it there. **Every program that opens this repository with a prikk older than 0.72.0 is refused from then on** (`unsupported format version: 12`), and there is no way back. Nothing was written",
        layout.format().number()
    ))
}

fn require_format_12(layout: &RepositoryLayout) -> Result<()> {
    layout.require_current_format()?;
    if layout.format().admits_author_retirement() {
        Ok(())
    } else {
        Err(needs_format_12(layout))
    }
}

/// The key must be one this repository recorded (a typed id that matches nothing would otherwise make a record that retires nothing).
fn require_a_recorded_author_key(layout: &RepositoryLayout, key_id: &str) -> Result<()> {
    if lookup_author_key_entries(layout, key_id)?.is_empty() {
        return Err(PrikkError::Precondition(format!(
            "no AUTHOR key {key_id} is recorded in this repository: `prikk trust author list` shows the ids that are. Nothing was written"
        )));
    }
    Ok(())
}

/// Count the patches under `key_id` by where they stand against `point` (see [`AuthorRetirementPlan`]).
fn count(
    layout: &RepositoryLayout,
    key_id: &str,
    point: &TrustPoint,
) -> Result<AuthorRetirementPlan> {
    let store = ObjectReadSnapshot::open(layout)?;
    let on_a_branch = patches_named_under(&store, point)?;
    let mut plan = AuthorRetirementPlan {
        key_id: key_id.to_string(),
        point_refs: point
            .refs
            .iter()
            .map(|entry| entry.ref_name.clone())
            .collect(),
        stay_sound: 0,
        queued: 0,
        pending: 0,
        received: 0,
    };
    // Queued: the records of every active session's WAL.
    let mut queued: BTreeSet<ObjectId> = BTreeSet::new();
    for name in layout.active_session_names()? {
        let Ok(replay) = crate::wal::Wal::for_layout(layout, &name).replay() else {
            continue;
        };
        for record in &replay.records {
            if author_key_id(&record.envelope) == Some(key_id) {
                queued.insert(record.envelope.object_id());
            }
        }
    }
    let pending: BTreeSet<ObjectId> = crate::patch_set_digest::patch_ids_pending(layout)?
        .into_iter()
        .collect();
    // Received: what a received ref's blocks name.
    let mut received: BTreeSet<ObjectId> = BTreeSet::new();
    for pointer in crate::refs::RefStore::new(layout.clone()).list_ref_pointers()? {
        if pointer.ref_name.starts_with("remotes/") {
            received.extend(crate::patch_set_digest::reachable_patch_ids_from_ref_state(
                &store,
                &pointer.ref_name,
                pointer.ref_state_id,
            )?);
        }
    }
    for patch_id in crate::patch_set_digest::all_held_patch_ids(layout)? {
        let Some(envelope) = store.read_typed(patch_id, ObjectType::Patch)? else {
            continue;
        };
        if author_key_id(&envelope) != Some(key_id) {
            continue;
        }
        if on_a_branch.contains(&patch_id) {
            plan.stay_sound += 1;
        } else if pending.contains(&patch_id) {
            plan.pending += 1;
        } else if received.contains(&patch_id) {
            plan.received += 1;
        }
    }
    // A queued patch is in the WAL and in no block: counted from the WAL (a patch already sealed from it is in a block, and counted above).
    plan.queued = queued
        .iter()
        .filter(|patch_id| !on_a_branch.contains(patch_id))
        .count();
    Ok(plan)
}

/// **What retiring `key_id` would do**, counted, writing nothing (`trust author retire --plan-only`). The point is every local ref's tip now.
///
/// # Errors
/// [`PrikkError::Precondition`] for a repository of a format below 12 (naming `prikk format upgrade --to 12` and what it does to an older prikk), and for an id no AUTHOR key is recorded
/// under; the store's own errors for a container that cannot be read or a defective chain.
pub fn plan_author_retirement(
    layout: &RepositoryLayout,
    key_id: &str,
) -> Result<AuthorRetirementPlan> {
    require_format_12(layout)?;
    require_a_recorded_author_key(layout, key_id)?;
    let derived = derive_trust_set(layout)?;
    let point = match derived
        .retired_authors
        .iter()
        .find(|gone| gone.key_id == key_id)
    {
        Some(gone) => gone.point.clone(),
        None => crate::trust_retirement::current_point(layout)?,
    };
    count(layout, key_id, &point)
}

/// `trust author retire --key-id K [--reason TEXT]`: **one unsigned `RetireAuthor` record**, the point every local ref's tip. Reads no seed.
///
/// Before any write: format 12; the id has a recorded AUTHOR key here; a reason that is allowed; the chain derives and has no torn tail. **A key retired already is *nothing to do***
/// (nothing is written, and a repeat after a stop between the append and its witness finds the record and writes nothing twice).
///
/// # Errors
/// As [`plan_author_retirement`], and a reason that is not allowed, an incomplete publication, a lock, a torn or damaged chain.
pub fn retire_author_key(
    layout: &RepositoryLayout,
    key_id: &str,
    reason: Option<&str>,
) -> Result<AuthorRetirementDone> {
    require_format_12(layout)?;
    if let Some(text) = reason {
        crate::trust_chain::check_reason(text)
            .map_err(|err| PrikkError::Precondition(format!("{err}. Nothing was written")))?;
    }
    require_a_recorded_author_key(layout, key_id)?;
    let _active_lock = ActiveLock::acquire_for_write(layout, DEFAULT_ACTIVE_NAME)?;
    let _trust_policy_lock = acquire_container_locks(layout, &[LockableContainer::TrustPolicy])?;
    crate::refs::ensure_no_incomplete_publication(layout)?;
    let derived = derive_trust_set(layout)?;
    if let Some(gone) = derived
        .retired_authors
        .iter()
        .find(|gone| gone.key_id == key_id)
    {
        return Ok(AuthorRetirementDone {
            outcome: AuthorRetirementOutcome::NothingToDo,
            plan: count(layout, key_id, &gone.point)?,
            trust_tip: prikk_hash::to_hex(&derived.trust_tip),
        });
    }
    let point = crate::trust_retirement::current_point(layout)?;
    let plan = count(layout, key_id, &point)?;
    let action = TransitionAction::RetireAuthor {
        key_id: key_id.to_string(),
        point,
        reason: reason.map(str::to_string),
    };
    check_action(&derived, &action).map_err(ActionRefusal::into_verb_error)?;
    append_transition(layout, &derived, action)?;
    let after = derive_trust_set(layout)?;
    Ok(AuthorRetirementDone {
        outcome: AuthorRetirementOutcome::Retired,
        plan,
        trust_tip: prikk_hash::to_hex(&after.trust_tip),
    })
}

/// **Pending patches (accepted, not sealed) under a retired AUTHOR key, per key id**: what `archive export` carries and a repository made from the archive will call `sound` unless it is given
/// this repository's trust record first. Empty for a repository of a format below 12 and where nothing is retired; ids in order.
///
/// # Errors
/// The trust chain's own errors; an object read that fails.
pub fn pending_patches_under_retired_authors(
    layout: &RepositoryLayout,
) -> Result<Vec<(String, usize)>> {
    let judge = RetirementJudge::open(layout)?;
    if !judge.any_retired() {
        return Ok(Vec::new());
    }
    let store = ObjectReadSnapshot::open(layout)?;
    let mut per_key: BTreeMap<String, usize> = BTreeMap::new();
    for patch_id in crate::patch_set_digest::patch_ids_pending(layout)? {
        let Some(envelope) = store.read_typed(patch_id, ObjectType::Patch)? else {
            continue;
        };
        if let Some(key_id) = author_key_id(&envelope) {
            if judge.reads_retired(key_id, patch_id, Standing::NamedByNoBlock)? {
                *per_key.entry(key_id.to_string()).or_insert(0) += 1;
            }
        }
    }
    Ok(per_key.into_iter().collect())
}

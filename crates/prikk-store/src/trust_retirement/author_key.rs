//! **The verbs of retiring an AUTHOR key** (RFC 175 §3; 0.72.0 Series 3): `prikk trust author retire --key-id ID [--reason TEXT] [--plan-only]`, and the count of pending work an archive carries under a
//! retired key. They live with the other trust verbs (`trust_retirement`): they take the locks every trust verb takes, count against the refs and the pending set, and append the chain's record.
//! **What a retired key does to a patch's outcome, and the refusal of `commit` and `rollback-draft`, are in [`crate::author::author_retirement`]**, which reads the chain only, so that the
//! readers (`show`, `status`, `sync pending`) and the writers that author do not depend on the verbs.

use std::collections::{BTreeMap, BTreeSet};

use prikk_error::{PrikkError, Result};
use prikk_object::{ObjectEnvelope, ObjectId, ObjectType, SignerRole};

use crate::author::author_key_index::lookup_author_key_entries;
use crate::author::author_key_index::patch_author_judged;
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
    /// The public key recorded for the id (64 hex digits): **the key that is retired**.
    pub public_key: String,
    /// The refs the point is taken from (every local ref: heads, closed ones and tags), in the order the point holds them.
    pub point_refs: Vec<String>,
    /// Whether the id or its key is retired here already (the counts are then against that retirement's own point, and nothing would be written).
    pub retired_already: bool,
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

/// **The one public key recorded for `key_id`** (64 hex digits and the bytes): the key a retirement is of. An id nobody recorded is refused (a record that retires nothing), and so is an id
/// bound to two keys (a legacy state `trust author list` shows: one record cannot say which).
fn the_recorded_author_key(
    layout: &RepositoryLayout,
    key_id: &str,
) -> Result<(String, [u8; prikk_crypto::ED25519_KEY_LEN])> {
    let entries = lookup_author_key_entries(layout, key_id)?;
    let Some(first) = entries.first() else {
        return Err(PrikkError::Precondition(format!(
            "no AUTHOR key {key_id} is recorded in this repository: `prikk trust author list` shows the ids that are. Nothing was written"
        )));
    };
    if entries
        .iter()
        .any(|entry| entry.public_key != first.public_key)
    {
        return Err(PrikkError::Precondition(format!(
            "two different keys are recorded for the AUTHOR id {key_id} (`prikk trust author list` shows both), so no one record can say which is retired. Nothing was written"
        )));
    }
    Ok((prikk_hash::to_hex(&first.public_key), first.public_key))
}

/// Count the patches under `key_id` by where they stand against `point` (see [`AuthorRetirementPlan`]).
fn count(
    layout: &RepositoryLayout,
    key_id: &str,
    key_hex: &str,
    point: &TrustPoint,
) -> Result<AuthorRetirementPlan> {
    let store = ObjectReadSnapshot::open(layout)?;
    let on_a_branch = patches_named_under(&store, point)?;
    let mut plan = AuthorRetirementPlan {
        key_id: key_id.to_string(),
        public_key: key_hex.to_string(),
        retired_already: false,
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
    // A patch is under the key when it names the id or the id it names is recorded with this key (read once for each id).
    let mut keys_of: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut under = |envelope: &ObjectEnvelope| -> Result<bool> {
        let Some(named) = author_key_id(envelope) else {
            return Ok(false);
        };
        if named == key_id {
            return Ok(true);
        }
        if !keys_of.contains_key(named) {
            let entries = lookup_author_key_entries(layout, named)?;
            let single = entries.first().and_then(|first| {
                entries
                    .iter()
                    .all(|entry| entry.public_key == first.public_key)
                    .then(|| prikk_hash::to_hex(&first.public_key))
            });
            keys_of.insert(named.to_string(), single);
        }
        Ok(keys_of.get(named).and_then(Option::as_deref) == Some(key_hex))
    };
    // Queued: the records of every active session's WAL.
    let mut queued: BTreeSet<ObjectId> = BTreeSet::new();
    for name in layout.active_session_names()? {
        let Ok(replay) = crate::wal::Wal::for_layout(layout, &name).replay() else {
            continue;
        };
        for record in &replay.records {
            if under(&record.envelope)? {
                queued.insert(record.envelope.object_id());
            }
        }
    }
    let pending: BTreeSet<ObjectId> =
        crate::patch_set_digest::patch_ids_pending_whatever_the_log(layout)?
            .into_iter()
            .collect();
    // Received: what a received ref's blocks name (the received index, not the published refs).
    let mut received: BTreeSet<ObjectId> = BTreeSet::new();
    for pointer in crate::received::list_received_pointers(layout)? {
        received.extend(crate::patch_set_digest::reachable_patch_ids_from_ref_state(
            &store,
            &pointer.ref_name,
            pointer.ref_state_id,
        )?);
    }
    for patch_id in crate::patch_set_digest::all_held_patch_ids(layout)? {
        let Some(envelope) = store.read_typed(patch_id, ObjectType::Patch)? else {
            continue;
        };
        if !under(&envelope)? {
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
    let (key_hex, _) = the_recorded_author_key(layout, key_id)?;
    let derived = derive_trust_set(layout)?;
    let earlier = derived
        .retired_authors
        .iter()
        .find(|gone| gone.key_id == key_id || gone.public_key == key_hex);
    let point = match earlier {
        Some(gone) => gone.point.clone(),
        None => crate::trust_retirement::current_point(layout)?,
    };
    let mut plan = count(layout, key_id, &key_hex, &point)?;
    plan.retired_already = earlier.is_some();
    Ok(plan)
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
    let (key_hex, public_key) = the_recorded_author_key(layout, key_id)?;
    let _active_lock = ActiveLock::acquire_for_write(layout, DEFAULT_ACTIVE_NAME)?;
    let _trust_policy_lock = acquire_container_locks(layout, &[LockableContainer::TrustPolicy])?;
    crate::refs::ensure_no_incomplete_publication(layout)?;
    let derived = derive_trust_set(layout)?;
    // **Nothing to do** when the id or the key is retired already: the record is of the key, so another id of a retired key needs none.
    if let Some(gone) = derived
        .retired_authors
        .iter()
        .find(|gone| gone.key_id == key_id || gone.public_key == key_hex)
    {
        return Ok(AuthorRetirementDone {
            outcome: AuthorRetirementOutcome::NothingToDo,
            plan: {
                let mut plan = count(layout, key_id, &key_hex, &gone.point)?;
                plan.retired_already = true;
                plan
            },
            trust_tip: prikk_hash::to_hex(&derived.trust_tip),
        });
    }
    let point = crate::trust_retirement::current_point(layout)?;
    let plan = count(layout, key_id, &key_hex, &point)?;
    let action = TransitionAction::RetireAuthor {
        key_id: key_id.to_string(),
        public_key,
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
    pending_patches_under_retired_authors_among(layout, None)
}

/// **The patches a landing brings that read `retired`, per key id** (0.73.0, round 3): the patches the new tip's history holds and the old tip's does not (`old_tip` `None`: a branch new here, so all
/// of them), read over `reader`, which may be the delivery and the repository together (`bundle preview --adopt`: nothing is stored yet). `delivered_keys` are the AUTHOR keys the delivery carries; they
/// count beside the recorded ones, as they will after the import. Empty below format 12 and where nothing is retired (no patch is read then).
///
/// # Errors
/// The trust chain's own errors; a read that fails.
pub(crate) fn retired_author_patches_brought(
    layout: &RepositoryLayout,
    reader: &impl ObjectReader,
    delivered_keys: &[crate::author::author_key_index::AuthorKeyEntry],
    new_tip: ObjectId,
    old_tip: Option<ObjectId>,
) -> Result<Vec<(String, usize)>> {
    let judge = RetirementJudge::open(layout)?;
    if !judge.any_retired() {
        return Ok(Vec::new());
    }
    let before: BTreeSet<ObjectId> = match old_tip {
        Some(tip) => crate::patch_set_digest::patch_ids_reachable_from_block(reader, tip)?
            .into_iter()
            .collect(),
        None => BTreeSet::new(),
    };
    let mut per_key: BTreeMap<String, usize> = BTreeMap::new();
    for patch_id in crate::patch_set_digest::patch_ids_reachable_from_block(reader, new_tip)? {
        if before.contains(&patch_id) {
            continue;
        }
        let Some(envelope) = reader.read_typed(patch_id, ObjectType::Patch)? else {
            continue;
        };
        let author = crate::author::author_key_index::patch_author_judged_with(
            &envelope,
            &judge,
            Standing::MayBeNamedByABlock,
            |key_id| {
                let mut entries = lookup_author_key_entries(layout, key_id)?;
                for entry in delivered_keys.iter().filter(|entry| entry.key_id == key_id) {
                    if !entries
                        .iter()
                        .any(|held| held.public_key == entry.public_key)
                    {
                        entries.push(entry.clone());
                    }
                }
                Ok(entries)
            },
        )?;
        if let Some(author) = author {
            if author.outcome == crate::PatchAuthorOutcome::Retired {
                *per_key.entry(author.key_id).or_insert(0) += 1;
            }
        }
    }
    Ok(per_key.into_iter().collect())
}

/// **The tip Block of each local branch, taken before a command** (0.73.0, round 3), so that what the command landed is what the branch reaches after it and did not reach before. Inert (and no
/// ref is read) where nothing is retired, or where a read fails: the line it serves is a disclosure, never a reason to refuse.
#[derive(Debug, Clone, Default)]
pub struct RetiredWorkBaseline {
    tips: Option<BTreeMap<String, ObjectId>>,
}

impl RetiredWorkBaseline {
    /// The tips as they are now.
    #[must_use]
    pub fn take(layout: &RepositoryLayout) -> Self {
        Self {
            tips: Self::read(layout).ok().flatten(),
        }
    }

    fn read(layout: &RepositoryLayout) -> Result<Option<BTreeMap<String, ObjectId>>> {
        if !RetirementJudge::open(layout)?.any_retired() {
            return Ok(None);
        }
        let snapshot = ObjectReadSnapshot::open(layout)?;
        let mut tips = BTreeMap::new();
        for pointer in crate::RefStore::new(layout.clone()).list_ref_pointers()? {
            if !pointer.ref_name.starts_with("heads/") {
                continue;
            }
            if let Ok(tip) = crate::patch_set_digest::tip_block_of(&snapshot, pointer.ref_state_id)
            {
                tips.insert(pointer.ref_name, tip);
            }
        }
        Ok(Some(tips))
    }
}

/// **The patches that `ref_name` reaches now and did not reach at `baseline`, that read `retired`, per key id** (0.73.0, round 3): what `sync seal` and an adopting import just landed. Work
/// that was on the branch already is not counted again, so a later seal that brings none says nothing.
///
/// # Errors
/// The trust chain's own errors; a read that fails.
pub fn retired_author_patches_landed(
    layout: &RepositoryLayout,
    ref_name: &str,
    baseline: &RetiredWorkBaseline,
) -> Result<Vec<(String, usize)>> {
    let Some(tips) = &baseline.tips else {
        return Ok(Vec::new());
    };
    if ref_name.starts_with("remotes/") {
        return Ok(Vec::new());
    }
    let snapshot = ObjectReadSnapshot::open(layout)?;
    let Some(state) = crate::RefStore::new(layout.clone()).read_current_ref_state_id(ref_name)?
    else {
        return Ok(Vec::new());
    };
    let new_tip = crate::patch_set_digest::tip_block_of(&snapshot, state)?;
    retired_author_patches_brought(layout, &snapshot, &[], new_tip, tips.get(ref_name).copied())
}

/// The same count **restricted to the patches named** (`Some`): `sync accept` asks it of the patches the artifact carried, so that the line it prints counts what arrived and is pending
/// here, not every retired key's work the repository holds. A patch named that is not pending (a branch holds it, or it was taken back) counts for nothing. `None` is every pending patch.
///
/// # Errors
/// The trust chain's own errors; an object read that fails.
pub fn pending_patches_under_retired_authors_among(
    layout: &RepositoryLayout,
    only: Option<&BTreeSet<ObjectId>>,
) -> Result<Vec<(String, usize)>> {
    let judge = RetirementJudge::open(layout)?;
    if !judge.any_retired() {
        return Ok(Vec::new());
    }
    let store = ObjectReadSnapshot::open(layout)?;
    let mut per_key: BTreeMap<String, usize> = BTreeMap::new();
    for patch_id in crate::patch_set_digest::patch_ids_pending(layout)? {
        if only.is_some_and(|only| !only.contains(&patch_id)) {
            continue;
        }
        let Some(envelope) = store.read_typed(patch_id, ObjectType::Patch)? else {
            continue;
        };
        // Pending is named by no held block, so no walk is needed (`Standing::NamedByNoBlock`).
        if let Some(author) =
            patch_author_judged(layout, &envelope, &judge, Standing::NamedByNoBlock)?
        {
            if author.outcome == crate::PatchAuthorOutcome::Retired {
                *per_key.entry(author.key_id).or_insert(0) += 1;
            }
        }
    }
    Ok(per_key.into_iter().collect())
}

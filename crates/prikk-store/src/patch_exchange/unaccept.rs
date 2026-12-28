//! **`prikk sync unaccept <patch-id>…`** (0.72.0, repository format 12; RFC 175 §3): take accepted, unsealed work back, **exactly the patches that were named, or nothing**.
//!
//! **The unit is the claim, and the rule is one:** the ids given together must be *all* the patches of every claim that holds any of them, and of every pending claim that builds on
//! those (a claim whose `parent_block_ids` name a block one of them recognizes), and of every claim that holds any patch of these. Else the command refuses, writes nothing, and says
//! **what is missing and why** (the same claim; another claim that holds one of the patches; a claim that builds on it) and **the whole command that would work**.
//!
//! An id already taken back counts as named and changes nothing; all of them: nothing to do. A sealed patch is refused (the branch that holds it is named, and `prikk rollback-draft`);
//! any other id is refused, naming `prikk sync pending`.
//!
//! **What it writes is one record** of the log of work taken back ([`crate::unaccepted_log`]) naming every claim taken back, so a stop leaves the command done or not done. The patches,
//! the blobs and the claims stay on this disk and nothing deletes them; the work comes back when `prikk sync accept` meets an artifact that carries it (the same one, or a later one from the same branch).

use std::collections::{BTreeMap, BTreeSet};

use prikk_error::{PrikkError, Result};
use prikk_object::{ObjectId, ObjectType, RecognitionClaimPayload};

use crate::foundation::container::decode_container_records;
use crate::foundation::fsutil::read_file_if_exists;
use crate::foundation::layout::{
    ContainerSlot, DEFAULT_ACTIVE_NAME, LockableContainer, RepositoryLayout,
};
use crate::lock::{ActiveLock, acquire_container_locks};
use crate::object_store::ObjectReadSnapshot;
use crate::patch_set_digest::{
    all_held_patch_ids, patch_ids_named_by_any_held_block, reachable_patch_ids_from_ref_state,
};
use crate::refs::RefStore;
use crate::unaccepted_log::{Kind, Reading};

/// Why a patch the command was not given is needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum WhyNeeded {
    /// It is in a claim that holds a patch you named.
    SameClaim,
    /// It is in another claim that holds a patch of the claims above.
    AnotherClaim,
    /// It is in a pending claim that builds on one of the claims above.
    BuildsOn,
}

impl WhyNeeded {
    /// The word `--format json` and the text use.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::SameClaim => "same-claim",
            Self::AnotherClaim => "another-claim",
            Self::BuildsOn => "builds-on",
        }
    }
}

/// A patch the command needs and was not given.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct MissingPatch {
    /// The patch.
    pub patch_id: ObjectId,
    /// Why it is needed.
    pub why: WhyNeeded,
    /// The claim that makes it needed.
    pub claim_id: ObjectId,
}

/// A named patch that is sealed, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SealedPatch {
    /// The patch.
    pub patch_id: ObjectId,
    /// The local branches whose history holds it (`heads/main`); empty where no local branch does (a received history, or one rolled back).
    pub branches: Vec<String>,
}

/// What `unaccept` did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UnacceptDone {
    /// The patches taken back by this command (ascending); empty when every id given was taken back already.
    pub patch_ids: Vec<ObjectId>,
    /// The claims taken back by this command (ascending).
    pub claim_ids: Vec<ObjectId>,
    /// The ids given that were taken back before (ascending): they counted as named.
    pub already_taken_back: Vec<ObjectId>,
}

/// Why the command refused. **Nothing was written** in any of them.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum UnacceptRefusal {
    /// Ids that are sealed.
    Sealed(Vec<SealedPatch>),
    /// Ids that are no accepted patch here: not held, queued, unclaimed, or not a patch's.
    NotAccepted(Vec<ObjectId>),
    /// The ids given are not all the patches that go with them.
    Incomplete {
        /// What was given and needed (ascending): the pending patches, and the ones already taken back.
        named: Vec<ObjectId>,
        /// What is needed besides, with the reason (ascending by patch id).
        missing: Vec<MissingPatch>,
    },
}

/// The outcome: done, or a refusal that carries what a person (or a program) needs to act.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum UnacceptOutcome {
    /// Taken back (or nothing to do).
    Done(UnacceptDone),
    /// Refused, nothing written.
    Refused(UnacceptRefusal),
}

/// One held claim, as the command needs it.
struct HeldClaim {
    id: ObjectId,
    block_id: ObjectId,
    parent_block_ids: Vec<ObjectId>,
    patch_ids: Vec<ObjectId>,
}

fn held_claims(layout: &RepositoryLayout) -> Result<Vec<HeldClaim>> {
    #[cfg(test)]
    let _whole_read_scope =
        crate::foundation::fsutil::whole_read_guard::declare("type-enumeration");
    let container_path = layout.container_slot_path(ObjectType::RecognitionClaim, ContainerSlot::A);
    let relative = layout.repository_relative(&container_path)?;
    let mut claims = Vec::new();
    let mut seen: BTreeSet<ObjectId> = BTreeSet::new();
    if let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative)? {
        let replay = decode_container_records(ObjectType::RecognitionClaim, &bytes)?;
        for record in replay.records {
            let id = record.envelope.object_id();
            if !seen.insert(id) {
                continue;
            }
            let payload =
                RecognitionClaimPayload::decode_canonical(&record.envelope.canonical_payload)?;
            claims.push(HeldClaim {
                id,
                block_id: payload.block_id,
                parent_block_ids: payload.parent_block_ids,
                patch_ids: payload.patch_ids,
            });
        }
    }
    Ok(claims)
}

/// The local branches whose history holds each of `patches` (one walk per branch).
fn branches_holding(
    layout: &RepositoryLayout,
    patches: &BTreeSet<ObjectId>,
) -> Result<BTreeMap<ObjectId, Vec<String>>> {
    let snapshot = ObjectReadSnapshot::open(layout)?;
    let mut found: BTreeMap<ObjectId, Vec<String>> = BTreeMap::new();
    for pointer in RefStore::new(layout.clone()).list_ref_pointers()? {
        if !pointer.ref_name.starts_with("heads/") {
            continue;
        }
        let reached =
            reachable_patch_ids_from_ref_state(&snapshot, &pointer.ref_name, pointer.ref_state_id)?;
        for patch_id in reached {
            if patches.contains(&patch_id) {
                found
                    .entry(patch_id)
                    .or_default()
                    .push(pointer.ref_name.clone());
            }
        }
    }
    Ok(found)
}

fn needs_format_12(layout: &RepositoryLayout) -> PrikkError {
    PrikkError::Precondition(format!(
        "taking accepted work back needs repository format 12, and this repository is format {}: `prikk format upgrade --to 12` moves it there. **Every program that opens this repository with a prikk older than 0.72.0 is refused from then on** (`unsupported format version: 12`), and there is no way back. Nothing was written",
        layout.format().number()
    ))
}

/// **Take back `ids`**, or refuse (module doc). Everything is decided under the active lock and the object-store lock (the export's own), reading the log for writing first, so a log
/// that is damaged, missing or torn refuses before anything is decided.
///
/// # Errors
/// A repository of a format below 12; a log that cannot be read (missing, or a record that does not read) or that ends in an incomplete record; the reads' and the append's own errors.
pub fn unaccept_patches(layout: &RepositoryLayout, ids: &[ObjectId]) -> Result<UnacceptOutcome> {
    layout.require_current_format()?;
    if !layout.format().has_unaccepted_log() {
        return Err(needs_format_12(layout));
    }
    let active_lock = ActiveLock::acquire_for_write(layout, DEFAULT_ACTIVE_NAME)?;
    let _object_store_lock = acquire_container_locks(layout, &[LockableContainer::ObjectStore])?;
    let taken_back = crate::unaccepted_log::read(layout, Reading::ForWrite)?.taken_back;

    let claims = held_claims(layout)?;
    let held = all_held_patch_ids(layout)?;
    let sealed = patch_ids_named_by_any_held_block(layout)?;
    let by_id: BTreeMap<ObjectId, &HeldClaim> =
        claims.iter().map(|claim| (claim.id, claim)).collect();
    let mut active_patches: BTreeSet<ObjectId> = BTreeSet::new();
    let mut back_patches: BTreeSet<ObjectId> = BTreeSet::new();
    for claim in &claims {
        let into = if taken_back.contains(&claim.id) {
            &mut back_patches
        } else {
            &mut active_patches
        };
        into.extend(claim.patch_ids.iter().copied());
    }
    // pending = held ∩ claimed by an active claim \ sealed; already taken back = held ∩ claimed by a claim taken back, by no active one, \ sealed.
    let pending: BTreeSet<ObjectId> = held
        .iter()
        .filter(|id| active_patches.contains(id) && !sealed.contains(id))
        .copied()
        .collect();
    let already: BTreeSet<ObjectId> = held
        .iter()
        .filter(|id| {
            back_patches.contains(id) && !active_patches.contains(id) && !sealed.contains(id)
        })
        .copied()
        .collect();

    let given: BTreeSet<ObjectId> = ids.iter().copied().collect();
    let sealed_given: BTreeSet<ObjectId> = given.intersection(&sealed).copied().collect();
    let not_accepted: Vec<ObjectId> = given
        .iter()
        .filter(|id| !sealed.contains(id) && !pending.contains(id) && !already.contains(id))
        .copied()
        .collect();
    if !sealed_given.is_empty() {
        let branches = branches_holding(layout, &sealed_given)?;
        return Ok(UnacceptOutcome::Refused(UnacceptRefusal::Sealed(
            sealed_given
                .into_iter()
                .map(|patch_id| SealedPatch {
                    patch_id,
                    branches: branches.get(&patch_id).cloned().unwrap_or_default(),
                })
                .collect(),
        )));
    }
    if !not_accepted.is_empty() {
        return Ok(UnacceptOutcome::Refused(UnacceptRefusal::NotAccepted(
            not_accepted,
        )));
    }
    let named_pending: BTreeSet<ObjectId> = given.intersection(&pending).copied().collect();
    let named_already: Vec<ObjectId> = given.intersection(&already).copied().collect();
    if named_pending.is_empty() {
        // Every id given was taken back before: nothing to do, and nothing written.
        return Ok(UnacceptOutcome::Done(UnacceptDone {
            patch_ids: Vec::new(),
            claim_ids: Vec::new(),
            already_taken_back: named_already,
        }));
    }

    // The claims that go with what was named, and why each patch of them is needed.
    let active: Vec<&HeldClaim> = claims
        .iter()
        .filter(|claim| !taken_back.contains(&claim.id))
        .filter(|claim| claim.patch_ids.iter().any(|id| pending.contains(id)))
        .collect();
    let mut chosen: BTreeMap<ObjectId, WhyNeeded> = BTreeMap::new();
    let mut required: BTreeMap<ObjectId, (WhyNeeded, ObjectId)> = BTreeMap::new();
    let mut work: Vec<ObjectId> = Vec::new();
    for claim in &active {
        if claim.patch_ids.iter().any(|id| named_pending.contains(id)) {
            chosen.insert(claim.id, WhyNeeded::SameClaim);
            work.push(claim.id);
        }
    }
    while let Some(claim_id) = work.pop() {
        let (Some(claim), Some(&why)) = (by_id.get(&claim_id), chosen.get(&claim_id)) else {
            continue;
        };
        for patch_id in claim.patch_ids.iter().filter(|id| pending.contains(id)) {
            // the reason is the plainest one any chosen claim gives (the same claim before another, another before a builder)
            match required.get(patch_id) {
                Some((earlier, _)) if *earlier <= why => {}
                _ => {
                    required.insert(*patch_id, (why, claim_id));
                }
            }
            // another active claim that holds this patch goes with it
            for other in &active {
                if !chosen.contains_key(&other.id) && other.patch_ids.contains(patch_id) {
                    chosen.insert(other.id, WhyNeeded::AnotherClaim);
                    work.push(other.id);
                }
            }
        }
        // a pending claim that builds on this claim's block goes with it
        for other in &active {
            if !chosen.contains_key(&other.id) && other.parent_block_ids.contains(&claim.block_id) {
                chosen.insert(other.id, WhyNeeded::BuildsOn);
                work.push(other.id);
            }
        }
    }
    // A patch named but held by no chosen claim cannot happen (named patches are pending, so an active claim holds each); the requirement covers what the claims hold.
    let named_all: BTreeSet<ObjectId> = named_pending
        .union(&named_already.iter().copied().collect())
        .copied()
        .collect();
    let missing: Vec<MissingPatch> = required
        .iter()
        .filter(|(patch_id, _)| !named_all.contains(patch_id))
        .map(|(patch_id, (why, claim_id))| MissingPatch {
            patch_id: *patch_id,
            why: *why,
            claim_id: *claim_id,
        })
        .collect();
    if !missing.is_empty() {
        return Ok(UnacceptOutcome::Refused(UnacceptRefusal::Incomplete {
            named: named_all.into_iter().collect(),
            missing,
        }));
    }

    let chosen_ids: BTreeSet<ObjectId> = chosen.keys().copied().collect();
    crate::unaccepted_log::append(layout, &active_lock, Kind::Unaccepted, &chosen_ids)?;
    Ok(UnacceptOutcome::Done(UnacceptDone {
        patch_ids: required.keys().copied().collect(),
        claim_ids: chosen_ids.into_iter().collect(),
        already_taken_back: named_already,
    }))
}

#[cfg(test)]
mod tests;

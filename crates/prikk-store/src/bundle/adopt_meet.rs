//! **Rule J** (0.71.0 Series 4c; RFC 175 §6.1, the owner's choice of 2026-12-26): `bundle import --adopt` of a delivery that does not reach the local tip, **when the delivered tip's block
//! holds the local tip's block**, moves the branch by **one RefState of the receiver's own**, signed with the receiver's key, naming the delivered block. Two machines that each worked, and one
//! of them merged the other's work, end with the same tip block on both: the one that did not merge takes the merge.
//!
//! The state is an ordinary one (`previous` the local tip, `update_seq` one more, the target a block that descends from the previous state's block), so no check of any release reads it
//! differently from a `seal`'s or a `merge`'s. The delivered chain is not published, and no pointer under `remotes/` is written for it: the branch holds every block it names.
//!
//! **Not in it:** a delivered tip that is the local one, or behind it, or beside it; a closed branch on either side; a repository with no maintainer key of its own (it cannot sign); one unadopted,
//! unsigned or retired signature anywhere in what the delivery brings; queued work; a worktree with changes in the way; a pointer and a log that disagree. Each of these is today's answer, with
//! today's sentence. **The same block with a different chain is nothing to adopt** (what J wrote, sent back, is that), and writes nothing.

use prikk_error::{PrikkError, Result};
use prikk_object::{
    CanonicalEncode, ObjectEnvelope, ObjectId, ObjectType, RefKind, RefStatePayload,
    RefUpdatePayload,
};

use super::adopt::{AdoptedOutcome, AdoptionPlan, AdoptionRequest, DynSigner, PublishedWith};
use super::adopt_local_ref::{
    capture_for_current_branch_at_block, finish_current_branch_materialization,
    refuse_current_branch_obstacles,
};
use super::adopt_reasons::{for_the_key_holder_or_not, plain_message, untrusted_reason};
use crate::RepositoryLayout;
use crate::author::author_key_index::AuthorKeyEntry;
use crate::maintainer_signing::{MaintainerSigner, maintainer_signature};
use crate::object_store::ObjectReader;
use crate::refs::{RefPublication, RefStore};
use crate::trust::{MaintainerTrustPolicy, verify_trusted_publication_envelope};

/// What the branch's one new state names and follows: everything [`super::adopt::publish_adoption`] needs to write it, and what the report says of it.
pub(super) struct MeetPlan {
    /// The block the new state names: the delivered tip's.
    pub(super) block: ObjectId,
    /// The local tip's block, which `block` holds.
    pub(super) held_block: ObjectId,
    /// The local tip, the new state's previous state.
    pub(super) previous: ObjectId,
    /// The new state's sequence: the local tip's, plus one.
    pub(super) update_seq: u64,
    /// The delivered tip's RefState: the sender's chain, which is not published here.
    pub(super) sender_ref_state: ObjectId,
    /// **Whether a state is published at all.** `false` is the one case where an earlier run of this import (or another publication of this repository) was stopped after its pointer moved and before
    /// its log record was written, and the delivery's tip block is the branch's own: the import then only writes the missing record, signed with the receiver's own key (what `ref complete` writes).
    pub(super) moves: bool,
    /// The local tip, when its log record is missing (the pointer leads the log by exactly that state): the record is written first, by the receiver's own key.
    pub(super) finish_record_of: Option<ObjectId>,
}

impl MeetPlan {
    /// What the report says of it.
    pub(super) fn report(&self) -> super::BundleMeeting {
        super::BundleMeeting {
            moved_to_block: self.block,
            held_block: self.held_block,
            sender_ref_state: self.sender_ref_state,
        }
    }
}

/// What asking whether the branch takes the delivery by one state of its own came to.
pub(super) enum Meeting {
    /// Not that case: today's decision and its sentence stand.
    Not,
    /// The delivered tip's block is the local tip's: nothing to adopt. The sentence says so.
    SameBlock(String),
    /// The delivery would be taken but for one rule it fails: it lands as received, with this sentence.
    Kept(String),
    /// The branch takes the delivered block by one state of its own.
    Meet(Box<AdoptionPlan>),
}

/// Everything the question reads, from the decision that asks it.
pub(super) struct MeetInputs<'a, R: ObjectReader> {
    pub(super) layout: &'a RepositoryLayout,
    pub(super) adoption: &'a AdoptionRequest,
    pub(super) reader: &'a R,
    pub(super) policy: &'a MaintainerTrustPolicy,
    pub(super) bundle_author_keys: &'a [AuthorKeyEntry],
    pub(super) origin_ref_name: &'a str,
    pub(super) received_ref_name: &'a str,
    pub(super) tip_ref_state_id: ObjectId,
    pub(super) local: ObjectId,
    pub(super) local_payload: &'a RefStatePayload,
    /// The delivered chain, newest first, as far as the walk went (the whole chain, when no state of it is held).
    pub(super) newest_first: &'a [(ObjectId, ObjectEnvelope, RefStatePayload)],
    /// The first state of the local chain the delivered chain also holds, when there is one: what lies below it is held and is not judged again.
    pub(super) common: Option<ObjectId>,
    pub(super) ref_store: &'a RefStore,
}

/// Ask whether the branch takes the delivery by one state of its own. **Reads only**; nothing is written.
pub(super) fn meet<R: ObjectReader>(inputs: &MeetInputs<'_, R>) -> Result<Meeting> {
    let MeetInputs {
        layout,
        adoption,
        reader,
        policy,
        bundle_author_keys,
        origin_ref_name,
        received_ref_name,
        tip_ref_state_id,
        local,
        local_payload,
        newest_first,
        common,
        ref_store,
    } = inputs;
    let Some((_, _, delivered)) = newest_first.first() else {
        return Ok(Meeting::Not);
    };
    // A close on either side is never undone: the state written here is not a closing one, and a branch that is closed is not built on.
    if delivered.closed || local_payload.closed {
        return Ok(Meeting::Not);
    }
    let held_block = crate::confirmed_history::tip_block(*reader, *local)?;
    let block = crate::confirmed_history::tip_block(*reader, *tip_ref_state_id)?;
    // The pointer and the log of the branch: they agree, or the pointer leads the log by exactly the local tip (an interrupted publication), or the branch is not in a state this rule builds on.
    let log_state = {
        let replay = ref_store.replay_log(origin_ref_name)?;
        if replay.has_item_failure() {
            LogState::Other
        } else {
            let mut log_tip = None;
            for record in &replay.records {
                log_tip = Some(
                    prikk_object::RefUpdatePayload::decode_canonical(
                        &record.envelope.canonical_payload,
                    )?
                    .new_ref_state_id,
                );
            }
            if log_tip == Some(*local) {
                LogState::Agrees
            } else if log_tip == local_payload.previous_ref_state_id {
                LogState::PointerLeads
            } else {
                LogState::Other
            }
        }
    };
    if block == held_block {
        if adoption.has_own_key && matches!(log_state, LogState::PointerLeads) {
            // What an earlier run of this import wrote before it was stopped: the pointer holds this block and the log lacks the record. The same import finishes it, by the receiver's own key.
            let local_envelope = reader.read_object(*local)?.ok_or_else(|| {
                PrikkError::Integrity(format!(
                    "bundle import --adopt: {origin_ref_name}'s RefState {local} is not held here"
                ))
            })?;
            policy.walk_retired_over(&local_envelope, *reader);
            let judged_here = crate::history_gate::judge_delivered(
                layout,
                *reader,
                &[crate::history_gate::Behind::Branch(*local)],
            )?
            .ok();
            if let (true, Some(judged)) = (
                verify_trusted_publication_envelope(policy, &local_envelope).is_ok(),
                judged_here,
            ) {
                let finish_files = super::adopt::files_of_the_current_branch_are_missing(
                    layout,
                    adoption,
                    origin_ref_name,
                )?
                .then_some(*local);
                return Ok(Meeting::Meet(Box::new(AdoptionPlan {
                    base: Some(*local),
                    states: Vec::new(),
                    records: Vec::new(),
                    finish_first: None,
                    finish_files,
                    confirmed_blocks: None,
                    published_with: PublishedWith::OwnKey,
                    remote_reason: Some(format!(
                        "{origin_ref_name} already holds block {block}, this bundle's tip (its chain differs: RefState {tip_ref_state_id} against {local}); an earlier run of this import was stopped before the log \
                         record of RefState {local} was written, and this run writes it, signed with your own key; nothing else is adopted, and no pointer under {received_ref_name} is written"
                    )),
                    judged,
                    meet: Some(MeetPlan {
                        block,
                        held_block,
                        previous: *local,
                        update_seq: local_payload.update_seq,
                        sender_ref_state: *tip_ref_state_id,
                        moves: false,
                        finish_record_of: Some(*local),
                    }),
                })));
            }
        }
        return Ok(Meeting::SameBlock(format!(
            "{origin_ref_name} already holds block {block}, this bundle's tip (its chain differs: RefState {tip_ref_state_id} against {local}); there is nothing to adopt, and no pointer under \
             {received_ref_name} is written"
        )));
    }
    // Every Block the delivered tip has behind it is held or carried (the import's first pass checked), so this walk reads what is there.
    if !crate::history_gate::block_reaches(*reader, block, held_block)? {
        return Ok(Meeting::Not);
    }
    // The receiver signs, so it needs a key that is adopted here (the caller says so without opening the seed).
    if !adoption.has_own_key {
        return Ok(Meeting::Not);
    }
    // What J would add is one more state on a chain that is whole: a pointer and a log that disagree are today's answer.
    if !matches!(log_state, LogState::Agrees) {
        return Ok(Meeting::Not);
    }
    // Each delivered state the branch does not hold is judged as an adopting import judges it: signed by a key that counts here.
    let trusted = |envelope: &ObjectEnvelope| {
        policy.walk_retired_over(envelope, *reader);
        verify_trusted_publication_envelope(policy, envelope)
    };
    for (id, envelope, _) in *newest_first {
        if Some(*id) == *common {
            break;
        }
        if let Err(issue) = trusted(envelope) {
            return Ok(Meeting::Kept(untrusted_reason(
                policy,
                &issue,
                envelope,
                *id,
                received_ref_name,
            )));
        }
    }
    // Every Block behind the delivered tip is trusted too, the side parents of a merge included.
    let judged = match crate::history_gate::judge_delivered(
        layout,
        *reader,
        &[crate::history_gate::Behind::Branch(*tip_ref_state_id)],
    )? {
        Ok(judged) => judged,
        Err((_, finding)) => {
            return Ok(Meeting::Kept(crate::history_gate::not_adopted_reason(
                &finding,
                received_ref_name,
            )));
        }
    };
    // Part 1 (0.73.0 step 1): the branch takes the delivered tip by a state of its own only where that tip holds every Block the delivered chain had on the way (`adopt_holds`).
    let delivered_chain = newest_first
        .iter()
        .take_while(|(id, _, _)| Some(*id) != *common)
        .map(|(_, _, state)| state.target_object_id);
    if let Some(reason) = super::adopt_holds::refusal(
        *reader,
        adoption.has_own_key,
        Some(held_block),
        (*tip_ref_state_id, block),
        delivered_chain,
        (origin_ref_name, received_ref_name),
    )? {
        return Ok(Meeting::Kept(reason));
    }
    // What the delivery brings passes what `verify` checks, before the first write: the refusal of every advance.
    let confirmed = match super::advance_check::verify_advance(
        layout,
        *reader,
        bundle_author_keys,
        Some(held_block),
        block,
    )? {
        super::advance_check::AdvanceVerdict::Sound { confirmed } => confirmed,
        super::advance_check::AdvanceVerdict::Fails(failure) => {
            return Err(PrikkError::Refusal {
                kind: prikk_error::RefusalKind::Named {
                    id: super::adopt::DELIVERED_HISTORY_FAILS_VERIFY,
                },
                message: format!(
                    "bundle import --adopt: {} {} of the delivered history fails `prikk verify`: {}; nothing was written and no file was changed. \
                     The sender runs `prikk verify` there",
                    failure.object_type, failure.object_id, failure.reason
                ),
            });
        }
    };
    // The current branch also writes its worktree, by `merge`'s own rule: a clean worktree and nothing in the way.
    if adoption.current_branch.as_deref() == Some(*origin_ref_name) {
        if let Err(error) = refuse_current_branch_obstacles(
            layout,
            adoption.current_branch.as_deref(),
            origin_ref_name,
            *reader,
            block,
        ) {
            return Ok(Meeting::Kept(format!(
                "{}; the history is kept as {received_ref_name}",
                for_the_key_holder_or_not(plain_message(&error), adoption.has_own_key)
            )));
        }
    }
    let update_seq = local_payload.update_seq.checked_add(1).ok_or_else(|| {
        PrikkError::Integrity(format!(
            "bundle import --adopt: {origin_ref_name}'s update_seq overflows"
        ))
    })?;
    Ok(Meeting::Meet(Box::new(AdoptionPlan {
        base: Some(*local),
        states: Vec::new(),
        records: Vec::new(),
        finish_first: None,
        finish_files: None,
        confirmed_blocks: Some(confirmed),
        published_with: PublishedWith::OwnKey,
        remote_reason: Some(format!(
            "the sender's chain (RefState {tip_ref_state_id}) is not published here: {origin_ref_name} holds every block it names, so no pointer under {received_ref_name} is written"
        )),
        judged,
        meet: Some(MeetPlan {
            block,
            held_block,
            previous: *local,
            update_seq,
            sender_ref_state: *tip_ref_state_id,
            moves: true,
            finish_record_of: None,
        }),
    })))
}

/// How the branch's pointer and its log stand.
enum LogState {
    /// The log's last record is the pointer's state.
    Agrees,
    /// The pointer leads the log by exactly the local tip: its record was not written.
    PointerLeads,
    /// Anything else (damage, a lead by more than one): today's answer.
    Other,
}

/// Publish the one state of rule J, after the importer has written every carried object: the RefState and the RefUpdate, both signed by the receiver, by the publication path every
/// advance uses (`publish_with_object_store_under_held_lock`, under the locks the import holds), then the worktree of the current branch by the capture and the finish an adoption
/// makes. The capture comes first and refuses first, as an advance's does.
pub(super) fn publish_meeting(
    layout: &RepositoryLayout,
    object_store: &mut crate::object_store::ObjectWriteSession,
    container_locks: &crate::lock::ContainerLockGuard,
    signer: Option<&dyn MaintainerSigner>,
    plan: &AdoptionPlan,
    origin_ref_name: &str,
    current_branch: Option<&str>,
) -> Result<AdoptedOutcome> {
    let (Some(meet), plan_finish_files) = (plan.meet.as_ref(), plan.finish_files) else {
        return Err(PrikkError::Integrity(
            "bundle import --adopt: a plan with no meeting was given to the meeting's publication"
                .to_string(),
        ));
    };
    let signer = DynSigner(signer.ok_or_else(|| {
        PrikkError::Integrity(
            "bundle import --adopt: moving the branch to the delivered block signs one state, and no key of the receiver's was given".to_string(),
        )
    })?);
    // A log record an earlier, stopped run did not write: the one `ref complete` would write, by the receiver's own key, for the state the pointer already holds.
    if let Some(lead) = meet.finish_record_of {
        let state = object_store.read_object(lead)?.ok_or_else(|| {
            PrikkError::Integrity(format!(
                "bundle import --adopt: RefState {lead} is not held here"
            ))
        })?;
        let payload =
            RefStatePayload::decode_canonical(&state.canonical_payload, state.schema_version)?;
        let record = signed(
            ObjectType::RefUpdate,
            RefUpdatePayload {
                ref_name: origin_ref_name.to_string(),
                old_ref_state_id: payload.previous_ref_state_id,
                new_ref_state_id: lead,
                new_target_object_id: payload.target_object_id,
                update_seq: payload.update_seq,
                created_at: 0,
                author_key_id: signer.key_id().to_string(),
            }
            .to_canonical_bytes()?,
            &signer,
        )?;
        RefStore::new(layout.clone()).publish_with_object_store_under_held_lock(
            object_store,
            &RefPublication {
                ref_name: origin_ref_name.to_string(),
                expected_previous_ref_state_id: payload.previous_ref_state_id,
                ref_state: state,
                ref_update: record,
            },
            container_locks,
        )?;
    }
    if !meet.moves {
        let materialization = match plan_finish_files {
            Some(tip) => super::adopt::finish_interrupted_files(
                layout,
                object_store,
                tip,
                origin_ref_name,
                current_branch,
            )?,
            None => None,
        };
        return Ok(AdoptedOutcome { materialization });
    }
    let ref_state_payload = RefStatePayload {
        ref_name: origin_ref_name.to_string(),
        kind: RefKind::Branch,
        target_object_id: meet.block,
        update_seq: meet.update_seq,
        previous_ref_state_id: Some(meet.previous),
        required_attestation_ids: Vec::new(),
        closed: false,
    };
    let ref_state = signed(
        ObjectType::RefState,
        ref_state_payload.to_canonical_bytes()?,
        &signer,
    )?;
    let ref_state_id = ref_state.object_id();
    let ref_update = signed(
        ObjectType::RefUpdate,
        RefUpdatePayload {
            ref_name: origin_ref_name.to_string(),
            old_ref_state_id: Some(meet.previous),
            new_ref_state_id: ref_state_id,
            new_target_object_id: meet.block,
            update_seq: meet.update_seq,
            created_at: 0,
            author_key_id: signer.key_id().to_string(),
        }
        .to_canonical_bytes()?,
        &signer,
    )?;
    let pending = capture_for_current_branch_at_block(
        layout,
        current_branch,
        origin_ref_name,
        &*object_store,
        meet.block,
        Some(
            "this bundle's own objects are already written; run the same import again to resume, picking up from here",
        ),
    )?;
    // The state is a new object: written under the object-store lock this import already holds, so the publication finds it held and takes no lock of its own.
    object_store.write_object_under_held_lock(&ref_state, container_locks)?;
    RefStore::new(layout.clone()).publish_with_object_store_under_held_lock(
        object_store,
        &RefPublication {
            ref_name: origin_ref_name.to_string(),
            expected_previous_ref_state_id: Some(meet.previous),
            ref_state,
            ref_update,
        },
        container_locks,
    )?;
    let materialization = pending
        .map(|pending| finish_current_branch_materialization(layout, pending))
        .transpose()?;
    Ok(AdoptedOutcome { materialization })
}

fn signed(
    object_type: ObjectType,
    canonical_payload: Vec<u8>,
    signer: &DynSigner<'_>,
) -> Result<ObjectEnvelope> {
    let mut envelope = ObjectEnvelope::unsigned(object_type, 1, canonical_payload);
    let object_id = envelope.object_id();
    envelope.add_signature(maintainer_signature(signer, object_type, object_id)?)?;
    Ok(envelope)
}

//! `prikk received adopt remotes/heads/<branch>`: **the decision of `bundle import --adopt`, over history that is already here** (0.73.0, RFC 175; architect review 0.73.0 step 1 round 3 §5, option A).
//!
//! A plain `bundle import` keeps what it received under `remotes/` and **stores none of the ref-log records** a bundle made with `--with-ref-log` carries (*ref-log records: N carried, none stored*),
//! so what this command publishes is signed **here**: it is the own-key route a bundle without records takes (`PublishedWith::OwnKey`), never the sender's records. Where this repository has no usable
//! maintainer key the command refuses before its first write and names `bundle import --adopt` of a records-carrying bundle. One decision, no copy: [`adopt::plan_adoption`] decides, [`adopt::publish_adoption`]
//! publishes, and the pointer the adopted chain contains is removed by the settlement the import uses; the rules and refusals are `--adopt`'s own.

use prikk_error::{PrikkError, Result};

use super::{
    BundleAdoption, BundleConnectivityClass, BundleImportReport, RefStateChainRelation, adopt,
    adopt_local_ref, adopt_reasons::as_said_for_received_adopt, settle_received_pointer,
};
use crate::foundation::layout::{DEFAULT_ACTIVE_NAME, LockableContainer, RepositoryLayout};
use crate::lock::{ActiveLock, acquire_container_locks};
use crate::object_store::{ObjectReadSnapshot, ObjectWriteSession};

/// Adopt the received branch `received_ref_name` (`remotes/heads/<name>`) as the local branch `heads/<name>`, under the key `adoption` carries. `allow_non_fast_forward` is `--adopt`'s own flag.
///
/// # Errors
/// What `bundle import --adopt` refuses, with the same sentences: a name that is not a received branch, no received pointer of that name, no adopted key, files changed here, a branch that has queued work or is
/// closed, a delivery that grew apart (named, with `merge`); and the reads and writes that fail. **Nothing is written before the first refusal.**
pub fn adopt_received_branch(
    layout: &RepositoryLayout,
    received_ref_name: &str,
    adoption: &BundleAdoption<'_>,
    allow_non_fast_forward: bool,
) -> Result<BundleImportReport> {
    let Some(origin_ref_name) = received_ref_name
        .strip_prefix("remotes/")
        .filter(|origin| origin.starts_with("heads/"))
    else {
        return Err(PrikkError::Precondition(format!(
            "received adopt takes a received branch, `remotes/heads/<name>`; {received_ref_name} is not one (`prikk branch list` lists them)"
        )));
    };
    let origin_ref_name = origin_ref_name.to_string();
    // **Every error and note of this command goes through the one function** (`as_said_for_received_adopt`), whichever step of the shared decision made it.
    let mut report = adopt_locked(
        layout,
        received_ref_name,
        &origin_ref_name,
        adoption,
        allow_non_fast_forward,
    )
    .map_err(|error| said_for_received_adopt(error, received_ref_name))?;
    // After the locks are released, as the import does: a kill between the publication and the removal leaves the pointer, which `received remove` clears.
    if report.adopted || report.adopt_reason.is_some() {
        settle_received_pointer(layout, &mut report)
            .map_err(|error| said_for_received_adopt(error, received_ref_name))?;
    }
    Ok(report)
}

fn adopt_locked(
    layout: &RepositoryLayout,
    received_ref_name: &str,
    origin_ref_name: &str,
    adoption: &BundleAdoption<'_>,
    allow_non_fast_forward: bool,
) -> Result<BundleImportReport> {
    let active_lock = ActiveLock::acquire_for_write(layout, DEFAULT_ACTIVE_NAME)?;
    let _container_locks = acquire_container_locks(
        layout,
        &[
            LockableContainer::ReceivedIndex,
            LockableContainer::ObjectStore,
            LockableContainer::RefPointerIndex,
            LockableContainer::RefLog,
        ],
    )?;
    // The pointer is removed after the publication: a received index that cannot take that removal refuses here, before the first write (the import checks it first, too).
    crate::received::received_index::require_received_index_clean_tail(layout)?;
    let Some(pointer) = crate::received::read_received_pointer(layout, received_ref_name)? else {
        return Err(PrikkError::Precondition(format!(
            "no received ref named {received_ref_name} here (`prikk branch list` lists the received refs)"
        )));
    };
    let ref_state_id = pointer.ref_state_id;
    let store = ObjectReadSnapshot::open(layout)?;
    let current_branch = (adoption.current_branch)(layout);
    let request = adoption.request(current_branch.clone());
    let policy = crate::trust::load_maintainer_trust_policy_or_empty(layout)?;
    // The delivery **is** the received pointer: the class is the one a pointer has against itself, so the class refusal of an import over a pointer that grew apart cannot arise.
    let decision = adopt::plan_adoption(
        layout,
        Some(&request),
        false,
        &[],
        origin_ref_name,
        received_ref_name,
        ref_state_id,
        BundleConnectivityClass::AlreadyAtTip,
        Some(RefStateChainRelation::Extends),
        allow_non_fast_forward,
        &policy,
        &[],
        &store,
    )
    .map_err(|error| said_for_received_adopt(error, received_ref_name))?;
    if let adopt::AdoptionDecision::Adopt(plan) = &decision {
        // The same two refusals the import makes, before its first write: the worktree of the current branch, and a ref log that cannot be extended.
        if plan.base.is_none() {
            let tip_block = crate::patch_set_digest::tip_block_of(&store, ref_state_id)?;
            adopt_local_ref::refuse_current_branch_obstacles(
                layout,
                current_branch.as_deref(),
                origin_ref_name,
                &store,
                tip_block,
            )?;
        }
        crate::ref_completion::ensure_ref_may_move_naming_its_way_out(layout, origin_ref_name)?;
    }
    drop(store);
    let mut report = BundleImportReport {
        ref_name: received_ref_name.to_string(),
        ref_state_id,
        ref_log_record_count: 0,
        object_count: 0,
        written_object_count: 0,
        merged_object_count: 0,
        dropped_signatures: Vec::new(),
        recorded_author_key_count: 0,
        class: BundleConnectivityClass::AlreadyAtTip,
        ref_state_chain: Some(RefStateChainRelation::Extends),
        pointer_updated: false,
        adopted: false,
        landed_as: origin_ref_name.to_string(),
        adopt_reason: None,
        materialization: None,
        adopted_history_note: None,
        advanced_states: 0,
        published_with: None,
        removed_received_pointer: None,
        extended_existing_branch: false,
        kept_received_pointer: None,
        meeting: None,
    };
    match decision {
        adopt::AdoptionDecision::Adopt(plan) => {
            let mut object_store = ObjectWriteSession::open(layout)?;
            let outcome = adopt::publish_adoption(
                layout,
                &mut object_store,
                &_container_locks,
                adoption.signer,
                &plan,
                origin_ref_name,
                current_branch.as_deref(),
            )?;
            plan.judged.published(layout, &active_lock, &[]);
            let moved = plan.meet.as_ref().is_none_or(|meet| meet.moves);
            report.adopted = moved;
            report.advanced_states = plan.states.len();
            report.extended_existing_branch = moved && plan.base.is_some();
            report.published_with = moved.then_some(plan.published_with);
            report.meeting = plan
                .meet
                .as_ref()
                .filter(|meet| meet.moves)
                .map(super::adopt_meet::MeetPlan::report);
            report.adopt_reason = plan
                .remote_reason
                .as_deref()
                .map(|reason| as_said_for_received_adopt(reason, received_ref_name));
            report.materialization = outcome.materialization;
            report.adopted_history_note =
                super::record_what_the_adoption_confirms(layout, &object_store, &plan);
        }
        adopt::AdoptionDecision::NothingToAdopt {
            reason,
            finish_files,
            ..
        } => {
            report.adopt_reason = Some(as_said_for_received_adopt(&reason, received_ref_name));
            if let Some(tip) = finish_files {
                let object_store = ObjectWriteSession::open(layout)?;
                report.materialization = adopt::finish_interrupted_files(
                    layout,
                    &object_store,
                    tip,
                    origin_ref_name,
                    current_branch.as_deref(),
                )?;
            }
        }
        // The delivery is already here, so nothing lands beside: a refusal, naming why and what to do (the sentence is `--adopt`'s own, `merge` where the two grew apart).
        adopt::AdoptionDecision::FellThrough { reason } => {
            return Err(PrikkError::Precondition(format!(
                "received adopt: not adopted: {}",
                as_said_for_received_adopt(&reason, received_ref_name)
            )));
        }
        adopt::AdoptionDecision::NotRequested => {
            return Err(PrikkError::Integrity(
                "received adopt: the decision was not asked for".to_string(),
            ));
        }
    }
    Ok(report)
}

/// The refusals of the decision, in the words of this command: a `Precondition` is re-said, a refusal with its own id keeps its id and has its message re-said.
fn said_for_received_adopt(error: PrikkError, received_ref_name: &str) -> PrikkError {
    match error {
        PrikkError::Precondition(message) => {
            PrikkError::Precondition(as_said_for_received_adopt(&message, received_ref_name))
        }
        PrikkError::Refusal { kind, message } => PrikkError::Refusal {
            message: as_said_for_received_adopt(&message, received_ref_name),
            kind,
        },
        other => other,
    }
}

#[cfg(test)]
mod tests;

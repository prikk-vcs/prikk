//! **`prikk doctor --unaccept-all [--plan-only]`** (0.72.0, repository format 12; RFC 175 §3, the way out of a log of work taken back that cannot be read).
//!
//! The log of work taken back ([`crate::unaccepted_log`]) says which accepted claims were withdrawn. When it is **missing, or damaged inside**, what was withdrawn is not known, and
//! prikk never reads that as "nothing was taken back": every reader and writer of it refuses, naming this command. **This command goes in the safe direction:** it keeps the damaged
//! file (in the recovery log, under a run id, named in the output) and writes a new log, in one replacement, in which **every held claim that names a patch that is held and
//! sealed by no block is taken back**. So nothing that was taken back returns, whatever was lost; and **accepted work you still wanted is no longer pending either**: you accept its
//! artifact that carries it with `prikk sync accept` to have it back. `--plan-only` lists the claims and patches and writes nothing.
//!
//! It refuses over a log that reads sound (`prikk sync unaccept` is how work is taken back), over a log that only ends in an incomplete record (`--repair-tails` removes that,
//! saving it first), and in a repository of a format below 12 (there is no log).

use prikk_error::{PrikkError, Result};
use prikk_object::{ObjectId, ObjectType, RecognitionClaimPayload};
use std::collections::BTreeSet;

use crate::foundation::container::decode_container_records;
use crate::foundation::fsutil::{read_file_if_exists, write_file_atomically};
use crate::foundation::layout::{
    ContainerSlot, DEFAULT_ACTIVE_NAME, LockableContainer, RepositoryLayout,
};
use crate::lock::{ActiveLock, acquire_container_locks_allowing_import_journal};
use crate::patch_set_digest::{all_held_patch_ids, patch_ids_named_by_any_held_block};

/// What was wrong with the log.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum UnreadableLog {
    /// The file is not there, and a repository of format 12 always has it.
    Missing,
    /// The file has a record that does not read (the message names where).
    Damaged(String),
}

/// What `--unaccept-all` would do or did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UnacceptAllReport {
    /// `true`: nothing was written.
    pub plan_only: bool,
    /// What was wrong with the log.
    pub was: UnreadableLog,
    /// The claims the new log takes back (ascending).
    pub claim_ids: Vec<ObjectId>,
    /// The patches of those claims that are held and sealed by no block (ascending): the accepted work that is no longer pending.
    pub patch_ids: Vec<ObjectId>,
    /// Where the damaged file was kept (`None` for a plan, and for a missing file).
    pub kept: Option<crate::recovery_log::RecoveryRef>,
}

/// `prikk doctor --unaccept-all --plan-only`.
///
/// # Errors
/// As [`unaccept_all`].
pub fn plan_unaccept_all(layout: &RepositoryLayout) -> Result<UnacceptAllReport> {
    run(layout, true)
}

/// `prikk doctor --unaccept-all`.
///
/// # Errors
/// A repository of a format below 12; a log that reads sound, or that only ends in an incomplete record; a lock; the reads' and the writes' own errors.
pub fn unaccept_all(layout: &RepositoryLayout) -> Result<UnacceptAllReport> {
    run(layout, false)
}

fn run(layout: &RepositoryLayout, plan_only: bool) -> Result<UnacceptAllReport> {
    layout.require_current_format()?;
    if !layout.format().has_unaccepted_log() {
        return Err(PrikkError::Precondition(format!(
            "there is no log of work taken back in a repository of format {}: it exists at format 12 (`prikk format upgrade --to 12`). Nothing was changed",
            layout.format().number()
        )));
    }
    let _run = crate::recovery_log::begin_run();
    // The writers' two locks (`sync unaccept` and `sync accept` hold the active lock and the object-store lock), and as `--repair-tails`, over an import's journal.
    let active_lock =
        ActiveLock::acquire_for_write_allowing_import_journal(layout, DEFAULT_ACTIVE_NAME)?;
    let _object_store_lock =
        acquire_container_locks_allowing_import_journal(layout, &[LockableContainer::ObjectStore])?;
    let _ = &active_lock;

    let bytes = crate::unaccepted_log::raw_bytes(layout)?;
    let was = match crate::unaccepted_log::judge(layout)? {
        crate::unaccepted_log::Judgement::Sound(state) if state.trailing_partial_bytes != 0 => {
            return Err(PrikkError::Precondition(
                "the log of work taken back only ends in an incomplete record (a `sync unaccept` or `sync accept` was stopped while it wrote): `prikk doctor --repair-tails` removes it, saving it first, and loses nothing that was taken back. Nothing was changed"
                    .to_string(),
            ));
        }
        crate::unaccepted_log::Judgement::Sound(_) => {
            return Err(PrikkError::Precondition(
                "the log of work taken back reads sound, so there is nothing for this command to repair: `prikk sync unaccept <patch-id>…` is how accepted work is taken back, and the log is not changed here. Nothing was changed"
                    .to_string(),
            ));
        }
        // Below 12 this command refuses above (there is no log); the arm keeps the match whole.
        crate::unaccepted_log::Judgement::Contradicted => {
            return Err(PrikkError::Integrity(
                crate::unaccepted_log::contradicted_sentence(layout),
            ));
        }
        crate::unaccepted_log::Judgement::Missing => UnreadableLog::Missing,
        crate::unaccepted_log::Judgement::Damaged(detail) => UnreadableLog::Damaged(detail),
    };

    // Every held claim that names a patch that is held and sealed by no block.
    let held = all_held_patch_ids(layout)?;
    let sealed = patch_ids_named_by_any_held_block(layout)?;
    let mut claim_ids: BTreeSet<ObjectId> = BTreeSet::new();
    let mut patch_ids: BTreeSet<ObjectId> = BTreeSet::new();
    let container_path = layout.container_slot_path(ObjectType::RecognitionClaim, ContainerSlot::A);
    let relative_claims = layout.repository_relative(&container_path)?;
    if let Some(claims) = read_file_if_exists(layout.repository_mutation_root(), &relative_claims)?
    {
        let replay = decode_container_records(ObjectType::RecognitionClaim, &claims)?;
        for record in replay.records {
            let payload =
                RecognitionClaimPayload::decode_canonical(&record.envelope.canonical_payload)?;
            let work: Vec<ObjectId> = payload
                .patch_ids
                .iter()
                .copied()
                .filter(|id| held.contains(id) && !sealed.contains(id))
                .collect();
            if !work.is_empty() {
                claim_ids.insert(record.envelope.object_id());
                patch_ids.extend(work);
            }
        }
    }

    let mut kept = None;
    if !plan_only {
        let relative = crate::unaccepted_log::relative_path(layout)?;
        let new_log = crate::unaccepted_log::whole_new_log(&claim_ids)?;
        if let Some(bytes) = &bytes {
            // The damaged file is saved first (the recovery log, under this run's id; `--recovery-restore` puts it back), then replaced whole.
            let source = relative.to_string_lossy().replace('\\', "/");
            kept = Some(crate::recovery_log::save_replace(
                layout,
                &source,
                bytes,
                &new_log,
                "unaccepted log",
            )?);
        }
        write_file_atomically(layout.repository_mutation_root(), &relative, &new_log)?;
        // What was written reads sound.
        crate::unaccepted_log::read(layout, crate::unaccepted_log::Reading::ForWrite)?;
    }
    Ok(UnacceptAllReport {
        plan_only,
        was,
        claim_ids: claim_ids.into_iter().collect(),
        patch_ids: patch_ids.into_iter().collect(),
        kept,
    })
}

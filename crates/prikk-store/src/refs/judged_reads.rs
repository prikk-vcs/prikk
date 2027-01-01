//! 0.73.0 part 17: **what the pointer index says is judged by the ref log**, for the commands that tell a person what is published.
//!
//! The raw reads ([`RefStore::read_current_ref_state_id`], [`RefStore::list_ref_pointers`]) answer from the pointer index alone: the publication paths,
//! `verify` and `doctor` judge the ref log themselves and say what they find in their own words. The judged reads below put one question to the log on the
//! way to *none*: does it hold a record of the ref (or of any ref)? Where it does, the index is lost or damaged and the answer is the sentence of a damaged
//! pointer index, with its way out. A read of a ref that is there pays nothing.

use prikk_error::{PrikkError, Result};
use prikk_object::{ObjectId, RefUpdatePayload};

use crate::RepositoryLayout;

use super::{RefPointerSummary, RefStore, kept_ref_log, pointer_index};

/// How many times a pointer that moved while the log was read is judged again before the newest is used and nothing is said.
const SETTLE_ROUNDS: usize = 4;

/// The test seam between a read of the pointer and the read of the ref log that judges it (`view_hooks`): a publication lands here.
#[cfg(test)]
pub(super) const BETWEEN_POINTER_AND_LOG: &str = "judged-between-pointer-and-log";

/// The test seam between the read of the ref log and the read of the pointers that judge it, in an archive export (`view_hooks`): publications land here.
#[cfg(test)]
pub(crate) const BETWEEN_LOG_AND_POINTERS: &str = "archive-between-log-and-pointers";

impl RefStore {
    /// [`Self::read_current_ref_state_id`] for a command that tells a person what is published (0.73.0 part 17): ***nothing is there* is an answer only
    /// where the ref log agrees.** Where the pointer index holds no record of the ref and the ref log holds one, the index is damaged or lost, and the
    /// answer is the one a damaged pointer index gives, with its way out (`prikk doctor --rebuild-pointer-index`). The question is asked only on the way to
    /// *none*, so a read of a ref that is there pays nothing.
    ///
    /// # Errors
    ///
    /// The read's own error, or a damaged pointer index.
    pub fn read_current_ref_state_id_judged(&self, ref_name: &str) -> Result<Option<ObjectId>> {
        let current = self.read_current_ref_state_id(ref_name)?;
        if current.is_some() {
            return Ok(current);
        }
        #[cfg(test)]
        super::view_hooks::run(BETWEEN_POINTER_AND_LOG);
        let key = crate::foundation::layout::ref_name_key_bytes(ref_name);
        if !kept_ref_log::ref_log_holds_a_record(&self.layout, Some(key))? {
            return Ok(None);
        }
        // A publication writes the pointer first and its log record second: a record the log holds is a pointer already written. The pointer is read
        // again **after** the log, and only an answer that has not moved is damage; where it moved, a writer is at work and the newer pointer is the answer.
        match self.read_current_ref_state_id(ref_name)? {
            None => Err(pointer_index::pointer_index_lost_error()),
            moved => Ok(moved),
        }
    }

    /// The pointer of `ref_name` for a command that is about to **carry the state it names** (`bundle export`), read as
    /// [`Self::read_current_ref_state_id_judged`] reads it, and refused where it is an **earlier record of this ref's own log** (0.73.0 part 17): the log holds
    /// a newer record of the ref after the one the pointer names, the one divergence `doctor --rebuild-pointer-index` re-derives
    /// (`PublicationBlock::LogLeadsPointer`). Asked of one ref, in one read of the log, before any walk. A pointer the log does not hold at all (a publication
    /// whose log record is not yet written) leads the log and is **not** behind it; a log that cannot be read record by record is not judged here (`verify`
    /// says what is wrong with it).
    ///
    /// **A publication that ends between the pointer and the log makes the pointer in hand an earlier record of the log just read.** So the pointer is read
    /// again after the log, and the refusal is made only where the second read gives the pointer the first gave; where it moved, the newer pointer is judged
    /// the same way. After [`SETTLE_ROUNDS`] moves the newest is used and nothing is said.
    ///
    /// # Errors
    ///
    /// The read's own error, a damaged pointer index, or the refusal, which names `refusing`.
    pub(crate) fn read_pointer_not_behind_its_log(
        &self,
        ref_name: &str,
        refusing: &str,
    ) -> Result<Option<ObjectId>> {
        let mut pointer = self.read_current_ref_state_id_judged(ref_name)?;
        for _ in 0..SETTLE_ROUNDS {
            let Some(read) = pointer else {
                return Ok(None);
            };
            #[cfg(test)]
            super::view_hooks::run(BETWEEN_POINTER_AND_LOG);
            if !self.pointer_is_behind_own_log(ref_name, read)? {
                return Ok(pointer);
            }
            let again = self.read_current_ref_state_id(ref_name)?;
            if again == pointer {
                return Err(PrikkError::Precondition(format!(
                    "{refusing} refuses {ref_name}: the ref log is ahead of the pointer index for {ref_name}, so the pointer names an earlier state than the log's; run \
                     `prikk doctor --rebuild-pointer-index --plan-only`, then `prikk doctor --rebuild-pointer-index`"
                )));
            }
            pointer = again;
        }
        Ok(pointer)
    }

    /// Whether `pointer` is an **earlier record of this ref's own log** (see [`Self::read_pointer_not_behind_its_log`]), in one read of the log.
    fn pointer_is_behind_own_log(&self, ref_name: &str, pointer: ObjectId) -> Result<bool> {
        let replay = self.replay_log(ref_name)?;
        if replay.has_item_failure() {
            return Ok(false);
        }
        let mut position = None;
        let mut newest = None;
        for (index, record) in replay.records.iter().enumerate() {
            let Ok(update) = RefUpdatePayload::decode_canonical(&record.envelope.canonical_payload)
            else {
                return Ok(false);
            };
            if update.new_ref_state_id == pointer {
                position = Some(index);
            }
            newest = Some(index);
        }
        Ok(matches!((position, newest), (Some(at), Some(last)) if at < last))
    }

    /// [`Self::list_ref_pointers`] for a command that tells a person what is published (0.73.0 part 17): an empty listing is an answer only where the ref
    /// log holds no record either; where it holds one, the index is lost or damaged and the answer is the one a damaged pointer index gives. A listing with
    /// some refs present and one lost is not covered: `verify` finds it.
    ///
    /// # Errors
    ///
    /// The read's own error, or a damaged pointer index.
    pub fn list_ref_pointers_judged(&self) -> Result<Vec<RefPointerSummary>> {
        let summaries = self.list_ref_pointers()?;
        if !summaries.is_empty() {
            return Ok(summaries);
        }
        #[cfg(test)]
        super::view_hooks::run(BETWEEN_POINTER_AND_LOG);
        if !kept_ref_log::ref_log_holds_a_record(&self.layout, None)? {
            return Ok(summaries);
        }
        // The listing is read again after the log, as the single read is (see there): only an empty answer that has not moved is damage.
        let again = self.list_ref_pointers()?;
        if again.is_empty() {
            return Err(pointer_index::pointer_index_lost_error());
        }
        Ok(again)
    }
}

/// 0.73.0 part 17 round 3: [`super::verify::classify_live_pointer_log_issues`] for an export that **refuses over a ref `verify` calls failed**, judged
/// again beside a writer. The ref log is read first and the pointers second, so two seals between the two reads leave a pointer two records ahead of the log
/// just read, which no rule explains. **A failure is returned only where a second pass, begun with a new read of the log, gives the failures the first gave**;
/// where they moved, a writer is at work and the pass is made again. After [`SETTLE_ROUNDS`] moves the newest issues are used and no failure is said.
pub(crate) fn classify_live_pointer_log_issues_settled(
    layout: &RepositoryLayout,
    first_log: &Result<Option<super::DecodedRefLog>>,
) -> Result<(Vec<super::RefPublicationIssue>, super::verify::FailedRefs)> {
    #[cfg(test)]
    super::view_hooks::run(BETWEEN_LOG_AND_POINTERS);
    let (mut issues, mut failed) =
        super::verify::classify_live_pointer_log_issues(layout, first_log)?;
    for _ in 0..SETTLE_ROUNDS {
        if failed.is_empty() {
            return Ok((issues, failed));
        }
        let log = super::read_and_decode_ref_log(layout, "verify-scan");
        #[cfg(test)]
        super::view_hooks::run(BETWEEN_LOG_AND_POINTERS);
        let (next_issues, next_failed) =
            super::verify::classify_live_pointer_log_issues(layout, &log)?;
        let agrees = next_failed == failed;
        issues = next_issues;
        failed = next_failed;
        if agrees {
            return Ok((issues, failed));
        }
    }
    failed.clear();
    Ok((issues, failed))
}

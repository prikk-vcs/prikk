//! 0.73.0 part 17: **what the pointer index says is judged by the ref log**, for the commands that tell a person what is published.
//!
//! The raw reads ([`RefStore::read_current_ref_state_id`], [`RefStore::list_ref_pointers`]) answer from the pointer index alone: the publication paths,
//! `verify` and `doctor` judge the ref log themselves and say what they find in their own words. The judged reads below put one question to the log on the
//! way to *none*: does it hold a record of the ref (or of any ref)? Where it does, the index is lost or damaged and the answer is the sentence of a damaged
//! pointer index, with its way out. A read of a ref that is there pays nothing.

use prikk_error::Result;
use prikk_object::{ObjectId, RefUpdatePayload};

use super::{RefPointerSummary, RefStore, kept_ref_log, pointer_index};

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
        if current.is_none()
            && kept_ref_log::ref_log_holds_a_record(
                &self.layout,
                Some(crate::foundation::layout::ref_name_key_bytes(ref_name)),
            )?
        {
            return Err(pointer_index::pointer_index_lost_error());
        }
        Ok(current)
    }

    /// Whether `pointer` is an **earlier record of this ref's own log**: the log holds a newer record of the ref after the one the pointer names (0.73.0
    /// part 17). The one divergence `doctor --rebuild-pointer-index` re-derives (`PublicationBlock::LogLeadsPointer`), asked of one ref and in one read of
    /// the log. A pointer the log does not hold at all (a publication whose log record is not yet written) leads the log and is **not** behind it; a log
    /// that cannot be read record by record is not judged here (`verify` says what is wrong with it).
    pub(crate) fn pointer_is_behind_own_log(
        &self,
        ref_name: &str,
        pointer: ObjectId,
    ) -> Result<bool> {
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
        if summaries.is_empty() && kept_ref_log::ref_log_holds_a_record(&self.layout, None)? {
            return Err(pointer_index::pointer_index_lost_error());
        }
        Ok(summaries)
    }
}

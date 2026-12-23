//! The history this repository has confirmed by replay, and records (0.58.0 R2): what an adopting import confirmed about the history it
//! landed (option (i)), and the commit's miss that walks instead of replaying (option (ii)). Below, both.
//!
//! # The adopting import
//!
//! A repository that received a branch has never replayed it, so its `verified_blocks` record is empty and nothing can anchor: every
//! later `extract` refuses and every text-editing `commit` replays the whole lineage (R1 measured 2.0× the content per commit; the
//! readers, R2's first step). `archive import --adopt` and `bundle import --adopt` therefore walk the adopted tip's lineage once,
//! **with the check `verify` and `seal` make** ([`crate::block_state::confirm_lineage`]), and record the Blocks it confirmed in that
//! same record -- no second one.
//!
//! **Best effort, and never a refusal.** The objects and the ref are already written when this runs; a refusal here would be the 0.44.0
//! defect (an import that wrote and then said no). Failing to record leaves fewer entries, and the commit's miss records them later. A
//! Block that does **not** replay to the root it signs -- a Block an adopted key signed, and a real finding -- is the one thing this
//! reports: [`AdoptedHistoryNote`], one stderr line from the CLI naming the Block and `prikk verify`. The Blocks before it are recorded;
//! it and everything after it are not.
//!
//! **What it records is "this machine recomputed the root", not trust.** `anchor_trust` still requires an adopted-key signature and a
//! valid manifest at every use, so the record never widens what an anchor may be.

use prikk_error::Result;
use prikk_object::{ObjectId, RefStatePayload};

use crate::block_state::confirm_lineage::confirm_lineage;
use crate::foundation::layout::RepositoryLayout;
use crate::object_store::ObjectReader;
use crate::verified_blocks::record_verified_blocks;

/// The imported history did not replay cleanly: the first Block whose recomputed state root differs from the root it signs, or that the
/// walk could not read or accept.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AdoptedHistoryNote {
    /// The Block the walk stopped at.
    pub block_id: ObjectId,
}

impl std::fmt::Display for AdoptedHistoryNote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the imported history did not replay cleanly at block {}; run `prikk verify`",
            self.block_id
        )
    }
}

/// What walking an **advance's** lineage before its first write found (0.70.0 fix round 3).
pub(crate) enum AdvanceLineage {
    /// Every Block replays to the root it signs; these are the Blocks the walk confirmed, to be recorded once the branch is published (the lineage is walked **once**).
    Confirmed(Vec<ObjectId>),
    /// The tip's lineage is already recorded as confirmed: nothing to walk, nothing to record.
    AlreadyRecorded,
    /// A Block does not replay, and the branch's own history already fails at that same Block: the delivery brings nothing worse than the branch has, so the advance is
    /// as it was before this rule (the walk after the publication says its line).
    FailsInTheBranchsOwnHistory,
    /// A Block **the delivery brings** does not replay to the root it signs.
    Fails(ObjectId),
}

/// Walk the lineage of the tip an advance would publish, over the delivery and the repository together (`reader`), **before anything is written**. Never writes.
/// `local_ref_state_id` is the branch's own tip: where the walk fails, it is walked too, only to tell a Block the delivery brings from one the branch already holds.
pub(crate) fn confirm_advance(
    layout: &RepositoryLayout,
    reader: &impl ObjectReader,
    local_ref_state_id: ObjectId,
    tip_ref_state_id: ObjectId,
) -> Result<AdvanceLineage> {
    confirm_advance_blocks(
        layout,
        reader,
        tip_block(reader, local_ref_state_id)?,
        tip_block(reader, tip_ref_state_id)?,
    )
}

/// Record the Blocks a **published** advance's walk confirmed (the import calls this after the publication, so a refused or killed one records nothing).
pub(crate) fn record_confirmed_advance(layout: &RepositoryLayout, blocks: Vec<ObjectId>) {
    record_verified_blocks(layout, blocks);
}

/// [`confirm_advance`] from the two tip Blocks.
pub(crate) fn confirm_advance_blocks(
    layout: &RepositoryLayout,
    reader: &impl ObjectReader,
    local_tip: ObjectId,
    tip: ObjectId,
) -> Result<AdvanceLineage> {
    if crate::verified_blocks::load_verified_blocks(layout).contains(&tip) {
        return Ok(AdvanceLineage::AlreadyRecorded);
    }
    let walked = confirm_lineage(reader, tip);
    let Some((failed_at, _)) = walked.failure else {
        return Ok(AdvanceLineage::Confirmed(walked.confirmed));
    };
    let local = confirm_lineage(reader, local_tip);
    Ok(
        if local
            .failure
            .is_some_and(|(block_id, _)| block_id == failed_at)
        {
            AdvanceLineage::FailsInTheBranchsOwnHistory
        } else {
            AdvanceLineage::Fails(failed_at)
        },
    )
}

/// Walk the lineage of the Block `landed_ref_state_id` (the adopted ref's tip RefState) names, and record what it confirms.
pub(crate) fn record_adopted_history(
    layout: &RepositoryLayout,
    reader: &impl ObjectReader,
    landed_ref_state_id: ObjectId,
) -> Option<AdoptedHistoryNote> {
    let tip = tip_block(reader, landed_ref_state_id).ok()?;
    record_lineage(layout, reader, tip)
}

/// [`record_adopted_history`] from the tip Block.
fn record_lineage(
    layout: &RepositoryLayout,
    reader: &impl ObjectReader,
    tip: ObjectId,
) -> Option<AdoptedHistoryNote> {
    // A recorded Block was recorded with its whole lineage confirmed, so an import run again over what is already recorded walks nothing.
    if crate::verified_blocks::load_verified_blocks(layout).contains(&tip) {
        return None;
    }
    let walked = confirm_lineage(reader, tip);
    record_verified_blocks(layout, walked.confirmed);
    #[cfg(feature = "test-support")]
    if let Some(note) = note_forced_for_test(tip) {
        return Some(note);
    }
    walked
        .failure
        .map(|(block_id, _)| AdoptedHistoryNote { block_id })
}

/// 0.58.0 P3m's test hook for a command run as a binary: with `PRIKK_TEST_ADOPTED_HISTORY_NOTE` set (and `prikk-store`'s `test-support`
/// feature, which no shipped build enables), an adopting import's walk returns its note, for the tip, as if that Block had not replayed. No
/// command can author a Block with a wrong root, so this is how the one line a failing walk prints is held end to end.
#[cfg(feature = "test-support")]
fn note_forced_for_test(tip: ObjectId) -> Option<AdoptedHistoryNote> {
    std::env::var_os("PRIKK_TEST_ADOPTED_HISTORY_NOTE")?;
    Some(AdoptedHistoryNote { block_id: tip })
}

pub(crate) fn tip_block(reader: &impl ObjectReader, ref_state_id: ObjectId) -> Result<ObjectId> {
    let envelope = reader
        .read_object(ref_state_id)?
        .ok_or_else(|| crate::refs::missing_ref_state(None, ref_state_id))?;
    let payload =
        RefStatePayload::decode_canonical(&envelope.canonical_payload, envelope.schema_version)?;
    Ok(crate::refs::resolve_ref_tip_block(reader, &payload)?.0)
}

/// [`crate::lifecycle_cache::materialize_edited_text_anchored`] for the one caller that may record (`commit`'s authoring of a text edit), 0.58.0 R2 option (ii).
/// The anchor first; and on a miss -- a repository whose record does not cover this lineage, such as one that received its history --
/// **the root-checking walk replaces the unrecorded replay, never runs beside it**: the walk is the check `verify` and `seal` make
/// ([`crate::block_state::confirm_lineage::confirm_lineage`]), it yields the same text cache, and the Blocks it confirmed are recorded in
/// `verified_blocks` (the one record), so the next text miss anchors. The unrecorded replay ([`crate::lifecycle_cache::materialize_edited_text`]) checks no roots
/// and so never records.
///
/// A lineage that does not replay is **refused here, by Block, naming `prikk verify`, and nothing is recorded**: the old replay would have
/// authored an edit on top of history `seal` and `verify` refuse. A walk that did confirm every root but did not yield a text hashing to
/// `expected_blob_id`, or whose genesis is not the horizon, answers `None` (the caller's own "could not be materialized"), after recording.
pub(crate) fn materialize_edited_text_recording(
    layout: &crate::foundation::layout::RepositoryLayout,
    reader: &impl ObjectReader,
    baseline_block_id: ObjectId,
    lineage_horizon_id: ObjectId,
    node_id: prikk_object::NodeId,
    expected_blob_id: ObjectId,
) -> Result<Option<Vec<u8>>> {
    let wanted = std::collections::BTreeMap::from([(node_id, expected_blob_id)]);
    if let Some(mut texts) = crate::lifecycle_cache::anchored_text::anchored_texts(
        layout,
        reader,
        baseline_block_id,
        &wanted,
    ) {
        if let Some(text) = texts.remove(&node_id) {
            return Ok(Some(text));
        }
    }
    let walked = crate::block_state::confirm_lineage::confirm_lineage(reader, baseline_block_id);
    if let Some((block_id, err)) = walked.failure {
        return Err(prikk_error::PrikkError::Integrity(format!(
            "the history does not replay cleanly at block {block_id} ({err}); run `prikk verify`"
        )));
    }
    let genesis_is_horizon = walked.confirmed.first() == Some(&lineage_horizon_id);
    crate::verified_blocks::record_verified_blocks(layout, walked.confirmed);
    let Some((_, text_cache)) = walked.tip else {
        return Ok(None);
    };
    Ok(text_cache
        .get(&node_id)
        .filter(|text| {
            genesis_is_horizon
                && crate::text_span::text_blob_id(text).ok() == Some(expected_blob_id)
        })
        .cloned())
}

#[cfg(test)]
mod tests;

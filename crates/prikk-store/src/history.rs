//! Read-only sealed-history inspection helpers.
//!
//! **Two lists, two questions** (0.73.0). [`blocks`] is **the history** of a point: the blocks along the mainline, newest first; `prikk log` lists it.
//! The functions here are **the positions** of a ref: every RefState the ref held here, newest first, each with the block it named; `prikk log --positions`
//! lists them, and `trust maintainer retire --at` counts from them. A block a ref held a position at and a later state left behind (the other side of a
//! merge, say) is a position and not a block of the history, and the other way round.

use std::collections::HashSet;

use prikk_error::{PrikkError, Result};
use prikk_object::{BlockKind, BlockPayload, ObjectId, ObjectType, RefStatePayload};

use crate::foundation::layout::RepositoryLayout;
use crate::object_store::{ObjectReadSnapshot, ObjectReader};
use crate::patch_replay::decode::decode_patch_message;
use crate::refs::{RefStore, resolve_ref_tip_block};
use crate::rollback::verify::verify_rollback_patch_envelope;

mod ancestry;
mod blocks;
mod operations;

pub use ancestry::{LocalRefName, block_is_in_ref_history};
pub use blocks::{
    BlockEntry, BlockHistory, HistoryAfter, HistoryPosition, load_block_history,
    load_block_history_after,
};
pub use operations::{LogOperation, load_history_operations};

/// Default number of history entries shown by the CLI.
pub const DEFAULT_HISTORY_LIMIT: usize = 20;

/// Read-only history view for a single ref.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefPositions {
    /// Human-readable ref name.
    pub ref_name: String,
    /// Entries ordered from newest to oldest.
    pub entries: Vec<PositionEntry>,
    /// `true` exactly when the ref's history holds more entries than `entries` lists (0.60.0 J-2c): the walk stopped at the limit with a previous
    /// RefState still to read. `false` when the whole history is listed -- including a history of exactly `limit` entries.
    pub truncated: bool,
}

impl RefPositions {
    /// Return true when the ref has no published history.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// One published RefState and its target Block summary.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PositionEntry {
    /// RefState object ID for this publication.
    pub ref_state_id: ObjectId,
    /// Target Block object ID.
    pub block_id: ObjectId,
    /// Monotonic ref update sequence.
    pub update_seq: u64,
    /// Previous RefState object ID, if any.
    pub previous_ref_state_id: Option<ObjectId>,
    /// Block kind.
    pub block_kind: BlockKind,
    /// Number of parent blocks referenced by the target Block.
    pub parent_count: usize,
    /// The target Block's own `parent_block_ids`, as stored (0.57.0 step 3, S2): sorted by object id,
    /// so the order carries no "first parent" and no mainline. Empty for a root block.
    pub parent_block_ids: Vec<ObjectId>,
    /// The MAINTAINER key ids the target Block's seal records, as recorded and in stored order -- the
    /// same function `bundle preview`'s `sealed_by` is built from, never filtered by trust.
    pub sealed_by: Vec<String>,
    /// Number of patches referenced by the target Block.
    pub patch_count: usize,
    /// Number of required attestations attached to this RefState.
    pub required_attestation_count: usize,
    /// Number of rollback-marked Patch objects in the target Block.
    pub rollback_patch_count: usize,
    /// Whether this entry's target Block contains at least one rollback-marked Patch.
    pub is_rollback_block: bool,
    /// Messages of this block's own patches that carry one (RFC 123 §8), in `patch_ids` order.
    /// **Not one entry per patch** -- a schema 1/2/3 patch (or a genuinely absent one) contributes
    /// no entry at all, since absence of a message is not the same fact as an empty one (§8.4) and
    /// must not be displayed as if it were.
    pub patch_messages: Vec<PatchMessage>,
}

/// One patch's message, found while building a [`PositionEntry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchMessage {
    /// The Patch object carrying this message.
    pub patch_id: ObjectId,
    /// The message itself -- never empty (`decode_patch_message` refuses `Some("")`, mirroring
    /// `PatchPayload::validate`).
    pub message: String,
}

/// Load history for a ref, newest first.
///
/// The function follows `RefState.previous_ref_state_id` links and validates that every RefState
/// targets a persisted Block that decodes successfully. `limit == 0` means no entries are returned.
pub fn load_ref_positions(
    layout: &RepositoryLayout,
    ref_name: &str,
    limit: usize,
) -> Result<RefPositions> {
    let ref_store = RefStore::new(layout.clone());
    // 0.59.0 RS2b: the pointer is read first and the snapshot opened after it, so the snapshot holds every RefState and Block the pointer names.
    let mut current = ref_store.read_current_ref_state_id_judged(ref_name)?;
    #[cfg(test)]
    crate::refs::view_hooks::run("history-between-pointer-and-snapshot");
    let object_store = ObjectReadSnapshot::open(layout)?;
    let mut entries = Vec::new();
    let mut seen = HashSet::new();

    while let Some(ref_state_id) = current {
        if entries.len() >= limit {
            break;
        }
        if !seen.insert(ref_state_id) {
            return Err(PrikkError::Integrity(format!(
                "RefState chain for {ref_name} contains a cycle at {ref_state_id}"
            )));
        }
        let ref_state = read_ref_state(&object_store, ref_state_id, ref_name)?;
        // RFC 147 §3b: a `Tag` ref-state names a Tag object one hop from its Block. Resolving here
        // is what removes `read_block`'s "is Tag, expected Block" refusal for a valid tag ref --
        // that message stays for a genuinely wrong object type, which is all it ever meant to say.
        let (block_id, _tag_envelope) = resolve_ref_tip_block(&object_store, &ref_state)?;
        entries.push(history_entry(
            &object_store,
            ref_state_id,
            &ref_state,
            block_id,
        )?);
        current = ref_state.previous_ref_state_id;
    }

    Ok(RefPositions {
        ref_name: ref_name.to_string(),
        entries,
        truncated: current.is_some(),
    })
}

/// **The tip entry of each ref, from one object snapshot** (0.67.0 N2): for each `(ref name, ref-state id)` that one read of the pointer index
/// gave, what [`load_ref_positions`] with a limit of 1 gives, by the same reads, so with the same errors; without reading the pointer again and
/// opening the object index once per ref (2,002 opens at 2,000 tags, the square of the refs in all). Open the snapshot after the pointer read
/// (0.59.0 RS2b), so it holds every object the pointers name.
///
/// # Errors
/// As [`load_ref_positions`]'s, for the first ref that has one.
pub(crate) fn tip_entries(
    object_store: &ObjectReadSnapshot,
    refs: &[crate::refs::RefPointerSummary],
) -> Result<Vec<PositionEntry>> {
    refs.iter()
        .map(|pointer| {
            let ref_state = read_ref_state(object_store, pointer.ref_state_id, &pointer.ref_name)?;
            let (block_id, _tag_envelope) = resolve_ref_tip_block(object_store, &ref_state)?;
            history_entry(object_store, pointer.ref_state_id, &ref_state, block_id)
        })
        .collect()
}

/// Load history for a received ref (DC-78 ruling 4), newest first. Received refs have no ref-log
/// chain of their own (`received.rs`'s single-overwrite pointer) — this walks the same
/// `RefState.previous_ref_state_id` links as [`load_ref_positions`], starting from the received tip.
/// Each RefState's *embedded* name is checked against the origin's own name (the `remotes/` prefix is
/// a local rename applied only to the received pointer, never written into the objects themselves —
/// exactly why received refs cannot use `refs/by-id/`'s pointer format, whose consistency check
/// requires the opposite: pointer name and embedded name to agree).
pub fn load_received_ref_positions(
    layout: &RepositoryLayout,
    received_ref_name: &str,
    limit: usize,
) -> Result<RefPositions> {
    let Some(pointer) = crate::received::read_received_pointer(layout, received_ref_name)? else {
        return Ok(RefPositions {
            ref_name: received_ref_name.to_string(),
            entries: Vec::new(),
            truncated: false,
        });
    };
    let Some(origin_ref_name) = received_ref_name.strip_prefix("remotes/") else {
        return Err(PrikkError::InvalidName(format!(
            "{received_ref_name} is not a received ref"
        )));
    };
    let object_store = ObjectReadSnapshot::open(layout)?;
    let mut current = Some(pointer.ref_state_id);
    let mut entries = Vec::new();
    let mut seen = HashSet::new();

    while let Some(ref_state_id) = current {
        if entries.len() >= limit {
            break;
        }
        if !seen.insert(ref_state_id) {
            return Err(PrikkError::Integrity(format!(
                "RefState chain for {received_ref_name} contains a cycle at {ref_state_id}"
            )));
        }
        let ref_state = read_ref_state(&object_store, ref_state_id, origin_ref_name)?;
        // RFC 147 §3b, the received half: a received *tag* is reachable today (`bundle export
        // --ref tags/x` then `bundle import` records `remotes/tags/x`), so this path meets the same
        // Tag ref-state the local one does and resolves it the same way.
        let (block_id, _tag_envelope) = resolve_ref_tip_block(&object_store, &ref_state)?;
        entries.push(history_entry(
            &object_store,
            ref_state_id,
            &ref_state,
            block_id,
        )?);
        current = ref_state.previous_ref_state_id;
    }

    Ok(RefPositions {
        ref_name: received_ref_name.to_string(),
        entries,
        truncated: current.is_some(),
    })
}

/// One entry of a ref's positions: the RefState, and the facts of the Block it names.
fn history_entry(
    object_store: &impl ObjectReader,
    ref_state_id: ObjectId,
    ref_state: &RefStatePayload,
    block_id: ObjectId,
) -> Result<PositionEntry> {
    let facts = blocks::block_facts(object_store, block_id)?.entry;
    Ok(PositionEntry {
        ref_state_id,
        block_id,
        update_seq: ref_state.update_seq,
        previous_ref_state_id: ref_state.previous_ref_state_id,
        block_kind: facts.block_kind,
        parent_count: facts.parent_count,
        parent_block_ids: facts.parent_block_ids,
        sealed_by: facts.sealed_by,
        patch_count: facts.patch_count,
        required_attestation_count: ref_state.required_attestation_ids.len(),
        rollback_patch_count: facts.rollback_patch_count,
        is_rollback_block: facts.is_rollback_block,
        patch_messages: facts.patch_messages,
    })
}

fn read_ref_state(
    object_store: &impl ObjectReader,
    ref_state_id: ObjectId,
    ref_name: &str,
) -> Result<RefStatePayload> {
    let Some(envelope) = object_store.read_object(ref_state_id)? else {
        return Err(crate::refs::missing_ref_state_in(
            object_store,
            Some(ref_name),
            ref_state_id,
        ));
    };
    if envelope.object_type != ObjectType::RefState {
        return Err(PrikkError::Integrity(format!(
            "history object {ref_state_id} is {}, expected RefState",
            envelope.object_type
        )));
    }
    let payload =
        RefStatePayload::decode_canonical(&envelope.canonical_payload, envelope.schema_version)?;
    if payload.ref_name != ref_name {
        return Err(PrikkError::Integrity(format!(
            "history RefState {ref_state_id} name mismatch: expected {ref_name}, got {}",
            payload.ref_name
        )));
    }
    Ok(payload)
}

fn count_rollback_patches(
    object_store: &impl ObjectReader,
    block_id: ObjectId,
    patch_ids: &[ObjectId],
) -> Result<usize> {
    let mut count = 0_usize;
    for patch_id in patch_ids {
        let Some(envelope) = object_store.read_typed(*patch_id, ObjectType::Patch)? else {
            return Err(PrikkError::Integrity(format!(
                "history Block {block_id} references missing Patch {patch_id}"
            )));
        };
        let context = format!("history Block {block_id} Patch {patch_id}");
        if verify_rollback_patch_envelope(&envelope, &context)? {
            count = count.checked_add(1).ok_or_else(|| {
                PrikkError::Integrity("history rollback patch count overflow".to_string())
            })?;
        }
    }
    Ok(count)
}

/// Collect this block's own patches' messages, in `patch_ids` order (RFC 123 §8, `prikk log`
/// display). A patch with no message (schema 1/2/3, or a genuinely absent RFC 113 import) is
/// omitted entirely -- not represented by an empty-message entry -- since absence and emptiness
/// must never read the same way (§8.4).
fn read_patch_messages(
    object_store: &impl ObjectReader,
    block_id: ObjectId,
    patch_ids: &[ObjectId],
) -> Result<Vec<PatchMessage>> {
    let mut messages = Vec::new();
    for patch_id in patch_ids {
        let Some(envelope) = object_store.read_typed(*patch_id, ObjectType::Patch)? else {
            return Err(PrikkError::Integrity(format!(
                "history Block {block_id} references missing Patch {patch_id}"
            )));
        };
        if let Some(message) =
            decode_patch_message(&envelope.canonical_payload, envelope.schema_version)?
        {
            messages.push(PatchMessage {
                patch_id: *patch_id,
                message,
            });
        }
    }
    Ok(messages)
}

fn read_block(
    object_store: &impl ObjectReader,
    block_id: ObjectId,
) -> Result<(BlockPayload, Vec<String>)> {
    let Some(envelope) = object_store.read_object(block_id)? else {
        return Err(PrikkError::Integrity(format!(
            "history Block {block_id} is missing{}",
            crate::object_store::index_lost_suffix(object_store, block_id)
        )));
    };
    if envelope.object_type != ObjectType::Block {
        return Err(PrikkError::Integrity(format!(
            "history object {block_id} is {}, expected Block",
            envelope.object_type
        )));
    }
    let sealed_by = crate::trust::recorded_maintainer_key_ids(&envelope);
    Ok((
        BlockPayload::decode_canonical(&envelope.canonical_payload)?,
        sealed_by,
    ))
}

#[cfg(test)]
mod tests;

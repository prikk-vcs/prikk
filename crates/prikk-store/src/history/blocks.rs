//! **The history of a point: the blocks, newest first, along the mainline** (0.73.0; RFC 174 amendment). `prikk log` lists this.
//!
//! A branch, a received ref, a tag and a bare block id are listed by **one walk**: from the block the point names, to the root, through
//! [`mainline_or_sole_parent`]: the side a merge was made into, the one parent of an ordinary block. **No RefState chain is walked.** One RefState is
//! read, for the `position` of a ref; a block id has none. What a branch's RefStates say (every state it ever held) is [`super::load_ref_positions`],
//! the list `log --positions` prints.
//!
//! * **Cost:** `--limit N` reads N blocks, and no more than the step beyond the last for `truncated`: whether that block has a parent is read from the
//!   block already read. It does not grow with the length of the history.
//! * **No silent end:** a block with several parents and no valid mainline is an `Integrity` error that names it, **when the walk needs its parent**: to
//!   go on, or, at the limit, to say whether the list is whole. A `--limit` that ends above such a block lists and says `truncated`.
//! * **`after`:** the entries from the tip down to, and not including, the named block; the walk goes on past the limit only to find it.

use std::collections::HashSet;

use prikk_error::{PrikkError, Result};
use prikk_object::{BlockKind, ObjectId, RefStatePayload};

use super::{
    PatchMessage, count_rollback_patches, read_block, read_patch_messages, read_ref_state,
};
use crate::foundation::layout::RepositoryLayout;
use crate::history_gate::{block_reaches, mainline_or_sole_parent};
use crate::object_store::{ObjectReadSnapshot, ObjectReader};
use crate::point::is_bare_block_id;
use crate::refs::{RefStore, resolve_ref_tip_block};

/// Where a ref stands: the RefState it holds now. What `log --positions` says of each of its states, this says of the newest.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct HistoryPosition {
    /// The ref's current RefState.
    pub ref_state_id: ObjectId,
    /// Its update sequence.
    pub update_seq: u64,
    /// The number of attestations it requires.
    pub required_attestation_count: usize,
}

/// One block of a history. Nothing here is about a position: a block is listed whether or not a ref ever held it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct BlockEntry {
    /// The block.
    pub block_id: ObjectId,
    /// Its kind.
    pub block_kind: BlockKind,
    /// How many parents it has.
    pub parent_count: usize,
    /// Its parents as stored (sorted by object id: the order says nothing of a mainline).
    pub parent_block_ids: Vec<ObjectId>,
    /// The side a merge was made into; the one parent of an ordinary block; `None` for a root.
    pub mainline_parent_id: Option<ObjectId>,
    /// The MAINTAINER key ids its seal records, as recorded.
    pub sealed_by: Vec<String>,
    /// How many patches it holds.
    pub patch_count: usize,
    /// How many of them are rollbacks.
    pub rollback_patch_count: usize,
    /// Whether at least one is.
    pub is_rollback_block: bool,
    /// The messages of its own patches that carry one.
    pub patch_messages: Vec<PatchMessage>,
}

/// The history of a point.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct BlockHistory {
    /// The name as given: a ref name, or the block id.
    pub ref_name: String,
    /// Where the ref stands; `None` for a block id and for a branch with no block.
    pub position: Option<HistoryPosition>,
    /// The blocks, newest first.
    pub entries: Vec<BlockEntry>,
    /// `true` exactly when the history holds more blocks than `entries` lists.
    pub truncated: bool,
}

impl BlockHistory {
    /// Whether nothing is listed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// What [`load_block_history_after`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum HistoryAfter {
    /// The history lists the named block: the entries after it, newest first.
    Listed(BlockHistory),
    /// The mainline of the point does not hold the named block, so there is no range after it. `in_history` says whether the block is behind the point through
    /// some other parent (the side of a merge): the reader's sentence differs, the refusal does not.
    NotListed {
        /// The block is an ancestor of the point through some parent, but not on its mainline.
        in_history: bool,
    },
}

/// What the walk starts from.
struct Start {
    tip: Option<ObjectId>,
    position: Option<HistoryPosition>,
    snapshot: ObjectReadSnapshot,
}

/// One block's facts, and the parent the walk continues through.
pub(super) struct Facts {
    pub(super) entry: BlockEntry,
    /// `Some(None)` is a root; `None` is a block whose parent cannot be named (several parents, no valid mainline).
    pub(super) parent: Option<Option<ObjectId>>,
}

/// The facts of one block: [`BlockEntry`], and its mainline parent as [`mainline_or_sole_parent`] names it.
pub(super) fn block_facts(object_store: &impl ObjectReader, block_id: ObjectId) -> Result<Facts> {
    let (block, sealed_by) = read_block(object_store, block_id)?;
    let rollback_patch_count = count_rollback_patches(object_store, block_id, &block.patch_ids)?;
    let patch_messages = read_patch_messages(object_store, block_id, &block.patch_ids)?;
    let parent = mainline_or_sole_parent(&block);
    Ok(Facts {
        entry: BlockEntry {
            block_id,
            block_kind: block.kind,
            parent_count: block.parent_block_ids.len(),
            parent_block_ids: block.parent_block_ids.clone(),
            mainline_parent_id: parent.flatten(),
            sealed_by,
            patch_count: block.patch_ids.len(),
            rollback_patch_count,
            is_rollback_block: rollback_patch_count != 0,
            patch_messages,
        },
        parent,
    })
}

fn start_of(layout: &RepositoryLayout, name: &str) -> Result<Start> {
    if is_bare_block_id(name) {
        let tip: ObjectId = name.parse()?;
        return Ok(Start {
            tip: Some(tip),
            position: None,
            snapshot: ObjectReadSnapshot::open(layout)?,
        });
    }
    // 0.59.0 RS2b: the pointer is read first and the snapshot opened after it, so the snapshot holds every RefState and Block the pointer names.
    let (ref_state_id, state_name) = if let Some(origin) = name.strip_prefix("remotes/") {
        (
            crate::received::read_received_pointer(layout, name)?
                .map(|pointer| pointer.ref_state_id),
            origin,
        )
    } else {
        (
            RefStore::new(layout.clone()).read_current_ref_state_id_judged(name)?,
            name,
        )
    };
    #[cfg(test)]
    crate::refs::view_hooks::run("history-between-pointer-and-snapshot");
    let snapshot = ObjectReadSnapshot::open(layout)?;
    let Some(ref_state_id) = ref_state_id else {
        return Ok(Start {
            tip: None,
            position: None,
            snapshot,
        });
    };
    let ref_state: RefStatePayload = read_ref_state(&snapshot, ref_state_id, state_name)?;
    // RFC 147 §3b: a `Tag` ref-state names a Tag object one hop from its Block.
    let (tip, _tag_envelope) = resolve_ref_tip_block(&snapshot, &ref_state)?;
    Ok(Start {
        tip: Some(tip),
        position: Some(HistoryPosition {
            ref_state_id,
            update_seq: ref_state.update_seq,
            required_attestation_count: ref_state.required_attestation_ids.len(),
        }),
        snapshot,
    })
}

/// What one walk found.
pub(super) struct Walked {
    pub(super) entries: Vec<BlockEntry>,
    pub(super) truncated: bool,
    found: bool,
}

fn unnamable_parent(block_id: ObjectId, parents: usize) -> PrikkError {
    PrikkError::Integrity(format!(
        "block {block_id} has {parents} parents and names no mainline among them: its history cannot be listed past it"
    ))
}

pub(super) fn walk(
    object_store: &impl ObjectReader,
    tip: Option<ObjectId>,
    limit: usize,
    after: Option<ObjectId>,
) -> Result<Walked> {
    let mut entries = Vec::new();
    let mut truncated = false;
    let mut found = false;
    let mut seen = HashSet::new();
    let mut current = tip;
    while let Some(block_id) = current {
        if Some(block_id) == after {
            found = true;
            break;
        }
        if !seen.insert(block_id) {
            return Err(PrikkError::Integrity(format!(
                "the parent chain of block {block_id} contains a cycle"
            )));
        }
        let (parent, parents) = if entries.len() >= limit {
            // A block the limit leaves out. Without `after` the list ends here and is not whole; with it, the walk goes on only to find the block.
            truncated = true;
            if after.is_none() {
                break;
            }
            let (block, _) = read_block(object_store, block_id)?;
            (
                mainline_or_sole_parent(&block),
                block.parent_block_ids.len(),
            )
        } else {
            let facts = block_facts(object_store, block_id)?;
            let parents = facts.entry.parent_count;
            entries.push(facts.entry);
            (facts.parent, parents)
        };
        current = parent.ok_or_else(|| unnamable_parent(block_id, parents))?;
    }
    Ok(Walked {
        entries,
        truncated,
        found,
    })
}

/// The history of `name`, newest first: a branch, a received ref, a tag, or a bare block id. A ref with no published block has an empty history.
///
/// # Errors
/// Returns an error when a block the walk needs cannot be read, or when it needs the parent of a block that names none (several parents, no mainline).
pub fn load_block_history(
    layout: &RepositoryLayout,
    name: &str,
    limit: usize,
) -> Result<BlockHistory> {
    let start = start_of(layout, name)?;
    let walked = walk(&start.snapshot, start.tip, limit, None)?;
    Ok(BlockHistory {
        ref_name: name.to_string(),
        position: start.position,
        entries: walked.entries,
        truncated: walked.truncated,
    })
}

/// The entries of `name` **after** `after`, newest first: from the tip down to, and not including, `after`. `truncated` is true iff that range holds
/// more blocks than were listed. A block the mainline does not hold is [`HistoryAfter::NotListed`], never an empty range.
///
/// # Errors
/// As [`load_block_history`].
pub fn load_block_history_after(
    layout: &RepositoryLayout,
    name: &str,
    after: ObjectId,
    limit: usize,
) -> Result<HistoryAfter> {
    let start = start_of(layout, name)?;
    let walked = walk(&start.snapshot, start.tip, limit, Some(after))?;
    if !walked.found {
        let in_history = match start.tip {
            Some(tip) => block_reaches(&start.snapshot, tip, after)?,
            None => false,
        };
        return Ok(HistoryAfter::NotListed { in_history });
    }
    Ok(HistoryAfter::Listed(BlockHistory {
        ref_name: name.to_string(),
        position: start.position,
        entries: walked.entries,
        truncated: walked.truncated,
    }))
}

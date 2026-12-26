//! `log --paths` (0.60.0 J-2c; RFC 174 §4.7): the paths each listed block's operations touch, **without content**.
//!
//! **One fold, shared with `show`.** A block's operations are the ones [`crate::show::fold_block_patches`] applies onto the block's starting state
//! (`block_starting_state`, the mainline parent's), and the kind and paths of each are [`operation_kind_and_paths`] -- the same two functions
//! `show` renders its blocks with, so `log --paths` equals `show <block>` without content *by construction*, and a test holds it on a history with a
//! rename, a delete, a mode change, a binary and a merge.
//!
//! **What this adds is the order.** `show` of one block derives that block's starting state (from the nearest authenticated checkpoint, at most 63
//! blocks back). A listing derives it once, for the oldest block it lists, and then folds forward: the next listed block whose mainline parent is the
//! block just folded starts from the state just built. A block whose parent is not the one before it (a listing that skips, a merge's other side) is
//! started the way `show` starts it, and the memo of materialized text is dropped with the state it belonged to.

use prikk_error::Result;
use prikk_object::{BlockPayload, ObjectId, ObjectType};

use super::RefHistory;
use crate::foundation::layout::RepositoryLayout;
use crate::lifecycle_cache::replay::TextCache;
use crate::merge::evidence::mainline_or_sole_parent;
use crate::node::node_lifecycle::NodeLifecycleState;
use crate::object_store::{ObjectReadSnapshot, ObjectReader};
use crate::patch_replay::decode::decode_patch_operations;
use crate::show::{
    ShowPathResolution, block_starting_state, fold_block_patches, operation_kind_and_paths,
};

/// One operation of a listed block: the patch it is in, its kind and its paths, **no content**. `kind` and `paths` are what `show` prints for the same
/// operation.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct LogOperation {
    /// The patch the operation is in.
    pub patch_id: ObjectId,
    /// `create-file`, `delete-node`, `edit-text`, `replace-binary`, `rename-path`, `change-perm` or `create-symlink`.
    pub kind: &'static str,
    /// The paths, as `show` resolves them against the state at that patch.
    pub paths: Vec<ShowPathResolution>,
}

/// The state a folded block leaves, for the next listed block to start from.
struct Folded {
    block_id: ObjectId,
    state: NodeLifecycleState,
    /// The horizon of the lineage the block is in (the lineage's root).
    horizon: ObjectId,
}

/// The operations of every block `history` lists, **index-aligned with `history.entries`**. `None` for a block with no single starting state (a block with
/// more than one parent and no mainline, which `show` refuses too; its `kind` says why).
///
/// # Errors
/// Returns an error when a block, a patch or a blob a fold needs cannot be read -- the error `show` of that block would give.
pub fn load_history_operations(
    layout: &RepositoryLayout,
    history: &RefHistory,
) -> Result<Vec<Option<Vec<LogOperation>>>> {
    let snapshot = ObjectReadSnapshot::open(layout)?;
    let object_store = snapshot.with_kept_containers();
    let mut operations: Vec<Option<Vec<LogOperation>>> = vec![None; history.entries.len()];
    let mut text_cache = TextCache::new();
    let mut previous: Option<Folded> = None;
    // Oldest first: the listing is newest first.
    for (index, entry) in history.entries.iter().enumerate().rev() {
        let Some(envelope) = object_store.read_typed(entry.block_id, ObjectType::Block)? else {
            return Err(prikk_error::PrikkError::Integrity(format!(
                "history Block {} is missing{}",
                entry.block_id,
                crate::object_store::index_lost_suffix(&object_store, entry.block_id)
            )));
        };
        let block = BlockPayload::decode_canonical(&envelope.canonical_payload)?;
        let Some(parent) = mainline_or_sole_parent(&block) else {
            previous = None;
            continue;
        };
        let (mut state, lineage) = match (parent, previous.take()) {
            (Some(parent_id), Some(folded)) if folded.block_id == parent_id => {
                (folded.state, Some((parent_id, folded.horizon)))
            }
            _ => {
                text_cache.clear();
                block_starting_state(layout, &object_store, entry.block_id, &block)?
            }
        };
        let mut block_operations = Vec::new();
        fold_block_patches(
            layout,
            &object_store,
            &block.patch_ids,
            &mut state,
            &mut text_cache,
            lineage,
            |patch_id, state_at_patch| {
                let Some(patch) = object_store.read_typed(patch_id, ObjectType::Patch)? else {
                    return Err(prikk_error::PrikkError::Integrity(format!(
                        "missing Patch {patch_id}"
                    )));
                };
                for operation in
                    decode_patch_operations(&patch.canonical_payload, patch.schema_version)?
                {
                    let (kind, paths) =
                        operation_kind_and_paths(&operation, Some(state_at_patch), None);
                    block_operations.push(LogOperation {
                        patch_id,
                        kind,
                        paths,
                    });
                }
                Ok(())
            },
        )?;
        if let Some(slot) = operations.get_mut(index) {
            *slot = Some(block_operations);
        }
        previous = Some(Folded {
            block_id: entry.block_id,
            state,
            horizon: lineage.map_or(entry.block_id, |(_, horizon)| horizon),
        });
    }
    Ok(operations)
}

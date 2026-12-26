//! **Is this block in this ref's history?** (0.60.0 J-2d; written for RFC 172's `--in-history`, 0.61.0, to reuse.)
//!
//! This is the one function that answers the question, and it is a **point of the external review at the cut**, so this comment states exactly what it
//! decides.
//!
//! * **"In the history" means: the block is the ref's tip block, or an ancestor of it through *any* parent.** Every parent counts, a merge's second
//!   parent as much as its mainline: a block that only a merged branch carried is in the history of the ref that merged it. (The state derivation
//!   follows the mainline only; membership is reachability, the question the full-DAG closure [`crate::merge::evidence::ancestors_inclusive`] answers
//!   for a set, answered here with an early exit.)
//! * **The ref's tip is the block the ref's current RefState names**: for a tag ref, the block its tag object names.
//! * **It takes a local ref only, and the type says so.** [`LocalRefName`] is made by [`LocalRefName::parse`], which refuses every `remotes/` name, and the
//!   function takes no other type. A received ref's history is another repository's claim; a caller that wants it asks another question.
//! * **What it does not decide:** whether the block is trusted, sealed by an adopted key, reachable from any other ref, or an *entry* of the ref's own
//!   RefState chain (the listing `log` prints). A block in the history only as a merged branch's parent is in the history and is not an entry.
//! * **A ref with no tip has an empty history:** `Ok(false)` for every block. A block the repository does not hold is `Ok(false)` too (it is nowhere), and
//!   a parent the walk needs and cannot read is an error, never `false`: a history that cannot be read is not a history without the block.

use std::collections::HashSet;

use prikk_error::{PrikkError, Result};
use prikk_object::{BlockPayload, ObjectId, ObjectType};

use crate::foundation::layout::RepositoryLayout;
use crate::object_store::{ObjectReadSnapshot, ObjectReader};
use crate::refs::{RefStore, resolve_ref_tip_block};

/// The name of a **local** ref: one that is not under `remotes/`. The only way to make one is [`LocalRefName::parse`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalRefName(String);

impl LocalRefName {
    /// A local ref's name.
    ///
    /// # Errors
    /// Refuses a `remotes/` name (a received ref), and an empty one.
    pub fn parse(name: &str) -> Result<Self> {
        if name.is_empty() {
            return Err(PrikkError::InvalidName(
                "a ref name must not be empty".to_string(),
            ));
        }
        if name.starts_with("remotes/") {
            return Err(PrikkError::InvalidName(format!(
                "{name} is a received ref; a received ref's history is not read as this repository's own"
            )));
        }
        Ok(Self(name.to_string()))
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Whether `block_id` is in the history of `ref_name`: the ref's tip block, or an ancestor of it through any parent. See the module's comment for what that
/// does and does not decide.
///
/// # Errors
/// Returns an error when the ref's current state, its target or a parent the walk needs cannot be read.
pub fn block_is_in_ref_history(
    layout: &RepositoryLayout,
    ref_name: &LocalRefName,
    block_id: ObjectId,
) -> Result<bool> {
    // The target first (0.61.0 Series 1 part 1, external 061 §3.3): a block the repository does not hold is nowhere, so `Ok(false)`, **even when a held block
    // names it as a parent**. Comparing an id before reading what it names answered `true` for a parent that was never there. An object that is not a block
    // is not in a history of blocks either.
    let object_store = ObjectReadSnapshot::open(layout)?;
    match object_store.read_object(block_id)? {
        Some(held) if held.object_type == ObjectType::Block => {}
        _ => return Ok(false),
    }
    let ref_store = RefStore::new(layout.clone());
    let Some(ref_state_id) = ref_store.read_current_ref_state_id(ref_name.as_str())? else {
        return Ok(false);
    };
    let Some(envelope) = object_store.read_typed(ref_state_id, ObjectType::RefState)? else {
        return Err(crate::refs::missing_ref_state(
            layout,
            Some(ref_name.as_str()),
            ref_state_id,
        ));
    };
    let ref_state = prikk_object::RefStatePayload::decode_canonical(
        &envelope.canonical_payload,
        envelope.schema_version,
    )?;
    let (tip, _) = resolve_ref_tip_block(&object_store, &ref_state)?;
    let mut seen: HashSet<ObjectId> = HashSet::new();
    let mut frontier = vec![tip];
    while let Some(current) = frontier.pop() {
        if current == block_id {
            return Ok(true);
        }
        if !seen.insert(current) {
            continue;
        }
        let Some(envelope) = object_store.read_typed(current, ObjectType::Block)? else {
            return Err(PrikkError::Integrity(format!(
                "history Block {current} is missing{}",
                crate::object_store::index_lost_suffix(&object_store, current)
            )));
        };
        let block = BlockPayload::decode_canonical(&envelope.canonical_payload)?;
        frontier.extend(block.parent_block_ids.iter().copied());
    }
    Ok(false)
}

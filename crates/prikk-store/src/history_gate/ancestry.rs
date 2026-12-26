//! The parent graph: the one walk back over every parent, and the parent a state derivation follows. Here, and not in `merge`, because the
//! judgement of a history ([`super::judge`]) walks it and `merge` asks that judgement before it writes.

use prikk_error::{PrikkError, Result};
use prikk_object::{
    BlockKind, BlockPayload, ObjectEnvelope, ObjectId, ObjectType, RefKind, RefStatePayload,
};

use crate::object_store::ObjectReader;

/// The parent state derivation continues through: mainline only for a `Merge` block (DC-75), the
/// sole parent for `Normal`, none for `Root`. `Some(None)` is genesis, not an error; `None` is a
/// shape this walk cannot follow — a non-`Merge` block with more than one parent, or a `Merge`
/// block with no valid mainline parent.
///
/// `pub(crate)` (RFC 142, stikk 020): `show`'s per-patch block resolution needs the identical
/// parent policy this lineage walk already uses, as its one starting point for a block's own
/// patches -- shared, not re-derived, the same discipline `classify_ref_items` already follows.
pub(crate) fn mainline_or_sole_parent(block: &BlockPayload) -> Option<Option<ObjectId>> {
    if block.kind == BlockKind::Merge {
        let mainline = block.mainline_parent_id?;
        if !block.parent_block_ids.contains(&mainline) {
            return None;
        }
        return Some(Some(mainline));
    }
    match block.parent_block_ids.as_slice() {
        [] => Some(None),
        [parent] => Some(Some(*parent)),
        _ => None,
    }
}

/// Whether `state`, the current RefState of the pointer `ref_name`, **says that local branch is closed**. Where `verify` sets records aside,
/// and where a departure's plan says it will, a branch is closed only when this holds **and** the RefState itself is signed by a key that counts.
pub(crate) fn closes_its_branch(ref_name: &str, state: &ObjectEnvelope) -> bool {
    ref_name.starts_with("heads/")
        && RefStatePayload::decode_canonical(&state.canonical_payload, state.schema_version)
            .is_ok_and(|payload| {
                payload.closed && payload.kind == RefKind::Branch && payload.ref_name == ref_name
            })
}

/// **The one walk back over every parent.** `enter` is asked before a Block is read: `false` skips it and everything only it leads to. `visit`
/// gets each Block entered, with the envelope it was read from.
///
/// **A caller that walks from several roots keeps one set across them, so that a command reads each Block once** (0.66.0 Series 4a): a walk
/// per root reads the same history once per root, which is quadratic where the roots grow with the history. Skipping is sound when everything
/// behind a skipped Block was already walked, or is already known to be what the caller asks about.
pub(crate) fn walk_ancestors(
    object_store: &impl ObjectReader,
    start: ObjectId,
    mut enter: impl FnMut(ObjectId) -> bool,
    mut visit: impl FnMut(ObjectId, ObjectEnvelope, BlockPayload),
) -> Result<()> {
    let mut stack = vec![start];
    while let Some(current) = stack.pop() {
        if !enter(current) {
            continue;
        }
        #[cfg(test)]
        WALKED_BLOCK_READS.with(|reads| reads.set(reads.get() + 1));
        let envelope = read_block_envelope(object_store, current)?;
        let block = BlockPayload::decode_canonical(&envelope.canonical_payload)?;
        crate::validate_block_v2_shape(&block)?;
        stack.extend(block.parent_block_ids.iter().copied());
        visit(current, envelope, block);
    }
    Ok(())
}

/// **Whether `from` holds `target`: `target` is `from` itself, or lies behind it through any parent** (0.71.0 Series 4a). The one predicate *the local branch holds every block this names*
/// asks (a received pointer that hides nothing the branch lacks; a delivery whose tip descends from the branch's tip), over the history `object_store` reads. The walk stops where it finds
/// `target`, and reads each Block once. A Block the walk needs and `object_store` does not hold is the error [`read_block_envelope`] gives.
pub(crate) fn block_reaches(
    object_store: &impl ObjectReader,
    from: ObjectId,
    target: ObjectId,
) -> Result<bool> {
    let mut found = false;
    let mut seen = std::collections::BTreeSet::new();
    walk_ancestors(
        object_store,
        from,
        |id| {
            if id == target {
                found = true;
            }
            !found && seen.insert(id)
        },
        |_, _, _| {},
    )?;
    Ok(found)
}

#[cfg(test)]
std::thread_local! {
    static WALKED_BLOCK_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Test-only: how many Blocks [`walk_ancestors`] has read on this thread.
#[cfg(test)]
pub(crate) fn walked_block_reads_for_test() -> usize {
    WALKED_BLOCK_READS.with(std::cell::Cell::get)
}

/// The Block `block_id`, which must be held.
pub(crate) fn read_block_envelope(
    object_store: &impl ObjectReader,
    block_id: ObjectId,
) -> Result<ObjectEnvelope> {
    object_store
        .read_typed(block_id, ObjectType::Block)?
        .ok_or_else(|| PrikkError::Integrity(format!("missing Block {block_id}")))
}

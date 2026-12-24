//! 0.70.0 fix round 5 (external review 100, §2.1 A): **a bundle that carries an object its own ref does not reach is refused**, before the first write.
//!
//! A bundle holds the whole closure of its ref, so it also carries the objects the receiver already holds. One bit flipped in the payload of such a Patch made it
//! another object: no Block names it, its author signature does not verify, and an import stored it, so that `verify` failed for good and no command removed it.
//! The check is part of [`super::validate_bundle_closure`], so `bundle verify`, `preview`, a plain import and an adopting import all say it.
//!
//! **What a ref reaches**, from the format (every payload field that holds an object id, by object type):
//!
//! | object | names |
//! |---|---|
//! | RefState | `previous_ref_state_id` (RefState), each `required_attestation_ids` (Attestation), `target_object_id` (a Block for a branch, a Tag for a tag) |
//! | Tag | `target_block_id` (Block) |
//! | Attestation | `target_block_id` (Block) |
//! | Block | each `parent_block_ids` (Block; `mainline_parent_id` is one of them), `merge_baseline_block_id` (Block), each `patch_ids` (Patch), `snapshot_blob_ref` (Blob, and the content Blobs its manifest names) |
//! | Patch | the Blobs its operations name (`CreateFile.blob_id`, `ReplaceBinary.old_blob_id` and `new_blob_id`, a file `DeleteNode`'s `old_blob_id`) |
//! | Blob | nothing |
//!
//! `RecognitionClaim` (block, patches, parents), `BlockSummaryCache` and `RecoveryNote` are named by no object, and an export never carries them: carried, they are not reached.
//! A RefUpdate record is not one of the bundle's objects (it is carried beside them and judged by `carried_records::validate`).
//!
//! The walk starts at the bundle's own RefState and follows what is **carried** first. An object that is named and not carried but **held here** (a bundle may leave out what
//! the receiver has) is walked through too, but only while some carried object is still unreached, so an ordinary bundle never reads the receiver's history.

use std::collections::{BTreeMap, BTreeSet};

use prikk_error::{PrikkError, Result};
use prikk_object::{ObjectId, ObjectType, RefKind};

use super::{
    BundleSource, ClosureMetadata, PreparedObject, carried_snapshot_manifest_blob_ids,
    closure_metadata_for,
};
use crate::object_store::{ObjectReadSnapshot, ObjectReader};

/// What `closure` names, as `(type, id)` pairs, for an object of type `object_type`. A Block's snapshot Blob is returned here; the Blobs its manifest names are
/// added by the caller (they need the Blob's bytes).
fn names(object_type: ObjectType, closure: &ClosureMetadata) -> Vec<(ObjectType, ObjectId)> {
    let mut out = Vec::new();
    match object_type {
        ObjectType::RefState => {
            out.extend(
                closure
                    .previous_ref_state_id
                    .map(|id| (ObjectType::RefState, id)),
            );
            out.extend(
                closure
                    .required_attestation_ids
                    .iter()
                    .map(|id| (ObjectType::Attestation, *id)),
            );
            let target_type = match closure.kind {
                Some(RefKind::Tag) => ObjectType::Tag,
                _ => ObjectType::Block,
            };
            out.extend(closure.target_object_id.map(|id| (target_type, id)));
        }
        ObjectType::Tag | ObjectType::Attestation => {
            out.extend(closure.target_block_id.map(|id| (ObjectType::Block, id)));
        }
        ObjectType::Block => {
            out.extend(
                closure
                    .parent_block_ids
                    .iter()
                    .map(|id| (ObjectType::Block, *id)),
            );
            out.extend(
                closure
                    .merge_baseline_block_id
                    .map(|id| (ObjectType::Block, id)),
            );
            out.extend(closure.patch_ids.iter().map(|id| (ObjectType::Patch, *id)));
            out.extend(closure.snapshot_blob_ref.map(|id| (ObjectType::Blob, id)));
        }
        ObjectType::Patch => {
            out.extend(
                closure
                    .referenced_blob_ids
                    .iter()
                    .map(|id| (ObjectType::Blob, *id)),
            );
        }
        _ => {}
    }
    out
}

/// The content Blobs the manifest of snapshot Blob `snapshot_id` names: from the bundle when it carries it, else from the receiver.
fn snapshot_content_blobs(
    source: &mut BundleSource,
    prepared: &[PreparedObject],
    index_by_id: &BTreeMap<ObjectId, usize>,
    membership: &BTreeMap<ObjectId, ObjectType>,
    local: Option<&ObjectReadSnapshot>,
    snapshot_id: ObjectId,
) -> Result<Vec<ObjectId>> {
    if membership.get(&snapshot_id) == Some(&ObjectType::Blob) {
        if let Some(&index) = index_by_id.get(&snapshot_id) {
            return carried_snapshot_manifest_blob_ids(source, prepared, index);
        }
    }
    let Some(envelope) = local.and_then(|snapshot| {
        snapshot
            .read_typed(snapshot_id, ObjectType::Blob)
            .ok()
            .flatten()
    }) else {
        return Ok(Vec::new());
    };
    let manifest = crate::snapshot::SnapshotManifest::decode(
        &crate::blob_access::decode_snapshot_blob(&envelope.canonical_payload)?,
    )?;
    Ok(manifest
        .entries
        .iter()
        .filter_map(|entry| match &entry.content {
            crate::state_root::StateRootContent::Blob(blob_id) => Some(*blob_id),
            crate::state_root::StateRootContent::Symlink(_) => None,
        })
        .collect())
}

/// Refuse a bundle that carries an object its own RefState does not reach (module doc). The first such object, by type and id, is named.
///
/// # Errors
/// `MalformedData` naming the object; a read of the receiver or a decode of a carried checkpoint that fails.
#[allow(clippy::too_many_arguments)]
pub(super) fn require_every_object_reached(
    source: &mut BundleSource,
    prepared: &[PreparedObject],
    index_by_id: &BTreeMap<ObjectId, usize>,
    membership: &BTreeMap<ObjectId, ObjectType>,
    closure_by_id: &BTreeMap<ObjectId, ClosureMetadata>,
    local: Option<&ObjectReadSnapshot>,
    ref_state_id: ObjectId,
) -> Result<()> {
    let mut remaining: BTreeSet<(ObjectType, ObjectId)> = membership
        .iter()
        .map(|(id, object_type)| (*object_type, *id))
        .collect();
    let mut reached: BTreeSet<ObjectId> = BTreeSet::new();
    let mut carried_stack = vec![(ObjectType::RefState, ref_state_id)];
    let mut held_stack: Vec<(ObjectType, ObjectId)> = Vec::new();
    loop {
        let next = carried_stack.pop().or_else(|| {
            if remaining.is_empty() {
                None
            } else {
                held_stack.pop()
            }
        });
        let Some((object_type, id)) = next else {
            break;
        };
        if !reached.insert(id) {
            continue;
        }
        let mut named: Vec<(ObjectType, ObjectId)>;
        let carried = membership.get(&id) == Some(&object_type);
        if carried {
            remaining.remove(&(object_type, id));
            named = closure_by_id
                .get(&id)
                .map(|closure| names(object_type, closure))
                .unwrap_or_default();
        } else {
            let Some(envelope) =
                local.and_then(|snapshot| snapshot.read_typed(id, object_type).ok().flatten())
            else {
                continue;
            };
            let (_, closure) = closure_metadata_for(&envelope, None)?;
            named = names(object_type, &closure);
        }
        if object_type == ObjectType::Block {
            let snapshot = named
                .iter()
                .find(|(named_type, _)| *named_type == ObjectType::Blob)
                .map(|(_, blob_id)| *blob_id);
            if let Some(snapshot_id) = snapshot {
                for blob_id in snapshot_content_blobs(
                    source,
                    prepared,
                    index_by_id,
                    membership,
                    local,
                    snapshot_id,
                )? {
                    named.push((ObjectType::Blob, blob_id));
                }
            }
        }
        for (named_type, named_id) in named {
            if membership.get(&named_id) == Some(&named_type) {
                carried_stack.push((named_type, named_id));
            } else {
                held_stack.push((named_type, named_id));
            }
        }
    }
    if let Some((object_type, id)) = remaining.iter().next() {
        return Err(PrikkError::MalformedData(format!(
            "bundle carries {object_type} {id}, which nothing in the bundle names: the file is damaged, or it was not made by `prikk bundle export`; ask the sender for it again -- \
             refusing the whole bundle, no partial write"
        )));
    }
    Ok(())
}

/// Refuse a bundle that carries a Block or a RefState with no MAINTAINER signature (the first by id).
///
/// # Errors
/// `MalformedData` naming the object.
pub(super) fn require_every_publication_signed(
    membership: &BTreeMap<ObjectId, ObjectType>,
    closure_by_id: &BTreeMap<ObjectId, ClosureMetadata>,
) -> Result<()> {
    for (id, object_type) in membership {
        if !matches!(object_type, ObjectType::Block | ObjectType::RefState) {
            continue;
        }
        if closure_by_id
            .get(id)
            .is_some_and(|closure| !closure.has_maintainer_signature)
        {
            return Err(PrikkError::MalformedData(format!(
                "bundle carries {object_type} {id} with no maintainer signature: no key could ever vouch for it here; the file is damaged, or it was not made by `prikk bundle export`; ask the sender for it again -- \
                 refusing the whole bundle, no partial write"
            )));
        }
    }
    Ok(())
}

//! RFC 115 Stage 1 (design-v1.md §5, D4) — the patch-set digest: a canonical value over the set of
//! patch ids reachable from a ref, answering "are these two repositories the same?" at the level
//! where identity actually holds (RFC 115 §2.5-§2.7). Shaped like `state_root.rs`, not `id.rs`: a
//! comparison value, not a storable object -- a dedicated newtype, never an `ObjectId`, and no
//! `(object_type, schema_version)` pair.
//!
//! **RFC 117 T1: `PatchSetDigest` itself now lives in `prikk-object`**, re-exported here unchanged
//! (see this module's own `pub use` below) -- `TagPayload` carries one as its field 6, and
//! `prikk-object` cannot depend on `prikk-store`. Every function that *computes* a digest stays
//! here, the same split `MerkleRoot` (`prikk-object`) and `compute_state_root` (`prikk-store`)
//! already have.
//!
//! **Ref-kind support, per `RFC-115-stage-1-reachable-set-ruling-v1.md`:**
//! - `heads/*` (`RefKind::Branch`): `target_object_id` names the Block directly.
//! - `tags/*` (`RefKind::Tag`): `target_object_id` names a Tag object one hop away from the Block
//!   (`tag.rs`'s own model: "ref -> tag object -> block"); this module resolves that second hop
//!   itself, which `export_bundle` does not (`bundle-export-tag-ref-gap-v1.md`, a separate defect,
//!   not fixed here). The digest is the digest of the target Block's own patch-set closure only --
//!   the Tag object carries a name, an optional message and a signature, none of which are patches,
//!   and folding them in would make two repositories holding identical patches compare unequal over
//!   tag metadata, which inverts the whole purpose (ruling §2.2).
//! - `remotes/*` (received pointers): **refused explicitly**, not resolved. Not a difficulty --
//!   `received_index.rs`'s resolution is straightforward -- but the received namespace is precisely
//!   what patch-level exchange itself restructures (design D2/D5), and its digest semantics belong
//!   to Stage 3, not assumed here. Refusing by name check, before any `RefStore` lookup, so the
//!   error names the real reason rather than a misleading "ref does not exist" (ruling §2.3).
//! - Closed refs need no special case: `RefStatePayload.closed` gates further publication, it does
//!   not change what `target_object_id` names (ruling §2.4).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use prikk_error::{PrikkError, Result};
use prikk_hash::sha256;
use prikk_object::{BlockPayload, ObjectId, ObjectType, RecognitionClaimPayload, RefStatePayload};

use crate::foundation::container::decode_container_records;
use crate::foundation::fsutil::read_file_if_exists;
use crate::foundation::layout::{ContainerSlot, RepositoryLayout, persisted_object_types};
use crate::merge::evidence::ancestors_inclusive;
use crate::object_store::{ObjectReadSnapshot, ObjectReader};
use crate::refs::{RefStore, resolve_ref_tip_block};

/// RFC 117 T1: the newtype itself now lives in `prikk-object` (`TagPayload` carries one, and
/// `prikk-object` cannot depend on this crate) -- re-exported here so every existing
/// `crate::patch_set_digest::PatchSetDigest` / `prikk_store::PatchSetDigest` path keeps resolving
/// to the same type, unchanged. Every function below that *computes* one stays here, matching
/// `MerkleRoot`/`compute_state_root`'s own split.
pub use prikk_object::PatchSetDigest;

const PATCH_SET_DIGEST_DOMAIN: &[u8] = b"PRIKK-PATCH-SET-DIGEST-v1";

/// Construct the exact preimage over an already-sorted, deduplicated, strictly-ascending slice of
/// patch ids. **Identity-bearing** (documented in `release-compatibility.md`'s frozen list): two
/// prikk versions must produce identical bytes over the same patch set, or the comparison this
/// digest exists for means nothing across an upgrade.
pub fn patch_set_digest_preimage(patch_ids: &[ObjectId]) -> Result<Vec<u8>> {
    if !prikk_object::canonical::is_strictly_sorted(patch_ids) {
        return Err(PrikkError::Integrity(
            "patch-set digest input is not strictly sorted and deduplicated".to_string(),
        ));
    }
    let count = u64::try_from(patch_ids.len())
        .map_err(|_| PrikkError::Integrity("patch-set digest count exceeds u64".to_string()))?;
    let mut preimage = Vec::with_capacity(PATCH_SET_DIGEST_DOMAIN.len() + 8 + patch_ids.len() * 32);
    preimage.extend_from_slice(PATCH_SET_DIGEST_DOMAIN);
    preimage.extend_from_slice(&count.to_be_bytes());
    for patch_id in patch_ids {
        preimage.extend_from_slice(patch_id.as_bytes());
    }
    Ok(preimage)
}

/// Compute the patch-set digest over an already-sorted, deduplicated slice of patch ids. The count
/// is hashed even when `patch_ids` is empty, so an empty set is distinguishable from a degenerate
/// one (matching `state_root.rs`'s own empty-case discipline, `compute_state_root`).
pub fn compute_patch_set_digest(patch_ids: &[ObjectId]) -> Result<PatchSetDigest> {
    Ok(PatchSetDigest(sha256(&patch_set_digest_preimage(
        patch_ids,
    )?)))
}

/// Every patch id reachable from `tip_block_id`'s ancestry, sorted and deduplicated -- the same
/// closure `export_bundle` walks (`bundle.rs:189,208-209`), narrowed to patch ids only (no blobs,
/// no attestations: Stage 1's scope is the patch set, nothing else, per the handoff's §6).
pub fn patch_ids_reachable_from_block(
    object_store: &impl ObjectReader,
    tip_block_id: ObjectId,
) -> Result<Vec<ObjectId>> {
    let ancestors = ancestors_inclusive(object_store, tip_block_id)?;
    let mut patch_ids: BTreeSet<ObjectId> = BTreeSet::new();
    for block in ancestors.values() {
        patch_ids.extend(block.patch_ids.iter().copied());
    }
    Ok(patch_ids.into_iter().collect())
}

/// Compute the patch-set digest for the closure reachable from `tip_block_id` directly -- the
/// block-rooted core, ref-resolution-agnostic, so a caller that has already resolved a ref through
/// any mechanism (`RefStore`, a received pointer, a future one) can reach the same computation
/// without this module re-deriving how to resolve it.
pub fn compute_patch_set_digest_from_block(
    object_store: &impl ObjectReader,
    tip_block_id: ObjectId,
) -> Result<PatchSetDigest> {
    compute_patch_set_digest(&patch_ids_reachable_from_block(object_store, tip_block_id)?)
}

/// RFC 117 T7: the digest and the count together, over one traversal -- `patch_count` is not new
/// information (`patch_set_digest_preimage` already hashes it), so a caller populating both of a
/// `TagPayload`'s field 6/7 should never pay for `patch_ids_reachable_from_block`'s own
/// `ancestors_inclusive` walk twice.
pub fn compute_patch_set_digest_and_count_from_block(
    object_store: &impl ObjectReader,
    tip_block_id: ObjectId,
) -> Result<(PatchSetDigest, u64)> {
    let patch_ids = patch_ids_reachable_from_block(object_store, tip_block_id)?;
    let count = crate::foundation::fsutil::len_to_u64(patch_ids.len())?;
    Ok((compute_patch_set_digest(&patch_ids)?, count))
}

/// Resolve `ref_name` to its target Block, per this module's own doc: `heads/*` directly, `tags/*`
/// through the Tag object's own `target_block_id` (the two-hop core itself is
/// `refs::resolve_ref_tip_block`, shared with `bundle.rs` and `patch_exchange.rs`). `remotes/*` is
/// refused explicitly before any `RefStore` lookup is attempted, so the refusal names the real
/// reason (ruling §2.3) rather than a misleading "ref does not exist".
fn resolve_ref_to_tip_block(
    layout: &RepositoryLayout,
    object_store: &impl ObjectReader,
    ref_name: &str,
) -> Result<ObjectId> {
    if ref_name.starts_with("remotes/") {
        return Err(PrikkError::Integrity(format!(
            "patch-set digest does not cover a received ref ({ref_name}); it covers local branches and tags"
        )));
    }
    let ref_store = RefStore::new(layout.clone());
    let Some(ref_state_id) = ref_store.read_current_ref_state_id(ref_name)? else {
        return Err(PrikkError::Integrity(format!(
            "ref {ref_name} does not exist, nothing to compute a patch-set digest for"
        )));
    };
    tip_block_of_ref_state(object_store, ref_state_id)
}

/// [`tip_block_of_ref_state`] for the crate (0.73.0: the tips a command's landing is judged against).
pub(crate) fn tip_block_of(
    object_store: &impl ObjectReader,
    ref_state_id: ObjectId,
) -> Result<ObjectId> {
    tip_block_of_ref_state(object_store, ref_state_id)
}

/// The tip Block of the RefState a pointer names (0.59.0 RS2c: the digests take **one** pointer read -- a caller that listed the pointers passes each
/// RefState id here instead of reading the ref's pointer a second time).
fn tip_block_of_ref_state(
    object_store: &impl ObjectReader,
    ref_state_id: ObjectId,
) -> Result<ObjectId> {
    let ref_state_envelope = object_store
        .read_typed(ref_state_id, ObjectType::RefState)?
        .ok_or_else(|| crate::refs::missing_ref_state_in(object_store, None, ref_state_id))?;
    let ref_state_payload = RefStatePayload::decode_canonical(
        &ref_state_envelope.canonical_payload,
        ref_state_envelope.schema_version,
    )?;
    let (target_block_id, _tag_envelope) = resolve_ref_tip_block(object_store, &ref_state_payload)?;
    Ok(target_block_id)
}

/// **The patches one ref's own history holds** (0.73.0): those of the blocks reachable from its tip, empty for a ref that is not there (and for a received ref, which this is not asked of). What
/// `sync seal` and the adopting imports count a retired AUTHOR key's work among.
///
/// # Errors
/// A read of the ref, a block or a patch that fails.
pub fn patch_ids_in_ref(layout: &RepositoryLayout, ref_name: &str) -> Result<Vec<ObjectId>> {
    if ref_name.starts_with("remotes/") {
        return Ok(Vec::new());
    }
    let snapshot = ObjectReadSnapshot::open(layout)?;
    let Some(ref_state_id) = RefStore::new(layout.clone()).read_current_ref_state_id(ref_name)?
    else {
        return Ok(Vec::new());
    };
    let tip = tip_block_of_ref_state(&snapshot, ref_state_id)?;
    patch_ids_reachable_from_block(&snapshot, tip)
}

/// The ref-rooted entry point, and the one two independent repositories can actually use: neither
/// side can name the other's Block id (that is the premise the digest exists to work around, RFC
/// 115 design §7), so a Block-rooted call alone would not serve the digest's own purpose.
pub fn compute_patch_set_digest_for_ref(
    layout: &RepositoryLayout,
    ref_name: &str,
) -> Result<PatchSetDigest> {
    let snapshot = ObjectReadSnapshot::open(layout)?;
    #[cfg(test)]
    crate::refs::view_hooks::run("digest-after-snapshot");
    // 0.59.0 RS2b: the pointer is read after the snapshot opened, so the ids it names are looked up through the fresh-on-miss reader.
    let object_store = crate::refs::PointerFreshReader::over(layout, &snapshot);
    let tip_block_id = resolve_ref_to_tip_block(layout, &object_store, ref_name)?;
    compute_patch_set_digest_from_block(&object_store, tip_block_id)
}

/// RFC 117 T2: the outcome of [`resolve_patch_set_digest`]. `NotHeld` is not an error -- the
/// ordinary "you have not synced that far yet" case -- and ambiguity is never a variant here:
/// design T2 rules more-than-one-match a refusal, so a caller cannot accidentally proceed on an
/// ambiguous answer by pattern-matching past it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatchSetResolution {
    /// No local block reachable from any `heads/*`/`tags/*` ref has this patch set.
    NotHeld,
    /// Exactly one local block has this patch set.
    Resolved(ObjectId),
}

/// RFC 117 T2: resolve a patch-set digest to the local block it names, among every block reachable
/// from any local `heads/*`/`tags/*` ref (`remotes/*` excluded -- unsealed received history the
/// operator has not adopted, consistent with `resolve_ref_to_tip_block`'s own refusal of it).
///
/// **Single pass over the reachable block DAG, not a per-candidate re-walk** (§3): a naive
/// "for each candidate block, re-walk its ancestry" is O(blocks × closure), the same shape that made
/// `verify` roughly O(N³) before RFC 111. Instead this computes every candidate's patch-closure
/// *once*, in topological (parents-before-children) order -- the same Kahn's-algorithm scaffolding
/// `merge_evidence::topological_order` and `order_claims_for_sealing` already use for their own,
/// different orderings, restated here rather than shared (each has its own node/edge shape) --
/// accumulating each block's closure from its parents' already-computed closures plus its own
/// `patch_ids`. A parent's closure is **moved**, not cloned, into its child whenever that child is
/// its last remaining consumer (the ordinary single-parent, single-child case, i.e. most of any real
/// history) -- cloned only at genuine fan-out (a block with more than one child in the candidate
/// set, or a merge
/// block with more than one parent) -- and dropped entirely once every consumer has taken it. Peak
/// memory therefore tracks the DAG's width, not its length.
///
/// **RFC 117 T7: `patch_count` prunes before hashing, and is never trusted alone.** Stage 2 measured
/// this function at O(N²) for one long linear branch: every candidate's closure had to be *hashed in
/// full* to compare against the caller's opaque target, because `PatchSetDigest` alone reveals
/// nothing about the closure it summarizes -- no candidate could be skipped. `patch_count` is not new
/// information (`patch_set_digest_preimage` already hashes `DOMAIN ‖ count ‖ sorted ids`); it exposes
/// a fact the digest already commits to, cheaply enough to compare before hashing rather than after.
/// The comparison is inserted **into** the existing single pass below (`closure.len()` against the
/// caller's `patch_count`, immediately before the existing `compute_patch_set_digest` call) -- no
/// second traversal, no materializing every closure up front, and the move/clone-on-fan-out scheme
/// is untouched. In a linear history closure sizes are 1, 2, 3, … N, all distinct, so exactly one
/// candidate is ever hashed; O(N²) collapses to O(N log N) (RFC 117 stage 2a report has the
/// remeasured numbers). A branchy history prunes less completely but still enormously.
///
/// **The count is a hint that prunes, never an authority (design §9.4): a wrong `patch_count` can
/// only cause the right candidate to be skipped (→ `NotHeld`) or extra candidates to be hashed (→
/// slower) -- it can never produce a wrong resolution, because the digest still has to match.** The
/// same tried-not-trusted shape D6 §11.6 already established for a different object, one field over.
/// A tag whose count disagrees with its own digest is simply self-inconsistent and never resolves.
///
/// **Two or more matching blocks refuse, naming every one** -- never picked, never the ref tip,
/// never the newest. Ambiguity is reachable in production, not only in fixtures: since RFC 115
/// Stage 4, accepted patches are sealed locally, so two branches can seal the same accepted patch
/// set in a different order, giving the same patch-set digest and two distinct block ids (every
/// block has at least one patch -- `seal`/`merge_execute` both refuse an empty one -- so this can
/// only happen via a genuinely different patch order, not an accidentally-shared closure).
pub fn resolve_patch_set_digest(
    layout: &RepositoryLayout,
    digest: PatchSetDigest,
    patch_count: u64,
) -> Result<PatchSetResolution> {
    let snapshot = ObjectReadSnapshot::open(layout)?;
    // 0.59.0 RS2b: the pointers are read after the snapshot opened, so the ids they name are looked up through the fresh-on-miss reader.
    let object_store = crate::refs::PointerFreshReader::over(layout, &snapshot);
    let ref_store = RefStore::new(layout.clone());

    // §2's candidate set: every block reachable from any local heads/*-or-tags/* ref. Reuses this
    // module's own `resolve_ref_to_tip_block` (not a fifth ref-tip resolution copy) and
    // `merge_evidence::ancestors_inclusive` (not a third traversal) -- `list_ref_pointers` itself
    // never names a `remotes/*` entry, since received pointers live in a wholly separate index
    // (`received_index.rs`), so no explicit exclusion is needed here beyond what both already do.
    let mut candidates: BTreeMap<ObjectId, BlockPayload> = BTreeMap::new();
    for pointer in ref_store.list_ref_pointers()? {
        let tip_block_id = tip_block_of_ref_state(&object_store, pointer.ref_state_id)?;
        candidates.extend(ancestors_inclusive(&object_store, tip_block_id)?);
    }

    // Build the forward (parent -> child) edges and each block's remaining-parent/remaining-child
    // counts. Every parent of a candidate block is itself a candidate: `ancestors_inclusive` walks
    // all the way to genesis for each tip, so the union above is already closed under "parent of".
    let mut remaining_parents: BTreeMap<ObjectId, usize> = BTreeMap::new();
    let mut children: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
    for (&block_id, block) in &candidates {
        remaining_parents.insert(block_id, block.parent_block_ids.len());
        for &parent_id in &block.parent_block_ids {
            children.entry(parent_id).or_default().push(block_id);
        }
    }
    let mut remaining_children: BTreeMap<ObjectId, usize> = candidates
        .keys()
        .map(|&block_id| {
            let count = children.get(&block_id).map_or(0, Vec::len);
            (block_id, count)
        })
        .collect();

    let mut ready: Vec<ObjectId> = remaining_parents
        .iter()
        .filter(|&(_, &count)| count == 0)
        .map(|(&block_id, _)| block_id)
        .collect();
    ready.sort_unstable();
    let mut queue: VecDeque<ObjectId> = ready.into();

    let mut live_closures: BTreeMap<ObjectId, BTreeSet<ObjectId>> = BTreeMap::new();
    let mut matches: Vec<ObjectId> = Vec::new();

    while let Some(block_id) = queue.pop_front() {
        let block = candidates.get(&block_id).ok_or_else(|| {
            PrikkError::Integrity(
                "patch-set digest resolution lost a tracked candidate -- internal inconsistency"
                    .to_string(),
            )
        })?;

        let mut closure: BTreeSet<ObjectId> = BTreeSet::new();
        for &parent_id in &block.parent_block_ids {
            let parent_closure =
                take_parent_closure(parent_id, &mut live_closures, &mut remaining_children)?;
            if closure.is_empty() {
                // First parent (the overwhelmingly common single-parent case): move it in directly
                // rather than merging into an empty set.
                closure = parent_closure;
            } else {
                closure.extend(parent_closure);
            }
        }
        closure.extend(block.patch_ids.iter().copied());

        // RFC 117 T7 §9.2: the size is free -- this pass already built the set -- so try it before
        // paying for a hash. A mismatch here only ever means "not this candidate," never "not a
        // match despite matching," since a size match alone never enters `matches`: the digest
        // comparison below still has to agree too.
        if crate::foundation::fsutil::len_to_u64(closure.len())? == patch_count {
            let sorted: Vec<ObjectId> = closure.iter().copied().collect();
            if compute_patch_set_digest(&sorted)? == digest {
                matches.push(block_id);
            }
        }

        if remaining_children.get(&block_id).copied().unwrap_or(0) > 0 {
            live_closures.insert(block_id, closure);
        }

        for &child_id in children.get(&block_id).into_iter().flatten() {
            let entry = remaining_parents.get_mut(&child_id).ok_or_else(|| {
                PrikkError::Integrity(
                    "patch-set digest resolution lost a tracked child -- internal inconsistency"
                        .to_string(),
                )
            })?;
            *entry -= 1;
            if *entry == 0 {
                queue.push_back(child_id);
            }
        }
    }

    match matches.len() {
        0 => Ok(PatchSetResolution::NotHeld),
        1 => {
            let block_id = matches.pop().ok_or_else(|| {
                PrikkError::Integrity(
                    "patch-set digest resolution: exactly one match reported but none present -- \
                     internal inconsistency"
                        .to_string(),
                )
            })?;
            Ok(PatchSetResolution::Resolved(block_id))
        }
        _ => {
            matches.sort_unstable();
            let names = matches
                .iter()
                .map(ObjectId::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            Err(PrikkError::Integrity(format!(
                "patch-set digest resolves to {} distinct local blocks, refusing to pick: {names}",
                matches.len()
            )))
        }
    }
}

/// Take one parent's already-computed closure for a child now consuming it: **moved** out of
/// `live_closures` if this is the parent's last remaining child (the ordinary case), **cloned** if
/// other children still need it. Either way the parent's own remaining-child count is decremented,
/// and its stored closure is dropped once that count reaches zero.
fn take_parent_closure(
    parent_id: ObjectId,
    live_closures: &mut BTreeMap<ObjectId, BTreeSet<ObjectId>>,
    remaining_children: &mut BTreeMap<ObjectId, usize>,
) -> Result<BTreeSet<ObjectId>> {
    let count = remaining_children.get_mut(&parent_id).ok_or_else(|| {
        PrikkError::Integrity(
            "patch-set digest resolution lost a parent's remaining-child count -- internal \
             inconsistency"
                .to_string(),
        )
    })?;
    *count = count.checked_sub(1).ok_or_else(|| {
        PrikkError::Integrity(
            "patch-set digest resolution consumed a parent's closure more times than it has \
             children -- internal inconsistency"
                .to_string(),
        )
    })?;
    if *count == 0 {
        live_closures.remove(&parent_id).ok_or_else(|| {
            PrikkError::Integrity(format!(
                "patch-set digest resolution: parent {parent_id} has no live closure to take"
            ))
        })
    } else {
        live_closures.get(&parent_id).cloned().ok_or_else(|| {
            PrikkError::Integrity(format!(
                "patch-set digest resolution: parent {parent_id} has no live closure to clone"
            ))
        })
    }
}

/// D2's derived query (design-v1.md §3, RFC 115 Stage 3 §5): **no new container, no stored pending
/// state.** "Accepted but unsealed" is computed, every time it's asked:
///
/// > patch objects present in this repository, minus the patch ids reachable from any block.
///
/// Enumerates stored patches the way `verify/objects.rs:163` enumerates objects
/// (`persisted_object_types()` → per-type container → `decode_container_records`, narrowed here to
/// `ObjectType::Patch` alone, factored into `all_held_patch_ids` since 0.56.0 step 3g so
/// `patch_ids_pending` can reuse the identical enumeration) and reuses this module's own
/// `patch_ids_reachable_from_block` for the subtrahend, over every local ref's tip -- the same
/// ancestry walk `export_bundle` and this module's own digest already share, not a second one.
///
/// **0.56.0 step 1b: lives here, not in `patch_exchange`** (where it was built in step 1a/1a2),
/// because `show` needs it too and cannot reach into `patch_exchange` -- the boundary-check gate's
/// own `exchange-subsystem` rule restricts that module to its own subsystem (`archive`, `bundle`,
/// `patch_exchange`, `sync_negotiation`, `seal_from_accepted`), `doctor`, and test code, and `show`
/// is none of those. `patch_set_digest` already has no such restriction and already hosts
/// `patch_ids_reachable_from_block`, the exact sibling query this one builds on -- re-exported from
/// `patch_exchange` unchanged, so every existing caller there keeps resolving the same name.
pub fn accepted_but_unsealed_patch_ids(layout: &RepositoryLayout) -> Result<Vec<ObjectId>> {
    let all_patch_ids = all_held_patch_ids(layout)?;

    // 0.59.0 RS2b: the pointers are read first and the snapshot opened after them (the Patch container scan above stays first: "held and not
    // reachable from any ref" reads the later-written store, the pointers, last).
    let pointers = RefStore::new(layout.clone()).list_ref_pointers()?;
    let object_store = ObjectReadSnapshot::open(layout)?;
    let mut reachable: BTreeSet<ObjectId> = BTreeSet::new();
    for pointer in pointers {
        reachable.extend(reachable_patch_ids_from_ref_state(
            &object_store,
            &pointer.ref_name,
            pointer.ref_state_id,
        )?);
    }

    Ok(all_patch_ids.difference(&reachable).copied().collect())
}

/// Every patch id this repository holds (a `Patch` object present in the `Patch` container),
/// sorted and deduplicated. Factored out of [`accepted_but_unsealed_patch_ids`] (0.56.0 step 3g)
/// so [`patch_ids_pending`] can reuse the identical by-type enumeration without a second copy of
/// the same container-walk shape -- behavior of `accepted_but_unsealed_patch_ids` itself is
/// unchanged by this split (the same bytes are read, decoded and inserted, in the same order).
pub(crate) fn all_held_patch_ids(layout: &RepositoryLayout) -> Result<BTreeSet<ObjectId>> {
    debug_assert!(
        persisted_object_types().contains(&ObjectType::Patch),
        "Patch must remain a persisted, containerized object type"
    );

    #[cfg(test)]
    let _whole_read_scope =
        crate::foundation::fsutil::whole_read_guard::declare("type-enumeration");
    let container_path = layout.container_slot_path(ObjectType::Patch, ContainerSlot::A);
    let relative = layout.repository_relative(&container_path)?;
    let mut all_patch_ids: BTreeSet<ObjectId> = BTreeSet::new();
    if let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative)? {
        let replay = decode_container_records(ObjectType::Patch, &bytes)?;
        for record in replay.records {
            all_patch_ids.insert(record.envelope.object_id());
        }
    }
    Ok(all_patch_ids)
}

/// Resolve one ref pointer's tip block to its own reachable patch ids: `RefState` read -> decode
/// -> [`resolve_ref_tip_block`] -> [`patch_ids_reachable_from_block`]. [`accepted_but_unsealed_patch_ids`]'s
/// own loop over local ref pointers calls this (`pointer_name` is only ever used for the error
/// message, so a `remotes/...` name would read naturally too, though nothing calls it with one
/// today -- 0.56.0 step 3g removed [`patch_ids_pending`]'s own former received-pointer loop, since
/// [`patch_ids_named_by_any_held_block`]'s subtraction already covers what it covered, see that
/// function's own doc).
pub(crate) fn reachable_patch_ids_from_ref_state(
    object_store: &ObjectReadSnapshot,
    pointer_name: &str,
    ref_state_id: ObjectId,
) -> Result<Vec<ObjectId>> {
    let ref_state_envelope = object_store
        .read_typed(ref_state_id, ObjectType::RefState)?
        .ok_or_else(|| {
            crate::refs::missing_ref_state_in(object_store, Some(pointer_name), ref_state_id)
        })?;
    let ref_state_payload = RefStatePayload::decode_canonical(
        &ref_state_envelope.canonical_payload,
        ref_state_envelope.schema_version,
    )?;
    let (tip_block_id, _tag_envelope) = resolve_ref_tip_block(object_store, &ref_state_payload)?;
    patch_ids_reachable_from_block(object_store, tip_block_id)
}

/// 0.56.0 step 3g (design review v2's A1 ruling): every patch id named by **any** held Block's
/// own `patch_ids`, a full scan over every held Block -- not a ref-reachability walk. This is
/// `sealed` membership under the new rule, and the one genuinely new predicate this round builds
/// (checked against `patch_set_digest.rs`, `show.rs` and `patch_exchange.rs`: nothing already
/// answers this exact question).
///
/// **Why reachability is the wrong test, with the two objects that expose it:** a rolled-back
/// block, or a block a `received remove` orphaned, is still named by its own Block object -- still
/// held -- even though no ref (local or received) reaches it any more. A.1's own table requires
/// both to read `sealed`, "specifically *because* their own Block object is still held, even
/// though no ref reaches that Block any more." Reachability-based membership (the shape
/// [`accepted_but_unsealed_patch_ids`] and the former `patch_ids_pending_excluding_received` both
/// used) gets both wrong.
///
/// **This also makes a separate received-pointer subtraction unnecessary** (the former
/// `patch_ids_pending_excluding_received`'s own second loop): a patch sealed into a *received*
/// history's own Block is, by construction, named by that Block (`archive import`/`bundle import`
/// write the Block into this repository's own object store even for a `remotes/*` landing, never
/// only into a side channel the object store itself does not hold), so this subtraction alone
/// already excludes it, with no separate received-pointer walk needed at all.
///
/// Shared by [`patch_ids_pending`] (the `sync pending`/`pending_patches_with_claims` base
/// membership) and `show.rs` directly (its own bare-Patch classification) -- the design review's
/// own requirement, "one predicate... it must not be a second copy."
pub fn patch_ids_named_by_any_held_block(layout: &RepositoryLayout) -> Result<BTreeSet<ObjectId>> {
    debug_assert!(
        persisted_object_types().contains(&ObjectType::Block),
        "Block must remain a persisted, containerized object type"
    );

    #[cfg(test)]
    let _whole_read_scope =
        crate::foundation::fsutil::whole_read_guard::declare("type-enumeration");
    let container_path = layout.container_slot_path(ObjectType::Block, ContainerSlot::A);
    let relative = layout.repository_relative(&container_path)?;
    let mut named: BTreeSet<ObjectId> = BTreeSet::new();
    if let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative)? {
        let replay = decode_container_records(ObjectType::Block, &bytes)?;
        for record in replay.records {
            let block = BlockPayload::decode_canonical(&record.envelope.canonical_payload)?;
            named.extend(block.patch_ids.iter().copied());
        }
    }
    Ok(named)
}

/// 0.56.0 step 3g (A1 ruling): every patch id named by **any** held `RecognitionClaim`'s own
/// `patch_ids`, a full scan over every held claim -- membership alone, never a claim's own
/// signature outcome: `pending_patches_with_claims` reports the signature separately and never
/// gates the listing on it (0.56.0 step 1a2's own "a reader reports; it does not refuse" rule),
/// and this function answers only "does a held claim name this patch at all," the same question
/// either way.
///
/// Private: only [`patch_ids_pending`] needs the whole-repository set. `show`'s own bare-Patch
/// classification instead checks one patch id at a time, through `recognition_claim::
/// claims_naming_patch`, which it already calls for the identical reason (the right-sized tool for
/// "does a claim name this one patch," not a second whole-container scan reused awkwardly).
///
/// **0.72.0: a claim in `taken_back` (the log of work taken back, last record *unaccepted*) names nothing here**: its patches are held and are no longer accepted.
fn patch_ids_named_by_any_held_claim(
    layout: &RepositoryLayout,
    taken_back: &BTreeSet<ObjectId>,
) -> Result<BTreeSet<ObjectId>> {
    debug_assert!(
        persisted_object_types().contains(&ObjectType::RecognitionClaim),
        "RecognitionClaim must remain a persisted, containerized object type"
    );

    #[cfg(test)]
    let _whole_read_scope =
        crate::foundation::fsutil::whole_read_guard::declare("type-enumeration");
    let container_path = layout.container_slot_path(ObjectType::RecognitionClaim, ContainerSlot::A);
    let relative = layout.repository_relative(&container_path)?;
    let mut named: BTreeSet<ObjectId> = BTreeSet::new();
    if let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative)? {
        let replay = decode_container_records(ObjectType::RecognitionClaim, &bytes)?;
        for record in replay.records {
            if taken_back.contains(&record.envelope.object_id()) {
                continue;
            }
            let payload =
                RecognitionClaimPayload::decode_canonical(&record.envelope.canonical_payload)?;
            named.extend(payload.patch_ids.iter().copied());
        }
    }
    Ok(named)
}

/// `sync pending`'s own view, and the predicate `show` shares (0.56.0 step 3g; design review v2's
/// A1 ruling, option (iv)): every held patch named by a held claim and named by no held Block.
///
/// **Renamed from `patch_ids_pending_excluding_received`** (0.56.0 step 1a2). That function's own
/// received-pointer subtraction is now redundant, not merely renamed away -- see
/// [`patch_ids_named_by_any_held_block`]'s own doc for why its subtraction alone already covers
/// what the received-pointer walk covered.
///
/// **`sync seal` is unchanged**: [`accepted_but_unsealed_patch_ids`] (`seal_from_accepted_claim`'s
/// own gate) is a wholly separate function, never widened or touched by this one.
///
/// Set algebra over three full-container scans (`all_held_patch_ids`,
/// [`patch_ids_named_by_any_held_block`], `patch_ids_named_by_any_held_claim`), never a fourth:
/// `held ∩ claimed \ sealed`. A patch with no held claim naming it is `unclaimed`
/// ([`crate::PatchState::Unclaimed`]), not `pending` -- so `sync-pending-v1`'s own `"claims": []`
/// can no longer occur: every patch this function reports is, by this filter's own construction,
/// named by at least one held claim.
///
/// Filtering an already-sorted `BTreeSet`'s own ascending iteration preserves patch-id order, the
/// same order the prior function returned -- the planeter commitment `sync pending`'s own text
/// form keeps (`prikk-cli`'s `run_pending` also sorts explicitly before printing, so this ordering
/// is not the only thing holding that commitment, but it does not fight it either).
///
/// **0.72.0, format 12: `held ∩ claimed \ sealed`, where *claimed* leaves out the claims `prikk sync unaccept` took back** (`unaccepted_log`). A log that is damaged or missing
/// is an error here and never "nothing was taken back"; `patch_ids_pending_whatever_the_log` is for the readers that go on without it.
pub fn patch_ids_pending(layout: &RepositoryLayout) -> Result<Vec<ObjectId>> {
    patch_ids_pending_with_held_block_subtraction(layout, true, true)
}

/// **How many bytes of an incomplete record end the log of work taken back** (0.73.0), `0` where it ends at a record and below format 12. `sync pending` says it in a line (and in its JSON): a reader that holds
/// no lock goes on past the end, and a stopped `sync unaccept` or `sync accept` leaves no other word that its work may not have been done.
#[must_use]
pub fn unaccepted_log_incomplete_end_bytes(layout: &RepositoryLayout) -> usize {
    crate::unaccepted_log::incomplete_end_bytes(layout)
}

/// The sentence for [`unaccepted_log_incomplete_end_bytes`]: the last `sync unaccept` or `sync accept` may not have been done.
#[must_use]
pub fn unaccepted_log_incomplete_end_note(bytes: usize) -> String {
    crate::unaccepted_log::incomplete_end_note(bytes)
}

/// **The patches `prikk sync unaccept` took back** (0.72.0, format 12): held, named by a claim taken back and by no claim that still counts, and by no held block; ascending. A
/// log that cannot be read is an error. `sync pending` says how many there are, and `show` and `verify` agree with it.
pub fn patch_ids_taken_back(layout: &RepositoryLayout) -> Result<Vec<ObjectId>> {
    let taken_back = crate::unaccepted_log::taken_back_claims(layout)?;
    if taken_back.is_empty() {
        return Ok(Vec::new());
    }
    let all_patch_ids = all_held_patch_ids(layout)?;
    let sealed = patch_ids_named_by_any_held_block(layout)?;
    let claimed_by_all = patch_ids_named_by_any_held_claim(layout, &BTreeSet::new())?;
    let claimed_by_active = patch_ids_named_by_any_held_claim(layout, &taken_back)?;
    Ok(all_patch_ids
        .into_iter()
        .filter(|id| {
            claimed_by_all.contains(id) && !claimed_by_active.contains(id) && !sealed.contains(id)
        })
        .collect())
}

/// [`patch_ids_pending`] for a reader that **goes on without the log of work taken back when it cannot be read** (`verify`'s walk, which reports the log itself; the count of
/// `trust author retire`): a log that does not read leaves every claim counting, so nothing a repository holds is called unreached because of it.
pub(crate) fn patch_ids_pending_whatever_the_log(
    layout: &RepositoryLayout,
) -> Result<Vec<ObjectId>> {
    patch_ids_pending_with_held_block_subtraction(layout, true, false)
}

/// 0.56.0 step 3g test-support seam for a red control: [`patch_ids_pending`] with the exact
/// held-Block subtraction disabled -- never a process-global toggle (`std::env::set_var` would
/// race every other test in this same binary that also calls [`patch_ids_pending`]/
/// [`patch_ids_named_by_any_held_block`], since this crate's own test suite runs in parallel
/// within one process; a parameter is thread-safe where an env var is not). Reproduces the exact
/// regression [`patch_ids_named_by_any_held_block`]'s own subtraction exists to prevent --
/// rolled-back or `received remove`-d history (its Block still held) showing up as `pending`
/// again, because nothing else in this formula excludes it once that one membership is gone.
#[cfg(feature = "test-support")]
pub fn patch_ids_pending_disabling_held_block_subtraction_for_test(
    layout: &RepositoryLayout,
) -> Result<Vec<ObjectId>> {
    patch_ids_pending_with_held_block_subtraction(layout, false, true)
}

/// Shared by [`patch_ids_pending`] and its test-support twin above: `held ∩ claimed \ sealed`,
/// with `sealed` forced empty when `apply_held_block_subtraction` is `false` (the production path
/// always passes `true`).
fn patch_ids_pending_with_held_block_subtraction(
    layout: &RepositoryLayout,
    apply_held_block_subtraction: bool,
    log_must_read: bool,
) -> Result<Vec<ObjectId>> {
    // The log is read first, so that one that cannot be read refuses also in a repository that holds no patch yet.
    let taken_back = if log_must_read {
        crate::unaccepted_log::taken_back_claims(layout)?
    } else {
        crate::unaccepted_log::taken_back_claims_if_readable(layout).unwrap_or_default()
    };
    let all_patch_ids = all_held_patch_ids(layout)?;
    if all_patch_ids.is_empty() {
        return Ok(Vec::new());
    }

    let sealed = if apply_held_block_subtraction {
        patch_ids_named_by_any_held_block(layout)?
    } else {
        BTreeSet::new()
    };
    let claimed = patch_ids_named_by_any_held_claim(layout, &taken_back)?;
    Ok(all_patch_ids
        .into_iter()
        .filter(|patch_id| claimed.contains(patch_id) && !sealed.contains(patch_id))
        .collect())
}

#[cfg(test)]
mod tests;

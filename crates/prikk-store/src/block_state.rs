//! Format-2 Block shape and authoritative clean-state derivation.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use prikk_error::{PrikkError, Result};
use prikk_object::{
    BlockKind, BlockPayload, CanonicalEncode, MerkleRoot, ObjectEnvelope, ObjectId, ObjectType,
};

use crate::anchor_trust::AnchorSite;
use crate::lifecycle_cache::replay::{
    LifecycleReplayError, TextCache, apply_candidate_patches, apply_one_block_with_text_cache,
};
use crate::maintainer_signing::{MaintainerSigner, maintainer_signature};
use crate::node::node_lifecycle::NodeLifecycleState;
use crate::object_store::{ObjectReader, ObjectWriter};
use crate::snapshot::{CHECKPOINT_CADENCE, write_checkpoint_snapshot};
use crate::state_root::{
    StateRootEntry, compute_state_root, entries_from_state, first_collision,
    refuse_colliding_entries,
};

/// Validate the format-2 Block kind and parent cardinality contract.
pub fn validate_block_v2_shape(payload: &BlockPayload) -> Result<()> {
    match (payload.kind, payload.parent_block_ids.as_slice()) {
        (BlockKind::Root, []) | (BlockKind::Normal, [_]) => validate_non_merge_shape(payload),
        (BlockKind::Merge, [_, _]) => validate_merge_shape(payload),
        (BlockKind::Root, _) => Err(PrikkError::Integrity(
            "format-2 Root Block must have zero parents".to_string(),
        )),
        (BlockKind::Normal, _) => Err(PrikkError::Integrity(
            "format-2 Normal Block must have exactly one parent".to_string(),
        )),
        (BlockKind::Merge, _) => Err(PrikkError::Integrity(
            "format-2 Merge Block must have exactly two parents".to_string(),
        )),
        (BlockKind::Repair | BlockKind::Import, _) => Err(PrikkError::Integrity(
            "format-2 Block kind is not authorized".to_string(),
        )),
    }
}

/// `Root`/`Normal` blocks carry neither DC-75 field — only a `Merge` block has two parents to
/// disambiguate or a proven baseline to record.
fn validate_non_merge_shape(payload: &BlockPayload) -> Result<()> {
    if payload.mainline_parent_id.is_some() || payload.merge_baseline_block_id.is_some() {
        return Err(PrikkError::Integrity(format!(
            "format-2 {:?} Block must not carry a mainline parent or merge baseline",
            payload.kind
        )));
    }
    Ok(())
}

/// A `Merge` block additionally names, and is bound to, its mainline parent (DC-75): one of its two
/// `parent_block_ids`, designating which side state derivation and replay follow. Every other kind
/// carries neither field — `parent_block_ids`' own cardinality already says everything a `Root` or
/// `Normal` block needs.
fn validate_merge_shape(payload: &BlockPayload) -> Result<()> {
    let Some(mainline) = payload.mainline_parent_id else {
        return Err(PrikkError::Integrity(
            "format-2 Merge Block must name a mainline parent".to_string(),
        ));
    };
    if !payload.parent_block_ids.contains(&mainline) {
        return Err(PrikkError::Integrity(
            "format-2 Merge Block mainline parent must be one of its own parents".to_string(),
        ));
    }
    if payload.merge_baseline_block_id.is_none() {
        return Err(PrikkError::Integrity(
            "format-2 Merge Block must record the baseline confluence was proven against"
                .to_string(),
        ));
    }
    Ok(())
}

/// The parent state derivation and replay follow for an already shape-validated payload: mainline
/// only for a `Merge` block (DC-75), the sole parent otherwise. Callers must have already run
/// [`validate_block_v2_shape`] on `payload` — this trusts `mainline_parent_id` is `Some` and names a
/// real parent for `Merge`, exactly as that validation requires.
pub(crate) fn state_derivation_parent(payload: &BlockPayload) -> Option<ObjectId> {
    if payload.kind == BlockKind::Merge {
        payload.mainline_parent_id
    } else {
        payload.parent_block_ids.first().copied()
    }
}

/// DC-92: a per-process-invocation memo of already-verified block states, shared across every
/// [`derive_next_state_root`]/[`verify_block_v2_state`] call within one `verify`, `seal`, or `merge`
/// invocation. **Never persisted, never read across process invocations** — constructed empty by
/// its caller and dropped when that invocation ends. This is why it does not engage NFR-PERF-04 or
/// DC-64's trust-ladder ruling: there is no file, no cross-run state, nothing for either to govern.
///
/// **The load-bearing invariant.** An entry is inserted for block X only once X has passed *every*
/// check the unmemoized path performs for it: shape validation ([`validate_block_v2_shape`]), schema
/// version (`schema_version == 2`), and replay-and-compare against X's own recorded
/// `state_merkle_root`. A memo entry means "X passed everything verification currently checks,"
/// never "X's state happened to match." [`validate_v2_lineage`] enforces the shape/schema half
/// before an entry can even be produced; [`verify_v2_lineage_roots`] and [`verify_block_v2_state`]
/// enforce the replay-and-compare half before inserting. Neither ever writes a memo entry for a
/// block whose own check failed or was skipped.
///
/// **Carries a `TextCache` alongside each state, not just the state itself.** A `TextFile` node's
/// content identity after an `EditText` is not necessarily a stored blob (DC-65's invariant); a
/// single continuous replay materializes it into a `TextCache` as it walks the lineage, and a later
/// `EditText` against the same node depends on finding it there. Splitting a from-genesis replay
/// into separately-memoized steps without carrying that cache forward reproduces exactly the gap
/// `crate::lifecycle_cache::incremental`'s own one-block step already found (which, since RFC 136
/// increment 2c, takes the missing text from a verified anchor or falls back to full replay; see its
/// module doc) — this was caught here by the existing test suite, not
/// anticipated in the original design, and fixed by carrying the cache rather than by falling back,
/// since blocks memoized here really are visited in lineage order and a real cache exists to carry.
#[derive(Debug, Default)]
pub(crate) struct LineageStateMemo {
    verified: BTreeMap<ObjectId, (NodeLifecycleState, TextCache)>,
    /// The last [`verify_block_v2_state_reporting`] failed because the replay disagreed with the block: an operation that decoded and did not apply to the state under it, or a recomputed state root that is not the recorded one. Not a decode failure, an object that is not held or cannot be read, or a wrong shape.
    root_mismatch: bool,
}

impl LineageStateMemo {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Put a Block's already-derived state in the memo, as the walk that derived it would have (0.70.0 fix round 4: an advance's side Blocks start from a state its mainline
    /// walk captured, and the walk over them then stops there instead of replaying the history again).
    pub(crate) fn seed(&mut self, block_id: ObjectId, state: (NodeLifecycleState, TextCache)) {
        self.verified.insert(block_id, state);
    }

    /// Number of entries currently live. Read by [`verify_blocks_topological`] to track its own
    /// peak-concurrency diagnostic, and by the frontier-boundedness test that checks it.
    pub(crate) fn len(&self) -> usize {
        self.verified.len()
    }

    /// Drop `block_id`'s entry once [`verify_blocks_topological`] has determined no remaining block
    /// still needs it (DC-92 §4.2) — the mechanism that turns O(N) live entries into O(frontier).
    /// Not exposed outside this module: callers elsewhere in `verify`/`seal`/`merge` never share a
    /// memo across more than the one derivation they asked for, so they have no reason to evict.
    fn evict(&mut self, block_id: &ObjectId) {
        self.verified.remove(block_id);
    }
}

/// Derive the state root for a proposed format-2 Block from its parent and ordered Patches.
///
/// Convenience entry point for callers that only need one derivation and do not track a
/// `LineageStateMemo` of their own — every current caller except `verify`'s own per-object loop.
/// Constructs a fresh, call-scoped memo and delegates to `derive_next_state_root_with_memo`: this
/// still gets the full benefit of DC-92's per-call fix (O(i²) → O(i) in lineage depth), just without
/// sharing work across a *later*, separate call — which is exactly what a single `seal` or `merge`
/// invocation is.
pub fn derive_next_state_root(
    reader: &impl ObjectReader,
    parent: Option<ObjectId>,
    patch_ids: &[ObjectId],
) -> Result<MerkleRoot> {
    derive_next_state_root_with_memo(reader, parent, patch_ids, &mut LineageStateMemo::new())
}

/// Same guarantee as [`derive_next_state_root`], but threading a caller-supplied
/// [`LineageStateMemo`] through the whole derivation (DC-92). `verify`'s outer per-object loop is
/// the one caller that needs this directly: constructing one memo before that loop and passing it to
/// every block's [`verify_block_v2_state`] call is what takes `verify`'s total cost from O(N²) (one
/// O(i) derivation per block, summed) to O(N) (every block's own state derived at most once for the
/// whole invocation, however many later blocks' lineages reference it).
pub(crate) fn derive_next_state_root_with_memo(
    reader: &impl ObjectReader,
    parent: Option<ObjectId>,
    patch_ids: &[ObjectId],
    memo: &mut LineageStateMemo,
) -> Result<MerkleRoot> {
    let (mut state, mut text_cache) = resolved_parent_state(reader, parent, memo)?;
    apply_candidate_patches(reader, &mut state, &mut text_cache, patch_ids)?;
    compute_state_root(&entries_from_state(&state)?)
}

/// Failure of [`derive_next_state_for_candidate`], split at exactly the point RFC 115 Stage 4
/// needs classified: whether *the parent's own already-sealed lineage* failed to resolve (always an
/// integrity failure -- this repository's own history is broken), or whether *applying the
/// candidate patches themselves* failed (needs further classification by the caller, since an
/// accepted-but-unsealed patch failing to apply to a receiver's own tip is an ordinary divergence,
/// not corruption -- ordinary [`derive_next_state_root`] cannot tell these apart because
/// `From<LifecycleReplayError> for PrikkError` flattens the variant away before a caller ever sees
/// it).
#[derive(Debug)]
pub(crate) enum CandidateStateDerivationError {
    /// The parent Block's own lineage did not resolve. This repository's own sealed history is
    /// broken; the candidate patches were never reached.
    Lineage(PrikkError),
    /// Applying `patch_ids` onto the parent's resolved state failed. The caller must classify this
    /// variant -- see RFC 115 Stage 4 handoff §4's ruled table.
    Patch(LifecycleReplayError),
}

/// Whether a derivation of the state a new block continues from may start at a snapshot (RFC 159). **An explicit
/// argument with no default**, like `patch_replay::anchor::Anchoring`: every caller states it, and a source-scan test
/// pins which files may name [`StateAnchoring::Never`] (none in production). [`derive_next_state_root`] and `verify`
/// never anchor: they do not pass through here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StateAnchoring {
    /// Start at the nearest snapshot that the anchor-trust function admits (`anchor_trust`), at the site named;
    /// otherwise the full walk.
    Anchored(AnchorSite),
    /// The full walk, whatever the record holds. Only a control names it (`cfg(test)` / `test-support`): it is how a
    /// test compares an anchored derivation with today's.
    #[cfg(any(test, feature = "test-support"))]
    Never,
}

/// Same derivation as [`derive_next_state_root`], but for a caller that must distinguish *why* it
/// failed rather than receive one flattened [`PrikkError`] (RFC 115 Stage 4 handoff §4). The only
/// caller today is the seal-from-accepted path: the first place prikk applies patches that were not
/// authored against the state they are being applied to, where conflating "this repository's own
/// history is broken" with "these two histories merely diverged" would be a serious diagnostic
/// defect. Every other caller of state derivation replays already-sealed history, where a patch
/// failing to apply always does mean corruption -- this function changes nothing about that; it only
/// stops discarding the distinction for the one caller that needs it.
///
/// Returns the new state's entries -- exactly what its state root hashes -- and the text cache the
/// derivation carried, so a checkpoint snapshot (RFC 136 increment 1b) is written from the very
/// derivation that produces the root and the two cannot disagree.
/// Also returns every ancestor Block whose root this derivation confirmed by replay: the lineage memo's
/// keys, each inserted only after `computed == payload.state_merkle_root` (RFC 136 increment 2b).
#[allow(clippy::type_complexity)]
pub(crate) fn derive_next_state_for_candidate(
    layout: &crate::RepositoryLayout,
    reader: &impl ObjectReader,
    parent: Option<ObjectId>,
    patch_ids: &[ObjectId],
    anchoring: StateAnchoring,
) -> std::result::Result<
    (Vec<StateRootEntry>, TextCache, Vec<ObjectId>),
    CandidateStateDerivationError,
> {
    derive_candidate(layout, reader, parent, patch_ids, anchoring)
        .map(|derived| (derived.entries, derived.text_cache, derived.verified))
}

/// A candidate derivation with everything a control compares -- and, since 0.54.0 step 3 Part 3,
/// everything `patch_replay::extract`'s own claim path needs too (`anchored`, to report
/// `provisional` honestly for a claim-derived point, the same way the ref/block-id path already
/// does for an ordinary one).
pub(crate) struct CandidateDerivation {
    pub(crate) entries: Vec<StateRootEntry>,
    pub(crate) text_cache: TextCache,
    /// Every block whose root this derivation confirmed by replay: the whole lineage for the full walk, the blocks
    /// folded after the anchor for an anchored one.
    pub(crate) verified: Vec<ObjectId>,
    /// The derived lifecycle state. **Production reads it in two places, both to seed a fold:** the extract-claim chain
    /// (`patch_replay::extract::replay_for_extract_chain`, for every link past the first) and the `sync seal` batch fold
    /// ([`batch_fold::BatchFold::begin`], which keeps the pre-batch state and applies each claim's patches onto it, 0.58.0 S2b). A
    /// `cfg(test)`/`test-support` control reads it too. Nothing else does; the fold's own state lives behind [`batch_fold::BatchFold`], not here.
    pub(crate) state: NodeLifecycleState,
    /// The anchored derivation was used (otherwise the full walk ran).
    pub(crate) anchored: bool,
    /// Blocks folded after the anchor, and blocks the id-only walk read (both 0 for the full walk).
    /// Read only by a `cfg(test)`/`test-support` control.
    #[cfg_attr(not(any(test, feature = "test-support")), allow(dead_code))]
    pub(crate) folded: usize,
    #[cfg_attr(not(any(test, feature = "test-support")), allow(dead_code))]
    pub(crate) id_only_blocks: usize,
}

#[cfg(test)]
thread_local! {
    /// How many times this thread derived a state from a parent (`derive_candidate`): the control that holds "a `sync seal` batch is
    /// derived once" (0.58.0 S2b) counts it.
    static DERIVE_CANDIDATE_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `derive_candidate` calls on this thread so far (`cfg(test)`).
#[cfg(test)]
pub(crate) fn derive_candidate_calls_for_test() -> usize {
    DERIVE_CANDIDATE_CALLS.with(std::cell::Cell::get)
}

pub(crate) fn derive_candidate(
    layout: &crate::RepositoryLayout,
    reader: &impl ObjectReader,
    parent: Option<ObjectId>,
    patch_ids: &[ObjectId],
    anchoring: StateAnchoring,
) -> std::result::Result<CandidateDerivation, CandidateStateDerivationError> {
    #[cfg(test)]
    DERIVE_CANDIDATE_CALLS.with(|calls| calls.set(calls.get() + 1));
    let anchored_parent = match (anchoring, parent) {
        (StateAnchoring::Anchored(site), Some(parent_id)) => {
            anchored_parent::anchored_parent_state(layout, reader, parent_id, site)
        }
        _ => None,
    };
    let (mut state, mut text_cache, verified, anchored_used, folded, id_only_blocks) =
        match anchored_parent {
            Some(found) => {
                let folded = found.folded.len();
                (
                    found.state,
                    found.text_cache,
                    found.folded,
                    true,
                    folded,
                    found.id_only_blocks,
                )
            }
            None => {
                let mut memo = LineageStateMemo::new();
                let (state, text_cache) = resolved_parent_state(reader, parent, &mut memo)
                    .map_err(CandidateStateDerivationError::Lineage)?;
                (
                    state,
                    text_cache,
                    memo.verified.keys().copied().collect(),
                    false,
                    0,
                    0,
                )
            }
        };
    apply_candidate_patches(reader, &mut state, &mut text_cache, patch_ids)
        .map_err(CandidateStateDerivationError::Patch)?;
    // 0.57.0 U3b: a state being *authored* (sealed) or written (extracted) asks the collision policy; `verify` re-derives
    // the same roots without it (`verify_block_v2_state_reporting`) and reports a collision as a warning instead.
    let entries = entries_from_state(&state)
        .and_then(|entries| refuse_colliding_entries(&entries).map(|()| entries))
        .map_err(CandidateStateDerivationError::Lineage)?;
    Ok(CandidateDerivation {
        entries,
        text_cache,
        verified,
        state,
        anchored: anchored_used,
        folded,
        id_only_blocks,
    })
}

/// [`derive_next_state_for_candidate`] returning everything a control compares (the derived state, whether the anchor
/// was used, how many blocks it folded). `anchoring` is the caller's, so a control can run the same candidate both ways.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn derive_next_state_for_candidate_choosing(
    layout: &crate::RepositoryLayout,
    reader: &impl ObjectReader,
    parent: Option<ObjectId>,
    patch_ids: &[ObjectId],
    anchoring: StateAnchoring,
) -> std::result::Result<CandidateDerivation, CandidateStateDerivationError> {
    derive_candidate(layout, reader, parent, patch_ids, anchoring)
}

#[cfg(test)]
thread_local! {
    static CHECKPOINTS_SUPPRESSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test-only: run `body` with checkpoints suppressed on this thread, so a test can seal the same
/// history twice -- once as `seal_block` seals it, once carrying no snapshot -- through the one seal
/// path. `cfg(test)`: compiled only into this crate's own unit tests, so neither a production build
/// nor the `test-support` feature (which other crates' tests use) can reach it.
#[cfg(test)]
pub(crate) fn without_checkpoints_for_test<T>(body: impl FnOnce() -> T) -> T {
    CHECKPOINTS_SUPPRESSED.with(|flag| flag.set(true));
    let result = body();
    CHECKPOINTS_SUPPRESSED.with(|flag| flag.set(false));
    result
}

/// Whether a Block sealed on `parent` is a checkpoint (RFC 136 §10.2): the nearest snapshotted
/// ancestor on its derivation line (mainline for a merge) is [`CHECKPOINT_CADENCE`] or more blocks
/// back, or there is none. Depends on history alone, and reads at most `CHECKPOINT_CADENCE`
/// ancestors: the answer is already `true` once that many blocks without a snapshot have been seen.
pub(super) fn checkpoint_due(reader: &impl ObjectReader, parent: Option<ObjectId>) -> Result<bool> {
    #[cfg(test)]
    if CHECKPOINTS_SUPPRESSED.with(std::cell::Cell::get) {
        return Ok(false);
    }
    let mut current = parent;
    let mut distance = 1_u32;
    while let Some(block_id) = current {
        if distance >= CHECKPOINT_CADENCE {
            return Ok(true);
        }
        let envelope = reader
            .read_typed(block_id, ObjectType::Block)?
            .ok_or_else(|| {
                PrikkError::Integrity(format!(
                    "checkpoint cadence: ancestor Block {block_id} is missing{}",
                    crate::object_store::index_lost_suffix(reader, block_id)
                ))
            })?;
        let payload = BlockPayload::decode_canonical(&envelope.canonical_payload)?;
        if payload.snapshot_blob_ref.is_some() {
            return Ok(false);
        }
        current = state_derivation_parent(&payload);
        distance += 1;
    }
    Ok(true)
}

/// Where a new Block sits in its history -- the one thing that differs between the paths that seal a
/// Block. The Block's kind follows from it, so a kind can never disagree with its parents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockLineage {
    /// A `Root` Block (`parent: None`, a ref's first Block) or a `Normal` Block on `parent`.
    Linear {
        /// The ref's current tip, if it has one.
        parent: Option<ObjectId>,
    },
    /// A DC-75 two-parent `Merge` Block. Its state derives from `mainline_parent` only.
    Merge {
        /// The advanced ref's prior tip, recorded as `mainline_parent_id`.
        mainline_parent: ObjectId,
        /// The other side's tip whose patches are adopted.
        adopted_parent: ObjectId,
        /// The baseline confluence was proven against, recorded as `merge_baseline_block_id`.
        baseline: ObjectId,
    },
}

/// Seal one Block (RFC 136 §10.1a): derive its state root from its (mainline) parent and
/// `patch_ids`, build its `BlockPayload`, sign it with `signer`, write it through `object_store`, and
/// return its id. This is the only place a new Block's payload is built -- `seal`, `merge`,
/// `sync seal --claim` and the RFC 111 simulation all call it -- so what a sealed Block carries is
/// decided once. A derivation failure is flattened exactly as [`derive_next_state_root`] flattens it.
///
/// A Block that is a checkpoint (RFC 136 §10.2: no snapshotted ancestor within `CHECKPOINT_CADENCE`
/// blocks on its derivation line) also carries a snapshot of its own state, written first.
///
/// After the Block is written, the replay-verified record (RFC 136 increment 2b) gains the lineage the
/// derivation verified and the new Block, whose root was computed here, never asserted.
pub fn seal_block(
    layout: &crate::RepositoryLayout,
    object_store: &mut (impl ObjectReader + ObjectWriter),
    lineage: BlockLineage,
    patch_ids: &[ObjectId],
    signer: &impl MaintainerSigner,
) -> Result<ObjectId> {
    seal_block_at(
        layout,
        object_store,
        lineage,
        patch_ids,
        signer,
        StateAnchoring::Anchored(AnchorSite::Seal),
    )
}

/// [`seal_block`] with the caller stating whether, and for which site, the state it continues from may start at a
/// snapshot (RFC 159): `merge` states its own site here, `prikk seal` reaches it through `seal_block`.
pub(crate) fn seal_block_at(
    layout: &crate::RepositoryLayout,
    object_store: &mut (impl ObjectReader + ObjectWriter),
    lineage: BlockLineage,
    patch_ids: &[ObjectId],
    signer: &impl MaintainerSigner,
    anchoring: StateAnchoring,
) -> Result<ObjectId> {
    seal_block_classified(
        layout,
        object_store,
        lineage,
        patch_ids,
        signer,
        anchoring,
        |err| match err {
            CandidateStateDerivationError::Lineage(err) => err,
            CandidateStateDerivationError::Patch(err) => err.into(),
        },
    )
}

/// [`seal_block`] for the one caller that classifies a derivation failure itself (the
/// seal-from-accepted path, RFC 115 Stage 4 §4) rather than receiving it flattened.
pub(crate) fn seal_block_classified(
    layout: &crate::RepositoryLayout,
    object_store: &mut (impl ObjectReader + ObjectWriter),
    lineage: BlockLineage,
    patch_ids: &[ObjectId],
    signer: &impl MaintainerSigner,
    anchoring: StateAnchoring,
    classify: impl FnOnce(CandidateStateDerivationError) -> PrikkError,
) -> Result<ObjectId> {
    let (parent_block_ids, kind, state_parent, mainline_parent_id, merge_baseline_block_id) =
        match lineage {
            BlockLineage::Linear { parent: None } => {
                (Vec::new(), BlockKind::Root, None, None, None)
            }
            BlockLineage::Linear {
                parent: Some(parent),
            } => (vec![parent], BlockKind::Normal, Some(parent), None, None),
            BlockLineage::Merge {
                mainline_parent,
                adopted_parent,
                baseline,
            } => {
                let mut parent_block_ids = vec![mainline_parent, adopted_parent];
                parent_block_ids.sort();
                // Test hook (see `foundation::test_hooks::forge_for_test`): the other side's tip is not a common ancestor of the two parents.
                #[cfg(feature = "test-support")]
                let baseline = if crate::foundation::test_hooks::forge_for_test("baseline") {
                    adopted_parent
                } else {
                    baseline
                };
                (
                    parent_block_ids,
                    BlockKind::Merge,
                    Some(mainline_parent),
                    Some(mainline_parent),
                    Some(baseline),
                )
            }
        };
    // DC-78 v2: the inverse of a deletion is a `CreateFile` naming the deleted content's Blob, and a
    // text file edited by `EditText` never had one stored (DC-65). Sealing that inverse needs it, so
    // derive it by replay and store it here -- sealing is a writer, which is why the store happens on
    // this path and never in an exporter. Nothing to do when every named Blob is already present.
    store_derived_content_for_candidate(object_store, state_parent, patch_ids)?;
    let (entries, text_cache, replay_verified) =
        derive_next_state_for_candidate(layout, &*object_store, state_parent, patch_ids, anchoring)
            .map_err(classify)?;
    let state_merkle_root = compute_state_root(&entries)?;
    // 0.70.0 fix round 3's test hook (`prikk-store`'s `test-support` feature, which no shipped build enables): with `PRIKK_TEST_SEAL_WRONG_ROOT` set, a sealed Block signs a
    // state root its patches do not produce, as a faulty or hostile maintainer's would. No command authors one otherwise, so this is how a delivery whose block
    // does not replay is made for the tests that hold the refusal of it.
    #[cfg(feature = "test-support")]
    let state_merkle_root = if crate::foundation::test_hooks::forge_for_test("root") {
        prikk_object::MerkleRoot([0xEE; 32])
    } else {
        state_merkle_root
    };
    // RFC 136 increment 1b: a checkpoint carries its own state, written before the Block is encoded
    // and signed -- `snapshot_blob_ref` is inside the signed payload.
    // Test hook (see `foundation::test_hooks::forge_for_test`): a checkpoint whose manifest leaves one entry of the state out does not describe its Block.
    #[cfg(feature = "test-support")]
    let entries = {
        let mut entries = entries;
        if crate::foundation::test_hooks::forge_for_test("checkpoint") {
            entries.pop();
        }
        entries
    };
    let checkpoint_wanted = checkpoint_due(&*object_store, state_parent)?;
    #[cfg(feature = "test-support")]
    let checkpoint_wanted =
        checkpoint_wanted || crate::foundation::test_hooks::forge_for_test("checkpoint");
    let snapshot_blob_ref = if checkpoint_wanted {
        Some(write_checkpoint_snapshot(
            object_store,
            entries,
            |node_id| text_cache.get(node_id).cloned(),
        )?)
    } else {
        None
    };
    write_signed_block(
        layout,
        object_store,
        BlockPayload {
            parent_block_ids,
            kind,
            patch_ids: patch_ids.to_vec(),
            state_merkle_root,
            snapshot_blob_ref,
            mainline_parent_id,
            merge_baseline_block_id,
        },
        signer,
        replay_verified,
    )
}

/// Sign `block_payload`, write it, and record it (with `replay_verified`) as replay-verified: the one tail every Block's sealing ends in,
/// whether its root was derived from the parent just now or came from the batch's running fold ([`seal_block_with_folded_root`]).
pub(super) fn write_signed_block(
    layout: &crate::RepositoryLayout,
    object_store: &mut (impl ObjectReader + ObjectWriter),
    block_payload: BlockPayload,
    signer: &impl MaintainerSigner,
    replay_verified: Vec<ObjectId>,
) -> Result<ObjectId> {
    let mut block_envelope =
        ObjectEnvelope::unsigned(ObjectType::Block, 2, block_payload.to_canonical_bytes()?);
    let block_id = block_envelope.object_id();
    block_envelope.add_signature(maintainer_signature(signer, ObjectType::Block, block_id)?)?;
    let block_id = object_store.write_object(&block_envelope)?;
    crate::verified_blocks::record_verified_blocks(
        layout,
        replay_verified.into_iter().chain(std::iter::once(block_id)),
    );
    Ok(block_id)
}

/// DC-78 v2: write the content Blobs this candidate's own operations name and the store lacks, derived
/// by replaying the parent's history. Only `CreateFile` can name one -- an appended rollback inverse of
/// a deletion is exactly that -- and a Blob replay cannot produce is left alone, so the ordinary
/// missing-blob error still fires where it should.
fn store_derived_content_for_candidate(
    object_store: &mut (impl ObjectReader + ObjectWriter),
    state_parent: Option<ObjectId>,
    patch_ids: &[ObjectId],
) -> Result<()> {
    let Some(parent) = state_parent else {
        return Ok(());
    };
    let mut wanted: BTreeSet<ObjectId> = BTreeSet::new();
    for patch_id in patch_ids {
        let Some(envelope) = object_store.read_typed(*patch_id, ObjectType::Patch)? else {
            continue;
        };
        for operation in crate::patch_replay::decode::decode_patch_operations(
            &envelope.canonical_payload,
            envelope.schema_version,
        )? {
            // Nested rather than a let-chain: the MSRV floor (1.85) rejects one here.
            if let crate::patch_replay::decode::DecodedOperationKind::CreateFile {
                blob_id, ..
            } = operation.kind
            {
                // The index, not the object: this runs on every seal, for every `CreateFile`
                // (review v2, finding 3).
                if !object_store.has_object(blob_id, ObjectType::Blob)? {
                    wanted.insert(blob_id);
                }
            }
        }
    }
    let derived = crate::patch_replay::derive_deleted_content(&*object_store, parent, &wanted)?;
    for (_, (node_kind, bytes)) in derived.found {
        let envelope = crate::blob_access::blob_envelope_for_kind(bytes, node_kind)?;
        object_store.write_object(&envelope)?;
    }
    Ok(())
}

/// Shared by [`derive_next_state_root_with_memo`] and [`verify_block_v2_state`]: resolve `parent`'s
/// state and carried `TextCache` (DC-92), verifying and memoizing anything not already known-good
/// for this invocation. `None` (genesis parent) returns empty state and an empty cache, matching
/// what a from-genesis replay starts from today.
fn resolved_parent_state(
    reader: &impl ObjectReader,
    parent: Option<ObjectId>,
    memo: &mut LineageStateMemo,
) -> Result<(NodeLifecycleState, TextCache)> {
    match parent {
        Some(parent_id) => {
            let lineage = validate_v2_lineage(reader, parent_id, memo)?;
            verify_v2_lineage_roots(reader, &lineage, memo)?;
            memo.verified.get(&parent_id).cloned().ok_or_else(|| {
                PrikkError::Integrity(format!(
                    "format-2 parent Block {parent_id} was not verified before state derivation"
                ))
            })
        }
        None => Ok((NodeLifecycleState::new(), TextCache::new())),
    }
}

/// Recompute and compare one persisted format-2 Block's state root, threading a shared
/// [`LineageStateMemo`] (DC-92) so a caller checking many blocks — `verify`'s outer per-object loop
/// — never re-derives a block's state twice across the whole run. On success, this block's own
/// verified state is inserted into `memo`, so a *later* block whose lineage passes through this one
/// reuses it instead of re-deriving. Never inserted before success — see [`LineageStateMemo`]'s own
/// doc for why that ordering is the entire point.
#[cfg(test)]
pub(crate) fn verify_block_v2_state(
    reader: &impl ObjectReader,
    block_id: ObjectId,
    payload: &BlockPayload,
    memo: &mut LineageStateMemo,
) -> Result<()> {
    verify_block_v2_state_reporting(reader, block_id, payload, memo).map(|_| ())
}

/// [`verify_block_v2_state`], also returning the first two paths of the block's state that collide under **this version's
/// collision rule**, if any (0.57.0 U3b). **The state root is judged without that rule**: its integrity is a function of the
/// manifest, and a later Unicode version (or a crate upgrade) must never turn valid sealed history into a state-root failure.
/// A real mismatch is still a failure; a collision is a finding the caller reports as a warning, because the protecting
/// sites (`extract`, every checkout, `branch switch`) refuse to write those paths.
pub(crate) fn verify_block_v2_state_reporting(
    reader: &impl ObjectReader,
    block_id: ObjectId,
    payload: &BlockPayload,
    memo: &mut LineageStateMemo,
) -> Result<Option<(String, String)>> {
    memo.root_mismatch = false;
    validate_block_v2_shape(payload)?;
    let parent = state_derivation_parent(payload);
    let (mut state, mut text_cache) = resolved_parent_state(reader, parent, memo)?;
    if let Err(err) =
        apply_candidate_patches(reader, &mut state, &mut text_cache, &payload.patch_ids)
    {
        // A well-formed patch that does not apply says nothing false about its own bytes: it is the same kind of claim as a wrong state root. A patch that does not decode, and an object that is not held or cannot be read, are not.
        memo.root_mismatch = matches!(
            err,
            LifecycleReplayError::InconsistentLifecycleEffect { .. }
                | LifecycleReplayError::TextSpanResolutionFailed { .. }
        );
        return Err(err.into());
    }
    let entries = entries_from_state(&state)?;
    let computed = compute_state_root(&entries)?;
    if computed != payload.state_merkle_root {
        memo.root_mismatch = true;
        return Err(PrikkError::Integrity(format!(
            "format-2 Block {block_id} state root does not match authoritative replay"
        )));
    }
    let collision = first_collision(&entries);
    memo.verified.insert(block_id, (state, text_cache));
    Ok(collision)
}

/// Outcome of attempting to verify one `CurrentV6` Block's state root during
/// `verify_blocks_topological`'s whole-batch pass (DC-95 Stage 2 Level 2). Distinct from
/// `verify::StageOutcome`/`StageStatus` (Level 1): there is no operator-requested halt at block
/// granularity, so there is no `Halted` analogue — a block's non-evaluation is always because its
/// own state-derivation parent did not itself evaluate, never because an unrelated walk stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockStateStatus {
    /// The block's state root was independently re-derived and matches its recorded value.
    Verified,
    /// The block's own state-root check failed.
    #[non_exhaustive]
    Failed {
        /// The error the check raised.
        message: String,
        /// 0.56.0 step 3d (A6): whether this is genuine corruption or specifically a path this
        /// version's own path rule refuses (a newer `prikk` version may have written it). See
        /// `verify::objects::ObjectItemStatus::Failed`'s own doc for why this is a separate field
        /// rather than something re-derived from `message` later.
        kind: prikk_error::DecodeFailureKind,
        /// Whether the replay disagrees with the block (the recomputed state root is not the recorded one, or a well-formed operation does not apply to the state under it): the failure a block nothing local reaches is excused for. A wrong shape, a patch that does not decode and an object that is not held or cannot be read stay failures.
        integrity: bool,
    },
    /// This block's state-derivation parent did not itself evaluate (`Failed` or `NotEvaluated`), so
    /// this block's own state is undefined by construction and `verify_block_v2_state` was never
    /// attempted for it — attempting anyway would mean either trusting an unsound parent or
    /// re-deriving from genesis per descendant, defeating DC-92's whole memoization point.
    /// `blocked_by` names this block's *immediate* state-derivation parent, not the root cause
    /// (implementation review v1 §4 / Level 2 handoff §7 Q2: each record asserts only what it
    /// knows — a reader follows the chain one hop at a time, exactly as `StageStatus::NotEvaluated`
    /// requires at the stage level).
    NotEvaluated {
        /// This block's own state-derivation parent.
        blocked_by: ObjectId,
    },
    /// 0.57.0 U4: a block whose state this version could not re-derive **because a path in its history is outside
    /// this version's path rule**, and that nothing reaches. It is [`Self::Failed`] with `OutsideVersionRule`, or
    /// [`Self::NotEvaluated`] behind one, turned into a finding that is not a failure: an unreached object is a
    /// warning (`UnreachedObject`), and this one is no different. Without it a repository that `received remove`
    /// had cleaned up stayed red, with no command that clears the finding. Genuine damage (`Corrupt`) and a block
    /// that **is** reached keep their failures.
    UnreachedOutsideVersionRule {
        /// What the check said, or why it was not attempted.
        message: String,
    },
    /// A block that does not replay and that nothing local reaches (a received ref, or nothing): a note, exit `0`; reached locally it is [`Self::Failed`] again.
    NotReplayed {
        /// What the check said, or why it was not attempted.
        message: String,
        /// A received ref, or nothing.
        reached_by: NotReplayedReachedBy,
    },
}

impl BlockStateStatus {
    /// Whether this outcome fails `verify`: a block whose state root failed, or could not be attempted behind one
    /// that failed. [`Self::UnreachedOutsideVersionRule`] is a warning, never a failure.
    #[must_use]
    pub fn is_failure(&self) -> bool {
        matches!(self, Self::Failed { .. } | Self::NotEvaluated { .. })
    }
}

/// 0.57.0 U4b: **the one rule** for a finding that an object is outside this version's path rule
/// (`DecodeFailureKind::OutsideVersionRule`): it is excused -- held as an unreached object, with a warning -- exactly when
/// nothing reaches the object, and never otherwise. Genuine damage (`DecodeFailureKind::Corrupt`) is never excused, and an
/// object that **is** reached keeps its failure, because history a ref reaches and this version cannot read is history the
/// reader cannot use. `verify`'s reclassifier ([`excuse_unreached_outside_version_rule`]) and `archive verify` / `archive
/// import` (which judge a carried `Patch` by it, against the archive's own carried refs) both ask this function; neither has
/// its own copy, so the source's `verify` and the receiver's cannot disagree about the same bytes.
#[must_use]
pub(crate) fn outside_version_rule_is_excused(
    kind: prikk_error::DecodeFailureKind,
    reached: bool,
) -> bool {
    !reached && kind == prikk_error::DecodeFailureKind::OutsideVersionRule
}

/// 0.57.0 U4: turn each outcome that is an outside-version-rule finding **on an unreached block** into
/// [`BlockStateStatus::UnreachedOutsideVersionRule`]. `outcomes` is in the order `verify_blocks_topological` resolved
/// them (a state-derivation parent before its children), so a child blocked by an excused parent is excused in the
/// same pass. A block that is reached, and any other failure, is left exactly as it was. The decision itself is
/// [`outside_version_rule_is_excused`].
pub(crate) fn excuse_unreached_outside_version_rule(
    outcomes: &mut [BlockStateOutcome],
    unreached_blocks: &BTreeSet<ObjectId>,
) {
    let mut excused: BTreeSet<ObjectId> = BTreeSet::new();
    for outcome in outcomes {
        let reached = !unreached_blocks.contains(&outcome.block_id);
        let message = match &outcome.status {
            BlockStateStatus::Failed { message, kind, .. }
                if outside_version_rule_is_excused(*kind, reached) =>
            {
                message.clone()
            }
            BlockStateStatus::NotEvaluated { blocked_by }
                if !reached && excused.contains(blocked_by) =>
            {
                format!(
                    "state root not evaluated: its state-derivation parent {blocked_by} is outside what this \
                     version of prikk accepts"
                )
            }
            _ => continue,
        };
        excused.insert(outcome.block_id);
        outcome.status = BlockStateStatus::UnreachedOutsideVersionRule { message };
    }
}

/// What reaches a block that does not replay, and that nothing local reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum NotReplayedReachedBy {
    /// A `remotes/` ref reaches it: received history, and `prikk received remove` takes the pointer.
    Received,
    /// Nothing reaches it (a plain import stopped before its pointer, or a ref that was removed): it is not "received history", and there is no ref to remove.
    Nothing,
}

/// One block's resolved outcome from `verify_blocks_topological`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct BlockStateOutcome {
    /// The block this outcome is for.
    pub block_id: ObjectId,
    /// How that block's state-root check resolved.
    pub status: BlockStateStatus,
    /// 0.57.0 U3b: for a block whose state root verified, the first two paths of its state that collide under this version's
    /// collision rule (a warning, never a failure); `None` otherwise.
    pub path_collision: Option<(String, String)>,
}

/// Result of [`verify_blocks_topological`]: one outcome per input block, plus its pre-existing
/// diagnostic. Always exactly `blocks.len()` outcomes — no block may be silently absent, the same
/// invariant Level 1's `StageOutcome` carries at the stage level.
#[derive(Debug, Clone)]
pub(crate) struct TopologicalVerification {
    /// One outcome per block in `blocks`, in the order each was resolved (topological order, not
    /// input order).
    pub(crate) outcomes: Vec<BlockStateOutcome>,
    /// Peak number of entries [`LineageStateMemo`] held live at any point during this call —
    /// diagnostic only, unchanged by Level 2, read by the frontier-boundedness test and ignored by
    /// every production caller (unread outside `#[cfg(test)]`, hence the attribute below).
    #[allow(dead_code)]
    pub(crate) peak_memo_entries: usize,
}

/// One entry per Block id, in the order each id first appears, holding its **last** record's payload —
/// "last record authoritative" (RFC 156 §5b). Records of one id carry equal payloads, so the choice
/// changes nothing but the count; taking the last keeps the rule the index already applies.
fn resolve_block_records_by_id(
    blocks: &[(ObjectId, BlockPayload)],
) -> Vec<(ObjectId, BlockPayload)> {
    let mut position: BTreeMap<ObjectId, usize> = BTreeMap::new();
    let mut resolved: Vec<(ObjectId, BlockPayload)> = Vec::with_capacity(blocks.len());
    for (id, payload) in blocks {
        match position.get(id) {
            Some(&index) => {
                if let Some(slot) = resolved.get_mut(index) {
                    slot.1 = payload.clone();
                }
            }
            None => {
                position.insert(*id, resolved.len());
                resolved.push((*id, payload.clone()));
            }
        }
    }
    resolved
}

/// Verify every format-2 Block in `blocks` — `verify`'s own outer loop's batch, collected in
/// ObjectId scan order by its Phase A pass — in **state-dependency order** rather than that scan
/// order (DC-92 §4.2). `state_derivation_parent` reduces every block, including `Merge` (mainline
/// parent only), to a single state-derivation parent, so the dependency structure here is always a
/// tree/forest, never a general multi-parent DAG — the same simplification
/// [`validate_v2_lineage`]'s own single-parent walk already relies on.
///
/// **Why this bounds memory, not just avoids re-deriving.** `verify_block_v2_state` is called on a
/// block only once its state-derivation parent is already memoized (or it has none — a root). The
/// instant every block that depends on a given memo entry has consumed it, that entry is evicted —
/// so at most a handful of entries are ever live at once: exactly the "frontier" of the traversal,
/// not the total block count. For a strict linear history the frontier is a small constant (two
/// entries momentarily coexist right as a new tip is verified, before its now-fully-consumed parent
/// is evicted) regardless of how deep the history is; for `B` concurrently open, never-merged
/// branches, it is `O(B)`. This is the mechanism the implementation review's §4 measurement asked
/// for: turning `LineageStateMemo` from something that grows with every block `verify` ever checks
/// into something that only ever holds what the *traversal in progress* still needs.
///
/// Uses Kahn's algorithm — in-degree map, children map, FIFO queue — the same shape already
/// established in this codebase by [`crate::merge::evidence::topological_order`] for a related but
/// distinct purpose (ordering candidate blocks for merge evidence, over full `parent_block_ids`
/// rather than the single state-derivation parent used here).
///
/// A block whose `state_derivation_parent` is not itself present in `blocks` (a format-1 ancestor at
/// a format transition boundary, or a missing/wrong-schema parent under corruption) is treated as
/// immediately ready — nothing in *this* batch to wait for — and `verify_block_v2_state`'s own
/// internal lineage walk still runs for it exactly as before, so a genuine defect there is still
/// caught with the same error it always was; this function adds no new trust in that path, only
/// reordering the batch that *is* self-contained.
///
/// **DC-95 Stage 2 Level 2: item-contained.** A block whose own check fails no longer aborts the
/// whole pass — it is recorded [`BlockStateStatus::Failed`] and the walk continues. Every block
/// whose state-derivation parent resolved to anything but [`BlockStateStatus::Verified`] is recorded
/// [`BlockStateStatus::NotEvaluated`] *without* attempting `verify_block_v2_state` at all: its state
/// is undefined by construction (§ above), so nothing is gained by attempting it and failing a second,
/// less informative way. The topological order Kahn's algorithm already establishes guarantees a
/// block's parent (if in-batch) is always resolved before the block itself, so looking up the
/// parent's already-recorded status is always safe. The batch-level cycle detection below remains a
/// genuine whole-pass failure — a cycle violates the tree/forest structure every other guarantee in
/// this function assumes, the same footing as a directory-shape violation one level up in `verify`'s
/// own pipeline (DC-95 Stage 2 Level 2 Step 0 §1.1's structural/semantic split) — and this check is
/// provably unreachable in practice regardless (round 6's ruling, kept for defense).
pub(crate) fn verify_blocks_topological(
    reader: &impl ObjectReader,
    blocks: &[(ObjectId, BlockPayload)],
    memo: &mut LineageStateMemo,
) -> Result<TopologicalVerification> {
    // RFC 156 §5b: a format-7 repository may hold several records for one Block id, the last
    // authoritative — and every record of one id carries the same payload, since the payload is what
    // the id hashes. This pass means *Blocks*, not records, so it resolves them by id first. Counting
    // records here is what made a superseding record read as "an inconsistent cycle count" (RFC 156
    // Stage 0), even when the second record was byte-identical.
    let resolved_by_id = resolve_block_records_by_id(blocks);
    let blocks = resolved_by_id.as_slice();
    let by_id: BTreeMap<ObjectId, &BlockPayload> =
        blocks.iter().map(|(id, payload)| (*id, payload)).collect();

    let mut children: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
    let mut pending_parent: BTreeMap<ObjectId, bool> = BTreeMap::new();
    for (id, payload) in blocks {
        let has_in_batch_parent = match state_derivation_parent(payload) {
            Some(parent_id) if by_id.contains_key(&parent_id) => {
                children.entry(parent_id).or_default().push(*id);
                true
            }
            _ => false,
        };
        pending_parent.insert(*id, has_in_batch_parent);
    }
    let mut remaining_children: BTreeMap<ObjectId, usize> = blocks
        .iter()
        .map(|(id, _)| (*id, children.get(id).map_or(0, Vec::len)))
        .collect();

    let mut ready: Vec<ObjectId> = pending_parent
        .iter()
        .filter(|&(_, has_parent)| !has_parent)
        .map(|(id, _)| *id)
        .collect();
    ready.sort();
    let mut queue: VecDeque<ObjectId> = ready.into();

    let mut peak = memo.len();
    let mut processed = BTreeSet::new();
    let mut resolved: BTreeMap<ObjectId, BlockStateStatus> = BTreeMap::new();
    let mut outcomes: Vec<BlockStateOutcome> = Vec::with_capacity(blocks.len());
    while let Some(id) = queue.pop_front() {
        let payload = by_id.get(&id).ok_or_else(|| {
            PrikkError::Integrity("format-2 topological pass lost a block".into())
        })?;
        let in_batch_parent =
            state_derivation_parent(payload).filter(|parent_id| by_id.contains_key(parent_id));
        let blocking_parent =
            in_batch_parent.and_then(|parent_id| match resolved.get(&parent_id) {
                Some(BlockStateStatus::Verified) | None => None,
                // `UnreachedOutsideVersionRule` is only ever written after this pass, by
                // `excuse_unreached_outside_version_rule`; were it ever seen here, its state is undefined too.
                Some(
                    BlockStateStatus::Failed { .. }
                    | BlockStateStatus::NotEvaluated { .. }
                    | BlockStateStatus::UnreachedOutsideVersionRule { .. }
                    | BlockStateStatus::NotReplayed { .. },
                ) => Some(parent_id),
            });
        let mut path_collision = None;
        let status = if let Some(blocked_by) = blocking_parent {
            BlockStateStatus::NotEvaluated { blocked_by }
        } else {
            match verify_block_v2_state_reporting(reader, id, payload, memo) {
                Ok(collision) => {
                    path_collision = collision;
                    BlockStateStatus::Verified
                }
                Err(err) => {
                    // 0.56.0 step 3d (A6): classify before folding `err` into `message` below.
                    let kind = err.decode_failure_kind();
                    BlockStateStatus::Failed {
                        message: err.to_string(),
                        kind,
                        integrity: std::mem::take(&mut memo.root_mismatch),
                    }
                }
            }
        };
        peak = peak.max(memo.len());
        resolved.insert(id, status.clone());
        outcomes.push(BlockStateOutcome {
            block_id: id,
            status,
            path_collision,
        });
        processed.insert(id);

        if let Some(parent_id) = state_derivation_parent(payload) {
            if let Some(count) = remaining_children.get_mut(&parent_id) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    memo.evict(&parent_id);
                }
            }
        }
        if remaining_children.get(&id).copied() == Some(0) {
            memo.evict(&id);
        }

        for child in children.get(&id).into_iter().flatten() {
            let entry = pending_parent.get_mut(child).ok_or_else(|| {
                PrikkError::Integrity("format-2 topological pass lost a tracked child".into())
            })?;
            *entry = false;
            queue.push_back(*child);
        }
    }

    if processed.len() != blocks.len() {
        return Err(
            match blocks
                .iter()
                .map(|(id, _)| *id)
                .find(|id| !processed.contains(id))
            {
                Some(stuck) => {
                    PrikkError::Integrity(format!("format-2 Block lineage cycle at {stuck}"))
                }
                None => PrikkError::Integrity(
                    "format-2 topological pass detected an inconsistent cycle count".to_string(),
                ),
            },
        );
    }
    Ok(TopologicalVerification {
        outcomes,
        peak_memo_entries: peak,
    })
}

/// Walk parent pointers from `tip` back toward genesis, stopping at genesis *or* at the first
/// ancestor already present in `memo` (DC-92) — whichever comes first. Reading, decoding, and
/// shape-validating a block already known-good for this invocation is exactly the redundant work
/// memoization exists to eliminate, so the walk itself stops there rather than only the replay that
/// follows it; without this, `verify`'s outer loop would still cost O(N²) in lineage-pointer walks
/// alone, even with every replay memoized.
///
/// Returns the *unresolved* suffix, ordered tip-to-boundary — every entry the caller still needs to
/// verify. An empty result means `tip` itself was already in `memo`; the caller has nothing left to
/// do for this lineage.
fn validate_v2_lineage(
    reader: &impl ObjectReader,
    tip: ObjectId,
    memo: &LineageStateMemo,
) -> Result<Vec<(ObjectId, BlockPayload)>> {
    collect_v2_lineage(reader, tip, memo).map_err(|(_, err)| err)
}

/// The Blocks of `tip`'s state-derivation lineage not yet in `memo`, tip first, each decoded and shape-checked: what `verify_blocks_topological` is handed to judge a Block
/// whose derivation parent is not among the Blocks it was given (0.70.0 fix round 4). A failure names the Block it stopped at.
pub(crate) fn collect_lineage_payloads(
    reader: &impl ObjectReader,
    tip: ObjectId,
    memo: &LineageStateMemo,
) -> std::result::Result<Vec<(ObjectId, BlockPayload)>, (ObjectId, PrikkError)> {
    collect_v2_lineage(reader, tip, memo)
}

/// [`validate_v2_lineage`], naming the Block it stopped at (0.58.0 R2: the adopting import and the commit's miss say which).
fn collect_v2_lineage(
    reader: &impl ObjectReader,
    tip: ObjectId,
    memo: &LineageStateMemo,
) -> std::result::Result<Vec<(ObjectId, BlockPayload)>, (ObjectId, PrikkError)> {
    let mut visited = BTreeSet::new();
    let mut lineage = Vec::new();
    let mut current = Some(tip);
    while let Some(block_id) = current {
        if memo.verified.contains_key(&block_id) {
            break;
        }
        let step = (|| -> Result<BlockPayload> {
            if !visited.insert(block_id) {
                return Err(PrikkError::Integrity(format!(
                    "format-2 Block lineage cycle at {block_id}"
                )));
            }
            let envelope = reader.read_object(block_id)?.ok_or_else(|| {
                PrikkError::Integrity(format!(
                    "format-2 parent Block {block_id} is missing{}",
                    crate::object_store::index_lost_suffix(reader, block_id)
                ))
            })?;
            if envelope.object_type != ObjectType::Block {
                return Err(PrikkError::ObjectTypeMismatch {
                    expected: ObjectType::Block.to_string(),
                    actual: envelope.object_type.to_string(),
                });
            }
            if envelope.schema_version != 2 {
                return Err(PrikkError::Integrity(format!(
                    "format-2 lineage contains Block {block_id} with schema {}",
                    envelope.schema_version
                )));
            }
            let payload = BlockPayload::decode_canonical(&envelope.canonical_payload)?;
            validate_block_v2_shape(&payload)?;
            Ok(payload)
        })();
        let payload = step.map_err(|err| (block_id, err))?;
        current = state_derivation_parent(&payload);
        lineage.push((block_id, payload));
    }
    Ok(lineage)
}

/// The one per-Block check every lineage walk makes (`verify`, `seal`, and since 0.58.0 R2 the adopting import and the commit's
/// miss): apply `payload`'s patches to the state of its derivation parent, recompute the state root, and compare it to the root the
/// Block signs. On success `state` and `text_cache` are the Block's own.
fn confirm_block_root(
    reader: &impl ObjectReader,
    block_id: ObjectId,
    payload: &BlockPayload,
    state: &mut NodeLifecycleState,
    text_cache: &mut TextCache,
) -> Result<()> {
    apply_one_block_with_text_cache(reader, payload, state, text_cache)?;
    let computed = compute_state_root(&entries_from_state(state)?)?;
    if computed != payload.state_merkle_root {
        return Err(PrikkError::Integrity(format!(
            "format-2 parent Block {block_id} state root does not match authoritative replay"
        )));
    }
    Ok(())
}

/// Verify and memoize every not-yet-memoized entry `validate_v2_lineage` returned, genesis-to-tip
/// (DC-92). The starting state is either `memo`'s entry for the boundary ancestor
/// `validate_v2_lineage` stopped at, or an empty state if the walk reached true genesis (`None`
/// parent) — `validate_v2_lineage`'s own stopping rule guarantees one of those two is always the
/// case, never a boundary with no recorded state.
fn verify_v2_lineage_roots(
    reader: &impl ObjectReader,
    lineage_from_tip: &[(ObjectId, BlockPayload)],
    memo: &mut LineageStateMemo,
) -> Result<()> {
    let Some((_, deepest)) = lineage_from_tip.last() else {
        // Everything in this lineage was already memoized; validate_v2_lineage returned nothing
        // left to do.
        return Ok(());
    };
    let (mut state, mut text_cache) = match state_derivation_parent(deepest) {
        Some(parent_id) => memo.verified.get(&parent_id).cloned().ok_or_else(|| {
            PrikkError::Integrity(format!(
                "format-2 parent Block {parent_id} was not verified before state derivation"
            ))
        })?,
        None => (NodeLifecycleState::new(), TextCache::new()),
    };
    for (block_id, payload) in lineage_from_tip.iter().rev() {
        confirm_block_root(reader, *block_id, payload, &mut state, &mut text_cache)?;
        memo.verified
            .insert(*block_id, (state.clone(), text_cache.clone()));
    }
    Ok(())
}

pub(crate) mod anchored_parent;
pub(crate) mod batch_fold;
pub(crate) mod collision_index;
pub(crate) mod confirm_lineage;

#[cfg(test)]
mod tests;

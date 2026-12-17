//! Public read-only merge/conflict evidence display boundary (DC-22).

mod display;
mod merge_plan;

use std::collections::BTreeSet;

use prikk_error::{PrikkError, Result};
use prikk_object::{BlockPayload, ObjectId, ObjectType};

pub use display::{
    MergeEvidenceDisplay, MergeEvidenceDisplayFoldedThrough, MergeEvidenceDisplayItem,
    MergeEvidenceDisplayOperation, MergeEvidenceDisplayOperationContent,
    MergeEvidenceDisplaySelector,
};
pub use merge_plan::{
    MERGE_PLAN_ROWS, MergePlanDisplay, MergePlanRow, NOTHING_TO_ADOPT_ACTION,
    merge_operation_kind_id, merge_outcome_id,
};

use crate::author::author_signing::require_author_key_id;
use crate::lifecycle_cache::{ReplayDerivedLifecycleState, replay_derived_state};
use crate::object_store::{ObjectReadSnapshot, ObjectReader};
use crate::patch_algebra::{EvidenceScope, StorePatchAlgebraEvidence, analyze_merge_evidence};
use crate::patch_replay::decode::{
    DecodedOperationKind, DecodedPatchOperation, decode_patch_operations,
};
use crate::trust::{MaintainerTrustPolicy, verify_trusted_publication_envelope};
use crate::{RepositoryLayout, validate_local_branch_ref};

/// Target selector for `prikk merge-evidence`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeEvidenceTarget {
    /// Select a sealed target block directly.
    Block(ObjectId),
    /// Select the current target block of a local branch ref.
    Ref(String),
    /// Select the current target block of a received ref (`remotes/<name>`, DC-85). Never valid as
    /// a merge's `into_ref` — only as a source.
    ReceivedRef(String),
}

/// Prepare a read-only merge evidence display report.
///
/// `baseline_block_id` is the block the caller gave, or `None` for the newest block both targets reach (0.68.0, `merge_bases_of`): the
/// report says which in [`MergeEvidenceDisplay::baseline_computed`]. **Given, nothing is different from before**, the order of every
/// refusal included: the baseline is judged before the targets are read. Omitted, the targets are read first, since the baseline is
/// found from them.
///
/// **0.69.0 Series 3 (M1): a criss-cross is judged, not refused.** With several newest common blocks the proof is tried from each in id order,
/// and the first from which it goes through is the baseline; the merge is the same from any of them (it is the right's patches the left lacks),
/// so one proof is enough. When none proves it, the refusal is `merge-base-ambiguous`, narrowed to that case.
pub fn prepare_merge_evidence(
    layout: &RepositoryLayout,
    baseline_block_id: Option<ObjectId>,
    left_target: MergeEvidenceTarget,
    right_target: MergeEvidenceTarget,
) -> Result<MergeEvidenceDisplay> {
    // RFC 111 §6.1: this function is read-only end to end (it never calls `write_object`; shared as
    // infrastructure by `execute_merge`, which writes separately, afterward, through its own store --
    // see `merge_execute.rs`), so it takes one decoded index snapshot here instead of paying a fresh
    // decode per object read.
    let snapshot = ObjectReadSnapshot::open(layout)?;
    // 0.59.0 RS2b: the targets' pointers are read after the snapshot opened (`resolve_point` below), so the Blocks they name are looked up through
    // the fresh-on-miss reader.
    let object_store = crate::refs::PointerFreshReader::over(layout, &snapshot);
    let Some(given) = baseline_block_id else {
        let left = resolve_target(layout, &object_store, left_target)?;
        let right = resolve_target(layout, &object_store, right_target)?;
        let bases = merge_bases_of(&object_store, &left, &right)?;
        for (tried, base) in bases.iter().enumerate() {
            let mut display = evidence_from_base(layout, &object_store, *base, || {
                Ok((left.clone(), right.clone()))
            })?;
            // One newest block: what it proves is what the merge is, as before. Several: the first from which the proof goes through.
            if bases.len() == 1 || display.is_confluent() {
                display.baseline_computed = true;
                display.newest_common_blocks = bases.len();
                display.bases_tried = tried + 1;
                return Ok(display);
            }
        }
        return Err(base_unproven_refusal(&left, &right, bases.len()));
    };
    evidence_from_base(layout, &object_store, given, || {
        Ok((
            resolve_target(layout, &object_store, left_target)?,
            resolve_target(layout, &object_store, right_target)?,
        ))
    })
}

/// What the two targets make of one baseline block: the evidence report, with the patches both hold since the baseline taken once (0.69.0 Series 3).
/// `targets` is asked after the baseline is judged, as it always was for a baseline the caller gave.
fn evidence_from_base(
    layout: &RepositoryLayout,
    object_store: &impl ObjectReader,
    baseline_block_id: ObjectId,
    targets: impl FnOnce() -> Result<(MergeEvidenceDisplaySelector, MergeEvidenceDisplaySelector)>,
) -> Result<MergeEvidenceDisplay> {
    // Addendum 2: the baseline id the caller gave goes through the resolver's block check; blocks the walk
    // below reaches by following parents keep `lineage_horizon`'s own `Integrity` reading.
    crate::ref_resolution::require_block_given(object_store, baseline_block_id)?;
    let baseline_horizon = lineage_horizon(object_store, baseline_block_id)?;
    let replay = replay_derived_state(object_store, baseline_block_id, baseline_horizon)?;
    let evidence =
        StorePatchAlgebraEvidence::from_replay_derived(object_store, baseline_horizon, replay)
            .map_err(|err| PrikkError::Integrity(format!("merge evidence baseline: {err:?}")))?
            .with_layout(layout);
    let (left_selector, right_selector) = targets()?;
    let left_ids = candidate_patch_ids(
        object_store,
        baseline_block_id,
        left_selector.target_block_id,
    )?;
    let right_ids = candidate_patch_ids(
        object_store,
        baseline_block_id,
        right_selector.target_block_id,
    )?;
    let shared: BTreeSet<ObjectId> = left_ids
        .iter()
        .filter(|id| right_ids.contains(id))
        .copied()
        .collect();
    // **Nothing runs here that 0.68.0 did not run when the two sides share no patch since the baseline** (the whole of an ordinary history): no read, no
    // derivation. A shared patch is a criss-cross's, or one two people made alike.
    let prefix = if shared.is_empty() {
        None
    } else {
        shared_patches_as_baseline(
            layout,
            object_store,
            baseline_block_id,
            &left_ids,
            &right_ids,
            &shared,
            (
                left_selector.target_block_id,
                right_selector.target_block_id,
            ),
        )
    };
    let (left_ids, right_ids, evidence, shared_patch_count) = match prefix {
        Some(prefix) => {
            let virtual_evidence = StorePatchAlgebraEvidence::from_virtual_baseline(
                object_store,
                baseline_block_id,
                baseline_horizon,
                prefix.state,
                prefix.text_cache,
            )
            .map_err(|err| PrikkError::Integrity(format!("merge evidence baseline: {err:?}")))?
            .with_layout(layout);
            let without_shared = |ids: Vec<ObjectId>| -> Vec<ObjectId> {
                ids.into_iter().filter(|id| !shared.contains(id)).collect()
            };
            (
                without_shared(left_ids),
                without_shared(right_ids),
                virtual_evidence,
                shared.len(),
            )
        }
        // The shared patches do not make a clean prefix of the baseline (or there are none): the proof from the block as it always was.
        None => (left_ids, right_ids, evidence, 0),
    };
    let (left_operations, left_author_key_ids) = decode_sequence(object_store, &left_ids)?;
    let (right_operations, right_author_key_ids) = decode_sequence(object_store, &right_ids)?;
    let report = analyze_merge_evidence(
        baseline_block_id,
        Some(baseline_horizon),
        evidence.baseline_state(),
        &evidence,
        EvidenceScope::SealedCandidateRequired,
        &left_operations,
        &right_operations,
    );
    let mut display = MergeEvidenceDisplay::from_report(
        report,
        left_selector,
        right_selector,
        &left_author_key_ids,
        &right_author_key_ids,
    );
    // A shared patch is never in the adopted set, so a proof that left one in (shared patches that are not a clean prefix) must not stand: the merge would not be the
    // one proven. Not reached by any shape the oracle found (each pairs a patch with itself as a conflict); it is here so that stays true.
    if shared_patch_count == 0 && !shared.is_empty() && display.is_confluent() {
        return Err(PrikkError::Precondition(format!(
            "merge refused: the two sides hold {} patch(es) in common since baseline {baseline_block_id} that are not a clean part of it, and the proof from it does not stand for them",
            shared.len()
        )));
    }
    display.right_adopts_nothing = right_ids.is_empty();
    display.adopted_patch_ids = right_ids;
    display.shared_patch_count = shared_patch_count;
    Ok(display)
}

/// The baseline block with the patches both sides hold since it applied first, once -- **when that is a clean prefix of both sides** (0.69.0 Series 3, M1).
///
/// A patch's id says *the same operations on the same nodes, asserting the same of them*; it does not say the two sides' states around it are the same, so this is a
/// comparison of states, never an inference from ids:
/// 1. the shared patches apply on the baseline in the left's order and in the right's, and end in one state (the *virtual baseline*);
/// 2. that state plus the left's other patches is the left target's state, and plus the right's other patches the right target's.
///
/// Anything else (a shared patch that depends on a patch of one side only, one that lands differently on a side, a patch that does not apply) is `None`:
/// the proof from the block, as it always was. A derivation that fails for any reason is `None` too, so that nothing here can make a read-only command fail
/// that did not before.
fn shared_patches_as_baseline(
    layout: &RepositoryLayout,
    object_store: &impl ObjectReader,
    baseline_block_id: ObjectId,
    left_ids: &[ObjectId],
    right_ids: &[ObjectId],
    shared: &BTreeSet<ObjectId>,
    targets: (ObjectId, ObjectId),
) -> Option<SharedPrefix> {
    use crate::block_state::{StateAnchoring, derive_candidate};
    use crate::lifecycle_cache::replay::apply_candidate_patches;
    use crate::state_root::entries_from_state;
    let anchoring = StateAnchoring::Anchored(crate::anchor_trust::AnchorSite::Merge);
    let split = |ids: &[ObjectId]| -> (Vec<ObjectId>, Vec<ObjectId>) {
        ids.iter().copied().partition(|id| shared.contains(id))
    };
    let ((left_shared, left_own), (right_shared, right_own)) = (split(left_ids), split(right_ids));
    let base = derive_candidate(
        layout,
        object_store,
        Some(baseline_block_id),
        &left_shared,
        anchoring,
    )
    .ok()?;
    if left_shared != right_shared {
        let other = derive_candidate(
            layout,
            object_store,
            Some(baseline_block_id),
            &right_shared,
            anchoring,
        )
        .ok()?;
        if other.entries != base.entries {
            return None;
        }
    }
    for (own, target, shared_order) in [
        (&left_own, targets.0, &left_shared),
        (&right_own, targets.1, &right_shared),
    ] {
        // The side's own patches on top of the shared ones, in the side's own order of each; the shared ones in this side's order.
        let (mut state, mut text) = if shared_order == &left_shared {
            (base.state.clone(), base.text_cache.clone())
        } else {
            let again = derive_candidate(
                layout,
                object_store,
                Some(baseline_block_id),
                shared_order,
                anchoring,
            )
            .ok()?;
            (again.state, again.text_cache)
        };
        apply_candidate_patches(object_store, &mut state, &mut text, own).ok()?;
        let tip = derive_candidate(layout, object_store, Some(target), &[], anchoring).ok()?;
        if entries_from_state(&state).ok()? != tip.entries {
            return None;
        }
    }
    Some(SharedPrefix {
        state: base.state,
        text_cache: base.text_cache,
    })
}

/// What [`shared_patches_as_baseline`] hands the proof: the virtual baseline's state and the text of the nodes the shared patches edited.
struct SharedPrefix {
    state: crate::node::node_lifecycle::NodeLifecycleState,
    text_cache: crate::lifecycle_cache::replay::TextCache,
}

/// Prepare a read-only merge plan display report.
pub fn prepare_merge_plan(
    layout: &RepositoryLayout,
    baseline_block_id: Option<ObjectId>,
    left_target: MergeEvidenceTarget,
    right_target: MergeEvidenceTarget,
) -> Result<MergePlanDisplay> {
    let evidence = prepare_merge_evidence(layout, baseline_block_id, left_target, right_target)?;
    Ok(MergePlanDisplay::from_evidence(evidence))
}

fn resolve_target(
    layout: &RepositoryLayout,
    object_store: &impl ObjectReader,
    target: MergeEvidenceTarget,
) -> Result<MergeEvidenceDisplaySelector> {
    // RFC 153 §7.1: one resolver decides whether a named ref or a block id exists and which Block it names.
    // Each arm keeps its own selector text and its own name rule (`--left-ref` names a local branch; a
    // received ref is read, DC-85, with no name check on its RefState).
    let (name, selector) = match target {
        MergeEvidenceTarget::Block(block_id) => (block_id.to_string(), format!("block {block_id}")),
        MergeEvidenceTarget::Ref(ref_name) => {
            let ref_name = validate_local_branch_ref(&ref_name)?;
            let selector = format!("ref {ref_name}");
            (ref_name, selector)
        }
        MergeEvidenceTarget::ReceivedRef(ref_name) => {
            let selector = format!("received ref {ref_name}");
            (ref_name, selector)
        }
    };
    let point = crate::ref_resolution::resolve_point(
        layout,
        &name,
        crate::ref_resolution::ReceivedRefs::Read,
    )?;
    read_block(object_store, point.block_id)?;
    Ok(MergeEvidenceDisplaySelector {
        selector,
        target_block_id: point.block_id,
    })
}

/// `pub(crate)` (0.54.0 Part 5c): `show`'s block path needs the raw horizon id itself, not only
/// `lifecycle_state_at`'s derived state -- it materializes an unstored `EditText` result from the
/// block's own parent lineage (DC-65's rebuild), which takes `(baseline_block_id, horizon_id)` as a
/// pair. RFC 131's narrowing (see [`lifecycle_state_at`]'s own doc comment) kept this private
/// because the one caller it had then only ever needed the derived state; a second, different
/// caller needing the id itself is a real reason to widen, not a reason to grow a second
/// private-to-this-file horizon walk elsewhere.
pub(crate) fn lineage_horizon(
    object_store: &impl ObjectReader,
    baseline: ObjectId,
) -> Result<ObjectId> {
    let mut visited = BTreeSet::new();
    let mut current = baseline;
    loop {
        if !visited.insert(current) {
            return Err(PrikkError::Integrity(format!(
                "block parent chain contains a cycle at {current}"
            )));
        }
        let block = read_block(object_store, current)?;
        // State derivation, same category as `block_state.rs`'s replay walk (DC-75): a `Merge`
        // block's own state is replayed from its mainline parent only, never its secondary.
        match mainline_or_sole_parent(&block) {
            Some(None) => return Ok(current),
            Some(Some(parent)) => current = parent,
            None => {
                return Err(PrikkError::UnsupportedObjectType(format!(
                    "merge evidence requires a single-parent baseline lineage; block {current} has {} parents",
                    block.parent_block_ids.len()
                )));
            }
        }
    }
}

/// RFC 142 §3's narrow boundary: `show` needs `lineage_horizon` + `replay_derived_state` to
/// resolve a node-addressed operation's path at a sealed block, but `replay_derived_state`/
/// `ReplayDerivedLifecycleState` stay at their existing `pub(crate)` visibility (RFC 131 narrowed
/// internals two days before this one; widening them back out would work directly against that).
/// This is the one new function instead — same shape as RFC 140's `enumerate_queued_patches`,
/// which called `resolve_folded_worktree_baseline` directly rather than exporting it further. One
/// replay per call: callers resolve as many node ids as they need against the single returned
/// value ("resolve once per invocation, not once per operation"). **`lineage_horizon` itself is
/// now also `pub(crate)`** (0.54.0 Part 5c): a second caller needs the raw horizon id, not this
/// function's derived state — see `lineage_horizon`'s own doc comment.
pub(crate) fn lifecycle_state_at(
    object_store: &impl ObjectReader,
    block_id: ObjectId,
) -> Result<ReplayDerivedLifecycleState> {
    let horizon = lineage_horizon(object_store, block_id)?;
    replay_derived_state(object_store, block_id, horizon)
}

use crate::history_gate::read_block_envelope;
#[cfg(test)]
pub(crate) use crate::history_gate::walked_block_reads_for_test;
pub(crate) use crate::history_gate::{mainline_or_sole_parent, walk_ancestors};

/// Full-DAG ancestor closure of `start` (inclusive), following **all** parents — the reachability
/// primitive (DC-75), distinct from state derivation's mainline-only walk. A cycle (cryptographically
/// impossible in honestly-generated data, since parent references are content hashes computed before
/// the referencing block exists) is not distinguished from a legitimate diamond re-visit here: this
/// closure is a set, used only for reachability/exclusion, never to decide state, so under-detecting a
/// cycle can at worst leave a set slightly incomplete — it cannot make an unsound merge succeed. The
/// state-derivation walks (`block_state.rs`, `lineage_horizon` above) retain explicit cycle errors,
/// since those sit on the actual trust boundary.
pub(crate) fn ancestors_inclusive(
    object_store: &impl ObjectReader,
    start: ObjectId,
) -> Result<std::collections::BTreeMap<ObjectId, BlockPayload>> {
    let mut ancestors = std::collections::BTreeMap::new();
    let mut seen = BTreeSet::new();
    walk_ancestors(
        object_store,
        start,
        |id| seen.insert(id),
        |id, _, block| {
            ancestors.insert(id, block);
        },
    )?;
    Ok(ancestors)
}

/// The maximal elements of `left_ancestors ∩ right_ancestors` (each map is an [`ancestors_inclusive`] closure): common-ancestor blocks
/// that are not themselves a (transitive) ancestor of any other block in the intersection. In a simple history there is exactly one: the
/// newest block both sides reach, the baseline a merge proves confluence from. A diamond-shaped history (two merges of the same two
/// lines, each way) can legitimately produce more than one; this function returns all of them, in id order, and lets the caller decide.
/// **The one function that finds them:** `merge`, `merge-plan` and `merge-evidence` call it (0.68.0, through [`merge_base_of`]) and so
/// does `bundle preview` (RFC 144 §4m: more than one means "undetermined" there, never a guess).
///
/// **One walk** from the parents of every shared block together, with one `visited` set: a shared block it reaches is an ancestor of
/// another shared block. It is linear in the history. Before 0.66.0 it walked once for **each** shared block, which on two branches that
/// share 10,000 blocks was nearly the whole run of `bundle preview`.
pub(crate) fn find_lowest_common_ancestors(
    left_ancestors: &std::collections::BTreeMap<ObjectId, BlockPayload>,
    right_ancestors: &std::collections::BTreeMap<ObjectId, BlockPayload>,
) -> Vec<ObjectId> {
    let shared: BTreeSet<ObjectId> = left_ancestors
        .keys()
        .filter(|id| right_ancestors.contains_key(id))
        .copied()
        .collect();
    // Every shared block is in `left_ancestors`, so its parents are read from there: a pure in-memory walk.
    let parents_of = |id: &ObjectId| {
        left_ancestors
            .get(id)
            .map(|block| block.parent_block_ids.iter().copied())
            .into_iter()
            .flatten()
    };
    let mut stack: Vec<ObjectId> = shared.iter().flat_map(parents_of).collect();
    let mut visited: BTreeSet<ObjectId> = BTreeSet::new();
    while let Some(current) = stack.pop() {
        #[cfg(test)]
        ANCESTOR_STEPS.with(|steps| steps.set(steps.get() + 1));
        // A shared block's own parents are already on the stack from the start.
        if visited.insert(current) && !shared.contains(&current) {
            stack.extend(parents_of(&current));
        }
    }
    shared.difference(&visited).copied().collect()
}

#[cfg(test)]
std::thread_local! {
    static ANCESTOR_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The `refusal-v1` id of a merge whose two branches have more than one newest block in common (0.68.0): a criss-cross history, where the
/// baseline is not left to prikk. Either block is accepted, so the refusal names each.
pub(crate) const MERGE_BASE_AMBIGUOUS: &str = "merge-base-ambiguous";

/// **The newest blocks both targets reach, when `--baseline-block` is left out** (0.68.0; several since 0.69.0 Series 3): found by
/// [`find_lowest_common_ancestors`] over the two targets' whole ancestries (each read here, once; the reads the command makes
/// afterwards, for the evidence, do not reuse them), in id order. `left` and `right` are the targets as the user selected them.
///
/// **A refusal is made before anything is written** (this is read-only, and the merge calls it first): the targets share no block: a
/// [`PrikkError::Precondition`], the same kind a given baseline that is not an ancestor of a target raises (`candidate_blocks`), with the same
/// sentence's fact. **One block is the baseline, as before. Several are tried by the caller, in this order, until the proof goes through from one**
/// (any of them is accepted by `verify`: a baseline is only ever checked to be a common ancestor of both parents).
///
/// A target that reaches the other (a fast-forward, or nothing to merge) has that target as its newest shared block; it is the base,
/// and the merge then does what it does with that baseline given.
fn merge_bases_of(
    object_store: &impl ObjectReader,
    left: &MergeEvidenceDisplaySelector,
    right: &MergeEvidenceDisplaySelector,
) -> Result<Vec<ObjectId>> {
    let left_ancestors = ancestors_inclusive(object_store, left.target_block_id)?;
    let right_ancestors = ancestors_inclusive(object_store, right.target_block_id)?;
    let found = find_lowest_common_ancestors(&left_ancestors, &right_ancestors);
    if found.is_empty() {
        return Err(PrikkError::Precondition(format!(
            "{} (target Block {}) and {} (target Block {}) share no Block, so no baseline Block is an ancestor of both",
            left.selector, left.target_block_id, right.selector, right.target_block_id
        )));
    }
    Ok(found)
}

/// **The refusal of a merge whose two targets have several newest blocks in common and whose proof goes through from none of them** (0.69.0 Series 3; the id
/// is 0.68.0's, its meaning narrowed from *several newest blocks* to this). It names no block: the proof was tried from each and failed, so a block named as a way
/// to merge would be a block that fails. It says so, and names the way on that works today (1b's sentence, run by a test).
fn base_unproven_refusal(
    left: &MergeEvidenceDisplaySelector,
    right: &MergeEvidenceDisplaySelector,
    tried: usize,
) -> PrikkError {
    PrikkError::Refusal {
        kind: prikk_error::RefusalKind::Named {
            id: MERGE_BASE_AMBIGUOUS,
        },
        message: format!(
            "{} and {} have {tried} newest Blocks in common, and the merge is proven from none of them ({tried} tried), so no merge of these two goes through yet. To go on today, \
             carry on from one branch and commit by hand what you want from the other: `prikk diff --from {left_name} --to {right_name}` shows how the two differ, and \
             `prikk extract --ref {right_name} <new directory>` writes the other's files out to copy from",
            left.selector,
            right.selector,
            left_name = selector_name(&left.selector),
            right_name = selector_name(&right.selector),
        ),
    }
}

/// The name a selector's text (`ref heads/main`, `block <id>`, `received ref remotes/x`) names, as the command that takes it again writes it.
fn selector_name(selector: &str) -> &str {
    selector
        .strip_prefix("received ref ")
        .or_else(|| selector.strip_prefix("ref "))
        .or_else(|| selector.strip_prefix("block "))
        .unwrap_or(selector)
}

/// What `verify` has read of the parent graph, so that **each Block is read once however many merge Blocks ask about their parents**
/// (0.66.0 Series 4a). A Block's *generation* is one more than the greatest of its parents', so the search for an ancestor never goes
/// below that ancestor's generation: it covers what was added since, not the whole history.
#[derive(Default)]
pub(crate) struct AncestryMemo {
    /// Blocks whose whole ancestry has been read and is sound: generation and parents.
    nodes: std::collections::BTreeMap<ObjectId, (u64, Vec<ObjectId>)>,
}

impl AncestryMemo {
    /// Read what of `start`'s ancestry has not been read. A failure is [`ancestors_inclusive`]'s own (the unread Blocks are met in its
    /// order), and **nothing is remembered from a walk that failed.**
    pub(crate) fn read_ancestry_of(
        &mut self,
        object_store: &impl ObjectReader,
        start: ObjectId,
    ) -> Result<()> {
        let mut new = std::collections::BTreeMap::new();
        let mut seen = BTreeSet::new();
        walk_ancestors(
            object_store,
            start,
            |id| !self.nodes.contains_key(&id) && seen.insert(id),
            |id, _, block| {
                new.insert(id, block);
            },
        )?;
        for id in topological_order(&new.keys().copied().collect(), &new)? {
            let parents = new
                .get(&id)
                .map(|block| block.parent_block_ids.clone())
                .unwrap_or_default();
            let generation = parents
                .iter()
                .filter_map(|parent| self.nodes.get(parent))
                .map(|(generation, _)| generation + 1)
                .max()
                .unwrap_or(0);
            self.nodes.insert(id, (generation, parents));
        }
        Ok(())
    }

    /// Whether `ancestor` is `start` or behind it. `start`'s ancestry must have been read.
    pub(crate) fn reaches(&self, start: ObjectId, ancestor: ObjectId) -> bool {
        let Some(&(floor, _)) = self.nodes.get(&ancestor) else {
            return false;
        };
        let mut stack = vec![start];
        let mut seen = BTreeSet::new();
        while let Some(current) = stack.pop() {
            if current == ancestor {
                return true;
            }
            if !seen.insert(current) {
                continue;
            }
            if let Some((generation, parents)) = self.nodes.get(&current) {
                if *generation > floor {
                    stack.extend(parents.iter().copied());
                }
            }
        }
        false
    }
}

/// Topologically order `new_ids` (parents before children), restricted to edges within `new_ids`
/// itself — a parent outside the set is, by construction, already satisfied (it is an ancestor of
/// `baseline`). Kahn's algorithm, O(V+E): for the overwhelmingly common case (a simple single-parent
/// chain since baseline, no repeated merge involved) this is linear, same cost as the walk it
/// replaces — verified in `baseline-recording-answer-v1.md` §1.
fn topological_order(
    new_ids: &BTreeSet<ObjectId>,
    ancestors: &std::collections::BTreeMap<ObjectId, BlockPayload>,
) -> Result<Vec<ObjectId>> {
    let mut remaining_parents = std::collections::BTreeMap::new();
    let mut children: std::collections::BTreeMap<ObjectId, Vec<ObjectId>> =
        std::collections::BTreeMap::new();
    for id in new_ids {
        let Some(block) = ancestors.get(id) else {
            return Err(PrikkError::Integrity(format!(
                "candidate block set references untracked block {id}"
            )));
        };
        let count = block
            .parent_block_ids
            .iter()
            .filter(|parent| new_ids.contains(parent))
            .count();
        remaining_parents.insert(*id, count);
        for parent in &block.parent_block_ids {
            if new_ids.contains(parent) {
                children.entry(*parent).or_default().push(*id);
            }
        }
    }
    let mut ready: Vec<ObjectId> = remaining_parents
        .iter()
        .filter(|(_, count)| **count == 0)
        .map(|(id, _)| *id)
        .collect();
    ready.sort();
    let mut queue: std::collections::VecDeque<ObjectId> = ready.into();
    let mut order = Vec::with_capacity(new_ids.len());
    while let Some(id) = queue.pop_front() {
        order.push(id);
        for child in children.get(&id).into_iter().flatten() {
            let Some(entry) = remaining_parents.get_mut(child) else {
                return Err(PrikkError::Integrity(
                    "candidate block set topological sort lost a tracked child".to_string(),
                ));
            };
            *entry -= 1;
            if *entry == 0 {
                queue.push_back(*child);
            }
        }
    }
    if order.len() != new_ids.len() {
        return Err(PrikkError::Integrity(
            "candidate block set contains a cycle".to_string(),
        ));
    }
    Ok(order)
}

/// Blocks strictly between `baseline` (exclusive) and `target` (inclusive), oldest first, paired with
/// their own object ids — the ancestor-closure difference `ancestors(target) \ ancestors(baseline)`,
/// following **all** parents (DC-75; previously a single-parent-only walk, replaced because a `Merge`
/// block's secondary parent can be the true, and only, path back to a repeated merge's baseline).
/// Shared by `candidate_sequence` (decoded operations, for evidence), `candidate_patch_ids` (patch
/// identity, for merge execution's adoption set — DC-74), and `verify_candidate_blocks_trusted` (DC-85
/// — the same candidate set, not a second walk of the ancestor graph) so the walk is defined exactly
/// once.
fn candidate_blocks(
    object_store: &impl ObjectReader,
    baseline: ObjectId,
    target: ObjectId,
) -> Result<Vec<(ObjectId, BlockPayload)>> {
    let target_ancestors = ancestors_inclusive(object_store, target)?;
    // `--baseline-block` is user input: a block that is not an ancestor is a precondition, not damage
    // (DC-75 two-edits handoff §6).
    if !target_ancestors.contains_key(&baseline) {
        return Err(PrikkError::Precondition(format!(
            "baseline Block {baseline} is not an ancestor of target Block {target}"
        )));
    }
    let baseline_ancestors = ancestors_inclusive(object_store, baseline)?;
    let new_ids: BTreeSet<ObjectId> = target_ancestors
        .keys()
        .filter(|id| !baseline_ancestors.contains_key(id))
        .copied()
        .collect();
    topological_order(&new_ids, &target_ancestors)?
        .into_iter()
        .map(|id| {
            let payload = target_ancestors.get(&id).cloned().ok_or_else(|| {
                PrikkError::Integrity(format!("missing Block {id} in candidate set"))
            })?;
            Ok((id, payload))
        })
        .collect()
}

/// Patch ids already reachable from `baseline` via **any** parent path (DC-75 addendum-5): the set a
/// side's candidate patches must exclude. A patch appearing here is either literally the baseline's
/// own content or was already adopted into it by an earlier merge — replaying it again is not new
/// content, and feeding it to confluence analysis breaks the proof rather than refusing cleanly
/// (`reachability-vs-state-derivation-answer-v1.md` §2: `PairReplayFailed`, not a conflict).
fn baseline_reachable_patch_ids(
    object_store: &impl ObjectReader,
    baseline: ObjectId,
) -> Result<BTreeSet<ObjectId>> {
    let ancestors = ancestors_inclusive(object_store, baseline)?;
    Ok(ancestors
        .values()
        .flat_map(|block| block.patch_ids.iter().copied())
        .collect())
}

/// The candidate operation sequence plus, in lockstep (one entry per operation, same order,
/// never separately indexed), the AUTHOR key id that asserted each `RenamePath` operation --
/// RFC 144 §4o.6a's honesty invariant. Built for every other kind too, always `None`: only a
/// `RenamePath` operand ever needs its asserting signer resolved, so only that arm pays
/// `require_author_key_id`'s cost (and only that arm can fail the whole call on a missing AUTHOR
/// signature -- a patch with no rename in it is never affected).
fn decode_sequence(
    object_store: &impl ObjectReader,
    patch_ids: &[ObjectId],
) -> Result<(Vec<DecodedPatchOperation>, Vec<Option<String>>)> {
    let mut operations = Vec::new();
    let mut author_key_ids = Vec::new();
    for patch_id in patch_ids.iter().copied() {
        let envelope = object_store
            .read_typed(patch_id, ObjectType::Patch)?
            .ok_or_else(|| PrikkError::Integrity(format!("missing Patch {patch_id}")))?;
        for operation in
            decode_patch_operations(&envelope.canonical_payload, envelope.schema_version)?
        {
            let author_key_id = match &operation.kind {
                DecodedOperationKind::RenamePath { .. } => Some(require_author_key_id(&envelope)?),
                _ => None,
            };
            // Merge-with-renames ruling (a): the patch boundary is declared here, so the replay
            // oracle batches this patch's consecutive renames as the lifecycle fold does.
            let mut operation = operation;
            operation.patch_id = Some(patch_id);
            operations.push(operation);
            author_key_ids.push(author_key_id);
        }
    }
    Ok((operations, author_key_ids))
}

/// Patch identities strictly between `baseline` (exclusive) and `target` (inclusive), in the order
/// they were sealed — the set merge execution adopts verbatim onto the other side (DC-74), and the
/// sequence merge evidence judges (`candidate_sequence`). Excludes any patch already reachable from
/// `baseline` (DC-75 addendum-5) — see `baseline_reachable_patch_ids`.
///
/// **Each patch once, at the first block that carries it** (0.67.0 M2). A merge block adopts the other side's patches verbatim, so a side that
/// already holds a merge reaches each adopted patch twice: in the block that first sealed it and in the merge block, both new since `baseline`.
/// Counted twice, the second creation of the same file read as malformed evidence and refused a sound second merge
/// (*EvidenceFailure, reason: malformed_required_evidence*) while `verify` passed. The blocks are oldest first, so the first is the one that sealed it.
pub(crate) fn candidate_patch_ids(
    object_store: &impl ObjectReader,
    baseline: ObjectId,
    target: ObjectId,
) -> Result<Vec<ObjectId>> {
    let mut taken = baseline_reachable_patch_ids(object_store, baseline)?;
    Ok(candidate_blocks(object_store, baseline, target)?
        .into_iter()
        .flat_map(|(_, block)| block.patch_ids)
        .filter(|patch_id| taken.insert(*patch_id))
        .collect())
}

/// DC-85 §3A.1's mandatory acceptance criterion: every candidate block a merge would adopt must carry
/// a currently-trusted MAINTAINER signature, checked here — over the exact same candidate set
/// `candidate_patch_ids` computes (`candidate_blocks`, not a second walk of the ancestor graph), and
/// using the same trust machinery `verify` uses (`verify_trusted_publication_envelope`), not a new
/// check invented for this path.
///
/// Required specifically because a received ref's blocks arrive via `import_bundle`, which performs
/// no trust check at all (DC-78 Stage 3 §4, deliberate — "no automatic trust adoption on import").
/// A local-to-local merge's adopted blocks are safe by induction: every block reachable from a local
/// ref was itself created through this repository's own seal/merge path, each gated by
/// `verify_signer_trusted` at creation. That induction does not hold for imported content, which was
/// never gated on entry — so it must be gated here, before `into_ref` advances, not deferred to a
/// later `verify` run.
pub(crate) fn verify_candidate_blocks_trusted(
    object_store: &impl ObjectReader,
    policy: &MaintainerTrustPolicy,
    baseline: ObjectId,
    target: ObjectId,
) -> Result<()> {
    for (block_id, _) in candidate_blocks(object_store, baseline, target)? {
        let envelope = object_store
            .read_typed(block_id, ObjectType::Block)?
            .ok_or_else(|| PrikkError::Integrity(format!("missing Block {block_id}")))?;
        verify_trusted_publication_envelope(policy, &envelope).map_err(|issue| {
            // 0.61.0 Series 3 part 4: a block a retired key signed after its point says so, and names the sound-copy sequence (the finding's own sentence).
            let issue = policy.after_retirement(&issue).unwrap_or(issue);
            PrikkError::InvalidSignature(format!(
                "adopted Block {block_id} has no trusted MAINTAINER signature ({}: {})",
                issue.code, issue.message
            ))
        })?;
    }
    Ok(())
}

fn read_block(object_store: &impl ObjectReader, block_id: ObjectId) -> Result<BlockPayload> {
    let envelope = read_block_envelope(object_store, block_id)?;
    BlockPayload::decode_canonical(&envelope.canonical_payload)
}

#[cfg(test)]
mod tests;

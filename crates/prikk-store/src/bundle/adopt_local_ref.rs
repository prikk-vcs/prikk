//! The halves of "adopt a delivered ref as a real local branch" that **both importers share** (0.57.0 S1b, the owner's ruling
//! A): `archive import --adopt` and `bundle import --adopt`. Only the middle differs -- how each proves the delivered history
//! is trusted, and the publish loop (the archive republishes the sender's own `RefUpdate`s; a bundle carries none, so the
//! receiver signs its own over the delivered, adopted-key-signed `RefState`s, the shape `ref complete` already publishes).
//!
//! What is shared, in this file, called by both:
//!
//! 1. [`begin_adoption`]: the ref must be **absent** locally; the active queue must **not own** the name; the received pointer
//!    the delivery would replace is **classified**, and a `rollback`/`diverged`/`does-not-connect` landing refuses unless
//!    `--allow-non-fast-forward` (naming the importer's command). The classifier itself is supplied by each caller (the archive
//!    classifies over its object store, the bundle over its pass-1 metadata); the *decision* is here.
//! 2. [`capture_for_current_branch`]: when the adopted ref is the current branch, the worktree must be clean, nothing may be in
//!    the way of the tip's files, and the switch marker is set, so [`materialize_after_publish`] can finish it.
//!
//! 3. [`finish_current_branch_materialization`] and the re-exported report type, so the bundle importer reaches the worktree layer
//!    only through this module.
//!
//! The bundle importer's tests hold each shared half through the bundle path (a dirty worktree, a rollback that needs the flag).

use prikk_error::{PrikkError, RefusalKind, Result};
use prikk_object::{ObjectId, RefStatePayload};

use super::{BundleConnectivityClass, RefStateChainRelation};
use crate::RepositoryLayout;
use crate::object_store::ObjectReader;
use crate::refs::RefStore;
use crate::wal::Wal;
use crate::worktree_materialize::{
    PendingCurrentBranchMaterialization, mark_current_branch_switch_pending,
    materialize_after_publish, require_nothing_in_the_way_for_block,
    require_worktree_clean_and_capture_resuming,
};

/// What materializing an adopted current branch did. Re-exported here so the bundle importer reaches the worktree layer through
/// the one place that owns the capture, not by a second path of its own.
pub(crate) use crate::worktree_materialize::CurrentBranchMaterializeReport;

/// Shared half 3 (see the module doc): finish what [`capture_for_current_branch`] began, once the ref is published.
pub(crate) fn finish_current_branch_materialization(
    layout: &RepositoryLayout,
    pending: PendingCurrentBranchMaterialization,
) -> Result<CurrentBranchMaterializeReport> {
    materialize_after_publish(layout, pending)
}

/// Which importer is adopting, for the sentences only.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Importer {
    /// `"archive-import"` or `"bundle-import"`: the `command` of the refusal document.
    pub(crate) command: &'static str,
    /// `"archive import"` or `"bundle import"`.
    pub(crate) verb: &'static str,
}

/// What [`begin_adoption`] decided.
pub(crate) enum AdoptionStart {
    /// The ref cannot be adopted, and the delivery lands under `remotes/` instead, **with this reason, which is never silent**.
    FellThrough { reason: String },
    /// Adoption may proceed.
    Ready {
        /// Set only when adoption proceeds *despite* a non-fast-forward (`--allow-non-fast-forward`).
        remote_reason: Option<String>,
        /// The delivery's class against the received pointer (`NoLocalHistory` when none existed).
        class: BundleConnectivityClass,
        /// How the delivered chain relates to the received pointer's; `None` when none existed.
        chain: Option<RefStateChainRelation>,
    },
}

/// What a local tag of the delivered tag's name is, against the delivered tag (0.69.0 fix 3; 0.70.0 Series 4c, 4.3).
pub(crate) enum TagHere {
    /// **The local tag names the delivered tag's block: it is already here.** Nothing is adopted and **nothing is written** (0.70.0): the archive's copy of it is not kept as `remotes/tags/<name>`,
    /// where 0.69.0 wrote one and said it was kept.
    SameBlock,
    /// The local tag names **another** block: the delivered tag is kept as received, unchanged from 0.69.0, and this is the reason (a tag is not moved or replaced).
    AnotherBlock { reason: String },
}

/// What a local **branch** of the delivered branch's name holds, against the delivered tip (0.70.0 Series 4c-fix, 3.1).
pub(crate) enum BranchHere {
    /// The local branch is at the delivered tip (the same RefState): nothing to adopt.
    AtTip,
    /// The local branch is **ahead**: its RefState chain contains the delivered tip, so every state the delivery holds is already in it. Nothing to adopt.
    Contains,
}

/// **Is the delivered branch already here?** The answer `bundle import --adopt` gives (`AdoptionDecision::NothingToAdopt`: the local branch's RefState chain contains the bundle's tip), asked of the
/// archive by the same walk, [`crate::bundle::ref_state_chain_contains`], over the **local** chain only (the delivered side is compared by id, never read): no walk of the history's blocks.
/// `Ok(None)`: neither (the branch is behind, diverged or unrelated), and the caller keeps what it said.
pub(crate) fn branch_already_here(
    reader: &impl ObjectReader,
    local_ref_state: ObjectId,
    delivered_ref_state: ObjectId,
) -> Result<Option<BranchHere>> {
    if local_ref_state == delivered_ref_state {
        return Ok(Some(BranchHere::AtTip));
    }
    Ok(
        super::ref_state_chain_contains(reader, local_ref_state, delivered_ref_state)?
            .then_some(BranchHere::Contains),
    )
}

/// **What a delivered tag is, where a local ref of its name exists** (0.69.0 fix 3, the external architect's reply 090 §5.2). [`begin_adoption`]'s own reason names a local *branch* and
/// sends the reader to `merge`, which refuses every `tags/` ref; for a tag the answer says what is true: a local **tag** is there, and it names the archive's block (then it is already
/// here: [`TagHere::SameBlock`]) or another (a tag is not moved or replaced: [`TagHere::AnotherBlock`], whose sentence names only commands that read a received tag: `diff`, `log`,
/// `extract`; each is run by `s5_fix3_a_tag_that_is_already_here_is_named_as_a_tag`). `Ok(None)` where either ref is not a tag: the caller keeps the branch sentence.
pub(crate) fn tag_already_here(
    reader: &impl ObjectReader,
    local_ref_state: ObjectId,
    delivered_ref_state: ObjectId,
    ref_name: &str,
    destination: &str,
) -> Result<Option<TagHere>> {
    let block_of = |ref_state: ObjectId| -> Result<Option<ObjectId>> {
        let envelope = reader
            .read_typed(ref_state, prikk_object::ObjectType::RefState)?
            .ok_or_else(|| PrikkError::Integrity(format!("missing RefState {ref_state}")))?;
        let payload = RefStatePayload::decode_canonical(
            &envelope.canonical_payload,
            envelope.schema_version,
        )?;
        if payload.kind != prikk_object::RefKind::Tag {
            return Ok(None);
        }
        Ok(Some(
            crate::refs::resolve_ref_tip_block(reader, &payload)?.0,
        ))
    };
    let (Some(local), Some(delivered)) =
        (block_of(local_ref_state)?, block_of(delivered_ref_state)?)
    else {
        return Ok(None);
    };
    Ok(Some(if local == delivered {
        TagHere::SameBlock
    } else {
        TagHere::AnotherBlock {
            reason: format!(
                "a local tag {ref_name} already exists and names another block ({local}; the archive's names {delivered}), and a tag is not moved or replaced; the archive's is kept as {destination}. \
                 `prikk diff --from {ref_name} --to {destination}` shows what differs, and `prikk log --ref {destination}` and `prikk extract --ref {destination} <new directory>` read it"
            ),
        }
    }))
}

/// Everything [`begin_adoption`] reads.
pub(crate) struct AdoptionInputs<'a> {
    pub(crate) layout: &'a RepositoryLayout,
    pub(crate) ref_store: &'a RefStore,
    pub(crate) importer: Importer,
    /// The local branch name that would be created (`heads/main`).
    pub(crate) ref_name: &'a str,
    /// Where the delivery lands without adoption (`remotes/heads/main`).
    pub(crate) destination: &'a str,
    pub(crate) allow_non_fast_forward: bool,
    /// 0.69.0 Series 2 B2: the one state the ref may already hold without being "an existing branch": the state of **this import's own chain** that an
    /// earlier run of it published before it was stopped (`archive import` on a resume). `None` for every other caller: the ref must be absent.
    pub(crate) may_hold: Option<ObjectId>,
}

/// Shared half 1 (see the module doc). `classify` is called only when a received pointer already exists at
/// `inputs.destination`, and gives (class, chain) of the delivery against it.
///
/// **Three steps, in this order, and the archive calls all three through this one function.** 0.70.0 (RFC 154 §6) split it so that the
/// bundle importer can run steps 2 and 3 for a branch that already exists, without a parameter on this function that the archive could
/// reach by accident: [`require_ref_absent`], [`require_queue_does_not_own`], [`classify_against_received`].
pub(crate) fn begin_adoption(
    inputs: &AdoptionInputs<'_>,
    classify: impl FnOnce() -> Result<(BundleConnectivityClass, RefStateChainRelation)>,
) -> Result<AdoptionStart> {
    if let Some(start) = require_ref_absent(inputs)? {
        return Ok(start);
    }
    require_queue_does_not_own(inputs)?;
    classify_against_received(inputs, classify)
}

/// Step 1: the ref is absent locally. A name that exists is not overwritten, and the way forward depends on whether the two histories are
/// related, which this function does not decide; it names both. `Some` is the fall-through to report; `None` means go on.
pub(crate) fn require_ref_absent(inputs: &AdoptionInputs<'_>) -> Result<Option<AdoptionStart>> {
    let AdoptionInputs {
        ref_store,
        importer,
        ref_name,
        destination,
        may_hold,
        ..
    } = inputs;
    if let Some(existing) = ref_store
        .read_current_ref_state_id(ref_name)?
        .filter(|existing| Some(*existing) != *may_hold)
    {
        return Ok(Some(AdoptionStart::FellThrough {
            reason: format!(
                "a local branch {ref_name} already exists (at RefState {existing}), and adopting onto an existing ref is not \
                 done; the history is kept as {destination}. If the two histories share a root, bring it in with {merge}; if they are \
                 unrelated, the only route today is a new repository: `prikk setup <new-dir>`, then `prikk {verb} --adopt` there",
                verb = importer.verb,
                merge = crate::ref_resolution::merge_received_command(ref_name, destination),
            ),
        }));
    }
    Ok(None)
}

/// Step 2: 0.56.0 step W3 (R4): never adopt a name the active WAL already holds queued, unsealed work for. `seal` first.
pub(crate) fn require_queue_does_not_own(inputs: &AdoptionInputs<'_>) -> Result<()> {
    crate::commit_boundary::active::refuse_if_active_queue_owns_ref(
        inputs.layout,
        inputs.ref_name,
        &format!("adopting {}", inputs.ref_name),
    )
}

/// Step 3: the received pointer at the destination: adopting must not silently erase what this repository already received there.
pub(crate) fn classify_against_received(
    inputs: &AdoptionInputs<'_>,
    classify: impl FnOnce() -> Result<(BundleConnectivityClass, RefStateChainRelation)>,
) -> Result<AdoptionStart> {
    let AdoptionInputs {
        layout,
        importer,
        ref_name,
        destination,
        allow_non_fast_forward,
        ..
    } = inputs;
    let mut remote_reason = None;
    let mut class = BundleConnectivityClass::NoLocalHistory;
    let mut chain = None;
    if crate::received::read_received_pointer(layout, destination)?.is_some() {
        let (found_class, found_chain) = classify()?;
        class = found_class;
        chain = Some(found_chain);
        if matches!(
            class,
            BundleConnectivityClass::Rollback
                | BundleConnectivityClass::Diverged
                | BundleConnectivityClass::DoesNotConnect
        ) {
            if !allow_non_fast_forward {
                return Err(PrikkError::BundleNonFastForward {
                    command: importer.command,
                    class: class.as_str(),
                    message: format!(
                        "{verb} --adopt: adopting {ref_name} would be a {class} against the received pointer already held at \
                         {destination} -- refusing rather than silently rewriting received history; pass \
                         --allow-non-fast-forward to adopt it anyway",
                        verb = importer.verb,
                        class = class.as_str(),
                    ),
                });
            }
            remote_reason = Some(format!(
                "adopted despite a {} against the received pointer already held at {destination} (--allow-non-fast-forward)",
                class.as_str()
            ));
        }
    }
    Ok(AdoptionStart::Ready {
        remote_reason,
        class,
        chain,
    })
}

/// Shared half 2a, the **pre-write** form: when `ref_name` is `current_branch`, refuse -- before the importer writes anything --
/// a worktree that is not clean against its record or that has files in the way of the tip's. Captures nothing durable (the
/// returned capture is dropped: a resume is a new process, and the authoritative capture runs again after the writes, in
/// [`capture_for_current_branch`]). `target_block_id` is the Block the adopted tip points at, read through `reader`, which may
/// be the importer's own overlay of the artifact on the local store.
///
/// Returns the paths of the tip's files **already in the worktree with the tip's bytes** (0.69.0 Series 2: `archive import` journals them, so a cancel never
/// removes a file that was there before the import); empty when `ref_name` is not the current branch.
pub(crate) fn refuse_current_branch_obstacles(
    layout: &RepositoryLayout,
    current_branch: Option<&str>,
    ref_name: &str,
    reader: &impl ObjectReader,
    target_block_id: ObjectId,
) -> Result<Vec<String>> {
    let Some(branch) = current_branch.filter(|branch| *branch == ref_name) else {
        return Ok(Vec::new());
    };
    let active_replay =
        Wal::for_layout(layout, crate::foundation::layout::DEFAULT_ACTIVE_NAME).replay()?;
    let pending = capture_resuming_into(layout, branch, &active_replay, reader, target_block_id)?;
    require_nothing_in_the_way_for_block(
        layout,
        &pending,
        reader,
        branch,
        target_block_id,
        &format!("adopting {branch}"),
        None,
    )
}

/// [`require_worktree_clean_and_capture_resuming`] into the state `target_block_id` holds (0.70.0 fix 5, review 100 §2.2): where an earlier run of this import was stopped while it wrote
/// the files, a file that already holds the bytes of the state being written is not a change the user made -- the switch's own test -- so the same import again finishes. A file the
/// user changed is refused as before.
fn capture_resuming_into(
    layout: &RepositoryLayout,
    branch: &str,
    active_replay: &crate::wal::WalReplay,
    reader: &impl ObjectReader,
    target_block_id: ObjectId,
) -> Result<PendingCurrentBranchMaterialization> {
    let (target_replay, _anchor_fallback) =
        crate::patch_replay::replay_for_verified_worktree_write_by_block_id(
            layout,
            reader,
            branch,
            target_block_id,
        )?;
    require_worktree_clean_and_capture_resuming(
        layout,
        branch,
        active_replay,
        &format!("adopting {branch}"),
        Some(&target_replay.manifest),
    )
}

/// Shared half 2 (see the module doc): when `ref_name` is `current_branch`, require a clean worktree and nothing in the way of
/// the final tip's files, capture the old files, and set the switch marker; `None` when it is not the current branch.
///
/// `final_ref_state_id` is the last RefState the adoption will publish; its target is already a held Block (the importer
/// wrote every carried object before this runs). `backstop_note` replaces "nothing was written" in a refusal that comes after
/// the importer's own writes.
pub(crate) fn capture_for_current_branch(
    layout: &RepositoryLayout,
    current_branch: Option<&str>,
    ref_name: &str,
    reader: &impl ObjectReader,
    final_ref_state_id: ObjectId,
    backstop_note: Option<&str>,
) -> Result<Option<PendingCurrentBranchMaterialization>> {
    if current_branch.is_none_or(|branch| branch != ref_name) {
        return Ok(None);
    }
    let target_envelope = reader.read_object(final_ref_state_id)?.ok_or_else(|| {
        PrikkError::Integrity(format!(
            "adopting {ref_name}: RefState {final_ref_state_id} was not written by the import -- refusing to adopt"
        ))
    })?;
    let target_state = RefStatePayload::decode_canonical(
        &target_envelope.canonical_payload,
        target_envelope.schema_version,
    )?;
    capture_for_current_branch_at_block(
        layout,
        current_branch,
        ref_name,
        reader,
        target_state.target_object_id,
        backstop_note,
    )
}

/// [`capture_for_current_branch`] for a branch that will name `target_block` by a RefState **not yet written** (0.71.0 Series 4c: the one state an import signs when the branch takes a
/// delivered block that holds its own). The block is held: the importer wrote every carried object before this runs.
pub(crate) fn capture_for_current_branch_at_block(
    layout: &RepositoryLayout,
    current_branch: Option<&str>,
    ref_name: &str,
    reader: &impl ObjectReader,
    target_block: ObjectId,
    backstop_note: Option<&str>,
) -> Result<Option<PendingCurrentBranchMaterialization>> {
    let Some(branch) = current_branch.filter(|branch| *branch == ref_name) else {
        return Ok(None);
    };
    let active_replay =
        Wal::for_layout(layout, crate::foundation::layout::DEFAULT_ACTIVE_NAME).replay()?;
    let pending = capture_resuming_into(layout, branch, &active_replay, reader, target_block)?;
    require_nothing_in_the_way_for_block(
        layout,
        &pending,
        reader,
        branch,
        target_block,
        &format!("adopting {branch}"),
        backstop_note,
    )?;
    mark_current_branch_switch_pending(layout, &pending)?;
    Ok(Some(pending))
}

/// **0.71.0 Series 3d: one id for one refusal.** `error`, as the refusal of the raise site that gave it `id`: a `Precondition` or an `Integrity` (what the import's own checks raise for a delivery that is refused)
/// becomes a [`PrikkError::Refusal`] with that id and the same message, so `bundle import`, `bundle preview` and `archive import` print the id the raise site gave it, and not `refused` or
/// `damaged-repository`. An error that already says what it is (a typed refusal, the delivery-class refusals, a forged signature, a lock, an I/O failure, an unsupported format) is returned as it was.
#[must_use]
pub(crate) fn refused_as(id: &'static str, error: PrikkError) -> PrikkError {
    match error {
        PrikkError::Precondition(message) | PrikkError::Integrity(message) => PrikkError::Refusal {
            kind: RefusalKind::Named { id },
            message,
        },
        error @ (PrikkError::Refusal { .. }
        | PrikkError::BundleNonFastForward { .. }
        | PrikkError::ForgedPublicationSignature { .. }
        | PrikkError::Io { .. }
        | PrikkError::LockConflict { .. }
        | PrikkError::IncompletePublication(_)
        | PrikkError::UnsupportedRepositoryFormat(_)
        | PrikkError::MaintainerKeyIdBound { .. }) => error,
        other => PrikkError::Refusal {
            kind: RefusalKind::Named { id },
            message: other.to_string(),
        },
    }
}

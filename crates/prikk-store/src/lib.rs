#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(not(test), deny(clippy::print_stderr))]

//! Storage crate for Prikk repositories.
//!
//! This crate is everything a repository does on disk and in memory: the `.prikk/` layout and its format marker; object storage and the WAL;
//! ref-state and ref-log publication; the maintainer trust chain (adoption, removal, retirement); worktree status and patch authoring, with
//! arbitrary-span text edits; patch replay, checkout and rollback (inverse planning, drafts, sealed rollback blocks); merge evidence and merge
//! execution, over the conservative subset of patches the patch algebra can prove confluent (a merge it cannot prove is refused, with a reason);
//! bundles and archives (export, preview, verify, import) and the area for received history; and `verify`, `doctor` and the ways out they name.
//! What is not here: plugin execution (there are no audit plugins; `seal` takes `--allow-no-audit`), and any network transport (prikk has no
//! network code: repositories exchange bundle and archive files).
//!
//! **This crate's own Rust API has no stability promise in v0.** It is published so `prikk`'s own
//! binary crate can depend on it and so its types are reachable from documentation, not because its
//! function signatures, module layout, or public items are a supported interface in their own right.
//! The `prikk` CLI's own stdout/stderr text and `--format json` output are the interface to build on.
//! Whether the library API ever gains its own stability promise is a decision made at 1.0, on its own
//! RFC -- see
//! [release, versioning, and compatibility](https://github.com/prikk-vcs/prikk/blob/main/docs/src/reference/release-compatibility.md#core-caveats)
//! for the project's current policy in full.

// RFC 131 §2.2a ruling (b): the `author` name family (author_key_index, author_signing).
mod anchor_fallback;
mod anchor_trust;
mod confirmed_history;
mod framed_source;
mod object_bound;
// RFC 155 §9: `prikk archive export|verify|import`, the whole-repository artifact. Implemented
// across four parts (export, verify, import A, import B), all of which exist.
mod archive;
mod artifact_format;
mod author;
mod blob_access;
mod block_state;
// RFC 151 increment 2: `prikk branch switch`.
mod branch_switch;
mod bundle;
mod checkout;
mod claim_chain;
pub use claim_chain::{RecognizingClaim, recognizing_claims};
// RFC 131 §6d.2's first grouping under the lifted §6a prohibition: `active` and `worktree_patch`,
// two co-designed layers each checking the half of a commit boundary the other owns.
mod commit_boundary;
mod commit_index;
mod compact;
mod verify_summary;
mod way_out;
// RFC 147 §2f: what commit will do with each live rename declaration, shared with worktree-status.
mod declaration_resolution;
mod diff;
mod doctor;
mod extract;
mod extract_refusal;
mod file_mode;
mod format_upgrade;
mod signature_admission;
// RFC 131 §2 / RFC 130 §2.3's "foundation" grouping: layout, fsutil, byte_cursor, file_codec,
// frame_resync, container, index, generation -- a wide, one-directional base, grouped by role.
mod format;
mod foundation;
mod history;
mod history_gate;
pub use history_gate::{
    Behind, Building, HISTORY_NOT_TRUSTED_REFUSAL, HistoryTrustFinding, Judged,
    ensure_history_trusted, ensure_may_build_on, history_refusal, plan_caches_rebuild,
    rebuild_caches, set_history_notice_printer, with_queued_work_way_out,
};
mod ignore;
mod lifecycle_cache;
mod line_diff;
mod lock;
mod lock_holder;
mod maintainer_signing;
mod memory_store;
mod merge;
mod new_key_route;
// Production node-id minting (DC-09 Phase 4.4a-1), consumed by node-addressed worktree authoring
// (4.4a-2) for fresh-node creation. RFC 131 §2.2a ruling (b): the `node` name family (node_id_gen,
// node_lifecycle).
mod node;
mod not_replayed;
mod object_store;
// Patch algebra foundation and evidence contract (DC-16/DC-21), now production-compiled through the
// DC-22 read-only merge-evidence store boundary. RFC 131 §2.2a: the `patch` name family is NOT
// grouped -- measured to introduce new coupling-graph cycles (patch<->merge, patch<->tag_travel);
// see the report.
mod patch_algebra;
mod patch_checkout;
mod patch_exchange;
mod patch_inverse;
mod patch_replay;
mod patch_set_digest;
mod path;
// RFC 131 §2.2a ruling (b): the `received` name family (received, received_index).
mod point;
mod point_reading;
mod pointer_rebuild;
mod received;
mod recognition_claim;
mod ref_completion;
mod ref_extension;
mod ref_resolution;
mod stderr;
pub use stderr::{write_stderr, write_stderr_line};
mod refs;
mod rename_declaration;
mod rfc111_seal_simulation;
// RFC 131 §6f, grouping increment 1: the three `rollback_*` modules became `rollback::{draft,
// preview, verify}`. §2.2a had refused this grouping for a `verify <-> rollback` cycle; qualified
// node naming removed the collapse that created it, re-measured before and after the move. Root
// export names below are unchanged -- this is grouping, not an API change.
mod rollback;
mod seal_from_accepted;
// RFC 142: `prikk show` -- what a block or patch changed.
mod recovery_log;
mod show;
mod signature_diagnostics;
mod snapshot;
mod state_root;
mod sync_negotiation;
mod tag_travel;
mod text_span;
mod trust;
mod trust_chain;
mod trust_index;
mod trust_retirement;
// 0.57.0 step 3, S5b: `prikk uncommit`, the inverse of `commit` for work that has not been sealed.
mod unaccepted_log;
pub use unaccepted_log::refuse_a_taken_back_claim;
mod uncommit;
mod unlock;
pub(crate) mod verify;
mod wal;
// RFC 131 §2.2a: the `worktree` name family is NOT grouped -- measured to reconnect into the
// coupling gate's own SCC (worktree_patch -> worktree -> active/patch_replay/lifecycle_cache ->
// ... -> active); see the report. `worktree_patch` itself moved to `commit_boundary` at §6d.2,
// grouped with `active` specifically, not with this family.
mod verified_blocks;
mod worktree;
// 0.56.0 step W2 (R1/R2): the recorded worktree baseline -- grouped with this same family since it
// depends on `patch_replay`/`wal`/`commit_boundary`'s active-ref-ownership exactly as
// `worktree_status` already does.
mod worktree_baseline;
mod worktree_marker;
// 0.56.0 step W3b: the shared "clean against the record, mark dirty, materialize through the
// verified path" sequence R3's ruling gives, used by `branch_switch` and by every producer that
// moves the current branch.
mod queue_held;
mod worktree_materialize;
mod worktree_status;

// RFC 131 §2.2a ruling (a): these eight were already one contiguous #[cfg(test)] run above --
// gates, evidence harnesses and shared fixtures, not production code -- and are now one directory
// (`test_gates/`) rather than eight top-level entries. `rfc111_seal_simulation` stays where it was: it
// is gated `cfg(any(test, feature = "test-support"))` by its own inner attribute, not by this run.
#[cfg(test)]
mod test_gates;

pub use anchor_fallback::take_anchor_fallbacks;
#[cfg(feature = "test-support")]
pub use anchor_trust::{anchor_uses_for_test_support, reset_anchor_uses_for_test_support};
pub use archive::{
    ArchiveExportReport, ArchiveImportOptions, ArchiveImportReport, ArchiveLeftOut,
    ArchiveMissingContent, ArchiveSectionKind, ArchiveUnreferencedRemnant, ArchiveVerifyReport,
    CancelImportReport, CancelImportStep, CancelWorktreeReport, CarriedMaintainerKeySummary,
    InterruptedImport, LandingOrigin, LandingOutcome, PlanTimeRefState, PlannedRefLanding,
    cancel_import, export_archive, import_archive, interrupted_import, interrupted_import_short_id,
    verify_archive,
};
#[cfg(feature = "test-support")]
pub use archive::{
    clear_object_over_bound_threshold_for_test, lower_object_over_bound_threshold_for_test,
};
pub use author::author_key_index::{
    AuthorKeyBinding, PatchAuthor, PatchAuthorOutcome, RecordedAuthorKeys, author_key_binding,
    patch_author, recorded_author_keys,
};
pub use author::author_retirement::{
    AUTHOR_KEY_RETIRED_REFUSAL, AuthorKeyRetirement, UnseenRetiredAuthor, author_key_retirement,
    author_keys_retirements, author_retirements_not_shown,
};
pub use author::author_signing::{AuthorSigner, Ed25519AuthorSigner, author_signature};
#[cfg(feature = "test-support")]
pub use block_state::anchored_parent::{Rfc159IdentityReport, rfc159_identity_probe};
pub use block_state::{
    BlockLineage, BlockStateOutcome, BlockStateStatus, NotReplayedReachedBy,
    derive_next_state_root, seal_block, validate_block_v2_shape,
};
pub use branch_switch::{
    BranchSwitchReport, WayOutReader, current_branch_way_out, switch_branch,
    with_current_branch_way_out,
};
pub use bundle::advance_check::refuse_a_received_branch_that_fails_verify;
pub use bundle::{
    AdoptionRequest, BundleAdoption, BundleConnectivityClass, BundleExportReport,
    BundleImportAdoption, BundleImportOptions, BundleImportRefusal, BundleImportReport,
    BundleManifest, BundleMeeting, BundlePreviewConflict, BundlePreviewConnectivity,
    BundlePreviewEffect, BundlePreviewEffectKind, BundlePreviewReport,
    BundlePreviewSealerSignature, BundleScope, BundleSource, BundleVerifyReport,
    CurrentBranchReader, DEFAULT_BUNDLE_MAX_OBJECT_BYTES, DEFAULT_BUNDLE_MAX_OBJECT_COUNT,
    DEFAULT_BUNDLE_MAX_TOTAL_BYTES, OpenSigner, PublishedWith, RefStateChainRelation,
    adopt_received_branch, export_bundle, export_bundle_with_ref_log, import_bundle,
    import_bundle_adopting, maintainer_key_is_adopted, no_key_for_a_tag, no_records_no_key,
    preview_bundle, preview_bundle_adopting, preview_bundle_reporting_anchor,
    read_bundle_origin_ref, read_bundle_scope, verify_bundle,
};
#[cfg(feature = "test-support")]
pub use bundle::{
    clear_bundle_object_over_bound_threshold_for_test,
    lower_bundle_object_over_bound_threshold_for_test,
};
pub use checkout::{
    CheckoutMaterialization, CheckoutPlan, DEFAULT_CHECKOUT_REF, SnapshotCheckoutPlan,
    prepare_checkout_plan, prepare_checkout_plan_at_point, prepare_snapshot_checkout_plan,
    prepare_snapshot_checkout_plan_at_point,
};
pub use commit_boundary::active::{
    ActiveCommitResult, ActiveRefMetadata, ActiveRefOwnership, ActiveSession, active_ref_ownership,
    finish_active_publication_cleanup, read_active_ref_metadata, refuse_if_active_queue_owns_ref,
    remove_active_ref_metadata, require_active_ref_for_non_empty_wal, write_active_ref_metadata,
};
pub use commit_boundary::classification::{
    RestoreRefusalContext, Verdict, classify, write_refusal_reason,
};
pub use commit_boundary::witness::{
    WitnessRecord, WitnessState, append_patch_and_witness, clear_witness, read_witness,
};
pub use commit_boundary::worktree_patch::{
    CachesRebuildReport, DEFAULT_ACTIVE_PATCH_LIMIT, DeclarationDisclosure,
    DeclarationDisclosureReason, FileTooLargeToShare, LifecycleCacheRebuildReport,
    MOVE_HINT_SUMMARY_THRESHOLD, MoveHintCandidate, MoveHints, TooLargeKind,
    WorktreePatchCommitOptions, WorktreePatchCommitReport, WorktreePatchOperationKind,
    WorktreePatchOperationSummary, commit_worktree_changes_signed,
    commit_worktree_changes_signed_under_lock,
};
pub use commit_index::{
    COMMIT_INDEX_DIVERGENCE_ADVICE, CommitIndexDivergence, CommitIndexRebuildReport,
};
pub use compact::{
    CompactionReport, KeepSlotReport, compact_received_index, compact_received_index_keep_slot,
    compact_ref_pointer_index, compact_trust_policy, compact_trust_policy_keep_slot,
    plan_compact_received_index, plan_compact_received_index_keep_slot,
    plan_compact_ref_pointer_index, plan_compact_trust_policy, plan_compact_trust_policy_keep_slot,
    precheck_received_index_before_compaction, precheck_ref_pointer_index_before_compaction,
    precheck_trust_policy_before_compaction,
};
pub use confirmed_history::AdoptedHistoryNote;
pub use declaration_resolution::{DeclarationOutcome, DeclarationResolution};
pub use diff::{
    DiffEntry, DiffPoint, DiffReport, DiffStatus, UnsupportedPath, WORKTREE_POINT,
    WorktreeDiffFrom, diff_points_reporting_anchor, diff_worktree_reporting_anchor,
};
pub use doctor::{
    ActiveSessionRepairOutcome, ActiveSessionRepairStatus, CommitSummary,
    DiscardDamagedCommitsPlan, DoctorIssue, DoctorRepairOptions, DoctorRepairReport, DoctorReport,
    DoctorSeverity, RefCandidateAction, RefCandidateKind, RefCandidateOutcome,
    RemoveRefCandidatesReport, RemoveStaleTempsReport, RepairTailsFileOutcome, RepairTailsReport,
    RestoreQueueTargetPlan, StaleTempAction, StaleTempOutcome, discard_damaged_commits,
    doctor_repository, plan_discard_damaged_commits, plan_remove_ref_candidates,
    plan_remove_stale_temps, plan_repair_tails, plan_restore_queue_target, remove_ref_candidates,
    remove_stale_temps, repair_object_index, repair_pointer_index_tail, repair_repository,
    repair_tails, restore_queue_target,
};
pub use doctor::{UnacceptAllReport, UnreadableLog, plan_unaccept_all, unaccept_all};
pub use extract::{
    ExtractChainLink, ExtractPlan, ExtractPlanContent, ExtractPlanEntry, prepare_extract_plan,
    prepare_extract_plan_for_claim, read_extract_blob_content, rename_new_directory_no_replace,
};
pub use extract_refusal::{
    ChainCandidateSignature, ChainSignatureOutcomeKind, ClaimChainCycleInfo,
    ClaimChainSharedBlockInfo, ClaimDoesNotFoldInfo, ClaimParentNotSealedInfo,
    ClaimSignatureInvalidInfo, ExtractError, ExtractRefusalKind, NoCheckpointReason,
};
pub use format_upgrade::{
    AnchorLevelled, FormatTarget, FormatUpgradeOutcome, format_twelve_proofs_in,
    unaccepted_log_way_out_in, upgrade_repository_format, upgrade_repository_format_in,
    upgrade_repository_format_in_to, upgrade_repository_format_to,
};
pub use foundation::fsutil::{directory_accepts_new_entries, report_sync_calls_if_requested};
pub use foundation::index::IndexRepairReport;
pub use foundation::layout::{
    ContainerSlot, DEFAULT_ACTIVE_NAME, LockableContainer, RepositoryFormat, RepositoryLayout,
};
pub use history::{
    BlockEntry, BlockHistory, DEFAULT_HISTORY_LIMIT, HistoryAfter, HistoryPosition, LocalRefName,
    LogOperation, PositionEntry, RefPositions, block_is_in_ref_history, load_block_history,
    load_block_history_after, load_history_operations, load_received_ref_positions,
    load_ref_positions,
};
#[cfg(feature = "test-support")]
pub use lifecycle_cache::incremental::{
    BaselineCacheRung, LadderTip, LifecycleCacheHeader, LifecycleStateShape,
    lifecycle_cache_header_for_test_support, lifecycle_cache_state_digest_for_test_support,
    poison_lifecycle_cache_for_test_support,
};
pub use lifecycle_cache::incremental::{
    LifecycleCacheDivergence, lifecycle_cache_divergence_advice,
};
#[cfg(feature = "test-support")]
pub use lifecycle_cache::replay::{IdOnlyHistory, ReplayTimeSplit};
pub use lock::{
    ActiveLock, ContainerLockGuard, DEFAULT_LOCK_WAIT_SECONDS, LOCK_WAIT_ENV,
    MAX_LOCK_WAIT_SECONDS, RefLock, acquire_container_locks, refuse_without_waiting,
};
pub use maintainer_signing::{Ed25519MaintainerSigner, MaintainerSigner, maintainer_signature};
pub use memory_store::MemoryObjectStore;
pub use merge::evidence::{
    MERGE_PLAN_ROWS, MergeEvidenceDisplay, MergeEvidenceDisplayFoldedThrough,
    MergeEvidenceDisplayItem, MergeEvidenceDisplayOperation, MergeEvidenceDisplayOperationContent,
    MergeEvidenceDisplaySelector, MergeEvidenceTarget, MergePlanDisplay, MergePlanRow,
    NOTHING_TO_ADOPT_ACTION, merge_operation_kind_id, merge_outcome_id, prepare_merge_evidence,
    prepare_merge_plan,
};
pub use merge::execute::{MergeExecutionReport, execute_merge, execute_merge_under_lock};
#[cfg(feature = "test-support")]
pub use object_store::append_superseding_record_for_test_support;
pub use object_store::{
    FileObjectStore, ObjectReadSnapshot, ObjectReader, ObjectWriteSession, ObjectWriter,
};
pub use patch_checkout::{
    PatchDeletionConflict, PatchDeletionPlan, PatchMaterializationReport,
    materialize_patch_checkout, materialize_patch_checkout_reporting_anchor,
    materialize_patch_checkout_under_lock_reporting_anchor,
    materialize_patch_checkout_with_deletions,
    materialize_patch_checkout_with_deletions_reporting_anchor,
    materialize_patch_checkout_with_deletions_under_lock_reporting_anchor,
    plan_patch_checkout_deletions, plan_patch_checkout_deletions_at_point_reporting_anchor,
    plan_patch_checkout_deletions_reporting_anchor,
};
pub use patch_exchange::{
    AcceptOptions, AcceptReport, AcceptedAuthorSignature, ClaimSignatureVerification,
    DEFAULT_EXCHANGE_ARTIFACT_MAX_OBJECT_BYTES, DEFAULT_EXCHANGE_ARTIFACT_MAX_OBJECT_COUNT,
    DEFAULT_EXCHANGE_ARTIFACT_MAX_TOTAL_BYTES, ExchangeExportReport, PendingClaimSignatureOutcome,
    PendingPatchClaim, PendingPatchEntry, accept_exchange_artifact,
    accept_exchange_artifact_streaming, export_exchange_artifact, patch_authors,
    pending_patches_with_claims,
};
// 0.72.0 Series 3 (format 12): `prikk sync unaccept`.
pub use patch_exchange::{
    MissingPatch, SealedPatch, UnacceptDone, UnacceptOutcome, UnacceptRefusal, WhyNeeded,
    unaccept_patches,
};
pub use patch_inverse::{
    PatchInverseOperationKind, PatchInverseOperationSummary, PatchInversePlan,
    prepare_patch_inverse_plan,
};
pub use patch_replay::{
    PatchPlanContent, PatchPlanContentEntry, PatchPlanContentReport, PatchPlanCoverage,
    PatchReplayPlan, SnapshotAnchorFallback, prepare_patch_plan_content_report,
    prepare_patch_plan_content_report_at_point_reporting_anchor,
    prepare_patch_plan_content_report_reporting_anchor, prepare_patch_replay_plan,
    prepare_patch_replay_plan_at_point_reporting_anchor,
    prepare_patch_replay_plan_reporting_anchor,
};
#[cfg(feature = "test-support")]
pub use patch_replay::{
    baseline_cache_rung_for_test_support, id_only_history_for_test_support,
    ladder_walk_for_test_support, lifecycle_state_shape_for_test_support,
    replay_time_split_for_test_support, replayed_block_count_at_point_for_test_support,
};
#[cfg(feature = "test-support")]
pub use patch_set_digest::patch_ids_pending_disabling_held_block_subtraction_for_test;
pub use patch_set_digest::{
    PatchSetDigest, PatchSetResolution, accepted_but_unsealed_patch_ids, compute_patch_set_digest,
    compute_patch_set_digest_and_count_from_block, compute_patch_set_digest_for_ref,
    compute_patch_set_digest_from_block, patch_ids_in_ref, patch_ids_named_by_any_held_block,
    patch_ids_pending, patch_ids_reachable_from_block, patch_ids_taken_back,
    patch_set_digest_preimage, resolve_patch_set_digest, unaccepted_log_incomplete_end_bytes,
    unaccepted_log_incomplete_end_note,
};
pub use path::{RepoPath, validate_no_path_collisions, validate_repo_path};
pub use point::{
    Point, PointKind, is_bare_block_id, is_point_name, refuse_block_point_for_worktree_write,
};
pub use point_reading::{
    PathContent, PathReadError, PathReadRefusalKind, PointEntry, PointEntryEncoding,
    PointEntryKind, TreeListing, list_tree_at_point_reporting_anchor, parse_tree_prefix,
    read_path_at_point_reporting_anchor, unpublished_branch_tree_listing,
};
pub use pointer_rebuild::{
    DroppedLead, RebuildPlan, RefRebuildEntry, RestoredRef, plan_pointer_index_rebuild,
    rebuild_pointer_index,
};
pub use received::remove::{
    ReceivedRemoveReport, plan_remove_received_pointer, remove_received_pointer,
};
#[cfg(feature = "test-support")]
pub use received::write_received_pointer_for_test;
pub use received::{
    ReceivedPointer, list_received_pointers, read_received_pointer, validate_received_ref,
};
pub use recognition_claim::{
    RecognitionClaimConsistency, check_recognition_claim_consistency, order_claims_for_sealing,
};
pub use recovery_log::{
    RecoveryClearView, RecoveryEntryKind, RecoveryEntryView, RecoveryListing, RecoveryRef,
    RestoreConditionView, RestorePlanView, RestoreStepView, recovery_clear, recovery_list,
    recovery_restore, recovery_verify_line,
};
pub use ref_completion::{
    CompletionPlan, CompletionRefusal, complete_publication_step, complete_ref_publication,
    incomplete_publication_refusal_naming_any_lead, plan_ref_completion,
    refine_incomplete_publication,
};
pub use ref_extension::{
    BRANCH_CLOSED_REFUSAL, branch_closed_refusal, ensure_ref_may_be_extended, reopen_clause,
};
pub use ref_resolution::{
    BlockStanding, ReceivedRefs, block_standing, require_block_reached_locally,
    require_existing_ref, resolve_branch_source_block, resolve_point,
};
pub use refs::missing_ref_state_sentence;
pub use refs::ref_log_summary::is_unpublished_local_branch;
pub use refs::{
    PointerIndexRepair, RefFileOutcome, RefFileStatus, RefItemOutcome, RefItemStatus, RefLogRecord,
    RefLogReplay, RefPointerSummary, RefPublication, RefPublicationIssue, RefRecoveryCandidate,
    RefStore, closed_current_branch, current_branch, ensure_may_publish,
    ensure_no_incomplete_publication_except, ensure_ref_not_closed, resolve_ref_tip_block,
    validate_local_branch_ref, validate_local_tag_ref,
};
#[cfg(feature = "test-support")]
pub use refs::{
    force_ref_pointer_to_arbitrary_state_for_test_support,
    remove_ref_pointer_entry_for_test_support,
};
pub use rename_declaration::{
    DeclarationRecordOutcome, RenameDeclaration, clear_rename_declarations,
    read_rename_declarations, record_rename_declaration, record_rename_declaration_under_lock,
};
#[cfg(feature = "test-support")]
pub use rfc111_seal_simulation::simulate_one_seal_for_test_support;
#[cfg(feature = "test-support")]
pub use rfc111_seal_simulation::{SnapshotFixture, publish_snapshot_fixture_for_test_support};
pub use rollback::draft::{
    RollbackDraftReport, append_rollback_draft, append_rollback_draft_under_lock,
};
pub use rollback::preview::{
    RollbackPreviewChange, RollbackPreviewChangeKind, RollbackPreviewPlan, prepare_rollback_preview,
};
pub use rollback::verify::{RollbackDraftVerification, verify_active_rollback_draft};
pub use verify::reachability::index_lost_advice;
pub use way_out::{RepairAction, SOUND_COPY, WayOut, WayOutRepair, is_machine_repair, ways_out};
// 0.56.0 step W3c-4: `seal_from_accepted_claim_in_batch` and
// `require_nothing_in_the_way_for_seal_batch` join this export for the same reason
// `require_nothing_in_the_way_for_published_ref` joins `worktree_materialize`'s own group below --
// `sync seal`'s own batch orchestration (the clean check, the in-the-way check, the marker, the
// materialize call) lives in `prikk-cli`'s `run_seal`, per this round's own ruling, so the CLI
// needs both named here.
pub use foundation::temp_files::{TempFile, TempFindings};
#[cfg(feature = "test-support")]
pub use lock_holder::writer_token_for_test_support;
pub use lock_holder::{TempUnjudgeable, TempWriter};
#[cfg(feature = "test-support")]
pub use lock_holder::{lock_body_naming_pid_for_test, lock_body_naming_running_process_for_test};
pub use new_key_route::{
    NewKeyRole, new_key_command, new_key_command_at, new_key_makes, new_key_to_path,
};
pub use not_replayed::NotReplayedNote;
pub use seal_from_accepted::{
    SealBatchPlan, SealFromAcceptedOutcome, plan_seal_batch,
    require_nothing_in_the_way_for_seal_batch, seal_from_accepted_claim,
    seal_from_accepted_claim_in_batch,
};
pub use show::{
    AcceptanceNote, PatchState, ShowBlobContent, ShowDeletePreimage, ShowOperation,
    ShowOperationContent, ShowPatch, ShowPathResolution, show,
};
pub use signature_admission::{
    DroppedSignature, DroppedSignatureReason, MAX_COUNTED_SIGNATURES_PER_OBJECT,
};
pub use signature_diagnostics::{SignatureEnvelopeIssue, SignatureEnvelopeSource};
pub use snapshot::SnapshotManifest;
pub use state_root::{
    StateRootContent, StateRootEntry, compute_state_root, state_leaf_hash, state_leaf_preimage,
};
pub use sync_negotiation::{
    DEFAULT_HAVE_LIST_MAX_PATCH_COUNT, DEFAULT_HAVE_LIST_MAX_TOTAL_BYTES,
    DEFAULT_SYNC_SUMMARY_MAX_REF_COUNT, DEFAULT_SYNC_SUMMARY_MAX_TOTAL_BYTES, HaveList,
    SyncArtifactBuildReport, SyncArtifactOutcome, SyncRefComparison, SyncRefComparisonState,
    SyncSummaryRefEntry, build_have_list, build_sync_artifact, build_sync_summary,
    compare_sync_summary, compute_sync_delta, decode_have_list, decode_sync_summary,
};
pub use tag_travel::{
    LocalTagCreation, ReceivedTagResolution, ReceivedTagSummary, TAG_HISTORY_NOT_HERE,
    TAG_HISTORY_WAY, TagSignatureVerification, adopt_tag, create_local_tag, create_local_tag_from,
    list_received_tags, received_tag_ids,
};
#[cfg(feature = "test-support")]
pub use trust::adopt_unchecked_for_test_support;
pub use trust::{
    AdoptedMaintainerKey, BindingDefect, CarriedKeyRepositoryStatus, GatedOperation,
    MAINTAINER_KEY_ID_MALFORMED, MAINTAINER_PUBLIC_KEY_MALFORMED, MaintainerTrustPolicy,
    PublicationSignatureOutcome, PublicationTrustFinding, PublicationTrustIssue,
    PublicationTrustSubject, Removal, add_trusted_maintainer, add_trusted_maintainer_at_setup,
    binding_defect, classify_carried_key_against_repository, classify_publication_signatures,
    key_id_argument_problem, load_maintainer_trust_policy, load_maintainer_trust_policy_or_empty,
    maintainer_trust_listing, refuse_a_misleading_binding, refuse_forged_publication_signature,
    remove_trusted_maintainer, verify_signer_trusted, verify_trusted_publication_envelope,
};
pub use trust_chain::key_pairs::{
    KeyStanding, KeyStillAdopted, key_retired_as, key_standing, key_still_adopted_as,
};
pub use trust_chain::record_file::TrustRecordFile;
pub use trust_chain::statement::StatementFile;
pub use trust_chain::view::{PointRefView, TransitionView, TrustChainView, trust_chain_view};
pub use trust_chain::{PointRef, Signing, Statement, TransitionAction, TrustPoint};
pub use trust_retirement::{
    AppliedStatement, AuthorRetirementDone, AuthorRetirementOutcome, AuthorRetirementPlan,
    Departure, DeparturePlan, ImportedKey, ImportedTrust, OthersAfterThePoint, Planned,
    RecordedTransition, RemovalDone, RetiredWorkBaseline, TransitionOutcome, apply_statement,
    export_trust_record, import_trust_record, pending_patches_under_retired_authors,
    pending_patches_under_retired_authors_among, plan_author_retirement, plan_departure,
    remove_trusted_maintainer_planned, retire_author_key, retire_trusted_maintainer,
    retired_author_patches_landed, rotate_trusted_maintainer,
};
pub use uncommit::{
    OperationFate, RecordOutcome, UncommitOperation, UncommitPlan, plan_uncommit, uncommit,
};
pub use unlock::{
    HeldLock, HolderClearReport, LOCK_KINDS, LivenessReason, PidLiveness, clear_lock,
    clear_locks_of_holder, find_held_lock, list_held_locks, locks_of_holder,
};
pub use verify::{
    ActiveWalMetadataStatus, ActiveWalOrderingIssue, AppendedFileTailStatus,
    AuthorSignatureVerification, BlockSealVerification, BlockSealers, ClosedBranchSetAside,
    ConnectivityIssue, ContainerInteriorDamage, GenerationLogDeductionNote, InterruptedAppend,
    NonAsciiPathInOldFormat, ObjectContainerTailStatus, ObjectItemOutcome, ObjectItemStatus,
    ObjectVerification, ReceivedUnadopted, RefTmpNonFile, RepositoryVerification,
    SealedPathCollision, StageOutcome, StageStatus, UnreachedContent, UnreachedObject,
    UnreferencedRemnant, VerificationStage, VerifyOptions, verify_repository,
    verify_repository_with_options,
};
pub use wal::{Wal, WalRecord, WalRepair, WalReplay};
pub use worktree::{
    SnapshotMaterializationReport, materialize_snapshot_checkout,
    materialize_snapshot_checkout_under_lock,
};
// 0.56.0 step W2 (R1): only the one entry point the CLI needs (`init`/`setup`'s own establishment of
// a fresh repository's genesis record) is public -- the comparison predicate (R2) and the record
// writer/reader stay `pub(crate)`, consumed only from inside this crate's own `commit`/`branch_switch`/
// `worktree_status`/`patch_checkout`/`worktree`/`seal_from_accepted`-adjacent call sites. `seal`
// itself lives in `prikk-cli`, so its own write call reaches the writer through this same re-export
// list, widened only as far as that one caller needs.
pub use ignore::{NESTED_REPOSITORY_SKIPPED, can_be_an_ignore_line};
pub use worktree_baseline::{
    record_initial_worktree_baseline, record_worktree_baseline,
    worktree_baseline_matches_fold_being_sealed,
};
pub use worktree_marker::{
    ProvisionalClearOutcome, ProvisionalWorktree, clear_provisional_marker_if_unchanged,
    ensure_worktree_replay_verified, interrupted_materialization_command, provisional_marker_bytes,
    provisional_worktree, refuse_while_a_stopped_run_names, worktree_materialization_interrupted,
};
pub use worktree_status::{
    QueueEnumeration, QueuedCommitSummary, QueuedOperationContent, QueuedOperationEntry,
    QueuedPatchEntry, QueuedPathResolution, WorktreeChange, WorktreeChangeKind,
    WorktreeStatusReport, enumerate_queue, enumerate_queued_patches, queued_commit_summaries,
    worktree_status,
};
// 0.56.0 step W3c-2: `branch create --from`'s own publish logic lives in `prikk-cli`
// (`crate::branch::run_create`), not here -- unlike `merge`/`archive import`/`sync seal` -- so it
// needs these re-exported narrowly, the exact precedent `switch_branch`/`worktree_status` already
// set just above, rather than moving `run_create` into this crate (the ruling's own call: a
// refactor with no behaviour attached, not done this round).
//
// 0.56.0 step W3c-3: `require_nothing_in_the_way_for_published_ref` joins this same group, for the
// identical reason -- `run_create` is the one caller of the new pre-write in-the-way check that
// lives outside this crate. `require_nothing_in_the_way` itself (the check's shared core) stays
// `pub(crate)`, not re-exported: its own `target_manifest` parameter is a `ReplayManifest`, which
// stays `pub(crate)` too, so only an in-crate caller (`execute_merge`, once it has one) could name
// it anyway.
//
// 0.56.0 step W3c-4b: `abandon_unpublished_materialization` joins this same group -- `run_seal`'s
// own batch loop (`prikk-cli`) is the one caller that needs to consume a `PendingCurrentBranch
// Materialization` without ever publishing anything, when every claim in a batch refuses or is
// already sealed.
pub use worktree_materialize::{
    CurrentBranchMaterializeReport, PendingCurrentBranchMaterialization,
    abandon_unpublished_materialization, mark_current_branch_switch_pending,
    materialize_after_publish, require_nothing_in_the_way_for_held_block,
    require_nothing_in_the_way_for_published_ref, require_worktree_clean_and_capture,
};

//! Merge, grouped (0.55.0 G2 Part B). Each module below was
//! its own top-level test binary before this round; the file is unchanged, only its location
//! and this grouping file's `mod` line are new. See the module's own file under
//! `tests/merge/` for its own doc comment.

#[path = "merge/dc74_merge_execution.rs"]
mod dc74_merge_execution;
#[path = "merge/dc75_merge_block_lineage.rs"]
mod dc75_merge_block_lineage;
#[path = "merge/dc75_merge_fold_execution.rs"]
mod dc75_merge_fold_execution;
#[path = "merge/dc75_merge_two_edits.rs"]
mod dc75_merge_two_edits;
#[path = "merge/dc85_merge_from_received_ref.rs"]
mod dc85_merge_from_received_ref;
#[path = "merge/j4a_merge_plan_json.rs"]
mod j4a_merge_plan_json;
#[path = "merge/merge_evidence.rs"]
mod merge_evidence;
#[path = "merge_evidence_support/mod.rs"]
mod merge_evidence_support;
#[path = "merge/merge_plan.rs"]
mod merge_plan;
#[path = "merge/merge_refusal_classes.rs"]
mod merge_refusal_classes;
#[path = "merge/merge_with_renames.rs"]
mod merge_with_renames;
#[path = "merge/rfc126_aud08_merge_update_seq_overflow.rs"]
mod rfc126_aud08_merge_update_seq_overflow;
#[path = "merge/rfc144_increment1_rename_replay.rs"]
mod rfc144_increment1_rename_replay;
#[path = "merge/rfc156_collaboration_merges.rs"]
mod rfc156_collaboration_merges;
#[path = "merge/s2_a_merge_finds_its_own_base.rs"]
mod s2_a_merge_finds_its_own_base;
#[path = "merge/s3_shared_patches.rs"]
mod s3_shared_patches;
#[path = "merge/s4c_right_operation_count_zero_is_nothing_to_adopt.rs"]
mod s4c_right_operation_count_zero_is_nothing_to_adopt;
#[path = "merge/series1b_a_conflict_refusal_names_the_next_step.rs"]
mod series1b_a_conflict_refusal_names_the_next_step;
#[path = "support/mod.rs"]
mod support;
#[path = "merge/v067d_a_second_merge_counts_each_patch_once.rs"]
mod v067d_a_second_merge_counts_each_patch_once;

//! Commit and seal, grouped (0.55.0 G2 Part B). Each module below was
//! its own top-level test binary before this round; the file is unchanged, only its location
//! and this grouping file's `mod` line are new. See the module's own file under
//! `tests/commit_and_seal/` for its own doc comment.

#[path = "commit_and_seal/commit_witness_read_only_commands.rs"]
mod commit_witness_read_only_commands;
#[path = "commit_and_seal/dc56_commit_index.rs"]
mod dc56_commit_index;
#[path = "commit_and_seal/dc59_commit_benchmark.rs"]
mod dc59_commit_benchmark;
#[path = "commit_and_seal/dc65_text_edit_baseline.rs"]
mod dc65_text_edit_baseline;
#[path = "commit_and_seal/dc66_multi_commit_queuing.rs"]
mod dc66_multi_commit_queuing;
#[path = "commit_and_seal/dc67_ordinary_use_conformance.rs"]
mod dc67_ordinary_use_conformance;
#[path = "commit_and_seal/dc92_lineage_replay_benchmark.rs"]
mod dc92_lineage_replay_benchmark;
#[cfg(unix)]
#[path = "commit_and_seal/f2_publication_in_flight.rs"]
mod f2_publication_in_flight;
#[path = "commit_and_seal/genesis_end_to_end.rs"]
mod genesis_end_to_end;
#[path = "commit_and_seal/helper_uniqueness.rs"]
mod helper_uniqueness;
#[path = "commit_and_seal/p1_sync_count_per_operation.rs"]
mod p1_sync_count_per_operation;
#[path = "commit_and_seal/p5b3b_a_live_holder_is_waited_for.rs"]
mod p5b3b_a_live_holder_is_waited_for;
#[path = "commit_and_seal/series1b_fix_a_message_prints_visibly.rs"]
mod series1b_fix_a_message_prints_visibly;
#[path = "commit_and_seal/series1b_status_lists_the_queued_commits.rs"]
mod series1b_status_lists_the_queued_commits;
#[cfg(unix)]
#[path = "commit_and_seal/t_tag_create_names_the_tip_it_read_before_its_writes.rs"]
mod t_tag_create_names_the_tip_it_read_before_its_writes;
// Linux and macOS only: a Windows write retains no directory handle (`WindowsAuthority` walks paths and has no directory sync), so there
// is no held directory to outlive its path; the rename in that test would succeed and the seal would publish. The platform difference is
// what produces the refusal, so the gate is derived here, not typed per test.
#[cfg(unix)]
#[path = "commit_and_seal/p2b_held_directory_moved_before_publish.rs"]
mod p2b_held_directory_moved_before_publish;
#[path = "commit_and_seal/p2b_stale_commit_way_out_every_shape.rs"]
mod p2b_stale_commit_way_out_every_shape;
#[path = "commit_and_seal/p3b_worktree_record_naming_a_missing_block.rs"]
mod p3b_worktree_record_naming_a_missing_block;
#[path = "commit_and_seal/part6_a_file_too_large_to_be_shared.rs"]
mod part6_a_file_too_large_to_be_shared;
#[path = "commit_and_seal/rfc111_seal_drift_guard.rs"]
mod rfc111_seal_drift_guard;
#[path = "commit_and_seal/rfc121_aud10_signer_ordering.rs"]
mod rfc121_aud10_signer_ordering;
#[path = "commit_and_seal/rfc126_aud08_seal_update_seq_overflow.rs"]
mod rfc126_aud08_seal_update_seq_overflow;
#[path = "commit_and_seal/s4c_a_nested_repository_is_named_as_skipped.rs"]
mod s4c_a_nested_repository_is_named_as_skipped;
#[path = "commit_and_seal/s4cfix_an_ignore_rule_silences_a_nested_repository.rs"]
mod s4cfix_an_ignore_rule_silences_a_nested_repository;
#[path = "commit_and_seal/seal_recovery.rs"]
mod seal_recovery;
#[path = "commit_and_seal/seal_trust_gate.rs"]
mod seal_trust_gate;
#[path = "commit_and_seal/step0_59_g2a_every_state_names_its_way_out.rs"]
mod step0_59_g2a_every_state_names_its_way_out;
#[path = "commit_and_seal/step0_59_w2_switch_never_changes_a_queued_path.rs"]
mod step0_59_w2_switch_never_changes_a_queued_path;
#[path = "commit_and_seal/step0_59_w3_every_producer_holds_the_queue.rs"]
mod step0_59_w3_every_producer_holds_the_queue;
#[path = "commit_and_seal/step0b_interrupted_seal_readings.rs"]
mod step0b_interrupted_seal_readings;
#[path = "commit_and_seal/step3_s5b_uncommit.rs"]
mod step3_s5b_uncommit;
#[path = "commit_and_seal/step3_s5d_unreached_content_count.rs"]
mod step3_s5d_unreached_content_count;
#[path = "commit_and_seal/step3e_t2_non_ascii_authoring.rs"]
mod step3e_t2_non_ascii_authoring;
#[path = "commit_and_seal/step3w2_worktree_baseline.rs"]
mod step3w2_worktree_baseline;
#[path = "commit_and_seal/step3w2b_stale_authoring.rs"]
mod step3w2b_stale_authoring;
#[path = "commit_and_seal/step3w2c_cross_ref_and_fold_resync.rs"]
mod step3w2c_cross_ref_and_fold_resync;
#[path = "commit_and_seal/step3w2d_symmetric_record_silence.rs"]
mod step3w2d_symmetric_record_silence;
#[path = "commit_and_seal/step3w2f_record_outlives_pointer.rs"]
mod step3w2f_record_outlives_pointer;
#[path = "commit_and_seal/step3w3_0_refusal_names_a_way_out_that_works.rs"]
mod step3w3_0_refusal_names_a_way_out_that_works;
#[path = "commit_and_seal/step3w3_r4_queue_ownership.rs"]
mod step3w3_r4_queue_ownership;
#[path = "commit_and_seal/step3w3b_merge_into_current_branch.rs"]
mod step3w3b_merge_into_current_branch;
#[path = "commit_and_seal/step3w3b_rollback_draft_output_sentence.rs"]
mod step3w3b_rollback_draft_output_sentence;
#[path = "commit_and_seal/step3w3c1_merge_refusal_writes_nothing.rs"]
mod step3w3c1_merge_refusal_writes_nothing;
#[path = "commit_and_seal/step3w3c2_branch_create_from_current_branch.rs"]
mod step3w3c2_branch_create_from_current_branch;
#[path = "commit_and_seal/step3w3c3_in_the_way_before_publish.rs"]
mod step3w3c3_in_the_way_before_publish;
#[path = "commit_and_seal/step3w3c3b_merge_in_the_way_before_publish.rs"]
mod step3w3c3b_merge_in_the_way_before_publish;
#[path = "commit_and_seal/step3w3c4_sync_seal_current_branch.rs"]
mod step3w3c4_sync_seal_current_branch;
#[path = "commit_and_seal/step3w3c5_archive_import_adopt_current_branch.rs"]
mod step3w3c5_archive_import_adopt_current_branch;
#[path = "support/mod.rs"]
mod support;
#[path = "commit_and_seal/u2_unicode_authoring.rs"]
mod u2_unicode_authoring;
#[path = "commit_and_seal/u3_collisions.rs"]
mod u3_collisions;
#[path = "commit_and_seal/v063s1l_a_lock_refusal_names_its_way.rs"]
mod v063s1l_a_lock_refusal_names_its_way;
#[path = "commit_and_seal/v064_c1_a_rewrite_that_keeps_size_and_mtime.rs"]
mod v064_c1_a_rewrite_that_keeps_size_and_mtime;
#[path = "commit_and_seal/v064s2b_one_lock_for_every_worktree_writer.rs"]
mod v064s2b_one_lock_for_every_worktree_writer;
#[path = "commit_and_seal/v064s2c_no_checkout_leaves_what_commit_would_record.rs"]
mod v064s2c_no_checkout_leaves_what_commit_would_record;
#[path = "commit_and_seal/v064s2d_every_writer_reads_the_branch_under_its_lock.rs"]
mod v064s2d_every_writer_reads_the_branch_under_its_lock;
#[path = "commit_and_seal/v064s2d_init_takes_the_lock_for_the_record.rs"]
mod v064s2d_init_takes_the_lock_for_the_record;
#[path = "commit_and_seal/v064s2d_the_switchs_last_routes.rs"]
mod v064s2d_the_switchs_last_routes;
#[path = "commit_and_seal/v064s2e_init_over_history_writes_no_record.rs"]
mod v064s2e_init_over_history_writes_no_record;
#[path = "commit_and_seal/v064s2f_a_missing_record_reads_the_current_branch.rs"]
mod v064s2f_a_missing_record_reads_the_current_branch;
#[path = "commit_and_seal/v064s2f_seal_reads_the_current_branch_under_the_lock.rs"]
mod v064s2f_seal_reads_the_current_branch_under_the_lock;
#[path = "commit_and_seal/v064s2f_the_words_over_an_unborn_record.rs"]
mod v064s2f_the_words_over_an_unborn_record;
#[path = "commit_and_seal/v064s2g_an_unborn_record_reads_as_missing_when_leaving.rs"]
mod v064s2g_an_unborn_record_reads_as_missing_when_leaving;
#[path = "commit_and_seal/v064s2h_a_mode_change_is_a_change.rs"]
mod v064s2h_a_mode_change_is_a_change;
#[path = "commit_and_seal/v064s2i_a_writer_never_widens_a_mode.rs"]
mod v064s2i_a_writer_never_widens_a_mode;

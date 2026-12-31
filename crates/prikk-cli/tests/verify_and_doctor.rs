//! Verify and doctor, grouped (0.55.0 G2 Part B). Each module below was
//! its own top-level test binary before this round; the file is unchanged, only its location
//! and this grouping file's `mod` line are new. See the module's own file under
//! `tests/verify_and_doctor/` for its own doc comment.

#[path = "verify_and_doctor/complete_damaged_record_is_not_interrupted_append.rs"]
mod complete_damaged_record_is_not_interrupted_append;
#[path = "verify_and_doctor/damaged_container_header.rs"]
mod damaged_container_header;
#[path = "verify_and_doctor/doctor_lists_have_one_home.rs"]
mod doctor_lists_have_one_home;
#[path = "verify_and_doctor/interrupted_append.rs"]
mod interrupted_append;
#[path = "verify_and_doctor/k1fix_a_damaged_small_container_names_a_way_out_that_works.rs"]
mod k1fix_a_damaged_small_container_names_a_way_out_that_works;
#[path = "verify_and_doctor/p6_a_lost_or_cut_chain_is_never_silent.rs"]
mod p6_a_lost_or_cut_chain_is_never_silent;
#[path = "verify_and_doctor/part17_the_pointer_index_is_judged_by_the_ref_log.rs"]
mod part17_the_pointer_index_is_judged_by_the_ref_log;
#[path = "verify_and_doctor/part7_the_end_of_the_ref_log_is_one_end.rs"]
mod part7_the_end_of_the_ref_log_is_one_end;
#[path = "verify_and_doctor/rfc102_doctor_repair_index.rs"]
mod rfc102_doctor_repair_index;
#[path = "verify_and_doctor/rfc102_object_store_lock_instrument.rs"]
mod rfc102_object_store_lock_instrument;
#[path = "verify_and_doctor/rfc102_part_e_lost_generation_log.rs"]
mod rfc102_part_e_lost_generation_log;
#[path = "verify_and_doctor/rfc102_stage6_compact.rs"]
mod rfc102_stage6_compact;
#[path = "verify_and_doctor/rfc102_stage6_unlock.rs"]
mod rfc102_stage6_unlock;
#[path = "verify_and_doctor/rfc108_increment3d_repair_cli.rs"]
mod rfc108_increment3d_repair_cli;
#[path = "verify_and_doctor/rfc118_stage5_verify_json.rs"]
mod rfc118_stage5_verify_json;
#[path = "verify_and_doctor/rfc156_stage0_superseding_record_compatibility.rs"]
mod rfc156_stage0_superseding_record_compatibility;
#[path = "verify_and_doctor/rfc156_verify_checks_every_signature.rs"]
mod rfc156_verify_checks_every_signature;
#[path = "verify_and_doctor/rfc158_incoming_bound.rs"]
mod rfc158_incoming_bound;
#[path = "verify_and_doctor/rfc162_recovery_matrix.rs"]
mod rfc162_recovery_matrix;
#[path = "verify_and_doctor/rfc163_generation_log.rs"]
mod rfc163_generation_log;
#[path = "verify_and_doctor/rfc163_n6_trailing_partial_suppressed.rs"]
mod rfc163_n6_trailing_partial_suppressed;
#[path = "verify_and_doctor/rfc163_write_never_buries_a_crash_state.rs"]
mod rfc163_write_never_buries_a_crash_state;
#[path = "verify_and_doctor/rfc164_a6_item4_repair_tails_plan_only.rs"]
mod rfc164_a6_item4_repair_tails_plan_only;
#[path = "verify_and_doctor/rfc164_addendum1_matrix.rs"]
mod rfc164_addendum1_matrix;
#[path = "verify_and_doctor/rfc164_addendum3_all_files_reader.rs"]
mod rfc164_addendum3_all_files_reader;
#[path = "verify_and_doctor/rfc164_rule_d_refuse_before_first_write.rs"]
mod rfc164_rule_d_refuse_before_first_write;
#[path = "verify_and_doctor/rfc165_addendum1_wedge_and_entry_points.rs"]
mod rfc165_addendum1_wedge_and_entry_points;
#[path = "verify_and_doctor/s1a_a_changed_working_tree_is_not_damage.rs"]
mod s1a_a_changed_working_tree_is_not_damage;
#[path = "verify_and_doctor/s1b_unlock_clears_the_locks_of_one_stopped_holder.rs"]
mod s1b_unlock_clears_the_locks_of_one_stopped_holder;
#[path = "verify_and_doctor/s1p4_stale_temps.rs"]
mod s1p4_stale_temps;
#[path = "verify_and_doctor/s2p5_trust_chain_crash_rows.rs"]
mod s2p5_trust_chain_crash_rows;
#[path = "verify_and_doctor/s3p5_retire_and_rotate_crash_rows.rs"]
mod s3p5_retire_and_rotate_crash_rows;
#[path = "verify_and_doctor/s4p4_statement_apply_crash_rows.rs"]
mod s4p4_statement_apply_crash_rows;
#[path = "verify_and_doctor/s5p2_trust_import_crash_rows.rs"]
mod s5p2_trust_import_crash_rows;
#[path = "verify_and_doctor/series3e_worktree_temporaries.rs"]
mod series3e_worktree_temporaries;
#[path = "support/mod.rs"]
mod support;
// The file itself keeps its own name; the `mod` identifier is adjusted to snake_case
// (`rustc`'s `nonstandard_style` lint, `-D warnings` under the `clippy*` gates).
#[path = "verify_and_doctor/f1_a_delete_names_its_old_content.rs"]
mod f1_a_delete_names_its_old_content;
#[path = "verify_and_doctor/j2b_received_unadopted.rs"]
mod j2b_received_unadopted;
#[path = "verify_and_doctor/j3b_doctor_json.rs"]
mod j3b_doctor_json;
#[path = "verify_and_doctor/j3c_unlock_json.rs"]
mod j3c_unlock_json;
#[path = "verify_and_doctor/k3_a_later_write_after_a_cut_refuses_the_restore.rs"]
mod k3_a_later_write_after_a_cut_refuses_the_restore;
#[path = "verify_and_doctor/p0_a_patch_that_does_not_apply.rs"]
mod p0_a_patch_that_does_not_apply;
#[path = "verify_and_doctor/p3c_plain_doctor_writes_nothing.rs"]
mod p3c_plain_doctor_writes_nothing;
#[path = "verify_and_doctor/p4_checkpoint_blobs_are_reached.rs"]
mod p4_checkpoint_blobs_are_reached;
#[path = "verify_and_doctor/part15_status_says_when_the_next_commit_refuses.rs"]
mod part15_status_says_when_the_next_commit_refuses;
#[path = "verify_and_doctor/part9_a_way_out_that_needs_the_lock_waits_for_the_stopped_import.rs"]
mod part9_a_way_out_that_needs_the_lock_waits_for_the_stopped_import;
#[path = "verify_and_doctor/part9_the_sentences_name_what_works.rs"]
mod part9_the_sentences_name_what_works;
#[path = "verify_and_doctor/rfc165_step1_partA_ref_complete_directly.rs"]
mod rfc165_step1_part_a_ref_complete_directly;
#[path = "verify_and_doctor/rfc165_step1_partC_keep_slot.rs"]
mod rfc165_step1_part_c_keep_slot;
#[path = "verify_and_doctor/rfc166_a6_item3_no_witness_classification_named.rs"]
mod rfc166_a6_item3_no_witness_classification_named;
#[path = "verify_and_doctor/rfc166_round2_refusals_speak_first.rs"]
mod rfc166_round2_refusals_speak_first;
#[path = "verify_and_doctor/rfc168_recovery_log.rs"]
mod rfc168_recovery_log;
#[path = "verify_and_doctor/s3_w2_a_cache_write_names_its_file.rs"]
mod s3_w2_a_cache_write_names_its_file;
#[path = "verify_and_doctor/s3b_b_a_directory_in_a_files_place_names_its_path.rs"]
mod s3b_b_a_directory_in_a_files_place_names_its_path;
#[path = "verify_and_doctor/s4bfix2_a_signature_that_does_not_verify_has_its_own_way_out.rs"]
mod s4bfix2_a_signature_that_does_not_verify_has_its_own_way_out;
#[path = "verify_and_doctor/s4cfix_a_dropped_signature_by_a_retired_key_says_retired.rs"]
mod s4cfix_a_dropped_signature_by_a_retired_key_says_retired;
#[path = "verify_and_doctor/s5d_unreached_content_after_received_remove.rs"]
mod s5d_unreached_content_after_received_remove;
#[path = "verify_and_doctor/series1b_a_record_nobody_signed_has_its_own_way_out.rs"]
mod series1b_a_record_nobody_signed_has_its_own_way_out;
#[path = "verify_and_doctor/series3a_a_record_nobody_was_promised.rs"]
mod series3a_a_record_nobody_was_promised;
#[path = "verify_and_doctor/series3f_a_lost_object_index_is_not_a_lost_history.rs"]
mod series3f_a_lost_object_index_is_not_a_lost_history;
#[path = "verify_and_doctor/step0c_block_seals_whole.rs"]
mod step0c_block_seals_whole;
#[path = "verify_and_doctor/step1e_every_finding_names_a_true_way_out.rs"]
mod step1e_every_finding_names_a_true_way_out;
#[path = "verify_and_doctor/step3_s3_verify_json_item_level.rs"]
mod step3_s3_verify_json_item_level;
#[path = "verify_and_doctor/torn_tail_is_one_frame.rs"]
mod torn_tail_is_one_frame;
#[path = "verify_and_doctor/u3_non_ascii_in_old_format.rs"]
mod u3_non_ascii_in_old_format;
#[path = "verify_and_doctor/u3b_sealed_path_collision.rs"]
mod u3b_sealed_path_collision;
#[path = "verify_and_doctor/u4_unreached_outside_version_rule.rs"]
mod u4_unreached_outside_version_rule;
#[path = "verify_and_doctor/u4b_archive_unreached_outside_version_rule.rs"]
mod u4b_archive_unreached_outside_version_rule;
#[path = "verify_and_doctor/v063lm_h1_a_lost_marker_keeps_format_10.rs"]
mod v063lm_h1_a_lost_marker_keeps_format_10;
#[path = "verify_and_doctor/v063lm_h2_a_format_9_repository_holding_an_anchor_is_named.rs"]
mod v063lm_h2_a_format_9_repository_holding_an_anchor_is_named;
#[path = "verify_and_doctor/v063p_f2_ref_is_offered_only_where_it_is_taken.rs"]
mod v063p_f2_ref_is_offered_only_where_it_is_taken;
#[path = "verify_and_doctor/v063p_f3_the_trust_list_answers_on_any_current_branch.rs"]
mod v063p_f3_the_trust_list_answers_on_any_current_branch;
#[path = "verify_and_doctor/v063s1j_trust_import_journal.rs"]
mod v063s1j_trust_import_journal;
#[path = "verify_and_doctor/v063s2a5_the_trust_anchor.rs"]
mod v063s2a5_the_trust_anchor;
#[path = "verify_and_doctor/v063s2b1_the_upgrade_holds_the_anchor.rs"]
mod v063s2b1_the_upgrade_holds_the_anchor;
#[path = "verify_and_doctor/v063s2b2_a_repaired_anchor_restores.rs"]
mod v063s2b2_a_repaired_anchor_restores;
#[path = "verify_and_doctor/v063s2c_the_anchor_checks_hold_the_tip.rs"]
mod v063s2c_the_anchor_checks_hold_the_tip;
#[path = "verify_and_doctor/v063s3b_every_named_way_out_works.rs"]
mod v063s3b_every_named_way_out_works;
#[path = "verify_and_doctor/v063s3c_an_interrupted_publication_has_a_way_out.rs"]
mod v063s3c_an_interrupted_publication_has_a_way_out;
#[path = "verify_and_doctor/v063s3d2_a_killed_init_leaves_a_working_repository.rs"]
mod v063s3d2_a_killed_init_leaves_a_working_repository;
#[path = "verify_and_doctor/v063s3d3_the_content_creators.rs"]
mod v063s3d3_the_content_creators;
#[path = "verify_and_doctor/v063s3d_h1_a_killed_switch_is_finished_by_running_it_again.rs"]
mod v063s3d_h1_a_killed_switch_is_finished_by_running_it_again;
#[path = "verify_and_doctor/v063s3d_h2_a_torn_pointer_under_a_self_switchs_marker.rs"]
mod v063s3d_h2_a_torn_pointer_under_a_self_switchs_marker;
#[path = "verify_and_doctor/v063s3e_j1_a_worktree_temporary_is_never_recorded.rs"]
mod v063s3e_j1_a_worktree_temporary_is_never_recorded;
#[path = "verify_and_doctor/v063s3f_only_the_finishing_run_clears_the_marker.rs"]
mod v063s3f_only_the_finishing_run_clears_the_marker;
#[path = "verify_and_doctor/v064_a1_a_marker_the_trust_files_contradict.rs"]
mod v064_a1_a_marker_the_trust_files_contradict;
#[path = "verify_and_doctor/v064_a2_format_9_holds_the_anchor_it_has.rs"]
mod v064_a2_format_9_holds_the_anchor_it_has;
#[path = "verify_and_doctor/v064_b_the_restore_note_says_what_it_wrote.rs"]
mod v064_b_the_restore_note_says_what_it_wrote;
#[path = "verify_and_doctor/v064_c2_verify_and_doctor_judge_the_cache_alike.rs"]
mod v064_c2_verify_and_doctor_judge_the_cache_alike;
#[path = "verify_and_doctor/v064_d_the_way_out_names_the_repair_first.rs"]
mod v064_d_the_way_out_names_the_repair_first;
#[path = "verify_and_doctor/v067a_damage_is_what_two_reads_agree_on.rs"]
mod v067a_damage_is_what_two_reads_agree_on;
#[path = "verify_and_doctor/v067f_a_departure_plan_derives_once.rs"]
mod v067f_a_departure_plan_derives_once;

//! Archive and bundle, grouped (0.55.0 G2 Part B). Each module below was
//! its own top-level test binary before this round; the file is unchanged, only its location
//! and this grouping file's `mod` line are new. See the module's own file under
//! `tests/archive_and_bundle/` for its own doc comment.

#[path = "archive_and_bundle/b_prime_one_decision.rs"]
mod b_prime_one_decision;
#[path = "archive_and_bundle/bundle_import_fifo_input.rs"]
mod bundle_import_fifo_input;
#[path = "archive_and_bundle/bundle_import_real_kill.rs"]
mod bundle_import_real_kill;
#[path = "archive_and_bundle/bundle_import_refuses_before_writing.rs"]
mod bundle_import_refuses_before_writing;
#[path = "archive_and_bundle/dc44_bundle_export_durability.rs"]
mod dc44_bundle_export_durability;
#[path = "archive_and_bundle/dc44_bundle_manifest.rs"]
mod dc44_bundle_manifest;
#[path = "archive_and_bundle/dc44_bundle_offline_verify.rs"]
mod dc44_bundle_offline_verify;
#[path = "archive_and_bundle/dc44_sync_output_durability.rs"]
mod dc44_sync_output_durability;
#[path = "archive_and_bundle/dc78_bundle_exchange.rs"]
mod dc78_bundle_exchange;
#[path = "archive_and_bundle/dc78_export_after_deleting_an_edited_file.rs"]
mod dc78_export_after_deleting_an_edited_file;
#[path = "archive_and_bundle/f1_a_delete_names_its_old_content.rs"]
mod f1_a_delete_names_its_old_content;
#[path = "archive_and_bundle/fix2_the_export_does_not_guess.rs"]
mod fix2_the_export_does_not_guess;
#[path = "archive_and_bundle/fix3_an_advance_that_does_not_replay.rs"]
mod fix3_an_advance_that_does_not_replay;
#[path = "archive_and_bundle/fix4_an_advance_brings_only_what_verify_accepts.rs"]
mod fix4_an_advance_brings_only_what_verify_accepts;
#[path = "archive_and_bundle/fix5_one_flipped_bit_never_leaves_verify_failing.rs"]
mod fix5_one_flipped_bit_never_leaves_verify_failing;
#[path = "archive_and_bundle/fix5_words_that_name_a_way_that_works.rs"]
mod fix5_words_that_name_a_way_that_works;
#[path = "archive_and_bundle/j4b_bundle_verify_json.rs"]
mod j4b_bundle_verify_json;
#[path = "archive_and_bundle/part1_an_advance_never_leaves_out_work.rs"]
mod part1_an_advance_never_leaves_out_work;
#[path = "archive_and_bundle/part2_received_adopt.rs"]
mod part2_received_adopt;
#[path = "archive_and_bundle/part4_every_byte_of_a_delivery.rs"]
mod part4_every_byte_of_a_delivery;
#[path = "archive_and_bundle/part5_an_archive_judges_what_it_carries.rs"]
mod part5_an_archive_judges_what_it_carries;
#[path = "archive_and_bundle/r154_part1_with_ref_log.rs"]
mod r154_part1_with_ref_log;
#[path = "archive_and_bundle/r154_part2_advance_by_carried_records.rs"]
mod r154_part2_advance_by_carried_records;
#[path = "archive_and_bundle/r154_part3_fix_the_way_out_that_ends.rs"]
mod r154_part3_fix_the_way_out_that_ends;
#[path = "archive_and_bundle/r154_part3_own_key_and_the_ways_out.rs"]
mod r154_part3_own_key_and_the_ways_out;
#[path = "archive_and_bundle/r154_part4_remaining_controls.rs"]
mod r154_part4_remaining_controls;
#[path = "archive_and_bundle/r2_adopting_import_records.rs"]
mod r2_adopting_import_records;
#[path = "archive_and_bundle/r3_the_receivers_own_damage_is_not_the_deliverys.rs"]
mod r3_the_receivers_own_damage_is_not_the_deliverys;
#[path = "archive_and_bundle/rfc144_bundle_preview.rs"]
mod rfc144_bundle_preview;
#[path = "archive_and_bundle/rfc155_archive_export_memory.rs"]
mod rfc155_archive_export_memory;
#[path = "archive_and_bundle/rfc155_part_ib_carry_forward_smoke.rs"]
mod rfc155_part_ib_carry_forward_smoke;
#[path = "archive_and_bundle/rfc155_part_ie_overrun_cli.rs"]
mod rfc155_part_ie_overrun_cli;
#[path = "archive_and_bundle/rfc155_part_ie_trust_note.rs"]
mod rfc155_part_ie_trust_note;
#[path = "archive_and_bundle/rfc155_part_if_trust_note.rs"]
mod rfc155_part_if_trust_note;
#[path = "archive_and_bundle/s1b_a_lost_content_is_named.rs"]
mod s1b_a_lost_content_is_named;
#[path = "archive_and_bundle/s1b_archive_import_writes_only_what_it_checked.rs"]
mod s1b_archive_import_writes_only_what_it_checked;
#[path = "archive_and_bundle/s1b_bundle_adopt.rs"]
mod s1b_bundle_adopt;
#[path = "archive_and_bundle/s2_a_cut_import_takes_its_files_with_it.rs"]
mod s2_a_cut_import_takes_its_files_with_it;
// 0.72.0 round 1, F2: only where the object index is kept (Linux and macOS: `object_store/index_snapshot.rs`, *Platform*). On Windows the identity of a file is not
// available to `std`, each `open` decodes the whole index, and the reads of an adopting import still grow with the square of the delivery (a ROADMAP row).
#[path = "archive_and_bundle/l1_log_lists_the_history.rs"]
mod l1_log_lists_the_history;
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[path = "archive_and_bundle/s2_adopting_a_long_history_reads_in_proportion.rs"]
mod s2_adopting_a_long_history_reads_in_proportion;
#[path = "archive_and_bundle/s3b_received_signature_time.rs"]
mod s3b_received_signature_time;
#[path = "archive_and_bundle/s3f1_merge_advice.rs"]
mod s3f1_merge_advice;
#[path = "archive_and_bundle/s3f1_ref_log_signatures.rs"]
mod s3f1_ref_log_signatures;
#[path = "archive_and_bundle/s4b_a_lost_import_journal_creation.rs"]
mod s4b_a_lost_import_journal_creation;
#[path = "archive_and_bundle/s4b_a_restore_adopts_on_the_first_run.rs"]
mod s4b_a_restore_adopts_on_the_first_run;
#[path = "archive_and_bundle/s4b_fix_a_delivered_point_is_walked_with_the_delivery.rs"]
mod s4b_fix_a_delivered_point_is_walked_with_the_delivery;
#[path = "archive_and_bundle/s4c_a_tag_already_here_lands_nothing.rs"]
mod s4c_a_tag_already_here_lands_nothing;
#[path = "archive_and_bundle/s4cfix_a_branch_already_here_lands_nothing.rs"]
mod s4cfix_a_branch_already_here_lands_nothing;
#[path = "archive_and_bundle/s4d_the_import_journal_is_never_a_new_name.rs"]
mod s4d_the_import_journal_is_never_a_new_name;
#[path = "archive_and_bundle/s4dfix_an_unreadable_import_journal_has_a_way_out.rs"]
mod s4dfix_an_unreadable_import_journal_has_a_way_out;
#[path = "archive_and_bundle/s5b_d2_archive_import_adopts_tags.rs"]
mod s5b_d2_archive_import_adopts_tags;
#[path = "archive_and_bundle/series1b_a_point_the_repository_does_not_hold_is_not_known_here.rs"]
mod series1b_a_point_the_repository_does_not_hold_is_not_known_here;
#[path = "archive_and_bundle/series1b_fix_a_branch_never_given_is_named_and_two_ways_on.rs"]
mod series1b_fix_a_branch_never_given_is_named_and_two_ways_on;
#[path = "archive_and_bundle/series2_export_leaves_out_what_nothing_reaches.rs"]
mod series2_export_leaves_out_what_nothing_reaches;
#[path = "archive_and_bundle/series3b_the_crash_states_of_a_chunk.rs"]
mod series3b_the_crash_states_of_a_chunk;
#[path = "archive_and_bundle/series3c_no_import_succeeds_and_leaves_verify_failing.rs"]
mod series3c_no_import_succeeds_and_leaves_verify_failing;
#[path = "archive_and_bundle/series3d_one_id_for_one_refusal.rs"]
mod series3d_one_id_for_one_refusal;
#[path = "archive_and_bundle/series4_two_machines_meet_again.rs"]
mod series4_two_machines_meet_again;
#[path = "archive_and_bundle/step0_c1_closure_shapes.rs"]
mod step0_c1_closure_shapes;
#[path = "archive_and_bundle/step3b_bundle_import_json.rs"]
mod step3b_bundle_import_json;
#[path = "archive_and_bundle/step3c2_archive_import_json.rs"]
mod step3c2_archive_import_json;
#[path = "archive_and_bundle/step3f2_outside_version_rule_import.rs"]
mod step3f2_outside_version_rule_import;
#[path = "archive_and_bundle/step3f_forged_publication_signature.rs"]
mod step3f_forged_publication_signature;
#[path = "archive_and_bundle/step3i_archive_verify_carried_key_status.rs"]
mod step3i_archive_verify_carried_key_status;
#[path = "support/mod.rs"]
mod support;

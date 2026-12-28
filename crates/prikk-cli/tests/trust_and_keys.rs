//! Trust and keys, grouped (0.55.0 G2 Part B). Each module below was
//! its own top-level test binary before this round; the file is unchanged, only its location
//! and this grouping file's `mod` line are new. See the module's own file under
//! `tests/trust_and_keys/` for its own doc comment.

#[path = "trust_and_keys/dc78_seal_provenance.rs"]
mod dc78_seal_provenance;
#[path = "trust_and_keys/dc78_trust_adoption.rs"]
mod dc78_trust_adoption;
#[path = "trust_and_keys/distinct_default_key_ids.rs"]
mod distinct_default_key_ids;
#[path = "trust_and_keys/h2c_seed_out_needs_its_directory.rs"]
mod h2c_seed_out_needs_its_directory;
#[path = "trust_and_keys/k6_a_key_file_is_never_torn.rs"]
mod k6_a_key_file_is_never_torn;
#[path = "trust_and_keys/p0_forged_signed_record_import.rs"]
mod p0_forged_signed_record_import;
#[path = "trust_and_keys/p0_one_rule_for_verbs_and_statements.rs"]
mod p0_one_rule_for_verbs_and_statements;
#[path = "trust_and_keys/p6_a_working_repository_is_never_imported_into.rs"]
mod p6_a_working_repository_is_never_imported_into;
#[path = "trust_and_keys/rfc132_trust_precondition_sites.rs"]
mod rfc132_trust_precondition_sites;
#[path = "trust_and_keys/rfc135_key_and_setup.rs"]
mod rfc135_key_and_setup;
#[path = "trust_and_keys/rfc138_trust_read_surface.rs"]
mod rfc138_trust_read_surface;
#[path = "trust_and_keys/rfc148_key_directory.rs"]
mod rfc148_key_directory;
#[path = "trust_and_keys/rfc150_key_status.rs"]
mod rfc150_key_status;
#[path = "trust_and_keys/s066b_nothing_is_queued_over_a_damaged_chain.rs"]
mod s066b_nothing_is_queued_over_a_damaged_chain;
#[path = "trust_and_keys/s1b_remove_says_what_it_did.rs"]
mod s1b_remove_says_what_it_did;
#[path = "trust_and_keys/s1b_setup_names_what_works.rs"]
mod s1b_setup_names_what_works;
#[path = "trust_and_keys/s1c_a_the_record_and_format_11.rs"]
mod s1c_a_the_record_and_format_11;
#[path = "trust_and_keys/s1c_c_the_words_and_the_plan.rs"]
mod s1c_c_the_words_and_the_plan;
#[path = "trust_and_keys/s1d_a_move_is_not_blocked_by_the_finding_it_answers.rs"]
mod s1d_a_move_is_not_blocked_by_the_finding_it_answers;
#[path = "trust_and_keys/s1d_one_public_key_one_key_id.rs"]
mod s1d_one_public_key_one_key_id;
#[path = "trust_and_keys/s1e_a_key_already_under_two_ids_is_named.rs"]
mod s1e_a_key_already_under_two_ids_is_named;
#[path = "trust_and_keys/s1f_the_new_key_route_works_on_every_platform.rs"]
mod s1f_the_new_key_route_works_on_every_platform;
#[path = "trust_and_keys/s1g_a_retired_key_is_not_adopted_again.rs"]
mod s1g_a_retired_key_is_not_adopted_again;
#[path = "trust_and_keys/s1p2_misleading_bindings.rs"]
mod s1p2_misleading_bindings;
#[path = "trust_and_keys/s2p4_the_chain_read_surface.rs"]
mod s2p4_the_chain_read_surface;
#[path = "trust_and_keys/s3_a_retired_author_key.rs"]
mod s3_a_retired_author_key;
#[path = "trust_and_keys/s3_w1_trust_export_reads_once.rs"]
mod s3_w1_trust_export_reads_once;
#[path = "trust_and_keys/s3b_c_export_between_a_writers_appends.rs"]
mod s3b_c_export_between_a_writers_appends;
#[path = "trust_and_keys/s3p1_retire_and_rotate.rs"]
mod s3p1_retire_and_rotate;
#[path = "trust_and_keys/s3p2_what_verify_decides.rs"]
mod s3p2_what_verify_decides;
#[path = "trust_and_keys/s3p3_plan_only.rs"]
mod s3p3_plan_only;
#[path = "trust_and_keys/s3p4_the_way_out_after_an_earlier_point.rs"]
mod s3p4_the_way_out_after_an_earlier_point;
#[path = "trust_and_keys/s4p1_trust_statement.rs"]
mod s4p1_trust_statement;
#[path = "trust_and_keys/s4p2_trust_apply.rs"]
mod s4p2_trust_apply;
#[path = "trust_and_keys/s4p3_what_a_person_reads.rs"]
mod s4p3_what_a_person_reads;
#[path = "trust_and_keys/s4p5_the_forge.rs"]
mod s4p5_the_forge;
#[path = "trust_and_keys/s5_d3_a_lost_marker_over_a_move_is_restored_as_11.rs"]
mod s5_d3_a_lost_marker_over_a_move_is_restored_as_11;
#[path = "trust_and_keys/s5_d4_sentences_that_were_wrong.rs"]
mod s5_d4_sentences_that_were_wrong;
#[path = "trust_and_keys/s5_fix3_the_ways_out_that_work.rs"]
mod s5_fix3_the_ways_out_that_work;
#[path = "trust_and_keys/s5b_f1_to_11_over_a_lost_marker_ends_at_11.rs"]
mod s5b_f1_to_11_over_a_lost_marker_ends_at_11;
#[path = "trust_and_keys/s5p0_trust_export.rs"]
mod s5p0_trust_export;
#[path = "trust_and_keys/s5p1_trust_import.rs"]
mod s5p1_trust_import;
#[path = "trust_and_keys/s5p3_the_forges_stage.rs"]
mod s5p3_the_forges_stage;
#[path = "trust_and_keys/s5p4_nothing_else_adopts.rs"]
mod s5p4_nothing_else_adopts;
#[path = "trust_and_keys/step_t_trust_add_known_key_id.rs"]
mod step_t_trust_add_known_key_id;
#[path = "support/mod.rs"]
mod support;
#[path = "trust_and_keys/v067a_remove_reads_the_log_once.rs"]
mod v067a_remove_reads_the_log_once;
#[path = "trust_and_keys/v067b_the_way_out_that_works_here_comes_first.rs"]
mod v067b_the_way_out_that_works_here_comes_first;

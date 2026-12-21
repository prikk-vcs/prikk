//! Argument and error handling, grouped (0.55.0 G2 Part B). Each module below was
//! its own top-level test binary before this round; the file is unchanged, only its location
//! and this grouping file's `mod` line are new. See the module's own file under
//! `tests/argument_and_error_handling/` for its own doc comment.

#[path = "argument_and_error_handling/j1a_one_json_document.rs"]
mod j1a_one_json_document;
#[path = "argument_and_error_handling/j1b_details_and_the_store.rs"]
mod j1b_details_and_the_store;
#[path = "argument_and_error_handling/j1c_the_exit_rule.rs"]
mod j1c_the_exit_rule;
// The corpus needs a symlink, file modes and the publication pause hook, which are Linux and macOS: the page is checked there.
#[cfg(unix)]
#[path = "argument_and_error_handling/j1d_conformance.rs"]
mod j1d_conformance;
#[cfg(unix)]
#[path = "argument_and_error_handling/j2a_verify_additions.rs"]
mod j2a_verify_additions;
#[allow(dead_code)]
#[path = "merge_evidence_support/mod.rs"]
mod merge_evidence_support;
#[path = "argument_and_error_handling/rfc121_argument_hygiene.rs"]
mod rfc121_argument_hygiene;
#[path = "argument_and_error_handling/rfc121_epipe.rs"]
mod rfc121_epipe;
#[path = "argument_and_error_handling/rfc121_exit_code_contract.rs"]
mod rfc121_exit_code_contract;
#[path = "argument_and_error_handling/rfc123_message_in_log.rs"]
mod rfc123_message_in_log;
#[path = "argument_and_error_handling/rfc124_ignore_mechanism.rs"]
mod rfc124_ignore_mechanism;
#[path = "argument_and_error_handling/rfc132_part1_precondition_ownership.rs"]
mod rfc132_part1_precondition_ownership;
#[path = "argument_and_error_handling/rfc132_part2_precondition_prefix.rs"]
mod rfc132_part2_precondition_prefix;
#[path = "argument_and_error_handling/rfc147_authoring_refusal_field.rs"]
mod rfc147_authoring_refusal_field;
#[cfg(unix)]
#[path = "argument_and_error_handling/s065f_a_symlinked_repository_dir.rs"]
mod s065f_a_symlinked_repository_dir;
#[path = "argument_and_error_handling/s066w4_a_prikk_that_is_not_a_directory.rs"]
mod s066w4_a_prikk_that_is_not_a_directory;
#[path = "argument_and_error_handling/s3c_the_binarys_own_words.rs"]
mod s3c_the_binarys_own_words;
#[path = "argument_and_error_handling/s4a_a_closed_stderr_never_stops_a_write.rs"]
mod s4a_a_closed_stderr_never_stops_a_write;
#[path = "argument_and_error_handling/s5_d1_a_closed_stdout_never_stops_a_write.rs"]
mod s5_d1_a_closed_stdout_never_stops_a_write;
#[path = "support/mod.rs"]
mod support;

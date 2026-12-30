//! Sync and exchange, grouped (0.55.0 G2 Part B). Each module below was
//! its own top-level test binary before this round; the file is unchanged, only its location
//! and this grouping file's `mod` line are new. See the module's own file under
//! `tests/sync_and_exchange/` for its own doc comment.

#[path = "sync_and_exchange/after_both_machines_worked.rs"]
mod after_both_machines_worked;
#[path = "sync_and_exchange/j3a_sync_accept_json.rs"]
mod j3a_sync_accept_json;
#[path = "sync_and_exchange/j3d_authoring_and_delivery.rs"]
mod j3d_authoring_and_delivery;
#[path = "sync_and_exchange/k1_see_who_wrote_it.rs"]
mod k1_see_who_wrote_it;
#[path = "sync_and_exchange/l1_positions_are_what_0_72_0_printed.rs"]
mod l1_positions_are_what_0_72_0_printed;
#[path = "sync_and_exchange/p3b_streaming_accept.rs"]
mod p3b_streaming_accept;
#[path = "sync_and_exchange/part8_the_log_of_work_taken_back_is_never_ignored.rs"]
mod part8_the_log_of_work_taken_back_is_never_ignored;
#[path = "sync_and_exchange/part9_the_sentences_of_sync_say_what_is_true.rs"]
mod part9_the_sentences_of_sync_say_what_is_true;
#[path = "sync_and_exchange/received.rs"]
mod received;
#[path = "sync_and_exchange/release_0_52_0_p3b_received_ref_failure_named.rs"]
mod release_0_52_0_p3b_received_ref_failure_named;
#[path = "sync_and_exchange/release_0_56_0_step1a_sync_pending_json.rs"]
mod release_0_56_0_step1a_sync_pending_json;
#[path = "sync_and_exchange/rfc116_sync_cli.rs"]
mod rfc116_sync_cli;
#[path = "sync_and_exchange/rfc132_absent_and_received_refs.rs"]
mod rfc132_absent_and_received_refs;
#[path = "sync_and_exchange/rfc146_unpublished_current_branch_listing.rs"]
mod rfc146_unpublished_current_branch_listing;
#[path = "sync_and_exchange/rfc147_unpublished_current_branch.rs"]
mod rfc147_unpublished_current_branch;
#[path = "sync_and_exchange/s2a_sync_seal_corpus.rs"]
mod s2a_sync_seal_corpus;
#[path = "sync_and_exchange/s3_sync_unaccept.rs"]
mod s3_sync_unaccept;
#[path = "sync_and_exchange/step0a_sync_seal_onto_an_unheld_branch.rs"]
mod step0a_sync_seal_onto_an_unheld_branch;
#[path = "support/mod.rs"]
mod support;

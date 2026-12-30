//! Branch and tag, grouped (0.55.0 G2 Part B). Each module below was
//! its own top-level test binary before this round; the file is unchanged, only its location
//! and this grouping file's `mod` line are new. See the module's own file under
//! `tests/branch_and_tag/` for its own doc comment.

// `mod` identifiers cannot start with a digit; the file itself keeps its own name (and its own
// `#![path]`-free filename cited by nothing else), only the module identifier a `mod` declaration
// needs is adjusted.
#[path = "branch_and_tag/checkout_refusal_writes_nothing.rs"]
mod checkout_refusal_writes_nothing;
#[path = "branch_and_tag/0_53_0_step1_checkout_unpublished_branch_wording.rs"]
mod checkout_unpublished_branch_wording_0_53_0;
#[path = "branch_and_tag/dc60_branch_management.rs"]
mod dc60_branch_management;
#[path = "branch_and_tag/dc61_branch_closure.rs"]
mod dc61_branch_closure;
#[path = "branch_and_tag/dc63_tag_surface.rs"]
mod dc63_tag_surface;
#[path = "branch_and_tag/part3_a_tag_whose_history_is_not_here.rs"]
mod part3_a_tag_whose_history_is_not_here;
#[path = "branch_and_tag/rfc117_stage3_tag_travel_cli.rs"]
mod rfc117_stage3_tag_travel_cli;
#[path = "branch_and_tag/rfc147_tag_ref_resolution.rs"]
mod rfc147_tag_ref_resolution;
#[path = "branch_and_tag/rfc151_branch_switch.rs"]
mod rfc151_branch_switch;
#[path = "branch_and_tag/rfc151_current_branch.rs"]
mod rfc151_current_branch;
#[path = "branch_and_tag/step1c_worktree_record_restore.rs"]
mod step1c_worktree_record_restore;
#[path = "branch_and_tag/step3_s1_branch_create_from_a_block_id.rs"]
mod step3_s1_branch_create_from_a_block_id;
#[path = "support/mod.rs"]
mod support;
#[path = "branch_and_tag/v065s3_a_closed_branch_stays_closed.rs"]
mod v065s3_a_closed_branch_stays_closed;
#[path = "branch_and_tag/v065s3_branch_reopen.rs"]
mod v065s3_branch_reopen;
#[path = "branch_and_tag/v066b_reopen_ways_out.rs"]
mod v066b_reopen_ways_out;
#[path = "branch_and_tag/v066c_distrusted_history.rs"]
mod v066c_distrusted_history;
#[path = "branch_and_tag/v066d_set_aside.rs"]
mod v066d_set_aside;
#[path = "branch_and_tag/v066e_a_tag_does_not_wait_for_the_active_lock.rs"]
mod v066e_a_tag_does_not_wait_for_the_active_lock;
#[path = "branch_and_tag/v066f_one_derivation_for_key_and_policy.rs"]
mod v066f_one_derivation_for_key_and_policy;
#[path = "branch_and_tag/v067b_a_tag_from_a_branch_is_judged_by_its_states.rs"]
mod v067b_a_tag_from_a_branch_is_judged_by_its_states;
#[path = "branch_and_tag/v067c_a_closed_current_branch_reads_as_with_ref.rs"]
mod v067c_a_closed_current_branch_reads_as_with_ref;
#[path = "branch_and_tag/v067e_a_cache_entry_that_cannot_be_inspected_is_kept.rs"]
mod v067e_a_cache_entry_that_cannot_be_inspected_is_kept;

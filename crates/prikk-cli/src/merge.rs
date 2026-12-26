//! `prikk merge` command implementation.

use prikk_store::{
    ActiveLock, DEFAULT_ACTIVE_NAME, MaintainerSigner, MergeExecutionReport,
    execute_merge_under_lock,
};

use crate::args::MergeExecuteArgs;
use crate::commands::CliError;
use crate::open_repository;

/// Run `prikk merge` against already-parsed arguments. AUD-10: parsing is the caller's job now
/// (`parse_merge_execute_args`, called from `main.rs` before the signer is built), so that a bad
/// argument is refused before an unrelated missing-signer environment is ever consulted.
pub(crate) fn run_merge(
    args: MergeExecuteArgs,
    signer: &impl MaintainerSigner,
) -> std::result::Result<MergeExecutionReport, CliError> {
    let layout = open_repository(args.root)?;
    layout
        .require_current_format()
        .map_err(|err| CliError::from(err.to_string()))?;
    // 0.64.0 Series 2d C1: the active lock before the current branch is read. A switch beside this merge could otherwise move the
    // pointer after the read, and the merge wrote its files into the other branch's worktree.
    let lock = ActiveLock::acquire_for_write(&layout, DEFAULT_ACTIVE_NAME)
        .map_err(|err| CliError::from(err.to_string()))?;
    // 0.56.0 step W3b (R3): resolved here, the one place the CLI reads the current-branch pointer
    // (RFC 151 §2.2), and threaded down as a plain `Option<&str>` -- `branch_switch.rs`'s own idiom
    // for `switch_branch`'s `from` parameter, never read from inside the store crate.
    let current_branch = crate::current_branch::defaulted_current_branch(&layout);
    // 0.71.0 Series 3c: what the merge takes from a received branch must pass what `verify` checks; refused before anything is written, under the lock held above.
    prikk_store::refuse_a_received_branch_that_fails_verify(
        &layout,
        &args.from_ref,
        &args.into_ref,
    )
    .map_err(CliError::from)?;
    execute_merge_under_lock(
        &layout,
        &lock,
        args.baseline_block_id,
        &args.into_ref,
        &args.from_ref,
        signer,
        current_branch.as_deref(),
    )
    .map_err(CliError::from)
}

//! RFC 151 §2.2: the one place the CLI reads the current-branch pointer.
//!
//! Every `--ref` default and every "current branch" a command displays comes through here, so a
//! command cannot quietly keep the old `heads/main` constant, and the pointer has exactly two
//! readers in the product: this module and `doctor` (a test over both production trees holds it).
//! `--ref` given explicitly never reaches the pointer at all.

use prikk_error::PrikkError;
use prikk_store::{RepositoryLayout, WayOutReader, current_branch};

use crate::commands::CliError;

/// The ref a command that takes `--ref` runs against: `explicit` when given, otherwise the current branch. A
/// pointer that cannot be resolved refuses with the store's own `Precondition` message.
pub(crate) fn resolve_ref(
    layout: &RepositoryLayout,
    explicit: Option<String>,
) -> std::result::Result<String, CliError> {
    resolve(layout, explicit, WayOutReader::CommandTakingRef)
}

/// [`resolve_ref`] for a **writer** (`commit`, `seal`, `rollback-draft --append-inverse`): where the default branch is closed, the refusal carries the
/// `refusal-v1` id every refusal of a writer onto a closed branch has (`branch-closed`), with the words [`resolve_ref`] gives it (0.65.0 Series 3, A1). Who
/// refuses is unchanged; readers keep [`resolve_ref`].
pub(crate) fn resolve_ref_for_write(
    layout: &RepositoryLayout,
    explicit: Option<String>,
) -> std::result::Result<String, CliError> {
    let defaulted = explicit.is_none();
    resolve_ref(layout, explicit).map_err(|error| {
        if defaulted && matches!(prikk_store::closed_current_branch(layout), Ok(Some(_))) {
            return CliError::Refused(crate::refusal::Refusal::new(
                prikk_store::BRANCH_CLOSED_REFUSAL,
                error.message().to_string(),
            ));
        }
        error
    })
}

/// [`resolve_ref`] for a command that takes **no** `--ref` (`diff` with no point, `branch create` without `--from`,
/// `doctor --rebuild-caches`), whose refusal must not offer one (0.63.0 release preparation F2).
pub(crate) fn resolve_without_ref_flag(
    layout: &RepositoryLayout,
    explicit: Option<String>,
) -> std::result::Result<String, CliError> {
    resolve(layout, explicit, WayOutReader::CommandWithoutRef)
}

fn resolve(
    layout: &RepositoryLayout,
    explicit: Option<String>,
    reader: WayOutReader,
) -> std::result::Result<String, CliError> {
    match explicit {
        Some(ref_name) => Ok(ref_name),
        None => current_branch(layout).map_err(|err| match err {
            // 0.63.0 Series 3b E2: the refusal names the way out, from the function `doctor` and `verify` print it from (the store's reader sits below it and
            // names `prikk doctor`, which the way out replaces). **Only the pointer's own refusals** (`Precondition`): damage found while reading the branch it names keeps its own sentence,
            // and no switch is a way out of it.
            PrikkError::Precondition(_) => CliError::from(
                prikk_store::with_current_branch_way_out(layout, &err.to_string(), reader),
            ),
            _ => CliError::from(err.to_string()),
        }),
    }
}

/// The current branch for a read-only report that must answer whatever the pointer holds: its name, or why there is
/// none, worded as [`resolve_without_ref_flag`]'s refusal words it (0.63.0 release preparation F3).
pub(crate) fn current_branch_or_why_not(
    layout: &RepositoryLayout,
) -> std::result::Result<String, String> {
    current_branch(layout).map_err(|err| match err {
        PrikkError::Precondition(message) => prikk_store::with_current_branch_way_out(
            layout,
            &message,
            WayOutReader::CommandWithoutRef,
        ),
        other => other.to_string(),
    })
}

/// The current branch for display beside a report, or `None` when the pointer cannot be resolved.
/// Display never refuses: a command run with `--ref` must not fail because the default it did not
/// use is broken (`doctor` reports that).
pub(crate) fn displayed_current_branch(layout: &RepositoryLayout) -> Option<String> {
    current_branch(layout).ok()
}

/// The branch `branch switch` is leaving: the current branch, or the one the pointer names where that one is closed (0.64.0 Series 2c F3 --
/// its files are what the worktree holds, and a switch that did not know it left them for the next `commit`). `None` where neither reads.
pub(crate) fn branch_being_left(layout: &RepositoryLayout) -> Option<String> {
    displayed_current_branch(layout)
        .or_else(|| prikk_store::closed_current_branch(layout).ok().flatten())
}

/// Whether `name` is the repository's current branch, and it has never been published (RFC 147 §2i): an
/// explicit `--ref` naming it must answer exactly as leaving `--ref` off does, instead of the resolver's
/// ordinary refusal or block-requiring path. `false`, never an error, when the pointer cannot be
/// resolved -- the same "display never refuses" rule as [`displayed_current_branch`], since `name` came
/// from `--ref` either way and must not fail because a default it did not use is broken.
pub(crate) fn is_unpublished_current_branch(
    layout: &RepositoryLayout,
    name: &str,
) -> std::result::Result<bool, CliError> {
    if current_branch(layout).ok().as_deref() != Some(name) {
        return Ok(false);
    }
    prikk_store::is_unpublished_local_branch(layout, name).map_err(|err| err.to_string().into())
}

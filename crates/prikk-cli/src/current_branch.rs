//! RFC 151 §2.2: the one place the CLI reads the current-branch pointer.
//!
//! Every `--ref` default and every "current branch" a command displays comes through here, so a
//! command cannot quietly keep the old `heads/main` constant, and the pointer has exactly two
//! readers in the product: this module and `doctor` (a test over both production trees holds it).
//! `--ref` given explicitly never reaches the pointer at all.

use prikk_error::PrikkError;
use prikk_store::{RepositoryLayout, WayOutReader, current_branch};

use crate::commands::CliError;

/// The ref a **reader** that takes `--ref` runs against: `explicit` when given, otherwise the current branch, **open or closed** (0.67.0 A1: a command
/// that does not write to the branch answers without `--ref` exactly what it answers with `--ref <the current branch>`). A pointer that cannot be resolved
/// otherwise (a branch that does not exist, a malformed file) refuses with the store's own `Precondition` message. Writers use
/// [`resolve_ref_for_write`], which refuses a closed default branch.
pub(crate) fn resolve_ref(
    layout: &RepositoryLayout,
    explicit: Option<String>,
) -> std::result::Result<String, CliError> {
    reading(layout, explicit, WayOutReader::CommandTakingRef)
}

/// What a reader resolves: [`resolve`]'s answer, except that a closed current branch is the answer, not a refusal. Reading never writes, so a closed
/// branch reads as it does with `--ref` (0.67.0 A1). Only the pointer's own closed case is changed; every other refusal is [`resolve`]'s.
fn reading(
    layout: &RepositoryLayout,
    explicit: Option<String>,
    reader: WayOutReader,
) -> std::result::Result<String, CliError> {
    if explicit.is_none() {
        if let Ok(Some(closed)) = prikk_store::closed_current_branch(layout) {
            return Ok(closed);
        }
    }
    resolve(layout, explicit, reader)
}

/// The last clause of the reader's route (`with_current_branch_way_out`): true for a reader, and not for a writer onto the closed branch itself.
const READER_ONLY_CLAUSE: &str = "; `--ref` given explicitly still works meanwhile";

/// [`resolve_ref`] for a **writer** (`commit`, `seal`, `rollback-draft --append-inverse`): where the default branch is closed, the refusal is **the one
/// sentence** every refusal of a writer onto a closed branch has (*heads/x is closed; `prikk branch reopen heads/x` opens it again*), with the `refusal-v1` id
/// `branch-closed`, and then the way [`resolve_ref`] gives to work on another branch (0.65.0 Series 3 and 3b). Who refuses is unchanged; **the readers keep
/// [`resolve_ref`]'s words, which do not advise a reopen** (a reader only wants to read).
pub(crate) fn resolve_ref_for_write(
    layout: &RepositoryLayout,
    explicit: Option<String>,
) -> std::result::Result<String, CliError> {
    let defaulted = explicit.is_none();
    resolve(layout, explicit, WayOutReader::CommandTakingRef).map_err(|error| {
        let closed = match prikk_store::closed_current_branch(layout) {
            Ok(Some(closed)) if defaulted => closed,
            _ => return error,
        };
        let message = error.message().to_string();
        let route = message
            .split_once("which is closed; ")
            .map_or(message.as_str(), |(_, route)| route);
        // 0.65.0 Series 3c, W1: **a writer's route stops short of the reader's last clause.** *`--ref` given explicitly still works meanwhile* is true of a reader; said
        // to a writer that just refused on this branch it invites `--ref <this branch>`, which refuses in the same sentence.
        let route = route.strip_suffix(READER_ONLY_CLAUSE).unwrap_or(route);
        // W2: the form every named refusal prints in text: `PrikkError::Refusal` displays *precondition not met: <message>*, and so does this one.
        CliError::Refused(crate::refusal::Refusal::new(
            prikk_store::BRANCH_CLOSED_REFUSAL,
            format!(
                "precondition not met: {closed} is closed; {}; or, to work on another branch, {route}",
                prikk_store::reopen_clause(&closed)
            ),
        ))
    })
}

/// The resolution of a command that takes **no** `--ref` (`branch create` without `--from`, `doctor --rebuild-caches`, `diff` with no point), whose refusal
/// must not offer one (0.63.0 release preparation F2). None of them writes to the current branch -- `branch create` writes a new branch, `--rebuild-caches`
/// writes derived caches, `diff` writes nothing -- so a closed current branch is read, as [`resolve_ref`] reads it: each answers by default what it answers
/// given the branch explicitly (0.67.0 A1, and fix round 1 F1 for the first two). No caller refuses a closed branch here; the writers onto the branch take
/// `--ref` and resolve through [`resolve_ref_for_write`].
pub(crate) fn resolve_without_ref_flag(
    layout: &RepositoryLayout,
    explicit: Option<String>,
) -> std::result::Result<String, CliError> {
    reading(layout, explicit, WayOutReader::CommandWithoutRef)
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
/// none, worded as [`resolve_without_ref_flag`]'s refusal words it (0.63.0 release preparation F3). **A closed current branch is its name**
/// (0.67.0 fix round 2 G3, A1's rule): a report reads it, as every reader does. Its one caller is `trust maintainer list`'s *for a statement:*
/// line, and a statement naming a closed branch's tip applies (a closed branch is a local branch that holds the block).
pub(crate) fn current_branch_or_why_not(
    layout: &RepositoryLayout,
) -> std::result::Result<String, String> {
    if let Ok(Some(closed)) = prikk_store::closed_current_branch(layout) {
        return Ok(closed);
    }
    current_branch(layout).map_err(|err| match err {
        PrikkError::Precondition(message) => prikk_store::with_current_branch_way_out(
            layout,
            &message,
            WayOutReader::CommandWithoutRef,
        ),
        other => other.to_string(),
    })
}

/// **The branch a command defaults to**: the current branch where the pointer resolves to a branch that is **open**, and `None` where it cannot be resolved or names
/// a **closed** branch (no writer defaults to one: a writer onto it refuses; a reader reads it through [`resolve_ref`], not through this value, 0.67.0 A1). This is the value commands **decide** by -- `merge`'s and
/// `sync seal`'s default, the `--adopt` imports, `branch create`'s current-branch case, `status`'s interrupted routes -- and it never refuses: a command run with `--ref` must
/// not fail because the default it did not use is broken (`doctor` reports that). **A report does not use it** (0.66.0 W5c): what a report names is
/// [`branch_you_are_on`].
pub(crate) fn defaulted_current_branch(layout: &RepositoryLayout) -> Option<String> {
    current_branch(layout).ok()
}

/// **The branch you are on**: the branch `.prikk/current-branch` names, **open or closed** -- the value every report names (`status`, `log`, `worktree-status`,
/// `branch list`) and what `branch switch` and `checkout` leave (its files are what the worktree holds, 0.64.0 Series 2c F3). `None` only where the pointer names no
/// branch that exists, or cannot be read. It is **not** the default a command decides by ([`defaulted_current_branch`]): where the branch is closed the two differ,
/// and that difference is the whole of W5c.
pub(crate) fn branch_you_are_on(layout: &RepositoryLayout) -> Option<String> {
    defaulted_current_branch(layout)
        .or_else(|| prikk_store::closed_current_branch(layout).ok().flatten())
}

/// The prose line naming the current branch (RFC 151 §2.4), **the one place it is worded**: `status`, `worktree-status` and `log` all print it from here, so the three
/// cannot word it differently (0.66.0 Series 1 fix round 2, W5). `on` is [`branch_you_are_on`]'s answer: the branch, with *(closed)* after it where it is closed; where there
/// is none, the pointer names a ref that does not exist or cannot be read, and the line keeps the words it always had for that. Words only: who refuses and the
/// refusals' sentences are unchanged.
pub(crate) fn current_branch_line(layout: &RepositoryLayout, on: Option<&str>) -> String {
    match on {
        Some(branch) => {
            let closed = matches!(
                prikk_store::closed_current_branch(layout),
                Ok(Some(closed)) if closed == branch
            );
            if closed {
                format!("current branch: {branch} (closed)")
            } else {
                format!("current branch: {branch}")
            }
        }
        None => "current branch: <unresolved; run `prikk doctor`>".to_string(),
    }
}

/// Whether `name` is the repository's current branch, and it has never been published (RFC 147 §2i): an
/// explicit `--ref` naming it must answer exactly as leaving `--ref` off does, instead of the resolver's
/// ordinary refusal or block-requiring path. `false`, never an error, when the pointer cannot be
/// resolved -- the same never-refuses rule as [`defaulted_current_branch`], since `name` came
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

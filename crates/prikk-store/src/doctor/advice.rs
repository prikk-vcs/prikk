//! What `doctor` recommends, with the repair typed beside it (0.60.0 J-3b; RFC 174 §4.3, Amendment 2 §3).
//!
//! **`repair` is typed at each site, never parsed from the prose.** An [`Advice`] is the sentence `doctor` prints as the recommendation *and* the typed repair
//! that goes with it: `WayOut::repair()` for a finding that has a [`WayOut`], and one of the named constructors below for every other sentence that names a
//! command. **Every text that names a command lives here, not in `doctor.rs`** (a test scans `doctor.rs` for one), so a new recommendation that tells a user to run
//! something cannot be added without choosing its repair.
//!
//! The rules, held by the tests at the end of this file in both directions:
//! * **every `argv` of a `command` repair appears in its prose;**
//! * **every command the prose names is that repair's own, or the advice says why it is not** (`exception`): a command a person chooses a value for
//!   (`compact … --keep-slot a|b`), one that rewrites the worktree or adopts nothing a machine should decide, a read (`prikk verify`), or one named only to say it
//!   does not help or is not needed. An exception is a reason in the code, listed in the report.
//!
//! **The four planeter reads** (`doctor --repair-index`, `--repair-wal-tail`, `--repair-pointer-index-tail`, `--repair-tails`) are `command` repairs and are on
//! `is_machine_repair`'s list: each repairs a store state, decides nothing, and names no key and no ref. `plan_first` is true only for `--repair-tails`, the one with
//! a `--plan-only`.

use crate::way_out::{WayOut, WayOutRepair};
use crate::worktree_baseline::WorktreeBaselineIdentity;

/// A recommendation and its typed repair. `repair` is `None` for advice that names no action to type ("preserve the repository").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Advice {
    /// The sentence `doctor` prints after `recommendation:`.
    pub text: String,
    /// The typed repair, `None` when the advice types no action.
    pub repair: Option<WayOutRepair>,
    /// Why a command the text names is not (all of) its `repair`: set exactly when the text names a command beyond the repair's own.
    pub exception: Option<&'static str>,
}

impl Advice {
    /// The text of a caller outside this crate (the public `DoctorIssue` constructors, 0.59.0's `impl Into<String>`): **not checked** for a command it names,
    /// and typed as nothing (`repair: None`), because this crate cannot know what a caller's sentence means.
    #[must_use]
    pub(crate) fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            repair: None,
            exception: None,
        }
    }

    /// Advice that names no command. **Checked** in debug builds and by the scan test: a text that names a command is built by one of the constructors below.
    #[must_use]
    pub fn prose(text: impl Into<String>) -> Self {
        let text = text.into();
        debug_assert!(
            mentions(&text).is_empty(),
            "advice that names a command needs a typed repair or a reason: {text}"
        );
        Self {
            text,
            repair: None,
            exception: None,
        }
    }

    /// The sentence and the typed repair of a finding that has a [`WayOut`] (`verify` prints the same sentence).
    #[must_use]
    pub fn way_out(way_out: &WayOut) -> Self {
        Self {
            text: way_out.sentence(),
            repair: Some(way_out.repair()),
            exception: None,
        }
    }

    /// A sentence whose command is the typed repair `prikk <argv…>`.
    fn command(text: impl Into<String>, argv: &[&str], plan_first: bool) -> Self {
        Self {
            text: text.into(),
            repair: Some(WayOutRepair::command(argv, plan_first)),
            exception: None,
        }
    }

    /// A sentence that names a command a person runs (or chooses a value for): `manual`, with the reason.
    fn manual(text: impl Into<String>, reason: &'static str) -> Self {
        Self {
            text: text.into(),
            repair: Some(WayOutRepair::of(crate::way_out::RepairAction::Manual)),
            exception: Some(reason),
        }
    }

    /// A sentence that names a command without asking for it (a read, or one named only to say it does not help): no repair is typed.
    fn named_only(text: impl Into<String>, reason: &'static str) -> Self {
        Self {
            text: text.into(),
            repair: None,
            exception: Some(reason),
        }
    }

    /// `command`, with a reason for a further command the text names (a refusal it explains).
    fn command_also_naming(
        text: impl Into<String>,
        argv: &[&str],
        plan_first: bool,
        reason: &'static str,
    ) -> Self {
        let mut advice = Self::command(text, argv, plan_first);
        advice.exception = Some(reason);
        advice
    }
}

impl From<&str> for Advice {
    fn from(text: &str) -> Self {
        Self::prose(text)
    }
}

impl From<String> for Advice {
    fn from(text: String) -> Self {
        Self::prose(text)
    }
}

/// Every command the text names, as `prikk …` with a trailing `--plan-only` removed: the backticked spans that begin with `prikk `.
#[must_use]
pub(crate) fn mentions(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('`') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('`') else { break };
        let span = &after[..end];
        if span.starts_with("prikk ") {
            found.push(span.trim_end_matches(" --plan-only").to_string());
        }
        rest = &after[end + 1..];
    }
    found
}

// ---- the trusted-history cache (0.67.0 C1) -----------------------------------------------------------------------------------------------

/// A damaged trusted-history cache file: `doctor --rebuild-caches` removes it.
pub(super) fn remove_the_damaged_history_cache() -> Advice {
    Advice::command(
        "nothing is required; `prikk doctor --rebuild-caches` removes the file (`prikk doctor --rebuild-caches --plan-only` lists it first), and the next write judges the history once and keeps it again",
        &["doctor", "--rebuild-caches"],
        true,
    )
}

/// Something prikk did not write at the trusted-history cache's path: a person moves it.
pub(super) fn move_what_is_at_the_history_cache_path() -> Advice {
    Advice::prose(
        "nothing is required; prikk does not remove what it did not write: move it out of the way, and the next write judges the history once and keeps it again",
    )
}

/// 0.67.0 fix round 1 F2: what is at the cache's path could not be inspected, and nothing removes it.
pub(super) fn make_the_history_cache_readable() -> Advice {
    Advice::manual(
        "make .prikk/cache and the file in it readable to prikk, then run `prikk doctor --rebuild-caches`, which judges it; until then nothing removes it",
        "a person sets a file's permissions",
    )
}

// ---- the four planeter reads ------------------------------------------------------------------------------------------------------------

/// A non-default active session's WAL ends in an incomplete record.
pub(super) fn repair_wal_tail_of_an_active_session() -> Advice {
    Advice::command(
        "run `prikk doctor --repair-wal-tail` to truncate only this active session's incomplete final WAL bytes",
        &["doctor", "--repair-wal-tail"],
        false,
    )
}

/// The active WAL ends in an incomplete record.
pub(super) fn repair_wal_tail() -> Advice {
    Advice::command(
        "run `prikk doctor --repair-wal-tail` to truncate only the incomplete final WAL bytes",
        &["doctor", "--repair-wal-tail"],
        false,
    )
}

/// An acknowledgment history that is unreadable beside a sound WAL.
pub(super) fn rebuild_the_acknowledgment_history() -> Advice {
    Advice::command(
        "run `prikk doctor --repair-tails` to rebuild it",
        &["doctor", "--repair-tails"],
        true,
    )
}

/// The ref pointer index ends in an incomplete record.
pub(super) fn repair_pointer_index_tail() -> Advice {
    Advice::command(
        "run `prikk doctor --repair-pointer-index-tail` to truncate only the incomplete final pointer-index bytes",
        &["doctor", "--repair-pointer-index-tail"],
        false,
    )
}

/// A file with an appended-record tail that is incomplete.
pub(super) fn repair_appended_file_tails() -> Advice {
    Advice::command(
        "run `prikk doctor --repair-tails` to truncate only the incomplete final bytes",
        &["doctor", "--repair-tails"],
        true,
    )
}

/// The end of the ref log is incomplete beside a publication that stopped: the repair of tails refuses until the publication is dealt with, so it is not named. The
/// publication's own finding names what finishes it, and the completion removes these bytes.
pub(super) fn the_stopped_publication_comes_first() -> Advice {
    Advice::prose(
        "the ref publication issue above comes first; nothing is repaired here before it, and finishing a publication removes these bytes",
    )
}

/// The object index has a tail or an interior record that is damaged: nothing is wrong that readers do not already handle.
pub(super) fn rebuild_the_object_index_if_desired(first_sentence: &str) -> Advice {
    Advice::command(
        format!(
            "{first_sentence}; run `prikk doctor --repair-index` to rebuild it on disk if desired"
        ),
        &["doctor", "--repair-index"],
        false,
    )
}

// ---- the existing allowlist ----------------------------------------------------------------------------------------------------------------

/// The ref pointer index is damaged: the ref log decides.
pub(super) fn rebuild_the_pointer_index(suffix: Option<&str>) -> Advice {
    let base = "run `prikk doctor --rebuild-pointer-index --plan-only`, then `prikk doctor --rebuild-pointer-index`";
    Advice::command(
        match suffix {
            Some(suffix) => format!("{base} -- {suffix}"),
            None => base.to_string(),
        },
        &["doctor", "--rebuild-pointer-index"],
        true,
    )
}

/// A generation log deduced for the pointer index: the rebuild, and a command that refuses in this state.
pub(super) fn rebuild_the_pointer_index_instead_of_compact() -> Advice {
    Advice::command_also_naming(
        "run `prikk doctor --rebuild-pointer-index --plan-only`, then `prikk doctor --rebuild-pointer-index` -- `prikk compact --pointer-index` refuses in this state",
        &["doctor", "--rebuild-pointer-index"],
        true,
        "`prikk compact --pointer-index` is named only to say it refuses in this state",
    )
}

// ---- commands a person chooses, runs or reads ---------------------------------------------------------------------------------------------

/// Two slots of a container and no log to say which is live: a person chooses.
pub(super) fn choose_the_slot(container_flag: &str, then: &str) -> Advice {
    Advice::manual(
        format!(
            "run `prikk compact {container_flag} --keep-slot a|b --plan-only` to see both slots and choose, or restore the repository's whole `.prikk/` from a backup taken before the log was lost{then}"
        ),
        "a person chooses the slot: the command needs `--keep-slot a|b`",
    )
}

/// A generation log deduced a slot; `compact` records it.
pub(super) fn record_the_deduced_slot(compact_flag: &str) -> Advice {
    Advice::manual(
        format!(
            "run `prikk compact {compact_flag}` to record the deduced slot and end the state for good -- this run saves the other slot, and the generation log, first"
        ),
        "`compact` rewrites a container's slot: a person runs it",
    )
}

/// A retired slot that the next compaction overwrites: no action.
pub(super) fn the_next_compaction_overwrites(compact_flag: &str) -> Advice {
    Advice::named_only(
        format!(
            "no action is required; the next `prikk compact {compact_flag}` overwrites this slot"
        ),
        "informational: nothing is asked of the user",
    )
}

/// A stale acknowledgment history: replaced by the next commit.
pub(super) fn the_next_commit_or_repair_tails_replaces_it() -> Advice {
    Advice::named_only(
        "no action is required; the next commit or `prikk doctor --repair-tails` replaces it",
        "informational: nothing is asked of the user",
    )
}

/// Stale ref metadata: replaced by the next commit.
pub(super) fn the_next_commit_replaces_it() -> Advice {
    Advice::named_only(
        "nothing to do: the next `prikk commit` replaces it",
        "informational: nothing is asked of the user",
    )
}

/// The provisional worktree: `verify` clears it.
pub(super) fn run_verify_until_it_passes() -> Advice {
    Advice::named_only(
        "run `prikk verify`; until it passes, commit, mv, seal, merge, sync accept, sync seal, rollback-draft and branch switch refuse",
        "`prikk verify` reads the repository: it is a check, not a repair",
    )
}

/// The provisional marker could not be read.
pub(super) fn run_verify() -> Advice {
    Advice::named_only(
        "run `prikk verify`",
        "`prikk verify` reads the repository: it is a check, not a repair",
    )
}

/// A run stopped part-way and the marker names it: `route` is `worktree_marker::dirty_marker_route`'s, the one `commit` names.
pub(super) fn finish_the_stopped_run(route: &str) -> Advice {
    Advice::manual(
        format!("move aside any file the stopped command named, then {route}"),
        "it rewrites the worktree after a person moves files aside",
    )
}

/// A checkout or branch switch stopped part-way, and the marker names no target: the current branch's commands.
pub(super) fn finish_the_interrupted_checkout(branch: &str) -> Advice {
    Advice::manual(
        format!(
            "move aside any file the stopped checkout named, then run `prikk checkout --patch-materialize --ref {branch}` or `prikk branch switch {branch}`; either clears it"
        ),
        "it rewrites the worktree after a person moves files aside",
    )
}

/// As [`finish_the_interrupted_checkout`], where the current branch has no published history: a checkout of it refuses, so only
/// the switch is named (0.63.0 Series 3c G1).
pub(super) fn finish_the_interrupted_switch(branch: &str) -> Advice {
    Advice::manual(
        format!(
            "move aside any file the stopped command named, then run `prikk branch switch {branch}`; it clears it"
        ),
        "it rewrites the worktree after a person moves files aside",
    )
}

/// The dirty marker could not be read.
pub(super) fn finish_the_interrupted_checkout_unread() -> Advice {
    Advice::manual(
        "run `prikk checkout --patch-materialize --ref <the current branch>`",
        "it rewrites the worktree, and names the branch a person chooses",
    )
}

/// The worktree record is absent: a switch to the current branch writes it.
pub(super) fn switch_to_write_the_record(branch: &str) -> Advice {
    Advice::manual(
        format!(
            "run `prikk branch switch {branch}`: the worktree matches {branch}, so it writes the record and changes no file"
        ),
        "a switch is a worktree command a person runs",
    )
}

/// `PRIKK-DOCTOR-WORKTREE-RECORD-BEHIND`'s sentence and recommendation.
///
/// **An unborn record is worded apart** (0.64.0 Series 2e W3). It says nothing was written here, so it holds no file to compare with:
/// the finding then needs only one file of `branch` to be here, whatever was edited or deleted beside it, and no switch need have
/// been stopped (`init` wrote such a record over history through 0.63.0). The switch writes what is not here and refuses over a file
/// whose content differs.
pub(super) fn record_behind(branch: &str, recorded: &WorktreeBaselineIdentity) -> (String, Advice) {
    let by_hand = "a switch is a worktree command a person runs";
    if recorded.baseline.is_none() && recorded.wal_sequence == 0 {
        return (
            format!(
                ".prikk/worktree.baseline says that nothing was written to this worktree, but {branch} has history and the \
                 worktree holds files of it"
            ),
            Advice::manual(
                format!(
                    "run `prikk branch switch {branch}`: it writes the record, and any file of {branch} that is not here (one you \
                     deleted comes back); over a file you changed it refuses and names it"
                ),
                by_hand,
            ),
        );
    }
    (
        format!(
            ".prikk/worktree.baseline is still of {}, but the worktree already holds {branch}'s files, as a switch stopped before \
             it wrote the record leaves it",
            recorded.ref_name
        ),
        Advice::manual(
            format!("run `prikk branch switch {branch}`: it brings the record up to date"),
            by_hand,
        ),
    )
}

/// The current branch pointer names no usable branch.
///
/// **One function decides the sentence** ([`crate::current_branch_way_out`]), the one `verify` prints, the CLI's refusals add and the switch's own condition is
/// (0.63.0 Series 3b E1): the switch alone where nothing is published and the queue, if any, is `heads/main`'s; `seal` then the switch where it belongs to another
/// ref; the general sentence elsewhere.
pub(super) fn switch_or_create_the_branch(sentence: impl Into<String>) -> Advice {
    Advice::manual(sentence, "a person names the branch")
}

/// The same finding where the queue is repaired before any switch (0.64.0 D2).
pub(super) fn repair_the_queue_before_the_switch(sentence: impl Into<String>) -> Advice {
    Advice::manual(
        sentence,
        "a repair of the queue comes first, and a person runs it: it removes or restores what `--plan-only` shows",
    )
}

/// The same finding where no command repairs the queue and nothing is published (0.64.0 D2).
pub(super) fn start_again_in_a_new_repository(sentence: impl Into<String>) -> Advice {
    Advice::manual(
        sentence,
        "no command repairs the queue: a person chooses the new directory and copies the files",
    )
}

/// An archive import did not finish.
pub(super) fn resume_or_cancel_the_import(id: &str) -> Advice {
    Advice::manual(
        format!(
            "run the same import again (it resumes), or `prikk doctor --cancel-import {id}` (it unpublishes what the import published, removes the files it wrote that you have not changed, and keeps the rest; `--plan-only` lists them)"
        ),
        "re-running or cancelling an import is a person's decision",
    )
}

/// The archive import's journal does not read (0.70.0 Series 4d-fix 4.3): the one way on is the cancel, which saves the journal's bytes and empties it.
pub(super) fn cancel_the_unreadable_import(id: &str) -> Advice {
    Advice::manual(
        format!(
            "run `prikk doctor --cancel-import {id}` (it saves the journal's bytes to the recovery log and empties it, and removes nothing: `--plan-only` says so first); then `prikk verify` and `prikk doctor` name what is left; then run the same import again"
        ),
        "cancelling an import is a person's decision",
    )
}

/// The archive import's journal does not read, and lock files remain.
pub(super) fn clear_the_locks_then_cancel_the_unreadable_import(
    lock_count: usize,
    id: &str,
) -> Advice {
    Advice::manual(
        format!(
            "{lock_count} lock file(s) remain, and none appears to still be held by a running process -- if the import is genuinely gone, run `prikk unlock` first; then `prikk doctor --cancel-import {id}` (it saves the journal's bytes to the recovery log and empties it, and removes nothing); then `prikk verify` and `prikk doctor` name what is left; then run the same import again"
        ),
        "clearing a lock needs a person to confirm its holder is gone; cancelling an import is a person's decision",
    )
}

/// An archive import did not finish, and its lock files remain.
pub(super) fn clear_the_locks_then_resume_or_cancel(lock_count: usize, id: &str) -> Advice {
    Advice::manual(
        format!(
            "{lock_count} lock file(s) remain from this import, and none appears to still be held by a running process -- if it is genuinely gone, run `prikk unlock` first; then run the same import again (it resumes), or `prikk doctor --cancel-import {id}`"
        ),
        "clearing a lock needs a person to confirm its holder is gone; re-running or cancelling an import is a person's decision",
    )
}

/// A `trust import` left its journal (0.63.0 Series 1 part J): the two ways on, each typeable. **`doctor` repairs nothing here**: removing the journal by hand over a
/// prefix of the record leaves a stage that refuses every file, so the way out is the file again or a new stage.
pub(super) fn finish_or_restage_the_trust_import(hash: Option<&str>) -> Advice {
    Advice::manual(
        crate::trust_retirement::journal_ways_on(hash),
        "completing an import needs the file, and a new stage is a new directory a person names: neither is a repair `doctor` decides",
    )
}

/// A lock is held.
pub(super) fn list_the_locks() -> Advice {
    Advice::manual(
        "run `prikk unlock` for the full listing and liveness guidance; clear a lock only after independently confirming the process that created it is gone",
        "clearing a lock needs a person to confirm its holder is gone",
    )
}

/// Two paths in a sealed block are one name here.
pub(super) fn rename_one_of_the_paths() -> Advice {
    Advice::manual(
        "rename one of the two paths (`prikk mv`), then `commit` and `seal`; nothing is damaged",
        "authoring: a person chooses the path and seals",
    )
}

/// A format-6 or format-7 repository holds a non-ASCII path.
pub(super) fn upgrade_the_format() -> Advice {
    Advice::manual(
        "run `prikk format upgrade`; nothing else is needed, and the repository works as it is",
        "upgrading the repository format is a decision a person makes",
    )
}

/// An id was retired or removed and its key is still adopted as another id (0.68.0 Series 1e): the commands that stop the key. They name a key id the person chooses,
/// and a retirement or a removal is a decision a person makes: `manual`.
pub(super) fn stop_the_key_that_still_seals(text: String) -> Advice {
    Advice::manual(
        text,
        "which id to retire or remove, or which new key takes the place, is a decision a person makes",
    )
}

/// A format-9 repository holds an anchor (0.63.0).
pub(super) fn upgrade_to_read_the_anchor() -> Advice {
    Advice::manual(
        "run `prikk format upgrade`: it moves the repository to format 10, whose writers keep the anchor and which 0.62.0 and earlier refuse",
        "upgrading the repository format is a decision a person makes",
    )
}

const STAGE_EXCEPTION: &str = "the cause it names carries its own command and repair in its own issue; the other commands are examples and the sound-copy sequence, for a person";

fn stage_incomplete(text: String) -> Advice {
    Advice {
        text,
        repair: Some(WayOut::StageIncomplete.repair()),
        exception: Some(STAGE_EXCEPTION),
    }
}

/// A verification stage did not complete, and a `refs/tmp` entry is the cause (its own issue carries that command and repair): the sentence names the cause, and
/// the sound-copy sequence for a person. The repair is [`WayOut::StageIncomplete`]'s (`manual`).
pub(super) fn stage_incomplete_with_cause(cause: &str) -> Advice {
    stage_incomplete(format!(
        "{cause}; if this stage still fails after that: {}",
        WayOut::StageIncomplete.sentence()
    ))
}

/// A verification stage did not complete, and nothing names the cause.
pub(super) fn stage_incomplete_plain() -> Advice {
    stage_incomplete(WayOut::StageIncomplete.sentence())
}

/// A verification stage did not complete because a container is damaged: resolve that first, then run `doctor` again.
pub(super) fn stage_incomplete_after_resolving(codes: &str) -> Advice {
    stage_incomplete(format!(
        "first resolve {codes} (above), then run `prikk doctor` again; if this stage still fails: {}",
        WayOut::StageIncomplete.sentence()
    ))
}

/// Every named advice, with sample arguments: the tests read each one.
#[cfg(test)]
pub(super) fn samples() -> Vec<(&'static str, Advice)> {
    let record = |baseline| WorktreeBaselineIdentity {
        ref_name: "heads/main".to_string(),
        baseline,
        wal_sequence: 0,
        queued_fold: [0; 32],
    };
    vec![
        (
            "repair_wal_tail_of_an_active_session",
            repair_wal_tail_of_an_active_session(),
        ),
        ("repair_wal_tail", repair_wal_tail()),
        (
            "rebuild_the_acknowledgment_history",
            rebuild_the_acknowledgment_history(),
        ),
        ("repair_pointer_index_tail", repair_pointer_index_tail()),
        ("repair_appended_file_tails", repair_appended_file_tails()),
        (
            "the_stopped_publication_comes_first",
            the_stopped_publication_comes_first(),
        ),
        (
            "rebuild_the_object_index_if_desired",
            rebuild_the_object_index_if_desired(
                "no repair is required: readers already rescan the containers in memory when the index is damaged (rule 1)",
            ),
        ),
        ("rebuild_the_pointer_index", rebuild_the_pointer_index(None)),
        (
            "rebuild_the_pointer_index_suffixed",
            rebuild_the_pointer_index(Some("the ref log decides, not either slot")),
        ),
        (
            "rebuild_the_pointer_index_instead_of_compact",
            rebuild_the_pointer_index_instead_of_compact(),
        ),
        ("choose_the_slot", choose_the_slot("--received-index", "")),
        (
            "record_the_deduced_slot",
            record_the_deduced_slot("--trust-policy"),
        ),
        (
            "the_next_compaction_overwrites",
            the_next_compaction_overwrites("--trust-policy"),
        ),
        (
            "the_next_commit_or_repair_tails_replaces_it",
            the_next_commit_or_repair_tails_replaces_it(),
        ),
        ("the_next_commit_replaces_it", the_next_commit_replaces_it()),
        ("run_verify_until_it_passes", run_verify_until_it_passes()),
        ("run_verify", run_verify()),
        (
            "finish_the_interrupted_checkout",
            finish_the_interrupted_checkout("heads/main"),
        ),
        (
            "finish_the_interrupted_switch",
            finish_the_interrupted_switch("heads/main"),
        ),
        (
            "finish_the_interrupted_checkout_unread",
            finish_the_interrupted_checkout_unread(),
        ),
        (
            "switch_to_write_the_record",
            switch_to_write_the_record("heads/main"),
        ),
        (
            "record_behind, of a branch",
            record_behind(
                "heads/main",
                &record(Some(prikk_object::ObjectId::from_bytes([1; 32]))),
            )
            .1,
        ),
        (
            "record_behind, unborn",
            record_behind("heads/main", &record(None)).1,
        ),
        (
            "switch_or_create_the_branch",
            switch_or_create_the_branch(crate::branch_switch::WAY_OUT_GENERAL),
        ),
        (
            "repair_the_queue_before_the_switch",
            repair_the_queue_before_the_switch(
                "run `prikk doctor --repair-wal-tail`, then run `prikk branch switch heads/main`",
            ),
        ),
        (
            "start_again_in_a_new_repository",
            start_again_in_a_new_repository("keep this directory, run `prikk setup <new-dir>`"),
        ),
        (
            "switch_to_the_unborn_default",
            switch_or_create_the_branch(crate::branch_switch::WAY_OUT_SWITCH_TO_THE_DEFAULT),
        ),
        (
            "seal_the_queue_then_switch",
            switch_or_create_the_branch(crate::branch_switch::way_out_seal_then_switch("heads/x")),
        ),
        (
            "resume_or_cancel_the_import",
            resume_or_cancel_the_import("abc123"),
        ),
        (
            "clear_the_locks_then_resume_or_cancel",
            clear_the_locks_then_resume_or_cancel(2, "abc123"),
        ),
        ("list_the_locks", list_the_locks()),
        ("rename_one_of_the_paths", rename_one_of_the_paths()),
        ("upgrade_the_format", upgrade_the_format()),
    ]
}

#[cfg(test)]
mod tests;

//! Repository doctor diagnostics and narrowly-scoped repair helpers.
//!
//! Doctor repairs are deliberately conservative. Mutating repair is opt-in and limited to
//! incomplete active-WAL tail truncation. `--repair-main-ref` remains a recognized input but has no
//! implemented repair and is always refused.

use prikk_error::{PrikkError, Result};

use crate::block_state::BlockStateStatus;
use crate::block_state::NotReplayedReachedBy;
use crate::commit_boundary::classification::{Verdict, classify};
use crate::commit_boundary::witness::read_witness;
use crate::foundation::fsutil::{EntryKind, inspect_entry};
use crate::foundation::layout::{DEFAULT_ACTIVE_NAME, LockableContainer, RepositoryLayout};
use crate::lock::{ActiveLock, acquire_container_locks};
use crate::refs::{RefFileStatus, RefItemStatus};
use crate::verify::{
    ActiveWalMetadataStatus, ContainerGenerationAmbiguity, ContainerInteriorDamage,
    ObjectItemStatus, RepositoryVerification, StageOutcome, StageStatus, VerificationStage,
    active_ref_metadata_from_wal_metadata_status, check_generation_log_deductions,
    classify_active_wal_metadata, verify_repository,
};
use crate::wal::{Wal, WalRecordStatus, WalRepair};

mod advice;
mod discard_damaged_commits;
mod ended_key;
mod remove_ref_candidates;
mod remove_stale_temps;
mod repair_tails;
mod restore_queue_target;
mod unaccept_all;
pub use advice::Advice;
pub use discard_damaged_commits::{
    DiscardDamagedCommitsPlan, discard_damaged_commits, plan_discard_damaged_commits,
};
pub use remove_ref_candidates::{
    RefCandidateAction, RefCandidateKind, RefCandidateOutcome, RemoveRefCandidatesReport,
    plan_remove_ref_candidates, remove_ref_candidates,
};
pub use remove_stale_temps::{
    RemoveStaleTempsReport, StaleTempAction, StaleTempOutcome, plan_remove_stale_temps,
    remove_stale_temps,
};
pub use repair_tails::{
    RepairTailsFileOutcome, RepairTailsReport, plan_repair_tails, repair_tails,
};
pub use restore_queue_target::{
    CommitSummary, RestoreQueueTargetPlan, plan_restore_queue_target, restore_queue_target,
};
pub use unaccept_all::{UnacceptAllReport, UnreadableLog, plan_unaccept_all, unaccept_all};

/// Severity assigned to a doctor diagnostic issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoctorSeverity {
    /// Informational diagnostic that does not require user action.
    Info,
    /// Warning diagnostic that may require attention but does not prove corruption.
    Warning,
    /// Error diagnostic that blocks repository health.
    Error,
}

impl DoctorSeverity {
    /// Return a stable lower-case label for CLI output.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

/// One doctor diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorIssue {
    /// Stable diagnostic code.
    pub code: &'static str,
    /// Diagnostic severity.
    pub severity: DoctorSeverity,
    /// Human-readable explanation.
    pub message: String,
    /// Suggested next action.
    pub recommendation: String,
    /// The recommendation's typed repair (0.60.0 J-3b; RFC 174 §4.3): **decided where the recommendation is written, never read from its words**
    /// (`Advice`). `None` for advice that types no action ("preserve the repository").
    pub repair: Option<crate::way_out::WayOutRepair>,
    /// Which active session this issue is about, if it is about exactly one (RFC 108 increment
    /// 3d). `None` means repository-wide -- the issue is not specific to any one active session's
    /// WAL or metadata, and blocks `repair_repository` for every active, exactly as every issue did
    /// before this field existed. **This default is what makes the field safe to add**: every call
    /// site that does not opt in via `for_active_session` keeps today's meaning unchanged. Only this
    /// arc's own per-active issues (`ACTIVE-SESSION-*`, `default`'s own `ACTIVE-REF-METADATA-*`, and
    /// the handful of stage/record outcomes that are inherently about one active's WAL) opt in.
    pub active_session: Option<std::ffi::OsString>,
}

impl DoctorIssue {
    /// Construct an informational diagnostic. Repository-wide (`active_session: None`) unless
    /// `for_active_session` is chained onto the result. **The signature is 0.59.0's** (`recommendation: impl Into<String>`), with no typed repair
    /// (`repair: None`): the typed advice of this crate's own sites goes through `info_with`.
    #[must_use]
    pub fn info(
        code: &'static str,
        message: impl Into<String>,
        recommendation: impl Into<String>,
    ) -> Self {
        Self::info_with(code, message, Advice::plain(recommendation))
    }

    /// Construct a warning diagnostic (0.59.0's signature, `repair: None`; see [`Self::info`]).
    #[must_use]
    pub fn warning(
        code: &'static str,
        message: impl Into<String>,
        recommendation: impl Into<String>,
    ) -> Self {
        Self::warning_with(code, message, Advice::plain(recommendation))
    }

    /// Construct an error diagnostic (0.59.0's signature, `repair: None`; see [`Self::info`]).
    #[must_use]
    pub fn error(
        code: &'static str,
        message: impl Into<String>,
        recommendation: impl Into<String>,
    ) -> Self {
        Self::error_with(code, message, Advice::plain(recommendation))
    }

    /// The constructors of this crate's own sites: the recommendation and its typed repair decided together (`Advice`, which no caller outside the crate can name).
    pub(crate) fn info_with(
        code: &'static str,
        message: impl Into<String>,
        recommendation: impl Into<Advice>,
    ) -> Self {
        Self::with_severity(DoctorSeverity::Info, code, message, recommendation)
    }

    pub(crate) fn warning_with(
        code: &'static str,
        message: impl Into<String>,
        recommendation: impl Into<Advice>,
    ) -> Self {
        Self::with_severity(DoctorSeverity::Warning, code, message, recommendation)
    }

    pub(crate) fn error_with(
        code: &'static str,
        message: impl Into<String>,
        recommendation: impl Into<Advice>,
    ) -> Self {
        Self::with_severity(DoctorSeverity::Error, code, message, recommendation)
    }

    fn with_severity(
        severity: DoctorSeverity,
        code: &'static str,
        message: impl Into<String>,
        recommendation: impl Into<Advice>,
    ) -> Self {
        let advice = recommendation.into();
        Self {
            code,
            severity,
            message: message.into(),
            recommendation: advice.text,
            repair: advice.repair,
            active_session: None,
        }
    }

    /// Attribute this issue to one active session's own WAL/metadata rather than the whole
    /// repository (RFC 108 increment 3d, §3.1's adjudication: a builder step chained onto the
    /// existing `::error`/`::warning`/`::info` constructors, not a fourth parameter on each of
    /// them or a parallel set of constructors -- every one of this crate's existing call sites
    /// (repository-wide) needed zero edits, and only the handful of genuinely per-active call
    /// sites gained one chained call each).
    #[must_use]
    pub fn for_active_session(mut self, name: impl Into<std::ffi::OsString>) -> Self {
        self.active_session = Some(name.into());
        self
    }
}

/// Doctor report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorReport {
    /// Repository verification summary, when verification completed.
    pub verification: Option<RepositoryVerification>,
    /// Diagnostics produced by doctor.
    pub issues: Vec<DoctorIssue>,
}

impl DoctorReport {
    /// Return true if no error-severity issue was found.
    #[must_use]
    pub fn is_healthy(&self) -> bool {
        !self
            .issues
            .iter()
            .any(|issue| issue.severity == DoctorSeverity::Error)
    }

    /// Count issues with a given severity.
    #[must_use]
    pub fn count_by_severity(&self, severity: DoctorSeverity) -> usize {
        self.issues
            .iter()
            .filter(|issue| issue.severity == severity)
            .count()
    }
}

/// Opt-in repair switches for doctor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoctorRepairOptions {
    /// Truncate incomplete trailing bytes from the active WAL after verification confirms that the
    /// prefix is valid.
    pub truncate_wal_tail: bool,
    /// Request `heads/main` ref reconstruction. Always refused -- no repair is implemented.
    pub reconstruct_main_ref: bool,
}

impl DoctorRepairOptions {
    /// Return options that perform no repair.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            truncate_wal_tail: false,
            reconstruct_main_ref: false,
        }
    }

    /// Return options that enable only safe active-WAL tail truncation.
    #[must_use]
    pub const fn truncate_wal_tail() -> Self {
        Self {
            truncate_wal_tail: true,
            reconstruct_main_ref: false,
        }
    }

    /// Return options that request `heads/main` ref reconstruction. Always refused -- no repair is
    /// implemented.
    #[must_use]
    pub const fn reconstruct_main_ref() -> Self {
        Self {
            truncate_wal_tail: false,
            reconstruct_main_ref: true,
        }
    }
}

/// Outcome of attempting to repair one active session, as part of `repair_repository`'s per-active
/// pass (RFC 108 increment 3d).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveSessionRepairStatus {
    /// The repair ran against this active session (or no repair was requested; `WalRepair`'s own
    /// three fields are all zero/empty in that case, same shape `repair_repository` always used
    /// when `truncate_wal_tail` was `false`).
    Repaired(WalRepair),
    /// Not attempted -- either this active session had its own blocking `DoctorIssue`
    /// (`before.issues` named it specifically, not repository-wide), or its active-session lock
    /// could not be acquired (someone else is writing to it right now). **Not a failure of the
    /// run** (RFC 108 §D3.3/§2.1): every other eligible active session is still attempted.
    Skipped {
        /// Why this active session was not repaired.
        reason: String,
    },
}

/// One active session's own repair outcome, named (RFC 108 increment 3d) -- `repair_repository`'s
/// per-active pass produces one of these per entry in `RepositoryLayout::active_session_names`, in
/// that same sorted order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveSessionRepairOutcome {
    /// Which active session this outcome is about.
    pub active_session: std::ffi::OsString,
    /// What happened when repair reached it.
    pub status: ActiveSessionRepairStatus,
}

/// Report returned by an opt-in doctor repair run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorRepairReport {
    /// Doctor report before any repair action.
    pub before: DoctorReport,
    /// `default`'s own WAL repair summary -- unchanged in type and meaning from before RFC 108
    /// increment 3d existed: every field is zero/empty when no repair ran (whether because none was
    /// requested, `default` had its own blocking issue, or `default`'s lock could not be acquired).
    /// **A zero here is not proof `default` was actually repaired** -- the same "zero is a claim"
    /// caution this project applies elsewhere (`prikk-cli`'s own `format_count`): check
    /// `active_repairs`' own entry for `default` for the real answer, including *why* if it was
    /// skipped. Kept, unchanged, so every existing caller of this one field needs no edit.
    pub wal_repair: WalRepair,
    /// One outcome per active session on disk, in `RepositoryLayout::active_session_names`'s sorted
    /// order (RFC 108 increment 3d) -- including `default`, whose entry `wal_repair` above
    /// duplicates for callers that have not moved to this richer field yet.
    pub active_repairs: Vec<ActiveSessionRepairOutcome>,
    /// Doctor report after repair action.
    pub after: DoctorReport,
}

/// Report every required directory that is missing or occupied by something other than a
/// directory, sourced from `RepositoryLayout::required_directories` -- the same inventory `init`
/// itself creates from, never a second hand-typed list of paths.
///
/// **This is the "some surface must say a required directory is missing" half of the
/// recovery-listing-tolerance follow-up.** `unlock`'s per-ref lock listing and `verify`'s
/// ref-candidate-debris scan both now tolerate their own required directory being absent rather
/// than erroring -- correct for keeping those two commands usable on a damaged repository, but on
/// its own it would convert a loud failure into a silent one (a repository missing `refs/locks`
/// would report "no locks held", confidently and wrongly, with nothing anywhere saying the
/// directory is gone). `doctor` is where an operator actually looks to ask "what is wrong with this
/// repository," so this check runs here, independently of whatever any individual listing chose to
/// tolerate -- it does not depend on `unlock` or `verify` having been run at all.
fn push_missing_required_directory_issues(
    layout: &RepositoryLayout,
    issues: &mut Vec<DoctorIssue>,
) {
    for dir in layout.required_directories() {
        let relative = match layout.repository_relative(&dir) {
            Ok(relative) => relative,
            Err(err) => {
                issues.push(DoctorIssue::error_with(
                    "PRIKK-DOCTOR-REQUIRED-DIRECTORY-UNREADABLE",
                    format!(
                        "could not resolve required directory {}: {err}",
                        dir.display()
                    ),
                    "preserve the repository and inspect its layout before attempting repair",
                ));
                continue;
            }
        };
        match inspect_entry(layout.repository_mutation_root(), &relative) {
            Ok(None) => issues.push(DoctorIssue::error_with(
                "PRIKK-DOCTOR-MISSING-REQUIRED-DIRECTORY",
                format!("required directory is missing: {}", dir.display()),
                "recreate the directory matching a fresh `init`'s own layout, or restore the \
                 repository from backup; doctor does not create required directories automatically",
            )),
            Ok(Some(EntryKind::Directory)) => {}
            Ok(Some(_)) => issues.push(DoctorIssue::error_with(
                "PRIKK-DOCTOR-REQUIRED-DIRECTORY-WRONG-TYPE",
                format!(
                    "required directory location is occupied by something other than a directory: {}",
                    dir.display()
                ),
                "preserve the repository for inspection; doctor does not replace unexpected \
                 filesystem entries",
            )),
            Err(err) => issues.push(DoctorIssue::error_with(
                "PRIKK-DOCTOR-REQUIRED-DIRECTORY-UNREADABLE",
                format!("could not check required directory {}: {err}", dir.display()),
                "preserve the repository and inspect its layout before attempting repair",
            )),
        }
    }
}

/// Report each **non-default** active session's WAL replay state (a trailing partial tail, or a WAL
/// that fails to replay at all) *and* ref-name metadata state, reaching parity with what
/// `verification.trailing_partial_wal_bytes`/`verification.active_wal_metadata_status` give
/// `default`. `default`'s own reporting stays exactly where it already was -- sourced from those two
/// `verification` fields and the `WalReplay` stage outcome below, all untouched by this function --
/// so this is new coverage, not a second reader of a fact doctor already had for `default`.
///
/// RFC 108 §D3.3/§D3.4, increment 3b: with a second active session on disk, doctor was previously
/// silent about its WAL entirely -- the same silent-hole shape increment 2 closed for `unlock`'s
/// per-ref-lock listing and `verify`'s ref-candidate-debris scan. `default`'s WAL replay failure is
/// already caught by `verification`'s own `WalReplay` stage outcome (relayed into a
/// `PRIKK-DOCTOR-VERIFY-STAGE-INCOMPLETE` error below); a non-default active has no stage watching
/// it, so this function is the only thing that will report one failing to replay at all.
///
/// **Adjudication (increment 3b handoff §2.2, unchanged by 3c): doctor does not re-read `default`'s
/// WAL or metadata here.** The alternative -- one uniform loop over every active including
/// `default`, ignoring what `verification` already computed -- was rejected: `default`'s path is
/// already correct and already tested (existing assertions pin its exact behaviour), so re-deriving
/// it a second way here would be duplication with no coverage gained, the "two readers of one fact"
/// shape this project keeps punishing. Skipping `default` costs a small asymmetry (its issues and a
/// non-default one's use different `DoctorIssue` codes), not a coverage gap -- WAL replay state *and*
/// ref-name metadata state are now covered for every active session, by exactly one path each.
///
/// **Increment 3c closed the gap increment 3b recorded here**: this function now calls
/// `classify_active_wal_metadata` -- the exact same classification `verification` runs for `default`,
/// widened (increment 3c) to take a name -- rather than re-deriving the six-arm match a second time.
/// Parity is by construction, not by separately matching the same intent: both arms increment 3b's
/// review asked about (`MissingForNonEmptyWal` and `InvalidForNonEmptyWal`) are covered, because both
/// come from the one shared function `default`'s own path already calls.
fn push_non_default_active_session_wal_issues(
    layout: &RepositoryLayout,
    issues: &mut Vec<DoctorIssue>,
) {
    let Ok(names) = layout.active_session_names() else {
        // Absence or a wrong-type occupant at `active/` itself is already reported by
        // `push_missing_required_directory_issues` above -- nothing further to add here.
        return;
    };
    for name in names {
        if name.to_str() == Some(DEFAULT_ACTIVE_NAME) {
            continue;
        }
        match Wal::for_layout(layout, &name).replay() {
            Ok(replay) => {
                if replay.trailing_partial_bytes != 0 {
                    issues.push(
                        DoctorIssue::warning_with(
                            "PRIKK-DOCTOR-ACTIVE-SESSION-WAL-TRAILING-PARTIAL",
                            format!(
                                "active session {name:?} has {} trailing byte(s) that look like \
                                 an incomplete final record",
                                replay.trailing_partial_bytes
                            ),
                            advice::repair_wal_tail_of_an_active_session(),
                        )
                        .for_active_session(name.clone()),
                    );
                }
                match classify_active_wal_metadata(layout, &name, replay.records.is_empty()) {
                    Ok(status) => {
                        push_active_session_ref_metadata_issue(&name, &status, issues);
                        let owning_ref = active_ref_metadata_from_wal_metadata_status(&status);
                        match read_witness(layout, &name)
                            .and_then(|witness| classify(layout, &replay, &owning_ref, &witness))
                        {
                            Ok(verdict) => {
                                push_active_session_commit_witness_issue(
                                    &name, &verdict, &status, issues,
                                );
                            }
                            Err(error) => {
                                issues.push(
                                    DoctorIssue::error_with(
                                        "PRIKK-DOCTOR-ACTIVE-SESSION-COMMIT-WITNESS-UNREADABLE",
                                        format!(
                                            "active session {name:?}'s own acknowledgment history \
                                             failed to read: {error}"
                                        ),
                                        "preserve the repository and inspect the active session's \
                                         own acknowledgment history before attempting repair",
                                    )
                                    .for_active_session(name.clone()),
                                );
                            }
                        }
                    }
                    Err(error) => {
                        issues.push(
                            DoctorIssue::error_with(
                                "PRIKK-DOCTOR-ACTIVE-SESSION-REF-METADATA-UNREADABLE",
                                format!(
                                    "active session {name:?}'s ref metadata failed to read: {error}"
                                ),
                                "preserve the repository and inspect the active session's ref \
                                 metadata before attempting repair",
                            )
                            .for_active_session(name.clone()),
                        );
                    }
                }
            }
            Err(error) => {
                issues.push(
                    DoctorIssue::error_with(
                        "PRIKK-DOCTOR-ACTIVE-SESSION-WAL-UNREADABLE",
                        format!("active session {name:?}'s WAL failed to read: {error}"),
                        "preserve the repository and inspect the active session's WAL before \
                         attempting repair",
                    )
                    .for_active_session(name.clone()),
                );
            }
        }
    }
}

/// The non-default counterpart of `add_active_wal_metadata_issues` below -- same six-arm intent
/// (an error for WAL records with missing/malformed metadata, a warning for stale/malformed debris
/// on an empty WAL, silence for the two healthy arms), reusing the exact `ActiveWalMetadataStatus`
/// `classify_active_wal_metadata` already produces rather than re-deriving it. Distinct `DoctorIssue`
/// codes from `default`'s (`ACTIVE-SESSION-REF-METADATA-*` vs. `ACTIVE-REF-METADATA-*`), matching
/// increment 3b's own `ACTIVE-SESSION-WAL-*` convention -- and the message must name the active
/// session, since `default`'s equivalent message never needed to distinguish one active from another.
fn push_active_session_ref_metadata_issue(
    name: &std::ffi::OsStr,
    status: &ActiveWalMetadataStatus,
    issues: &mut Vec<DoctorIssue>,
) {
    match status {
        ActiveWalMetadataStatus::MissingForNonEmptyWal => issues.push(
            DoctorIssue::error_with(
                "PRIKK-DOCTOR-ACTIVE-SESSION-REF-METADATA-MISSING",
                format!("active session {name:?} has WAL records but its ref metadata is missing"),
                "preserve the repository and inspect the active session's WAL before attempting \
                 repair",
            )
            .for_active_session(name.to_os_string()),
        ),
        ActiveWalMetadataStatus::InvalidForNonEmptyWal { reason } => issues.push(
            DoctorIssue::error_with(
                "PRIKK-DOCTOR-ACTIVE-SESSION-REF-METADATA-MALFORMED",
                format!(
                    "active session {name:?} has WAL records but its ref metadata is malformed: \
                     {reason}"
                ),
                "preserve the repository and inspect the active session's WAL before attempting \
                 repair",
            )
            .for_active_session(name.to_os_string()),
        ),
        ActiveWalMetadataStatus::ValidForEmptyWal { ref_name } => issues.push(
            DoctorIssue::info_with(
                "PRIKK-DOCTOR-ACTIVE-SESSION-REF-METADATA-DEBRIS",
                format!(
                    "active session {name:?}'s WAL is empty but stale ref metadata remains for \
                     {ref_name}"
                ),
                "no repair is required; the next guarded append will replace stale metadata",
            )
            .for_active_session(name.to_os_string()),
        ),
        ActiveWalMetadataStatus::InvalidForEmptyWal { reason } => issues.push(
            DoctorIssue::info_with(
                "PRIKK-DOCTOR-ACTIVE-SESSION-REF-METADATA-MALFORMED-DEBRIS",
                format!(
                    "active session {name:?}'s WAL is empty but malformed ref metadata remains: \
                     {reason}"
                ),
                "no repair is required; the next guarded append will replace stale metadata",
            )
            .for_active_session(name.to_os_string()),
        ),
        ActiveWalMetadataStatus::MissingForEmptyWal
        | ActiveWalMetadataStatus::ValidForNonEmptyWal { .. } => {}
    }
}

/// The non-default counterpart of `add_commit_witness_issues` below -- same nine-arm intent, same
/// `DoctorIssue` severities, reusing the exact `Verdict` `classify` already produced for this active
/// session rather than re-deriving it. Distinct codes from `default`'s
/// (`ACTIVE-SESSION-COMMIT-WITNESS-*` vs. `COMMIT-WITNESS-*`), matching `push_active_session_ref_
/// metadata_issue`'s own convention -- and the message must name the active session.
fn push_active_session_commit_witness_issue(
    name: &std::ffi::OsStr,
    verdict: &Verdict,
    ref_metadata_status: &ActiveWalMetadataStatus,
    issues: &mut Vec<DoctorIssue>,
) {
    match verdict {
        // RFC 166 §13 item 16: same reasoning as `add_commit_witness_issues`'s own arm -- silent in
        // `status`, a note here only.
        Verdict::NoWitness { stale: true, .. } => issues.push(
            DoctorIssue::info_with(
                "PRIKK-DOCTOR-ACTIVE-SESSION-COMMIT-WITNESS-STALE",
                format!(
                    "active session {name:?}'s own acknowledgment history is stale (an older \
                     binary's own seal drained the queue it covered)"
                ),
                advice::the_next_commit_or_repair_tails_replaces_it(),
            )
            .for_active_session(name.to_os_string()),
        ),
        Verdict::NoWitness { stale: false, .. }
        | Verdict::Healthy { .. }
        | Verdict::Pending { .. }
        | Verdict::CrashTail { .. } => {}
        Verdict::AcknowledgedDamage { witnessed_seq } => issues.push(
            DoctorIssue::error_with(
                "PRIKK-DOCTOR-ACTIVE-SESSION-COMMIT-WITNESS-ACKNOWLEDGED-DAMAGE",
                format!(
                    "active session {name:?} has a queued commit you were told had succeeded \
                     (sequence {witnessed_seq}) that is now damaged"
                ),
                "preserve the repository; it was already acknowledged, and it cannot be removed \
                 as a crash leftover",
            )
            .for_active_session(name.to_os_string()),
        ),
        Verdict::AcknowledgedLoss { witnessed_seq } => issues.push(
            DoctorIssue::error_with(
                "PRIKK-DOCTOR-ACTIVE-SESSION-COMMIT-WITNESS-ACKNOWLEDGED-LOSS",
                format!(
                    "active session {name:?} has a queued commit you were told had succeeded \
                     (sequence {witnessed_seq}) that is no longer present at all"
                ),
                "preserve the repository; it was already acknowledged, and it cannot be removed \
                 as a crash leftover",
            )
            .for_active_session(name.to_os_string()),
        ),
        Verdict::SubstitutedRecord {
            witnessed_seq,
            nothing_published,
        } => issues.push(
            DoctorIssue::error_with(
                "PRIKK-DOCTOR-ACTIVE-SESSION-COMMIT-WITNESS-SUBSTITUTED-RECORD",
                format!(
                    "sequence {witnessed_seq} in active session {name:?}'s WAL does not match the \
                     queued commit it was told had succeeded"
                ),
                if *nothing_published {
                    advice::start_again_in_a_new_repository(format!(
                        "preserve the repository; this is not a crash shape: {}",
                        crate::commit_boundary::classification::NO_COMMAND_REPAIRS_THE_QUEUE
                    ))
                } else {
                    Advice::prose(
                        "preserve the repository; this is not a crash shape, and a copy is the way out",
                    )
                },
            )
            .for_active_session(name.to_os_string()),
        ),
        Verdict::UnknownWithDamagedWitness => issues.push(
            DoctorIssue::error_with(
                "PRIKK-DOCTOR-ACTIVE-SESSION-COMMIT-WITNESS-UNKNOWN",
                format!(
                    "active session {name:?}'s WAL has an unexplained tail, and its own \
                     acknowledgment history is unreadable, so the tail cannot be shown to be a \
                     crash leftover"
                ),
                "preserve the repository; it cannot be removed as a crash leftover without being \
                 able to confirm whether it was acknowledged",
            )
            .for_active_session(name.to_os_string()),
        ),
        Verdict::WitnessDamaged => issues.push(
            DoctorIssue::warning_with(
                "PRIKK-DOCTOR-ACTIVE-SESSION-COMMIT-WITNESS-DAMAGED",
                format!(
                    "active session {name:?}'s own acknowledgment history is unreadable, but its \
                     active WAL is wholly sound"
                ),
                advice::rebuild_the_acknowledgment_history(),
            )
            .for_active_session(name.to_os_string()),
        ),
        // Same reasoning as `add_commit_witness_issues`'s own `OwnershipMissing` arm: a plain missing
        // or malformed owner is already reported, precisely, by `push_active_session_ref_metadata_
        // issue` above (via `ref_metadata_status`); this fires only for D6's genuine new case, where
        // ownership is validly present and still disagrees with the witness.
        Verdict::OwnershipMissing => {
            if matches!(
                ref_metadata_status,
                ActiveWalMetadataStatus::ValidForNonEmptyWal { .. }
            ) {
                issues.push(
                    DoctorIssue::error_with(
                        "PRIKK-DOCTOR-ACTIVE-SESSION-COMMIT-WITNESS-OWNERSHIP-MISSING",
                        format!(
                            "active session {name:?}'s ref metadata names an owner its own \
                             acknowledgment history does not recognize as its own"
                        ),
                        "preserve the repository and inspect the active session's WAL before \
                         attempting repair",
                    )
                    .for_active_session(name.to_os_string()),
                );
            }
        }
    }
}

/// Return `Some(DEFAULT_ACTIVE_NAME)` when `outcome` is about a stage that reads `default`'s own
/// active WAL and nothing else, `None` when it does not (RFC 108 increment 3d, §2.2).
///
/// **Not a new classification -- a fixed fact about `verify_repository`'s own pipeline, already
/// documented at each stage's own call site in `verify.rs`.** `verify_repository_with_options`
/// hardcodes exactly one `Wal::for_layout(layout, DEFAULT_ACTIVE_NAME)` call; `WalReplay` reads it
/// directly, and `WalPersistence`/`RollbackDrafts`/`WalRecordSchema`/`ActiveWalMetadata`/`WalOrdering`
/// each have `default`'s own `replay` as their **only** real dependency (`verify.rs`'s own
/// `not_evaluated(_, VerificationStage::WalReplay)` calls for all five). `CommitWitness` (RFC 166 D3)
/// also reads only `default`'s own replay and ref-name metadata -- its `NotEvaluated` names whichever
/// of `WalReplay`/`ActiveWalMetadata` blocked it first, never a stage outside this group, so it stays
/// `default`-scoped the same as the other six regardless of which of the two it names. A failure or
/// non-evaluation in any of these seven can only ever mean `default`'s own WAL, ref-name metadata, or
/// commit witness is the problem -- `second`'s state cannot cause it, since nothing here ever reads
/// `second`.
///
/// `PublicationReclassification` is the one genuinely mixed stage: `verify.rs`'s own comment above
/// its call site says its `NotEvaluated` names whichever of `WalReplay`/`Refs`/`ActiveWalMetadata`
/// blocked it first, and `Refs` is repository-wide sealed-history verification, not WAL-scoped.
/// `blocked_by` already carries that answer -- read it, rather than inventing a second way to derive
/// it: attribute only when it names one of the two WAL-scoped upstream stages. A `Failed` outcome
/// here (every real dependency evaluated, but the cross-check between WAL records and ref evidence
/// itself failed) stays repository-wide, deliberately: the failure could stem from either half, and
/// treating a genuinely ambiguous cause as repository-wide is the conservative reading `repair`
/// should default to, not a gap.
///
/// Every other stage (`Objects`, `Refs`, `RefUpdateSchemaTrust`, `CommitIndex`, `LifecycleCache`,
/// `ReceivedRefs`, `LocalTagTrust`) is independent of the active WAL entirely -- `verify.rs`'s own
/// comments for `CommitIndex`/`LifecycleCache` say so explicitly ("No upstream stage dependency").
/// **No wildcard arm**: an eighteenth `VerificationStage` variant must not silently fall through
/// either side of this match -- it fails to compile until a real decision is recorded here, the same
/// defense `verification_stages!`'s own macro already gives `ALL`/`label()`.
fn active_session_owning_stage_outcome(outcome: &StageOutcome) -> Option<&'static str> {
    match outcome.stage {
        VerificationStage::WalReplay
        | VerificationStage::WalPersistence
        | VerificationStage::RollbackDrafts
        | VerificationStage::WalRecordSchema
        | VerificationStage::ActiveWalMetadata
        | VerificationStage::CommitWitness
        | VerificationStage::WalOrdering => Some(DEFAULT_ACTIVE_NAME),
        VerificationStage::PublicationReclassification => match &outcome.status {
            StageStatus::NotEvaluated {
                blocked_by: VerificationStage::WalReplay | VerificationStage::ActiveWalMetadata,
            } => Some(DEFAULT_ACTIVE_NAME),
            _ => None,
        },
        VerificationStage::Objects
        | VerificationStage::Refs
        | VerificationStage::RefUpdateSchemaTrust
        | VerificationStage::CommitIndex
        | VerificationStage::LifecycleCache
        | VerificationStage::ReceivedRefs
        | VerificationStage::LocalTagTrust => None,
        // RFC 162: unlike the six WAL-scoped stages above, this one reads *every* active session's
        // own WAL (not only `default`'s), so a failure cannot be attributed to one session alone --
        // repository-wide, the same conservative reading `PublicationReclassification`'s ambiguous
        // case already uses.
        VerificationStage::ObjectConnectivity => None,
        // RFC 164 Rule B: reads seven standalone, repository-wide files, none of them scoped to any
        // active session's own WAL.
        VerificationStage::AppendedFileTails => None,
    }
}

/// 0.50.0 P3c (review v1, G1/G2): a compacting container's own interior damage, read directly and
/// pushed **first** -- before the current-branch warning and the generic per-stage errors the
/// identical damage also causes -- so the one message that names the real way out is the first
/// thing printed, not the last of several that used to disagree. Reuses `verify`'s own direct read
/// (`check_generation_log_deductions`, already independent of which stage touches the container
/// first) rather than a second copy of the same text. Returns the computed damage so the stage
/// loop below can name these same issue codes instead of a bare "inspect" when they are the reason
/// a stage failed -- decided by this typed value, never by matching the stage's own text.
fn push_container_interior_damage_issues(
    layout: &RepositoryLayout,
    issues: &mut Vec<DoctorIssue>,
) -> (ContainerInteriorDamage, ContainerGenerationAmbiguity) {
    let (_, damage, ambiguity, _) = check_generation_log_deductions(layout);
    // Handoff 165 Q1b: the ambiguous-refusal issues print first, same as G2 already does for
    // damage -- the one message that explains the state comes before the current-branch warning
    // and the stage errors the same ambiguity also causes.
    if let Some(message) = &ambiguity.pointer_index {
        issues.push(DoctorIssue::error_with(
            "PRIKK-DOCTOR-GENERATION-LOG-AMBIGUOUS",
            message.clone(),
            advice::rebuild_the_pointer_index(Some("the ref log decides, not either slot")),
        ));
    }
    if let Some(message) = &ambiguity.received_index {
        issues.push(DoctorIssue::error_with(
            "PRIKK-DOCTOR-GENERATION-LOG-AMBIGUOUS",
            message.clone(),
            advice::choose_the_slot("--received-index", ""),
        ));
    }
    if let Some(message) = &ambiguity.trust_policy {
        issues.push(DoctorIssue::error_with(
            "PRIKK-DOCTOR-GENERATION-LOG-AMBIGUOUS",
            message.clone(),
            advice::choose_the_slot(
                "--trust-policy",
                ", then re-apply every trust change made since that backup",
            ),
        ));
    }
    if let Some(message) = &damage.pointer_index {
        issues.push(DoctorIssue::error_with(
            "PRIKK-DOCTOR-POINTER-INDEX-INTERIOR-DAMAGE",
            message.clone(),
            advice::rebuild_the_pointer_index(None),
        ));
    }
    if let Some(message) = &damage.received_index {
        issues.push(DoctorIssue::error_with(
            "PRIKK-DOCTOR-RECEIVED-INDEX-INTERIOR-DAMAGE",
            message.clone(),
            "preserve the repository; the way out is a copy of this repository's own `.prikk/` \
             directory from a backup taken before the damage",
        ));
    }
    if let Some(message) = &damage.trust_policy {
        issues.push(DoctorIssue::error_with(
            "PRIKK-DOCTOR-TRUST-POLICY-INTERIOR-DAMAGE",
            message.clone(),
            "preserve the repository; the way out is a copy of this repository's own `.prikk/` \
             directory from a backup taken before the damage, then re-apply every trust change \
             made since that backup",
        ));
    }
    (damage, ambiguity)
}

/// RFC 151 §2.1: a current-branch pointer no default can resolve -- malformed, or naming a branch
/// that does not exist or is closed. A **warning**, not an error: the repository is intact and
/// only the default is unusable (`--ref` given explicitly does not read it).
fn push_current_branch_issue(layout: &RepositoryLayout, issues: &mut Vec<DoctorIssue>) {
    use crate::branch_switch::WayOutFirstStep;
    if let Err(err) = crate::refs::current_branch(layout) {
        // 0.50.0 P3c: when the pointer index itself is what is broken, "run branch switch" is
        // wrong -- the pointer file is fine, and switching or creating a branch does not touch the
        // index. Decided by a direct, independent check (the same one `PRIKK-DOCTOR-POINTER-INDEX-
        // INTERIOR-DAMAGE` below uses), never by matching this error's own text.
        let recommendation = if crate::refs::pointer_index_interior_damage(layout).is_some() {
            advice::rebuild_the_pointer_index(None)
        } else {
            let sentence = crate::current_branch_way_out(layout, crate::WayOutReader::Report)
                .unwrap_or_else(|| {
                    format!(
                        "{}{}",
                        crate::branch_switch::WAY_OUT_GENERAL,
                        crate::branch_switch::explicit_ref_clause(layout)
                    )
                });
            match crate::branch_switch::way_out_first_step(layout) {
                WayOutFirstStep::Switch => advice::switch_or_create_the_branch(sentence),
                WayOutFirstStep::QueueRepair => {
                    advice::repair_the_queue_before_the_switch(sentence)
                }
                WayOutFirstStep::NewRepository => advice::start_again_in_a_new_repository(sentence),
            }
        };
        // 0.67.0 fix round 2 G2: a closed current branch is no refusal any reader meets (A1), so the headline says what is true, as `verify`'s line does.
        let message = match crate::refs::closed_current_branch(layout) {
            Ok(Some(closed)) => format!("the current branch {closed} is closed"),
            _ => crate::branch_switch::without_ask_doctor(&err.to_string()),
        };
        issues.push(DoctorIssue::warning_with(
            "PRIKK-DOCTOR-CURRENT-BRANCH",
            message,
            recommendation,
        ));
    }
}

/// RFC 136 §10.3b.2: `doctor` knows the provisional-worktree marker. A warning, not an error: the
/// repository is not damaged, and `prikk verify` is the route that clears it.
fn push_provisional_worktree_issue(layout: &RepositoryLayout, issues: &mut Vec<DoctorIssue>) {
    match crate::worktree_marker::provisional_worktree(layout) {
        Ok(None) => {}
        Ok(Some(provisional)) => issues.push(DoctorIssue::warning_with(
            "PRIKK-DOCTOR-PROVISIONAL-WORKTREE",
            format!(
                "the worktree was materialized from the snapshot of Block {} on {} and is not \
                 replay-verified",
                provisional.block_id, provisional.ref_name
            ),
            advice::run_verify_until_it_passes(),
        )),
        Err(err) => issues.push(DoctorIssue::warning_with(
            "PRIKK-DOCTOR-PROVISIONAL-WORKTREE",
            format!("the provisional-worktree marker could not be read: {err}"),
            advice::run_verify(),
        )),
    }
}

/// Checkout-refusal round §2.4: `doctor` reports a checkout or branch switch that stopped part-way (the
/// RFC 102 dirty marker), naming the routes that clear it. A warning: nothing is damaged.
fn push_interrupted_materialization_issue(
    layout: &RepositoryLayout,
    issues: &mut Vec<DoctorIssue>,
) {
    match crate::worktree_marker::worktree_materialization_interrupted(layout) {
        Ok(false) => {}
        Ok(true) => {
            let branch = crate::refs::current_branch(layout)
                .unwrap_or_else(|_| "<the current branch>".to_string());
            issues.push(DoctorIssue::warning_with(
                "PRIKK-DOCTOR-INTERRUPTED-MATERIALIZATION",
                "a checkout or branch switch stopped part-way, so the worktree is not verified \
                 against its baseline and `commit` refuses",
                // 0.63.0 Series 3f: the marker's own command where it names one; the current branch only where it names nothing.
                if let Ok(Some(_)) = crate::worktree_marker::interrupted_target(layout) {
                    advice::finish_the_stopped_run(
                        &crate::worktree_marker::dirty_marker_route(layout).unwrap_or_else(|_| {
                            crate::worktree_marker::DIRTY_MARKER_ROUTE.to_string()
                        }),
                    )
                } else if crate::is_unpublished_local_branch(layout, &branch).unwrap_or(false) {
                    advice::finish_the_interrupted_switch(&branch)
                } else {
                    advice::finish_the_interrupted_checkout(&branch)
                },
            ));
        }
        Err(err) => issues.push(DoctorIssue::warning_with(
            "PRIKK-DOCTOR-INTERRUPTED-MATERIALIZATION",
            format!("the worktree dirty marker could not be read: {err}"),
            advice::finish_the_interrupted_checkout_unread(),
        )),
    }
}

/// RFC 155 Part I-A: `doctor`'s own state table (§9.5) -- *N of M refs landed* is §9.5's own
/// phrasing for the full import (stages 0-3); Part I-A builds no landing yet, so this names what
/// this part actually tracks (whether the journal is present) rather than a literal "N of M"
/// count Part I-B's own stage 3 will own.
fn push_interrupted_import_issue(layout: &RepositoryLayout, issues: &mut Vec<DoctorIssue>) {
    // 0.70.0 Series 4d-fix 4.3: a journal that does not read (too short, its checksum, its magic) is named as that, with the one way on, and not as an import that
    // *may have written some objects, but landed no ref* (`doctor` cannot know either from it). Its id is the SHA-256 one `--cancel-import` takes.
    if let Ok(Some(present)) = crate::foundation::import_journal_marker::present(layout) {
        if let Some(why) = present.unreadable {
            issues.push(DoctorIssue::error_with(
                "PRIKK-DOCTOR-INTERRUPTED-IMPORT",
                format!(
                    "the archive import journal (.prikk/import/journal, id {}) does not read: it is {}; an import wrote it, and what that import wrote cannot be named from it",
                    present.id,
                    why.describe()
                ),
                import_unreadable_way_out(layout, &present.id),
            ));
            return;
        }
    }
    match crate::archive::interrupted_import_short_id(layout) {
        Ok(None) => {}
        Ok(Some(id)) => {
            // 0.69.0 Series 2: what it has published and written, read from the repository (the sentence *landed no ref* was false whenever a ref
            // was published). Where the objects cannot be read, the old sentence, which says only what is certain.
            let said = match crate::archive::interrupted_import(layout) {
                Ok(Some(state)) if !state.refs_published.is_empty() => {
                    let files = if state.files_written == 0 {
                        String::new()
                    } else {
                        format!(
                            " and written {} file(s) into the worktree",
                            state.files_written
                        )
                    };
                    format!(
                        "an archive import did not finish (id {id}); it has published {}{files}, and has not reached its commit point",
                        state.refs_published.join(", ")
                    )
                }
                _ => format!(
                    "an archive import did not finish (id {id}); it may have written some objects, but landed no ref"
                ),
            };
            issues.push(DoctorIssue::error_with(
                "PRIKK-DOCTOR-INTERRUPTED-IMPORT",
                said,
                import_interrupted_way_out(layout, &id),
            ));
        }
        Err(err) => issues.push(DoctorIssue::error_with(
            "PRIKK-DOCTOR-INTERRUPTED-IMPORT",
            format!("the archive import journal could not be read: {err}"),
            "preserve the repository and inspect `.prikk/import/journal`".to_string(),
        )),
    }
}

/// 0.63.0 Series 1 part J (external 065 §2.3-§2.4): **a left-over `trust import` journal** (`.prikk/trust/import.journal`). A kill during `trust import` leaves it in one of
/// three states (a journal alone; a journal and a prefix of the record; the whole record and the journal), which `verify` reads as healthy and which another file's import
/// refuses without a way out. **`doctor` reports it the same way in all three, and for a journal placed by hand beside a whole record: it does not judge how the file got
/// there.** A warning: nothing is at risk (the stage was fresh), and `verify` stays as it was.
fn push_trust_import_journal_issue(layout: &RepositoryLayout, issues: &mut Vec<DoctorIssue>) {
    match crate::trust_retirement::read_journal(layout) {
        Ok(None) => {}
        Ok(Some(crate::trust_retirement::Journal::Names(hash))) => issues.push(
            DoctorIssue::warning_with(
                "PRIKK-DOCTOR-TRUST-IMPORT-JOURNAL",
                format!(
                    "a trust import left its journal, .prikk/trust/import.journal, which names the trust-record file with sha256 {hash}: the import was started here and is not recorded as finished"
                ),
                advice::finish_or_restage_the_trust_import(Some(&hash)),
            ),
        ),
        Ok(Some(crate::trust_retirement::Journal::Unreadable)) => issues.push(
            DoctorIssue::warning_with(
                "PRIKK-DOCTOR-TRUST-IMPORT-JOURNAL",
                "a trust import journal, .prikk/trust/import.journal, is present and does not read: no file can be named as the one that started it",
                advice::finish_or_restage_the_trust_import(None),
            ),
        ),
        Err(err) => issues.push(DoctorIssue::warning_with(
            "PRIKK-DOCTOR-TRUST-IMPORT-JOURNAL",
            format!("the trust import journal, .prikk/trust/import.journal, could not be read: {err}"),
            advice::finish_or_restage_the_trust_import(None),
        )),
    }
}

/// 0.63.0: a format-9 repository that holds the trust chain's anchor (`trust_chain::anchor::held_but_not_read`, the same question `verify` asks). A warning.
fn push_anchor_not_read_issue(layout: &RepositoryLayout, issues: &mut Vec<DoctorIssue>) {
    if crate::trust_chain::anchor::held_but_not_read(layout) {
        issues.push(DoctorIssue::warning_with(
            "PRIKK-DOCTOR-ANCHOR-NOT-READ",
            "this format-9 repository holds the trust chain's anchor, .prikk/anchor/trust.container, which format 9 holds the chain to and never adds to: an upgrade to 10 stopped before it wrote the marker, or the marker says an earlier format than the repository had",
            advice::upgrade_to_read_the_anchor(),
        ));
    }
}

/// `doctor`'s code for an id retired or removed whose key is still adopted as another (0.68.0 Series 1e; `doctor/ended_key.rs`). **Defined here with the other codes**, where the page's
/// code list is checked against the sources.
const ENDED_KEY_STILL_ADOPTED_CODE: &str = "PRIKK-DOCTOR-ENDED-KEY-STILL-ADOPTED";

/// `doctor`'s code for a commit-index entry that disagrees with its file: an error where `commit` would trust it, a warning otherwise.
const COMMIT_INDEX_DIVERGENCE_CODE: &str = "PRIKK-DOCTOR-COMMIT-INDEX-DIVERGENCE";

/// RFC 155 Part I-B2, review finding IB2: every kill this module's own unit tests exercise is a
/// seam that returns an `Err`, so `Drop` releases every lock normally before `doctor` ever runs --
/// a real `SIGKILL` does not, and leaves the import's own lock files on disk. Resuming or
/// cancelling against a repository that still carries them would itself refuse with a bare
/// `LockConflict`, naming no way out -- so this names `prikk unlock` *first*, ahead of resume or
/// cancel, whenever a lock is present and nothing currently held indicates its own process is
/// still genuinely alive. **Advisory, not authorization** (the same split `unlock::list_held_locks`
/// documents for itself): a lock whose recorded pid [`crate::unlock::PidLiveness::AppearsRunning`]
/// is left out of this guidance entirely, because the import may simply still be running; this
/// function never decides to clear anything itself, only what to tell the operator.
fn import_unreadable_way_out(layout: &RepositoryLayout, id: &str) -> Advice {
    let held = crate::unlock::list_held_locks(layout).unwrap_or_default();
    let any_appears_running = held
        .iter()
        .any(|lock| lock.liveness == crate::unlock::PidLiveness::AppearsRunning);
    if held.is_empty() || any_appears_running {
        return advice::cancel_the_unreadable_import(id);
    }
    advice::clear_the_locks_then_cancel_the_unreadable_import(held.len(), id)
}

fn import_interrupted_way_out(layout: &RepositoryLayout, id: &str) -> Advice {
    let resume_or_cancel = advice::resume_or_cancel_the_import(id);
    let held = match crate::unlock::list_held_locks(layout) {
        Ok(held) => held,
        Err(_) => return resume_or_cancel,
    };
    let any_appears_running = held
        .iter()
        .any(|lock| lock.liveness == crate::unlock::PidLiveness::AppearsRunning);
    if held.is_empty() || any_appears_running {
        return resume_or_cancel;
    }
    advice::clear_the_locks_then_resume_or_cancel(held.len(), id)
}

/// 0.56.0 step 0: a crashed writer's stale lock file used to be named only when an
/// archive-import journal happened to be present (`import_interrupted_way_out`, reachable solely
/// from `push_interrupted_import_issue`) -- `bundle import`'s own writers leave no such journal,
/// so a `bundle import` kill left `doctor` silent about `active.lock`/`received-index.lock`/
/// `objects.lock` files it never looked at. This calls the same `unlock::list_held_locks` every
/// held lock is already enumerated by (`prikk unlock`'s own listing) unconditionally, so every
/// writer's stale lock is named regardless of which command created it.
///
/// Informational, not a warning: a held lock is ordinary during a live write, and
/// `HeldLock::liveness` is advisory only (see its own doc) -- `doctor` must not imply a lock is
/// safe to clear just because it is listed here.
fn push_held_lock_issues(layout: &RepositoryLayout, issues: &mut Vec<DoctorIssue>) {
    let Ok(locks) = crate::unlock::list_held_locks(layout) else {
        return;
    };
    for lock in locks {
        let liveness = lock.liveness_words();
        let pid = lock.recorded_pid.map_or_else(
            || "(not read: the lock body is incomplete)".to_string(),
            |pid| pid.to_string(),
        );
        issues.push(DoctorIssue::info_with(
            "PRIKK-DOCTOR-HELD-LOCK",
            format!(
                "a lock of kind {} is held: {} (recorded pid: {pid}, liveness: {liveness})",
                lock.kind,
                lock.path.display()
            ),
            advice::list_the_locks(),
        ));
    }
}

/// Run doctor diagnostics for a repository layout.
#[must_use]
pub fn doctor_repository(layout: &RepositoryLayout) -> DoctorReport {
    let mut issues = Vec::new();
    push_missing_required_directory_issues(layout, &mut issues);
    push_non_default_active_session_wal_issues(layout, &mut issues);
    let (container_interior_damage, container_generation_ambiguity) =
        push_container_interior_damage_issues(layout, &mut issues);
    push_current_branch_issue(layout, &mut issues);
    push_provisional_worktree_issue(layout, &mut issues);
    push_interrupted_materialization_issue(layout, &mut issues);
    push_interrupted_import_issue(layout, &mut issues);
    push_trust_import_journal_issue(layout, &mut issues);
    push_anchor_not_read_issue(layout, &mut issues);
    ended_key::push_ended_key_still_adopted_issues(layout, &mut issues);
    push_held_lock_issues(layout, &mut issues);
    // 0.66.0: the cache a writer keeps of what it judged. A damaged one stops nothing; `verify` does not read it. 0.67.0 C1: `doctor --rebuild-caches`
    // removes a damaged file; something prikk did not write at the path is a person's to move.
    match crate::history_gate::damaged_cache_note(layout) {
        Some(crate::history_gate::CacheNote::Damaged(note)) => issues.push(DoctorIssue::info_with(
            "PRIKK-DOCTOR-TRUSTED-HISTORY-CACHE-DAMAGED",
            note,
            advice::remove_the_damaged_history_cache(),
        )),
        Some(crate::history_gate::CacheNote::NotAFile(note)) => {
            issues.push(DoctorIssue::info_with(
                "PRIKK-DOCTOR-TRUSTED-HISTORY-CACHE-DAMAGED",
                note,
                advice::move_what_is_at_the_history_cache_path(),
            ))
        }
        Some(crate::history_gate::CacheNote::NotInspected(note)) => {
            issues.push(DoctorIssue::info_with(
                "PRIKK-DOCTOR-TRUSTED-HISTORY-CACHE-DAMAGED",
                note,
                advice::make_the_history_cache_readable(),
            ))
        }
        None => {}
    }
    match verify_repository(layout) {
        Ok(verification) => {
            // DC-95 Stage 2 Level 1: a stage that failed or could not evaluate is blocking by
            // construction (severity derives from the stage outcome itself, not a per-field decision
            // here) -- this is what preserves `repair_repository`'s refusal gate now that
            // `verify_repository` no longer aborts on the first hard error.
            //
            // 0.50.0 P3c (review v1, G1): when a compacting container's own interior damage is
            // already known (`container_interior_damage`, pushed above, before this loop runs),
            // every stage-incomplete recommendation names its issue code instead of the bare
            // "inspect the failing stage" -- decided by that typed value alone, never by matching
            // this stage's own message text, so an unrelated stage failure (none of these three
            // containers) keeps the plain text unchanged.
            let damaged_container_codes: Vec<&str> = [
                (
                    container_interior_damage.pointer_index.is_some(),
                    "PRIKK-DOCTOR-POINTER-INDEX-INTERIOR-DAMAGE",
                ),
                (
                    container_interior_damage.received_index.is_some(),
                    "PRIKK-DOCTOR-RECEIVED-INDEX-INTERIOR-DAMAGE",
                ),
                (
                    container_interior_damage.trust_policy.is_some(),
                    "PRIKK-DOCTOR-TRUST-POLICY-INTERIOR-DAMAGE",
                ),
                (
                    container_generation_ambiguity.pointer_index.is_some()
                        || container_generation_ambiguity.received_index.is_some()
                        || container_generation_ambiguity.trust_policy.is_some(),
                    "PRIKK-DOCTOR-GENERATION-LOG-AMBIGUOUS",
                ),
            ]
            .into_iter()
            .filter_map(|(present, code)| present.then_some(code))
            .collect();
            let ref_tmp_cause = verification.ref_tmp_non_file.as_ref().map(|entry| {
                crate::way_out::WayOut::RefTmpNonFile {
                    name: entry.name.clone(),
                    removable: entry.removable,
                }
                .sentence()
            });
            let stage_incomplete_recommendation = if let Some(cause) = ref_tmp_cause {
                advice::stage_incomplete_with_cause(&cause)
            } else if damaged_container_codes.is_empty() {
                advice::stage_incomplete_plain()
            } else {
                advice::stage_incomplete_after_resolving(&damaged_container_codes.join(" and "))
            };
            for outcome in &verification.stage_outcomes {
                let message = match &outcome.status {
                    StageStatus::Evaluated => continue,
                    StageStatus::Failed { message } => {
                        format!("verification stage {} failed: {message}", outcome.stage)
                    }
                    StageStatus::NotEvaluated { blocked_by } => {
                        format!(
                            "verification stage {} could not run because stage {blocked_by} did not evaluate",
                            outcome.stage
                        )
                    }
                    StageStatus::Halted { after } => {
                        format!(
                            "verification stage {} was not attempted because stage {after} failed and halted the walk (--stop-on-first-error)",
                            outcome.stage
                        )
                    }
                };
                let issue = DoctorIssue::error_with(
                    "PRIKK-DOCTOR-VERIFY-STAGE-INCOMPLETE",
                    message,
                    stage_incomplete_recommendation.clone(),
                );
                issues.push(match active_session_owning_stage_outcome(outcome) {
                    Some(name) => issue.for_active_session(name),
                    None => issue,
                });
            }
            // DC-95 Stage 2 Level 2: item containment means the `Objects` stage above can be
            // `Evaluated` even when one of its items individually failed -- these two loops are what
            // preserve `repair_repository`'s refusal gate at item granularity, the same way the loop
            // above preserves it at stage granularity.
            for outcome in &verification.object_outcomes {
                if let ObjectItemStatus::Failed { message, kind, .. } = &outcome.status {
                    // 0.56.0 step 3d (A6): a path this version's own path rule refuses (a newer
                    // `prikk` version may have written it) is not damage, so it gets its own code
                    // and advice instead of "preserve and inspect" -- that advice is for real
                    // corruption, and this repository has none.
                    let (code, recommendation) = match kind {
                        prikk_error::DecodeFailureKind::OutsideVersionRule => (
                            "PRIKK-DOCTOR-VERIFY-OBJECT-OUTSIDE-VERSION-RULE",
                            Advice::prose(
                                "no repair is needed: this path is outside what this version of prikk \
                                 accepts, and a newer version of prikk may have written it; read it \
                                 with a newer version of prikk",
                            ),
                        ),
                        // `Corrupt`, and any kind added later: treated as damage, the safe default.
                        _ => (
                            "PRIKK-DOCTOR-VERIFY-OBJECT-INCOMPLETE",
                            Advice::way_out(&crate::way_out::WayOut::StoredObject),
                        ),
                    };
                    issues.push(DoctorIssue::error_with(
                        code,
                        format!(
                            "object {} ({}) failed verification: {message}",
                            outcome.path.display(),
                            outcome.object_type
                        ),
                        recommendation,
                    ));
                }
            }
            for outcome in &verification.block_state_outcomes {
                let (code, message, recommendation) = match &outcome.status {
                    BlockStateStatus::Verified => continue,
                    // 0.57.0 U4: a block nothing reaches whose state this version cannot read. A warning like every
                    // other unreached object, so a repository `received remove` cleaned up is not red over it.
                    BlockStateStatus::UnreachedOutsideVersionRule { message } => {
                        issues.push(DoctorIssue::warning_with(
                            "PRIKK-DOCTOR-VERIFY-BLOCK-STATE-UNREACHED-OUTSIDE-VERSION-RULE",
                            format!(
                                "Block {} state root not verified: {message}; nothing reaches this block",
                                outcome.block_id
                            ),
                            "no repair is needed: nothing reaches this block, so it is not damage and not a \
                             failure; the bytes stay, and no command removes them",
                        ));
                        continue;
                    }
                    // A block that does not replay and that nothing local reaches: a warning. The way out is named only where a received ref reaches it.
                    BlockStateStatus::NotReplayed {
                        message,
                        reached_by,
                    } => {
                        let (said, fix) = match reached_by {
                            NotReplayedReachedBy::Received => (
                                "reached only by a received ref, not trusted, and nothing local reaches it",
                                "no repair is needed: it is received history, not this repository's own, and not a failure; the files of the received branch can still be read, and `verify` says how to forget the ref",
                            ),
                            NotReplayedReachedBy::Nothing => (
                                "nothing reaches it, and nothing local does",
                                "no repair is needed: no ref, tag, queued work or retirement point reaches it, so it is not a failure; the bytes stay, and no command removes them",
                            ),
                        };
                        issues.push(DoctorIssue::warning_with(
                            "PRIKK-DOCTOR-VERIFY-HISTORY-NOT-REPLAYED",
                            format!(
                                "Block {} does not replay: {message}; {said}",
                                outcome.block_id
                            ),
                            fix,
                        ));
                        continue;
                    }
                    // 0.56.0 step 3d (A6): same split as the object loop above -- a path this
                    // version's own path rule refuses is not damage.
                    BlockStateStatus::Failed {
                        message,
                        kind: prikk_error::DecodeFailureKind::OutsideVersionRule,
                        ..
                    } => (
                        "PRIKK-DOCTOR-VERIFY-BLOCK-STATE-OUTSIDE-VERSION-RULE",
                        format!(
                            "Block {} state-root verification failed: {message}",
                            outcome.block_id
                        ),
                        Advice::prose(
                            "no repair is needed: this path is outside what this version of prikk \
                             accepts, and a newer version of prikk may have written it; read it with \
                             a newer version of prikk",
                        ),
                    ),
                    // `Corrupt`, and any kind added later: treated as damage, the safe default.
                    BlockStateStatus::Failed { message, .. } => (
                        "PRIKK-DOCTOR-VERIFY-BLOCK-STATE-INCOMPLETE",
                        format!(
                            "Block {} state-root verification failed: {message}",
                            outcome.block_id
                        ),
                        Advice::way_out(&crate::way_out::WayOut::BlockState),
                    ),
                    BlockStateStatus::NotEvaluated { blocked_by } => (
                        "PRIKK-DOCTOR-VERIFY-BLOCK-STATE-INCOMPLETE",
                        format!(
                            "Block {} state root could not be verified because its state-derivation \
                             parent {blocked_by} did not evaluate",
                            outcome.block_id
                        ),
                        Advice::way_out(&crate::way_out::WayOut::BlockState),
                    ),
                };
                issues.push(DoctorIssue::error_with(code, message, recommendation));
            }
            // DC-95 Stage 2 Level 2 (refs half): same reasoning as the two loops above, one level
            // in for `verify_refs`'s own items -- a single ref's pointer file, log file, or
            // classification failing no longer fails the whole `Refs` stage.
            for outcome in verification
                .pointer_outcomes
                .iter()
                .chain(&verification.log_outcomes)
            {
                if let RefFileStatus::Failed { message } = &outcome.status {
                    issues.push(DoctorIssue::error_with(
                        "PRIKK-DOCTOR-VERIFY-REF-FILE-INCOMPLETE",
                        format!(
                            "ref file {} failed verification: {message}",
                            outcome.path.display()
                        ),
                        Advice::way_out(&crate::way_out::WayOut::RefFile),
                    ));
                }
            }
            for outcome in &verification.ref_item_outcomes {
                if let RefItemStatus::Failed { message } = &outcome.status {
                    issues.push(DoctorIssue::error_with(
                        "PRIKK-DOCTOR-VERIFY-REF-ITEM-INCOMPLETE",
                        format!("ref {} failed verification: {message}", outcome.ref_name),
                        Advice::way_out(&crate::way_out::WayOut::RefFile),
                    ));
                }
            }
            // RFC 102 Stage 2: isolate-and-continue reading means a damaged WAL record no longer
            // fails the whole `WalReplay` stage -- same shape as the two ref loops above, one level
            // in for the WAL's own records.
            // RFC 108 increment 3d: `wal_record_outcomes` is built entirely from `default`'s own
            // replay (`verify.rs`'s single hardcoded `Wal::for_layout(layout, DEFAULT_ACTIVE_NAME)`)
            // -- a damaged record here can only ever be `default`'s, on the same footing as
            // `active_session_owning_stage_outcome`'s reasoning for the stage-outcome loop above.
            for outcome in &verification.wal_record_outcomes {
                if let WalRecordStatus::Failed { message } = &outcome.status {
                    issues.push(
                        DoctorIssue::error_with(
                            "PRIKK-DOCTOR-VERIFY-WAL-RECORD-INCOMPLETE",
                            format!(
                                "WAL record at offset {} failed verification: {message}{}",
                                outcome.offset,
                                sound_after_damage_note(
                                    &verification.wal_record_outcomes,
                                    outcome.offset
                                )
                            ),
                            Advice::way_out(&crate::way_out::WayOut::WalRecord),
                        )
                        .for_active_session(DEFAULT_ACTIVE_NAME),
                    );
                }
            }
            // 0.51.0 step 1 Part B item 1 (020's grade, superseding 0.50.0 step 1 A6 item 1): an
            // acknowledged damaged record is not a tail, so `verification.trailing_partial_wal_bytes`
            // already excludes it (`verify.rs`) -- `--repair-wal-tail` would otherwise truncate the
            // very record the discard verb exists to handle formally (saving it to the recovery log,
            // not merely removing it), which is a dead end, not a second valid way out.
            if verification
                .trailing_partial_wal_bytes
                .is_some_and(|n| n != 0)
            {
                issues.push(
                    DoctorIssue::warning_with(
                        "PRIKK-DOCTOR-WAL-TRAILING-PARTIAL",
                        format!(
                            concat!(
                                "active WAL has {} trailing byte(s) that look like an incomplete ",
                                "final record"
                            ),
                            verification.trailing_partial_wal_bytes.unwrap_or_default()
                        ),
                        advice::repair_wal_tail(),
                    )
                    .for_active_session(DEFAULT_ACTIVE_NAME),
                );
            }
            // 0.57.0 step 0b, 0.64.0 C2: commit-index entries that disagree with their files, as `verify` judges them. One `commit` would trust is an **error**, as `verify`
            // fails on it (`commit-index-divergence`): the file's edit would be left out. So is one that cannot be judged (no baseline), and the message claims no more than that.
            // One it reads again is a warning. Neither blocks a repair (`repair_repository`'s
            // gate passes this code by): the index is a cache and holds no history.
            for divergence in &verification.commit_index_divergences {
                issues.push(DoctorIssue::error_with(
                    COMMIT_INDEX_DIVERGENCE_CODE,
                    format!(
                        "commit-index entry for {} records content hash {}, but the file's \
                         content hashes to {}. Its size, times and identity match the entry: where \
                         the current branch holds the recorded hash, `commit` does not read the file, \
                         and the edit is left out of the commit",
                        divergence.path, divergence.recorded_hash, divergence.actual_hash
                    ),
                    Advice::way_out(&crate::way_out::WayOut::CommitIndex),
                ));
            }
            for divergence in &verification.commit_index_stale_entries {
                issues.push(DoctorIssue::warning_with(
                    COMMIT_INDEX_DIVERGENCE_CODE,
                    format!(
                        "commit-index entry for {} records content hash {}, but the file's \
                         content hashes to {}; `commit` does not rely on it and reads the file again",
                        divergence.path, divergence.recorded_hash, divergence.actual_hash
                    ),
                    Advice::way_out(&crate::way_out::WayOut::CommitIndex),
                ));
            }
            // 0.57.0 step 1c: the worktree's recorded baseline is absent or ignored (empty, unreadable,
            // or naming a Block this repository does not hold), so `commit`'s guard against a worktree
            // that is behind its branch is off until something rewrites it. Shown **only when
            // `prikk branch switch <current branch>` would restore it** -- the same predicate that
            // command uses (`worktree_record_restorable_by_switch`), so the notice never names a
            // command that would write nothing. A worktree that is not clean gets no notice: a warning
            // with nothing to type is noise, and `commit`'s own refusals already cover that state.
            // Costs one worktree scan, and only when the record is already absent or ignored.
            if let Ok(branch) = crate::refs::current_branch(layout) {
                if crate::branch_switch::worktree_record_restorable_by_switch(layout, &branch)
                    .unwrap_or(false)
                {
                    issues.push(DoctorIssue::warning_with(
                        "PRIKK-DOCTOR-WORKTREE-RECORD-IGNORED",
                        format!(
                            ".prikk/worktree.baseline is absent or unreadable, so the check that \
                             refuses a commit onto a worktree that is behind {branch} is off until \
                             the next commit, seal or branch switch rewrites it"
                        ),
                        advice::switch_to_write_the_record(&branch),
                    ));
                }
                // 0.63.0 Series 3d H1: the record is there and old, and the worktree already holds the current branch.
                if let Ok(Some(recorded)) =
                    crate::branch_switch::record_left_behind_the_files(layout, &branch)
                {
                    let (message, recommendation) = advice::record_behind(&branch, &recorded);
                    issues.push(DoctorIssue::warning_with(
                        "PRIKK-DOCTOR-WORKTREE-RECORD-BEHIND",
                        message,
                        recommendation,
                    ));
                }
            }
            // 0.57.0 step 1a (the rule over the class): `doctor` reports every finding `verify` fails
            // on, each with a way out. The five below were silent. Severity follows the owner's
            // split: `warning` for derived or received state that holds no local history, `error`
            // when history (the sealed blocks, or the queue's own record of acknowledged work) is
            // affected -- and an error scoped to the one active session it is about, so it refuses
            // that session's repair and not every other one's.
            for divergence in &verification.lifecycle_cache_divergences {
                issues.push(DoctorIssue::warning_with(
                    "PRIKK-DOCTOR-LIFECYCLE-CACHE-DIVERGENCE",
                    format!(
                        "the lifecycle-state cache (.prikk/cache/lifecycle-state.v1), which claims to \
                         represent block {}, disagrees with an independent replay: {}",
                        divergence.baseline_block_id, divergence.detail
                    ),
                    Advice::way_out(&crate::way_out::WayOut::LifecycleCache),
                ));
            }
            for divergence in &verification.merge_baseline_divergences {
                issues.push(DoctorIssue::error_with(
                    "PRIKK-DOCTOR-MERGE-BASELINE-DIVERGENCE",
                    format!(
                        "merge block {} records baseline {}, which is not a common ancestor of its \
                         parents {} and {}",
                        divergence.block_id,
                        divergence.recorded_baseline,
                        divergence.mainline_parent_id,
                        divergence.secondary_parent_id
                    ),
                    Advice::way_out(&crate::way_out::WayOut::MergeBaseline),
                ));
            }
            for violation in &verification.active_wal_ordering_issues {
                issues.push(
                    DoctorIssue::error_with(
                        "PRIKK-DOCTOR-ACTIVE-WAL-ORDERING",
                        format!(
                            "the active WAL's record {} has sequence {}, not greater than the \
                             preceding sequence {}",
                            violation.index, violation.seq, violation.previous_seq
                        ),
                        Advice::way_out(&crate::way_out::WayOut::WalOrdering),
                    )
                    .for_active_session(DEFAULT_ACTIVE_NAME),
                );
            }
            if verification.has_commit_witness_substituted_earlier_record() {
                issues.push(
                    DoctorIssue::error_with(
                        "PRIKK-DOCTOR-COMMIT-WITNESS-SUBSTITUTED-EARLIER-RECORD",
                        "a record before the last acknowledged one in the active WAL was substituted \
                         for a different one after the fact: the last record is itself sound, but the \
                         chain behind it disagrees with the acknowledgment history's running hash",
                        Advice::way_out(&crate::way_out::substituted_record(
                            verification.substituted_with_nothing_published,
                        )),
                    )
                    .for_active_session(DEFAULT_ACTIVE_NAME),
                );
            }
            for outcome in &verification.received_ref_item_outcomes {
                if let RefItemStatus::Failed { message } = &outcome.status {
                    issues.push(DoctorIssue::warning_with(
                        "PRIKK-DOCTOR-RECEIVED-REF-DAMAGED",
                        format!(
                            "received ref {} failed verification: {message}",
                            outcome.ref_name
                        ),
                        Advice::way_out(&crate::way_out::WayOut::ReceivedRef(
                            outcome.ref_name.clone(),
                        )),
                    ));
                }
            }
            // Handoff 165 Q1b review, the one item for Q2: `PRIKK-TRUST-POLICY-INVALID` is always
            // and only `load_maintainer_trust_policy` failing (`verify/trust.rs`'s own `Publication
            // TrustVerifier`), so when that failure is the trust policy's own ambiguity or damage --
            // already known, pushed above, before this loop runs -- the recommendation names that
            // issue's code instead of "configure trusted MAINTAINER keys," the same G1 pattern
            // `VERIFY-STAGE-INCOMPLETE` already follows. Decided by the typed field, never by
            // matching this issue's own text.
            let trust_policy_cause_code = if container_generation_ambiguity.trust_policy.is_some() {
                Some("PRIKK-DOCTOR-GENERATION-LOG-AMBIGUOUS")
            } else if container_interior_damage.trust_policy.is_some() {
                Some("PRIKK-DOCTOR-TRUST-POLICY-INTERIOR-DAMAGE")
            } else {
                None
            };
            for issue in &verification.publication_trust_issues {
                let recommendation = match trust_policy_cause_code {
                    Some(code) => Advice::prose(format!(
                        "first resolve {code} (above), then re-run verification; doctor will not \
                         auto-trust keys or repair signatures"
                    )),
                    None if issue.is_unsigned() => {
                        Advice::way_out(&crate::way_out::WayOut::PublicationUnsigned)
                    }
                    None if issue.code == "PRIKK-TRUST-PUBLICATION-UNTRUSTED" => {
                        Advice::way_out(&crate::way_out::WayOut::PublicationKeyNotAdopted)
                    }
                    None if issue.code == crate::trust::retired::INVALID_SIGNATURE_CODE => {
                        Advice::way_out(&crate::way_out::WayOut::PublicationSignatureInvalid)
                    }
                    None if issue.code == crate::trust::SIGNED_AFTER_RETIREMENT_CODE => {
                        Advice::way_out(&crate::way_out::WayOut::SignedAfterRetirement)
                    }
                    None if issue.code == crate::trust::retired::POINT_NOT_HELD_CODE => {
                        Advice::way_out(&crate::way_out::WayOut::RetirementPointNotHeld)
                    }
                    None if crate::trust::is_trust_chain_code(issue.code) => {
                        Advice::way_out(&crate::way_out::WayOut::TrustChain)
                    }
                    None if issue.code == crate::trust::TRUST_CHAIN_NEWER_CODE => {
                        Advice::way_out(&crate::way_out::WayOut::TrustChainNewer)
                    }
                    None => Advice::way_out(&crate::way_out::WayOut::PublicationTrust),
                };
                issues.push(DoctorIssue::error_with(
                    issue.code,
                    issue.message.clone(),
                    recommendation,
                ));
            }
            // 0.60.0 J-2b (RFC 172 §3D): the same classification `verify` makes -- received-only history signed by an unadopted key is information.
            for item in &verification.received_unadopted {
                issues.push(DoctorIssue::info_with(
                    item.code,
                    item.message.clone(),
                    "nothing to repair: adopting the key (the owner's act) is the only change, and doctor will not auto-trust keys",
                ));
            }
            // 0.66.0: `verify`'s note, in its own words.
            for item in &verification.closed_branch_set_aside {
                issues.push(DoctorIssue::info_with(
                    item.code,
                    item.message.clone(),
                    "nothing to repair: the record is set aside, still readable",
                ));
            }
            for issue in &verification.signature_envelope_issues {
                issues.push(DoctorIssue::warning_with(
                    issue.code,
                    format!("{}: {}", issue.source, issue.message),
                    "preserve the format-1 bytes for inspection; do not normalize or reuse the envelope for mutation",
                ));
            }
            // Addendum 1 fix 1: I2 applies to `doctor` too -- a connectivity failure `verify` reports
            // must also keep `doctor` from reading clean, the same way every other item-level failure
            // above already does.
            for issue in &verification.connectivity_issues {
                issues.push(
                    DoctorIssue::error_with(
                        "PRIKK-DOCTOR-OBJECT-CONNECTIVITY",
                        format!(
                            "{} {} cannot be read ({}), referenced by {}",
                            issue.object_type,
                            issue.object_id,
                            issue.problem,
                            issue.referencing_work
                        ),
                        Advice::way_out(&crate::way_out::WayOut::Connectivity),
                    )
                    .for_active_session(issue.active_session.clone()),
                );
            }
            // Addendum 1 fix 2: a frame that does not parse is not automatically harmless -- while
            // connectivity above reports a missing or unreadable object of this same container's
            // type, the frame may be holding exactly that object, so it is named rather than the
            // frame being called an unreferenced remnant.
            for append in &verification.object_interrupted_appends {
                let possibly_missing: Vec<_> = verification
                    .connectivity_issues
                    .iter()
                    .filter(|issue| issue.object_type == append.object_type)
                    .collect();
                if possibly_missing.is_empty() {
                    issues.push(DoctorIssue::warning_with(
                        "PRIKK-DOCTOR-OBJECT-INTERRUPTED-APPEND",
                        format!(
                            "object container {:?} has a frame at {} that does not parse ({})",
                            append.object_type,
                            append.path.display(),
                            append.message
                        ),
                        "no repair is required: the container record is made durable before its \
                         index entry, so a frame nothing still needs was never committed (an \
                         interrupted append, and whatever was written after it)",
                    ));
                } else {
                    let missing_ids = possibly_missing
                        .iter()
                        .map(|issue| issue.object_id.to_string())
                        .collect::<Vec<_>>()
                        .join(", ");
                    issues.push(DoctorIssue::warning_with(
                        "PRIKK-DOCTOR-OBJECT-INTERRUPTED-APPEND",
                        format!(
                            "object container {:?} has a frame at {} that does not parse ({}); \
                             connectivity reports {} missing {:?} object(s) ({missing_ids}) that \
                             this frame may hold -- do not treat it as a harmless remnant",
                            append.object_type,
                            append.path.display(),
                            append.message,
                            possibly_missing.len(),
                            append.object_type
                        ),
                        "preserve the repository; the connectivity finding above names what needs \
                         repair, not this frame directly",
                    ));
                }
            }
            // Addendum 1 fix 3: the object index is a pure cache (rule 1), so its own damage is never
            // a failure -- but it must not be silent either.
            if verification
                .trailing_partial_object_index_bytes
                .is_some_and(|n| n != 0)
            {
                issues.push(DoctorIssue::warning_with(
                    "PRIKK-DOCTOR-OBJECT-INDEX-TRAILING-PARTIAL",
                    format!(
                        "object index has {} trailing byte(s) that look like an incomplete final \
                         record",
                        verification
                            .trailing_partial_object_index_bytes
                            .unwrap_or_default()
                    ),
                    advice::rebuild_the_object_index_if_desired("no repair is required: readers already rescan the containers in memory when the index is damaged (rule 1)"),
                ));
            }
            if verification.object_index_interior_damage == Some(true) {
                issues.push(DoctorIssue::warning_with(
                    "PRIKK-DOCTOR-OBJECT-INDEX-INTERIOR-DAMAGE",
                    "object index has an interior record that failed to decode",
                    advice::rebuild_the_object_index_if_desired("no repair is required: readers already rescan the containers in memory when the index is damaged (rule 1)"),
                ));
            }
            if verification
                .trailing_partial_pointer_index_bytes
                .is_some_and(|n| n != 0)
            {
                issues.push(DoctorIssue::warning_with(
                    "PRIKK-DOCTOR-POINTER-INDEX-TRAILING-PARTIAL",
                    format!(
                        "ref pointer index has {} trailing byte(s) that look like an incomplete \
                         final record",
                        verification
                            .trailing_partial_pointer_index_bytes
                            .unwrap_or_default()
                    ),
                    advice::repair_pointer_index_tail(),
                ));
            }
            // RFC 164 Rule B: one Rule-A file's own tail (a warning) or interior damage (an error) --
            // the same split every other framed file above already gets, extended by Rule A to these
            // seven files' own shape.
            for status in &verification.appended_file_tails {
                if status.trailing_partial_bytes != 0 {
                    // Part 7: a stopped publication stands beside the end of the ref log: `--repair-tails` refuses until it is dealt with, so this finding does not
                    // name it. The command the publication's own finding names finishes it, and a completion cuts these bytes.
                    let behind_a_stopped_publication = status.label == "ref log"
                        && verification
                            .ref_publication_issues
                            .iter()
                            .any(|issue| issue.blocking);
                    issues.push(DoctorIssue::warning_with(
                        "PRIKK-DOCTOR-APPENDED-FILE-TRAILING-PARTIAL",
                        format!(
                            "{} has {} trailing byte(s) at offset {} that look like an incomplete \
                             final record",
                            status.label, status.trailing_partial_bytes, status.tail_offset
                        ),
                        if behind_a_stopped_publication {
                            advice::the_stopped_publication_comes_first()
                        } else {
                            advice::repair_appended_file_tails()
                        },
                    ));
                }
                if let Some(message) = &status.interior_damage {
                    // 0.61.0: a damaged record in the trust chain has its own way out, the sound-copy sequence (the same one `PRIKK-TRUST-CHAIN-BROKEN` names).
                    let way_out = if status.label == "trust chain"
                        && message.contains(crate::trust_chain::UNKNOWN_ACTION)
                    {
                        // 0.69.0 Series 1c: a record kind this prikk does not know is a newer prikk's, not damage: no sound-copy sequence.
                        crate::way_out::WayOut::TrustChainNewer
                    } else if status.label == "trust chain"
                        || status.label == "trust witness"
                        || status.label == "trust anchor"
                    {
                        crate::way_out::WayOut::TrustChain
                    } else if status.label == "unaccepted log"
                        && crate::unaccepted_log::is_contradiction(message)
                    {
                        // 0.73.0: the log is sound for all anyone has said; it is the marker that is wrong, and one command restores it.
                        crate::way_out::WayOut::UnacceptedLogContradictsMarker
                    } else if status.label == "unaccepted log" {
                        // 0.72.0: nothing of the sealed history is damaged; the log has a way out of its own.
                        crate::way_out::WayOut::UnacceptedLog
                    } else {
                        crate::way_out::WayOut::AppendedFileInterior
                    };
                    issues.push(DoctorIssue::error_with(
                        "PRIKK-DOCTOR-APPENDED-FILE-INTERIOR-DAMAGE",
                        format!("{}: {message}", status.label),
                        Advice::way_out(&way_out),
                    ));
                }
            }
            // 0.50.0 step 1 Part E2: a compacting container's generation log names no live slot, but
            // content deduced it anyway -- every ordinary reader and writer already resolve this
            // silently, so this is the only place it stays visible until `compact` records it.
            for note in &verification.generation_log_deductions {
                // Handoff 165 Q2b (H1 ruling item 2): `compact --pointer-index` refuses outright
                // in this state now (it has a real way out that needs no save at all), so this
                // names the rebuild instead of a command that would just refuse. The received
                // index and the trust policy container now save the slot the compaction is about
                // to overwrite, plus the generation log, as one recovery run first -- the
                // recommendation says so, so running it reads as safe rather than as one more
                // guess.
                let recommendation = if note.compact_flag == "--pointer-index" {
                    advice::rebuild_the_pointer_index_instead_of_compact()
                } else {
                    advice::record_the_deduced_slot(note.compact_flag)
                };
                issues.push(DoctorIssue::warning_with(
                    "PRIKK-DOCTOR-GENERATION-LOG-DEDUCED",
                    format!(
                        "{}'s generation log names no live slot; slot {} was deduced from the \
                         entries ({})",
                        note.container_label, note.deduced_slot, note.reason
                    ),
                    recommendation,
                ));
            }
            // 0.51.0 step 1 Part B item 4 (021's grade): a compaction cut short left a torn tail on
            // its own retired slot -- the live slot and the generation log are both sound, so
            // nothing is at risk and no reader uses this slot yet, but nothing else reports it. The
            // next ordinary compaction overwrites it (truncate-then-append, the same as any other
            // run), so that is the way out named here, not a repair verb.
            for note in &verification.retired_slot_tails {
                issues.push(DoctorIssue::warning_with(
                    "PRIKK-DOCTOR-RETIRED-SLOT-TAIL",
                    format!(
                        "{}'s retired slot has an incomplete tail at byte offset {} ({} byte(s)) \
                         left by a compaction that was cut short",
                        note.container_label, note.tail_offset, note.trailing_partial_bytes
                    ),
                    advice::the_next_compaction_overwrites(note.compact_flag),
                ));
            }
            // RFC 164 Addendum 1 (N7): an object container's own short tail, reported (never
            // repaired -- Rule B only makes these report, per the review's ruling).
            for status in &verification.object_container_tails {
                if status.trailing_partial_bytes != 0 {
                    // 0.73.0: **where nothing of this type is missing**, the short end is a stopped command's write (the container record is made durable before its index entry, so nothing needed was
                    // ever committed through it): there is nothing to repair, and the way on is to run the stopped command again. Where connectivity reports a missing object of the type, the frame may
                    // hold it, and the connectivity finding is what is read.
                    let nothing_missing = !verification
                        .connectivity_issues
                        .iter()
                        .any(|issue| issue.object_type == status.object_type);
                    issues.push(DoctorIssue::warning_with(
                        "PRIKK-DOCTOR-OBJECT-CONTAINER-TRAILING-PARTIAL",
                        format!(
                            "{} container has {} trailing byte(s) that look like an incomplete final record",
                            status.object_type, status.trailing_partial_bytes
                        ),
                        if nothing_missing {
                            "nothing to repair: it is the end of a command that was stopped while it wrote, and nothing needed is missing; run the stopped command again"
                        } else {
                            "no automated repair; the connectivity finding above reports an object of this kind that is missing, which this frame may be holding"
                        },
                    ));
                }
            }
            // RFC 164 Rule E: a stored object's own dangling reference, when the object making it
            // is not itself reachable from committed state -- never repaired or removed in 0.49.0.
            for remnant in &verification.unreferenced_remnants {
                issues.push(DoctorIssue::warning_with(
                    "PRIKK-DOCTOR-UNREFERENCED-REMNANT",
                    // RFC 165 R6: the same canonical form `verify.rs::ensure_object_exists` already
                    // uses for a missing reference -- `missing_role` already names what kind of thing
                    // is missing ("parent block", "block patch", …), so the owner/missing object
                    // types this used to print separately added nothing a reader couldn't already
                    // get from the role.
                    format!(
                        "object {} references missing {role} {}",
                        remnant.owner_object_id,
                        remnant.missing_object_id,
                        role = remnant.missing_role
                    ),
                    "re-run the import if you still have the bundle; otherwise it is harmless",
                ));
            }
            // 0.54.0 B1 (RFC 164 Rule E, applied to the object itself): a stored Block or RefState
            // that nothing in committed state reaches never has its publication trust checked --
            // never repaired or removed, the bytes stay, mirroring unreferenced_remnants's own
            // mapping immediately above for the sibling consumption site. 0.56.0 step 3h (#9)
            // widens `unreached_objects` itself to `Patch` and `Blob` too (a rolled-back or
            // `received remove`d patch, a claimless accepted patch, or a refused/crashed import's
            // leftover objects); this loop needed no change at all to pick them up -- it already
            // formats `object_type`/`object_id` generically, with no type-specific branch. The
            // message's own "its publication trust was not checked" reads literally true for a
            // Patch/Blob too -- but a blob `prikk uncommit` leaves behind made that sentence read as
            // a check that was skipped, so since 0.57.0 step 3 (S5b) a Patch or a Blob says there is no
            // publication trust to check, and a Block or RefState keeps the old sentence.
            // 0.57.0 U3: a format-6 or format-7 repository that holds a non-ASCII path (the 0.55.0 hole): one warning,
            // never an error, naming the first path and `prikk format upgrade` (the same sentence `verify` prints).
            // 0.57.0 U3b: a sealed block whose paths collide under this version's rule: valid history, one warning per pair.
            for collision in &verification.sealed_path_collisions {
                issues.push(DoctorIssue::warning_with(
                    "PRIKK-DOCTOR-SEALED-PATH-COLLISION",
                    collision.warning(),
                    advice::rename_one_of_the_paths(),
                ));
            }
            if let Some(first) = verification.non_ascii_paths_in_old_format.first() {
                issues.push(DoctorIssue::warning_with(
                    "PRIKK-DOCTOR-NON-ASCII-PATH-IN-OLD-FORMAT",
                    first.warning(verification.non_ascii_paths_in_old_format.len()),
                    advice::upgrade_the_format(),
                ));
            }
            // 0.57.0 S5d: a Patch or a Blob that nothing reaches (published under no seal, so no trust to check) is one count, not a
            // warning each; a Block or a RefState keeps its own warning.
            if let Some(content) =
                crate::verify::UnreachedContent::of(&verification.unreached_objects)
            {
                issues.push(DoctorIssue::info_with(
                    "PRIKK-DOCTOR-UNREACHED-CONTENT",
                    content.sentence(),
                    "nothing to do; the bytes stay, and no command removes them",
                ));
            }
            // 0.59.0 RS2e: withheld beside a writer that holds the active lock (the in-flight finding below says so).
            for unreached in verification.unreached_objects.iter().filter(|object| {
                !verification.unreached_withheld
                    && !crate::verify::UnreachedContent::counts(object.object_type)
            }) {
                issues.push(DoctorIssue::warning_with(
                    "PRIKK-DOCTOR-UNREACHED-OBJECT",
                    format!(
                        "{} {} is reached by nothing in this repository; its publication trust was not checked",
                        unreached.object_type, unreached.object_id,
                    ),
                    "the bytes stay; no command removes them",
                ));
            }
            // 0.61.0 Series 1 part 4: the temporary files of an atomic replace, one issue per kind (the retired object-temp issue is gone).
            if !verification.temp_files.stale.is_empty() {
                issues.push(DoctorIssue::warning_with(
                    "PRIKK-DOCTOR-STALE-TEMP-FILES",
                    format!(
                        "{} temporary file(s) remain whose writer is gone",
                        verification.temp_files.stale.len()
                    ),
                    Advice::way_out(&crate::way_out::WayOut::StaleTemps),
                ));
            }
            if !verification.temp_files.unjudgeable.is_empty() {
                issues.push(DoctorIssue::warning_with(
                    "PRIKK-DOCTOR-UNJUDGEABLE-TEMP-FILES",
                    format!(
                        "{} temporary file(s) remain whose writer cannot be judged",
                        verification.temp_files.unjudgeable.len()
                    ),
                    Advice::way_out(&crate::way_out::WayOut::UnjudgeableTemps),
                ));
            }
            for issue in &verification.ref_publication_issues {
                // RFC 165 R4: a completable lead (`POINTER-LEADS-LOG`) now names `ref complete`
                // directly, since `verify`'s own `require_retained_evidence` only keeps that code
                // when `ref_completion::plan_ref_completion` agrees the lead is completable -- "the
                // same table" the handoff requires. `LEGACY-LOG-LEADS` is confirmed dead (format-1
                // only, never pushed by `classify_ref_state`) and stays grouped with the unrelated
                // `ACTIVE-CLEANUP-PENDING` rather than being reworked for a case that cannot occur.
                // `DIVERGENCE`'s own text still does not name the rebuild (`prikk doctor
                // --rebuild-pointer-index`): the rebuild re-derives the pointer index from the ref
                // log, and a divergence is a conflict in the ref log itself -- the rebuild would
                // only reproduce it, not resolve it.
                let recommendation = Advice::way_out(&crate::way_out::for_ref_issue(issue));
                let doctor_issue = if issue.blocking {
                    DoctorIssue::error_with(issue.code, issue.message.clone(), recommendation)
                } else if issue.code == crate::refs::in_flight::IN_FLIGHT_CODE {
                    // 0.58.0 F2: a publication still running is information, not a finding to act on.
                    DoctorIssue::info_with(issue.code, issue.message.clone(), recommendation)
                } else {
                    DoctorIssue::warning_with(issue.code, issue.message.clone(), recommendation)
                };
                issues.push(doctor_issue);
            }
            add_active_wal_metadata_issues(&verification, &mut issues);
            add_commit_witness_issues(&verification, &mut issues);
            // 0.51.0 step 1 Part B item 2 (020's grade): decided last, over every issue this call
            // pushed (before and after `verify_repository` ran), not first and unconditionally --
            // "scan completed" must not print beside a stage that failed or an error-severity
            // finding, both equally.
            if !verification.has_stage_failure()
                && !issues
                    .iter()
                    .any(|issue| issue.severity == DoctorSeverity::Error)
            {
                issues.push(DoctorIssue::info_with(
                    "PRIKK-DOCTOR-VERIFY-OK",
                    "repository structural verification scan completed",
                    "review the remaining diagnostics before deciding whether action is required",
                ));
            }
            put_the_stopped_import_first(layout, &mut issues);
            DoctorReport {
                verification: Some(verification),
                issues,
            }
        }
        Err(error) => {
            issues.push(issue_for_verification_error(error));
            DoctorReport {
                verification: None,
                issues,
            }
        }
    }
}

/// **Where an archive import's journal is present, its finding is printed first, and a finding whose way out is a command that takes the active lock says the import comes first, then its command**
/// (0.73.0, round 2 item 3.1). Every writer refuses while the journal is, so a command named first (`branch switch`, `--repair-index`, `--repair-pointer-index-tail`) would be refused. The decision of
/// *what takes the lock* is one function, [`crate::foundation::import_journal_marker::names_a_writer`]; a finding whose way out is not a writer, or is `--repair-tails`, `--remove-stale-temps` or
/// `--cancel-import`, stays as it is. Its typed repair becomes a person's decision (the import is not a command a machine picks), as the ref-lead's does.
fn put_the_stopped_import_first(layout: &RepositoryLayout, issues: &mut [DoctorIssue]) {
    for issue in issues.iter_mut() {
        if issue.code == "PRIKK-DOCTOR-INTERRUPTED-IMPORT" {
            continue;
        }
        if let Some(said) = crate::foundation::import_journal_marker::after_the_stopped_import(
            layout,
            &issue.recommendation,
        ) {
            issue.recommendation = said;
            issue.repair = Some(crate::way_out::WayOutRepair::of(
                crate::way_out::RepairAction::Manual,
            ));
        }
    }
    // stable: the import's finding to the front, the rest in the order they were found
    issues.sort_by_key(|issue| issue.code != "PRIKK-DOCTOR-INTERRUPTED-IMPORT");
}

fn empty_wal_repair() -> WalRepair {
    WalRepair {
        preserved_records: 0,
        truncated_bytes: 0,
        preserved_patch_ids: Vec::new(),
        recovery: None,
        complete_records_removed: 0,
    }
}

/// Rebuild the object index from the containers and install it atomically —
/// `prikk doctor --repair-index`.
///
/// RFC 102's repair round. Separate from [`repair_repository`] rather than a third
/// `DoctorRepairOptions` flag: that function's whole body is per-active-session WAL work, taking one
/// `ActiveLock` at a time, and an index rebuild shares none of it — it touches no active session, no
/// WAL, and no ref. Folding it in would mean one report type describing two unrelated repairs and an
/// exit rule ("every skip is a failure") that was reasoned about for WAL tails only.
///
/// Reads and writes the index only. The containers are the source of truth here and are never
/// touched, which is asserted by test rather than merely intended.
///
/// **Holds [`LockableContainer::ObjectStore`] for the whole repair.** A repair is a *writer* to
/// `index.container` like any other, and the first version of this verb took no lock — measured
/// afterwards, forty `doctor --repair-index` runs launched beside forty `tag create` runs left
/// `verify` failing in four rounds of six: the repair scans, a concurrent writer appends, and the
/// repair then installs a rebuilt index that predates the append, discarding it. Acquired before the
/// first read, so the scan and the install are one exclusive region — a lock taken only around the
/// install would still write a stale scan.
///
/// Acquired here rather than in `foundation::index`, for the same reason
/// `append_object_under_lock` sits in `object_store.rs`: `foundation` is the bottom layer and must
/// not reach `crate::lock`. Nothing else is acquired while it is held, so it stays a leaf.
///
/// Three consequences, all of them ordinary lock behaviour and none of them silent:
///
/// - a writer (`commit`, `seal`, `tag create`, …) arriving during a repair is refused with
///   `lock conflict`;
/// - a repair arriving during a write is refused the same way;
/// - a stale `objects.lock` — left by a failed acquisition, see `concurrency-locking.md` — refuses
///   the repair with the message naming `prikk unlock`, which is the one case where the operator
///   must act before the repair can run.
///
/// The second element is the recovery-log entry holding any lost ids (RFC 162 rule 2, RFC 168 §3.1), `None` when none were lost.
pub fn repair_object_index(
    layout: &RepositoryLayout,
) -> Result<(
    crate::foundation::index::IndexRepairReport,
    Option<crate::recovery_log::RecoveryRef>,
)> {
    layout.require_current_format()?;
    let _run = crate::recovery_log::begin_run();
    let _object_store_lock = acquire_container_locks(layout, &[LockableContainer::ObjectStore])?;
    crate::foundation::index::repair_index_from_containers(layout, |lost| {
        crate::recovery_log::save_lost_ids(layout, lost)
    })
}

/// Safely truncate an incomplete trailing pointer-index record, if one exists —
/// `prikk doctor --repair-pointer-index-tail` (RFC 162 rule 3).
///
/// Separate from [`repair_repository`] for the same reason [`repair_object_index`] is: this touches no
/// active session, no WAL, and no object container -- only the ref-pointer-index container, under its
/// own lock. **Holds [`LockableContainer::RefPointerIndex`] for the whole repair**, matching
/// `compact_ref_pointer_index`'s own lock discipline (`compact.rs`): the read (to compute the tail) and
/// the write (to truncate it) are one exclusive region, so a concurrent publish cannot append between
/// them.
pub fn repair_pointer_index_tail(
    layout: &RepositoryLayout,
) -> Result<crate::refs::PointerIndexRepair> {
    layout.require_current_format()?;
    let _pointer_index_lock =
        acquire_container_locks(layout, &[LockableContainer::RefPointerIndex])?;
    crate::refs::truncate_pointer_index_trailing_partial(layout)
}

/// Run an explicitly requested, narrow repair action, now per-active-session (RFC 108 §D3.3,
/// increment 3d).
///
/// **§3.2's gate**: `before`'s issues are partitioned by `active_session`. Any `Error` with
/// `active_session: None` is repository-wide (a required directory missing, sealed-history/object/
/// ref verification, an incomplete publication) and refuses the **whole** run outright, exactly as
/// every refusal did before this increment -- proceeding over genuine repository-wide damage would
/// be a worse bug than the one this increment fixes (§4). An `Error` with `active_session:
/// Some(name)` refuses only *that* active session's own repair; every other eligible active session
/// is still attempted.
///
/// **§3.3's per-active pass**: iterates `RepositoryLayout::active_session_names` (already sorted,
/// so the order is deterministic), acquiring **one** active session's lock at a time and releasing
/// it (via `ActiveLock`'s own `Drop`) before moving to the next -- never two at once (§2.1: holding
/// N locks simultaneously reintroduces exactly the coupling this increment removes, and the
/// requirement is symmetric, so `default` is looped like every other name rather than
/// pre-acquired specially). A lock that cannot be acquired, or a repair action that itself fails
/// (e.g. `truncate_trailing_partial`'s own refusal on a damaged record, §4 -- unweakened, just no
/// longer able to fail the whole run) is recorded as `Skipped` with the reason, never propagated:
/// "nothing could be repaired" must never be the answer because one active session is busy or
/// broken (§2.1).
pub fn repair_repository(
    layout: &RepositoryLayout,
    options: DoctorRepairOptions,
) -> Result<DoctorRepairReport> {
    layout.require_current_format()?;
    if options.reconstruct_main_ref {
        return Err(PrikkError::Integrity(
            "--repair-main-ref has no implemented repair; doctor cannot reconstruct a missing \
             heads/main ref"
                .to_string(),
        ));
    }
    crate::refs::ensure_no_incomplete_publication(layout).map_err(|error| {
        crate::ref_completion::refine_incomplete_publication(layout, error, None)
    })?;
    let before = doctor_repository(layout);
    if before.issues.iter().any(|issue| {
        issue.severity == DoctorSeverity::Error
                && issue.active_session.is_none()
                // A cache entry is no reason to refuse a repair of the repository.
                && issue.code != COMMIT_INDEX_DIVERGENCE_CODE
    }) {
        // RFC 108 increment 3b's message correction still applies (this may be a doctor-level
        // check, not a `verify` finding) -- now also naming that a *repository-wide* issue is what
        // refused everything, since increment 3d gives an active-scoped issue a narrower gate.
        return Err(PrikkError::Integrity(
            "doctor repair refused because the repository has a repository-wide issue; see `prikk \
             doctor`'s own issue list for which check reported it -- not necessarily a `verify` \
             finding, and not scoped to any one active session"
                .to_string(),
        ));
    }

    let mut active_repairs = Vec::new();
    for name in layout.active_session_names()? {
        if let Some(reason) = before.issues.iter().find_map(|issue| {
            (issue.severity == DoctorSeverity::Error
                && issue.active_session.as_deref() == Some(name.as_os_str()))
            .then(|| {
                format!(
                    "this active session has its own blocking issue: {}",
                    issue.message
                )
            })
        }) {
            active_repairs.push(ActiveSessionRepairOutcome {
                active_session: name,
                status: ActiveSessionRepairStatus::Skipped { reason },
            });
            continue;
        }
        // RFC 155 Part I-A: `repair_repository` is one of doctor's own recovery verbs -- runs even
        // while an archive import's journal is present (`ActiveLock::
        // acquire_for_write_allowing_import_journal`'s own doc comment enumerates this call site).
        let lock = match ActiveLock::acquire_for_write_allowing_import_journal(layout, &name) {
            Ok(lock) => lock,
            Err(error) => {
                active_repairs.push(ActiveSessionRepairOutcome {
                    active_session: name,
                    status: ActiveSessionRepairStatus::Skipped {
                        reason: format!("could not acquire its active-session lock: {error}"),
                    },
                });
                continue;
            }
        };
        let repair_result = if options.truncate_wal_tail {
            Wal::for_layout(layout, &name).truncate_trailing_partial()
        } else {
            Ok(empty_wal_repair())
        };
        drop(lock);
        active_repairs.push(ActiveSessionRepairOutcome {
            active_session: name,
            status: match repair_result {
                Ok(wal_repair) => ActiveSessionRepairStatus::Repaired(wal_repair),
                Err(error) => ActiveSessionRepairStatus::Skipped {
                    reason: format!("repair attempt failed: {error}"),
                },
            },
        });
    }

    // `wal_repair` keeps its exact prior type and meaning (`default`'s own outcome) -- see its own
    // doc comment on `DoctorRepairReport` for what a zero here does and does not prove now that
    // `Ok` is reachable even when `default` itself was skipped.
    let wal_repair = active_repairs
        .iter()
        .find(|outcome| outcome.active_session.to_str() == Some(DEFAULT_ACTIVE_NAME))
        .map(|outcome| match &outcome.status {
            ActiveSessionRepairStatus::Repaired(wal_repair) => wal_repair.clone(),
            ActiveSessionRepairStatus::Skipped { .. } => empty_wal_repair(),
        })
        .unwrap_or_else(empty_wal_repair);

    let after = doctor_repository(layout);
    Ok(DoctorRepairReport {
        before,
        wal_repair,
        active_repairs,
        after,
    })
}

fn add_active_wal_metadata_issues(
    verification: &RepositoryVerification,
    issues: &mut Vec<DoctorIssue>,
) {
    // `None` (the active-WAL-metadata stage did not evaluate) is already surfaced, more precisely, by
    // the stage-outcome loop above this function's own call site.
    let Some(status) = &verification.active_wal_metadata_status else {
        return;
    };
    // RFC 108 increment 3d, §2.2: these are exactly as active-scoped as the non-default issues
    // above -- only their code names differ, for historical reasons (they predate this arc). Same
    // code, same severity, same message as before this increment (§4) -- only `.for_active_session`
    // is new, so `repair_repository`'s new per-active gate treats a `default`-only metadata problem
    // as `default`'s own, not repository-wide.
    match status {
        ActiveWalMetadataStatus::MissingForNonEmptyWal => issues.push(
            DoctorIssue::error_with(
                "PRIKK-DOCTOR-ACTIVE-REF-METADATA-MISSING",
                "active WAL has records but active ref metadata is missing",
                Advice::way_out(&crate::way_out::WayOut::ActiveMetadata),
            )
            .for_active_session(DEFAULT_ACTIVE_NAME),
        ),
        ActiveWalMetadataStatus::InvalidForNonEmptyWal { reason } => {
            issues.push(
                DoctorIssue::error_with(
                    "PRIKK-DOCTOR-ACTIVE-REF-METADATA-MALFORMED",
                    format!(
                        "active WAL has records but active ref metadata is malformed: {reason}"
                    ),
                    Advice::way_out(&crate::way_out::WayOut::ActiveMetadata),
                )
                .for_active_session(DEFAULT_ACTIVE_NAME),
            );
        }
        ActiveWalMetadataStatus::ValidForEmptyWal { ref_name } => issues.push(
            // 0.58.0 step 0b: information, not a warning -- nothing is wrong and nothing needs doing; the next `prikk commit`
            // replaces it (measured).
            DoctorIssue::info_with(
                "PRIKK-DOCTOR-ACTIVE-REF-METADATA-DEBRIS",
                format!("active WAL is empty but stale ref metadata remains for {ref_name}"),
                advice::the_next_commit_replaces_it(),
            )
            .for_active_session(DEFAULT_ACTIVE_NAME),
        ),
        ActiveWalMetadataStatus::InvalidForEmptyWal { reason } => issues.push(
            DoctorIssue::info_with(
                "PRIKK-DOCTOR-ACTIVE-REF-METADATA-MALFORMED-DEBRIS",
                format!("active WAL is empty but malformed ref metadata remains: {reason}"),
                advice::the_next_commit_replaces_it(),
            )
            .for_active_session(DEFAULT_ACTIVE_NAME),
        ),
        ActiveWalMetadataStatus::MissingForEmptyWal
        | ActiveWalMetadataStatus::ValidForNonEmptyWal { .. } => {}
    }
}

/// RFC 166 D3/D6, round 1: rows 4, 5, 6, 7 and 9 of §5 name no recovery verb yet
/// (`--discard-damaged-commits`/`--restore-queue-target` are round 2, D5) -- each recommendation says
/// only that the commit was acknowledged and cannot be removed as a crash leftover, never a verb that
/// does not exist. Row 8 is the one warning, rebuilt by `--repair-tails` (§13 item 5). Rows `NoWitness`,
/// `Healthy`, `Pending` and `CrashTail` push nothing -- `NoWitness` is 0.48.0's own unchanged rule 3
/// (never worse, C2), and the other three are the ordinary, unremarkable cases the verdict table's own
/// "0" column names.
fn add_commit_witness_issues(verification: &RepositoryVerification, issues: &mut Vec<DoctorIssue>) {
    // `None` (the stage did not evaluate) is already surfaced, more precisely, by the stage-outcome
    // loop above this function's own call site -- same reasoning as `add_active_wal_metadata_issues`.
    let Some(verdict) = &verification.commit_witness_verdict else {
        return;
    };
    match verdict {
        // RFC 166 §13 item 16: a stale witness (a drain an older binary's own seal left behind,
        // connectivity-confirmed) is silent in `status` -- same as a genuinely absent one -- but
        // `doctor` alone notes it, since the next commit or `--repair-tails` replaces it.
        Verdict::NoWitness { stale: true, .. } => issues.push(
            DoctorIssue::info_with(
                "PRIKK-DOCTOR-COMMIT-WITNESS-STALE",
                "this session's own acknowledgment history is stale (an older binary's own seal \
                 drained the queue it covered)",
                advice::the_next_commit_or_repair_tails_replaces_it(),
            )
            .for_active_session(DEFAULT_ACTIVE_NAME),
        ),
        Verdict::NoWitness { stale: false, .. }
        | Verdict::Healthy { .. }
        | Verdict::Pending { .. }
        | Verdict::CrashTail { .. } => {}
        Verdict::AcknowledgedDamage { witnessed_seq } => issues.push(
            DoctorIssue::error_with(
                "PRIKK-DOCTOR-COMMIT-WITNESS-ACKNOWLEDGED-DAMAGE",
                format!("a queued commit you were told had succeeded (sequence {witnessed_seq}) is damaged"),
                Advice::way_out(&crate::way_out::WayOut::AcknowledgedCommit),
            )
            .for_active_session(DEFAULT_ACTIVE_NAME),
        ),
        Verdict::AcknowledgedLoss { witnessed_seq } => issues.push(
            DoctorIssue::error_with(
                "PRIKK-DOCTOR-COMMIT-WITNESS-ACKNOWLEDGED-LOSS",
                format!("a queued commit you were told had succeeded (sequence {witnessed_seq}) is no longer present at all"),
                Advice::way_out(&crate::way_out::WayOut::AcknowledgedCommit),
            )
            .for_active_session(DEFAULT_ACTIVE_NAME),
        ),
        Verdict::SubstitutedRecord { witnessed_seq, .. } => issues.push(
            DoctorIssue::error_with(
                "PRIKK-DOCTOR-COMMIT-WITNESS-SUBSTITUTED-RECORD",
                format!("sequence {witnessed_seq} does not match the queued commit you were told had succeeded"),
                Advice::way_out(&crate::way_out::substituted_record(verification.substituted_with_nothing_published)),
            )
            .for_active_session(DEFAULT_ACTIVE_NAME),
        ),
        Verdict::UnknownWithDamagedWitness => issues.push(
            DoctorIssue::error_with(
                "PRIKK-DOCTOR-COMMIT-WITNESS-UNKNOWN",
                "the queue has an unexplained tail, and this session's own acknowledgment history is unreadable, so the tail cannot be shown to be a crash leftover",
                Advice::way_out(&crate::way_out::WayOut::AcknowledgedCommit),
            )
            .for_active_session(DEFAULT_ACTIVE_NAME),
        ),
        Verdict::WitnessDamaged => issues.push(
            DoctorIssue::warning_with(
                "PRIKK-DOCTOR-COMMIT-WITNESS-DAMAGED",
                "this session's own acknowledgment history is unreadable, but the active WAL it covers is wholly sound",
                advice::rebuild_the_acknowledgment_history(),
            )
            .for_active_session(DEFAULT_ACTIVE_NAME),
        ),
        // D6's mismatch case only: when ownership is missing or malformed outright (not merely
        // disagreeing with the witness), `add_active_wal_metadata_issues` above already reports it,
        // precisely, as `ACTIVE-REF-METADATA-MISSING`/`MALFORMED` -- a second, less specific code for
        // the exact same root cause would be two independently derived answers to one question, the
        // defect class `classify`/`VERDICT_CONDITIONS` exist to remove, not add. This fires only when
        // ownership is validly present (`ValidForNonEmptyWal`) and still disagrees with the witness --
        // the one case `add_active_wal_metadata_issues` has no way to see at all.
        Verdict::OwnershipMissing => {
            if matches!(
                verification.active_wal_metadata_status,
                Some(ActiveWalMetadataStatus::ValidForNonEmptyWal { .. })
            ) {
                issues.push(
                    DoctorIssue::error_with(
                        "PRIKK-DOCTOR-COMMIT-WITNESS-OWNERSHIP-MISSING",
                        "the active ref metadata names an owner this session's own acknowledgment \
                         history does not recognize as its own",
                        Advice::way_out(&crate::way_out::WayOut::OwnershipMismatch),
                    )
                    .for_active_session(DEFAULT_ACTIVE_NAME),
                );
            }
        }
    }
}

/// `; N sound record(s) follow it and are intact; --repair-wal-tail will not touch them` -- what a damaged WAL record leaves standing,
/// so the operator sees that the repair verb (which truncates only a torn tail) is not the answer (RFC 160 F3).
fn sound_after_damage_note(outcomes: &[crate::wal::WalRecordOutcome], offset: usize) -> String {
    let sound_after = outcomes
        .iter()
        .filter(|outcome| {
            outcome.offset > offset && matches!(outcome.status, WalRecordStatus::Evaluated)
        })
        .count();
    if sound_after == 0 {
        return String::new();
    }
    format!(
        "; {sound_after} sound record(s) follow it and are intact, and `--repair-wal-tail` (which truncates only a torn tail) will not touch them"
    )
}

fn issue_for_verification_error(error: PrikkError) -> DoctorIssue {
    DoctorIssue::error_with(
        "PRIKK-DOCTOR-VERIFY-ERROR",
        format!("repository verification failed: {error}"),
        "do not run seal or publish operations; preserve the repository and inspect the \
         failing path before attempting repair",
    )
}

#[cfg(test)]
mod tests;

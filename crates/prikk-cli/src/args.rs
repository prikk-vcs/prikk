//! CLI argument parsing helpers.

use std::path::PathBuf;

use prikk_store::DEFAULT_HISTORY_LIMIT;

use crate::arg_scan::{SetOnce, flag_value, mark_seen, unknown_argument};
use crate::commands::CliError;

mod checkout;
mod merge_evidence;
mod merge_execute;

pub(crate) use checkout::{CheckoutMode, parse_checkout_args};
pub(crate) use merge_evidence::{
    MergeEvidenceTargetArg, parse_merge_evidence_args, parse_merge_plan_args,
};
pub(crate) use merge_execute::{MergeExecuteArgs, parse_merge_execute_args};

/// Parsed commit command arguments.
pub(crate) struct CommitArgs {
    /// Commit message.
    pub(crate) message: String,
    /// Baseline ref for worktree commits; `None` resolves to the current branch (RFC 151).
    pub(crate) ref_name: Option<String>,
    /// Compatibility flag retained for text edit generation.
    pub(crate) text_edits: bool,
}

/// Parsed log command arguments.
pub(crate) struct LogArgs {
    /// Repository root.
    pub(crate) root: PathBuf,
    /// Ref to inspect; `None` resolves to the current branch (RFC 151).
    pub(crate) ref_name: Option<String>,
    /// Maximum entries to display.
    pub(crate) limit: usize,
    /// RFC 146: `true` for `--format json` (`log-report-v1`).
    pub(crate) format_json: bool,
    /// 0.60.0 J-2c: `--paths`, each listed block's operations (kind and paths, no content).
    pub(crate) paths: bool,
    /// 0.60.0 J-2d: `--after <block-id>`, the blocks after that one, up to the ref's tip.
    pub(crate) after: Option<prikk_object::ObjectId>,
    /// 0.73.0: `--positions`, the states the ref held (what `log` listed before 0.73.0; `log-report-v1`), not the history.
    pub(crate) positions: bool,
}

/// Parsed inverse-plan command arguments.
pub(crate) struct InversePlanArgs {
    /// Repository root.
    pub(crate) root: PathBuf,
    /// Ref to inspect; `None` resolves to the current branch (RFC 151).
    pub(crate) ref_name: Option<String>,
}

/// Parsed rollback-preview command arguments.
pub(crate) struct RollbackPreviewArgs {
    /// Repository root.
    pub(crate) root: PathBuf,
    /// Ref to inspect; `None` resolves to the current branch (RFC 151).
    pub(crate) ref_name: Option<String>,
}

/// Parsed rollback-draft command arguments.
pub(crate) struct RollbackDraftArgs {
    /// Repository root.
    pub(crate) root: PathBuf,
    /// Ref to inspect; `None` resolves to the current branch (RFC 151).
    pub(crate) ref_name: Option<String>,
    /// Rollback draft message.
    pub(crate) message: String,
}

/// Parsed rollback-draft-verify command arguments.
pub(crate) struct RollbackDraftVerifyArgs {
    /// Repository root.
    pub(crate) root: PathBuf,
    /// Ref to inspect; `None` resolves to the current branch (RFC 151).
    pub(crate) ref_name: Option<String>,
}

/// **The one check of a point argument** (0.60.0 J-1c; RFC 153 §2, RFC 174 §3.6): a point is a ref name (`heads/…`, `tags/…`, `remotes/…`) or a bare block
/// id, and nothing else. Anything else is a **usage error, exit `2`, nothing on stdout**, in every reader (`log`, `worktree-status`, `diff`, `tree`, `cat`,
/// `extract`, `checkout`); a well-formed point that names nothing is the refusal `point-not-found`, exit `1`. `label` is the command and flag as the
/// message names them (`"tree --ref"`, `"diff --from"`).
pub(crate) fn require_point_argument(
    label: &str,
    value: &str,
) -> std::result::Result<(), CliError> {
    if prikk_store::is_point_name(value) {
        return Ok(());
    }
    Err(CliError::Usage(format!(
        "{label} {value:?} is neither a ref name (heads/…, tags/… or remotes/…) nor a block id (64 lowercase hex characters)"
    )))
}

/// Parsed worktree-status command arguments.
pub(crate) struct WorktreeStatusArgs {
    /// Repository root.
    pub(crate) root: PathBuf,
    /// Ref to use as baseline; `None` resolves to the current branch (RFC 151).
    pub(crate) ref_name: Option<String>,
    /// RFC 144 §4o.3: `true` for `--format json`, the machine-branchable form that carries live
    /// rename declarations as a real field rather than a prose line.
    pub(crate) format_json: bool,
}

/// Parsed doctor command arguments.
pub(crate) struct DoctorArgs {
    /// Repository root.
    pub(crate) root: PathBuf,
    /// 0.60.0 J-3b: `--format json` (`doctor-report-v1`), plain `doctor` only.
    pub(crate) format_json: bool,
    /// Whether to repair incomplete trailing WAL bytes.
    pub(crate) repair_wal_tail: bool,
    /// Whether `--repair-main-ref` was supplied. Always refused -- no repair is implemented.
    pub(crate) repair_main_ref: bool,
    /// Whether to rebuild the object index from the containers (RFC 102's repair round).
    pub(crate) repair_index: bool,
    /// Whether to truncate incomplete trailing pointer-index bytes (RFC 162 rule 3).
    pub(crate) repair_pointer_index_tail: bool,
    /// RFC 164 Rule C: truncate every tail Rule A defines, across every file it covers (the WAL,
    /// the pointer index, and the seven Rule-A files). Mutually exclusive with the other repair
    /// flags -- it already covers what `--repair-wal-tail`/`--repair-pointer-index-tail` do, and
    /// combining it with `--repair-index`/`--repair-main-ref` would let one invocation silently mix
    /// two different repairs' own reports.
    pub(crate) repair_tails: bool,
    /// RFC 165 R5: rebuild the ref-pointer index from the ref log. Mutually exclusive with every
    /// other repair flag -- it is its own, structural, never-trust-filtered operation, not another
    /// member of the tail-repair family.
    pub(crate) rebuild_pointer_index: bool,
    /// 0.57.0 step 0c: rebuild the commit-index cache from the worktree. A cache, so no recovery-log
    /// entry; mutually exclusive with every other repair and recovery flag.
    pub(crate) rebuild_caches: bool,
    /// 0.59.0 step G2d: remove the files left in `refs/tmp` (saving each first). Mutually exclusive with every other repair and recovery flag.
    pub(crate) remove_ref_candidates: bool,
    /// 0.72.0 Series 3 (format 12): the way out of a log of work taken back that is missing or damaged inside: keep it, write a new one that takes back every accepted claim no block holds. Run alone, with `--plan-only` only.
    pub(crate) unaccept_all: bool,
    /// 0.61.0 Series 1 part 4: remove the temporary files whose writer is judged gone (`--force`: and those whose writer cannot be judged). Run alone, with `--plan-only` and `--force` only.
    pub(crate) remove_stale_temps: bool,
    /// `--force`, accepted only with `--remove-stale-temps`.
    pub(crate) force: bool,
    /// RFC 166 D5, §13 item 14: remove acknowledged damage or declare an acknowledged loss (RFC
    /// 166 §5 rows 4, 5 and 7). Mutually exclusive with every other repair flag -- its own write
    /// touches the active WAL and the commit witness, not the ref-pointer index or the Rule-A files.
    pub(crate) discard_damaged_commits: bool,
    /// RFC 166 D5, §13 item 15: give an owned queue its owner back (row 9, or D6's own
    /// ref-name-vs-witness mismatch). `Some(ref)` means `--restore-queue-target --ref <ref>` was
    /// given; the ref always comes from the caller (C2), never from the witness. Mutually exclusive
    /// with every other repair flag.
    pub(crate) restore_queue_target_ref: Option<String>,
    /// RFC 166 §14 item 1: without a witness, override the current-branch rule -- `<ref>` need not
    /// be the current branch, or the current branch could not be resolved at all. Accepted only
    /// alongside `--restore-queue-target`.
    pub(crate) not_current_branch: bool,
    /// RFC 168 §3.2: a recovery-log command (`--recovery-list`, `--recovery-restore`, `--recovery-clear`), run alone.
    pub(crate) recovery: Option<RecoveryCommand>,
    /// RFC 155 Part I-A: `--cancel-import <id> [--plan-only]`. Its own field, not folded into
    /// [`RecoveryCommand`] -- an archive import's journal is not a `recovery_log` entry, even
    /// though cancelling one writes to that same log on its way to truncating back.
    pub(crate) cancel_import: Option<String>,
    /// RFC 165 R5 K1 / RFC 166 D5 K1: print the repair's own plan and write nothing. Shared between
    /// every repair verb that has a plan (`--rebuild-pointer-index`, `--discard-damaged-commits`,
    /// `--restore-queue-target`, `--cancel-import`) -- accepted only alongside exactly one of them.
    pub(crate) plan_only: bool,
}

/// The three recovery-log commands of RFC 168 §3.2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RecoveryCommand {
    /// `--recovery-list`: print the entries, the damaged regions, and the older files.
    List,
    /// `--recovery-restore <id> [--plan-only]`: restore one entry under its conditions.
    Restore(String),
    /// `--recovery-clear [--plan-only]`: empty the log in place.
    Clear,
}

/// `prikk verify`'s output format (RFC 118 stage 5). `Prose` is the default and must remain
/// byte-identical to the pre-stage-5 output; `Json` is additive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VerifyOutputFormat {
    /// The original, human-readable line-per-fact report (unchanged by RFC 118 stage 5).
    Prose,
    /// `verify-report-v1` (RFC 118 stage 5): schema version, verdict, and one entry per
    /// `VerificationStage::ALL`.
    Json,
}

/// Parsed verify command arguments.
pub(crate) struct VerifyArgs {
    /// Repository root.
    pub(crate) root: PathBuf,
    /// DC-95 Stage 2 Level 1: stop at the first stage that fails or cannot evaluate, rather than
    /// accumulating findings across all twelve. Preserves the pre-Stage-2 bounded-walk behavior for
    /// a large, badly-damaged repository where a full accumulating scan would be costly.
    pub(crate) stop_on_first_error: bool,
    /// Output format. Default `Prose` (RFC 118 stage 5).
    pub(crate) format: VerifyOutputFormat,
}

/// Parse `prikk verify` arguments.
pub(crate) fn parse_verify_args(args: Vec<String>) -> std::result::Result<VerifyArgs, CliError> {
    let mut stop_on_first_error = false;
    let mut format = None;
    let mut path = None;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--stop-on-first-error" => {
                mark_seen(&mut stop_on_first_error, "--stop-on-first-error")?
            }
            "--format" => {
                let value = flag_value(&mut iter, "verify --format")?;
                let resolved = match value.as_str() {
                    "json" => VerifyOutputFormat::Json,
                    other => {
                        return Err(CliError::Usage(format!(
                            "verify --format does not support {other:?}"
                        )));
                    }
                };
                format.set_once("--format", resolved)?;
                crate::refusal::arm_json_requested();
            }
            other if other.starts_with('-') => return Err(unknown_argument("verify", other)),
            _ => {
                if path.is_some() {
                    return Err(CliError::Usage(
                        "verify accepts at most one path".to_string(),
                    ));
                }
                path = Some(arg);
            }
        }
    }
    Ok(VerifyArgs {
        root: optional_path_or_current(path)?,
        stop_on_first_error,
        format: format.unwrap_or(VerifyOutputFormat::Prose),
    })
}

/// Parse `prikk log` arguments.
pub(crate) fn parse_log_args(args: Vec<String>) -> std::result::Result<LogArgs, CliError> {
    let mut path = None;
    let mut ref_name = None;
    let mut limit = None;
    let mut format_json = false;
    let mut paths = false;
    let mut after = None;
    let mut positions = false;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--paths" => mark_seen(&mut paths, "--paths")?,
            "--positions" => mark_seen(&mut positions, "--positions")?,
            "--after" => {
                let value = flag_value(&mut iter, "log --after")?;
                let id = value.parse::<prikk_object::ObjectId>().map_err(|_| {
                    CliError::Usage(format!(
                        "log --after {value:?} is not a block id (64 lowercase hex characters)"
                    ))
                })?;
                after.set_once("--after", id)?;
            }
            "--ref" => {
                let value = flag_value(&mut iter, "log --ref")?;
                if value.trim().is_empty() {
                    return Err(CliError::Usage("log --ref must not be empty".to_string()));
                }
                require_point_argument("log --ref", &value)?;
                ref_name.set_once("--ref", value)?;
            }
            "--limit" => {
                let value = flag_value(&mut iter, "log --limit")?;
                let parsed = value.parse::<usize>().map_err(|_| {
                    CliError::Usage("log --limit must be a non-negative integer".to_string())
                })?;
                limit.set_once("--limit", parsed)?;
            }
            // RFC 146: the same restricted-value pattern `worktree-status --format json` already
            // uses -- the only supported value is `json`.
            "--format" => {
                let value = flag_value(&mut iter, "log --format")?;
                if value != "json" {
                    return Err(CliError::Usage(format!(
                        "log --format does not support {value:?}"
                    )));
                }
                mark_seen(&mut format_json, "--format")?;
            }
            other if other.starts_with('-') => return Err(unknown_argument("log", other)),
            _ => {
                if path.is_some() {
                    return Err(CliError::Usage("log accepts at most one path".to_string()));
                }
                path = Some(arg);
            }
        }
    }
    if positions && (paths || after.is_some()) {
        return Err(CliError::Usage(format!(
            "log --positions lists the states a ref held and takes --ref, --limit and --format only, not {}; \
             `prikk log {}` lists the history",
            if paths { "--paths" } else { "--after" },
            if paths { "--paths" } else { "--after <block>" }
        )));
    }
    Ok(LogArgs {
        root: optional_path_or_current(path)?,
        ref_name,
        limit: limit.unwrap_or(DEFAULT_HISTORY_LIMIT),
        format_json,
        paths,
        after,
        positions,
    })
}

/// Parse `prikk inverse-plan` arguments.
pub(crate) fn parse_inverse_plan_args(
    args: Vec<String>,
) -> std::result::Result<InversePlanArgs, CliError> {
    let mut path = None;
    let mut ref_name = None;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--ref" => {
                let value = flag_value(&mut iter, "inverse-plan --ref")?;
                if value.trim().is_empty() {
                    return Err(CliError::Usage(
                        "inverse-plan --ref must not be empty".to_string(),
                    ));
                }
                ref_name.set_once("--ref", value)?;
            }
            other if other.starts_with('-') => return Err(unknown_argument("inverse-plan", other)),
            _ => {
                if path.is_some() {
                    return Err(CliError::Usage(
                        "inverse-plan accepts at most one path".to_string(),
                    ));
                }
                path = Some(arg);
            }
        }
    }
    Ok(InversePlanArgs {
        root: optional_path_or_current(path)?,
        ref_name,
    })
}

/// Parse `prikk rollback-preview` arguments.
pub(crate) fn parse_rollback_preview_args(
    args: Vec<String>,
) -> std::result::Result<RollbackPreviewArgs, CliError> {
    let mut path = None;
    let mut ref_name = None;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--ref" => {
                let value = flag_value(&mut iter, "rollback-preview --ref")?;
                if value.trim().is_empty() {
                    return Err(CliError::Usage(
                        "rollback-preview --ref must not be empty".to_string(),
                    ));
                }
                ref_name.set_once("--ref", value)?;
            }
            other if other.starts_with('-') => {
                return Err(unknown_argument("rollback-preview", other));
            }
            _ => {
                if path.is_some() {
                    return Err(CliError::Usage(
                        "rollback-preview accepts at most one path".to_string(),
                    ));
                }
                path = Some(arg);
            }
        }
    }
    Ok(RollbackPreviewArgs {
        root: optional_path_or_current(path)?,
        ref_name,
    })
}

/// Parse `prikk rollback-draft` arguments.
pub(crate) fn parse_rollback_draft_args(
    args: Vec<String>,
) -> std::result::Result<RollbackDraftArgs, CliError> {
    let mut path = None;
    let mut ref_name = None;
    let mut message = None;
    let mut append_inverse = false;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--append-inverse" => mark_seen(&mut append_inverse, "--append-inverse")?,
            "--ref" => {
                let value = flag_value(&mut iter, "rollback-draft --ref")?;
                if value.trim().is_empty() {
                    return Err(CliError::Usage(
                        "rollback-draft --ref must not be empty".to_string(),
                    ));
                }
                ref_name.set_once("--ref", value)?;
            }
            "-m" | "--message" => {
                let value = flag_value(&mut iter, "rollback-draft message option")?;
                message.set_once("-m/--message", value)?;
            }
            other if other.starts_with('-') => {
                return Err(unknown_argument("rollback-draft", other));
            }
            _ => {
                if path.is_some() {
                    return Err(CliError::Usage(
                        "rollback-draft accepts at most one path".to_string(),
                    ));
                }
                path = Some(arg);
            }
        }
    }
    if !append_inverse {
        return Err(CliError::Usage(
            "rollback-draft requires --append-inverse".to_string(),
        ));
    }
    let Some(message) = message else {
        return Err(CliError::Usage(
            "rollback-draft requires -m <message>".to_string(),
        ));
    };
    if message.trim().is_empty() {
        return Err(CliError::Usage(
            "rollback-draft message must not be empty".to_string(),
        ));
    }
    Ok(RollbackDraftArgs {
        root: optional_path_or_current(path)?,
        ref_name,
        message,
    })
}

/// Parse `prikk rollback-draft-verify` arguments.
pub(crate) fn parse_rollback_draft_verify_args(
    args: Vec<String>,
) -> std::result::Result<RollbackDraftVerifyArgs, CliError> {
    let mut path = None;
    let mut ref_name = None;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--ref" => {
                let value = flag_value(&mut iter, "rollback-draft-verify --ref")?;
                if value.trim().is_empty() {
                    return Err(CliError::Usage(
                        "rollback-draft-verify --ref must not be empty".to_string(),
                    ));
                }
                ref_name.set_once("--ref", value)?;
            }
            other if other.starts_with('-') => {
                return Err(unknown_argument("rollback-draft-verify", other));
            }
            _ => {
                if path.is_some() {
                    return Err(CliError::Usage(
                        "rollback-draft-verify accepts at most one path".to_string(),
                    ));
                }
                path = Some(arg);
            }
        }
    }
    Ok(RollbackDraftVerifyArgs {
        root: optional_path_or_current(path)?,
        ref_name,
    })
}

/// Parse `prikk worktree-status` arguments.
pub(crate) fn parse_worktree_status_args(
    args: Vec<String>,
) -> std::result::Result<WorktreeStatusArgs, CliError> {
    let mut path = None;
    let mut ref_name = None;
    let mut format_json = false;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--ref" => {
                let value = flag_value(&mut iter, "worktree-status --ref")?;
                if value.trim().is_empty() {
                    return Err(CliError::Usage(
                        "worktree-status --ref must not be empty".to_string(),
                    ));
                }
                require_point_argument("worktree-status --ref", &value)?;
                ref_name.set_once("--ref", value)?;
            }
            // RFC 144 §4o.3, the same restricted-value pattern `status --format json` already uses
            // (`commands.rs::run_status_adapter`'s own doc): the only supported value is `json`.
            "--format" => {
                let value = flag_value(&mut iter, "worktree-status --format")?;
                if value != "json" {
                    return Err(CliError::Usage(format!(
                        "worktree-status --format does not support {value:?}"
                    )));
                }
                mark_seen(&mut format_json, "--format")?;
            }
            other if other.starts_with('-') => {
                return Err(unknown_argument("worktree-status", other));
            }
            _ => {
                if path.is_some() {
                    return Err(CliError::Usage(
                        "worktree-status accepts at most one path".to_string(),
                    ));
                }
                path = Some(arg);
            }
        }
    }
    Ok(WorktreeStatusArgs {
        root: optional_path_or_current(path)?,
        ref_name,
        format_json,
    })
}

/// Parse `prikk doctor` arguments.
pub(crate) fn parse_doctor_args(args: Vec<String>) -> std::result::Result<DoctorArgs, CliError> {
    let mut repair_wal_tail = false;
    let mut repair_main_ref = false;
    let mut repair_index = false;
    let mut repair_pointer_index_tail = false;
    let mut repair_tails = false;
    let mut rebuild_pointer_index = false;
    let mut rebuild_caches = false;
    let mut remove_ref_candidates = false;
    let mut remove_stale_temps = false;
    let mut unaccept_all = false;
    let mut force = false;
    let mut discard_damaged_commits = false;
    let mut restore_queue_target = false;
    let mut restore_queue_target_ref: Option<String> = None;
    let mut not_current_branch = false;
    let mut plan_only = false;
    let mut recovery_list = false;
    let mut recovery_clear = false;
    let mut recovery_restore: Option<String> = None;
    let mut cancel_import: Option<String> = None;
    let mut format_json = false;
    let mut path = None;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--repair-wal-tail" => mark_seen(&mut repair_wal_tail, "--repair-wal-tail")?,
            "--repair-main-ref" => mark_seen(&mut repair_main_ref, "--repair-main-ref")?,
            "--repair-index" => mark_seen(&mut repair_index, "--repair-index")?,
            "--repair-pointer-index-tail" => {
                mark_seen(
                    &mut repair_pointer_index_tail,
                    "--repair-pointer-index-tail",
                )?;
            }
            "--repair-tails" => mark_seen(&mut repair_tails, "--repair-tails")?,
            "--rebuild-pointer-index" => {
                mark_seen(&mut rebuild_pointer_index, "--rebuild-pointer-index")?;
            }
            "--rebuild-caches" => {
                mark_seen(&mut rebuild_caches, "--rebuild-caches")?;
            }
            "--remove-ref-candidates" => {
                mark_seen(&mut remove_ref_candidates, "--remove-ref-candidates")?;
            }
            "--remove-stale-temps" => {
                mark_seen(&mut remove_stale_temps, "--remove-stale-temps")?;
            }
            "--unaccept-all" => mark_seen(&mut unaccept_all, "--unaccept-all")?,
            "--force" => mark_seen(&mut force, "--force")?,
            "--discard-damaged-commits" => {
                mark_seen(&mut discard_damaged_commits, "--discard-damaged-commits")?;
            }
            "--restore-queue-target" => {
                mark_seen(&mut restore_queue_target, "--restore-queue-target")?;
            }
            "--ref" => {
                let value = flag_value(&mut iter, "doctor --ref")?;
                if value.trim().is_empty() {
                    return Err(CliError::Usage(
                        "doctor --ref must not be empty".to_string(),
                    ));
                }
                restore_queue_target_ref.set_once("--ref", value)?;
            }
            "--not-current-branch" => {
                mark_seen(&mut not_current_branch, "--not-current-branch")?;
            }
            "--plan-only" => mark_seen(&mut plan_only, "--plan-only")?,
            "--format" => {
                let value = flag_value(&mut iter, "doctor --format")?;
                if value != "json" {
                    return Err(CliError::Usage(format!(
                        "doctor --format does not support {value:?}"
                    )));
                }
                mark_seen(&mut format_json, "--format")?;
            }
            "--recovery-list" => mark_seen(&mut recovery_list, "--recovery-list")?,
            "--recovery-clear" => mark_seen(&mut recovery_clear, "--recovery-clear")?,
            "--recovery-restore" => {
                let value = flag_value(&mut iter, "doctor --recovery-restore")?;
                recovery_restore.set_once("--recovery-restore", value)?;
            }
            "--cancel-import" => {
                let value = flag_value(&mut iter, "doctor --cancel-import")?;
                cancel_import.set_once("--cancel-import", value)?;
            }
            other if other.starts_with('-') => return Err(unknown_argument("doctor", other)),
            _ => {
                if path.is_some() {
                    return Err(CliError::Usage(
                        "doctor accepts at most one path".to_string(),
                    ));
                }
                path = Some(arg);
            }
        }
    }
    // 0.60.0 J-3b: plain `doctor` only; the output of a repair or recovery mode stays text.
    if format_json
        && (repair_wal_tail
            || repair_main_ref
            || repair_index
            || repair_pointer_index_tail
            || repair_tails
            || rebuild_pointer_index
            || rebuild_caches
            || remove_ref_candidates
            || remove_stale_temps
            || force
            || discard_damaged_commits
            || restore_queue_target
            || not_current_branch
            || restore_queue_target_ref.is_some()
            || plan_only
            || recovery_list
            || recovery_clear
            || recovery_restore.is_some()
            || cancel_import.is_some())
    {
        return Err(CliError::Usage(
            "doctor --format json is for plain `doctor`; the output of a repair or recovery mode stays text"
                .to_string(),
        ));
    }
    // 0.72.0 Series 3: `--unaccept-all` is run alone (only `--plan-only` goes with it), and writes text.
    if unaccept_all
        && (repair_wal_tail
            || repair_main_ref
            || repair_index
            || repair_pointer_index_tail
            || repair_tails
            || rebuild_pointer_index
            || rebuild_caches
            || remove_ref_candidates
            || remove_stale_temps
            || force
            || discard_damaged_commits
            || restore_queue_target
            || not_current_branch
            || restore_queue_target_ref.is_some()
            || recovery_list
            || recovery_clear
            || recovery_restore.is_some()
            || cancel_import.is_some()
            || format_json)
    {
        return Err(CliError::Usage(
            "--unaccept-all cannot be combined with another repair or recovery flag, or with --format json -- run it alone (only --plan-only goes with it)"
                .to_string(),
        ));
    }
    // 0.61.0 Series 1 part 4: `--remove-stale-temps` is run alone (only `--plan-only` and `--force` go with it), and `--force` goes with nothing else.
    if remove_stale_temps
        && (repair_wal_tail
            || repair_main_ref
            || repair_index
            || repair_pointer_index_tail
            || repair_tails
            || rebuild_pointer_index
            || rebuild_caches
            || remove_ref_candidates
            || discard_damaged_commits
            || restore_queue_target
            || not_current_branch
            || restore_queue_target_ref.is_some()
            || recovery_list
            || recovery_clear
            || recovery_restore.is_some()
            || cancel_import.is_some())
    {
        return Err(CliError::Usage(
            "--remove-stale-temps cannot be combined with another repair or recovery flag -- run it alone (only --plan-only and --force go with it)"
                .to_string(),
        ));
    }
    if force && !remove_stale_temps {
        return Err(CliError::Usage(
            "doctor --force is only accepted with --remove-stale-temps".to_string(),
        ));
    }
    if remove_ref_candidates
        && (repair_wal_tail
            || repair_main_ref
            || repair_index
            || repair_pointer_index_tail
            || repair_tails
            || rebuild_pointer_index
            || rebuild_caches
            || discard_damaged_commits
            || restore_queue_target
            || not_current_branch
            || restore_queue_target_ref.is_some()
            || recovery_list
            || recovery_clear
            || recovery_restore.is_some()
            || cancel_import.is_some())
    {
        return Err(CliError::Usage(
            "--remove-ref-candidates cannot be combined with another repair or recovery flag -- run it alone (only --plan-only goes with it)"
                .to_string(),
        ));
    }
    if rebuild_caches
        && (repair_wal_tail
            || repair_main_ref
            || repair_index
            || repair_pointer_index_tail
            || repair_tails
            || rebuild_pointer_index
            || discard_damaged_commits
            || restore_queue_target
            || not_current_branch
            || restore_queue_target_ref.is_some()
            || recovery_list
            || recovery_clear
            || recovery_restore.is_some()
            || cancel_import.is_some())
    {
        return Err(CliError::Usage(
            "--rebuild-caches cannot be combined with another repair or recovery flag -- run \
             it alone (only --plan-only goes with it)"
                .to_string(),
        ));
    }
    if repair_tails
        && (repair_wal_tail
            || repair_main_ref
            || repair_index
            || repair_pointer_index_tail
            || rebuild_pointer_index
            || discard_damaged_commits
            || restore_queue_target)
    {
        return Err(CliError::Usage(
            "--repair-tails cannot be combined with another repair flag -- it already covers the \
             WAL and pointer-index tails; run it alone"
                .to_string(),
        ));
    }
    if rebuild_pointer_index
        && (repair_wal_tail
            || repair_main_ref
            || repair_index
            || repair_pointer_index_tail
            || discard_damaged_commits
            || restore_queue_target)
    {
        return Err(CliError::Usage(
            "--rebuild-pointer-index cannot be combined with another repair flag -- run it alone"
                .to_string(),
        ));
    }
    if discard_damaged_commits
        && (repair_wal_tail
            || repair_main_ref
            || repair_index
            || repair_pointer_index_tail
            || restore_queue_target)
    {
        return Err(CliError::Usage(
            "--discard-damaged-commits cannot be combined with another repair flag -- run it alone"
                .to_string(),
        ));
    }
    if restore_queue_target
        && (repair_wal_tail || repair_main_ref || repair_index || repair_pointer_index_tail)
    {
        return Err(CliError::Usage(
            "--restore-queue-target cannot be combined with another repair flag -- run it alone"
                .to_string(),
        ));
    }
    if restore_queue_target_ref.is_some() && !restore_queue_target {
        return Err(CliError::Usage(
            "--ref is only accepted alongside --restore-queue-target".to_string(),
        ));
    }
    if restore_queue_target && restore_queue_target_ref.is_none() {
        return Err(CliError::Usage(
            "--restore-queue-target requires --ref <ref>".to_string(),
        ));
    }
    if not_current_branch && !restore_queue_target {
        return Err(CliError::Usage(
            "--not-current-branch is only accepted alongside --restore-queue-target".to_string(),
        ));
    }
    let recovery_count = usize::from(recovery_list)
        + usize::from(recovery_clear)
        + usize::from(recovery_restore.is_some());
    if recovery_count > 1 {
        return Err(CliError::Usage(
            "--recovery-list, --recovery-restore and --recovery-clear are separate commands -- \
             give one"
                .to_string(),
        ));
    }
    if recovery_count == 1
        && (repair_wal_tail
            || repair_main_ref
            || repair_index
            || repair_pointer_index_tail
            || repair_tails
            || rebuild_pointer_index
            || discard_damaged_commits
            || restore_queue_target
            || not_current_branch
            || restore_queue_target_ref.is_some()
            || cancel_import.is_some())
    {
        return Err(CliError::Usage(
            "a recovery-log command cannot be combined with a repair flag -- run it alone"
                .to_string(),
        ));
    }
    if cancel_import.is_some()
        && (repair_wal_tail
            || repair_main_ref
            || repair_index
            || repair_pointer_index_tail
            || repair_tails
            || rebuild_pointer_index
            || discard_damaged_commits
            || restore_queue_target
            || not_current_branch
            || restore_queue_target_ref.is_some())
    {
        return Err(CliError::Usage(
            "--cancel-import cannot be combined with a repair flag -- run it alone".to_string(),
        ));
    }
    if plan_only && recovery_list {
        return Err(CliError::Usage(
            "--plan-only is not accepted with --recovery-list: a listing judges no entry's restorability; \
             `--recovery-restore <id> --plan-only` does"
                .to_string(),
        ));
    }
    if plan_only
        && !rebuild_pointer_index
        && !rebuild_caches
        && !remove_ref_candidates
        && !remove_stale_temps
        && !unaccept_all
        && !discard_damaged_commits
        && !restore_queue_target
        && !repair_tails
        && recovery_restore.is_none()
        && !recovery_clear
        && cancel_import.is_none()
    {
        return Err(CliError::Usage(
            "--plan-only is only accepted alongside --rebuild-pointer-index, \
             --rebuild-caches, --remove-ref-candidates, --remove-stale-temps, --unaccept-all, --discard-damaged-commits, --restore-queue-target, \
             --repair-tails, --recovery-restore, --recovery-clear or --cancel-import"
                .to_string(),
        ));
    }
    let recovery = if recovery_list {
        Some(RecoveryCommand::List)
    } else if let Some(id) = recovery_restore {
        Some(RecoveryCommand::Restore(id))
    } else if recovery_clear {
        Some(RecoveryCommand::Clear)
    } else {
        None
    };
    Ok(DoctorArgs {
        root: optional_path_or_current(path)?,
        repair_wal_tail,
        repair_main_ref,
        repair_index,
        repair_pointer_index_tail,
        repair_tails,
        rebuild_pointer_index,
        rebuild_caches,
        remove_ref_candidates,
        remove_stale_temps,
        unaccept_all,
        force,
        discard_damaged_commits,
        restore_queue_target_ref,
        not_current_branch,
        recovery,
        cancel_import,
        plan_only,
        format_json,
    })
}

/// Parse commit arguments. Commit always authors a node-addressed patch from the worktree against the
/// baseline ref; `--from-worktree` is accepted for backward compatibility but is the only behavior.
pub(crate) fn parse_commit_args(args: Vec<String>) -> std::result::Result<CommitArgs, CliError> {
    let mut message = None;
    let mut ref_name = None;
    let mut text_edits = false;
    let mut from_worktree_seen = false;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            // Accepted for compatibility; worktree authoring is the only commit behavior.
            "--from-worktree" => mark_seen(&mut from_worktree_seen, "--from-worktree")?,
            "--text-edits" => mark_seen(&mut text_edits, "--text-edits")?,
            "--ref" => {
                let value = flag_value(&mut iter, "commit --ref")?;
                if value.trim().is_empty() {
                    return Err(CliError::Usage(
                        "commit --ref must not be empty".to_string(),
                    ));
                }
                ref_name.set_once("--ref", value)?;
            }
            "-m" | "--message" => {
                let value = flag_value(&mut iter, "commit message option")?;
                message.set_once("-m/--message", value)?;
            }
            other => return Err(unknown_argument("commit", other)),
        }
    }
    let Some(message) = message else {
        return Err(CliError::Usage(
            "commit requires -m <message> (usage: prikk commit [--from-worktree] [--text-edits] \
             [--ref <name>] -m <message>)"
                .to_string(),
        ));
    };
    if message.trim().is_empty() {
        return Err(CliError::Usage(
            "commit message must not be empty".to_string(),
        ));
    }
    Ok(CommitArgs {
        message,
        ref_name,
        text_edits,
    })
}

/// Parsed show command arguments (RFC 142). No `[path]` -- unlike most commands, `show` was never
/// specified with one (its own help line names only `<block-id|patch-id> [--format json]`), so
/// `run_show` opens the current directory directly, matching `run_status_adapter`.
pub(crate) struct ShowArgs {
    /// Target block or patch id.
    pub(crate) id: prikk_object::ObjectId,
    /// Whether `--format json` was given.
    pub(crate) format_json: bool,
}

/// Parse `prikk show` arguments.
pub(crate) fn parse_show_args(args: Vec<String>) -> std::result::Result<ShowArgs, CliError> {
    let mut id = None;
    let mut format_json = false;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--format" => {
                let value = flag_value(&mut iter, "show --format")?;
                if value != "json" {
                    return Err(CliError::Usage(format!(
                        "show --format does not support {value:?}"
                    )));
                }
                mark_seen(&mut format_json, "--format")?;
            }
            other if other.starts_with('-') => return Err(unknown_argument("show", other)),
            _ => {
                if id.is_some() {
                    return Err(CliError::Usage(
                        "show accepts exactly one id (usage: prikk show <block-id|patch-id> \
                         [--format json])"
                            .to_string(),
                    ));
                }
                id = Some(arg);
            }
        }
    }
    let Some(id) = id else {
        return Err(CliError::Usage(
            "show requires <block-id|patch-id> (usage: prikk show <block-id|patch-id> [--format \
             json])"
                .to_string(),
        ));
    };
    let id = id.parse::<prikk_object::ObjectId>().map_err(|err| {
        CliError::Usage(format!(
            "show id must be a lowercase 64-hex object id ({err})"
        ))
    })?;
    Ok(ShowArgs { id, format_json })
}

/// Return an optional path or the current working directory.
pub(crate) fn optional_path_or_current(
    path: Option<String>,
) -> std::result::Result<PathBuf, String> {
    match path {
        Some(path) => Ok(PathBuf::from(path)),
        None => current_dir(),
    }
}

/// Return the current working directory.
pub(crate) fn current_dir() -> std::result::Result<PathBuf, String> {
    std::env::current_dir().map_err(|err| err.to_string())
}

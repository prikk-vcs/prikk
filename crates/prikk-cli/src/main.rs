#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::print_stderr))]

//! Prikk command-line entry point.
//!
//! The CLI exposes minimal repository layout commands, active WAL status, node-addressed worktree
//! commit authoring, explicit non-default branch genesis, tag publication, bundle export/import,
//! sync negotiation and tag adoption, deterministic arbitrary-span text edit generation,
//! read-only inverse planning, rollback preview, rollback draft append/verification, sealed rollback classification,
//! supported patch replay planning/materialization, explicit patch deletion planning, a local
//! no-audit seal scaffold, read-only history inspection, checkout planning, conservative snapshot
//! materialization, read-only worktree status, minimal publication trust setup, read-only content
//! display for a sealed block or patch, read-only merge evidence and merge plan review, confluent
//! merge execution, repository verification, doctor diagnostics, and stale lock/index maintenance.
//! A changed text file is authored as one span edit (`commit --text-edits`: from its first changed byte to its last), not as several; `merge` executes only what the patch
//! algebra proves confluent (a conservative subset of patches) and refuses the rest, with a reason; there are no audit plugins (`seal` takes `--allow-no-audit`).

use std::path::PathBuf;
use std::process::ExitCode;

// RFC 121 §2.1: shadows the prelude's `println!`/`print!` with the closed-pipe-safe versions in
// `stdout.rs` -- see that module's own doc comment.
use stderr::eprintln;
use stdout::println;

mod archive;
mod arg_scan;
mod args;
mod bounded_read;
mod branch;
mod bundle;
mod cat;
mod checkout;
mod commands;
mod commit_note;
mod compact;
mod config;
mod current_branch;
mod diff;
mod durable_output;
mod extract;
mod key;
mod key_material;
mod key_status;
mod merge;
mod mv;
mod output;
mod received;
mod ref_complete;
mod refusal;
mod seal;
mod setup;
mod stderr;
mod stdout;
mod sync;
mod sync_unaccept;
mod tag;
mod tree;
mod trust_author;
mod trust_record;
mod trust_retire;
mod trust_statement;
mod uncommit;
mod unlock;
mod verify_verdict;

use arg_scan::{SetOnce, flag_value, mark_seen, unknown_argument};
use args::{
    MergeEvidenceTargetArg, VerifyOutputFormat, current_dir, parse_commit_args, parse_doctor_args,
    parse_inverse_plan_args, parse_log_args, parse_merge_evidence_args, parse_merge_plan_args,
    parse_rollback_draft_args, parse_rollback_draft_verify_args, parse_rollback_preview_args,
    parse_show_args, parse_verify_args, parse_worktree_status_args,
};
use commands::CliError;
use output::{
    QueueTarget, QueueThresholdStatus, print_active_session_repairs, print_block_history,
    print_block_history_json, print_command_help, print_doctor_report, print_help,
    print_merge_evidence, print_merge_plan, print_patch_inverse_plan, print_positions,
    print_positions_json, print_remove_ref_candidates_report, print_repair_tails_report,
    print_rollback_draft_report, print_rollback_draft_verification, print_rollback_preview_plan,
    print_show, print_show_json, print_status_json, print_trust_add_json, print_trust_check,
    print_trust_check_json, print_trust_list, print_trust_list_json, print_verify_report,
    print_verify_report_json, print_worktree_status, print_worktree_status_json, statement_block,
};
use prikk_store::{
    ActiveLock, ActiveRefMetadata, ActiveSessionRepairStatus, DEFAULT_ACTIVE_NAME,
    DEFAULT_ACTIVE_PATCH_LIMIT, DoctorRepairOptions, Ed25519AuthorSigner, Ed25519MaintainerSigner,
    MergeEvidenceTarget, MoveHints, RefItemStatus, RefStore, RepositoryLayout, VerifyOptions, Wal,
    WorktreePatchCommitOptions, add_trusted_maintainer, append_rollback_draft_under_lock,
    commit_worktree_changes_signed_under_lock, doctor_repository, enumerate_queue,
    list_received_pointers, load_maintainer_trust_policy_or_empty, load_received_ref_positions,
    load_ref_positions, prepare_merge_evidence, prepare_merge_plan, prepare_patch_inverse_plan,
    prepare_rollback_preview, read_active_ref_metadata, repair_repository, show,
    verify_active_rollback_draft, verify_repository_with_options, worktree_status,
};

const VERSION: &str = env!("CARGO_PKG_VERSION");

// 0.53.0 step 1, item 1: a negative-but-successful answer (today, only `trust maintainer check`'s
// own "not trusted") must exit non-zero with no `error:` line, and `main`'s own epilogue
// (`warn_anchor_fallbacks`) must still run on that path -- but `Command.run`'s fixed signature,
// `fn(Vec<String>) -> Result<(), CliError>`, is shared by every command in `COMMANDS`
// (`commands.rs`), and that file's own doc comment rules out a fourth `CliError` variant by design.
// This thread-local is the seam instead: a command arm sets it and still returns an ordinary
// `Ok(())` (so every other command, and `run()`'s own `Ok`/`Err` match, stays completely unaware
// anything special happened), and `main` consults it once, *after* the epilogue has already run, to
// override the exit code without ever printing an `error:` line. Race-free: this is a single-
// threaded CLI process, and the one read happens immediately after `run()` returns, before anything
// else executes.
thread_local! {
    static SILENT_EXIT_CODE: std::cell::Cell<Option<u8>> = const { std::cell::Cell::new(None) };
}

/// Arm a silent exit: `code`, with no `error:` line, overriding the ordinary `Ok(())` ->
/// `ExitCode::SUCCESS` mapping once `main`'s own epilogue has run. The caller still returns `Ok(())`
/// from its own `Command.run`-shaped function afterward.
fn arm_silent_exit(code: u8) {
    SILENT_EXIT_CODE.with(|cell| cell.set(Some(code)));
}

/// Take whatever [`arm_silent_exit`] last armed on this thread, clearing it. `main`'s own one call
/// site.
fn take_silent_exit() -> Option<u8> {
    SILENT_EXIT_CODE.with(std::cell::Cell::take)
}

pub(crate) fn open_repository(
    root: impl Into<PathBuf>,
) -> std::result::Result<RepositoryLayout, CliError> {
    RepositoryLayout::open(root).map_err(CliError::from)
}

/// What `main` should actually do, given `run()`'s own outcome and whatever [`arm_silent_exit`]
/// last armed (0.53.0 step 1 round 2, S1-2). **An armed code is honored only when `run()`
/// succeeded.** Checked separately from `main` itself (which only adds the `eprintln!`/`ExitCode`
/// side effects around this decision) so the decision itself -- not merely "it compiled" -- is
/// directly testable: before this round, `main` checked the armed code *before* looking at
/// `outcome` at all, so a future command that armed the seam and then genuinely failed would have
/// exited with the armed code and never printed its own error -- the exact "hidden failure" shape
/// this whole seam exists to prevent, reintroduced one layer up. An `Err` now always wins, and the
/// armed value is simply discarded in that case (it has already been taken out of the thread-local
/// by the time this function is called either way, so nothing is left armed for later).
#[derive(Debug)]
enum MainDecision {
    /// `run()` succeeded, nothing was armed: ordinary success.
    Success,
    /// `run()` succeeded and a silent exit was armed: this code, no `error:` line.
    SilentExit(u8),
    /// `run()` failed: print the error, exit with its own code, regardless of what was armed.
    Error(CliError),
}

fn decide_main_outcome(
    outcome: std::result::Result<(), CliError>,
    armed: Option<u8>,
) -> MainDecision {
    match outcome {
        Ok(()) => match armed {
            Some(code) => MainDecision::SilentExit(code),
            None => MainDecision::Success,
        },
        Err(err) => MainDecision::Error(err),
    }
}

fn main() -> ExitCode {
    let command_line: Vec<String> = std::env::args().skip(1).collect();
    // 0.66.0: the one line a write says before it judges a whole history.
    prikk_store::set_history_notice_printer(|line| eprintln!("{line}"));
    let outcome = run();
    // 0.58.0 P1: an empty function in a shipped build; with `prikk-store`'s `test-support` feature and `PRIKK_TEST_REPORT_SYNC_CALLS` set
    // it prints how many times this process reached the platform's sync, for a test to set beside `strace`.
    prikk_store::report_sync_calls_if_requested();
    // RFC 136 increment 2c: a verified snapshot that could not supply a file's text (its manifest failed validation,
    // or the text it yielded failed its hash) sends the command back to a full replay, and that is named here, once,
    // whichever command it was and however it ended (§10.3b.4's rule: an anchor's failure is never swallowed).
    warn_anchor_fallbacks(prikk_store::take_anchor_fallbacks().iter());
    // 0.53.0 step 1, item 1 (round 2, S1-2): `take_silent_exit` is read here, after the epilogue
    // above, so a negative-but-successful answer (`run_trust`'s own "not trusted" arm, today) still
    // gets it -- unlike the `std::process::exit` this seam replaced, which skipped the epilogue
    // entirely. `decide_main_outcome` then decides what the armed value (if any) actually means,
    // honoring it only when `outcome` is `Ok(())`.
    let code = match decide_main_outcome(outcome, take_silent_exit()) {
        MainDecision::Success => 0,
        MainDecision::SilentExit(code) => code,
        MainDecision::Error(err) => {
            eprintln!(
                "error: {}{}",
                err.message(),
                index_lost_advice(err.message())
            );
            // 0.60.0 J-1a: the one place `refusal-v1` is printed.
            if let Some(document) =
                refusal::due_document(&err, &command_line, !stdout::anything_written())
            {
                println!("{document}");
            }
            err.exit_code()
        }
    };
    // 0.69.0 Series 5, D1: a closed stdout stopped the printing and nothing else; a failed one is reported here, when the command has finished.
    ExitCode::from(stdout::exit_code_after_printing(code))
}

/// 0.71.0 Series 3f: a sentence that says an object is missing, printed in a repository where a container holds a record of it that the object index does not list, ends with what to do. The
/// containers are read only for a message that says an object is missing, and only when it is about to be printed.
fn index_lost_advice(message: &str) -> String {
    current_dir()
        .ok()
        .and_then(|root| RepositoryLayout::open(root).ok())
        .and_then(|layout| prikk_store::index_lost_advice(&layout, message))
        .unwrap_or_default()
}

fn run() -> std::result::Result<(), CliError> {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        None | Some("--help") | Some("-h") => {
            print_help(VERSION);
            Ok(())
        }
        // 0.57.0 item 6: `prikk help [command]`. `prikk help <command>` is `prikk <command> --help` -- one code path
        // (`print_command_help`), the same bytes and exit code; `prikk help` alone is the top-level help; an unknown name is the
        // unknown-command error. Anything after the one name is a usage error, as it is for any command's arguments.
        Some("help") => match (args.next(), args.next()) {
            (None, _) => {
                print_help(VERSION);
                Ok(())
            }
            (Some(name), None) => match commands::find(&name) {
                Some(command) => {
                    print_command_help(command);
                    Ok(())
                }
                None => Err(CliError::Usage(format!("unknown command: {name}"))),
            },
            (Some(_), Some(extra)) => {
                Err(CliError::Usage(format!("unknown help argument: {extra}")))
            }
        },
        Some("--version") | Some("-V") => {
            println!("prikk {VERSION}");
            Ok(())
        }
        Some(name) => match commands::find(name) {
            Some(command) => {
                let args: Vec<String> = args.collect();
                // RFC 121 §2.5 v2 amendment §2: round 3's argument hygiene made every parser refuse
                // an unrecognized flag, which now includes `--help`/`-h` -- so this must be
                // recognized *before* the command's own parser ever sees it, not added as a 27th
                // arm to those parsers (the same "one absence, not many places" reasoning round 3
                // itself was built on). Recognized anywhere in the argument list, not only as the
                // first token (matching `git`/`cargo`'s own convention) -- `COMMANDS` is a flat
                // table of top-level names, so this does not distinguish `bundle --help` from
                // `bundle export --help`; both print `bundle`'s full help text (`print_command_help`'s
                // own doc comment).
                if args.iter().any(|arg| arg == "--help" || arg == "-h") {
                    print_command_help(command);
                    Ok(())
                } else {
                    // 0.59.0 P5b3b: a writer waits a bounded time for a lock whose holder is running; a command that reports or repairs
                    // never does -- it says what it finds, or refuses, at once (`concurrency-locking.md`).
                    if matches!(
                        command.name,
                        "verify" | "status" | "worktree-status" | "doctor" | "unlock" | "compact"
                    ) {
                        prikk_store::refuse_without_waiting();
                    }
                    (command.run)(args)
                }
            }
            // RFC 121 §6a: an unrecognized command name is detected before any repository work
            // begins, the exact shape §1's `Usage` variant exists for -- not `.into()`'s default
            // `Failure`, which every other bare error in this file still gets until the argument-
            // hygiene increment (`command-discovery-handoff-v1.md`'s sibling) adds the rest.
            None => Err(CliError::Usage(format!("unknown command: {name}"))),
        },
    }
}

fn run_init(
    path: Option<String>,
    repository_format: Option<u32>,
    format_json: bool,
) -> std::result::Result<(), CliError> {
    let root = match path {
        Some(path) => PathBuf::from(path),
        None => current_dir()?,
    };
    // 0.62.0 Series 1: asked a format, `init` makes that one (and refuses to change an existing repository's, before it writes anything); asked none, it makes the current one
    // and keeps an existing repository's own.
    let layout = match repository_format {
        Some(number) => RepositoryLayout::init_at_format(root.clone(), number),
        None => RepositoryLayout::init(root.clone()),
    }
    .map_err(|err| refusal::init_error(err, &root))?;
    // 0.56.0 step W2 (R1): a fresh repository's worktree starts empty, matching the unborn
    // `heads/main` branch `init` itself just established -- recorded explicitly rather than left to
    // the "no record reads as matching" migration fallback, so the record exists uniformly from the
    // start. A no-op on an already-initialized repository (`record_initial_worktree_baseline`'s own
    // doc).
    prikk_store::record_initial_worktree_baseline(&layout).map_err(CliError::from)?;
    if format_json {
        println!(
            "{{\"schema_version\": \"init-v1\", \"format\": {}}}",
            layout.format().number()
        );
    } else {
        println!(
            "initialized Prikk repository at {}",
            root.join(".prikk").display()
        );
    }
    Ok(())
}

fn run_commit(args: Vec<String>) -> std::result::Result<(), CliError> {
    let args = parse_commit_args(args)?;
    let root = current_dir()?;
    let layout = open_repository(root)?;
    layout.require_current_format().map_err(CliError::from)?;
    let thresholds = ActivePatchThresholds::from_env()?;
    let options = if args.text_edits {
        WorktreePatchCommitOptions::prefer_text_edits()
    } else {
        WorktreePatchCommitOptions::file_level()
    }
    .with_active_patch_limit(thresholds.limit);
    let signer = author_signer_from_env();
    // 0.64.0 Series 2d C1: the active lock before the current branch is read. A switch beside this commit could otherwise move the
    // pointer after the read, and the patch was queued for the branch the worktree had left.
    let lock = ActiveLock::acquire_for_write(&layout, DEFAULT_ACTIVE_NAME)
        .map_err(|err| err.to_string())?;
    let ref_name = current_branch::resolve_ref_for_write(&layout, args.ref_name)?;
    let signer = signer?;
    let committed = commit_worktree_changes_signed_under_lock(
        &layout,
        &lock,
        &ref_name,
        &args.message,
        options,
        &signer,
    );
    // Before the refusal is refined: that read judges whether a publication is in flight.
    drop(lock);
    let report = committed.map_err(|err| -> CliError {
        // 019 §5.2: `commit`'s own precondition lives in `commit_boundary::active`, a
        // lower-layer module that cannot call `ref_completion` (RFC 149's layer rule). Only
        // the CLI, outside that boundary, can ask whether the generic refusal is actually a
        // genuine N3 lead and name `ref complete` for it. Part B review carry 1: matched by
        // the error's own variant, never by its words.
        if matches!(err, prikk_error::PrikkError::IncompletePublication(_)) {
            CliError::from(
                prikk_store::incomplete_publication_refusal_naming_any_lead(&layout, None)
                    .map(|refined| refined.to_string())
                    .unwrap_or_else(|_| err.to_string()),
            )
        } else if trust_author::is_the_retired_key_refusal(&err) {
            // 0.72.0: the store refuses a retired AUTHOR key under the lock; the sentence is made whole here, with the key's files by path.
            CliError::Refused(crate::refusal::Refusal::new(
                crate::refusal::AUTHOR_KEY_RETIRED,
                trust_author::retired_key_sentence(
                    prikk_store::AuthorSigner::key_id(&signer),
                    "commit",
                ),
            ))
        } else {
            CliError::from(err.to_string())
        }
    })?;
    println!("recorded worktree patch in active WAL");
    println!("baseline ref: {}", report.ref_name);
    println!("patch id: {}", report.patch_id);
    println!("WAL sequence: {}", report.wal_sequence);
    println!("operations: {}", report.operation_count);
    println!("referenced blobs: {}", report.referenced_blob_count);
    println!("text edits: {}", report.text_edit_count);
    for change in &report.changes {
        println!("  {} {}", change.operation.as_str(), change.path);
    }
    // RFC 144 §4p.2: every live declaration that resolved to something other than the rename it
    // asserted is named here, with what it became -- the outcome was already correct before this
    // line existed; only the silence about it was the defect.
    for disclosure in &report.declaration_disclosures {
        println!(
            "  declaration {} -> {}: {}",
            disclosure.old_path,
            disclosure.new_path,
            disclosure.resolution.describe()
        );
    }
    // RFC 144 §4o.4: a suggestion about a pair the user did *not* assert -- unindented and prefixed
    // like the "note:" lines below (never the two-space `declaration …` prefix disclosures use
    // above), conditional tense throughout, and printed only after every operation and disclosure,
    // never interleaved with them. A hint names nothing that was authored; it authors nothing.
    match &report.move_hints {
        MoveHints::None => {}
        MoveHints::Pairs(pairs) => {
            for pair in pairs {
                println!(
                    "hint: looks like {} moved to {}; `prikk mv` would have preserved its \
                     identity",
                    pair.old_path, pair.new_path
                );
            }
        }
        MoveHints::Summary { count } => {
            println!(
                "hint: {count} deleted/created pairs in this commit look like moves; `prikk mv` \
                 would have preserved their identity"
            );
        }
    }
    // 0.73.0 part 6: after everything the commit printed, one note for the files whose object is over the bound; the exit code is not changed by it.
    for line in commit_note::lines(
        &report.files_too_large_to_share,
        &report.patch_id.to_string(),
    ) {
        println!("{line}");
    }
    Ok(())
}

fn run_seal(args: Vec<String>) -> std::result::Result<(), CliError> {
    // AUD-10: parse before building the signer, so a bad argument is refused before an unrelated
    // missing-signer environment is ever consulted.
    let ref_name = seal::parse_seal_args(args)?;
    let root = current_dir()?;
    let signer = maintainer_signer_from_env()?;
    let result = seal::run_seal(root, ref_name, &signer)?;
    println!("sealed active WAL into block");
    println!("patches: {}", result.patch_count);
    println!("block id: {}", result.block_id);
    println!("{} RefState: {}", result.ref_name, result.ref_state_id);
    Ok(())
}

fn run_merge(args: Vec<String>) -> std::result::Result<(), CliError> {
    // AUD-10: parse before building the signer, so a bad argument is refused before an unrelated
    // missing-signer environment is ever consulted.
    let args = crate::args::parse_merge_execute_args(args)?;
    let signer = maintainer_signer_from_env()?;
    let report = merge::run_merge(args, &signer)?;
    println!("merged {} into {}", report.from_ref, report.into_ref);
    println!(
        "{}",
        crate::output::baseline_line(
            report.baseline_block_id,
            report.baseline_computed,
            report.newest_common_blocks,
            report.bases_tried
        )
    );
    if let Some(line) = crate::output::shared_patches_line(report.shared_patch_count) {
        println!("{line}");
    }
    println!("parent block: {}", report.parent_block_id);
    println!("adopted target block: {}", report.adopted_target_block_id);
    println!("adopted patches: {}", report.adopted_patch_ids.len());
    for patch_id in &report.adopted_patch_ids {
        println!("  {patch_id}");
    }
    println!("block id: {}", report.block_id);
    println!("{} RefState: {}", report.into_ref, report.ref_state_id);
    // 0.56.0 step W3b (R3): `into_ref` was the current branch, and a clean worktree, so this merge
    // also materialized the new tip into it -- named plainly, the same shape `branch switch`'s own
    // output already uses for its own written/unchanged/deleted counts.
    if report.materialized_into_worktree {
        crate::warn_anchor_fallbacks(report.materialization_anchor_fallback.iter());
        say_removed_temporaries(report.materialized_removed_temporaries);
        println!(
            "materialized into the worktree: files written: {}, unchanged: {}, deleted: {}",
            report.materialized_written_files,
            report.materialized_unchanged_files,
            report.materialized_deleted_files,
        );
    }
    Ok(())
}

fn run_branch(args: Vec<String>) -> std::result::Result<(), CliError> {
    let root = current_dir()?;
    branch::run_branch(root, args)?;
    Ok(())
}

/// `prikk key` needs no repository -- a visitor must be able to generate a key *before* `init`
/// (RFC 135). No `root` to inject, but wrapped anyway for the same reason every other entry in
/// `COMMANDS` is: one uniform `crate::run_*` shape at the call site.
fn run_key(args: Vec<String>) -> std::result::Result<(), CliError> {
    key::run_key(args)
}

/// `prikk setup` takes its own repository path as a positional argument (mirroring `init`'s own
/// `[path]`, since `setup` performs `init` as its first step) rather than resolving the current
/// directory, so it also needs no `root` injected here.
fn run_setup(args: Vec<String>) -> std::result::Result<(), CliError> {
    setup::run_setup(args)
}

fn run_tag(args: Vec<String>) -> std::result::Result<(), CliError> {
    let root = current_dir()?;
    tag::run_tag(root, args)?;
    Ok(())
}

fn run_bundle(args: Vec<String>) -> std::result::Result<(), CliError> {
    let root = current_dir()?;
    bundle::run_bundle(root, args)?;
    Ok(())
}

fn run_extract(args: Vec<String>) -> std::result::Result<(), CliError> {
    let root = current_dir()?;
    extract::run_extract(root, args)?;
    Ok(())
}

fn run_archive(args: Vec<String>) -> std::result::Result<(), CliError> {
    let root = current_dir()?;
    archive::run_archive(root, args)?;
    Ok(())
}

fn run_sync(args: Vec<String>) -> std::result::Result<(), CliError> {
    let root = current_dir()?;
    sync::run_sync(root, args)?;
    Ok(())
}

fn run_ref(args: Vec<String>) -> std::result::Result<(), CliError> {
    let root = current_dir()?;
    ref_complete::run_ref(root, args)?;
    Ok(())
}

fn run_config(args: Vec<String>) -> std::result::Result<(), CliError> {
    let root = current_dir()?;
    config::run_config(root, args)?;
    Ok(())
}

fn run_unlock(args: Vec<String>) -> std::result::Result<(), CliError> {
    let root = current_dir()?;
    unlock::run_unlock(root, args)?;
    Ok(())
}

/// `prikk format upgrade [path]` (RFC 156 §5b; 0.57.0): move a format-6, 7, 8 or 9 repository to format 10 in place.
fn run_format(args: Vec<String>) -> std::result::Result<(), CliError> {
    let mut args = args.into_iter();
    let subcommand = args.next();
    if subcommand.as_deref() == Some("show") {
        return run_format_show(args);
    }
    if subcommand.as_deref() != Some("upgrade") {
        return Err(CliError::Usage(
            "format requires a subcommand: `prikk format upgrade [path]` or `prikk format show [path] [--format json]`".to_string(),
        ));
    }
    let mut path = None;
    let mut target = prikk_store::FormatTarget::Current;
    let mut to_seen = false;
    while let Some(arg) = args.next() {
        if arg == "--to" {
            let value = flag_value(&mut args, "format upgrade --to")?;
            target = match value.as_str() {
                "11" => prikk_store::FormatTarget::Eleven,
                "12" => prikk_store::FormatTarget::Twelve,
                _ => {
                    return Err(CliError::Usage(format!(
                        "format upgrade --to takes 11 (the format that can record a retired key's point moved earlier) or 12 (the format that can retire an AUTHOR key), not {value:?}; `prikk format upgrade` without it moves a repository to 10"
                    )));
                }
            };
            mark_seen(&mut to_seen, "--to")?;
            continue;
        }
        if arg.starts_with('-') {
            return Err(unknown_argument("format upgrade", &arg));
        }
        if path.replace(arg).is_some() {
            return Err(CliError::Usage(
                "format upgrade accepts at most one path".to_string(),
            ));
        }
    }
    let root = match path {
        Some(path) => PathBuf::from(path),
        None => current_dir()?,
    };
    // The verdict is `prikk verify`'s own declaration, so an upgrade passes exactly when `prikk verify`
    // would exit 0 — not a second, hand-written reading of the report. Opened by the store, not here: a
    // populated repository whose marker is lost opens for this command alone (0.59.0 step K4).
    // **To 11 the verdict leaves out findings of what keys signed** (0.69.0 Series 1d, F1): the step only lets trust be removed, so it does not wait on the finding it answers.
    let findings_of_what_keys_signed_remain = std::cell::Cell::new(false);
    let upgraded_root = root.clone();
    let outcome = prikk_store::upgrade_repository_format_in_to(
        root,
        target,
        |report| match verify_verdict::first_true_condition(report) {
            Some(condition) => Err(condition.id.to_string()),
            None => Ok(()),
        },
        |report| match verify_verdict::first_true_condition_for_eleven(report) {
            Some(condition) => Err(condition.id.to_string()),
            None => {
                findings_of_what_keys_signed_remain
                    .set(verify_verdict::only_what_keys_signed_is_reported(report));
                Ok(())
            }
        },
    )
    .map_err(CliError::from)?;
    match outcome {
        prikk_store::FormatUpgradeOutcome::Upgraded { from, to: 11, .. } => {
            print_upgraded_to_eleven(from, findings_of_what_keys_signed_remain.get());
        }
        prikk_store::FormatUpgradeOutcome::Upgraded {
            from,
            to: 12,
            wrote_unaccepted_log,
        } => {
            print_upgraded_to_twelve(
                from,
                findings_of_what_keys_signed_remain.get(),
                wrote_unaccepted_log,
            );
        }
        prikk_store::FormatUpgradeOutcome::Upgraded { from, to, .. } => {
            println!("repository format: upgraded from {from} to {to}");
            println!(
                "note: it wrote the chain's anchor (.prikk/anchor/trust.container), the chain's witness when the repository had none, the marker and, through the verification it ran, the replay-verified cache (.prikk/cache/replay-verified-blocks.v1), and nothing else; \
                 prikk 0.62.0 and earlier refuse a format-{to} repository at open, and there is no downgrade"
            );
        }
        prikk_store::FormatUpgradeOutcome::MarkerRestored { to, anchor } => {
            print_marker_restored(to, anchor, &upgraded_root)
        }
        // `--to 11` over a lost marker (0.69.0 Series 5b, F1): the restore, then the move, each in its own words.
        prikk_store::FormatUpgradeOutcome::MarkerRestoredThenUpgraded {
            restored_to,
            anchor,
            to,
            wrote_unaccepted_log,
        } => {
            print_marker_restored(restored_to, anchor, &upgraded_root);
            if to == 12 {
                print_upgraded_to_twelve(
                    restored_to,
                    findings_of_what_keys_signed_remain.get(),
                    wrote_unaccepted_log,
                );
            } else {
                print_upgraded_to_eleven(restored_to, findings_of_what_keys_signed_remain.get());
            }
        }
        prikk_store::FormatUpgradeOutcome::AlreadyCurrent { format } => {
            println!("repository format: already {format}; nothing changed");
        }
        _ => {}
    }
    // 0.73.0: the log of work taken back is kept as it is, whatever it holds; where it still needs something, the last word is its own way out (never "move it aside")
    if let Some(sentence) =
        prikk_store::unaccepted_log_way_out_in(upgraded_root).map_err(CliError::from)?
    {
        println!("note: {sentence}");
    }
    Ok(())
}

/// What `format upgrade` prints for a restored marker (0.63.0, 0.69.0 Series 5): the three cases, and `--to 11`'s restore step (0.69.0 Series 5b, F1) says the same words.
fn print_marker_restored(
    to: u32,
    anchor: Option<prikk_store::AnchorLevelled>,
    root: &std::path::Path,
) {
    match (to, anchor) {
        (10, anchor) => {
            println!(
                "repository format: the format marker was lost or damaged, so the format it should name is not known. The chain's anchor (.prikk/anchor/trust.container) is here, so the repository is now format {to}"
            );
            // 0.64.0: whether it wrote the anchor, and by how many records. Where it did not, the anchor is not named.
            let written = match anchor {
                Some(levelled) => format!(
                    "it wrote the marker, through the verification it ran the replay-verified cache (.prikk/cache/replay-verified-blocks.v1), and the chain's anchor, which it brought \
                     from {} to {}; nothing else",
                    records(levelled.from),
                    levelled.to
                ),
                None => "it wrote the marker and, through the verification it ran, the replay-verified cache (.prikk/cache/replay-verified-blocks.v1), and nothing else".to_string(),
            };
            println!(
                "note: {written}. prikk 0.62.0 and earlier refuse a format-{to} repository at open, and there is no downgrade"
            );
        }
        (11, _) => {
            println!(
                "repository format: the format marker was lost or damaged, so the format it should name is not known. The chain holds a record that moves a retired key's point earlier, which only format 11 holds, so the repository is now format 11"
            );
            println!(
                "note: it wrote the marker and, through the verification it ran, the replay-verified cache (.prikk/cache/replay-verified-blocks.v1), and nothing else; \
                 prikk older than 0.69.0 refuses a format-11 repository at open (`unsupported format version: 11`), and there is no downgrade"
            );
        }
        (12, _) => {
            println!(
                "repository format: the format marker was lost or damaged, so the format it should name is not known. {}, which only format 12 holds, so the repository is now format 12",
                twelve_reason(root)
            );
            println!(
                "note: it wrote the marker and, through the verification it ran, the replay-verified cache (.prikk/cache/replay-verified-blocks.v1), and nothing else; \
                 prikk older than 0.72.0 refuses a format-12 repository at open (`unsupported format version: 12`), and there is no downgrade"
            );
        }
        (to, _) => {
            println!(
                "repository format: the format marker was lost or damaged, so the format it should name is not known. No chain anchor (.prikk/anchor/trust.container) is here, so the repository is now format {to}"
            );
            println!(
                "note: it wrote the marker and, through the verification it ran, the replay-verified cache (.prikk/cache/replay-verified-blocks.v1), and nothing else; \
                 prikk 0.60.0 and earlier refuse a format-{to} repository at open"
            );
            println!(
                "limit: a format-10 repository that lost its anchor as well as its marker also reads as format {to}, and nothing here can tell them apart; from then on the anchor no longer protects it. \
                 `prikk format upgrade` moves it to format 10 and makes a new anchor from the chain as it is now"
            );
        }
    }
}

/// **The reason a restore wrote 12** (0.73.0): the log of work taken back, the chain's retirement of an AUTHOR key, or both, as the restore read them.
fn twelve_reason(root: &std::path::Path) -> &'static str {
    match prikk_store::format_twelve_proofs_in(root.to_path_buf()) {
        Ok((true, true)) => {
            "The log of work taken back (.prikk/unaccepted.container) is here, and the chain holds a record that retires an AUTHOR key"
        }
        Ok((true, false)) => "The log of work taken back (.prikk/unaccepted.container) is here",
        _ => "The chain holds a record that retires an AUTHOR key",
    }
}

/// What `format upgrade --to 11` prints for a move to 11 (`findings_remain`: `verify` still reports findings of what keys signed).
fn print_upgraded_to_eleven(from: u32, findings_of_what_keys_signed_remain: bool) {
    if findings_of_what_keys_signed_remain {
        println!(
            "repository format: upgraded from {from} to 11; `prikk verify` still reports findings of what keys signed: the move you need is now possible (`prikk trust maintainer retire --key-id <id> --at <ref>=<block>`)"
        );
    } else {
        println!("repository format: upgraded from {from} to 11");
    }
    println!(
        "note: it wrote {anchor}the marker and, through the verification it ran, the replay-verified cache (.prikk/cache/replay-verified-blocks.v1), and nothing else. \
                 prikk older than 0.69.0 cannot open this repository any more: it says `unsupported format version: 11` and nothing else, and there is no downgrade; what a format-11 chain adds is the record that moves a retired key's point earlier (`prikk trust maintainer retire --key-id <id> --at <ref>=<block>`)",
        anchor = if from < 10 {
            "the chain's anchor (.prikk/anchor/trust.container), the chain's witness when the repository had none, "
        } else {
            ""
        }
    );
}

/// What `format upgrade --to 12` prints for a move to 12 (0.72.0): **it says what it wrote, what it does to every other program that opens this repository**, that there is no way back, and
/// what format 12 brings. `wrote_log`: this run made `.prikk/unaccepted.container` (it did not where an upgrade that stopped after it left the empty file; then the note does not name it).
fn print_upgraded_to_twelve(from: u32, findings_of_what_keys_signed_remain: bool, wrote_log: bool) {
    println!("repository format: upgraded from {from} to 12");
    if findings_of_what_keys_signed_remain {
        println!(
            "note: `prikk verify` still reports findings of what keys signed; the move did not wait on them"
        );
    }
    println!(
        "note: it wrote {anchor}the marker{log} and, through the verification it ran, the replay-verified cache (.prikk/cache/replay-verified-blocks.v1), and nothing else. \
         **Every program that opens this repository with a prikk older than 0.72.0 is refused from now on**: it says `unsupported format version: 12` and nothing else, and there is no downgrade; \
         what a format-12 repository adds is two commands: `prikk trust author retire --key-id <id>` (an AUTHOR key that was lost or stolen) and `prikk sync unaccept <patch-id>...` (accepted work taken back)",
        anchor = if from < 10 {
            "the chain's anchor (.prikk/anchor/trust.container), the chain's witness (.prikk/trust/witness.container) when the repository had none, "
        } else {
            ""
        },
        log = if wrote_log {
            ", the log of work taken back (.prikk/unaccepted.container, empty)"
        } else {
            ""
        }
    );
}

/// `1 record`, `3 records`.
fn records(count: usize) -> String {
    format!("{count} record{}", if count == 1 { "" } else { "s" })
}

/// `prikk format show [path] [--format json]` (0.62.0 Series 1): **the repository's format, read-only.** It opens the repository as every reader does and reads the marker:
/// no `verify`, no lock, no write, so it is cheap enough to run before every delivery. What every reader refuses (a lost or damaged marker, a number this prikk does not read)
/// it refuses, with the same `refusal-v1` id. `current` is this prikk's own format, so a script can decide without knowing which prikk it runs.
fn run_format_show(args: std::vec::IntoIter<String>) -> std::result::Result<(), CliError> {
    use crate::arg_scan::{flag_value, mark_seen};

    let mut path: Option<String> = None;
    let mut format_json = false;
    let mut args = args;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--format" => {
                let value = flag_value(&mut args, "format show --format")?;
                if value != "json" {
                    return Err(CliError::Usage(format!(
                        "format show --format does not support {value:?}"
                    )));
                }
                mark_seen(&mut format_json, "--format")?;
            }
            other if other.starts_with('-') => return Err(unknown_argument("format show", other)),
            other => {
                if path.replace(other.to_string()).is_some() {
                    return Err(CliError::Usage(
                        "format show accepts at most one path".to_string(),
                    ));
                }
            }
        }
    }
    let root = match path {
        Some(path) => PathBuf::from(path),
        None => current_dir()?,
    };
    let layout = open_repository(root)?;
    let format = layout.format().number();
    let current = prikk_store::RepositoryFormat::V10.number();
    if format_json {
        println!(
            "{{\"schema_version\": \"format-show-v1\", \"format\": {format}, \"current\": {current}}}"
        );
    } else {
        println!("repository format: {format}");
    }
    Ok(())
}

fn run_compact(args: Vec<String>) -> std::result::Result<(), CliError> {
    let root = current_dir()?;
    compact::run_compact(root, args)?;
    Ok(())
}

fn run_received(args: Vec<String>) -> std::result::Result<(), CliError> {
    let root = current_dir()?;
    received::run_received(root, args)?;
    Ok(())
}

fn run_trust(args: Vec<String>) -> std::result::Result<(), CliError> {
    let mut args = args.into_iter();
    match (args.next().as_deref(), args.next().as_deref()) {
        (Some("maintainer"), Some("add")) => {
            let mut key_id = None;
            let mut public_key = None;
            let mut format_json = false;
            while let Some(arg) = args.next() {
                match arg.as_str() {
                    "--key-id" => {
                        let value = flag_value(&mut args, "--key-id")?;
                        key_id.set_once("--key-id", value)?;
                    }
                    "--public-key" => {
                        let value = flag_value(&mut args, "--public-key")?;
                        public_key.set_once("--public-key", value)?;
                    }
                    "--format" => {
                        let value = flag_value(&mut args, "trust maintainer add --format")?;
                        if value != "json" {
                            return Err(CliError::Usage(format!(
                                "trust maintainer add --format does not support {value:?}"
                            )));
                        }
                        mark_seen(&mut format_json, "--format")?;
                    }
                    other => return Err(unknown_argument("trust maintainer add", other)),
                }
            }
            let key_id = key_id.ok_or_else(|| {
                CliError::Usage("trust maintainer add requires --key-id".to_string())
            })?;
            let public_key = public_key.ok_or_else(|| {
                CliError::Usage("trust maintainer add requires --public-key".to_string())
            })?;
            let root = current_dir()?;
            let layout = open_repository(root)?;
            let (adopted, newly_added) = add_trusted_maintainer(&layout, &key_id, &public_key)
                .map_err(|err| {
                    // 0.59.0 step G2a: an incomplete publication names its state's way out, as every other writer's refusal does. 0.60.0 J-1a: the
                    // refined error is classified by its variant (a key id bound to a different public key, a lock, an interrupted publication), and
                    // `main`'s one seam prints the document.
                    CliError::from(prikk_store::refine_incomplete_publication(&layout, err, None))
                })?;
            // RFC 138 §4.2 carried-defects B: a derived count, not the `policy: required=1`
            // literal that used to print here -- `MaintainerTrustPolicy` holds a `Vec` and nothing
            // else, so this line's job is to say how many, not to restate trust semantics that
            // `prikk trust maintainer list` already states correctly.
            let policy =
                load_maintainer_trust_policy_or_empty(&layout).map_err(CliError::from)?;
            if format_json {
                print_trust_add_json(&adopted, newly_added, policy.keys.len());
            } else {
                if newly_added {
                    println!("trusted maintainer key: {}", adopted.key_id);
                } else {
                    println!("maintainer key already trusted: {}", adopted.key_id);
                }
                println!("adopted maintainer keys: {}", policy.keys.len());
            }
            Ok(())
        }
        // RFC 102 Stage 5, design-v1.md §14.9: a supported interface for the revocation capability
        // that already existed as an undocumented hand-edit of the retired `policy.toml`. Not a new
        // capability -- see `trust_index.rs`'s own module doc for why the snapshot-container shape
        // makes this representable without a tombstone record.
        (Some("maintainer"), Some("remove")) => {
            let mut key_id = None;
            let mut plan_only = false;
            while let Some(arg) = args.next() {
                match arg.as_str() {
                    "--plan-only" => mark_seen(&mut plan_only, "--plan-only")?,
                    "--key-id" => {
                        let value = flag_value(&mut args, "--key-id")?;
                        key_id.set_once("--key-id", value)?;
                    }
                    other => return Err(unknown_argument("trust maintainer remove", other)),
                }
            }
            let key_id = key_id.ok_or_else(|| {
                CliError::Usage("trust maintainer remove requires --key-id".to_string())
            })?;
            let root = current_dir()?;
            let layout = open_repository(root)?;
            if plan_only {
                // 0.61.0 Series 3 part 3: what removal would stop verifying, by object kind. Writes nothing.
                // 0.68.0 Series 3 W2: the trust set is read once, by the plan, and a key that is not adopted in that one read is one sentence and exit 0 whenever it left
                // (it was read first here, and a removal landing between the two reads gave a refusal for the same condition).
                match prikk_store::plan_departure(&layout, &key_id, prikk_store::Departure::Remove)
                    .map_err(CliError::from)?
                {
                    prikk_store::Planned::Plan(plan) => {
                        crate::trust_retire::print_plan(&plan, "remove", true);
                    }
                    prikk_store::Planned::NothingToPlan { why } => {
                        println!("nothing to plan: {why}");
                    }
                }
                return Ok(());
            }
            // 0.69.0 Series 1b T2: the plan, the pair facts and the rule are of **one derivation of the trust set, read under the removal's lock**. They were read three times
            // before it (the plan, the key still adopted as another id, the key retired as another id), and a retirement that landed between those reads and the lock made the
            // line offer an `add` that is then refused. Nothing below reads the repository again.
            let done = prikk_store::remove_trusted_maintainer_planned(&layout, &key_id)
                .map_err(|err| prikk_store::refine_incomplete_publication(&layout, err, None).to_string())?;
            let (still, retired_as, plan) = (done.still_adopted, done.retired_as, done.plan);
            if let prikk_store::Removal::NothingToDo { why } = &done.removal {
                // 0.68.0 Series 3b: the plan's own sentence (`nothing to plan: …`), from the one derivation the verb read; a retired key is refused above, not said here.
                println!("nothing to do: {why}");
            } else {
                println!("revoked maintainer key: {key_id}");
                // What stops is what the plan found, from the derivation the removal acted on. Where the plan could not be made, the words say what is true without it.
                let stops_nothing = matches!(&plan, Some(Ok(plan)) if plan.stops.is_empty());
                let stopped = if stops_nothing {
                    format!("nothing stops verifying: no object a local ref reaches depends on {key_id}")
                } else if still.is_some() {
                    format!("what was signed under {key_id} stops verifying (`prikk verify` lists it)")
                } else {
                    // 0.59.0 step G2a: what a revocation does to history, said where it happens.
                    "everything it signed stops verifying (`prikk verify` lists it)".to_string()
                };
                match &retired_as {
                    Some(other) => {
                        println!("{stopped}, and it is not added back: its key was retired as {other}");
                    }
                    // 0.69.0 Series 1c (C8): while another id holds the key adopted, **the id is not added back** (one public key is adopted under one key id only). The way to
                    // have this id adopted in its place is the one `add` measured: remove the holder, then add this id (what the holder signed stops verifying).
                    None if still.is_some() => {
                        let holders = still.as_ref().map_or_else(String::new, |still| still.ids_in_words());
                        let removes: Vec<String> = still.iter().flat_map(|still| &still.ids).map(|id| format!("`prikk trust maintainer remove --key-id {id}`")).collect();
                        println!(
                            "{stopped}, and {key_id} is not added back while its key is adopted as {holders} (one public key is adopted under one key id only). To have {key_id} adopted in place of {holders}: {}, then `prikk trust maintainer add --key-id {key_id} --public-key <hex>` with its original public key (what {holders} signed then stops verifying, and what {key_id} signed verifies again)",
                            removes.join(" and ")
                        );
                    }
                    None => {
                        let back = if stops_nothing { "adds the id back" } else { "restores it" };
                        println!(
                            "{stopped}; `prikk trust maintainer add --key-id {key_id} --public-key <hex>` with its original public key {back}"
                        );
                    }
                }
                if let Some(still) = &still {
                    crate::trust_retire::print_still_adopted(&key_id, "removing", still);
                }
                crate::trust_retire::print_after_removal(plan);
            }
            Ok(())
        }
        // 0.61.0 Series 3: one unsigned record each; neither reads a seed (`trust_retire.rs`).
        // 0.61.0 Series 4: a statement is signed with no repository open; `apply` reads no seed.
        (Some("statement"), Some(action)) => crate::trust_statement::run_statement(action, &mut args),
        (Some("import"), Some(file)) => crate::trust_record::run_import(file, &mut args),
        (Some("export"), Some(file)) => crate::trust_record::run_export(file, &mut args),
        (Some("apply"), Some(file)) => crate::trust_statement::run_apply(file, &mut args),
        // 0.70.0 K1: the author keys this repository has recorded; read only. `trust author` with anything else is a usage error naming `list`.
        (Some("author"), Some("list")) => crate::trust_author::run_list(&mut args),
        // 0.72.0 Series 3: one unsigned record of the trust chain (format 12); reads no seed.
        (Some("author"), Some("retire")) => crate::trust_author::run_retire(&mut args),
        (Some("author"), _) => Err(crate::trust_author::usage()),
        (Some("maintainer"), Some("retire")) => crate::trust_retire::run_retire(&mut args),
        (Some("maintainer"), Some("rotate")) => crate::trust_retire::run_rotate(&mut args),
        // RFC 138: a read surface over a policy already loaded on every seal -- no new read, no
        // new state, no change to adoption, revocation, or what `seal` requires. An empty policy
        // is a successful empty result (§7.3), never an error, which is why this reads through
        // `load_maintainer_trust_policy_or_empty` rather than `load_maintainer_trust_policy`.
        (Some("maintainer"), Some("list")) => {
            let mut format_json = false;
            while let Some(arg) = args.next() {
                match arg.as_str() {
                    "--format" => {
                        let value = flag_value(&mut args, "trust maintainer list --format")?;
                        if value != "json" {
                            return Err(CliError::Usage(format!(
                                "trust maintainer list --format does not support {value:?}"
                            )));
                        }
                        mark_seen(&mut format_json, "--format")?;
                    }
                    other => return Err(unknown_argument("trust maintainer list", other)),
                }
            }
            let root = current_dir()?;
            let layout = open_repository(root)?;
            // 0.61.0 Series 2 part 4: the chain and the trust tip, and the block a statement names (the tip block of the current branch). **No seed is read.**
            // 0.67.0 N1: the keys and the chain from one derivation, so the two always held together.
            let (policy, chain) =
                prikk_store::maintainer_trust_listing(&layout).map_err(CliError::from)?;
            let block = statement_block(&layout, chain.format_has_a_chain);
            if format_json {
                print_trust_list_json(&policy, &chain, &block);
            } else {
                print_trust_list(&policy, &chain, &block);
            }
            Ok(())
        }
        // RFC 138 §7.2, amended 2026-10-14: a trusted key exits `0`; "not trusted" now exits `1`
        // alongside an unreadable policy (both mean "do not proceed"), not `0` as §7.2 first ruled
        // -- the original ruling let `check && …` proceed for an untrusted key, a misreading that
        // fails open on a trust question. `2` is unchanged: a missing or malformed `--key-id`.
        // "Not trusted" still prints its answer and never travels as an error: no `error:` line.
        // 0.53.0 step 1, item 1: arms `main`'s own silent-exit seam (`arm_silent_exit`) instead of
        // calling `std::process::exit` directly, and returns an ordinary `Ok(())` below -- so
        // `main`'s own epilogue (`warn_anchor_fallbacks`) runs on this path too, same as every other
        // command, in case something is ever added there that this path should also see.
        (Some("maintainer"), Some("check")) => {
            let mut key_id = None;
            let mut format_json = false;
            while let Some(arg) = args.next() {
                match arg.as_str() {
                    "--key-id" => {
                        let value = flag_value(&mut args, "--key-id")?;
                        key_id.set_once("--key-id", value)?;
                    }
                    "--format" => {
                        let value = flag_value(&mut args, "trust maintainer check --format")?;
                        if value != "json" {
                            return Err(CliError::Usage(format!(
                                "trust maintainer check --format does not support {value:?}"
                            )));
                        }
                        mark_seen(&mut format_json, "--format")?;
                    }
                    other => return Err(unknown_argument("trust maintainer check", other)),
                }
            }
            let key_id = key_id.ok_or_else(|| {
                CliError::Usage("trust maintainer check requires --key-id".to_string())
            })?;
            // 0.67.0 Series 3 C8: the argument is named, not called a signature.
            if let Some(problem) = prikk_store::key_id_argument_problem("--key-id", &key_id) {
                return Err(CliError::Usage(problem));
            }
            let root = current_dir()?;
            let layout = open_repository(root)?;
            let policy =
                load_maintainer_trust_policy_or_empty(&layout).map_err(CliError::from)?;
            let found = policy.keys.iter().find(|key| key.key_id == key_id);
            if format_json {
                print_trust_check_json(&key_id, found);
            } else {
                print_trust_check(&key_id, found);
            }
            if found.is_none() {
                // Deliberately bypasses the `Result<(), CliError>` channel, not a fourth
                // `CliError` variant (`commands.rs`'s own "no fourth variant" rule): every `Err`
                // reaching `main` prints an `error:` line, which a negative-but-successful answer
                // must not get. Arms the silent-exit seam (see its own doc comment, near the top of
                // this file) instead of calling `std::process::exit` directly, so `main`'s own
                // epilogue still runs before the process actually exits.
                arm_silent_exit(1);
            }
            Ok(())
        }
        _ => Err(CliError::Usage(
            "usage: prikk trust maintainer add --key-id <key-id> --public-key <64-hex> [--format json]\n       \
             prikk trust maintainer remove --key-id <key-id>\n       \
             prikk trust maintainer list [--format json]\n       \
             prikk trust maintainer check --key-id <key-id> [--format json]\n       \
             prikk trust author list [--format json]"
                .to_string(),
        )),
    }
}

/// `status: `--format json` (RFC 140) edits `status`'s own long-standing "accept no arguments"
/// ruling (RFC 121 §3) rather than opening a gap in it -- `run_status_adapter`
/// (`commands.rs`) still refuses everything except this one flag. Dispatches to the prose form
/// (which since 0.71.0 lists up to ten queued commits, by `queued_commit_summaries`, and still never
/// calls the RFC 140 enumeration: RFC 140 §5) or the JSON form (`run_status_json`, below), never both.
fn run_status(format_json: bool) -> std::result::Result<(), CliError> {
    if format_json {
        return run_status_json();
    }
    let root = current_dir()?;
    let layout = open_repository(root)?;
    let wal = Wal::for_layout(&layout, DEFAULT_ACTIVE_NAME);
    let replay = wal.replay().map_err(CliError::from)?;
    println!("prikk repository: {}", layout.prikk_dir().display());
    let ref_store = RefStore::new(layout.clone());
    let main_ref = ref_store
        .read_current_ref_state_id_judged("heads/main")
        .map_err(CliError::from)?;
    println!("active WAL records: {}", replay.records.len());
    println!(
        "trailing partial WAL bytes: {}",
        replay.trailing_partial_bytes
    );
    match main_ref {
        Some(id) => println!("heads/main RefState: {id}"),
        None => println!("heads/main RefState: <not published>"),
    }
    // RFC 151 increment 2: the branch every `--ref` default resolves to, beside the `heads/main`
    // line above (which reports that one branch by name, and stays).
    println!(
        "{}",
        current_branch::current_branch_line(
            &layout,
            current_branch::branch_you_are_on(&layout).as_deref()
        )
    );
    // RFC 136 §10.3b.2: `status` reports the provisional-worktree marker.
    if let Some(provisional) = prikk_store::provisional_worktree(&layout).map_err(CliError::from)? {
        println!(
            "provisional worktree: materialized from the snapshot of {} on {}; not replay-verified \
             — run prikk verify",
            provisional.block_id, provisional.ref_name
        );
    }
    // Checkout-refusal round §2.4: `status` reports a checkout or switch that stopped part-way.
    let current = current_branch::defaulted_current_branch(&layout);
    if let Some(routes) = output::status::interrupted_routes(&layout, current.as_deref())? {
        println!(
            "interrupted materialization: a checkout or branch switch stopped part-way; move aside \
             any file it named, then run {}",
            routes.join(" or ")
        );
    }
    // DC-66 criterion 7: report the queued patch count and the ref the queue targets, distinct from
    // `replay.records.len()` (a raw count with no ownership) and `heads/main RefState` (the last
    // *sealed* state, not what an active queue is targeting).
    if replay.records.is_empty() {
        println!("queued patches: 0");
    } else {
        let target = match read_active_ref_metadata(&layout).map_err(CliError::from)? {
            ActiveRefMetadata::Valid(ref_name) => ref_name,
            ActiveRefMetadata::Missing => "<missing metadata>".to_string(),
            ActiveRefMetadata::Invalid(_) => "<malformed metadata>".to_string(),
        };
        println!(
            "queued patches: {} targeting {target}",
            replay.records.len()
        );
        // 0.71.0 Series 1b: the queued commits, oldest first (short id, the first line of the message, the number of operations): at most 10, then how to list the rest. Control
        // characters are shown escaped (`\n`, `\u{1b}`), as a wrong magic is named. A queue that cannot be read is said so, in one line, and `status` goes on.
        print_queued_commits(&replay);
        // DC-57 (NFR-PERF-02): extends DC-66's existing queue report rather than inventing a second
        // reporting path, per app-requirements §6.3 ("status must recommend sealing").
        let thresholds = ActivePatchThresholds::from_env()?;
        if replay.records.len() >= thresholds.limit {
            println!(
                "warning: active patches ({}) at or above the configured hard limit ({}); \
                 commit is blocked until you run `prikk seal`",
                replay.records.len(),
                thresholds.limit
            );
        } else if replay.records.len() >= thresholds.warn {
            println!(
                "warning: active patches ({}) at or above the recommended threshold ({}); \
                 consider running `prikk seal`",
                replay.records.len(),
                thresholds.warn
            );
        }
    }
    // RFC 166 D3: the one classification `verify`/`doctor` already use, so a blocking condition the
    // next `commit`/`seal` would refuse over is visible here first, before the user attempts it. A
    // stale witness a connectivity-confirmed drain already explains reads as `NoWitness` here (item
    // 1's own "exactly as 0.48.0" case) and stays silent -- RFC 166 §13 item 16: that note is
    // `doctor`'s alone.
    {
        let (refusal, pending) = next_commit_refusal(&layout, &replay)?;
        if let Some(reason) = refusal {
            println!("warning: the next commit or seal will refuse: {reason}");
        } else if pending {
            // RFC 166 §13 item 13: a queued commit that was durably written but never confirmed --
            // interrupted right after its own append, or written by an older prikk. Honest either
            // way: the two cannot be told apart.
            println!(
                "note: a queued commit was already written but not confirmed, either because a \
                 previous command was interrupted after its own durable write or because an \
                 older prikk wrote it"
            );
        }
    }
    Ok(())
}

/// **Why the next `commit` or `seal` will refuse, and whether a queued commit was written and never confirmed** (RFC 166 D3; 0.73.0 part 15). The reason is the one `commit` meets first: the
/// classification of the last commit and the witness, then the shape of the queue (a damaged record, an incomplete end), each asked of the function `commit` asks it of. A damaged record
/// with sound ones behind it says that `prikk verify` names the way out. Text and JSON of `status` print this one string.
fn next_commit_refusal(
    layout: &RepositoryLayout,
    replay: &prikk_store::WalReplay,
) -> std::result::Result<(Option<String>, bool), CliError> {
    let owning_ref = read_active_ref_metadata(layout).map_err(CliError::from)?;
    let witness = prikk_store::read_witness(layout, DEFAULT_ACTIVE_NAME).map_err(CliError::from)?;
    let verdict =
        prikk_store::classify(layout, replay, &owning_ref, &witness).map_err(CliError::from)?;
    let from_the_verdict = prikk_store::write_refusal_reason(
        &verdict,
        Some(prikk_store::RestoreRefusalContext {
            layout,
            witness: &witness,
            queued_count: replay.records.len(),
        }),
    );
    let reason = from_the_verdict.or_else(|| {
        replay.write_refusal_reason().map(|reason| {
            if replay.damaged_record_refusal().is_some() {
                format!("{reason}; `prikk verify` names the way out")
            } else {
                reason
            }
        })
    });
    let pending = reason.is_none() && matches!(verdict, prikk_store::Verdict::Pending { .. });
    Ok((reason, pending))
}

/// How many queued commits the text of `status` lists before it says how to list the rest.
const STATUS_QUEUED_COMMITS_LISTED: usize = 10;

/// The queued commits of `status`'s text (0.71.0 Series 1b). Nothing for an empty queue (the caller does not reach this).
fn print_queued_commits(replay: &prikk_store::WalReplay) {
    match prikk_store::queued_commit_summaries(replay, STATUS_QUEUED_COMMITS_LISTED) {
        Ok(commits) => {
            for commit in &commits {
                let id = commit.patch_id.to_string();
                let shown: String = match commit.message.as_deref() {
                    Some(message) => output::visible::first_line_visible(message),
                    None => "<no message>".to_string(),
                };
                let operations = if commit.operation_count == 1 {
                    "1 operation".to_string()
                } else {
                    format!("{} operations", commit.operation_count)
                };
                println!("  {} {}  ({operations})", id.get(..8).unwrap_or(&id), shown);
            }
            let more = replay.records.len().saturating_sub(commits.len());
            if more > 0 {
                println!("  and {more} more: `prikk status --format json` lists all of them");
            }
        }
        Err(error) => println!(
            "  the queued commits are not listed: one of them cannot be read ({error}); `prikk verify` says what is wrong"
        ),
    }
}

/// `status --format json` (RFC 140 §2/§6): `status-report-v1`, carrying everything the prose form
/// above does, plus the queue enumeration the prose form cannot (RFC 140's own reason to exist).
/// Independent of `run_status`'s prose body above by design, the same way
/// `print_trust_list`/`print_trust_list_json` are independent functions rather than one refactored
/// into the other (RFC 138) -- so a future prose-wording change cannot silently reach into this
/// function's own JSON shape, and vice versa.
fn run_status_json() -> std::result::Result<(), CliError> {
    let root = current_dir()?;
    let layout = open_repository(root)?;
    let wal = Wal::for_layout(&layout, DEFAULT_ACTIVE_NAME);
    let replay = wal.replay().map_err(CliError::from)?;
    let ref_store = RefStore::new(layout.clone());
    let main_ref = ref_store
        .read_current_ref_state_id_judged("heads/main")
        .map_err(CliError::from)?;
    let provisional = prikk_store::provisional_worktree(&layout).map_err(CliError::from)?;
    let current = current_branch::defaulted_current_branch(&layout);
    let interrupted = output::status::interrupted_routes(&layout, current.as_deref())?;
    let (refusal, _pending) = next_commit_refusal(&layout, &replay)?;

    if replay.records.is_empty() {
        print_status_json(
            &layout,
            replay.records.len(),
            replay.trailing_partial_bytes,
            main_ref,
            current_branch::branch_you_are_on(&layout).as_deref(),
            provisional.as_ref(),
            interrupted.as_deref(),
            None,
            None,
            &[],
            None,
            refusal.as_deref(),
        );
        return Ok(());
    }

    let target = match read_active_ref_metadata(&layout).map_err(CliError::from)? {
        ActiveRefMetadata::Valid(ref_name) => QueueTarget::Ref(ref_name),
        ActiveRefMetadata::Missing => QueueTarget::MissingMetadata,
        ActiveRefMetadata::Invalid(_) => QueueTarget::MalformedMetadata,
    };
    // DC-57 (NFR-PERF-02): the same thresholds the prose form reads, rendered as a status rather
    // than prose text.
    let thresholds = ActivePatchThresholds::from_env()?;
    let threshold_status = if replay.records.len() >= thresholds.limit {
        QueueThresholdStatus::HardLimit
    } else if replay.records.len() >= thresholds.warn {
        QueueThresholdStatus::Warn
    } else {
        QueueThresholdStatus::None
    };

    // RFC 140 §5: this is the full derivation (every queued patch, with its operations) the prose path
    // above never performs; the prose lists at most ten commits. Reached only because `--format json`
    // was requested and the queue is non-empty.
    let queue = enumerate_queue(&layout).map_err(CliError::from)?;

    print_status_json(
        &layout,
        replay.records.len(),
        replay.trailing_partial_bytes,
        main_ref,
        current_branch::branch_you_are_on(&layout).as_deref(),
        provisional.as_ref(),
        interrupted.as_deref(),
        Some(&target),
        Some((&threshold_status, thresholds.warn, thresholds.limit)),
        &queue.patches,
        queue.already_sealed_in,
        refusal.as_deref(),
    );
    Ok(())
}

/// DC-57 (NFR-PERF-02): active-patch warn/hard-block thresholds, read once from the environment and
/// validated together — a warn threshold above the hard limit, a non-numeric value, or zero for
/// either is rejected rather than silently kept at the default (the same fail-closed precedent as
/// `PRIKK_AUTHOR_KEY_ID`/`PRIKK_AUTHOR_SEED_FILE`). Per-invocation only; never persisted in the
/// repository — a durable policy belongs to a future general configuration increment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ActivePatchThresholds {
    warn: usize,
    limit: usize,
}

/// NFR-PERF-02's default warn threshold. The hard-block default,
/// [`prikk_store::DEFAULT_ACTIVE_PATCH_LIMIT`], is owned by `prikk-store` since it is also the
/// fallback baked into `WorktreePatchCommitOptions::file_level`/`prefer_text_edits`; this constant
/// has no store-side counterpart to share, since only the CLI's `status` output ever consults it.
const DEFAULT_ACTIVE_PATCH_WARN: usize = 800;

impl ActivePatchThresholds {
    fn from_env() -> std::result::Result<Self, String> {
        let warn =
            parse_active_patch_threshold_env("PRIKK_ACTIVE_PATCH_WARN", DEFAULT_ACTIVE_PATCH_WARN)?;
        let limit = parse_active_patch_threshold_env(
            "PRIKK_ACTIVE_PATCH_LIMIT",
            DEFAULT_ACTIVE_PATCH_LIMIT,
        )?;
        if warn > limit {
            return Err(format!(
                "PRIKK_ACTIVE_PATCH_WARN ({warn}) must not exceed PRIKK_ACTIVE_PATCH_LIMIT ({limit})"
            ));
        }
        Ok(Self { warn, limit })
    }
}

/// Parse one active-patch threshold environment variable, failing closed (never silently defaulting)
/// on anything present but malformed: non-numeric, or zero.
fn parse_active_patch_threshold_env(
    name: &str,
    default: usize,
) -> std::result::Result<usize, String> {
    let Ok(raw) = std::env::var(name) else {
        return Ok(default);
    };
    let trimmed = raw.trim();
    let value: usize = trimmed
        .parse()
        .map_err(|_| format!("{name} must be a positive integer, got {raw:?}"))?;
    if value == 0 {
        return Err(format!("{name} must be greater than zero, got 0"));
    }
    Ok(value)
}

fn run_log(args: Vec<String>) -> std::result::Result<(), CliError> {
    let args = parse_log_args(args)?;
    let layout = open_repository(args.root)?;
    // RFC 132 refusal sweep, rule 4, as amended by RFC 147 §2i: an explicit absent ref refuses; the current branch of a fresh repository keeps its empty history,
    // named explicitly or left implicit. Resolved through `resolve_point` (0.56.0 step 0): a name that is neither ref-shaped nor block-shaped refuses by name, and
    // a block id that names no block is `point-not-found`.
    if let Some(explicit) = &args.ref_name {
        if !current_branch::is_unpublished_current_branch(&layout, explicit)? {
            let point =
                prikk_store::resolve_point(&layout, explicit, prikk_store::ReceivedRefs::Read)
                    .map_err(CliError::from)?;
            // 0.73.0: a block id is a point of the history (its blocks, from it to the root); it holds no positions, because it is no ref.
            if point.kind == prikk_store::PointKind::Block && args.positions {
                return Err(crate::refusal::point_not_found(format!(
                    "{explicit} is a block id, and a block is not a ref: it has no positions; \
                     `prikk log --ref {explicit}` lists its history"
                )));
            }
        }
    }
    let ref_name = current_branch::resolve_ref(&layout, args.ref_name)?;
    // 0.60.0 J-2c (RFC 174 §4.7): `--paths` reads a ref this repository published; a received ref's blocks are read one at a time by `show`.
    if args.paths && ref_name.starts_with("remotes/") {
        return Err(CliError::Failure(format!(
            "log --paths does not read a received ref ({ref_name}); `prikk show <block>` gives the paths of one of its blocks"
        )));
    }
    // 0.60.0 J-2d: the same for `--after` (a received ref's range is not read as this repository's own).
    if args.after.is_some() && ref_name.starts_with("remotes/") {
        return Err(CliError::Failure(format!(
            "log --after does not read a received ref ({ref_name}); `prikk log --ref {ref_name}` lists it from its tip"
        )));
    }
    let current = current_branch::branch_you_are_on(&layout);
    if args.positions {
        // What `log` listed before 0.73.0: every state the ref held here (`log-report-v1`). Received refs have no ref-log chain of their own
        // (`received.rs`'s single-overwrite pointer) and their RefStates carry the origin's name: they are read by their own function.
        let positions = if ref_name.starts_with("remotes/") {
            load_received_ref_positions(&layout, &ref_name, args.limit).map_err(CliError::from)?
        } else {
            load_ref_positions(&layout, &ref_name, args.limit).map_err(CliError::from)?
        };
        let held_blocks: std::collections::BTreeSet<prikk_object::ObjectId> = positions
            .entries
            .iter()
            .map(|entry| entry.block_id)
            .collect();
        let recognized =
            prikk_store::recognizing_claims(&layout, &held_blocks).map_err(CliError::from)?;
        if args.format_json {
            print_positions_json(&layout, &positions, current.as_deref(), None, &recognized);
        } else {
            print_positions(&layout, &positions, current.as_deref(), None, &recognized);
        }
        return Ok(());
    }
    let history = if let Some(after) = args.after {
        load_history_after(&layout, &ref_name, after, args.limit)?
    } else {
        prikk_store::load_block_history(&layout, &ref_name, args.limit).map_err(CliError::from)?
    };
    let block_ids: Vec<prikk_object::ObjectId> =
        history.entries.iter().map(|entry| entry.block_id).collect();
    let held_blocks: std::collections::BTreeSet<prikk_object::ObjectId> =
        block_ids.iter().copied().collect();
    let recognized =
        prikk_store::recognizing_claims(&layout, &held_blocks).map_err(CliError::from)?;
    let operations = if args.paths {
        Some(prikk_store::load_history_operations(&layout, &block_ids).map_err(CliError::from)?)
    } else {
        None
    };
    if args.format_json {
        print_block_history_json(
            &layout,
            &history,
            current.as_deref(),
            operations.as_deref(),
            &recognized,
        );
    } else {
        print_block_history(
            &layout,
            &history,
            current.as_deref(),
            operations.as_deref(),
            &recognized,
        );
    }
    Ok(())
}

/// `log --after <block>` (0.60.0 J-2d, RFC 174 Amendment 1 item 3): the blocks after the named one, up to the tip of the point. **A block the repository lacks is
/// `point-not-found`; a block the history of the point does not list is `not-an-ancestor`**, whose message names rebuilding from the root. Since 0.73.0 the history is
/// the mainline, for a branch, a tag and a block id alike.
fn load_history_after(
    layout: &prikk_store::RepositoryLayout,
    ref_name: &str,
    after: prikk_object::ObjectId,
    limit: usize,
) -> std::result::Result<prikk_store::BlockHistory, CliError> {
    use prikk_store::ObjectReader;
    // 0.61.0 Series 1 part 3 (external 061 §3.2): an object of another kind (a patch id, a RefState id) is `point-not-found`, as in every other reader (J-1c); it was
    // an object-type mismatch, which no raise site classified (`refused`).
    match prikk_store::FileObjectStore::new(layout.clone())
        .read_object(after)
        .map_err(CliError::from)?
    {
        None => {
            return Err(crate::refusal::point_not_found(format!(
                "{after} names no block this repository holds; `log --after` takes a block id `prikk log` listed"
            )));
        }
        Some(envelope) if envelope.object_type != prikk_object::ObjectType::Block => {
            let type_name = envelope.object_type.name();
            let article = if type_name.starts_with(['a', 'e', 'i', 'o', 'u']) {
                "an"
            } else {
                "a"
            };
            return Err(crate::refusal::point_not_found(format!(
                "object {after} is {article} {type_name}, not a block; `log --after` takes a block id `prikk log` listed"
            )));
        }
        Some(_) => {}
    }
    match prikk_store::load_block_history_after(layout, ref_name, after, limit)
        .map_err(CliError::from)?
    {
        prikk_store::HistoryAfter::Listed(history) => Ok(history),
        prikk_store::HistoryAfter::NotListed { in_history } => {
            let why = if in_history {
                format!(
                    "block {after} is behind {ref_name} only through the other side of a merge, so the history `prikk log --ref {ref_name}` lists does not hold it and there is no range after it; \
                     `prikk log --ref {after}` lists that side"
                )
            } else {
                format!("block {after} is not in the history of {ref_name}")
            };
            Err(crate::refusal::not_an_ancestor(format!(
                "{why}; to build the index again from the root, run `prikk log --ref {ref_name} --paths` without --after"
            )))
        }
        // `HistoryAfter` is `#[non_exhaustive]`: an answer a later version adds is one this command cannot read.
        _ => Err(CliError::Failure(
            "log --after: the history gave an answer this version of prikk does not read"
                .to_string(),
        )),
    }
}

fn run_merge_evidence(args: Vec<String>) -> std::result::Result<(), CliError> {
    let args = parse_merge_evidence_args(args)?;
    let layout = open_repository(args.root)?;
    let report = prepare_merge_evidence(
        &layout,
        args.baseline_block_id,
        merge_target_from_arg(args.left_target),
        merge_target_from_arg(args.right_target),
    )
    .map_err(CliError::from)?;
    print_merge_evidence(&report);
    Ok(())
}

/// `prikk show` (RFC 142): what a block or patch changed. Exit `0` whichever way it resolves
/// (RFC 121) -- a block that changed nothing (zero patches) is a valid answer, not a failure.
fn run_show(args: Vec<String>) -> std::result::Result<(), CliError> {
    let show_args = parse_show_args(args)?;
    let layout = open_repository(current_dir()?)?;
    let patches = show(&layout, show_args.id).map_err(CliError::from)?;
    // 0.60.0 J-2d (RFC 172 §3E): the claims that recognize this block, from the claim container; none for a patch id.
    let recognized =
        prikk_store::recognizing_claims(&layout, &std::collections::BTreeSet::from([show_args.id]))
            .map_err(CliError::from)?;
    let recognized_by = recognized.get(&show_args.id).map_or(&[][..], Vec::as_slice);
    if show_args.format_json {
        print_show_json(&patches, recognized_by);
    } else {
        print_show(&patches, recognized_by);
    }
    Ok(())
}

fn run_merge_plan(args: Vec<String>) -> std::result::Result<(), CliError> {
    let args = parse_merge_plan_args(args)?;
    let layout = open_repository(args.root)?;
    let plan = prepare_merge_plan(
        &layout,
        args.baseline_block_id,
        merge_target_from_arg(args.left_target),
        merge_target_from_arg(args.right_target),
    )
    .map_err(CliError::from)?;
    if args.format_json {
        crate::output::print_merge_plan_json(&plan)?;
    } else {
        print_merge_plan(&plan);
    }
    Ok(())
}

fn merge_target_from_arg(target: MergeEvidenceTargetArg) -> MergeEvidenceTarget {
    match target {
        MergeEvidenceTargetArg::Block(block_id) => MergeEvidenceTarget::Block(block_id),
        // DC-85: a `--left-ref`/`--right-ref` value can name a received ref too, so evidence/plan
        // previews reach the same source a `merge` invocation would — same prefix-routing shape as
        // `run_log`'s `remotes/` dispatch, not `run_verify`/`branch list`'s list-both shape, since
        // this resolves one specific input rather than showing everything.
        MergeEvidenceTargetArg::Ref(ref_name) if ref_name.starts_with("remotes/") => {
            MergeEvidenceTarget::ReceivedRef(ref_name)
        }
        MergeEvidenceTargetArg::Ref(ref_name) => MergeEvidenceTarget::Ref(ref_name),
    }
}

fn run_inverse_plan(args: Vec<String>) -> std::result::Result<(), CliError> {
    let args = parse_inverse_plan_args(args)?;
    let layout = open_repository(args.root)?;
    let ref_name = current_branch::resolve_ref(&layout, args.ref_name)?;
    let plan = prepare_patch_inverse_plan(&layout, &ref_name).map_err(CliError::from)?;
    print_patch_inverse_plan(&layout, &plan);
    Ok(())
}

fn run_rollback_preview(args: Vec<String>) -> std::result::Result<(), CliError> {
    let args = parse_rollback_preview_args(args)?;
    let layout = open_repository(args.root)?;
    let ref_name = current_branch::resolve_ref(&layout, args.ref_name)?;
    let plan = prepare_rollback_preview(&layout, &ref_name).map_err(CliError::from)?;
    print_rollback_preview_plan(&layout, &plan);
    Ok(())
}

fn run_rollback_draft(args: Vec<String>) -> std::result::Result<(), CliError> {
    let args = parse_rollback_draft_args(args)?;
    let layout = open_repository(args.root)?;
    layout.require_current_format().map_err(CliError::from)?;
    let signer = author_signer_from_env();
    // 0.64.0 Series 2d C1: as `commit`.
    let lock =
        ActiveLock::acquire_for_write(&layout, DEFAULT_ACTIVE_NAME).map_err(CliError::from)?;
    let ref_name = current_branch::resolve_ref_for_write(&layout, args.ref_name)?;
    let signer = signer?;
    let appended =
        append_rollback_draft_under_lock(&layout, &lock, &ref_name, &args.message, &signer);
    drop(lock);
    let report = appended.map_err(|err| {
        if trust_author::is_the_retired_key_refusal(&err) {
            // 0.72.0: as `commit`, the store's refusal made whole with the key's files by path.
            CliError::Refused(crate::refusal::Refusal::new(
                crate::refusal::AUTHOR_KEY_RETIRED,
                trust_author::retired_key_sentence(
                    prikk_store::AuthorSigner::key_id(&signer),
                    "rollback-draft",
                ),
            ))
        } else {
            CliError::from(err)
        }
    })?;
    print_rollback_draft_report(&layout, &report);
    Ok(())
}

fn run_rollback_draft_verify(args: Vec<String>) -> std::result::Result<(), CliError> {
    let args = parse_rollback_draft_verify_args(args)?;
    let layout = open_repository(args.root)?;
    let ref_name = current_branch::resolve_ref(&layout, args.ref_name)?;
    let report = verify_active_rollback_draft(&layout, &ref_name).map_err(CliError::from)?;
    print_rollback_draft_verification(&layout, &report);
    Ok(())
}

fn run_worktree_status(args: Vec<String>) -> std::result::Result<(), CliError> {
    let args = parse_worktree_status_args(args)?;
    let layout = open_repository(args.root)?;
    // RFC 132 refusal sweep, rule 4, as amended by RFC 147 §2i: an explicit absent ref refuses; the
    // current branch of a fresh repository keeps its answer, named explicitly or left implicit.
    if let Some(explicit) = &args.ref_name {
        if !current_branch::is_unpublished_current_branch(&layout, explicit)? {
            prikk_store::require_existing_ref(
                &layout,
                explicit,
                prikk_store::ReceivedRefs::LeftToNameValidation,
            )
            .map_err(CliError::from)?;
        }
    }
    let ref_name = current_branch::resolve_ref(&layout, args.ref_name)?;
    // J-1c: a point the command cannot read at (a block id, a tag or a received ref where it needs a local branch) is `point-not-found`; the
    // sentence is the store's own (`invalid name: ref <x> is not a local branch ref; …`).
    let report = worktree_status(&layout, &ref_name).map_err(|error| match error {
        prikk_error::PrikkError::InvalidName(_) => {
            crate::refusal::point_not_found(error.to_string())
        }
        other => CliError::from(other),
    })?;
    // RFC 144 §4o.3: `--format json` is an alternate rendering of the same report, not a different
    // command -- the exit-code contract below (refuse when the worktree has changes) is unchanged
    // by format, matching `verify --format json`'s own precedent of leaving exit-code semantics
    // format-independent.
    let current = current_branch::branch_you_are_on(&layout);
    if args.format_json {
        print_worktree_status_json(&layout, &report, current.as_deref());
    } else {
        print_worktree_status(&layout, &report, current.as_deref());
    }
    if report.is_clean() {
        Ok(())
    } else {
        Err("worktree has changes against the baseline"
            .to_string()
            .into())
    }
}

/// RFC 136 §10.3b.4: one stderr line per snapshot a read-only report could not anchor at.
pub(crate) fn warn_anchor_fallbacks<'a>(
    fallbacks: impl Iterator<Item = &'a prikk_store::SnapshotAnchorFallback>,
) {
    for fallback in fallbacks {
        eprintln!("{fallback}");
    }
}

/// 0.63.0 Series 3e F9 (a): one line when a run removed temporaries a stopped one left. On stderr, so a `--format json` document is unchanged.
/// 0.69.0 Series 3 Part 0: one stderr line for the stale temporaries of a killed cache write that a resumed import removed.
pub(crate) fn say_removed_stale_temporaries(removed: usize) {
    if removed > 0 {
        eprintln!(
            "removed {removed} stale temporary file(s) the interrupted run left in .prikk (each was a copy of a file that holds the real bytes)"
        );
    }
}

pub(crate) fn say_removed_temporaries(removed: usize) {
    if removed > 0 {
        eprintln!(
            "removed {removed} temporary file(s) a stopped run left beside the files this run wrote (each held only the start of what was written)"
        );
    }
}

/// 0.58.0 R2: one stderr line for an adopted branch whose history did not replay cleanly. The import succeeded; `prikk verify` names it.
pub(crate) fn warn_adopted_history<'a>(
    notes: impl Iterator<Item = &'a prikk_store::AdoptedHistoryNote>,
) {
    for note in notes {
        eprintln!("{note}");
    }
}

fn run_verify(args: Vec<String>) -> std::result::Result<(), CliError> {
    let verify_args = parse_verify_args(args)?;
    let layout = open_repository(verify_args.root)?;
    let options = VerifyOptions {
        stop_on_first_error: verify_args.stop_on_first_error,
    };
    // RFC 136 §10.3b.1: read the provisional marker before verifying, so the clear below removes only
    // the marker this run verified -- not one a `--snapshot-materialize` appended while it ran.
    let provisional_before =
        prikk_store::provisional_marker_bytes(&layout).map_err(CliError::from)?;
    let report = verify_repository_with_options(&layout, options).map_err(CliError::from)?;
    // RFC 118 stage 5: `--format json` emits exactly one JSON document and nothing else -- the
    // default prose path's received-refs lines below are additive presentation, not part of the
    // schema, and would corrupt a JSON stream if interleaved with it, so this branch replaces the
    // whole default body rather than adding to it.
    if verify_args.format == VerifyOutputFormat::Json {
        print_verify_report_json(&report)?;
    } else {
        print_verify_report(&layout, &report);
        // RFC 168 §3.1: the recovery log's own line. It never changes the exit status, and the JSON report stays as it was.
        if let Some(line) = prikk_store::recovery_verify_line(&layout) {
            println!("{line}");
        }
        // RFC 115 Stage 3 §6: `verify_repository` does check each received ref (the pointer's own
        // tip RefState: target validity, required attestations, and one read of its own previous
        // link) and already counts a failure here toward the exit status
        // (`RepositoryVerification::has_item_failure`) -- this loop only *lists* the received
        // pointers by name and current target; it is not itself a check, and the comment that used
        // to say received refs were never read by `verify_repository` at all was stale since that
        // stage was added.
        let received = list_received_pointers(&layout).map_err(CliError::from)?;
        let failed_received_refs: Vec<_> = report
            .received_ref_item_outcomes
            .iter()
            .filter(|outcome| matches!(outcome.status, RefItemStatus::Failed { .. }))
            .collect();
        println!(
            "received refs: {}, {} failed",
            received.len(),
            failed_received_refs.len()
        );
        for pointer in &received {
            println!(
                "received-ref {}: {}",
                pointer.ref_name, pointer.ref_state_id
            );
        }
        for outcome in &failed_received_refs {
            if let RefItemStatus::Failed { message } = &outcome.status {
                println!("received ref {}: failed: {message}", outcome.ref_name);
            }
        }
    }
    if let Some(observed) = provisional_before {
        let prose = verify_args.format != VerifyOutputFormat::Json;
        let blockers = verify_verdict::provisional_clear_blockers(&report);
        if blockers.is_empty() {
            match prikk_store::clear_provisional_marker_if_unchanged(&layout, &observed) {
                Ok(prikk_store::ProvisionalClearOutcome::Cleared) if prose => {
                    println!("provisional worktree: replay-verified; marker cleared");
                }
                Ok(prikk_store::ProvisionalClearOutcome::ChangedDuringVerify) if prose => {
                    println!(
                        "provisional worktree: kept; a snapshot materialization changed the marker \
                         while verify ran -- run `prikk verify` again"
                    );
                }
                Ok(_) => {}
                Err(err) if prose => println!("provisional worktree: kept; {err}"),
                Err(_) => {}
            }
        } else if prose {
            let ids: Vec<&str> = blockers.iter().map(|condition| condition.id).collect();
            println!(
                "provisional worktree: kept; verify found {}",
                ids.join(", ")
            );
        }
    }
    // This used to be a nine-arm hand-written else-if chain. It is now one lookup into
    // `verify_verdict::VERDICT_CONDITIONS` -- the same declaration `--format json` above reads --
    // so the exit code and the JSON verdict cannot silently diverge. First-match-wins order and
    // every message are unchanged from the prior chain.
    match verify_verdict::first_true_condition(&report) {
        Some(condition) => Err(condition.message.to_string().into()),
        None => Ok(()),
    }
}

/// RFC 166 §14 item 7: one line for a [`prikk_store::CommitSummary`] -- its own message (or a
/// plain "(no message)"), then every path it touches, comma-separated. Never a block hash.
fn describe_commit_summary(summary: &prikk_store::CommitSummary) -> String {
    let message = summary.message.as_deref().unwrap_or("(no message)");
    let message = output::visible::visible(message);
    if summary.paths.is_empty() {
        message.to_string()
    } else {
        format!("{message} ({})", summary.paths.join(", "))
    }
}

/// What a restore says it put back, by what the run was (0.69.0 Series 5, D4): a repair that cut or rewrote a file is undone to the bytes it held, **damage included**; a run that removed a ref
/// pointer candidate or a received pointer puts that file back, and says so (it said *damage included* for these too, which they did not hold).
fn what_the_restore_put_back(label: &str) -> String {
    match label {
        "remove-ref-candidates" => "The ref pointer candidate file(s) the repair removed are back as they were. `doctor` will report them again, and `prikk doctor --remove-ref-candidates` removes them again.".to_string(),
        "received remove" => "The received pointer `prikk received remove` removed is back as it was. `verify` will report what it reported before the removal.".to_string(),
        _ => "The file now holds what it held before the repair, damage included. `verify` will report that damage again, and commands that refused before the repair will refuse again.".to_string(),
    }
}

/// The same, as the plan says it before anything is written.
fn what_the_restore_will_put_back(label: &str, damage_included: &str) -> String {
    match label {
        "remove-ref-candidates" | "received remove" => format!(
            "After this, {}",
            lowercase_first(&what_the_restore_put_back(label))
        ),
        _ => damage_included.to_string(),
    }
}

fn lowercase_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_lowercase().collect::<String>() + chars.as_str()
    })
}

/// RFC 168 §3.2: `--recovery-list`, `--recovery-restore <id> [--plan-only]` and `--recovery-clear [--plan-only]`.
fn run_recovery_command(
    layout: &prikk_store::RepositoryLayout,
    command: &args::RecoveryCommand,
    plan_only: bool,
) -> std::result::Result<(), CliError> {
    let after = "After this, the file holds what it held before the repair, damage included. `verify` will report that damage \
                 again, and commands that refused before the repair will refuse again.";
    match command {
        args::RecoveryCommand::List => {
            let listing = prikk_store::recovery_list(layout).map_err(CliError::from)?;
            let count = listing.entries.len();
            let mut runs: Vec<(String, Vec<&prikk_store::RecoveryEntryView>)> = Vec::new();
            for entry in &listing.entries {
                match runs.iter_mut().find(|(id, _)| *id == entry.id) {
                    Some((_, members)) => members.push(entry),
                    None => runs.push((entry.id.clone(), vec![entry])),
                }
            }
            println!(
                "recovery log: {count} entr{} in {} run{} in .prikk/recovery/log",
                if count == 1 { "y" } else { "ies" },
                runs.len(),
                if runs.len() == 1 { "" } else { "s" }
            );
            for (run, members) in &runs {
                println!(
                    "run {run}: {} entr{}",
                    members.len(),
                    if members.len() == 1 { "y" } else { "ies" }
                );
                for entry in members {
                    // C4 (0.51.0 step 1 Part C review): `Replace` rewrote the whole file in place --
                    // "cut at 0" read as a truncation even when nothing was removed from the end.
                    match entry.kind {
                        prikk_store::RecoveryEntryKind::Cut => println!(
                            "  {}  cut at {}  {} bytes  ({}, prikk {})",
                            entry.source,
                            entry.offset,
                            entry.len,
                            entry.label,
                            entry.binary_version
                        ),
                        prikk_store::RecoveryEntryKind::Replace => println!(
                            "  {}  replaced, {} bytes saved  ({}, prikk {})",
                            entry.source, entry.len, entry.label, entry.binary_version
                        ),
                        _ => println!(
                            "  {}  {} bytes  ({}, prikk {})",
                            entry.source, entry.len, entry.label, entry.binary_version
                        ),
                    }
                }
            }
            if listing.newer_versions > 0 {
                println!(
                    "{} entr{} written by a newer prikk; this version cannot read {}",
                    listing.newer_versions,
                    if listing.newer_versions == 1 {
                        "y"
                    } else {
                        "ies"
                    },
                    if listing.newer_versions == 1 {
                        "it"
                    } else {
                        "them"
                    }
                );
            }
            if listing.damaged_regions > 0 {
                println!(
                    "damaged regions: {} -- a save there cannot be restored; the entries after it are still listed",
                    listing.damaged_regions
                );
            }
            if listing.torn_tail {
                println!(
                    "a torn tail: a save was interrupted before its truncate, so nothing was removed"
                );
            }
            if listing.unread_tail {
                println!("part of the log was not read within the scan budget");
            }
            for older in &listing.older_files {
                println!("older format: list only; read or delete by hand: {older}");
            }
            println!(
                "a listing judges no entry; `prikk doctor --recovery-restore <id> --plan-only` says whether one can be restored"
            );
            Ok(())
        }
        args::RecoveryCommand::Restore(id) => {
            let plan =
                prikk_store::recovery_restore(layout, id, plan_only).map_err(CliError::from)?;
            if let Some(refusal) = &plan.refusal {
                return Err(if plan_only {
                    format!("plan only -- this restore would be refused: {refusal}").into()
                } else {
                    format!("restore refused: {refusal}").into()
                });
            }
            let total = plan.steps.len();
            println!(
                "restore run {} ({total} step{}, undone in reverse order)",
                plan.id,
                if total == 1 { "" } else { "s" }
            );
            for (index, step) in plan.steps.iter().enumerate() {
                println!(
                    "step {} of {total}: {} ({})",
                    index + 1,
                    step.source,
                    step.kind
                );
                if step.done {
                    println!(
                        "  done  {} already holds the bytes this step writes",
                        step.source
                    );
                }
                for condition in &step.conditions {
                    println!(
                        "  {}  {}",
                        if condition.holds { "ok  " } else { "no  " },
                        condition.text
                    );
                }
            }
            let can_restore = plan
                .steps
                .iter()
                .all(|step| step.done || step.conditions.iter().all(|condition| condition.holds));
            if !can_restore {
                return Err(if plan_only {
                    "plan only -- this restore would be refused"
                        .to_string()
                        .into()
                } else {
                    "restore refused: a condition does not hold, so nothing was written"
                        .to_string()
                        .into()
                });
            }
            if plan.written {
                println!(
                    "wrote {} bytes in {total} step{}",
                    plan.would_write,
                    if total == 1 { "" } else { "s" }
                );
                if plan.undoes_uncommit {
                    println!(
                        "The files now hold what they held before `prikk uncommit`: the commit is queued again."
                    );
                } else {
                    println!("{}", what_the_restore_put_back(&plan.label));
                }
            } else {
                println!(
                    "plan only -- nothing written; this restore would write {} bytes",
                    plan.would_write
                );
                if plan.undoes_uncommit {
                    println!(
                        "After this, the commit is queued again, and the files hold what they held before `prikk uncommit`."
                    );
                } else {
                    println!("{}", what_the_restore_will_put_back(&plan.label, after));
                }
            }
            Ok(())
        }
        args::RecoveryCommand::Clear => {
            let cleared = prikk_store::recovery_clear(layout, plan_only).map_err(CliError::from)?;
            for entry in &cleared.entries {
                println!("  {}  {}  {} bytes", entry.id, entry.source, entry.len);
            }
            let count = cleared.entries.len();
            let noun = format!(
                "entr{} ({} bytes)",
                if count == 1 { "y" } else { "ies" },
                cleared.bytes
            );
            if cleared.cleared {
                println!(
                    "removed {count} {noun}; recovery/log is empty. Older .bytes files are not touched."
                );
            } else {
                println!(
                    "would remove {count} {noun} from recovery/log; plan only -- nothing written"
                );
            }
            Ok(())
        }
    }
}

fn run_doctor(args: Vec<String>) -> std::result::Result<(), CliError> {
    let doctor_args = parse_doctor_args(args)?;
    let layout = open_repository(doctor_args.root)?;
    // RFC 165 R5 K1: handled first and returns immediately -- args.rs already refuses to combine it
    // with any other repair flag. `--plan-only` and a real run share the one computation
    // (`plan_pointer_index_rebuild`/`rebuild_pointer_index` each call the same internal function
    // under one lock), so the plan printed here is always the plan a real run would also print
    // before writing.
    if doctor_args.rebuild_caches {
        let branch = current_branch::resolve_without_ref_flag(&layout, None)?;
        let report = if doctor_args.plan_only {
            prikk_store::plan_caches_rebuild(&layout, &branch)
        } else {
            prikk_store::rebuild_caches(&layout, &branch)
        }
        .map_err(CliError::from)?;
        println!("doctor repository: {}", layout.prikk_dir().display());
        let plural = |count: usize, one: &'static str, many: &'static str| {
            if count == 1 { one } else { many }
        };
        let index = &report.commit_index;
        println!(
            "commit-index: {} {} before, {} {} {}",
            index.entries_before,
            plural(index.entries_before, "entry", "entries"),
            index.paths_read,
            plural(index.paths_read, "file", "files"),
            if index.written {
                "read"
            } else {
                "would be read"
            },
        );
        if index.written {
            println!(
                "commit-index rebuilt: {} {} written, {} {} left out (written too recently to trust, changed while being read, or content `commit` refuses)",
                index.entries_written,
                plural(index.entries_written, "entry", "entries"),
                index.left_out,
                plural(index.left_out, "file", "files"),
            );
        }
        let lifecycle = &report.lifecycle;
        if !lifecycle.published {
            println!(
                "lifecycle-state cache: {branch} has no published history, so there is nothing to rebuild; the file is left as it is"
            );
        } else {
            println!(
                "lifecycle-state cache: {} {} {}",
                lifecycle.blocks_replayed,
                plural(lifecycle.blocks_replayed, "block", "blocks"),
                if lifecycle.written {
                    "replayed from scratch"
                } else {
                    "would be replayed from scratch"
                },
            );
            if lifecycle.written {
                println!(
                    "lifecycle-state cache rebuilt: {} {} written; it now represents the tip of {branch}",
                    lifecycle.nodes_written,
                    plural(lifecycle.nodes_written, "node", "nodes"),
                );
            }
        }
        // 0.67.0 C1: the trusted-history cache, only when it was damaged (a file prikk did not write there refuses the run, above).
        if report.trusted_history_damaged {
            println!(
                "trusted-history cache: damaged; {}: the next write judges the history once and keeps it again",
                if report.trusted_history_removed {
                    "removed"
                } else {
                    "would be removed"
                },
            );
        }
        if index.written || lifecycle.written || report.trusted_history_removed {
            println!("These caches hold no history: nothing was recorded in the recovery log.");
        } else {
            println!("plan only -- nothing written");
        }
        return Ok(());
    }
    if doctor_args.rebuild_pointer_index {
        let result = if doctor_args.plan_only {
            prikk_store::plan_pointer_index_rebuild(&layout)
        } else {
            prikk_store::rebuild_pointer_index(&layout)
        };
        let plan = result.map_err(CliError::from)?;
        println!("doctor repository: {}", layout.prikk_dir().display());
        for entry in &plan.per_ref {
            match (entry.before, entry.after) {
                (before, after) if before == after => {
                    println!(
                        "{}: unchanged ({})",
                        entry.ref_name,
                        after.map_or_else(|| "none".to_string(), |id| id.to_string())
                    );
                }
                (before, after) => {
                    println!(
                        "{}: {} -> {}",
                        entry.ref_name,
                        before.map_or_else(|| "none".to_string(), |id| id.to_string()),
                        after.map_or_else(|| "none".to_string(), |id| id.to_string())
                    );
                }
            }
        }
        for restored in &plan.restored {
            println!(
                "restored from the log: {} (RefState {} was stale, behind the log)",
                restored.ref_name, restored.stale_ref_state_id
            );
        }
        for dropped in &plan.dropped_leads {
            println!(
                "dropped lead: {} (RefState {}) -- {}",
                dropped.ref_name, dropped.lead_ref_state_id, dropped.reason
            );
        }
        // 0.73.0 part 17: a damaged record of the old index is left out of the new one, and the old index is kept; said by the plan and by the run.
        if !plan.damaged_records.is_empty() {
            let offsets = plan
                .damaged_records
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            println!(
                "{} damaged record(s) of the old pointer index (at byte offset {offsets}) {} left out of the new index; the old index is kept in the recovery log (`prikk doctor --recovery-list`)",
                plan.damaged_records.len(),
                if doctor_args.plan_only {
                    "would be"
                } else {
                    "are"
                }
            );
            // Said only where it can be true: a stopped publication's record is the last of the slot it was written to (see the field).
            if plan.may_hold_unconfirmed_publication {
                println!(
                    "if one of them named a publication that had not reached the ref log, its block is on no branch afterwards: `prikk verify` says so (*is reached by nothing*), `prikk extract --ref <block id> <new directory>` writes its files, and `prikk branch switch <branch>` brings a worktree written from it up to the state the log holds (it removes what that block added)"
                );
            }
        }
        // 0.50.0 step 1, A6 item 5 (019 §5.4): `plan.wrote` is mode-independent (the same check a
        // real run itself gates its own write on), so a plan-only preview and a real run that
        // changes nothing both say so, instead of a real run always claiming "rebuilt."
        if doctor_args.plan_only {
            println!("plan only -- nothing written");
        } else if plan.wrote {
            println!("pointer index rebuilt");
        } else {
            println!("pointer index already matches the log; nothing written");
        }
        return Ok(());
    }
    // RFC 166 D5, §13 item 14: handled first and returns immediately -- args.rs already refuses to
    // combine it with any other repair flag. `--plan-only` and a real run share the one computation
    // (`plan_discard_damaged_commits`/`discard_damaged_commits` both call the same private `run`
    // under one lock), so the plan printed here is always the plan a real run would also print
    // before writing.
    if doctor_args.discard_damaged_commits {
        let result = if doctor_args.plan_only {
            prikk_store::plan_discard_damaged_commits(&layout)
        } else {
            prikk_store::discard_damaged_commits(&layout)
        };
        let plan = result.map_err(CliError::from)?;
        println!("doctor repository: {}", layout.prikk_dir().display());
        match (plan.witnessed_seq, plan.patch_id) {
            (Some(seq), Some(patch_id)) => {
                println!("acknowledged commit at sequence {seq} (patch {patch_id})");
            }
            _ => println!("unexplained tail -- the witness itself could not be read"),
        }
        if plan.truncated_bytes > 0 {
            if let Some(recovery) = &plan.recovery {
                println!(
                    "{} bytes saved to {recovery} before truncation",
                    plan.truncated_bytes
                );
            }
        } else {
            println!("nothing to truncate -- the acknowledged commit is already gone from the WAL");
        }
        if plan.working_tree_may_still_hold_content {
            println!("this content may still be in your working tree");
        }
        if doctor_args.plan_only {
            println!("plan only -- nothing written");
        } else {
            println!("damaged commit discarded");
        }
        return Ok(());
    }
    // RFC 166 D5, §13 item 15: handled first and returns immediately -- args.rs already refuses to
    // combine it with any other repair flag, and refuses it without `--ref`. `--plan-only` and a
    // real run share the one computation (`plan_restore_queue_target`/`restore_queue_target` both
    // call the same private `run` under one lock), so the plan printed here is always the plan a
    // real run would also print before writing.
    if let Some(ref_name) = &doctor_args.restore_queue_target_ref {
        let result = if doctor_args.plan_only {
            prikk_store::plan_restore_queue_target(
                &layout,
                ref_name,
                doctor_args.not_current_branch,
            )
        } else {
            prikk_store::restore_queue_target(&layout, ref_name, doctor_args.not_current_branch)
        };
        let plan = result.map_err(CliError::from)?;
        println!("doctor repository: {}", layout.prikk_dir().display());
        let count = plan.patch_ids.len();
        let (plural, this_these, belong, its_their, it_them) = if count == 1 {
            ("commit", "this", "belongs", "its", "it")
        } else {
            ("commits", "these", "belong", "their", "them")
        };
        println!("restoring {count} queued {plural} to {}:", plan.ref_name);
        for (index, commit) in plan.queued_commits.iter().enumerate() {
            println!("  {}. {}", index + 1, describe_commit_summary(commit));
        }
        match &plan.latest_sealed_commit {
            Some(latest) => println!(
                "{} is currently at: {}",
                plan.ref_name,
                describe_commit_summary(latest)
            ),
            None => println!(
                "{} has never been published -- {this_these} would be {its_their} first {plural}",
                plan.ref_name
            ),
        }
        if plan.current_branch_assumed {
            println!(
                "prikk cannot tell which branch these commits were made on; your current branch \
                 is assumed. If you made them with `--ref`, restore to that branch."
            );
        }
        if doctor_args.plan_only {
            println!("plan only -- nothing written");
        } else {
            println!(
                "the {count} queued {plural} now {belong} to {}; publish {it_them} with `prikk \
                 seal --allow-no-audit`",
                plan.ref_name
            );
        }
        return Ok(());
    }
    // RFC 168 §3.2: the recovery-log commands. args.rs refuses to combine them with a repair flag, so nothing below runs.
    if let Some(command) = &doctor_args.recovery {
        return run_recovery_command(&layout, command, doctor_args.plan_only);
    }
    // RFC 155 Part I-A: handled first and returns immediately -- args.rs already refuses to combine
    // it with any repair flag. `--plan-only` and a real run share the one computation
    // (`cancel_import` takes `plan_only` itself, under the same locks either way), so the plan
    // printed here is always the plan a real run would also act on.
    if let Some(id) = &doctor_args.cancel_import {
        let report = prikk_store::cancel_import(&layout, id, doctor_args.plan_only)
            .map_err(CliError::from)?;
        println!("doctor repository: {}", layout.prikk_dir().display());
        println!("import {}", report.id);
        // 0.70.0 Series 4d-fix 4.2: a journal that did not read: its bytes are saved and it is emptied; nothing else is touched.
        if let Some(why) = &report.unreadable_journal {
            println!(
                "  the import journal did not read ({why}), so nothing the import may have written was removed"
            );
            for step in &report.steps {
                match &step.recovery {
                    Some(recovery) => println!(
                        "  {}: {} bytes saved to {recovery}, then emptied",
                        step.label, step.cut_bytes
                    ),
                    None => println!(
                        "  {}: {} bytes would be saved to the recovery log and emptied (--plan-only)",
                        step.label, step.cut_bytes
                    ),
                }
            }
            if report.plan_only {
                println!("plan only -- nothing written");
            } else {
                println!(
                    "import journal emptied; run `prikk verify` and `prikk doctor`, which name what is left, then run the same import again"
                );
            }
            return Ok(());
        }
        for step in &report.steps {
            if step.cut_bytes == 0 {
                println!("  {}: nothing to cut", step.label);
                continue;
            }
            match &step.recovery {
                Some(recovery) => println!(
                    "  {}: {} bytes saved to {recovery} before truncation",
                    step.label, step.cut_bytes
                ),
                None => println!(
                    "  {}: {} bytes would be cut (--plan-only)",
                    step.label, step.cut_bytes
                ),
            }
        }
        print_cancel_import_worktree(&report.worktree, report.plan_only);
        if report.stale_temporaries_removed > 0 {
            println!(
                "  {} stale temporary file(s) of a killed write in .prikk (each a copy of a file that holds the real bytes) {}",
                report.stale_temporaries_removed,
                if report.plan_only {
                    "would be removed"
                } else {
                    "removed"
                }
            );
        }
        if report.plan_only {
            println!("plan only -- nothing written");
        } else {
            println!("import cancelled");
        }
        // 0.69.0 Series 3 Part 0: what a cancel does not remove is said last.
        let left = &report.worktree.directories_left;
        if !left.is_empty() {
            println!(
                "{} {} empty director{} the import may have created (it removes files, not directories): {}",
                if report.plan_only {
                    "would leave"
                } else {
                    "left"
                },
                left.len(),
                if left.len() == 1 { "y" } else { "ies" },
                left.join(", ")
            );
        }
        return Ok(());
    }
    // 0.59.0 step G2d: `--remove-ref-candidates [--plan-only]`: its own verb, run alone (args.rs refuses every combination).
    if doctor_args.remove_ref_candidates {
        let report = if doctor_args.plan_only {
            prikk_store::plan_remove_ref_candidates(&layout)
        } else {
            prikk_store::remove_ref_candidates(&layout)
        }
        .map_err(CliError::from)?;
        println!("doctor repository: {}", layout.prikk_dir().display());
        print_remove_ref_candidates_report(&report);
        if doctor_args.plan_only {
            println!("plan only -- nothing written");
        }
        return Ok(());
    }
    // 0.72.0 Series 3: `--unaccept-all [--plan-only]`: its own verb, run alone (args.rs refuses every combination).
    if doctor_args.unaccept_all {
        let report = if doctor_args.plan_only {
            prikk_store::plan_unaccept_all(&layout)
        } else {
            prikk_store::unaccept_all(&layout)
        }
        .map_err(CliError::from)?;
        println!("doctor repository: {}", layout.prikk_dir().display());
        crate::output::print_unaccept_all_report(&report)?;
        return Ok(());
    }
    // 0.61.0 Series 1 part 4: `--remove-stale-temps [--plan-only] [--force]`: its own verb, run alone (args.rs refuses every combination).
    if doctor_args.remove_stale_temps {
        // 0.71.0 Series 3e: the branch the worktree is on, so the verb lists a stopped write's leftovers beside the files it tracks.
        let on = current_branch::branch_you_are_on(&layout);
        let report = if doctor_args.plan_only {
            prikk_store::plan_remove_stale_temps(&layout, doctor_args.force, on.as_deref())
        } else {
            prikk_store::remove_stale_temps(&layout, doctor_args.force, on.as_deref())
        }
        .map_err(CliError::from)?;
        println!("doctor repository: {}", layout.prikk_dir().display());
        crate::output::print_remove_stale_temps_report(&report, doctor_args.force);
        if doctor_args.plan_only {
            println!("plan only -- nothing written");
        }
        return Ok(());
    }
    // RFC 164 Rule C: handled first and returns immediately -- args.rs already refuses to combine
    // it with any other repair flag, so nothing below this block runs when it is set.
    if doctor_args.repair_tails {
        // 0.50.0 step 1, A6 item 4: `--plan-only` shares `repair_tails`'s own read-and-validate pass
        // (`plan_repair_tails`/`repair_tails` both call the same private `run_repair_tails` under one
        // lock), so the plan printed here is always the plan a real run would also act on.
        if doctor_args.plan_only {
            let report = prikk_store::plan_repair_tails(&layout).map_err(CliError::from)?;
            println!("doctor repository: {}", layout.prikk_dir().display());
            print_repair_tails_report(&report, true);
            println!("plan only -- nothing written");
            return Ok(());
        }
        let report = prikk_store::repair_tails(&layout).map_err(CliError::from)?;
        println!("doctor repository: {}", layout.prikk_dir().display());
        print_repair_tails_report(&report, false);
        let after = doctor_repository(&layout);
        print_doctor_report(&layout, &after);
        return if after.is_healthy() {
            Ok(())
        } else {
            Err("doctor reported unresolved repository issues"
                .to_string()
                .into())
        };
    }
    // RFC 102's repair round: the object index rebuild. Handled before the WAL/active-session
    // repairs and independently of them -- the two share no state, and combining the flags runs both
    // rather than making one win. Like `--repair-wal-tail`, it is explicit: `doctor` with no flag
    // still only diagnoses.
    let mut index_lost_ids = false;
    if doctor_args.repair_index {
        let (report, index_recovery) =
            prikk_store::repair_object_index(&layout).map_err(CliError::from)?;
        println!("doctor repository: {}", layout.prikk_dir().display());
        if report.already_correct {
            println!(
                "object index: nothing to repair ({} entries)",
                report.entries_after
            );
        } else {
            println!(
                "object index: rebuilt from containers ({} -> {} entries)",
                report.entries_before, report.entries_after
            );
            println!("  entries relocated: {}", report.entries_relocated);
            println!("  objects recovered: {}", report.objects_recovered);
        }
        if report.damaged_records_named != 0 {
            println!(
                "  damaged records still named: {} (`prikk verify` keeps reporting them; no command repairs a damaged record in place)",
                report.damaged_records_named
            );
        }
        // RFC 162 rule 2: "`--repair-index` never forgets silently." An id the old index named that
        // the rebuild could not re-derive is named on stderr, along with any work `verify`'s own
        // connectivity check still finds referencing it -- reusing that check rather than a second,
        // duplicate scan here.
        if !report.lost_ids.is_empty() {
            index_lost_ids = true;
            eprintln!(
                "error: {} object id(s) named by the old index could not be re-derived from the \
                 containers:",
                report.lost_ids.len()
            );
            let connectivity_issues = prikk_store::verify_repository(&layout)
                .map(|verification| verification.connectivity_issues)
                .unwrap_or_default();
            for lost_id in &report.lost_ids {
                let referencing: Vec<&str> = connectivity_issues
                    .iter()
                    .filter(|issue| issue.object_id == *lost_id)
                    .map(|issue| issue.referencing_work.as_str())
                    .collect();
                if referencing.is_empty() {
                    eprintln!("  {lost_id}: not referenced by anything this scan can see");
                } else {
                    for work in referencing {
                        eprintln!("  {lost_id}: referenced by {work}");
                    }
                }
            }
            if let Some(recovery) = &index_recovery {
                eprintln!("  lost ids recorded at: {recovery}");
            }
        }
        if !doctor_args.repair_wal_tail
            && !doctor_args.repair_main_ref
            && !doctor_args.repair_pointer_index_tail
        {
            let after = doctor_repository(&layout);
            print_doctor_report(&layout, &after);
            return if after.is_healthy() && !index_lost_ids {
                Ok(())
            } else {
                Err("doctor reported unresolved repository issues"
                    .to_string()
                    .into())
            };
        }
    }
    // RFC 162 rule 3: the pointer-index tail repair, handled the same way `--repair-index` is above --
    // before the WAL/active-session repairs, independently of them (it shares no state: it touches no
    // active session, no WAL, and no object container, only the ref-pointer-index container).
    if doctor_args.repair_pointer_index_tail {
        let report = prikk_store::repair_pointer_index_tail(&layout).map_err(CliError::from)?;
        println!("doctor repository: {}", layout.prikk_dir().display());
        if report.truncated_bytes == 0 {
            println!(
                "pointer index: nothing to repair ({} entries)",
                report.preserved_entries
            );
        } else {
            println!(
                "pointer index: truncated {} trailing byte(s), {} entries preserved",
                report.truncated_bytes, report.preserved_entries
            );
            if let Some(recovery) = &report.recovery {
                println!("  removed bytes saved to: {recovery}");
            }
        }
        if !doctor_args.repair_wal_tail && !doctor_args.repair_main_ref {
            let after = doctor_repository(&layout);
            print_doctor_report(&layout, &after);
            return if after.is_healthy() && !index_lost_ids {
                Ok(())
            } else {
                Err("doctor reported unresolved repository issues"
                    .to_string()
                    .into())
            };
        }
    }
    if doctor_args.repair_wal_tail || doctor_args.repair_main_ref {
        let options = DoctorRepairOptions {
            truncate_wal_tail: doctor_args.repair_wal_tail,
            reconstruct_main_ref: doctor_args.repair_main_ref,
        };
        let repair = repair_repository(&layout, options).map_err(CliError::from)?;
        println!("doctor repository: {}", layout.prikk_dir().display());
        // RFC 108 increment 3d review v1 §1's condition: `repair.wal_repair`'s own two lines
        // (still present in the struct, unchanged, for `default`-only callers) used to be the only
        // thing printed here -- silently omitting every other active session's own outcome, and
        // omitting even `default`'s own reason when it was `Skipped` rather than repaired.
        // `print_active_session_repairs` replaces them, covering every active session
        // (`default` included) from the one field that already carries the full, honest answer.
        print_active_session_repairs(&repair.active_repairs);
        print_doctor_report(&layout, &repair.after);
        // Exit-rule adjudication (review v1 §1): "every skip is a failure" is the correct rule
        // *here*, not as a general principle, but because this branch is only reached when
        // `doctor_args.repair_wal_tail` requested exactly this repair -- `repair_main_ref` always
        // refuses inside `repair_repository` itself, before any active session is even attempted, so
        // reaching this line means `truncate_wal_tail: true` was requested unconditionally. A
        // `Skipped` entry in `active_repairs` is therefore never vacuous here: it always means a WAL
        // tail truncation the operator asked for did not happen. (A hypothetical caller of
        // `repair_repository` that requests no repair at all, `DoctorRepairOptions::none()`, would
        // need a different rule -- skips would be expected, not a failure -- but no CLI path reaches
        // this line with that combination, so that rule is not built here.)
        let any_active_session_skipped = repair
            .active_repairs
            .iter()
            .any(|outcome| matches!(outcome.status, ActiveSessionRepairStatus::Skipped { .. }));
        if any_active_session_skipped {
            Err(
                "doctor repair skipped one or more active sessions; see the per-active outcomes \
                 above for which and why"
                    .to_string()
                    .into(),
            )
        } else if repair.after.is_healthy() && !index_lost_ids {
            Ok(())
        } else {
            Err("doctor repair finished but repository health errors remain"
                .to_string()
                .into())
        }
    } else {
        let report = doctor_repository(&layout);
        if doctor_args.format_json {
            crate::output::print_doctor_report_json(&report)?;
        } else {
            println!("doctor repository: {}", layout.prikk_dir().display());
            print_doctor_report(&layout, &report);
        }
        if report.is_healthy() {
            Ok(())
        } else {
            Err("doctor found repository health errors".to_string().into())
        }
    }
}

/// Build the AUTHOR signer, failing closed if no key material is configured.
///
/// RFC 148: the seed comes from a **file** — `PRIKK_AUTHOR_SEED_FILE` if set, otherwise
/// `<key dir>/author.seed` — never from the environment. `key_material` owns the lookup and the
/// refusal it turns into; this function only assembles the signer, so the two roles below cannot
/// drift apart in where they look.
fn author_signer_from_env() -> std::result::Result<Ed25519AuthorSigner, CliError> {
    let (key_id, seed) = key_material::signing_key(key_material::Role::Author)?;
    Ed25519AuthorSigner::from_seed(key_id, &seed).map_err(|err| CliError::Failure(err.to_string()))
}

/// Build the MAINTAINER signer, failing closed if no key material is configured. Same two places,
/// same refusals; see [`author_signer_from_env`].
pub(crate) fn maintainer_signer_from_env() -> std::result::Result<Ed25519MaintainerSigner, CliError>
{
    let (key_id, seed) = key_material::signing_key(key_material::Role::Maintainer)?;
    Ed25519MaintainerSigner::from_seed(key_id, &seed)
        .map_err(|err| CliError::Failure(err.to_string()))
}

/// Read a 32-byte Ed25519 secret seed from a file (RFC 148: a seed never travels through the
/// environment, so `key public` takes a path). Shared by `prikk key public --seed-file` and any
/// command that must derive from a seed the user already holds.
pub(crate) fn read_seed_file(path: &std::path::Path) -> std::result::Result<[u8; 32], CliError> {
    let contents = std::fs::read_to_string(path)
        .map_err(|err| CliError::Failure(format!("cannot read {}: {err}", path.display())))?;
    // 0.59.0 K6: a seed a kill left part-written says so and names the files to remove (one sentence for every reader of a seed).
    if key_material::is_part_of_a_seed(&contents) {
        if let Some(sentence) = key_material::interrupted_key_sentence(path) {
            return Err(CliError::Failure(sentence));
        }
    }
    decode_seed_hex(contents.trim(), &path.display().to_string())
        .map_err(|detail| CliError::Failure(key_material::unreadable_seed_sentence(&detail, path)))
}

/// Decode exactly 64 hex characters into a 32-byte Ed25519 secret seed.
fn decode_seed_hex(hex: &str, env_name: &str) -> Result<[u8; 32], String> {
    let hex = hex.trim();
    if hex.len() != 64 {
        return Err(format!(
            "{env_name} must be 64 hex characters, got {}",
            hex.len()
        ));
    }
    let mut seed = [0_u8; 32];
    for (slot, pair) in seed.iter_mut().zip(hex.as_bytes().chunks_exact(2)) {
        let hi = pair
            .first()
            .copied()
            .ok_or_else(|| format!("{env_name} truncated"))?;
        let lo = pair
            .get(1)
            .copied()
            .ok_or_else(|| format!("{env_name} truncated"))?;
        *slot = (hex_nibble(hi, env_name)? << 4) | hex_nibble(lo, env_name)?;
    }
    Ok(seed)
}

/// Convert one ASCII hex character to its 4-bit value.
fn hex_nibble(c: u8, env_name: &str) -> Result<u8, String> {
    match c {
        b'0'..=b'9' => Ok(c - b'0'),
        b'a'..=b'f' => Ok(c - b'a' + 10),
        b'A'..=b'F' => Ok(c - b'A' + 10),
        _ => Err(format!("{env_name} contains a non-hex character")),
    }
}

/// 0.69.0 Series 2: what `doctor --cancel-import` does (or, under `--plan-only`, would do) to the refs the import published and to the worktree.
fn print_cancel_import_worktree(worktree: &prikk_store::CancelWorktreeReport, plan_only: bool) {
    let (cut, removed, cleared) = if plan_only {
        (
            "would be unpublished",
            "would be removed",
            "would be cleared, and the worktree's record put back",
        )
    } else {
        (
            "unpublished",
            "removed",
            "was cleared, and the worktree's record put back",
        )
    };
    for name in &worktree.refs_cut {
        println!("  ref {name}: published by this import, {cut}");
    }
    if !worktree.files_removed.is_empty() {
        let doubt = if worktree.files_removed_may_have_been_there {
            "; this import's journal is from an older prikk and cannot say which files were there before it, so any of these may have been"
        } else {
            ""
        };
        println!(
            "  worktree: {} file(s) the import wrote, unchanged since, {removed}: {}{doubt}",
            worktree.files_removed.len(),
            worktree.files_removed.join(", ")
        );
    }
    if worktree.temporaries_removed > 0 {
        println!(
            "  worktree: {} temporary file(s) of a stopped write {removed}",
            worktree.temporaries_removed
        );
    }
    if !worktree.files_kept_changed.is_empty() {
        println!(
            "  worktree: kept {} (changed since the import wrote {}; {} untracked now, and `prikk commit --from-worktree` would record {} as yours)",
            worktree.files_kept_changed.join(", "),
            if worktree.files_kept_changed.len() == 1 {
                "it"
            } else {
                "them"
            },
            if worktree.files_kept_changed.len() == 1 {
                "it is"
            } else {
                "they are"
            },
            if worktree.files_kept_changed.len() == 1 {
                "it"
            } else {
                "them"
            },
        );
    }
    if !worktree.files_kept_before.is_empty() {
        println!(
            "  worktree: kept {} (there before the import, with the same bytes)",
            worktree.files_kept_before.join(", ")
        );
    }
    if let Some(reason) = &worktree.files_not_read {
        println!(
            "  worktree: what the import wrote could not be read ({reason}); no file was removed, and the switch marker and the worktree's record were left as they were"
        );
    } else if worktree.marker_cleared {
        println!(
            "  worktree: the switch marker the import set {cleared}, to the branch's state before the import"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{CliError, MainDecision, arm_silent_exit, decide_main_outcome, take_silent_exit};

    /// 0.53.0 step 1, item 1: the silent-exit seam's own take-after-arm semantics -- `main`'s own
    /// control flow (unconditionally calling `warn_anchor_fallbacks` before its one `take_silent_exit`
    /// call, confirmed by reading `main()` itself) is what guarantees the epilogue runs on this path;
    /// nothing here can observe that part black-box, since `warn_anchor_fallbacks`'s own only effect
    /// (printing each fallback) is empty whenever the list is empty, which it always is for
    /// `trust maintainer check`. This test is the part that *can* run: arming sets it, taking clears
    /// it, and a second take (what `main`'s own single call site would see on a later, unrelated
    /// invocation in the same process -- never true in the real binary, which runs once per process,
    /// but the property the type must hold regardless) reads `None`, not a stale value.
    #[test]
    fn silent_exit_is_armed_once_and_cleared_by_taking() {
        assert_eq!(take_silent_exit(), None, "starts disarmed");
        arm_silent_exit(1);
        assert_eq!(take_silent_exit(), Some(1), "arming sets the code");
        assert_eq!(take_silent_exit(), None, "taking clears it");
    }

    /// 0.53.0 step 1 round 2 (S1-2): arming a silent exit and then genuinely failing must still
    /// report the failure -- an armed code is never allowed to win over a real `Err`. Exercises
    /// `decide_main_outcome` directly, the one function this round extracted specifically so this
    /// property is testable without running the real binary end to end.
    #[test]
    fn an_armed_exit_never_overrides_a_real_error() {
        let outcome: std::result::Result<(), CliError> =
            Err(CliError::Failure("a genuine failure".to_string()));
        match decide_main_outcome(outcome, Some(1)) {
            MainDecision::Error(err) => {
                assert_eq!(err.message(), "a genuine failure");
                assert_eq!(err.exit_code(), 1);
            }
            other => panic!(
                "an armed code must never override a real error, got a different decision \
                 instead (variant not `Error`): {other:?}"
            ),
        }
    }

    /// The companion shape: `Ok(())` with nothing armed is ordinary success, and `Ok(())` with a
    /// code armed is the silent exit this whole seam exists for -- both confirmed directly, not
    /// assumed from the error case above alone.
    #[test]
    fn an_ok_outcome_still_honors_a_silent_exit_or_plain_success() {
        assert!(matches!(
            decide_main_outcome(Ok(()), None),
            MainDecision::Success
        ));
        assert!(matches!(
            decide_main_outcome(Ok(()), Some(1)),
            MainDecision::SilentExit(1)
        ));
    }
}

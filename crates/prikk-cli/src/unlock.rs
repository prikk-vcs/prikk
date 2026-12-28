//! `prikk unlock` — stale-lock recovery (RFC 102 Stage 6 Step 2, design-v1.md §15.7 decision 3).
//!
//! Bare invocation only lists what is currently held — it never clears anything. Clearing one
//! specific lock (`--lock <path>`) requires either an interactive `yes` confirmation or the scripting
//! escape `--yes`; there is no default that removes a lock. **Since 0.57.0 (step 2, L2) a holder that
//! `appears running` is refused unless `--force`, and since 0.58.0 (step 0, part 0a) so is a holder that is
//! `unknown`** (another pid or time namespace, another machine, an older prikk, an incomplete body: external
//! review 050 §2 found a live, frozen holder cleared by `--yes` in each of the first three): `--yes` and a typed
//! `yes` answer the prompt only for a lock whose holder "does not appear to be running", and `--force` alone
//! clears the other two, at the risk of corrupting what that process is writing. The tool never
//! decides a lock is safe to clear on its own -- see `prikk_store::unlock`'s own module doc for why
//! (PID-based auto-stealing was considered and rejected: a false positive there means two writers on
//! one container simultaneously, the exact race Step 2 exists to close).

use std::io::Write as _;
use std::path::PathBuf;

// RFC 121 §2.1: shadows the prelude's `println!`/`print!` -- see `crate::stdout`'s module doc.
use crate::arg_scan::{SetOnce, flag_value, mark_seen, unknown_argument};
use crate::commands::CliError;
use crate::stdout::{print, println};
use prikk_store::{
    HeldLock, PidLiveness, clear_lock, clear_locks_of_holder, find_held_lock, list_held_locks,
    locks_of_holder,
};

pub(crate) fn run_unlock(root: PathBuf, args: Vec<String>) -> std::result::Result<(), CliError> {
    let mut args = args.into_iter();
    let mut target: Option<String> = None;
    let mut yes = false;
    let mut force = false;
    let mut format_json = false;
    let mut pid: Option<u32> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--format" => {
                let value = flag_value(&mut args, "unlock --format")?;
                if value != "json" {
                    return Err(CliError::Usage(format!(
                        "unlock --format does not support {value:?}"
                    )));
                }
                mark_seen(&mut format_json, "--format")?;
            }
            "--lock" => {
                let value = flag_value(&mut args, "--lock")?;
                target.set_once("--lock", value)?;
            }
            "--pid" => {
                let value = flag_value(&mut args, "--pid")?;
                let parsed = value.parse::<u32>().map_err(|_| {
                    CliError::Usage(format!(
                        "unlock --pid takes the recorded pid the listing shows (a number), not {value:?}"
                    ))
                })?;
                pid.set_once("--pid", parsed)?;
            }
            "--yes" => mark_seen(&mut yes, "--yes")?,
            "--force" => mark_seen(&mut force, "--force")?,
            other => return Err(unknown_argument("unlock", other)),
        }
    }

    // 0.60.0 J-3c: the listing only; `--lock` takes a path as the operating system reads it and clears, so it has no JSON form.
    if format_json && (target.is_some() || yes || force) {
        return Err(CliError::Usage(
            "unlock --format json is the listing; --lock, --yes and --force clear a lock and stay text".to_string(),
        ));
    }
    // 0.72.0 Series 1b: `--pid` clears the locks of one stopped holder. It is not a wider `--force`: it takes neither `--lock` nor `--force`, and clears nothing that does not read *does not appear to be running*.
    if pid.is_some() && (target.is_some() || force || format_json) {
        return Err(CliError::Usage(
            "unlock --pid clears every lock one stopped process left; it takes --yes, and not --lock, --force or --format (--force clears one lock, by --lock, at its own risk)".to_string(),
        ));
    }
    // Opened allowing a lost format marker: a `format upgrade` killed over one leaves its lock, and its refusal names this command (0.59.0 step K4).
    let layout =
        prikk_store::RepositoryLayout::open_allowing_lost_marker(root).map_err(CliError::from)?;
    let locks = list_held_locks(&layout).map_err(CliError::from)?;

    if let Some(pid) = pid {
        return clear_one_holder(&layout, &locks, pid, yes);
    }

    let Some(target) = target else {
        if format_json {
            crate::output::print_unlock_listing_json(&layout, &locks)?;
        } else {
            print_locks(&locks);
        }
        return Ok(());
    };

    // `find_held_lock` resolves both sides before comparing (a path reached through a symlinked temp
    // dir, home, or mount must still match) -- but `print_locks` below already emits every path in its
    // resolved form, so an operator who copies straight from a listing never needed this in the first
    // place. This only ever bites a path constructed independently of that listing.
    let target_path = PathBuf::from(&target);
    let Some(lock) = find_held_lock(&locks, &target_path) else {
        // Name the resolution explicitly when it changes something, rather than silently comparing
        // resolved forms behind the scenes and leaving an operator to wonder why a path that "looks
        // right" still didn't match -- if it resolves to something real, say what, so a raw/resolved
        // mismatch is visible instead of hidden.
        let resolved_note = match std::fs::canonicalize(&target_path) {
            Ok(resolved) if resolved != target_path => {
                format!(
                    " (resolves to {}, which also has no held lock)",
                    resolved.display()
                )
            }
            _ => String::new(),
        };
        return Err(format!(
            "no held lock at {target}{resolved_note} -- run `prikk unlock` with no arguments to list \
             what is currently held"
        )
        .into());
    };

    print_locks(std::slice::from_ref(lock));
    // L2 (0.57.0) and 0.58.0 step 0a: only a holder that "does not appear to be running" may be cleared
    // on a `--yes` or a typed `yes`. A holder that appears running, and one whose liveness is unknown,
    // are refused whatever either says; only `--force` clears them. The refusal is an operational failure
    // (exit 1), before anything is asked or written, so a script chaining
    // `prikk unlock --lock X --yes && proceed` never proceeds past a lock whose holder it cannot show
    // to be gone.
    if lock.liveness != PidLiveness::DoesNotAppearRunning && !force {
        return Err(refuse_holder_not_shown_gone(lock).into());
    }
    // RFC 121 §6a: declining -- interactively, or via EOF on a non-interactive stdin, which
    // `confirm_interactively` cannot tell apart from a "no" -- must not exit `0`. A script running
    // `prikk unlock --lock X && proceed` with no input attached would otherwise be told the lock is
    // gone when it is not: uniform across both paths, not special-cased on whether a human was
    // watching. `--force` is an explicit "clear it whatever the holder says" and asks nothing.
    if !(yes || force) && !confirm_interactively(lock) {
        return Err("lock not cleared: confirmation was not given"
            .to_string()
            .into());
    }

    clear_lock(&layout, &lock.path).map_err(CliError::from)?;
    println!("cleared: {}", lock.path.display());
    Ok(())
}

/// For each recorded pid that holds more than one lock, all of them *does not appear to be running* and with one recorded start time: the sentence that names the command.
fn holder_commands(locks: &[HeldLock]) -> Vec<String> {
    let mut pids: Vec<u32> = locks.iter().filter_map(|lock| lock.recorded_pid).collect();
    pids.sort_unstable();
    pids.dedup();
    pids.into_iter()
        .filter_map(|pid| {
            let held = locks_of_holder(locks, pid);
            let clearable = held.len() > 1
                && held
                    .iter()
                    .all(|lock| lock.liveness == PidLiveness::DoesNotAppearRunning)
                && held.windows(2).all(|pair| {
                    pair.first().map(|lock| &lock.recorded_start)
                        == pair.get(1).map(|lock| &lock.recorded_start)
                });
            clearable.then(|| {
                format!(
                    "{} of these were left by one process (recorded pid {pid}): `prikk unlock --pid {pid}` lists them and clears them all after asking once",
                    held.len()
                )
            })
        })
        .collect()
}

/// `prikk unlock --pid <pid> [--yes]` (0.72.0 Series 1b): every lock whose recorded pid is `pid`, cleared after one question.
///
/// **It is not a wider `--force`.** Every one of them must read *does not appear to be running* and record one start time; if any does not (it *appears running*, or its liveness is *unknown*, or the pid
/// is shared by holders with different start times, a pid used again), **nothing is cleared** and the refusal names that lock. `--yes` and a typed `yes` answer the one question for a group that passed; nothing
/// answers it for a group that did not. Each lock is judged again when it is removed ([`clear_locks_of_holder`]); one that has changed hands is kept, and the command exits `1`.
fn clear_one_holder(
    layout: &prikk_store::RepositoryLayout,
    locks: &[HeldLock],
    pid: u32,
    yes: bool,
) -> std::result::Result<(), CliError> {
    let held = locks_of_holder(locks, pid);
    if held.is_empty() {
        return Err(format!(
            "no held lock records pid {pid} -- run `prikk unlock` with no arguments to list what is currently held"
        )
        .into());
    }
    print_locks_of(&held);
    if let Some(lock) = held
        .iter()
        .find(|lock| lock.liveness != PidLiveness::DoesNotAppearRunning)
    {
        return Err(refuse_group_not_shown_gone(pid, lock).into());
    }
    let mut starts: Vec<&Option<String>> = held.iter().map(|lock| &lock.recorded_start).collect();
    starts.dedup();
    if starts.len() > 1 {
        return Err(format!(
            "precondition not met: the locks that record pid {pid} record more than one start time, so they are not one holder's (a pid used again) -- nothing was cleared. \
             Clear each by `prikk unlock --lock <path>` after confirming its holder is gone. What these words mean: {LIVENESS_WORDS_URL}"
        )
        .into());
    }
    if !yes && !confirm_group_interactively(pid, held.len()) {
        return Err("locks not cleared: confirmation was not given"
            .to_string()
            .into());
    }
    let report = clear_locks_of_holder(layout, &held).map_err(CliError::from)?;
    for path in &report.cleared {
        println!("cleared: {}", path.display());
    }
    for (path, why) in &report.kept {
        println!("kept: {} -- {why}", path.display());
    }
    if report.kept.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} of {} lock(s) were not cleared (each `kept:` line above says why: it changed hands since the listing, or removing it failed); run `prikk unlock` to list what is held now",
            report.kept.len(),
            held.len()
        )
        .into())
    }
}

fn print_locks_of(locks: &[&HeldLock]) {
    for lock in locks {
        println!("{}", lock.path.display());
        println!("  kind: {}", lock.kind);
        match lock.recorded_pid {
            Some(pid) => println!("  recorded pid: {pid}"),
            None => println!("  recorded pid: (not read: the lock body is incomplete)"),
        }
        if let Some(start) = &lock.recorded_start {
            println!("  recorded start: {start}");
        }
        println!("  liveness: {}", lock.liveness_words());
    }
}

/// The refusal of the group: names the first lock that is not shown to be gone, says nothing was cleared, and does not offer `--force` for the group.
fn refuse_group_not_shown_gone(pid: u32, lock: &HeldLock) -> String {
    let what = if lock.liveness == PidLiveness::AppearsRunning {
        let started = lock
            .recorded_start
            .as_deref()
            .map_or_else(String::new, |start| format!(", start time {start}"));
        format!(
            "the process that took {} appears running (pid {pid}{started})",
            lock.path.display()
        )
    } else {
        format!(
            "whether the process that took {} is still running cannot be established ({})",
            lock.path.display(),
            lock.liveness_reason.sentence()
        )
    };
    format!(
        "precondition not met: {what} -- refusing to clear any lock of pid {pid}; nothing was cleared. `unlock --pid` clears only holders that do not appear to be running; \
         `--lock <path> --force` clears one lock anyway, {}. What these words mean: {LIVENESS_WORDS_URL}",
        FORCE_RISK
            .trim_start_matches("--force clears it anyway, ")
            .trim_end_matches('.')
    )
}

fn confirm_group_interactively(pid: u32, count: usize) -> bool {
    print!(
        "These {count} locks were left by the process with recorded pid {pid}, which does not appear to be running (not proof it is safe to clear). Type 'yes' to confirm clearing all {count}: "
    );
    if std::io::stdout().flush().is_err() {
        return false;
    }
    let mut input = String::new();
    if std::io::stdin().read_line(&mut input).is_err() {
        return false;
    }
    input.trim() == "yes"
}

fn print_locks(locks: &[HeldLock]) {
    if locks.is_empty() {
        println!("no locks currently held");
        return;
    }
    for lock in locks {
        println!("{}", lock.path.display());
        println!("  kind: {}", lock.kind);
        match lock.recorded_pid {
            Some(pid) => println!("  recorded pid: {pid}"),
            None => println!("  recorded pid: (not read: the lock body is incomplete)"),
        }
        if let Some(start) = &lock.recorded_start {
            println!("  recorded start: {start}");
        }
        println!("  liveness: {}", lock.liveness_words());
    }
    // 0.72.0 Series 1b: one stopped process that left more than one lock (a killed `bundle import --adopt` leaves five or six): the command that clears them all is printed, not left to be built from
    // six long paths. Only for a holder that reads *does not appear to be running* and records one start time: the command would refuse any other.
    for command in holder_commands(locks) {
        println!("{command}");
    }
    println!();
    println!(
        "liveness is advisory only: \"does not appear to be running\" and \"unknown\" are NOT proof \
         it is safe to clear. What each word means, and what each platform records to decide it, is \
         defined in one place ({LIVENESS_WORDS_URL}). \
         Clear a lock only if you have independently confirmed the process that created it is gone."
    );
}

/// The URL of the one place the three liveness words are defined: published, so a release installed
/// from a package or an archive can open it (the source-tree path would not exist there).
const LIVENESS_WORDS_URL: &str =
    "https://prikk.org/docs/reference/concurrency-locking.html#what-the-three-liveness-words-mean";

/// The one sentence about what `--force` risks, shared by both refusals so the risk is never worded two ways.
const FORCE_RISK: &str =
    "--force clears it anyway, at the risk of corrupting what that process is writing.";

/// The refusal for a holder that is not shown to be gone: one that appears running (the pid and the start time), or one whose
/// liveness is unknown (the reason the judge gave). Both name `--force` and what it risks through [`FORCE_RISK`], and point at
/// the one definition of the words. No backticks and no source-tree path: an installed release has neither a tree to open nor
/// a markdown renderer.
fn refuse_holder_not_shown_gone(lock: &HeldLock) -> String {
    let (what, state) = if lock.liveness == PidLiveness::AppearsRunning {
        let pid = lock
            .recorded_pid
            .map_or_else(|| "?".to_string(), |pid| pid.to_string());
        let started = lock
            .recorded_start
            .as_deref()
            .map_or_else(String::new, |start| format!(", start time {start}"));
        (
            format!(
                "the process that took {} appears running (pid {pid}{started})",
                lock.path.display()
            ),
            "holder appears running",
        )
    } else {
        (
            format!(
                "whether the process that took {} is still running cannot be established ({})",
                lock.path.display(),
                lock.liveness_reason.sentence()
            ),
            "holder's liveness is unknown",
        )
    };
    format!(
        "precondition not met: {what} -- refusing to clear its lock. --yes does not clear a lock whose {state}. \
         {FORCE_RISK} What these words mean: {LIVENESS_WORDS_URL}"
    )
}

fn confirm_interactively(lock: &HeldLock) -> bool {
    print!(
        "Clearing a lock whose process is still running can corrupt this repository; this \
         holder is {}. Type 'yes' to confirm clearing {}: ",
        lock.liveness_words(),
        lock.path.display()
    );
    if std::io::stdout().flush().is_err() {
        return false;
    }
    let mut input = String::new();
    if std::io::stdin().read_line(&mut input).is_err() {
        return false;
    }
    input.trim() == "yes"
}

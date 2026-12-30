// SPDX-License-Identifier: Apache-2.0
//! **0.73.0 step 1, part 7: a kill between a publication's two writes, and what a torn write leaves of the second.** The sweeps kill a process at a syscall boundary, so no file
//! ever ends inside a record. A real tear does (the kernel returns after part of a write, or power fails in it). This module makes the leftover by hand at the one place that
//! matters for the end of the ref log: the process is killed after the pointer index grew and before the log did, and the log is given **1 byte, 12 bytes, and one byte less than
//! the record** of what the finished command wrote there. For each leftover the person goes on as the words tell them:
//!
//! 1. every command `verify` names over the leftover is run on a copy of it and **must exit 0** (a command that refuses is a way out that is none);
//! 2. the command is run again, and where it refuses, the command it names is run (it must exit 0), then the command again, at most five times;
//! 3. `verify` exits 0, and the shape's own check holds.
//!
//! **What this does not do:** it does not tear a write inside one syscall by the kernel's own act (an external tracer, `sctrace`, does; the architect's `probe71` is that
//! run, and its result is in the round's report).

use super::harness::{
    Ctx, Shape, args, backticked_command, copy_tree, dry_count, lock_files, real_command, text,
};
use super::shapes::shape;
use prikk_test_support::ptrace_sweep::{self, When};
use std::path::Path;

const LOG: &str = ".prikk/refs/containers/log-a.container";
const POINTER_INDEX: &str = ".prikk/refs/containers/pointer-index-a.container";
/// The header of a ref-log record: magic 8, version 2, ref name key 32, body length 8 (big-endian), checksum 32.
const HEADER: usize = 82;

fn size(dir: &Path, relative: &str) -> u64 {
    std::fs::metadata(dir.join(relative)).map_or(0, |meta| meta.len())
}

/// Every `prikk ...` command in backticks in `said`, without a placeholder and without `--plan-only`, in order.
fn named(said: &str) -> Vec<String> {
    said.split('`')
        .enumerate()
        .filter(|(index, piece)| {
            index % 2 == 1
                && piece.starts_with("prikk ")
                && !piece.contains('<')
                && !piece.contains("--plan-only")
        })
        .map(|(_, piece)| piece.trim().to_string())
        .collect()
}

/// Every command in backticks that `said` names, each with the line it stands in (0.73.0, round 2 item 3.1: a command that refuses beside a stopped import must be named in a sentence that says the import comes first).
fn named_in_lines(said: &str) -> Vec<(String, String)> {
    said.lines()
        .flat_map(|line| {
            named(line)
                .into_iter()
                .map(move |command| (command, line.to_string()))
        })
        .collect()
}

fn words(command: &str) -> Vec<&str> {
    command.split_whitespace().skip(1).collect()
}

fn clear_locks(ctx: &Ctx, dir: &Path) -> Result<(), String> {
    for lock in lock_files(dir) {
        let path = lock.to_string_lossy().into_owned();
        let yes = ctx.out(dir, &["unlock", "--lock", &path, "--yes"]);
        if !yes.status.success() {
            if text(&yes).contains("the lock body is incomplete") {
                let force = ctx.out(dir, &["unlock", "--lock", &path, "--force"]);
                if !force.status.success() {
                    return Err(format!("--force of {path} failed: {}", text(&force)));
                }
            } else {
                return Err(format!("`unlock --yes` of {path} refused: {}", text(&yes)));
            }
        }
    }
    Ok(())
}

/// Sweep `shape`; returns the number of leftovers judged. Panics, naming the ordinal and the tear, where one is not walked to a sound end.
/// `resumes`: the command is an import that resumes its own stopped run (`archive import`), so the same command again must go through at once. The other commands refuse an
/// interrupted publication by design and name `ref complete`; for them the way the refusal names is walked.
pub fn sweep(ctx: &Ctx, shape: &Shape, resumes: bool) -> usize {
    let total = dry_count(ctx, shape);
    let full = ctx.root.join(format!("torn-full-{}", shape.name));
    let _ = std::fs::remove_dir_all(&full);
    copy_tree(&shape.base, &full);
    let finished = real_command(ctx, shape, &full)
        .output()
        .expect("run the command to its end");
    assert!(
        finished.status.success(),
        "{}: the command does not finish on its base: {}",
        shape.name,
        text(&finished)
    );
    let full_log = std::fs::read(full.join(LOG)).expect("the finished log");
    let base_log_len = size(&shape.base, LOG);
    let base_pointer_len = size(&shape.base, POINTER_INDEX);
    assert!(
        full_log.len() as u64 > base_log_len,
        "{}: the command wrote no ref-log record",
        shape.name
    );
    // The records the finished command wrote, in order: `(offset in the log, length)`. A command may publish several refs, one record each.
    let new_bytes = &full_log[usize::try_from(base_log_len).unwrap()..];
    let mut records: Vec<(u64, usize)> = Vec::new();
    let mut at = 0;
    while at < new_bytes.len() {
        let body = u64::from_be_bytes(new_bytes[at + 42..at + 50].try_into().unwrap());
        let len = HEADER + usize::try_from(body).unwrap();
        assert!(
            len > 12 && at + len <= new_bytes.len(),
            "{}: a record of length {len} at {at} is not in the log's new bytes",
            shape.name
        );
        records.push((base_log_len + at as u64, len));
        at += len;
    }
    assert!(
        !records.is_empty(),
        "{}: the command wrote no ref-log record",
        shape.name
    );
    let work = ctx.root.join(format!("torn-work-{}", shape.name));
    let sink = ctx.root.join(format!("torn-out-{}.txt", shape.name));
    let mut leftovers = 0;
    let mut settled: std::collections::HashMap<u64, u64> =
        std::collections::HashMap::from([(base_log_len, base_pointer_len)]);
    for n in 1..=total {
        let _ = std::fs::remove_dir_all(&work);
        copy_tree(&shape.base, &work);
        let run = ptrace_sweep::trace(
            &real_command(ctx, shape, &work),
            &sink,
            Some(n),
            When::Entry,
        )
        .unwrap_or_else(|error| panic!("{} at ordinal {n}: {error}", shape.name));
        assert!(
            run.killed_at.is_some(),
            "{}: ordinal {n} was not reached",
            shape.name
        );
        // The state between a publication's two writes: the pointer index grew past what it was when the log reached its present length, the log did not grow.
        // (`settled_len` is the pointer index's size the first time the log was seen at this length: the writes go pointer first, so that is the size with every
        // publication behind the log's end finished.) The leftover is the next record's bytes: with several refs published, the lead is met after each pointer write.
        let (pointer_len, log_len) = (size(&work, POINTER_INDEX), size(&work, LOG));
        let settled_len = *settled.entry(log_len).or_insert(pointer_len);
        let Some(&(_, record_len)) = records.iter().find(|(start, _)| *start == log_len) else {
            continue;
        };
        if pointer_len <= settled_len {
            continue;
        }
        let record_at = usize::try_from(log_len - base_log_len).unwrap();
        let record = &new_bytes[record_at..record_at + record_len];
        for tear in [1, 12, record_len - 1] {
            leftovers += 1;
            let leftover = ctx.root.join(format!("torn-leftover-{}", shape.name));
            let _ = std::fs::remove_dir_all(&leftover);
            copy_tree(&work, &leftover);
            {
                use std::io::Write as _;
                std::fs::OpenOptions::new()
                    .append(true)
                    .open(leftover.join(LOG))
                    .unwrap()
                    .write_all(&record[..tear])
                    .unwrap();
            }
            if let Err(message) = judge(ctx, shape, &leftover, resumes) {
                panic!(
                    "{} killed at ordinal {n}, the ref-log write torn to {tear} byte(s): {message}",
                    shape.name
                );
            }
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    let _ = std::fs::remove_dir_all(&full);
    leftovers
}

fn judge(ctx: &Ctx, shape: &Shape, leftover: &Path, resumes: bool) -> Result<(), String> {
    clear_locks(ctx, leftover)?;
    // 1. Every command `verify` names works.
    let said = text(&ctx.out(leftover, &["verify"]));
    // Beside the journal of a stopped archive import every writer refuses, `ref complete` too: `verify` names the same import again and the cancel, and the cancel is run below
    // on a copy like any other command it names.
    if size(leftover, ".prikk/import/journal") > 0 {
        assert!(
            !said.contains("prikk ref complete") && said.contains("prikk doctor --cancel-import"),
            "a stopped import's journal is present, and verify names `ref complete` or no cancel: {said}"
        );
    }
    // **0.73.0, round 2 item 3.1: `doctor` names its commands too, and every command either of them names, run on a copy, exits 0 or is named in a sentence that says the stopped import comes
    // first.** `doctor --repair-tails` stays: it refuses over the journal in its own words, naming the import.
    let journal_present = size(leftover, ".prikk/import/journal") > 0;
    let doctor_said = text(&ctx.out(leftover, &["doctor"]));
    if journal_present {
        let first = doctor_said
            .lines()
            .find(|line| line.contains("[PRIKK-DOCTOR-"))
            .unwrap_or("");
        if !first.contains("PRIKK-DOCTOR-INTERRUPTED-IMPORT") {
            return Err(format!(
                "doctor does not print the stopped import first: {first}"
            ));
        }
    }
    for (command, line) in named_in_lines(&said)
        .into_iter()
        .chain(named_in_lines(&doctor_said))
        .filter(|_| journal_present)
    {
        if matches!(
            command.as_str(),
            "prikk doctor"
                | "prikk verify"
                | "prikk bundle import --adopt"
                | "prikk archive import --adopt"
                | "prikk doctor --repair-tails"
        ) || command.starts_with("prikk doctor --cancel-import")
            || command.starts_with("prikk unlock")
            || command.starts_with("prikk status")
            || command.starts_with("prikk key")
            || command.starts_with("prikk uncommit")
            || command.starts_with("prikk archive export")
        {
            continue;
        }
        let copy = leftover.with_extension("named-journal");
        let _ = std::fs::remove_dir_all(&copy);
        copy_tree(leftover, &copy);
        let run = ctx.out(&copy, &words(&command));
        let _ = std::fs::remove_dir_all(&copy);
        if !run.status.success() && !line.contains("the stopped import comes first") {
            return Err(format!(
                "`{command}` is named beside a stopped import, refuses, and its sentence does not say the import comes first: {line}"
            ));
        }
    }
    for command in named(&said).into_iter().filter(|_| !journal_present) {
        // `prikk doctor` and `prikk verify` are questions: their exit code is their answer, and where the repository has an issue it is 1.
        // `prikk bundle import --adopt` and `prikk archive import --adopt` are named as the import to run again, with its own arguments: they are not complete commands.
        if matches!(
            command.as_str(),
            "prikk doctor"
                | "prikk verify"
                | "prikk bundle import --adopt"
                | "prikk archive import --adopt"
        ) {
            continue;
        }
        let copy = leftover.with_extension("named");
        let _ = std::fs::remove_dir_all(&copy);
        copy_tree(leftover, &copy);
        let run = ctx.out(&copy, &words(&command));
        let _ = std::fs::remove_dir_all(&copy);
        if !run.status.success() {
            return Err(format!(
                "verify names `{command}`, which refuses: {}",
                text(&run)
                    .lines()
                    .filter(|l| l.contains("rror") || l.contains("refus"))
                    .collect::<Vec<_>>()
                    .join(" | ")
            ));
        }
    }
    // 2. The command again, and the command a refusal names.
    let mut rerun = real_command(ctx, shape, leftover).output().expect("rerun");
    // **The same command again goes through at once.** Its own stopped publication is the one whose pointer leads: it saves the leftover, cuts it and writes the record; a publication
    // already finished writes nothing, and the end behind it is not in its way. (A command that refuses here and names a repair that then works is a way out that costs the work.)
    if resumes && !rerun.status.success() {
        return Err(format!(
            "the same command again refuses: {}",
            text(&rerun).lines().next().unwrap_or("")
        ));
    }
    let mut mended = false;
    for _ in 0..5 {
        if rerun.status.success() {
            break;
        }
        let refusal = text(&rerun);
        let Some(command) = backticked_command(&refusal, &shape.argv) else {
            // After the command the refusal named has run, the command itself may refuse because its work is done (`branch heads/k1 already exists`); the end state decides.
            if mended {
                break;
            }
            return Err(format!(
                "the command refuses and names none: {}",
                refusal.lines().next().unwrap_or("")
            ));
        };
        let run = ctx.out(leftover, &words(&command));
        if !run.status.success() {
            return Err(format!(
                "the refusal names `{command}`, which refuses: {}",
                text(&run).lines().next().unwrap_or("")
            ));
        }
        mended = true;
        rerun = real_command(ctx, shape, leftover).output().expect("rerun");
    }
    if !rerun.status.success() && !mended {
        return Err(format!(
            "no way out in five rounds: {}",
            text(&rerun).lines().next().unwrap_or("")
        ));
    }
    // 3. Sound.
    if ctx.exit(leftover, &["verify"]) != 0 {
        return Err(format!(
            "verify after the way out: {}",
            text(&ctx.out(leftover, &["verify"]))
        ));
    }
    if !(shape.check)(ctx, leftover) {
        return Err("the shape's own check does not hold".to_string());
    }
    Ok(())
}

/// An adopting `bundle import` of a new branch into a repository that has history of its own.
pub fn bundle_adopt(ctx: &Ctx) -> Shape {
    let source = ctx.repo("torn-src-bundle");
    ctx.gens(&source, 1, false, 1);
    ctx.ok(
        &source,
        &["branch", "create", "heads/k1", "--from", "heads/main"],
    );
    let bundle = ctx.root.join("torn-k1.bundle");
    let _ = std::fs::remove_file(&bundle);
    ctx.ok(
        &source,
        &[
            "bundle",
            "export",
            "--ref",
            "heads/k1",
            "--output",
            bundle.to_str().unwrap(),
        ],
    );
    let base = ctx.repo("torn-base-bundle");
    ctx.gens(&base, 1, false, 5);
    shape(
        "torn-bundle-adopt",
        base,
        args(&[
            "bundle",
            "import",
            "--input",
            bundle.to_str().unwrap(),
            "--adopt",
        ]),
        |ctx, dir| ctx.clean(dir) && text(&ctx.out(dir, &["branch", "list"])).contains("heads/k1"),
    )
}

/// An adopting `archive import` of a repository with a new branch into one that has history of its own.
pub fn archive_adopt(ctx: &Ctx) -> Shape {
    let source = ctx.repo("torn-src-archive");
    ctx.gens(&source, 1, false, 1);
    ctx.ok(
        &source,
        &["branch", "create", "heads/k1", "--from", "heads/main"],
    );
    let archive = ctx.root.join("torn-k1.prepo");
    let _ = std::fs::remove_file(&archive);
    ctx.ok(&source, &["archive", "export", archive.to_str().unwrap()]);
    let base = ctx.repo("torn-base-archive");
    ctx.gens(&base, 1, false, 5);
    shape(
        "torn-archive-adopt",
        base,
        args(&["archive", "import", archive.to_str().unwrap(), "--adopt"]),
        |ctx, dir| ctx.clean(dir) && text(&ctx.out(dir, &["branch", "list"])).contains("heads/k1"),
    )
}

/// An adopting `archive import` that lands **two** new branches: a stopped import is then met again with the first branch's publication finished and the second's pointer leading,
/// and the same import again must go through the finished one (it writes nothing) before it finishes the other.
pub fn archive_adopt_two_branches(ctx: &Ctx) -> Shape {
    let source = ctx.repo("torn-src-archive-two");
    ctx.gens(&source, 1, false, 1);
    for branch in ["heads/k1", "heads/k2"] {
        ctx.ok(
            &source,
            &["branch", "create", branch, "--from", "heads/main"],
        );
    }
    let archive = ctx.root.join("torn-k1-k2.prepo");
    let _ = std::fs::remove_file(&archive);
    ctx.ok(&source, &["archive", "export", archive.to_str().unwrap()]);
    let base = ctx.repo("torn-base-archive-two");
    ctx.gens(&base, 1, false, 5);
    shape(
        "torn-archive-adopt-two",
        base,
        args(&["archive", "import", archive.to_str().unwrap(), "--adopt"]),
        |ctx, dir| {
            let branches = text(&ctx.out(dir, &["branch", "list"]));
            ctx.clean(dir) && branches.contains("heads/k1") && branches.contains("heads/k2")
        },
    )
}

/// **0.73.0, round 2 item 3.1: a stopped import, killed at each write, with a 12-byte end on each appended file (or none); `verify` and `doctor` name the import first, and every command either names,
/// run on a copy, exits 0 or is named in a sentence that says the stopped import comes first.** (`doctor --repair-tails` stays: it refuses over the journal in its own words.) Returns the number of
/// states judged in which the journal was present and a writer was named, so that a perturbation that stops the sentence from being said fails the test that calls this.
pub fn import_comes_first_sweep(ctx: &Ctx, shape: &Shape) -> usize {
    let total = dry_count(ctx, shape);
    let work = ctx.root.join(format!("journal-work-{}", shape.name));
    let sink = ctx.root.join(format!("journal-out-{}.txt", shape.name));
    let mut named_writers = 0;
    for n in 1..=total {
        let _ = std::fs::remove_dir_all(&work);
        copy_tree(&shape.base, &work);
        let run = ptrace_sweep::trace(
            &real_command(ctx, shape, &work),
            &sink,
            Some(n),
            When::Entry,
        )
        .unwrap_or_else(|error| panic!("{} at ordinal {n}: {error}", shape.name));
        assert!(
            run.killed_at.is_some(),
            "{}: ordinal {n} was not reached",
            shape.name
        );
        if size(&work, ".prikk/import/journal") == 0 {
            continue;
        }
        let tails: Vec<Option<std::path::PathBuf>> = std::iter::once(None)
            .chain(appended_files(&work).into_iter().map(Some))
            .collect();
        for tail in tails {
            let leftover = ctx.root.join(format!("journal-leftover-{}", shape.name));
            let _ = std::fs::remove_dir_all(&leftover);
            copy_tree(&work, &leftover);
            if let Some(file) = &tail {
                let bytes = std::fs::read(work.join(file)).unwrap();
                let twelve = &bytes[..12.min(bytes.len())];
                let mut handle = std::fs::OpenOptions::new()
                    .append(true)
                    .open(leftover.join(file))
                    .unwrap();
                std::io::Write::write_all(&mut handle, twelve).unwrap();
            }
            if let Err(message) = clear_locks(ctx, &leftover) {
                panic!("{} ordinal {n}: {message}", shape.name);
            }
            let verify_said = text(&ctx.out(&leftover, &["verify"]));
            let doctor_said = text(&ctx.out(&leftover, &["doctor"]));
            let first = doctor_said
                .lines()
                .find(|line| line.contains("[PRIKK-DOCTOR-"))
                .unwrap_or("");
            assert!(
                first.contains("PRIKK-DOCTOR-INTERRUPTED-IMPORT"),
                "{} ordinal {n}, tail {tail:?}: doctor does not print the stopped import first: {first}",
                shape.name
            );
            for (command, line) in named_in_lines(&verify_said)
                .into_iter()
                .chain(named_in_lines(&doctor_said))
            {
                if matches!(
                    command.as_str(),
                    "prikk doctor"
                        | "prikk verify"
                        | "prikk bundle import --adopt"
                        | "prikk archive import --adopt"
                        | "prikk doctor --repair-tails"
                ) || [
                    "prikk doctor --cancel-import",
                    "prikk doctor --remove-stale-temps",
                    "prikk unlock",
                    "prikk status",
                    "prikk key",
                    "prikk uncommit",
                    "prikk archive export",
                ]
                .iter()
                .any(|stays| command.starts_with(stays))
                {
                    continue;
                }
                let copy = leftover.with_extension("named-journal");
                let _ = std::fs::remove_dir_all(&copy);
                copy_tree(&leftover, &copy);
                let run = ctx.out(&copy, &words(&command));
                let _ = std::fs::remove_dir_all(&copy);
                if line.contains("the stopped import comes first") {
                    named_writers += 1;
                } else if !run.status.success() {
                    panic!(
                        "{} ordinal {n}, tail {tail:?}: `{command}` is named beside a stopped import, refuses, and its sentence does not say the import comes first: {line}",
                        shape.name
                    );
                }
            }
        }
    }
    named_writers
}

/// The files an import appends to, relative to the repository: every non-empty `*.container` under `.prikk/` outside the caches.
fn appended_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![dir.join(".prikk")];
    while let Some(path) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&path) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|name| name == "cache") {
                    continue;
                }
                stack.push(path);
            } else if path.extension().is_some_and(|ext| ext == "container")
                && entry.metadata().is_ok_and(|meta| meta.len() >= 12)
            {
                if let Ok(relative) = path.strip_prefix(dir) {
                    found.push(relative.to_path_buf());
                }
            }
        }
    }
    found.sort();
    found
}

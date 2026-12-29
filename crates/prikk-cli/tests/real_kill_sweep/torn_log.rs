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
pub fn sweep(ctx: &Ctx, shape: &Shape) -> usize {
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
    let record = &full_log[usize::try_from(base_log_len).unwrap()..];
    let first_len =
        HEADER + usize::try_from(u64::from_be_bytes(record[42..50].try_into().unwrap())).unwrap();
    assert!(
        first_len > 12 && first_len <= record.len(),
        "{}: the first record's length {first_len} is not in the log's new bytes",
        shape.name
    );
    let work = ctx.root.join(format!("torn-work-{}", shape.name));
    let sink = ctx.root.join(format!("torn-out-{}.txt", shape.name));
    let mut leftovers = 0;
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
        // The state between the two writes: the pointer index grew, the log did not.
        if !(size(&work, POINTER_INDEX) > base_pointer_len && size(&work, LOG) == base_log_len) {
            continue;
        }
        for tear in [1, 12, first_len - 1] {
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
            if let Err(message) = judge(ctx, shape, &leftover) {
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

fn judge(ctx: &Ctx, shape: &Shape, leftover: &Path) -> Result<(), String> {
    clear_locks(ctx, leftover)?;
    // 1. Every command `verify` names works.
    let said = text(&ctx.out(leftover, &["verify"]));
    // **Not judged here: a stopped archive import.** Its journal is present, every writer refuses while it is (*an archive import did not finish ... run the same import again, or
    // `prikk doctor --cancel-import <id>`*), and `verify` names `ref complete` beside it as it did before this part. That is a finding of its own, in the round's report (0.72.0
    // does the same with no leftover at all); the walk below follows the refusal, which names the way.
    let journal_present = size(leftover, ".prikk/import/journal") > 0;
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

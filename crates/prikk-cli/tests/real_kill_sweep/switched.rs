// SPDX-License-Identifier: Apache-2.0
//! The sweeps of `branch switch` between two published branches (0.63.0 Series 3d H4), with the invariant: **no refusal's advice leads to a commit
//! that records, as the user's change, content a prikk command wrote to the worktree.** The user changes nothing in these shapes, so after any kill,
//! no advice followed and no plain `commit` after it may queue anything.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

use super::harness::{Ctx, Shape, args, copy_tree, plain_commit_recorded, text};
use super::shapes::{shape, the_repository_works, the_tree_of_a_clean_run};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// How many named commands are followed one after another.
const DEPTH: usize = 3;

/// The `prikk` commands in backticks in `said` that can be typed as they stand, with what `commit` needs to run at all.
fn named(said: &str) -> Vec<Vec<String>> {
    said.split('`')
        .skip(1)
        .step_by(2)
        .filter_map(|inside| inside.strip_prefix("prikk "))
        .filter(|inside| !inside.contains('<'))
        .map(|inside| {
            let mut words: Vec<String> = inside.split_whitespace().map(String::from).collect();
            if words[0] == "commit" {
                words.extend(args(&["--from-worktree", "-m", "advised"]));
            }
            words
        })
        .collect()
}

/// Run `command` on its own copy of `state`, then a plain commit there; then, from that copy, every command its output names, and so on. `Err` at the
/// first commit that queues what the user never wrote.
fn follow(
    ctx: &Ctx,
    state: &Path,
    command: &[String],
    trail: &[String],
    walked: &mut Vec<Vec<String>>,
) -> Result<(), String> {
    let mut trail = trail.to_vec();
    trail.push(command.join(" "));
    if walked.contains(&trail) {
        return Ok(());
    }
    walked.push(trail.clone());
    let copy = ctx.root.join(format!("advice-{}", trail.len()));
    let _ = std::fs::remove_dir_all(&copy);
    copy_tree(state, &copy);
    let words: Vec<&str> = command.iter().map(String::as_str).collect();
    let said = text(&ctx.out(&copy, &words));
    if said.contains("recorded worktree patch") {
        return Err(format!(
            "following {trail:?} queued what the user never wrote: {said}"
        ));
    }
    if let Some(said) = plain_commit_recorded(ctx, &copy) {
        return Err(format!(
            "after {trail:?}, a plain commit queued what the user never wrote: {said}"
        ));
    }
    if trail.len() < DEPTH {
        for next in named(&said) {
            follow(ctx, &copy, &next, &trail, walked)?;
        }
    }
    let _ = std::fs::remove_dir_all(&copy);
    Ok(())
}

/// The invariant, from the four commands a person would try after a kill; then, on `dir` itself, the way out `commit` or `doctor` names.
fn invariant_then_the_named_way_out(
    ctx: &Ctx,
    dir: &Path,
    from: &str,
    to: &str,
) -> Result<String, String> {
    let mut walked = Vec::new();
    for first in [
        args(&["commit", "--from-worktree", "-m", "mine"]),
        args(&["doctor"]),
        args(&["branch", "switch", from]),
        args(&["branch", "switch", to]),
    ] {
        follow(ctx, dir, &first, &[], &mut walked)?;
    }
    let read =
        |name: &str| std::fs::read_to_string(dir.join(".prikk").join(name)).unwrap_or_default();
    let marked = !read("worktree.marker").is_empty();
    let pointer_is_there = read("current-branch") == format!("heads/{}\n", short(to));
    // The window after the marker's clear: the pointer on the target, no marker, the record of the branch left.
    let before_the_record =
        !marked && pointer_is_there && read("worktree.baseline").contains(&format!(" {from} "));
    let way_out = args(&["branch", "switch", to]);
    let refused = text(&ctx.out(dir, &["commit", "--from-worktree", "-m", "mine"]));
    let doctor = text(&ctx.out(dir, &["doctor"]));
    if before_the_record {
        for (who, said) in [("commit", &refused), ("doctor", &doctor)] {
            if !named(said).contains(&way_out) {
                return Err(format!(
                    "before the record, {who} does not name `prikk branch switch {to}`: {said}"
                ));
            }
        }
    }
    // Under a marker, or over a torn pointer, the way out is what `commit` names first.
    let command = if marked || before_the_record {
        named(&refused).into_iter().next()
    } else {
        None
    };
    match command {
        None if marked => Err(format!("commit named no command under a marker: {refused}")),
        None => Ok(String::new()),
        Some(command) => {
            let words: Vec<&str> = command.iter().map(String::as_str).collect();
            let ran = ctx.out(dir, &words);
            if !ran.status.success() {
                return Err(format!(
                    "the command commit names, {command:?}, did not exit 0: {}",
                    text(&ran)
                ));
            }
            Ok(command.join(" "))
        }
    }
}

fn short(branch: &str) -> &str {
    branch.strip_prefix("heads/").unwrap_or(branch)
}

/// The worktree's files.
fn worktree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_type().unwrap().is_file())
        .map(|entry| {
            (
                PathBuf::from(entry.file_name()),
                std::fs::read(entry.path()).unwrap(),
            )
        })
        .collect()
}

/// `heads/main`: `a.txt`, `s.txt`. `heads/topic`: `a.txt` changed, `s.txt` the same, `t.txt` added. The repository is left on `from`.
fn published_pair(ctx: &Ctx, name: &str, from: &str) -> PathBuf {
    let base = ctx.repo(name);
    let seal = |message: &str| {
        ctx.ok(&base, &["commit", "--from-worktree", "-m", message]);
        ctx.ok(&base, &["seal", "--allow-no-audit"]);
    };
    std::fs::write(base.join("a.txt"), "one\n").unwrap();
    std::fs::write(base.join("s.txt"), "same\n").unwrap();
    seal("main");
    ctx.ok(
        &base,
        &["branch", "create", "heads/topic", "--from", "heads/main"],
    );
    ctx.ok(&base, &["branch", "switch", "heads/topic"]);
    std::fs::write(base.join("a.txt"), "two\n").unwrap();
    std::fs::write(base.join("t.txt"), "topic only\n").unwrap();
    seal("topic");
    ctx.ok(&base, &["branch", "switch", from]);
    base
}

fn switch_between(
    ctx: &Ctx,
    name: &'static str,
    tag: &str,
    from: &'static str,
    to: &'static str,
) -> Shape {
    let base = published_pair(ctx, tag, from);
    let argv = args(&["branch", "switch", to]);
    let clean = the_tree_of_a_clean_run(ctx, &base, &argv, None);
    let clean_files = {
        let work = ctx.root.join(format!("{tag}-clean"));
        copy_tree(&base, &work);
        ctx.ok(&work, &["branch", "switch", to]);
        worktree(&work)
    };
    let mut shape = shape(name, base, argv, move |ctx, d| {
        let left = worktree(d);
        if left != clean_files {
            eprintln!("the worktree differs from a clean switch's: {left:?}");
        }
        ctx.exit(d, &["verify"]) == 0
            && left == clean_files
            && the_repository_works(ctx, d, &clean, &[], &[])
    });
    shape.before_the_rerun = Some(Box::new(move |ctx, d| {
        invariant_then_the_named_way_out(ctx, d, from, to)
    }));
    shape.commit_records_nothing = true;
    shape
}

/// `branch switch heads/topic` from `heads/main`: it changes `a.txt` and adds `t.txt`.
pub fn to_a_branch_with_more(ctx: &Ctx) -> Shape {
    switch_between(
        ctx,
        "branch switch (published)",
        "base-switch",
        "heads/main",
        "heads/topic",
    )
}

/// The way back: it changes `a.txt` and deletes `t.txt`.
pub fn to_a_branch_with_less(ctx: &Ctx) -> Shape {
    switch_between(
        ctx,
        "branch switch (published, deleting)",
        "base-switch-back",
        "heads/topic",
        "heads/main",
    )
}

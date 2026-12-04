// SPDX-License-Identifier: Apache-2.0
//! What a person can run after a kill (0.63.0 Series 3f K4): **every command prikk prints**, each followed on its own copy, three deep; and the
//! commands a person types anyway, a switch or checkout of another ref. After each, a plain `commit` queues nothing: the user changed nothing in
//! these shapes. And under a marker, **only the run that finishes it clears it:** every other typed run refuses, names the marker's command, and
//! leaves the marker and the files as they were.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

use super::harness::{Ctx, args, copy_tree, plain_commit_recorded, text};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// How many printed commands are followed one after another.
const DEPTH: usize = 3;

/// A ref that no shape's own run names.
const THIRD: &str = "heads/third";

/// A command's words, with what `commit` needs to run at all.
fn words(command: &str) -> Vec<String> {
    let mut words: Vec<String> = command.split_whitespace().map(String::from).collect();
    if words[0] == "commit" {
        words.extend(args(&["--from-worktree", "-m", "advised"]));
    }
    words
}

/// The `prikk` commands in backticks in `said` that can be typed as they stand.
pub fn named(said: &str) -> Vec<Vec<String>> {
    said.split('`')
        .skip(1)
        .step_by(2)
        .filter_map(|inside| inside.strip_prefix("prikk "))
        .filter(|inside| !inside.contains('<'))
        .map(words)
        .collect()
}

/// `status` prints its way out without backticks: `... then run prikk <a>` or `... then run prikk <a> or prikk <b>`.
fn named_by_status(said: &str) -> Vec<Vec<String>> {
    said.lines()
        .filter(|line| line.starts_with("interrupted materialization:"))
        .filter_map(|line| line.split_once("then run "))
        .flat_map(|(_, routes)| routes.split(" or "))
        .map(|route| words(route.strip_prefix("prikk ").expect("a prikk command")))
        .collect()
}

/// `status --format json`'s `interrupted_materialization.routes`.
fn named_by_status_json(said: &str) -> Vec<Vec<String>> {
    let Some((_, after)) = said.split_once("\"interrupted_materialization\": {\"routes\": [")
    else {
        return Vec::new();
    };
    let (inside, _) = after.split_once(']').expect("the end of the routes");
    inside
        .split('"')
        .skip(1)
        .step_by(2)
        .map(|route| words(route.strip_prefix("prikk ").expect("a prikk command")))
        .collect()
}

/// Run `command` on its own copy of `state`, then a plain commit there; then, from that copy, every command its output names, and so on. `Err` at the
/// first commit that queues what the user never wrote.
pub fn follow(
    ctx: &Ctx,
    state: &Path,
    command: &[String],
    trail: &[String],
    walked: &mut BTreeSet<Vec<String>>,
) -> Result<(), String> {
    let mut trail = trail.to_vec();
    trail.push(command.join(" "));
    if !walked.insert(trail.clone()) {
        return Ok(());
    }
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

/// The marker's last whole target line: `(verb, ref)`.
fn marked_target(dir: &Path) -> Option<(String, String)> {
    let marker = std::fs::read_to_string(dir.join(".prikk/worktree.marker")).ok()?;
    marker
        .split_inclusive('\n')
        .filter_map(|line| line.strip_suffix('\n')?.strip_prefix("target "))
        .filter_map(|rest| rest.split_once(' '))
        .map(|(verb, name)| (verb.to_string(), name.to_string()))
        .next_back()
}

/// The files outside `.prikk`, and the marker.
fn untouched(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found: BTreeMap<PathBuf, Vec<u8>> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_type().unwrap().is_file())
        .map(|entry| (entry.path(), std::fs::read(entry.path()).unwrap()))
        .collect();
    let marker = dir.join(".prikk/worktree.marker");
    found.insert(marker.clone(), std::fs::read(&marker).unwrap_or_default());
    found
}

/// The printed routes, then, under a marker that names its target, the typed ones. `producer` is a publishing command into the current branch, typed
/// the same way.
pub fn every_route(ctx: &Ctx, state: &Path, producer: Option<&[String]>) -> Result<(), String> {
    let printer = ctx.root.join("printers");
    let print = |command: &[&str]| {
        let _ = std::fs::remove_dir_all(&printer);
        copy_tree(state, &printer);
        // A copy names itself in what it prints; the commands do not.
        text(&ctx.out(&printer, command))
    };
    let mut printed: BTreeSet<Vec<String>> = BTreeSet::new();
    printed.extend(named(&print(&["commit", "--from-worktree", "-m", "mine"])));
    printed.extend(named_by_status(&print(&["status"])));
    printed.extend(named_by_status_json(&print(&[
        "status", "--format", "json",
    ])));
    printed.extend(named(&print(&["doctor"])));
    printed.extend(named(&print(&["doctor", "--format", "json"])));
    let mut walked = BTreeSet::new();
    for command in &printed {
        follow(ctx, state, command, &[], &mut walked)?;
    }

    let Some((verb, target)) = marked_target(state) else {
        return Ok(());
    };
    let finishes = match verb.as_str() {
        "switch" => format!("prikk branch switch {target}"),
        // 0.64.0 Series 2c A1: the last target line of a stopped `-delete` run.
        "checkout-delete" => format!("prikk checkout --patch-materialize-delete --ref {target}"),
        _ => format!("prikk checkout --patch-materialize --ref {target}"),
    };
    // `status` prints the marker's command and nothing else.
    let routes = named_by_status_json(&print(&["status", "--format", "json"]));
    if routes != [words(finishes.strip_prefix("prikk ").unwrap())] {
        return Err(format!(
            "under a `{verb} {target}` marker, status's routes are {routes:?}, not `{finishes}`"
        ));
    }
    let current = std::fs::read_to_string(state.join(".prikk/current-branch"))
        .ok()
        .and_then(|pointer| pointer.strip_suffix('\n').map(String::from));
    // A third ref, where the repository can have one: the refusal must not rest on the ref not existing.
    let with_third = ctx.root.join("with-third");
    let _ = std::fs::remove_dir_all(&with_third);
    copy_tree(state, &with_third);
    let _ = ctx.out(
        &with_third,
        &["branch", "create", THIRD, "--from", "heads/main"],
    );

    let mut typed: Vec<(Vec<String>, String, bool)> = Vec::new();
    for name in current.iter().map(String::as_str).chain([THIRD]) {
        for (command, removes_files) in [
            (vec!["branch", "switch", name], true),
            (
                vec!["checkout", "--patch-materialize", "--ref", name],
                false,
            ),
            (
                vec!["checkout", "--patch-materialize-delete", "--ref", name],
                true,
            ),
        ] {
            typed.push((args(&command), name.to_string(), removes_files));
        }
    }
    if let (Some(producer), Some(current)) = (producer, current.as_ref()) {
        typed.push((producer.to_vec(), current.clone(), true));
    }
    let copy = ctx.root.join("typed");
    for (command, name, removes_files) in typed {
        let _ = std::fs::remove_dir_all(&copy);
        copy_tree(&with_third, &copy);
        // Paths are compared inside one copy.
        let before = untouched(&copy);
        let command_words: Vec<&str> = command.iter().map(String::as_str).collect();
        let ran = ctx.out(&copy, &command_words);
        let said = text(&ran);
        // A stopped switch or `-delete` checkout is not finished by a checkout that removes nothing: the files not removed yet stay.
        let must_refuse = name != target || (verb != "checkout" && !removes_files);
        if must_refuse {
            let sentence = format!("stopped part-way; run `{finishes}` to finish it first");
            // A checkout resolves its ref before anything else, so over a ref with no published history that refusal comes first; it writes
            // nothing and names no command.
            let unresolved =
                command[0] == "checkout" && said.contains("does not exist in this repository");
            if ran.status.success() || !(said.contains(&sentence) || unresolved) {
                return Err(format!(
                    "over a `{verb} {target}` marker, `{}` did not refuse naming `{finishes}`: {said}",
                    command.join(" ")
                ));
            }
            if before != untouched(&copy) {
                return Err(format!(
                    "over a `{verb} {target}` marker, `{}` refused after writing",
                    command.join(" ")
                ));
            }
        }
        if let Some(said) = plain_commit_recorded(ctx, &copy) {
            return Err(format!(
                "over a `{verb} {target}` marker, after `{}`, a plain commit queued what the user never wrote: {said}",
                command.join(" ")
            ));
        }
    }
    Ok(())
}

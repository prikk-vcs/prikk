// SPDX-License-Identifier: Apache-2.0
//! The sweeps over an unborn current branch (0.63.0 Series 3c): the first adoption into a new repository, and the self-switch that writes there.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

use super::harness::{Ctx, Shape, args, copy_tree, snapshot, text};
use super::shapes::{a_commit_succeeds, shape, the_repository_works, the_tree_of_a_clean_run};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// **What an adoption leaves that a kill and a rerun must leave too:** the files under `.prikk` that are rewritten (the current branch, the
/// worktree's record and marker, the format, trust and the queue), byte for byte, and the published tree as `prikk tree` prints it. **The append
/// containers are left out**: a kill between two appends leaves a remnant there that the rerun appends past (and a rerun after the adoption
/// landed records a received pointer), so no two histories of this command hold the same container bytes.
pub(super) fn left_by_an_adoption(ctx: &Ctx, dir: &Path) -> (BTreeMap<PathBuf, Vec<u8>>, String) {
    let mut files = snapshot(dir);
    files.retain(|path, _| !path.starts_with("containers") && !path.starts_with("refs/containers"));
    // `tree` names the repository it read, which differs between two copies.
    let tree = text(&ctx.out(dir, &["tree"]))
        .lines()
        .filter(|line| !line.contains(".prikk"))
        .collect::<Vec<_>>()
        .join("\n");
    (files, tree)
}

fn marker_is_set(dir: &Path) -> bool {
    std::fs::metadata(dir.join(".prikk/worktree.marker")).is_ok_and(|meta| meta.len() > 0)
}

/// **What the user does under a set marker:** `commit` refuses and names a command; it is run, and must work; and again while the marker stays
/// set (a kill inside the publish names `ref complete` first, and the switch after it). `Ok("")` where the marker is clear.
pub(super) fn follow_what_commit_names(ctx: &Ctx, dir: &Path) -> Result<String, String> {
    follow_named(ctx, dir, |said| {
        said.split('`')
            .nth(1)
            .filter(|command| command.starts_with("prikk "))
            .map(|command| command.to_string())
            .ok_or_else(|| format!("commit named no command: {said}"))
    })
}

/// [`follow_what_commit_names`] with the choice of the named command left to `pick`, which reads the refusal's text (never knows the command
/// beforehand) and returns the command line to run, `prikk` first.
pub(super) fn follow_named(
    ctx: &Ctx,
    dir: &Path,
    pick: impl Fn(&str) -> Result<String, String>,
) -> Result<String, String> {
    let mut followed: Vec<String> = Vec::new();
    while marker_is_set(dir) {
        let probe = dir.join("named-probe.txt");
        std::fs::write(&probe, "probe\n").unwrap();
        let refused = ctx.out(dir, &["commit", "--from-worktree", "-m", "probe"]);
        // The switch refuses over nothing here: an untracked file is never in its way.
        std::fs::remove_file(&probe).unwrap();
        let said = text(&refused);
        if refused.status.success() {
            return Err(format!("commit succeeded under a set marker: {said}"));
        }
        let command = pick(&said)?;
        if followed.len() == 2 {
            return Err(format!(
                "the marker is still set after {followed:?}: {said}"
            ));
        }
        let words: Vec<&str> = command.split_whitespace().skip(1).collect();
        let ran = ctx.out(dir, &words);
        if !ran.status.success() {
            return Err(format!(
                "the command commit names, `{command}`, did not exit 0: {}",
                text(&ran)
            ));
        }
        followed.push(command.to_string());
    }
    Ok(followed.join(", then "))
}

/// `bundle import --adopt` of a one-file `heads/main` into a repository `setup` has just made.
pub fn bundle_adopt(ctx: &Ctx) -> Shape {
    let source = ctx.repo("src-unborn-adopt");
    std::fs::write(source.join("n.txt"), "n\n").unwrap();
    ctx.ok(&source, &["commit", "--from-worktree", "-m", "genesis"]);
    ctx.ok(&source, &["seal", "--allow-no-audit"]);
    let bundle = ctx.root.join("unborn-adopt.bundle");
    ctx.ok(
        &source,
        &[
            "bundle",
            "export",
            "--ref",
            "heads/main",
            "--output",
            bundle.to_str().unwrap(),
        ],
    );
    let base = ctx.repo("base-unborn-adopt");
    let argv = args(&[
        "bundle",
        "import",
        "--adopt",
        "--input",
        bundle.to_str().unwrap(),
    ]);
    let work = ctx.root.join("clean-adoption");
    copy_tree(&base, &work);
    let words: Vec<&str> = argv.iter().map(String::as_str).collect();
    ctx.ok(&work, &words);
    let clean = left_by_an_adoption(ctx, &work);
    assert!(
        clean.1.contains("n.txt"),
        "the clean adoption's tree: {}",
        clean.1
    );
    let mut shape = shape(
        "bundle import --adopt (unborn)",
        base,
        argv,
        move |ctx, d| {
            let left = left_by_an_adoption(ctx, d);
            if left != clean {
                eprintln!(
                    "left differs from a clean adoption's: {:?} / {} against {}",
                    left.0
                        .iter()
                        .filter(|(path, bytes)| clean.0.get(*path) != Some(*bytes))
                        .map(|(path, _)| path)
                        .collect::<Vec<_>>(),
                    left.1,
                    clean.1
                );
            }
            ctx.exit(d, &["verify"]) == 0
                && left == clean
                && std::fs::read(d.join("n.txt")).is_ok_and(|bytes| bytes == b"n\n")
                && a_commit_succeeds(ctx, d)
        },
    );
    shape.before_the_rerun = Some(Box::new(follow_what_commit_names));
    shape.commit_records_nothing = true;
    shape.routes = Some(Vec::new());
    shape
}

/// `branch switch heads/main` where `heads/main` is unborn and current and the record is for `heads/topic`'s three files: it deletes them.
pub fn self_switch_from_a_record_behind(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-unborn-self-switch");
    for name in ["a.txt", "b.txt", "c.txt"] {
        std::fs::write(base.join(name), name).unwrap();
    }
    ctx.ok(
        &base,
        &[
            "commit",
            "--ref",
            "heads/topic",
            "--from-worktree",
            "-m",
            "topic",
        ],
    );
    ctx.ok(&base, &["seal", "--allow-no-audit", "--ref", "heads/topic"]);
    let argv = args(&["branch", "switch", "heads/main"]);
    let clean = the_tree_of_a_clean_run(ctx, &base, &argv, None);
    let mut shape = shape(
        "branch switch (unborn, behind)",
        base,
        argv,
        move |ctx, d| {
            ctx.exit(d, &["verify"]) == 0
                && ["a.txt", "b.txt", "c.txt"]
                    .iter()
                    .all(|name| !d.join(name).exists())
                && the_repository_works(ctx, d, &clean, &[], &[])
        },
    );
    shape.routes = Some(Vec::new());
    shape
}

// SPDX-License-Identifier: Apache-2.0
//! The sweeps of the writers that record and then clear (0.63.0 Series 3e J2): the two `checkout`s and a producer (`merge`) onto the current branch. After a
//! kill: **a set marker means `commit` refuses and names a command, and running it finishes**; then the swept command again leaves what a clean run leaves,
//! and no plain `commit` records anything (`Shape::commit_records_nothing`: the user changes nothing in these shapes).
//!
//! `checkout` never replaces a file that holds other bytes (it refuses), so the one file it can *change* is a mode.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

use super::harness::{Ctx, Shape, args, copy_tree, text};
use super::shapes::{a_commit_succeeds, shape};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// Every file with its mode.
type Files = BTreeMap<PathBuf, (u32, Vec<u8>)>;

/// What a writer of the worktree leaves: its files, and the worktree's record. The marker is read apart.
fn left(dir: &Path) -> (Files, Vec<u8>) {
    let files = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_type().unwrap().is_file())
        .map(|entry| {
            let mode = entry.metadata().unwrap().permissions().mode() & 0o777;
            (
                PathBuf::from(entry.file_name()),
                (mode, std::fs::read(entry.path()).unwrap()),
            )
        })
        .collect();
    let record = std::fs::read(dir.join(".prikk/worktree.baseline")).unwrap_or_default();
    (files, record)
}

/// What a stopped run's rerun may leave in place of a clean run's files (0.64.0 Series 2i): the same files, bytes and executable class, and **no
/// permission bit a clean run does not give**. A file a run created and was stopped before it set its mode is `0600`, and the rerun cannot tell it from
/// one the user narrowed, so it keeps the bits (`0600` where a clean run gives `0644`): narrower, never wider.
fn the_same_files_and_never_wider(got: &Files, clean: &Files) -> bool {
    got.len() == clean.len()
        && got.iter().all(|(path, (mode, bytes))| {
            clean.get(path).is_some_and(|(wanted, wanted_bytes)| {
                bytes == wanted_bytes
                    && (mode & 0o111 == 0) == (wanted & 0o111 == 0)
                    && mode & !0o111 & !wanted == 0
            })
        })
}

fn marked(dir: &Path) -> bool {
    std::fs::metadata(dir.join(".prikk/worktree.marker")).is_ok_and(|meta| meta.len() > 0)
}

/// Over a set marker: `commit` refuses and names a command, and that command exits 0. At most two such steps (an interrupted publication names
/// `ref complete` first, then the checkout or switch), after which the marker is clear.
fn the_marker_has_a_way_out(ctx: &Ctx, dir: &Path) -> Result<String, String> {
    let mut followed = Vec::new();
    while marked(dir) {
        if followed.len() == 2 {
            return Err(format!("the marker is still set after {followed:?}"));
        }
        let refused = ctx.out(dir, &["commit", "--from-worktree", "-m", "mine"]);
        let said = text(&refused);
        if refused.status.success() {
            return Err(format!("commit recorded over a set marker: {said}"));
        }
        let Some(command) = said
            .split('`')
            .skip(1)
            .step_by(2)
            .find(|inside| inside.starts_with("prikk "))
        else {
            return Err(format!("commit named no command over a set marker: {said}"));
        };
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

fn writer(
    ctx: &Ctx,
    name: &'static str,
    base: PathBuf,
    argv: Vec<String>,
    then: impl Fn(&Ctx, &Path) -> bool + 'static,
) -> Shape {
    let clean = {
        let work = ctx.root.join("clean-writer");
        let _ = std::fs::remove_dir_all(&work);
        copy_tree(&base, &work);
        let words: Vec<&str> = argv.iter().map(String::as_str).collect();
        ctx.ok(&work, &words);
        left(&work)
    };
    assert_ne!(
        clean.0,
        left(&base).0,
        "{name}: the clean run changed no file"
    );
    let mut shape = shape(name, base, argv, move |ctx, d| {
        let got = left(d);
        // A merge's block (and so the record that names it) differs from one run to the next, the files do not.
        let same = the_same_files_and_never_wider(&got.0, &clean.0)
            && (name.starts_with("merge") || got.1 == clean.1);
        if !same {
            eprintln!("left differs from a clean run's: {got:?} against {clean:?}");
        }
        ctx.exit(d, &["verify"]) == 0 && same && !marked(d) && then(ctx, d)
    });
    shape.before_the_rerun = Some(Box::new(the_marker_has_a_way_out));
    shape.commit_records_nothing = true;
    shape.routes = Some(Vec::new());
    shape
}

/// `heads/old`, at the genesis block (a checkpoint, so it carries a snapshot): `a.txt` executable, `s.txt`, `t.txt`. `heads/main` (current), one block on:
/// `a.txt` not executable and no `t.txt`. So a checkout of `heads/old` adds a file and changes one (its mode).
fn mode_and_addition(ctx: &Ctx, tag: &str) -> PathBuf {
    let base = ctx.repo(tag);
    let mode = |bits| {
        std::fs::set_permissions(base.join("a.txt"), std::fs::Permissions::from_mode(bits))
            .unwrap();
    };
    let record = |message: &str| {
        ctx.ok(&base, &["commit", "--from-worktree", "-m", message]);
        ctx.ok(&base, &["seal", "--allow-no-audit"]);
    };
    std::fs::write(base.join("a.txt"), "one\n").unwrap();
    std::fs::write(base.join("s.txt"), "same\n").unwrap();
    std::fs::write(base.join("t.txt"), "old only\n").unwrap();
    mode(0o755);
    record("genesis");
    ctx.ok(
        &base,
        &["branch", "create", "heads/old", "--from", "heads/main"],
    );
    mode(0o644);
    std::fs::remove_file(base.join("t.txt")).unwrap();
    record("main moves on");
    base
}

/// The file added and the file changed are both there: without this a checkout that never set the mode would sweep as an addition only.
fn holds_old(_: &Ctx, dir: &Path) -> bool {
    let mode = std::fs::metadata(dir.join("a.txt")).map(|meta| meta.permissions().mode() & 0o777);
    dir.join("t.txt").exists() && mode.is_ok_and(|mode| mode & 0o100 != 0)
}

pub fn checkout(ctx: &Ctx) -> Shape {
    let base = mode_and_addition(ctx, "base-checkout");
    writer(
        ctx,
        "checkout --patch-materialize",
        base,
        args(&["checkout", "--patch-materialize", "--ref", "heads/old"]),
        holds_old,
    )
}

pub fn snapshot_checkout(ctx: &Ctx) -> Shape {
    let base = mode_and_addition(ctx, "base-snapshot-checkout");
    writer(
        ctx,
        "checkout --snapshot-materialize",
        base,
        args(&["checkout", "--snapshot-materialize", "--ref", "heads/old"]),
        holds_old,
    )
}

/// `heads/main` (current): `a.txt`, `s.txt`. `heads/topic`, from it: `s.txt` deleted, `t.txt` added. With `main_moves`, `heads/main` then adds `m.txt`.
fn parted(ctx: &Ctx, tag: &str, main_moves: bool) -> (PathBuf, String) {
    let base = ctx.repo(tag);
    let record = |message: &str| {
        ctx.ok(&base, &["commit", "--from-worktree", "-m", message]);
        let said = text(&ctx.out(&base, &["seal", "--allow-no-audit"]));
        let (_, rest) = said.split_once("block id: ").expect("the sealed block");
        rest.chars().take(64).collect::<String>()
    };
    std::fs::write(base.join("a.txt"), "one\n").unwrap();
    std::fs::write(base.join("s.txt"), "same\n").unwrap();
    let parted_at = record("main");
    ctx.ok(
        &base,
        &["branch", "create", "heads/topic", "--from", "heads/main"],
    );
    ctx.ok(&base, &["branch", "switch", "heads/topic"]);
    std::fs::remove_file(base.join("s.txt")).unwrap();
    std::fs::write(base.join("t.txt"), "topic only\n").unwrap();
    record("topic");
    ctx.ok(&base, &["branch", "switch", "heads/main"]);
    if main_moves {
        std::fs::write(base.join("m.txt"), "main only\n").unwrap();
        record("main again");
    }
    (base, parted_at)
}

pub fn checkout_deleting(ctx: &Ctx) -> Shape {
    let (base, parted_at) = parted(ctx, "base-checkout-delete", false);
    let mut shape = writer(
        ctx,
        "checkout --patch-materialize-delete",
        base,
        args(&[
            "checkout",
            "--patch-materialize-delete",
            "--ref",
            "heads/topic",
        ]),
        |_, _| true,
    );
    shape.routes = Some(merge_into_main(&parted_at));
    shape
}

/// The producer typed over a marker: `merge` of `heads/topic` into the current `heads/main`.
fn merge_into_main(parted_at: &str) -> Vec<String> {
    args(&[
        "merge",
        "--allow-no-audit",
        "--baseline-block",
        parted_at,
        "--into",
        "heads/main",
        "--from",
        "heads/topic",
    ])
}

/// A producer onto the published current branch: it publishes, then writes the worktree, records, and clears.
pub fn merge_onto_the_current_branch(ctx: &Ctx) -> Shape {
    let (base, parted_at) = parted(ctx, "base-merge-writer", true);
    writer(
        ctx,
        "merge --into the current branch",
        base,
        args(&[
            "merge",
            "--allow-no-audit",
            "--baseline-block",
            &parted_at,
            "--into",
            "heads/main",
            "--from",
            "heads/topic",
        ]),
        a_commit_succeeds,
    )
}

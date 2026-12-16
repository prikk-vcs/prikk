// SPDX-License-Identifier: Apache-2.0
//! 0.69.0 Series 2: the sweep row of `doctor --cancel-import` over **a published tip with its files in the worktree**. The older `cancel_import` row cuts an
//! import before any ref; this one cuts an `--adopt` import killed after it published `heads/main`, wrote the files and left the switch marker set, and
//! kills the cancel at each of **its** mutating syscalls (the marker, the removals, the cuts, the record, the cache, the journal).
//!
//! After a kill and the recovery a person has (the same cancel again, or the way a refusal names), the repository holds no branch of the import, none of its
//! files and no marker, `verify` and `doctor` are clean, and nothing of the import is left in the worktree for a `commit` to take (`commit_records_nothing` is not set: the starting state
//! is itself a stopped run, where `commit` refuses even a user's file, so that control could not fail).

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

use super::harness::{Ctx, Shape, args, copy_tree, text};
use super::shapes::shape;
use std::path::Path;

pub fn cancel_import_published(ctx: &Ctx) -> Shape {
    use prikk_test_support::ptrace_sweep::{self, When};
    let source = ctx.repo("src-import-published");
    ctx.gens(&source, 3, false, 1);
    let archive = ctx.root.join("a-published.prepo");
    let _ = std::fs::remove_file(&archive);
    ctx.ok(&source, &["archive", "export", archive.to_str().unwrap()]);
    // The receiver: `init`, the sender's key adopted (the same key directory, so the same key), heads/main unborn.
    let base = ctx.root.join("base-cancel-published");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    ctx.ok(&base, &["init", "."]);
    let listed = ctx.ok(&source, &["trust", "maintainer", "list"]);
    let (key_id, public_key) = listed
        .split_whitespace()
        .zip(listed.split_whitespace().skip(1))
        .find(|(id, key)| id.starts_with("ed25519-") && key.len() == 64)
        .map(|(id, key)| (id.to_string(), key.to_string()))
        .unwrap_or_else(|| panic!("no maintainer key listed: {listed}"));
    ctx.ok(
        &base,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            &key_id,
            "--public-key",
            &public_key,
        ],
    );
    let sink = ctx.root.join("import-published-out.txt");
    let import = |dir: &Path| {
        ctx.prikk(
            dir,
            &["archive", "import", archive.to_str().unwrap(), "--adopt"],
        )
    };
    let dry_dir = ctx.root.join("dry-import-published");
    let _ = std::fs::remove_dir_all(&dry_dir);
    copy_tree(&base, &dry_dir);
    let total = ptrace_sweep::trace(&import(&dry_dir), &sink, None, When::Entry)
        .unwrap()
        .mutating
        .len() as u64;
    let _ = std::fs::remove_dir_all(&dry_dir);
    // The last ordinal that leaves the import unfinished with the marker set and the files written.
    let state = ctx.root.join("published-state");
    let mut found = false;
    for n in (1..total).rev() {
        let _ = std::fs::remove_dir_all(&state);
        copy_tree(&base, &state);
        ptrace_sweep::trace(&import(&state), &sink, Some(n), When::Entry).unwrap();
        for lock in super::harness::lock_files(&state) {
            let _ = ctx.out(
                &state,
                &["unlock", "--lock", lock.to_str().unwrap(), "--force"],
            );
        }
        let marker =
            std::fs::metadata(state.join(".prikk/worktree.marker")).is_ok_and(|m| m.len() > 0);
        let files = (1..=3).all(|i| state.join(format!("g{i}.txt")).exists());
        if marker && files && text(&ctx.out(&state, &["doctor"])).contains("INTERRUPTED-IMPORT") {
            found = true;
            break;
        }
    }
    assert!(
        found,
        "no kill point leaves the import unfinished with its files written"
    );
    let doctor = text(&ctx.out(&state, &["doctor"]));
    let id = doctor
        .split("(id ")
        .nth(1)
        .map(|r| {
            r.chars()
                .take_while(char::is_ascii_hexdigit)
                .collect::<String>()
        })
        .unwrap_or_else(|| panic!("no interrupted import in: {doctor}"));
    let mut s = shape(
        "cancel-import of a published tip",
        state,
        args(&["doctor", "--cancel-import", &id]),
        |ctx, d| {
            let branches = text(&ctx.out(d, &["branch", "list"]));
            let published = branches.lines().any(|l| {
                let mut w = l.trim_start_matches("* ").split_whitespace();
                w.next() == Some("heads/main") && w.next().is_some_and(|x| x.len() == 64)
            });
            !published
                && (1..=3).all(|i| !d.join(format!("g{i}.txt")).exists())
                && std::fs::metadata(d.join(".prikk/worktree.marker")).is_ok_and(|m| m.len() == 0)
                && ctx.clean(d)
        },
    );
    // `commit_records_nothing` is not set: the starting state itself is a stopped run (marker set), where a plain `commit` refuses even a user's file,
    // so that control could not fail. The check holds the same thing directly: no branch, no file of the import, no marker.
    s.verify_may_fail = false;
    s
}

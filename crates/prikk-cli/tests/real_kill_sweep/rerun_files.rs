// SPDX-License-Identifier: Apache-2.0
//! 0.70.0 fix round: **the same `bundle import --adopt`, run again after a kill, writes the files.** The import is killed at every mutating syscall; the dead holder's
//! locks are cleared (`prikk unlock`); where the import itself refuses and names `prikk ref complete` that is run; then the same import runs again. No `branch switch`
//! is followed: the rerun alone must end with **every file of the branch's tip in the worktree** (the branch is the current one), `verify` 0, no marker left and a
//! commit that works. The earlier rows of `advance.rs` follow the way `commit` names (`branch switch`), which hides a rerun that says *nothing to adopt* and writes nothing.
//!
//! Four shapes: a receiver with **no maintainer key** and a bundle with the sender's records, a receiver **with its own key** and a plain bundle; each for a first adoption
//! (the branch is unborn) and for an advance (the branch holds two states).

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

use super::advance::{export_with_records, keyless_receiver};
use super::harness::{Ctx, Shape, args, copy_tree};
use super::shapes::{a_commit_succeeds, shape};
use super::unborn::left_by_an_adoption;
use std::path::Path;

/// Every file the tip holds is in the worktree with its content (`g1.txt` … `g4.txt`, one per generation).
fn every_file(dir: &Path) -> bool {
    (1..=4).all(|i| {
        std::fs::read(dir.join(format!("g{i}.txt")))
            .is_ok_and(|bytes| bytes == format!("gen {i}\n").as_bytes())
    })
}

/// The worktree's files outside `.prikk`, with their bytes.
fn worktree_files(dir: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name() != ".prikk" && entry.path().is_file())
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                std::fs::read(entry.path()).unwrap(),
            )
        })
        .collect()
}

/// A worktree with no interrupted-materialization record left.
fn no_marker(dir: &Path) -> bool {
    std::fs::metadata(dir.join(".prikk/worktree.marker")).is_ok_and(|meta| meta.len() == 0)
        || std::fs::metadata(dir.join(".prikk/worktree.marker")).is_err()
}

pub fn rerun(ctx: &Ctx, keyless: bool, advance: bool) -> Shape {
    // A sender of its own where the receiver is keyless (its key is the thing the receiver does not have); the same keys where the receiver has its own.
    // Named after this test's own directory, so two of these running side by side never share one.
    let own = ctx.root.file_name().unwrap().to_string_lossy().into_owned();
    let sender_ctx = if keyless {
        Ctx::new(&format!("rf-s-{own}"))
    } else {
        Ctx::new(&format!("rf-unused-{own}"))
    };
    let sender: &Ctx = if keyless { &sender_ctx } else { ctx };
    let source = sender.repo("src-rerun");
    sender.gens(&source, 2, false, 1);
    let first = ctx.root.join("first.bundle");
    let target = ctx.root.join("target.bundle");
    let export = |out: &Path| {
        if keyless {
            export_with_records(sender, &source, "heads/main", out);
        } else {
            sender.ok(
                &source,
                &[
                    "bundle",
                    "export",
                    "--ref",
                    "heads/main",
                    "--output",
                    out.to_str().unwrap(),
                ],
            );
        }
    };
    export(&first);
    sender.gens(&source, 2, false, 3);
    export(&target);

    let base = if keyless {
        let base = keyless_receiver(ctx, "base-rerun", sender, &source);
        let seed = ctx.config.join("prikk/author.seed");
        ctx.ok(
            &base,
            &[
                "key",
                "generate",
                "--out",
                seed.to_str().unwrap(),
                "--role",
                "author",
            ],
        );
        base
    } else {
        ctx.repo("base-rerun")
    };
    let _ = std::fs::remove_dir_all(&sender_ctx.root);
    if advance {
        ctx.ok(
            &base,
            &[
                "bundle",
                "import",
                "--adopt",
                "--input",
                first.to_str().unwrap(),
            ],
        );
        assert!(!base.join("g3.txt").exists(), "the base holds two states");
    }
    let argv = args(&[
        "bundle",
        "import",
        "--adopt",
        "--input",
        target.to_str().unwrap(),
    ]);
    let work = ctx.root.join("clean-rerun");
    copy_tree(&base, &work);
    let words: Vec<&str> = argv.iter().map(String::as_str).collect();
    ctx.ok(&work, &words);
    assert!(every_file(&work), "the clean import writes every file");
    let clean = left_by_an_adoption(ctx, &work);
    let name: &'static str = match (keyless, advance) {
        (true, true) => "bundle import --adopt again (keyless, advance)",
        (true, false) => "bundle import --adopt again (keyless, first adoption)",
        (false, true) => "bundle import --adopt again (own key, advance)",
        (false, false) => "bundle import --adopt again (own key, first adoption)",
    };
    let mut shape = shape(name, base, argv, move |ctx, d| {
        let left = left_by_an_adoption(ctx, d);
        // A key of its own signs records that carry a time, so only the tree is the same; carried records are byte for byte the clean run's.
        let same = if keyless {
            left == clean
        } else {
            left.1 == clean.1
        };
        ctx.exit(d, &["verify"]) == 0
            && same
            && every_file(d)
            && no_marker(d)
            && a_commit_succeeds(ctx, d)
    });
    shape.commit_records_nothing = true;
    shape
}

/// **A file the user changed is kept, and a worktree no interruption left is not the import's business** (0.70.0 fix round, §1).
///
/// First half: the import is killed at every mutating syscall; at each cut that leaves the switch marker set, the user changes `g1.txt` and the same import runs again. It
/// must exit 0 and leave the user's bytes; where the branch already held the tip it says why the files were not written (*restore or move aside …*), and nothing of the
/// tip's other files appears. The user's change is then undone and the same import again writes every file. At least one cut must be of the kind that reaches the sentence.
///
/// Second half: after a **complete** import, with no marker, a changed file and the same import again: *nothing to adopt*, nothing written, no marker set.
pub fn changed_file_is_kept(ctx: &Ctx) {
    use prikk_test_support::ptrace_sweep::{self, When};
    // Keyless, with the sender's records: the shape in which a cut leaves a publication that only the bundle's record can finish.
    let shape = rerun(ctx, true, true);
    let words: Vec<&str> = shape.argv.iter().map(String::as_str).collect();
    let sink = ctx.root.join("changed-out.txt");
    let dry = ctx.root.join("changed-dry");
    copy_tree(&shape.base, &dry);
    let total = ptrace_sweep::trace(&ctx.prikk(&dry, &words), &sink, None, When::Entry)
        .unwrap()
        .mutating
        .len() as u64;
    let _ = std::fs::remove_dir_all(&dry);
    let state = ctx.root.join("changed-state");
    let (mut reached, mut finished_with_a_changed_file, mut problems) =
        (0_u32, 0_u32, Vec::<String>::new());
    for n in 1..=total {
        let _ = std::fs::remove_dir_all(&state);
        copy_tree(&shape.base, &state);
        ptrace_sweep::trace(&ctx.prikk(&state, &words), &sink, Some(n), When::Entry).unwrap();
        for lock in super::harness::lock_files(&state) {
            let _ = ctx.out(
                &state,
                &["unlock", "--lock", lock.to_str().unwrap(), "--force"],
            );
        }
        if !std::fs::metadata(state.join(".prikk/worktree.marker")).is_ok_and(|m| m.len() > 0) {
            continue;
        }
        let g1 = std::fs::read(state.join("g1.txt")).unwrap();
        std::fs::write(state.join("g1.txt"), "the user's own words\n").unwrap();
        let before = worktree_files(&state);
        let rerun_out = ctx.out(&state, &words);
        let said = super::harness::text(&rerun_out);
        let kept_it = said.contains("its files were not written");
        let user_bytes = std::fs::read(state.join("g1.txt")).unwrap() == b"the user's own words\n";
        // **At every cut that leaves the marker set** (0.70.0 fix round 2): the import exits 0, leaves the user's bytes, and **ends at `verify` 0**, so a changed file never
        // holds the publication back (the first version said *nothing to adopt* where a record was still to write, and `verify` stayed 1).
        // (A cut before the publication is the advance's own rule, unchanged: a changed file refuses the advance and the delivery lands as received, so `verify` is not asked there.)
        if !rerun_out.status.success()
            || !user_bytes
            || (kept_it && ctx.exit(&state, &["verify"]) != 0)
        {
            problems.push(format!(
                "ordinal {n}: with a file changed the same import did not end at verify 0 with the user's bytes (exit ok {}, bytes kept {user_bytes}): {said}\nverify said: {}",
                rerun_out.status.success(),
                super::harness::text(&ctx.out(&state, &["verify"]))
            ));
        }
        if kept_it {
            reached += 1;
            if said.contains("finished the interrupted publication") {
                finished_with_a_changed_file += 1;
            }
            if worktree_files(&state) != before
                || !said.contains("restore or move aside")
                || !std::fs::metadata(state.join(".prikk/worktree.marker"))
                    .is_ok_and(|m| m.len() > 0)
            {
                problems.push(format!(
                    "ordinal {n}: the changed file was not kept as said (worktree untouched {}, sentence {}, marker kept {}): {said}",
                    worktree_files(&state) == before,
                    said.contains("restore or move aside"),
                    std::fs::metadata(state.join(".prikk/worktree.marker")).is_ok_and(|m| m.len() > 0),
                ));
            }
        }
        // The way on, **as the sentence prints it**: the file put back, then `prikk branch switch heads/main` where the sentence names it, else the same import again.
        std::fs::write(state.join("g1.txt"), g1).unwrap();
        let way = if kept_it && said.contains("`prikk branch switch heads/main`") {
            ctx.out(&state, &["branch", "switch", "heads/main"])
        } else {
            ctx.out(&state, &words)
        };
        if !way.status.success()
            || !every_file(&state)
            || !no_marker(&state)
            || ctx.exit(&state, &["verify"]) != 0
        {
            problems.push(format!(
                "ordinal {n}: with the file put back and the way the sentence names run, not every file is there at verify 0: {}",
                super::harness::text(&way)
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&state);
    assert!(
        problems.is_empty(),
        "{} problem(s):\n{}",
        problems.len(),
        problems.join("\n")
    );
    assert!(
        reached > 0,
        "no cut reached a branch that held the tip with its files missing"
    );
    assert!(
        finished_with_a_changed_file > 0,
        "no cut left only the publication to finish, with a changed file"
    );

    // Second half: a complete import, a changed file, the same import again.
    let done = ctx.root.join("changed-done");
    copy_tree(&shape.base, &done);
    ctx.ok(&done, &words);
    assert!(every_file(&done) && no_marker(&done));
    std::fs::write(done.join("g1.txt"), "the user's own words\n").unwrap();
    std::fs::write(done.join("g4.txt"), "edited too\n").unwrap();
    let again = ctx.out(&done, &words);
    let said = super::harness::text(&again);
    assert!(again.status.success(), "{said}");
    assert!(said.contains("nothing to adopt"), "{said}");
    assert!(
        !said.contains("materialized into the worktree"),
        "nothing to adopt writes no files: {said}"
    );
    assert_eq!(
        std::fs::read(done.join("g1.txt")).unwrap(),
        b"the user's own words\n"
    );
    assert_eq!(std::fs::read(done.join("g4.txt")).unwrap(), b"edited too\n");
    assert!(no_marker(&done), "the import set no marker");
}

/// **The words of a rerun that only finishes a publication** (0.70.0 fix round, §1): at a cut where the pointer was published and its record was not, the same import
/// says *finished the interrupted publication, with the sender's records*, never *advanced by 0 states*; and it wrote the files.
pub fn finished_publication_is_said_so(ctx: &Ctx) {
    use prikk_test_support::ptrace_sweep::{self, When};
    let shape = rerun(ctx, true, true);
    let words: Vec<&str> = shape.argv.iter().map(String::as_str).collect();
    let sink = ctx.root.join("said-out.txt");
    let dry = ctx.root.join("said-dry");
    copy_tree(&shape.base, &dry);
    let total = ptrace_sweep::trace(&ctx.prikk(&dry, &words), &sink, None, When::Entry)
        .unwrap()
        .mutating
        .len() as u64;
    let _ = std::fs::remove_dir_all(&dry);
    let state = ctx.root.join("said-state");
    let (mut finished, mut problems) = (0_u32, Vec::<String>::new());
    for n in 1..=total {
        let _ = std::fs::remove_dir_all(&state);
        copy_tree(&shape.base, &state);
        ptrace_sweep::trace(&ctx.prikk(&state, &words), &sink, Some(n), When::Entry).unwrap();
        for lock in super::harness::lock_files(&state) {
            let _ = ctx.out(
                &state,
                &["unlock", "--lock", lock.to_str().unwrap(), "--force"],
            );
        }
        let out = ctx.out(&state, &words);
        let said = super::harness::text(&out);
        if said.contains("advanced by 0 state") {
            problems.push(format!("ordinal {n}: says *advanced by 0 states*: {said}"));
        }
        if said.contains("finished the interrupted publication, with the sender's records") {
            finished += 1;
            if !every_file(&state)
                || !no_marker(&state)
                || !said.contains("materialized into the worktree")
                || !said.contains("the files an earlier run did not write are written")
            {
                problems.push(format!(
                    "ordinal {n}: finished the publication but not the files: {said}"
                ));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&state);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(
        finished > 0,
        "no cut reached a branch whose publication was only to be finished"
    );
}

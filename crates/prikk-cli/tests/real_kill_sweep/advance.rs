// SPDX-License-Identifier: Apache-2.0
//! RFC 154 (0.70.0 Part 4): `bundle import --adopt` of a bundle that carries the sender's ref-log records onto a branch the receiver already holds,
//! **on a receiver with no maintainer key**, killed at every ordinal. Running the same import again must end complete: `verify` 0, the branch at
//! the delivered tip, the files written where the branch is the current one, and no key used (the receiver has none; its author key only
//! writes the commit that shows the repository works).
//!
//! Two shapes: the **current branch** (the publication, then the files, with the switch marker between) and a **branch that is not current**
//! (the publication alone).

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

use super::harness::{Ctx, Shape, args, copy_tree};
use super::shapes::{a_commit_succeeds, shape};
use super::unborn::{follow_named, left_by_an_adoption};
use std::path::{Path, PathBuf};

fn value_after(said: &str, label: &str) -> String {
    said.lines()
        .find_map(|line| line.strip_prefix(label))
        .unwrap_or_else(|| panic!("no `{label}` line in: {said}"))
        .trim()
        .to_string()
}

/// A repository with no maintainer key of its own (`init`, not `setup`) that has adopted the sender's.
pub(super) fn keyless_receiver(ctx: &Ctx, name: &str, sender_ctx: &Ctx, source: &Path) -> PathBuf {
    let dir = ctx.root.join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    ctx.ok(&dir, &["init", "."]);
    let key_id = value_after(
        &sender_ctx.ok(source, &["key", "status", "--role", "maintainer"]),
        "key id:",
    )
    .split_whitespace()
    .next()
    .unwrap()
    .to_string();
    let public = value_after(
        &sender_ctx.ok(source, &["key", "public", "--role", "maintainer"]),
        "public key:",
    );
    ctx.ok(
        &dir,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            &key_id,
            "--public-key",
            &public,
        ],
    );
    dir
}

pub(super) fn export_with_records(sender_ctx: &Ctx, source: &Path, ref_name: &str, out: &Path) {
    sender_ctx.ok(
        source,
        &[
            "bundle",
            "export",
            "--ref",
            ref_name,
            "--with-ref-log",
            "--output",
            out.to_str().unwrap(),
        ],
    );
}

/// The advance of `heads/main` (`current`) or of `heads/work` (not current) by one state, onto a receiver that holds the branch at two.
pub fn advance(ctx: &Ctx, current: bool) -> Shape {
    let sender_ctx = Ctx::new(if current {
        "p4-adv-cur-s"
    } else {
        "p4-adv-work-s"
    });
    let source = sender_ctx.repo("src");
    let ref_name = if current { "heads/main" } else { "heads/work" };
    sender_ctx.gens(&source, if current { 2 } else { 1 }, false, 1);
    if !current {
        sender_ctx.ok(
            &source,
            &["branch", "create", ref_name, "--from", "heads/main"],
        );
        sender_ctx.ok(&source, &["branch", "switch", ref_name]);
        sender_ctx.gens(&source, 1, false, 2);
    }
    let first = ctx.root.join("first.bundle");
    let second = ctx.root.join("second.bundle");
    export_with_records(&sender_ctx, &source, ref_name, &first);
    sender_ctx.gens(&source, 1, false, 3);
    export_with_records(&sender_ctx, &source, ref_name, &second);

    let base = keyless_receiver(ctx, "base-advance", &sender_ctx, &source);
    // The sender is not needed again: its exports and its public key are in the receiver. Its directory is removed so a run leaves none behind.
    let _ = std::fs::remove_dir_all(&sender_ctx.root);
    // An author key, so the sweep's own probe commits can be made; a maintainer key is the thing the receiver does not have.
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
    let argv = args(&[
        "bundle",
        "import",
        "--adopt",
        "--input",
        second.to_str().unwrap(),
    ]);
    let work = ctx.root.join("clean-advance");
    copy_tree(&base, &work);
    let words: Vec<&str> = argv.iter().map(String::as_str).collect();
    ctx.ok(&work, &words);
    let clean = left_by_an_adoption(ctx, &work);
    assert_eq!(
        ctx.exit(&work, &["verify"]),
        0,
        "the clean advance verifies"
    );

    let name: &'static str = if current {
        "bundle import --adopt (advance, current branch, keyless)"
    } else {
        "bundle import --adopt (advance, branch not current, keyless)"
    };
    let mut shape = shape(name, base, argv, move |ctx, d| {
        let left = left_by_an_adoption(ctx, d);
        if left != clean {
            eprintln!(
                "left differs from a clean advance's: {:?}",
                left.0
                    .iter()
                    .filter(|(path, bytes)| clean.0.get(*path) != Some(*bytes))
                    .map(|(path, _)| path)
                    .collect::<Vec<_>>()
            );
        }
        ctx.exit(d, &["verify"]) == 0
            && left == clean
            && (!current
                || (std::fs::read(d.join("g3.txt")).is_ok_and(|bytes| bytes == b"gen 3\n")
                    && a_commit_succeeds(ctx, d)))
    });
    if current {
        // **The way a person has after a cut** (the design review's §4, the 4-fix): the command the next `commit` names, read from its refusal.
        // After a cut inside the publication that is `prikk ref complete`, which signs; the sentence's clause for a repository without a key names
        // the cut import again, which finishes the publication from the bundle's record and signs nothing. The receiver has no key, so the sweep
        // takes the command from that clause (the sentence is read, not known), supplies the bundle the clause says to use, and where the cut
        // left only the switch marker, takes the command `commit` names (`prikk branch switch heads/main`).
        let bundle = second.to_str().unwrap().to_string();
        shape.before_the_rerun = Some(Box::new(move |ctx, d| {
            follow_named(ctx, d, |said| {
                const KEYLESS: &str = "a repository without one runs the cut `";
                let named = match said.find(KEYLESS) {
                    Some(at) => {
                        let rest = said.get(at + KEYLESS.len()..).unwrap_or("");
                        let command = rest.split('`').next().unwrap_or("");
                        if !command.starts_with("prikk bundle import --adopt") {
                            return Err(format!("the keyless clause named `{command}`: {said}"));
                        }
                        format!("{command} --input {bundle}")
                    }
                    None => said
                        .split('`')
                        .nth(1)
                        .filter(|command| command.starts_with("prikk "))
                        .map(str::to_string)
                        .ok_or_else(|| format!("commit named no command: {said}"))?,
                };
                // A refusal that names `ref complete` must also say the way without a key; one that does not need it names no `ref complete`.
                if said.contains("prikk ref complete") && !said.contains(KEYLESS) {
                    return Err(format!(
                        "commit names `ref complete` and no way for a repository without a key: {said}"
                    ));
                }
                Ok(named)
            })
        }));
        shape.commit_records_nothing = true;
        shape.routes = Some(Vec::new());
    }
    shape
}

/// **The archive route** (0.70.0 Part 5, the Part 4 fix review §3): `archive import <archive> --adopt` into a new repository with no maintainer key of its
/// own (`init`, the sender's key adopted). It republishes the archive's ref-log records unchanged and signs nothing, so the question is the bundle's:
/// can a cut leave the pointer ahead of the log, and does the same import again finish it?
///
/// The receiver for the archive route and the archive: `init`, the sender's key adopted, an author key for the sweep's own probe commits.
fn archive_base(ctx: &Ctx) -> (PathBuf, PathBuf) {
    let sender_ctx = Ctx::new("p5-archive-s");
    let source = sender_ctx.repo("src");
    sender_ctx.gens(&source, 3, false, 1);
    let archive = ctx.root.join("p5.archive");
    sender_ctx.ok(&source, &["archive", "export", archive.to_str().unwrap()]);
    let base = keyless_receiver(ctx, "base-archive-adopt", &sender_ctx, &source);
    let _ = std::fs::remove_dir_all(&sender_ctx.root);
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
    (base, archive)
}

/// What the scan found: the mutating ordinals traced, the ones that leave the pointer ahead of the log, and for each such ordinal what `verify` said, what
/// the same import again did, and whether the result is a clean adoption's (the tree, `verify` 0, the files, a commit that works).
pub struct ArchiveLeads {
    pub total: u64,
    pub leads: Vec<u64>,
    pub problems: Vec<String>,
}

/// **Is a lead reachable, and does the same import again finish it?** `archive import --adopt` killed at every mutating syscall on a receiver with no
/// maintainer key; after each kill (the dead holder's locks cleared) `verify` is read for a pointer that leads the ref log. At such an ordinal:
/// `verify`'s sentence must name `archive import --adopt` among the ways for a repository without a key, and **the same archive import again** (what the
/// import's own journal says: *run the same import again (it resumes)*) must exit 0 and end as a clean adoption does.
pub fn archive_adopt_leads(ctx: &Ctx) -> ArchiveLeads {
    use prikk_test_support::ptrace_sweep::{self, When};
    const WAY: &str = "(or `prikk archive import --adopt`) again";
    let (base, archive) = archive_base(ctx);
    let sink = ctx.root.join("archive-lead-out.txt");
    let argv = args(&["archive", "import", archive.to_str().unwrap(), "--adopt"]);
    let words: Vec<&str> = argv.iter().map(String::as_str).collect();
    let clean_dir = ctx.root.join("archive-lead-clean");
    copy_tree(&base, &clean_dir);
    ctx.ok(&clean_dir, &words);
    let clean = left_by_an_adoption(ctx, &clean_dir);
    let dry = ctx.root.join("archive-lead-dry");
    copy_tree(&base, &dry);
    let total = ptrace_sweep::trace(&ctx.prikk(&dry, &words), &sink, None, When::Entry)
        .unwrap()
        .mutating
        .len() as u64;
    let _ = std::fs::remove_dir_all(&dry);
    let state = ctx.root.join("archive-lead-state");
    let (mut leads, mut problems) = (Vec::new(), Vec::new());
    for n in 1..=total {
        let _ = std::fs::remove_dir_all(&state);
        copy_tree(&base, &state);
        ptrace_sweep::trace(&ctx.prikk(&state, &words), &sink, Some(n), When::Entry).unwrap();
        for lock in super::harness::lock_files(&state) {
            let _ = ctx.out(
                &state,
                &["unlock", "--lock", lock.to_str().unwrap(), "--force"],
            );
        }
        let said = super::harness::text(&ctx.out(&state, &["verify"]));
        if !said.contains("POINTER-LEADS-LOG") {
            continue;
        }
        leads.push(n);
        // 0.73.0 step 1: beside the journal of the stopped import `ref complete` refuses, as every writer does, so `verify` names the same import again and the cancel there;
        // the clause for a repository with no key stays for a lead no journal stands beside.
        let journal_present =
            std::fs::metadata(state.join(".prikk/import/journal")).is_ok_and(|meta| meta.len() > 0);
        let named = if journal_present {
            said.contains("run the same import again (it resumes")
                && said.contains("prikk doctor --cancel-import")
                && !said.contains("prikk ref complete")
        } else {
            said.contains(WAY)
        };
        if !named {
            problems.push(format!("ordinal {n}: verify names no archive way: {said}"));
        }
        let rerun = ctx.out(&state, &words);
        if !rerun.status.success() {
            problems.push(format!(
                "ordinal {n}: the same import again did not exit 0: {}",
                super::harness::text(&rerun)
            ));
            continue;
        }
        let left = left_by_an_adoption(ctx, &state);
        if ctx.exit(&state, &["verify"]) != 0
            || left != clean
            || std::fs::read(state.join("g3.txt")).is_err_and(|_| true)
            || !a_commit_succeeds(ctx, &state)
        {
            problems.push(format!(
                "ordinal {n}: the same import again did not end as a clean adoption does"
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&state);
    let _ = std::fs::remove_dir_all(&clean_dir);
    ArchiveLeads {
        total,
        leads,
        problems,
    }
}

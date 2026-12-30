// SPDX-License-Identifier: Apache-2.0
//! **0.72.0 Series 3: the verbs that write the log of work taken back, killed at every mutating syscall.** `sync unaccept` (one framed record), `sync accept` of an artifact that brings taken-back
//! claims back (the objects first, then one record), and `doctor --unaccept-all` (the damaged file saved, then the log replaced whole). Killed at each, then recovered as a user would (the
//! refusal's own named command, then the command again), **every ordinal ends sound: `verify` 0 and `doctor` clean, and the work is where the command puts it.** A stopped append leaves
//! an incomplete record at the end, which the writers refuse over naming `doctor --repair-tails`; the second writer of each row meets every state a kill leaves.

use super::harness::{Ctx, Shape, args, text};
use super::shapes::{a_second_writer_meets, shape};
use std::path::{Path, PathBuf};

/// A source of `n` sealed generations; a format-12 base that accepted the artifact of all of them (every claim pending). Returns `(source, base, artifact)`.
fn accepted(ctx: &Ctx, tag: &str, n: u32) -> (PathBuf, PathBuf, PathBuf) {
    let source = ctx.repo(&format!("src-{tag}"));
    ctx.gens(&source, n, true, 1);
    let base = ctx.repo(&format!("base-{tag}"));
    ctx.ok(&base, &["format", "upgrade", "--to", "12"]);
    let art = artifact(ctx, &source, &base, &format!("{tag}-1"));
    ctx.ok(&base, &["sync", "accept", art.to_str().unwrap()]);
    (source, base, art)
}

/// What `source` sends for what `base` has (`sync have` lists branch-reachable work only, so work taken back is sent again).
fn artifact(ctx: &Ctx, source: &Path, base: &Path, name: &str) -> PathBuf {
    let have = ctx.root.join(format!("have-{name}.bin"));
    let art = ctx.root.join(format!("art-{name}.bin"));
    ctx.ok(
        base,
        &[
            "sync",
            "have",
            "heads/main",
            "--output",
            have.to_str().unwrap(),
        ],
    );
    ctx.ok(
        source,
        &[
            "sync",
            "build",
            "heads/main",
            "--have",
            have.to_str().unwrap(),
            "--output",
            art.to_str().unwrap(),
            "--force",
        ],
    );
    art
}

fn pending(ctx: &Ctx, dir: &Path) -> Vec<String> {
    text(&ctx.out(dir, &["sync", "pending"]))
        .lines()
        .filter_map(|line| line.strip_prefix("  "))
        .map(str::to_string)
        .collect()
}

/// `sync unaccept` of everything accepted: one record. A kill before it leaves nothing taken back; inside it, an incomplete record that `doctor --repair-tails` removes (the writers name it);
/// after it, the command again finds everything taken back (*nothing to do*). **Whatever the ordinal, the work ends taken back, once, and the repository verifies.** The second writer is
/// `sync accept` of the same artifact, which meets every state and brings the claims back.
pub fn sync_unaccept(ctx: &Ctx) -> Shape {
    let (_source, base, art) = accepted(ctx, "unaccept", 3);
    let ids = pending(ctx, &base);
    assert_eq!(ids.len(), 3);
    let mut words = vec!["sync".to_string(), "unaccept".to_string()];
    words.extend(ids);
    let mut swept = shape("sync-unaccept", base, words, |ctx, d| {
        ctx.clean(d)
            && pending(ctx, d).is_empty()
            && text(&ctx.out(d, &["sync", "pending"])).contains("taken back here: 3 patch(es)")
    });
    let art_for_writer = art.clone();
    swept.before_the_rerun = Some(Box::new(move |ctx, d| {
        a_second_writer_meets(
            ctx,
            d,
            &["sync", "accept", art_for_writer.to_str().unwrap()],
        )
    }));
    swept
}

/// `sync accept` of an artifact that carries three claims taken back and one new generation: the new objects, then one *accepted* record. A kill between them leaves the work taken back
/// with its objects stored, and the command again writes the record **though no object is new**. **Whatever the ordinal, all four are pending in the end.** The second writer is
/// `sync accept` of the first artifact, which meets every state a kill leaves (and names `doctor --repair-tails` over an incomplete record).
pub fn sync_accept_again(ctx: &Ctx) -> Shape {
    let (source, base, first) = accepted(ctx, "accept-again", 3);
    let ids = pending(ctx, &base);
    let mut words = vec!["sync".to_string(), "unaccept".to_string()];
    words.extend(ids.iter().cloned());
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    ctx.ok(&base, &words);
    assert!(pending(ctx, &base).is_empty());
    ctx.gens(&source, 1, true, 4);
    let art = artifact(ctx, &source, &base, "accept-again-2");
    let mut swept = shape(
        "sync-accept-again",
        base,
        args(&["sync", "accept", art.to_str().unwrap()]),
        |ctx, d| ctx.clean(d) && pending(ctx, d).len() == 4,
    );
    let first_for_writer = first.clone();
    swept.before_the_rerun = Some(Box::new(move |ctx, d| {
        a_second_writer_meets(
            ctx,
            d,
            &["sync", "accept", first_for_writer.to_str().unwrap()],
        )
    }));
    swept
}

/// `doctor --unaccept-all` over a log damaged inside: the damaged file saved, then the log replaced whole in one rename. A kill before the rename leaves the damaged log (the command again
/// does it); after, a sound log (the command again refuses, *the log reads sound*, which the sweep takes as done). **Whatever the ordinal, the repository verifies and nothing accepted is
/// pending.**
pub fn doctor_unaccept_all(ctx: &Ctx) -> Shape {
    let (_source, base, _art) = accepted(ctx, "unaccept-all", 3);
    // two records, so that a changed byte in the first is damage *inside* the file
    let ids = pending(ctx, &base);
    let leaf = ids
        .iter()
        .find(|id| {
            let copy = ctx.root.join("probe-leaf");
            let _ = std::fs::remove_dir_all(&copy);
            super::harness::copy_tree(&base, &copy);
            let ok = ctx.exit(&copy, &["sync", "unaccept", id]) == 0;
            let _ = std::fs::remove_dir_all(&copy);
            ok
        })
        .expect("one patch of the chain is the last")
        .clone();
    ctx.ok(&base, &["sync", "unaccept", &leaf]);
    let rest: Vec<String> = pending(ctx, &base);
    let mut words = vec!["sync", "unaccept"];
    words.extend(rest.iter().map(String::as_str));
    ctx.ok(&base, &words);
    let log = base.join(".prikk/unaccepted.container");
    let mut bytes = std::fs::read(&log).unwrap();
    let middle = bytes.len() / 4;
    bytes[middle] ^= 0xFF;
    std::fs::write(&log, &bytes).unwrap();
    assert_ne!(
        ctx.exit(&base, &["verify"]),
        0,
        "the damaged log fails verify"
    );
    let mut swept = shape(
        "doctor-unaccept-all",
        base,
        args(&["doctor", "--unaccept-all"]),
        |ctx, d| ctx.clean(d) && pending(ctx, d).is_empty(),
    );
    swept.verify_may_fail = false;
    swept
}

/// **0.73.0 part 8: `format upgrade --to 12` over a log that is already there, killed at every mutating syscall.** The upgrade keeps whatever the log holds (no sentence says *move it aside*: that
/// brings the work taken back here back): a kill leaves marker 10 or 12 and the log's bytes as they were, and the command run again leaves 12 with the same bytes. Two bases: an incomplete end (a
/// torn log: `verify` 0 at 12, a warning) and a damaged record inside it (`verify` 1 at 12, and the way out the upgrade names is `doctor --unaccept-all`).
fn upgrade_over_a_log(ctx: &Ctx, tag: &'static str, damaged: bool) -> Shape {
    let base = if damaged {
        // Three accepted patches taken back in two records, a byte in the middle changed: damage inside the file. Then the marker is put back to 10.
        let (_source, base, _art) = accepted(ctx, tag, 3);
        let ids = pending(ctx, &base);
        let first = ids[0].clone();
        let leaf = ids
            .iter()
            .find(|id| {
                let copy = ctx.root.join(format!("probe-leaf-{tag}"));
                let _ = std::fs::remove_dir_all(&copy);
                super::harness::copy_tree(&base, &copy);
                let ok = ctx.exit(&copy, &["sync", "unaccept", id]) == 0;
                let _ = std::fs::remove_dir_all(&copy);
                ok
            })
            .expect("one patch of the chain is the last")
            .clone();
        let _ = first;
        ctx.ok(&base, &["sync", "unaccept", &leaf]);
        let rest: Vec<String> = pending(ctx, &base);
        let mut words = vec!["sync", "unaccept"];
        words.extend(rest.iter().map(String::as_str));
        ctx.ok(&base, &words);
        let log = base.join(".prikk/unaccepted.container");
        let mut bytes = std::fs::read(&log).unwrap();
        let middle = bytes.len() / 4;
        bytes[middle] ^= 0xFF;
        std::fs::write(&log, &bytes).unwrap();
        base
    } else {
        // One record (all three taken back at once), then its last ten bytes cut: an incomplete end, which is a warning of `verify` at 12.
        let (_source, base, _art) = accepted(ctx, tag, 3);
        let ids = pending(ctx, &base);
        let mut words = vec!["sync", "unaccept"];
        words.extend(ids.iter().map(String::as_str));
        ctx.ok(&base, &words);
        let log = base.join(".prikk/unaccepted.container");
        let mut bytes = std::fs::read(&log).unwrap();
        bytes.truncate(bytes.len() - 10);
        std::fs::write(&log, &bytes).unwrap();
        base
    };
    std::fs::write(base.join(".prikk/FORMAT"), b"10\n").unwrap();
    let planted = std::fs::read(base.join(".prikk/unaccepted.container")).unwrap();
    let for_check = planted.clone();
    let mut swept = shape(
        if damaged {
            "format upgrade --to 12 over a damaged log"
        } else {
            "format upgrade --to 12 over a torn log"
        },
        base,
        args(&["format", "upgrade", "--to", "12"]),
        move |ctx, d| {
            std::fs::read(d.join(".prikk/FORMAT")).unwrap() == b"12\n"
                && std::fs::read(d.join(".prikk/unaccepted.container")).unwrap() == for_check
                && (damaged || ctx.exit(d, &["verify"]) == 0)
        },
    );
    swept.verify_may_fail = damaged;
    swept.never_after_a_kill = Some(Box::new(move |_ctx, work| {
        let marker = std::fs::read(work.join(".prikk/FORMAT")).unwrap();
        if marker != b"10\n" && marker != b"12\n" {
            return Err(format!("the marker is neither 10 nor 12: {marker:?}"));
        }
        if std::fs::read(work.join(".prikk/unaccepted.container")).unwrap() != planted {
            return Err("the upgrade changed the log's bytes".to_string());
        }
        Ok(())
    }));
    swept
}

/// See [`upgrade_over_a_log`]: an incomplete end.
pub fn format_upgrade_over_a_torn_log(ctx: &Ctx) -> Shape {
    upgrade_over_a_log(ctx, "upgrade-torn-log", false)
}

/// See [`upgrade_over_a_log`]: a damaged record inside.
pub fn format_upgrade_over_a_damaged_log(ctx: &Ctx) -> Shape {
    upgrade_over_a_log(ctx, "upgrade-damaged-log", true)
}

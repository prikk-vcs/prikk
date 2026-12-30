// SPDX-License-Identifier: Apache-2.0
// adapted from the external review kit for prikk (reviews 053 and 055): `lib053.sh`'s `mk()` and K1's `shapes.sh`, in Rust.
//! One function per shape: it builds the repository state a writer exists for, and says what "sound" means for it (the case table's *crash* row).
//! Every state is built through the CLI (`setup`, `commit`, `seal`, and the damage a repair verb repairs, written as bytes), so a shape is what a user
//! could have on disk.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

use super::harness::{Ctx, Shape, args, copy_tree, snapshot, text};
use std::path::{Path, PathBuf};

pub(super) fn shape(
    name: &'static str,
    base: PathBuf,
    argv: Vec<String>,
    check: impl Fn(&Ctx, &Path) -> bool + 'static,
) -> Shape {
    Shape {
        name,
        base,
        argv,
        check: Box::new(check),
        verify_may_fail: false,
        follow_named: true,
        program: None,
        config_base: None,
        never_after_a_kill: None,
        before_the_rerun: None,
        commit_records_nothing: false,
        routes: None,
    }
}

const FIXTURE_SEED: u8 = 0xA5;

fn append(path: &Path, n: usize) {
    use std::io::Write;
    std::fs::OpenOptions::new()
        .append(true)
        .open(path)
        .unwrap()
        .write_all(&vec![FIXTURE_SEED; n])
        .unwrap();
}

fn first_with_prefix(dir: &Path, prefix: &str) -> PathBuf {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|f| f.to_string_lossy().starts_with(prefix))
        })
        .collect();
    found.sort();
    found.remove(0)
}

fn pointer_index(dir: &Path) -> PathBuf {
    first_with_prefix(&dir.join(".prikk/refs/containers"), "pointer-index-a")
}

fn three_files(ctx: &Ctx, dir: &Path) {
    for i in 1..=3 {
        std::fs::write(dir.join(format!("f{i}.txt")), format!("f {i}\n")).unwrap();
    }
    let _ = ctx;
}

pub fn commit(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-commit");
    three_files(ctx, &base);
    shape(
        "commit",
        base,
        args(&["commit", "--from-worktree", "-m", "k"]),
        |ctx, d| {
            ctx.exit(d, &["worktree-status"]) == 0
                && text(&ctx.out(d, &["status"])).lines().any(|l| {
                    l.starts_with("queued patches: ") && !l.starts_with("queued patches: 0")
                })
        },
    )
}

pub fn seal(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-seal");
    three_files(ctx, &base);
    ctx.ok(&base, &["commit", "--from-worktree", "-m", "k"]);
    shape(
        "seal",
        base,
        args(&["seal", "--allow-no-audit"]),
        |ctx, d| ctx.tree_files(d) == 3,
    )
}

/// The size of the blob container: an ordinary seal of these shapes (one edited text file) writes no blob, so it grows only when a seal writes
/// a checkpoint's snapshot manifest.
fn blob_container_bytes(dir: &Path) -> u64 {
    std::fs::metadata(dir.join(".prikk/containers/blob/a.container")).map_or(0, |meta| meta.len())
}

/// Pin that `command`, run in a copy of `base`, writes a checkpoint's snapshot. The sweeps named for a checkpoint are worth nothing if the
/// Block they kill is not one (0.59.0 P5a1b: `seal_checkpoint` sealed the 64th Block for two releases; checkpoints are the 1st and the 65th,
/// 129th, ...), so each builds the shape and then proves it before the first kill.
fn pin_that_a_checkpoint_is_written(ctx: &Ctx, base: &Path, name: &str, command: &[&str]) {
    let probe = ctx.root.join(format!("probe-{name}"));
    let _ = std::fs::remove_dir_all(&probe);
    copy_tree(base, &probe);
    let before = blob_container_bytes(&probe);
    ctx.ok(&probe, command);
    let after = blob_container_bytes(&probe);
    assert!(
        after > before,
        "{name}: the shape's command wrote no snapshot ({before} -> {after} bytes of blobs): it does not seal a checkpoint"
    );
    let _ = std::fs::remove_dir_all(&probe);
}

/// `seal` of the **64th** Block, which is **not** a checkpoint: the shape the reviewer's kit calls its "checkpoint seal" (`probe25.sh`: 63 sealed
/// generations, then one more), kept only so the reference test can count what the kit counted (94 ordinals). The sweep that kills a checkpoint
/// is [`seal_checkpoint`].
pub fn seal_the_64th_block_as_the_kit_has_it(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-64th");
    ctx.gens(&base, 63, true, 1);
    std::fs::write(base.join("s.txt"), "step 64\n").unwrap();
    ctx.ok(&base, &["commit", "--from-worktree", "-m", "s64"]);
    shape(
        "seal-64th-block",
        base,
        args(&["seal", "--allow-no-audit"]),
        |ctx, d| ctx.tree_files(d) == 1,
    )
}

/// `seal` of the **65th** Block, the second checkpoint (a ref's first Block and every 64th after it are checkpoints: 1, 65, 129, ...).
pub fn seal_checkpoint(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-cp");
    ctx.gens(&base, 64, true, 1);
    std::fs::write(base.join("s.txt"), "step 65\n").unwrap();
    ctx.ok(&base, &["commit", "--from-worktree", "-m", "s65"]);
    pin_that_a_checkpoint_is_written(ctx, &base, "seal-checkpoint", &["seal", "--allow-no-audit"]);
    shape(
        "seal-checkpoint",
        base,
        args(&["seal", "--allow-no-audit"]),
        |ctx, d| ctx.tree_files(d) == 1,
    )
}

pub fn sync_seal(ctx: &Ctx) -> Shape {
    let source = ctx.repo("src-sync");
    ctx.gens(&source, 3, true, 1);
    let base = ctx.repo("base-sync");
    let have = ctx.root.join("have.bin");
    let art = ctx.root.join("art.bin");
    let claims = ctx.root.join("claims.txt");
    ctx.ok(
        &base,
        &[
            "sync",
            "have",
            "heads/main",
            "--output",
            have.to_str().unwrap(),
        ],
    );
    ctx.ok(
        &source,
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
    ctx.ok(
        &base,
        &[
            "sync",
            "accept",
            art.to_str().unwrap(),
            "--claims-out",
            claims.to_str().unwrap(),
        ],
    );
    let mut shape = shape(
        "sync-seal-batch",
        base,
        args(&[
            "sync",
            "seal",
            "heads/main",
            "--claims",
            claims.to_str().unwrap(),
        ]),
        |ctx, d| ctx.tree_files(d) == 1,
    );
    shape.commit_records_nothing = true;
    shape.routes = Some(Vec::new());
    shape
}

/// `sync seal` of a batch of three claims onto a base of **62 sealed blocks**, so the batch crosses a checkpoint (a Block carries a snapshot of its
/// own state when none lies within 63 ancestors: the 65th Block of the chain). 0.59.0 P5a1: the checkpoint is where the batch's running fold hands its
/// state to `write_checkpoint_snapshot`, which `sync_seal`'s three claims onto an empty base never reach. A short batch, not a long one: the ordinals
/// are K's, plus the snapshot's own.
pub fn sync_seal_checkpoint(ctx: &Ctx) -> Shape {
    let source = ctx.repo("src-sync-cp");
    ctx.gens(&source, 62, true, 1);
    // The maintainer's repository: a copy of the source at generation 62 (the keys are the one temporary key directory's).
    let base = ctx.root.join("base-sync-cp");
    let _ = std::fs::remove_dir_all(&base);
    copy_tree(&source, &base);
    ctx.gens(&source, 3, true, 63);
    let have = ctx.root.join("have-cp.bin");
    let art = ctx.root.join("art-cp.bin");
    let claims = ctx.root.join("claims-cp.txt");
    ctx.ok(
        &base,
        &[
            "sync",
            "have",
            "heads/main",
            "--output",
            have.to_str().unwrap(),
        ],
    );
    ctx.ok(
        &source,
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
    ctx.ok(
        &base,
        &[
            "sync",
            "accept",
            art.to_str().unwrap(),
            "--claims-out",
            claims.to_str().unwrap(),
        ],
    );
    pin_that_a_checkpoint_is_written(
        ctx,
        &base,
        "sync-seal-checkpoint",
        &[
            "sync",
            "seal",
            "heads/main",
            "--claims",
            claims.to_str().unwrap(),
        ],
    );
    let mut shape = shape(
        "sync-seal-checkpoint",
        base,
        args(&[
            "sync",
            "seal",
            "heads/main",
            "--claims",
            claims.to_str().unwrap(),
        ]),
        |ctx, d| ctx.tree_files(d) == 1,
    );
    shape.commit_records_nothing = true;
    shape.routes = Some(Vec::new());
    shape
}

pub fn uncommit(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-uncommit");
    std::fs::write(base.join("one.txt"), "one\n").unwrap();
    ctx.ok(&base, &["commit", "--from-worktree", "-m", "one"]);
    std::fs::write(base.join("two.txt"), "two\n").unwrap();
    let out = ctx.ok(&base, &["commit", "--from-worktree", "-m", "two"]);
    let id = first_hex64(&out);
    shape("uncommit", base, args(&["uncommit", &id]), |ctx, d| {
        // The commit is taken back and the files stay, so the next commit from the worktree must go through and queue them.
        ctx.tree_files(d) == 0
            && ctx.exit(d, &["commit", "--from-worktree", "-m", "again"]) == 0
            && text(&ctx.out(d, &["status"]))
                .lines()
                .any(|l| l.starts_with("queued patches: ") && !l.starts_with("queued patches: 0"))
    })
}

fn first_hex64(text: &str) -> String {
    text.split(|c: char| !c.is_ascii_hexdigit())
        .find(|w| w.len() == 64)
        .unwrap_or_else(|| panic!("no 64-hex id in {text}"))
        .to_string()
}

pub fn repair_wal_tail(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-wal");
    std::fs::write(base.join("a.txt"), "a\n").unwrap();
    ctx.ok(&base, &["commit", "--from-worktree", "-m", "a"]);
    append(&base.join(".prikk/active/default/queue.wal"), 100);
    shape(
        "repair-wal-tail",
        base,
        args(&["doctor", "--repair-wal-tail"]),
        |ctx, d| ctx.tree_files(d) == 0 && ctx.exit(d, &["doctor"]) == 0,
    )
}

fn two_gens_with_pointer_tail(ctx: &Ctx, name: &str) -> PathBuf {
    let base = ctx.repo(name);
    ctx.gens(&base, 2, false, 1);
    append(&pointer_index(&base), 50);
    base
}

pub fn repair_tails(ctx: &Ctx) -> Shape {
    let base = two_gens_with_pointer_tail(ctx, "base-tails");
    shape(
        "repair-tails",
        base,
        args(&["doctor", "--repair-tails"]),
        |ctx, d| ctx.tree_files(d) == 2 && ctx.exit(d, &["doctor"]) == 0,
    )
}

pub fn repair_pointer_index_tail(ctx: &Ctx) -> Shape {
    let base = two_gens_with_pointer_tail(ctx, "base-ptail");
    shape(
        "repair-pointer-index-tail",
        base,
        args(&["doctor", "--repair-pointer-index-tail"]),
        |ctx, d| ctx.tree_files(d) == 2 && ctx.clean(d),
    )
}

pub fn repair_index(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-index");
    ctx.gens(&base, 2, false, 1);
    append(
        &first_with_prefix(&base.join(".prikk/containers"), "index"),
        50,
    );
    shape(
        "repair-index",
        base,
        args(&["doctor", "--repair-index"]),
        |ctx, d| ctx.tree_files(d) == 2 && ctx.clean(d),
    )
}

pub fn tag_create(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-tag");
    ctx.gens(&base, 1, true, 1);
    shape(
        "tag-create",
        base,
        args(&["tag", "create", "tags/k1", "--target", "heads/main"]),
        |ctx, d| text(&ctx.out(d, &["tag", "list"])).contains("tags/k1"),
    )
}

pub fn branch_create(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-branch");
    ctx.gens(&base, 1, true, 1);
    shape(
        "branch-create",
        base,
        args(&["branch", "create", "heads/k1", "--from", "heads/main"]),
        |ctx, d| text(&ctx.out(d, &["branch", "list"])).contains("heads/k1"),
    )
}

/// `branch reopen` (0.65.0 Series 3, rule 5): a closed branch, killed at every mutating syscall; the rerun or `ref complete` ends with it open and `verify` clean.
pub fn branch_reopen(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-reopen");
    ctx.gens(&base, 1, true, 1);
    ctx.ok(
        &base,
        &["branch", "create", "heads/k1", "--from", "heads/main"],
    );
    ctx.ok(&base, &["branch", "close", "heads/k1"]);
    shape(
        "branch-reopen",
        base,
        args(&["branch", "reopen", "heads/k1"]),
        |ctx, d| {
            text(&ctx.out(d, &["branch", "list"])).contains("heads/k1")
                && ctx.exit(d, &["verify"]) == 0
        },
    )
}

fn candidate_repo(ctx: &Ctx, name: &str) -> PathBuf {
    let base = ctx.repo(name);
    ctx.gens(&base, 1, true, 1);
    let tmp = base.join(".prikk/refs/tmp");
    std::fs::create_dir_all(tmp.join("e")).unwrap();
    let mut a = b"PREFPTR1".to_vec();
    a.extend_from_slice(&10u64.to_be_bytes());
    a.extend_from_slice(b"heads/main");
    a.extend_from_slice(&[0; 32]);
    std::fs::write(tmp.join("a.tmp"), a).unwrap();
    std::fs::write(tmp.join("b.tmp"), b"junk\n").unwrap();
    base
}

pub fn remove_ref_candidates(ctx: &Ctx) -> Shape {
    let base = candidate_repo(ctx, "base-rc");
    shape(
        "remove-ref-candidates",
        base,
        args(&["doctor", "--remove-ref-candidates"]),
        |ctx, d| {
            std::fs::read_dir(d.join(".prikk/refs/tmp")).map_or(true, |mut r| r.next().is_none())
                && ctx.exit(d, &["verify"]) == 0
        },
    )
}

/// A repair run (`repair`), then the sweep of `--recovery-restore <its run>`; the check compares every file's bytes with what they were before the repair.
fn restore_of(ctx: &Ctx, name: &'static str, base: PathBuf, repair: &[&str]) -> Shape {
    let before = snapshot(&base);
    let out = ctx.out(&base, repair);
    let list = text(&ctx.out(&base, &["doctor", "--recovery-list"]));
    let id = list
        .lines()
        .find_map(|l| {
            l.strip_prefix("run ")
                .map(|r| r.chars().take(16).collect::<String>())
        })
        .unwrap_or_else(|| {
            panic!(
                "{name}: the repair {repair:?} made no recovery run: {}{list}",
                text(&out)
            )
        });
    let mut s = shape(
        name,
        base,
        args(&["doctor", "--recovery-restore", &id]),
        move |_, d| snapshot(d) == before,
    );
    s.verify_may_fail = true;
    s
}

pub fn restore_cut(ctx: &Ctx) -> Shape {
    let base = two_gens_with_pointer_tail(ctx, "base-rs");
    restore_of(
        ctx,
        "recovery-restore (a Cut run)",
        base,
        &["doctor", "--repair-tails"],
    )
}

pub fn restore_remove(ctx: &Ctx) -> Shape {
    let base = candidate_repo(ctx, "base-rr");
    // The empty directory is removed with nothing saved, so it is not in what a restore brings back: compare files only.
    let before = snapshot_tmp_files(&base);
    let list_out = ctx.out(&base, &["doctor", "--remove-ref-candidates"]);
    assert!(list_out.status.success(), "{}", text(&list_out));
    let list = text(&ctx.out(&base, &["doctor", "--recovery-list"]));
    let id: String = list
        .lines()
        .find_map(|l| l.strip_prefix("run ").map(|r| r.chars().take(16).collect()))
        .expect("a run");
    let mut s = shape(
        "recovery-restore (a Remove run)",
        base,
        args(&["doctor", "--recovery-restore", &id]),
        move |_, d| snapshot_tmp_files(d) == before,
    );
    s.verify_may_fail = true;
    s
}

fn snapshot_tmp_files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    if let Ok(read) = std::fs::read_dir(dir.join(".prikk/refs/tmp")) {
        for e in read.flatten() {
            if e.file_type().unwrap().is_file() {
                out.push((
                    e.file_name().to_string_lossy().into_owned(),
                    std::fs::read(e.path()).unwrap(),
                ));
            }
        }
    }
    out.sort();
    out
}

pub fn recovery_clear(ctx: &Ctx) -> Shape {
    let base = two_gens_with_pointer_tail(ctx, "base-clear");
    ctx.ok(&base, &["doctor", "--repair-tails"]);
    shape(
        "recovery-clear",
        base,
        args(&["doctor", "--recovery-clear"]),
        |_, d| std::fs::metadata(d.join(".prikk/recovery/log")).map_or(true, |m| m.len() == 0),
    )
}

pub fn rebuild_pointer_index(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-rebuild");
    ctx.gens(&base, 1, true, 1);
    let g1 = ctx.root.join("rebuild.g1");
    let _ = std::fs::remove_dir_all(&g1);
    copy_tree(&base.join(".prikk"), &g1);
    ctx.gens(&base, 1, true, 2);
    std::fs::copy(
        g1.join("refs/containers/pointer-index-a.container"),
        base.join(".prikk/refs/containers/pointer-index-a.container"),
    )
    .unwrap();
    shape(
        "rebuild-pointer-index",
        base,
        args(&["doctor", "--rebuild-pointer-index"]),
        |ctx, d| ctx.tree_files(d) == 1 && ctx.exit(d, &["verify"]) == 0,
    )
}

pub fn rebuild_caches(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-caches");
    ctx.gens(&base, 2, true, 1);
    shape(
        "rebuild-caches",
        base,
        args(&["doctor", "--rebuild-caches"]),
        |ctx, d| ctx.tree_files(d) == 1 && ctx.clean(d),
    )
}

pub fn ref_complete(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-complete");
    ctx.gens(&base, 1, true, 1);
    let g1 = ctx.root.join("complete.g1");
    let _ = std::fs::remove_dir_all(&g1);
    copy_tree(&base.join(".prikk"), &g1);
    ctx.gens(&base, 1, true, 2);
    std::fs::copy(
        g1.join("refs/containers/log-a.container"),
        base.join(".prikk/refs/containers/log-a.container"),
    )
    .unwrap();
    shape(
        "ref-complete",
        base,
        args(&["ref", "complete", "heads/main"]),
        |ctx, d| ctx.tree_files(d) == 1 && ctx.exit(d, &["verify"]) == 0,
    )
}

/// `ref complete` over **its own torn leftover** (0.73.0 step 1, part 7): the pointer leads the log by the second generation, and the log ends in `tear` bytes of the record
/// that finishes it (`None`: one byte less than the record). The command saves those bytes in the recovery log, cuts them and writes the whole record: new writes, which the
/// sweep of the plain lead does not pass through. Killed at every mutating syscall, the same command again, or the command a refusal names, ends with `verify` 0.
pub fn ref_complete_over_a_torn_end(ctx: &Ctx, name: &'static str, tear: Option<usize>) -> Shape {
    let base = ctx.repo(&format!("base-{name}"));
    ctx.gens(&base, 1, true, 1);
    let log = base.join(".prikk/refs/containers/log-a.container");
    let first = std::fs::read(&log).unwrap();
    ctx.gens(&base, 1, true, 2);
    let both = std::fs::read(&log).unwrap();
    let record = &both[first.len()..];
    let kept = tear.unwrap_or(record.len() - 1);
    let mut bytes = first;
    bytes.extend_from_slice(&record[..kept]);
    std::fs::write(&log, bytes).unwrap();
    shape(
        name,
        base,
        args(&["ref", "complete", "heads/main"]),
        |ctx, d| ctx.tree_files(d) == 1 && ctx.exit(d, &["verify"]) == 0,
    )
}

fn damaged_commit_repo(ctx: &Ctx, name: &str) -> PathBuf {
    let base = ctx.repo(name);
    std::fs::write(base.join("a.txt"), "a\n").unwrap();
    ctx.ok(&base, &["commit", "--from-worktree", "-m", "a"]);
    let wal = base.join(".prikk/active/default/queue.wal");
    let mut bytes = std::fs::read(&wal).unwrap();
    let at = bytes.len() - 5;
    bytes[at] ^= 0xFF;
    std::fs::write(&wal, bytes).unwrap();
    base
}

pub fn discard_damaged_commits(ctx: &Ctx) -> Shape {
    let base = damaged_commit_repo(ctx, "base-discard");
    shape(
        "discard-damaged-commits",
        base,
        args(&["doctor", "--discard-damaged-commits"]),
        |ctx, d| ctx.exit(d, &["verify"]) == 0,
    )
}

fn orphaned_queue_repo(ctx: &Ctx, name: &str) -> PathBuf {
    let base = ctx.repo(name);
    std::fs::write(base.join("a.txt"), "a\n").unwrap();
    ctx.ok(&base, &["commit", "--from-worktree", "-m", "a"]);
    std::fs::remove_file(base.join(".prikk/active/default/ref-name")).unwrap();
    base
}

pub fn restore_queue_target(ctx: &Ctx) -> Shape {
    let base = orphaned_queue_repo(ctx, "base-rqt");
    shape(
        "restore-queue-target",
        base,
        args(&["doctor", "--restore-queue-target", "--ref", "heads/main"]),
        |ctx, d| ctx.exit(d, &["verify"]) == 0,
    )
}

pub fn compact_pointer_index(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-compact");
    ctx.gens(&base, 3, true, 1);
    shape(
        "compact --pointer-index",
        base,
        args(&["compact", "--pointer-index"]),
        |ctx, d| ctx.tree_files(d) == 1 && ctx.exit(d, &["verify"]) == 0,
    )
}

/// The W2 refusal: `branch switch` to a branch whose own queue holds a changed path. It writes no history, ref, queue or worktree byte, but it takes
/// the active lock and rewrites a derived cache, so it is swept (K1: 19 mutating syscalls).
pub fn switch_refused(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-w2");
    ctx.gens(&base, 1, false, 1);
    ctx.ok(
        &base,
        &["branch", "create", "heads/other", "--from", "heads/main"],
    );
    std::fs::write(base.join("g1.txt"), "changed\n").unwrap();
    ctx.ok(
        &base,
        &[
            "commit",
            "--ref",
            "heads/other",
            "--from-worktree",
            "-m",
            "x",
        ],
    );
    let mut s = shape(
        "branch-switch refused (W2)",
        base,
        args(&["branch", "switch", "heads/other"]),
        |ctx, d| {
            std::fs::read_to_string(d.join("g1.txt")).is_ok_and(|c| c == "changed\n")
                && text(&ctx.out(d, &["status"])).contains("active WAL records: 1")
                && ctx.exit(d, &["verify"]) == 0
        },
    );
    s.follow_named = false;
    s
}

pub fn cancel_import(ctx: &Ctx) -> Shape {
    use prikk_test_support::ptrace_sweep::{self, When};
    let source = ctx.repo("src-import");
    ctx.gens(&source, 3, false, 1);
    let archive = ctx.root.join("a.prepo");
    let _ = std::fs::remove_file(&archive);
    ctx.ok(&source, &["archive", "export", archive.to_str().unwrap()]);
    let base = ctx.repo("base-cancel");
    let sink = ctx.root.join("import-out.txt");
    let import = |dir: &Path| ctx.prikk(dir, &["archive", "import", archive.to_str().unwrap()]);
    // The import killed at about 60% of its mutating syscalls leaves a journal.
    let dry_dir = ctx.root.join("dry-import");
    let _ = std::fs::remove_dir_all(&dry_dir);
    copy_tree(&base, &dry_dir);
    let total = ptrace_sweep::trace(&import(&dry_dir), &sink, None, When::Entry)
        .unwrap()
        .mutating
        .len() as u64;
    let _ = std::fs::remove_dir_all(&dry_dir);
    ptrace_sweep::trace(&import(&base), &sink, Some(total * 6 / 10), When::Entry).unwrap();
    for lock in super::harness::lock_files(&base) {
        let _ = ctx.out(
            &base,
            &["unlock", "--lock", lock.to_str().unwrap(), "--force"],
        );
    }
    let doctor = text(&ctx.out(&base, &["doctor"]));
    let id = doctor
        .split("(id ")
        .nth(1)
        .map(|r| {
            r.chars()
                .take_while(char::is_ascii_hexdigit)
                .collect::<String>()
        })
        .unwrap_or_else(|| panic!("no interrupted import in: {doctor}"));
    shape(
        "cancel-import",
        base,
        args(&["doctor", "--cancel-import", &id]),
        |ctx, d| ctx.clean(d),
    )
}

// ---- the restores of every writer that saves a `Replace` (K2 ruling (D): the day a writer's saved bytes are shorter than, and not a prefix of, its
// new bytes, one of these goes red; that is the trigger for building (A)) ----------------------------------------------------------------------

fn restore_without_ref_name(
    ctx: &Ctx,
    name: &'static str,
    base: PathBuf,
    repair: &[&str],
) -> Shape {
    // `restore-queue-target` saves 0 bytes of `ref-name`: the restore leaves an empty file where the repair found none, and every reader treats the two
    // alike (measured), so the comparison skips that one path.
    let strip = |mut s: std::collections::BTreeMap<PathBuf, Vec<u8>>| {
        s.remove(Path::new("active/default/ref-name"));
        s
    };
    let before = strip(snapshot(&base));
    let out = ctx.out(&base, repair);
    let list = text(&ctx.out(&base, &["doctor", "--recovery-list"]));
    let id = list
        .lines()
        .find_map(|l| {
            l.strip_prefix("run ")
                .map(|r| r.chars().take(16).collect::<String>())
        })
        .unwrap_or_else(|| {
            panic!(
                "{name}: no recovery run after {repair:?}: {}{list}",
                text(&out)
            )
        });
    let mut s = shape(
        name,
        base,
        args(&["doctor", "--recovery-restore", &id]),
        move |_, d| strip(snapshot(d)) == before,
    );
    s.verify_may_fail = true;
    s
}

pub fn restore_of_uncommit(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-rs-uncommit");
    std::fs::write(base.join("one.txt"), "one\n").unwrap();
    ctx.ok(&base, &["commit", "--from-worktree", "-m", "one"]);
    std::fs::write(base.join("two.txt"), "two\n").unwrap();
    let id = first_hex64(&ctx.ok(&base, &["commit", "--from-worktree", "-m", "two"]));
    restore_of(
        ctx,
        "recovery-restore (an uncommit run: witness, baseline)",
        base,
        &["uncommit", &id],
    )
}

pub fn restore_of_discard(ctx: &Ctx) -> Shape {
    let base = damaged_commit_repo(ctx, "base-rs-discard");
    restore_of(
        ctx,
        "recovery-restore (a discard run: witness)",
        base,
        &["doctor", "--discard-damaged-commits"],
    )
}

pub fn restore_of_rebuild_shortened_slot(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-rs-rebuild");
    ctx.gens(&base, 3, false, 1);
    let path = pointer_index(&base);
    let mut bytes = std::fs::read(&path).unwrap();
    let n = bytes.len();
    for byte in &mut bytes[n / 3..n / 3 + 12] {
        *byte ^= 0xA5;
    }
    bytes.truncate(2 * n / 3);
    std::fs::write(&path, bytes).unwrap();
    restore_of(
        ctx,
        "recovery-restore (a rebuild run: a shortened slot)",
        base,
        &["doctor", "--rebuild-pointer-index"],
    )
}

pub fn restore_of_restore_queue_target(ctx: &Ctx) -> Shape {
    let base = orphaned_queue_repo(ctx, "base-rs-rqt");
    restore_without_ref_name(
        ctx,
        "recovery-restore (a restore-queue-target run: ref-name)",
        base,
        &["doctor", "--restore-queue-target", "--ref", "heads/main"],
    )
}

// ---- the other compactions ----------------------------------------------------------------------------------------------------------------

pub fn compact_received_index(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-compact-received");
    ctx.gens(&base, 2, true, 1);
    shape(
        "compact --received-index",
        base,
        args(&["compact", "--received-index"]),
        |ctx, d| ctx.clean(d),
    )
}

/// A valid public key the trust-chain sweeps adopt (the key of a seed nothing else here uses).
const SWEPT_KEY: &str = "8a88e3dd7409f195fd52db2d3cba5d72ca6709bf1d94121bf3748801b40f6f5c";

/// Whether `id` is among the adopted keys, from `trust maintainer list --format json` (the `keys` section only: the chain's history names removed ids too).
fn adopts(ctx: &Ctx, dir: &Path, id: &str) -> bool {
    let listed = text(&ctx.out(dir, &["trust", "maintainer", "list", "--format", "json"]));
    let keys = listed.split("\"trust_tip\"").next().unwrap_or_default();
    keys.contains(&format!("\"key_id\": \"{id}\""))
}

/// **A trust change in a format-9 repository is one append to the trust chain** (0.61.0 Series 2 part 5, RFC 172 §4). The base is a repository that already has a chain
/// (its first transition adopted a key), so the swept append is a later one: killed before it, nothing changed and the command is repeated; killed inside it, the
/// tail is torn and a writer refuses naming `doctor --repair-tails` (which the sweep then follows); killed after it, the repeat finds the key adopted and writes
/// nothing. Whatever the ordinal, the repository verifies afterwards and holds the key.
pub fn trust_maintainer_add(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-trust-add");
    ctx.gens(&base, 1, true, 1);
    ctx.ok(
        &base,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            "swept-first",
            "--public-key",
            &swept_other_key(),
        ],
    );
    assert!(
        base.join(".prikk/trust/transitions.container").exists(),
        "the base already has a chain"
    );
    shape(
        "trust maintainer add",
        base,
        args(&[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            "swept-second",
            "--public-key",
            SWEPT_KEY,
        ]),
        |ctx, d| {
            ctx.exit(d, &["verify"]) == 0
                && adopts(ctx, d, "swept-second")
                && adopts(ctx, d, "swept-first")
        },
    )
}

/// `trust maintainer remove`: the same append, of a `Remove` record.
pub fn trust_maintainer_remove(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-trust-remove");
    ctx.gens(&base, 1, true, 1);
    ctx.ok(
        &base,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            "swept-second",
            "--public-key",
            SWEPT_KEY,
        ],
    );
    assert!(adopts(ctx, &base, "swept-second"));
    shape(
        "trust maintainer remove",
        base,
        args(&["trust", "maintainer", "remove", "--key-id", "swept-second"]),
        |ctx, d| ctx.exit(d, &["verify"]) == 0 && !adopts(ctx, d, "swept-second"),
    )
}

/// `trust maintainer retire`: the same append, of a `Retire` record whose point is every local tip. Killed after the append, the repeat finds the record at the trust
/// tip and writes nothing. Whatever the ordinal, the repository verifies afterwards and the key is retired (no longer adopted).
pub fn trust_maintainer_retire(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-trust-retire");
    ctx.gens(&base, 1, true, 1);
    ctx.ok(
        &base,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            "swept-second",
            "--public-key",
            SWEPT_KEY,
        ],
    );
    assert!(adopts(ctx, &base, "swept-second"));
    shape(
        "trust maintainer retire",
        base,
        args(&[
            "trust",
            "maintainer",
            "retire",
            "--key-id",
            "swept-second",
            "--reason",
            "swept",
        ]),
        |ctx, d| ctx.exit(d, &["verify"]) == 0 && !adopts(ctx, d, "swept-second"),
    )
}

/// **A second writer meets the state a kill left (0.72.0 Series 3).** On a copy of `state` (the swept state is not touched), `writer` is run once the locks are cleared: it either succeeds, or
/// refuses naming a command, which is run, and then the writer succeeds. A writer that refuses naming nothing, or that refuses after the named step, is a state no command clears: a message is an X.
pub(super) fn a_second_writer_meets(
    ctx: &Ctx,
    state: &Path,
    writer: &[&str],
) -> Result<String, String> {
    let copy = ctx.root.join("second-writer");
    let _ = std::fs::remove_dir_all(&copy);
    copy_tree(state, &copy);
    let first = ctx.out(&copy, writer);
    let result = if first.status.success() {
        Ok(String::new())
    } else {
        let said = text(&first);
        match super::harness::backticked_command(&said, &[]) {
            None => Err(format!(
                "a second writer (`{}`) refused and named nothing to run: {said}",
                writer.join(" ")
            )),
            Some(command) => {
                let words: Vec<&str> = command.split_whitespace().skip(1).collect();
                let step = ctx.out(&copy, &words);
                let again = ctx.out(&copy, writer);
                if step.status.success() && again.status.success() {
                    Ok(String::new())
                } else {
                    Err(format!(
                        "a second writer (`{}`) refused ({said}); after `{command}` ({}) it still refused: {}",
                        writer.join(" "),
                        step.status,
                        text(&again)
                    ))
                }
            }
        }
    };
    let _ = std::fs::remove_dir_all(&copy);
    result
}

/// `trust author retire` (0.72.0 Series 3): one unsigned append of a `RetireAuthor` record to the chain, in a format-12 repository. Killed before it, nothing changed and the command is
/// repeated; killed inside it, the tail is torn and a writer refuses naming `doctor --repair-tails` (which the sweep follows); killed after it, the repeat finds the key retired and
/// writes nothing (*nothing to do*, exit 0). **Whatever the ordinal, the repository verifies afterwards and the key is retired, once.**
pub fn trust_author_retire(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-trust-author-retire");
    ctx.gens(&base, 1, true, 1);
    ctx.ok(&base, &["format", "upgrade", "--to", "12"]);
    let status = text(&ctx.out(&base, &["key", "status", "--role", "author"]));
    let key_id = status
        .lines()
        .find_map(|line| line.strip_prefix("key id: "))
        .and_then(|rest| rest.split_whitespace().next())
        .expect("the setup's author key")
        .to_string();
    // A `setup` adoption is not a chain record, so the base holds no chain until the retirement is the first record.
    let records = |ctx: &Ctx, d: &Path| {
        text(&ctx.out(d, &["trust", "maintainer", "list"]))
            .lines()
            .find_map(|line| line.strip_prefix("trust chain, "))
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|number| number.parse::<usize>().ok())
            .unwrap_or(0)
    };
    let before = records(ctx, &base);
    let retired_once = move |ctx: &Ctx, d: &Path| {
        let marker_is_12 =
            std::fs::read(d.join(".prikk/FORMAT")).is_ok_and(|bytes| bytes == b"12\n");
        let listed = text(&ctx.out(d, &["trust", "author", "list"]));
        marker_is_12
            && ctx.exit(d, &["verify"]) == 0
            && listed.contains("(retired)")
            && records(ctx, d) == before + 1
    };
    let mut swept = shape(
        "trust author retire",
        base,
        args(&[
            "trust", "author", "retire", "--key-id", &key_id, "--reason", "swept",
        ]),
        move |ctx, d| retired_once(ctx, d),
    );
    // A second writer (a trust change) against every state a kill leaves.
    swept.before_the_rerun = Some(Box::new(|ctx, d| {
        a_second_writer_meets(
            ctx,
            d,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "second-writer",
                "--public-key",
                SWEPT_KEY,
            ],
        )
    }));
    swept
}

/// `format upgrade --to 12` over a format-10 repository: the marker is written through a temporary and a rename, so a kill leaves 10 or 12 (never a part of it), and the command run
/// again leaves 12, verified.
pub fn format_upgrade_to_12(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-format-upgrade-12");
    ctx.gens(&base, 1, true, 1);
    assert_eq!(std::fs::read(base.join(".prikk/FORMAT")).unwrap(), b"10\n");
    let mut swept = shape(
        "format upgrade --to 12",
        base,
        args(&["format", "upgrade", "--to", "12"]),
        |ctx, d| {
            ctx.exit(d, &["verify"]) == 0
                && std::fs::read(d.join(".prikk/FORMAT")).unwrap() == b"12\n"
        },
    );
    // A second writer (a commit) against every state a kill leaves.
    swept.before_the_rerun = Some(Box::new(|ctx, d| {
        std::fs::write(d.join("second.txt"), "second\n").unwrap();
        let met = a_second_writer_meets(ctx, d, &["commit", "--from-worktree", "-m", "second"]);
        let _ = std::fs::remove_file(d.join("second.txt"));
        met
    }));
    swept.never_after_a_kill = Some(Box::new(|ctx, work| {
        let marker = std::fs::read(work.join(".prikk/FORMAT")).unwrap();
        if marker != b"10\n" && marker != b"12\n" {
            return Err(format!("the marker is neither 10 nor 12: {marker:?}"));
        }
        match ctx.exit(work, &["format", "show"]) {
            0 => Ok(()),
            code => Err(format!(
                "the repository does not open under {marker:?}: {code}"
            )),
        }
    }));
    swept
}

/// The number of transitions the chain holds, from `trust maintainer list`'s *trust chain, N transition(s)* line.
fn chain_length(ctx: &Ctx, dir: &Path) -> usize {
    text(&ctx.out(dir, &["trust", "maintainer", "list"]))
        .lines()
        .find_map(|line| line.strip_prefix("trust chain, "))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|number| number.parse().ok())
        .expect("the list names the chain's length")
}

/// **`trust maintainer retire --at` of a key that is retired already: one `MovePointEarlier` record (0.69.0 Series 1d, ruling 5 of the 1c review), in a format-11 repository.** The base
/// holds three sealed blocks signed by the default key, a second key adopted, the default key retired at the tip, and format 11 (`format upgrade --to 11`). The swept command moves
/// the default key's point to the second block, so its third block is behind the point. Killed before the append, nothing changed and the command is repeated; killed inside it, the
/// tail is torn and a writer refuses naming `doctor --repair-tails` (which the sweep then follows); killed after it, the repeat finds the record at the trust tip and writes nothing.
/// **Whatever the ordinal, `verify` agrees with the chain**: without the move it exits 0 (the key's work all lies within its point), with it it exits 1 and the finding names the
/// transition that moved the point.
pub fn trust_maintainer_move_earlier(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-trust-move");
    ctx.gens(&base, 3, false, 1);
    let listed = text(&ctx.out(&base, &["trust", "maintainer", "list"]));
    let default_key = listed
        .lines()
        .find_map(|line| line.trim_start().strip_prefix("1. "))
        .and_then(|rest| rest.split_whitespace().next())
        .expect("the setup's key is adopted first")
        .to_string();
    ctx.ok(
        &base,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            "swept-second",
            "--public-key",
            SWEPT_KEY,
        ],
    );
    ctx.ok(
        &base,
        &["trust", "maintainer", "retire", "--key-id", &default_key],
    );
    ctx.ok(&base, &["format", "upgrade", "--to", "11"]);
    let log = text(&ctx.out(&base, &["log", "--ref", "heads/main", "--format", "json"]));
    let blocks: Vec<&str> = log
        .split("\"block_id\": \"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect();
    assert_eq!(blocks.len(), 3, "{log}");
    let point = format!("heads/main={}", blocks[1]);
    let before = chain_length(ctx, &base);
    assert_eq!(
        ctx.exit(&base, &["verify"]),
        0,
        "retired at the tip: all of its work counts"
    );
    // The move leaves a finding by design (the key's third block is behind the new point), so `verify` is not required to be 0 by the harness; the shape's own check
    // requires it to agree with the chain: 0 without the record, 1 naming the move with it.
    let mut swept = shape(
        "trust maintainer retire --at (a move of a retired key's point)",
        base,
        args(&[
            "trust",
            "maintainer",
            "retire",
            "--key-id",
            &default_key,
            "--at",
            &point,
        ]),
        move |ctx, d| {
            let marker_is_11 =
                std::fs::read(d.join(".prikk/FORMAT")).is_ok_and(|bytes| bytes == b"11\n");
            let verify = ctx.out(d, &["verify"]);
            let said = text(&verify);
            let moved = match chain_length(ctx, d) {
                length if length == before => false,
                length if length == before + 1 => true,
                _ => return false,
            };
            marker_is_11
                && if moved {
                    verify.status.code() == Some(1) && said.contains("moved earlier by transition")
                } else {
                    verify.status.code() == Some(0)
                }
        },
    );
    swept.verify_may_fail = true;
    swept
}

/// `trust maintainer rotate`: one `Rotate` record, from one adopted key to another.
pub fn trust_maintainer_rotate(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-trust-rotate");
    ctx.gens(&base, 1, true, 1);
    ctx.ok(
        &base,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            "swept-second",
            "--public-key",
            SWEPT_KEY,
        ],
    );
    shape(
        "trust maintainer rotate",
        base,
        args(&[
            "trust",
            "maintainer",
            "rotate",
            "--from",
            "swept-second",
            "--to",
            "swept-successor",
            "--public-key",
            &swept_other_key(),
        ]),
        |ctx, d| {
            ctx.exit(d, &["verify"]) == 0
                && adopts(ctx, d, "swept-successor")
                && !adopts(ctx, d, "swept-second")
        },
    )
}

/// `trust apply`: the append of a statement's signed record. The statement is made by the base's own maintainer key, with no repository read, and sits outside the base. Killed
/// after the append, the repeat finds the statement's record last and writes nothing. Whatever the ordinal, the repository verifies afterwards and holds the key.
pub fn trust_apply(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-trust-apply");
    ctx.gens(&base, 1, true, 1);
    let listed = text(&ctx.out(&base, &["trust", "maintainer", "list", "--format", "json"]));
    let after = |key: &str| {
        let at = listed
            .find(&format!("\"{key}\": \""))
            .expect("the list names it")
            + key.len()
            + 5;
        listed[at..at + 64].to_string()
    };
    let (tip, block) = (
        after("for_a_statement\": {\"trust_tip"),
        after("in_history"),
    );
    let file = ctx.root.join("swept.statement");
    let _ = std::fs::remove_file(&file);
    ctx.ok(
        &base,
        &[
            "trust",
            "statement",
            "add",
            "--key-id",
            "swept-second",
            "--public-key",
            SWEPT_KEY,
            "--trust-tip",
            &tip,
            "--in-history",
            &block,
            "--out",
            file.to_str().unwrap(),
        ],
    );
    shape(
        "trust apply",
        base,
        args(&["trust", "apply", file.to_str().unwrap()]),
        |ctx, d| ctx.exit(d, &["verify"]) == 0 && adopts(ctx, d, "swept-second"),
    )
}

/// `trust import`: several writes (the key container, the policy snapshot, each chain record, in that order) giving a fresh repository the source's whole trust record. **Killed
/// between two of them, the stage holds a prefix of exactly this record and the same command completes it** (a rerun refused as already done is not an answer here: the check is
/// the source's trust tip). Whatever the ordinal, after the rerun the repository verifies and its trust tip is the source's.
pub fn trust_import(ctx: &Ctx) -> Shape {
    let source = ctx.repo("trust-import-source");
    ctx.gens(&source, 1, true, 1);
    ctx.ok(
        &source,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            "swept-second",
            "--public-key",
            SWEPT_KEY,
        ],
    );
    ctx.ok(
        &source,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            "swept-third",
            "--public-key",
            &swept_other_key(),
        ],
    );
    ctx.ok(
        &source,
        &["trust", "maintainer", "remove", "--key-id", "swept-second"],
    );
    let file = ctx.root.join("swept.trust");
    let _ = std::fs::remove_file(&file);
    ctx.ok(&source, &["trust", "export", file.to_str().unwrap()]);
    let tip_of = |ctx: &Ctx, dir: &Path| {
        let listed = text(&ctx.out(dir, &["trust", "maintainer", "list", "--format", "json"]));
        let at = listed.find("\"trust_tip\": \"").map_or(0, |at| at + 14);
        listed[at..at + 64].to_string()
    };
    let expected = tip_of(ctx, &source);
    let base = ctx.root.join("base-trust-import");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    ctx.ok(&base, &["init"]);
    shape(
        "trust import",
        base,
        args(&["trust", "import", file.to_str().unwrap()]),
        // P6: after the rerun the repository verifies, has the source's trust tip, and **the import's journal is gone** (the same file completes it and removes it).
        move |ctx, d| {
            ctx.exit(d, &["verify"]) == 0
                && tip_of(ctx, d) == expected
                && !d.join(".prikk/trust/import.journal").exists()
        },
    )
}

/// Another valid public key (a second one the base adopts first).
fn swept_other_key() -> String {
    "7932d43f16f14de409b93577edb2c40ddc55f475e50a260a4d8ed40cc58e9164".to_string()
}

pub fn compact_trust_policy(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-compact-trust");
    ctx.gens(&base, 2, true, 1);
    shape(
        "compact --trust-policy",
        base,
        args(&["compact", "--trust-policy"]),
        |ctx, d| ctx.clean(d),
    )
}

// ---- the W3 producers' refusals (step W3's worlds): a queue owned by another branch holds a path the producer would change --------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Held {
    NewFile,
    Edit,
    Deletion,
}

pub const HELD: [Held; 3] = [Held::NewFile, Held::Edit, Held::Deletion];

fn queue_onto_feature(ctx: &Ctx, repo: &Path, held: Held, edit: &str, delete: &str) {
    match held {
        Held::NewFile => std::fs::write(repo.join("queued.txt"), "q\n").unwrap(),
        Held::Edit => {
            let mut bytes = std::fs::read(repo.join(edit)).unwrap();
            bytes.extend_from_slice(b"e\n");
            std::fs::write(repo.join(edit), bytes).unwrap();
        }
        Held::Deletion => std::fs::remove_file(repo.join(delete)).unwrap(),
    }
    ctx.ok(
        repo,
        &[
            "commit",
            "--ref",
            "heads/feature",
            "--from-worktree",
            "-m",
            "queued",
        ],
    );
}

fn whole_repo(dir: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    fn walk(base: &Path, dir: &Path, out: &mut std::collections::BTreeMap<PathBuf, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            let rel = path.strip_prefix(base).unwrap().to_path_buf();
            if rel == Path::new(".prikk/cache") || path.extension().is_some_and(|e| e == "lock") {
                continue;
            }
            if entry.file_type().unwrap().is_dir() {
                walk(base, &path, out);
            } else {
                out.insert(rel, std::fs::read(&path).unwrap());
            }
        }
    }
    let mut out = std::collections::BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn refusal_shape(_ctx: &Ctx, name: &'static str, base: PathBuf, argv: Vec<String>) -> Shape {
    let before = whole_repo(&base);
    let mut s = shape(name, base, argv, move |_, d| whole_repo(d) == before);
    s.follow_named = false;
    s
}

/// `merge --into heads/main --from heads/topic` while `heads/feature`'s queue holds a path the merge would change.
pub fn w3_merge(ctx: &Ctx, held: Held) -> Shape {
    let base = ctx.repo("base-w3-merge");
    for (file, content) in [("a.txt", "base\n"), ("k.txt", "keep\n")] {
        std::fs::write(base.join(file), content).unwrap();
        ctx.ok(&base, &["commit", "--from-worktree", "-m", file]);
        ctx.ok(&base, &["seal", "--allow-no-audit"]);
    }
    let log = ctx.ok(&base, &["log", "--ref", "heads/main"]);
    let baseline = log
        .lines()
        .find_map(|l| {
            l.strip_prefix("block ")
                .map(|r| r.chars().take(64).collect::<String>())
        })
        .expect("a block line");
    ctx.ok(
        &base,
        &["branch", "create", "heads/topic", "--from", "heads/main"],
    );
    ctx.ok(
        &base,
        &["branch", "create", "heads/feature", "--from", "heads/main"],
    );
    std::fs::write(base.join("t.txt"), "t\n").unwrap();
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
    std::fs::remove_file(base.join("t.txt")).unwrap();
    queue_onto_feature(ctx, &base, held, "a.txt", "k.txt");
    refusal_shape(
        ctx,
        "W3 refusal: merge --into",
        base,
        args(&[
            "merge",
            "--allow-no-audit",
            "--baseline-block",
            &baseline,
            "--into",
            "heads/main",
            "--from",
            "heads/topic",
        ]),
    )
}

fn adopt_world(ctx: &Ctx, name: &str, held: Held) -> (PathBuf, PathBuf, PathBuf) {
    let source = ctx.repo(&format!("{name}-src"));
    std::fs::write(source.join("n.txt"), "n\n").unwrap();
    ctx.ok(&source, &["commit", "--from-worktree", "-m", "genesis"]);
    ctx.ok(&source, &["seal", "--allow-no-audit"]);
    let archive = ctx.root.join(format!("{name}.prepo"));
    let bundle = ctx.root.join(format!("{name}.bundle"));
    let _ = (
        std::fs::remove_file(&archive),
        std::fs::remove_file(&bundle),
    );
    ctx.ok(&source, &["archive", "export", archive.to_str().unwrap()]);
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
    let dest = ctx.repo(name);
    std::fs::write(dest.join("o.txt"), "o\n").unwrap();
    std::fs::write(dest.join("p.txt"), "p\n").unwrap();
    ctx.ok(
        &dest,
        &[
            "commit",
            "--ref",
            "heads/other",
            "--from-worktree",
            "-m",
            "genesis",
        ],
    );
    ctx.ok(&dest, &["seal", "--allow-no-audit", "--ref", "heads/other"]);
    ctx.ok(
        &dest,
        &["branch", "create", "heads/feature", "--from", "heads/other"],
    );
    queue_onto_feature(ctx, &dest, held, "o.txt", "p.txt");
    (dest, archive, bundle)
}

pub fn w3_archive_adopt(ctx: &Ctx, held: Held) -> Shape {
    let (dest, archive, _) = adopt_world(ctx, "base-w3-archive", held);
    refusal_shape(
        ctx,
        "W3 refusal: archive import --adopt",
        dest,
        args(&["archive", "import", "--adopt", archive.to_str().unwrap()]),
    )
}

pub fn w3_bundle_adopt(ctx: &Ctx, held: Held) -> Shape {
    let (dest, _, bundle) = adopt_world(ctx, "base-w3-bundle", held);
    refusal_shape(
        ctx,
        "W3 refusal: bundle import --adopt",
        dest,
        args(&[
            "bundle",
            "import",
            "--adopt",
            "--input",
            bundle.to_str().unwrap(),
        ]),
    )
}

pub fn w3_branch_create(ctx: &Ctx, held: Held) -> Shape {
    let (dest, _, _) = adopt_world(ctx, "base-w3-branch", held);
    refusal_shape(
        ctx,
        "W3 refusal: branch create (the current branch)",
        dest,
        args(&["branch", "create", "heads/main", "--from", "heads/other"]),
    )
}

/// **A control that can fail** (K3 ruling 5): a "writer" that empties the WAL and then writes the bytes back with plain `write` calls. It is unsound at
/// the two ordinals between the emptying and the write, and the sweep must say so there and nowhere else. A harness that passes this cannot see damage.
pub fn control_destroyer(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-control");
    three_files(ctx, &base);
    ctx.ok(&base, &["commit", "--from-worktree", "-m", "k"]);
    let script = ctx.root.join("destroyer.py");
    std::fs::write(
        &script,
        "import os\nw = '.prikk/active/default/queue.wal'\ndata = open(w, 'rb').read()\nf = open(w, 'wb'); f.close()\nf = open(w, 'wb'); f.write(data); f.flush(); os.fsync(f.fileno()); f.close()\n",
    )
    .unwrap();
    let mut s = shape(
        "control: empties the WAL, then writes it back",
        base,
        args(&["-I", script.to_str().unwrap()]),
        |ctx, d| {
            ctx.exit(d, &["verify"]) == 0
                && text(&ctx.out(d, &["status"])).lines().any(|l| {
                    l.starts_with("queued patches: ") && !l.starts_with("queued patches: 0")
                })
        },
    );
    s.program = Some(PathBuf::from("python3"));
    s.follow_named = false;
    s
}

// ---- 0.63.0 Series 3 D1: "the repository works", not only "`verify` is 0" ---------------------------------------------------------------------------------

/// **What a finished `init` or `setup` leaves, byte for byte** (the tree under `.prikk`: the listing and every file's bytes), from one clean run of `argv` over a copy of `base`.
/// A kill and a rerun must end in exactly this, bar the exceptions [`the_repository_works`] names. (`verify` 0 is not enough: a killed `init` once left `.prikk/current-branch` empty,
/// which `verify` and `doctor` pass and `commit` refuses; external review 067's own blind spot, and ours.) `setup` writes keys, so its clean run starts from the shape's own key
/// directory, which is put back after it.
pub(super) fn the_tree_of_a_clean_run(
    ctx: &Ctx,
    base: &Path,
    argv: &[String],
    config_base: Option<&Path>,
) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let work = ctx.root.join("clean-run");
    let _ = std::fs::remove_dir_all(&work);
    copy_tree(base, &work);
    if let Some(config_base) = config_base {
        let _ = std::fs::remove_dir_all(&ctx.config);
        copy_tree(config_base, &ctx.config);
    }
    let words: Vec<&str> = argv.iter().map(String::as_str).collect();
    ctx.ok(&work, &words);
    let tree = snapshot(&work);
    let _ = std::fs::remove_dir_all(&work);
    if let Some(config_base) = config_base {
        let _ = std::fs::remove_dir_all(&ctx.config);
        copy_tree(config_base, &ctx.config);
    }
    tree
}

/// **The repository works** after a kill and a rerun (D1): its tree equals `clean`'s, **and a `commit` succeeds**.
///
/// The tree: the same listing and the same bytes in every file, except (named here, each with its reason) locks and the replay-verified cache and the recovery log's directory
/// (`snapshot` leaves them out: a lock is the sweep's own recovery's business and the cache is derived), a `FORMAT.tmp.*` or a `current-branch.tmp.*` (a killed `init`'s temporaries, which `doctor` names), and
/// the files in `volatile`, which hold bytes that differ between two clean runs (a key, an id or a time; the shape says which, and a test run twice finds no other), **and one
/// named alternative (`adopted_by_a_record`, `setup` only):** a kill inside `setup`'s adoption of its maintainer key makes the rerun refuse naming `prikk trust maintainer add`
/// (the documented way out, 0.59.0 K6), which the sweep runs; that adopts the key by a chain record, so the chain, its witness and its anchor exist and differ from a clean run's,
/// which adopts it in the root epoch with no record. Those files are accepted (and not compared) **only when the chain file is there**, and nothing else is.
/// The commit: an author key is made in the sweep's own key directory if there is none (an `init` makes no key), a file is written, and `commit --from-worktree` exits 0.
pub(super) fn the_repository_works(
    ctx: &Ctx,
    dir: &Path,
    clean: &std::collections::BTreeMap<PathBuf, Vec<u8>>,
    volatile: &[&str],
    adopted_by_a_record: &[&str],
) -> bool {
    let is_temporary = |path: &Path| {
        path.file_name().is_some_and(|name| {
            let name = name.to_string_lossy();
            name.starts_with("FORMAT.tmp.") || name.starts_with("current-branch.tmp.")
        })
    };
    let got = snapshot(dir);
    let by_a_record =
        !adopted_by_a_record.is_empty() && got.contains_key(Path::new(adopted_by_a_record[0]));
    let accepted_only_by_a_record = |path: &Path| {
        by_a_record
            && adopted_by_a_record
                .iter()
                .any(|name| path == Path::new(name))
    };
    let got_paths: Vec<&PathBuf> = got
        .keys()
        .filter(|path| {
            !is_temporary(path) && !(accepted_only_by_a_record(path) && !clean.contains_key(*path))
        })
        .collect();
    let want_paths: Vec<&PathBuf> = clean.keys().collect();
    if got_paths != want_paths {
        eprintln!(
            "the tree differs from a clean run's: only here {:?}; only in the clean run {:?}",
            got_paths
                .iter()
                .filter(|path| !clean.contains_key(**path))
                .collect::<Vec<_>>(),
            want_paths
                .iter()
                .filter(|path| !got.contains_key(**path))
                .collect::<Vec<_>>(),
        );
        return false;
    }
    let differing: Vec<String> = clean
        .iter()
        .filter(|(path, want)| {
            !volatile.iter().any(|name| path.to_string_lossy() == *name)
                && !accepted_only_by_a_record(path)
                && got.get(*path) != Some(*want)
        })
        .map(|(path, want)| {
            format!(
                "{} ({} bytes, a clean run's {})",
                path.display(),
                got.get(path).map_or(0, Vec::len),
                want.len()
            )
        })
        .collect();
    if !differing.is_empty() {
        eprintln!(
            "the tree differs from a clean run's in: {}",
            differing.join(", ")
        );
        return false;
    }
    a_commit_succeeds(ctx, dir)
}

/// The second half of D1's judgement: an author key is made in the sweep's own key directory if there is none, a file is written, and
/// `commit --from-worktree` exits 0.
pub(super) fn a_commit_succeeds(ctx: &Ctx, dir: &Path) -> bool {
    let seed = ctx.config.join("prikk/author.seed");
    if !seed.exists() {
        let made = ctx.out(
            dir,
            &[
                "key",
                "generate",
                "--out",
                seed.to_str().unwrap(),
                "--role",
                "author",
            ],
        );
        if !made.status.success() {
            eprintln!("an author key could not be made: {}", text(&made));
            return false;
        }
    }
    std::fs::write(dir.join("d1-works.txt"), "the repository works\n").unwrap();
    let committed = ctx.out(dir, &["commit", "--from-worktree", "-m", "it works"]);
    if !committed.status.success() {
        eprintln!("the commit refused: {}", text(&committed));
    }
    committed.status.success()
}

/// `prikk init` into an empty directory, or `init --repository-format N`: a kill part-way must leave something `init` again can finish, and **the repository the rerun leaves must
/// be the one a clean run leaves and must work** (0.63.0 Series 3 D1: the tree equals a clean run's, and a `commit` succeeds). Since 0.59.0 step K4 the marker is written last, through a
/// temporary and a rename, so a kill leaves the marker absent or whole, never empty. `format` is `None` for the plain `init` (format 10).
fn init_shape(ctx: &Ctx, name: &'static str, format: Option<u32>) -> Shape {
    let base = ctx
        .root
        .join(format!("base-{}", name.replace([' ', '-'], "_")));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut argv = vec!["init".to_string()];
    let marker = match format {
        Some(number) => {
            argv.push("--repository-format".to_string());
            argv.push(number.to_string());
            format!("{number}\n").into_bytes()
        }
        None => b"10\n".to_vec(),
    };
    let clean = the_tree_of_a_clean_run(ctx, &base, &argv, None);
    let mut shape = shape(name, base, argv, move |ctx, d| {
        ctx.exit(d, &["verify"]) == 0
            && std::fs::read(d.join(".prikk/FORMAT")).unwrap() == marker
            && the_repository_works(ctx, d, &clean, &[], &[])
    });
    shape.never_after_a_kill = Some(Box::new(no_torn_current_branch));
    shape
}

/// **The pointer is never part-written** (0.63.0 Series 3 D2), checked right after the kill and before any recovery: `.prikk/current-branch` is absent or holds `heads/main\n`
/// whole. (The rerun's completion of an empty one, for repositories 0.62.0 and earlier left, would hide a regression to create-then-write from the check above; this one cannot be
/// hidden by it.)
fn no_torn_current_branch(_ctx: &Ctx, work: &Path) -> Result<(), String> {
    match std::fs::read(work.join(".prikk/current-branch")) {
        Ok(bytes) if bytes == b"heads/main\n" => Ok(()),
        Ok(bytes) => Err(format!(
            ".prikk/current-branch holds {} byte(s), not the whole pointer",
            bytes.len()
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(".prikk/current-branch cannot be read: {error}")),
    }
}

/// `prikk init` into an empty directory (format 10).
pub fn init(ctx: &Ctx) -> Shape {
    init_shape(ctx, "init", None)
}

/// `prikk init --repository-format 8` into an empty directory (0.62.0 Series 1): the same sweep as `init`, with the previous format's marker. A kill leaves the marker absent or
/// whole (never a lost one the rerun refuses: a `FORMAT.tmp.*` holding a prefix of `8\n` is a killed `init`'s, ruling 5), and the rerun with the same flag leaves a format-8
/// repository that verifies.
pub fn init_at_format_8(ctx: &Ctx) -> Shape {
    init_shape(ctx, "init --repository-format 8", Some(8))
}

/// `prikk init --repository-format 9` (0.63.0 Series 3 D1: every format `init` writes has its row).
pub fn init_at_format_9(ctx: &Ctx) -> Shape {
    init_shape(ctx, "init --repository-format 9", Some(9))
}

/// `prikk init --repository-format 10`: the plain `init`'s format, asked for by name.
pub fn init_at_format_10(ctx: &Ctx) -> Shape {
    init_shape(ctx, "init --repository-format 10", Some(10))
}

/// `prikk format upgrade` over a format-7 repository: the marker is overwritten in place, so a kill leaves 7 or 10, and the command run again leaves 10.
pub fn format_upgrade(ctx: &Ctx) -> Shape {
    format_upgrade_from(ctx, "format upgrade", b"7\n")
}

/// The same from format 6 and from format 8 (0.64.0, A1).
pub fn format_upgrade_from_6(ctx: &Ctx) -> Shape {
    format_upgrade_from(ctx, "format upgrade (from 6)", b"6\n")
}

pub fn format_upgrade_from_8(ctx: &Ctx) -> Shape {
    format_upgrade_from(ctx, "format upgrade (from 8)", b"8\n")
}

/// **A repository older than the trust chain, made at its format from the start** (`init --repository-format 8`, then `setup`, whose adoption is a policy record there; the marker
/// rewritten to 6 or 7, which hold nothing 8 does not here). **After every kill, no run leaves a record below 9** (0.64.0, A1: such a state would be read as a damaged marker): the
/// marker is the old one or 10; under the old one the chain, its witness and its anchor are absent or empty; and the repository opens. The rerun leaves 10, verified.
fn format_upgrade_from(ctx: &Ctx, name: &'static str, old: &'static [u8]) -> Shape {
    let base = ctx.root.join("base-format-upgrade-old");
    std::fs::create_dir_all(&base).unwrap();
    ctx.ok(&base, &["init", "--repository-format", "8"]);
    ctx.ok(&base, &["setup", "."]);
    std::fs::write(base.join(".prikk/FORMAT"), old).unwrap();
    std::fs::write(base.join("a.txt"), "a\n").unwrap();
    ctx.ok(&base, &["commit", "--from-worktree", "-m", "a"]);
    ctx.ok(&base, &["seal", "--allow-no-audit"]);
    assert_eq!(std::fs::read(base.join(".prikk/FORMAT")).unwrap(), old);
    let mut shape = shape(name, base, args(&["format", "upgrade"]), |ctx, d| {
        ctx.exit(d, &["verify"]) == 0 && std::fs::read(d.join(".prikk/FORMAT")).unwrap() == b"10\n"
    });
    shape.never_after_a_kill = Some(Box::new(move |ctx, work| {
        let marker = std::fs::read(work.join(".prikk/FORMAT")).unwrap();
        if marker == b"10\n" {
            return Ok(());
        }
        if marker != old {
            return Err(format!(
                "the marker is neither the old one nor 10: {marker:?}"
            ));
        }
        for file in [
            "trust/transitions.container",
            "trust/witness.container",
            "anchor/trust.container",
        ] {
            let held = std::fs::read(work.join(".prikk").join(file)).unwrap_or_default();
            if !held.is_empty() {
                return Err(format!(
                    "{file} holds {} bytes under {marker:?}",
                    held.len()
                ));
            }
        }
        match ctx.exit(work, &["format", "show"]) {
            0 => Ok(()),
            code => Err(format!(
                "the repository does not open under {marker:?}: {code}"
            )),
        }
    }));
    shape
}

/// `prikk format upgrade` over a populated repository whose marker is gone: the marker is written through a temporary and a rename, so a kill leaves it
/// absent (every command then names `prikk format upgrade`) or format 10 (the chain's anchor being there, 0.63.0), never a part of it. The temporary a kill leaves is counted.
/// A rerun after a kill that landed the marker changes nothing.
pub fn format_upgrade_lost_marker(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-format-upgrade-lost");
    std::fs::write(base.join("a.txt"), "a\n").unwrap();
    ctx.ok(&base, &["commit", "--from-worktree", "-m", "a"]);
    ctx.ok(&base, &["seal", "--allow-no-audit"]);
    std::fs::remove_file(base.join(".prikk/FORMAT")).unwrap();
    shape(
        "format upgrade (lost marker)",
        base,
        args(&["format", "upgrade"]),
        |ctx, d| {
            let marker = std::fs::read(d.join(".prikk/FORMAT")).unwrap();
            ctx.exit(d, &["verify"]) == 0 && marker == b"10\n"
        },
    )
}

/// The same over a lost marker whose chain is **two records ahead of its anchor** (an upgrade stopped after the anchor's rename, then an older writer): the command writes the
/// anchor and then the marker, so a kill between leaves the marker lost and the rerun finishes. At the end the anchor holds a record per chain record.
pub fn format_upgrade_lost_marker_behind_anchor(ctx: &Ctx) -> Shape {
    let base = ctx.repo("base-format-upgrade-lost-behind");
    for (id, key) in [("one", SWEPT_KEY.to_string()), ("two", swept_other_key())] {
        ctx.ok(
            &base,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                id,
                "--public-key",
                &key,
            ],
        );
    }
    std::fs::write(base.join(".prikk/anchor/trust.container"), b"").unwrap();
    std::fs::remove_file(base.join(".prikk/FORMAT")).unwrap();
    shape(
        "format upgrade (lost marker, anchor behind)",
        base,
        args(&["format", "upgrade"]),
        |ctx, d| {
            let marker = std::fs::read(d.join(".prikk/FORMAT")).unwrap();
            let anchor = std::fs::read(d.join(".prikk/anchor/trust.container")).unwrap();
            let witness = std::fs::read(d.join(".prikk/trust/witness.container")).unwrap();
            ctx.exit(d, &["verify"]) == 0 && marker == b"10\n" && anchor.len() == witness.len()
        },
    )
}

// ---- 0.59.0 K5: the verbs that write keys (test keys only, in the sweep's own temporary `HOME`) -----------------------------------------------------

/// An empty directory the sweep restores as the key directory before every run.
fn empty_dir(ctx: &Ctx, name: &str) -> PathBuf {
    let dir = ctx.root.join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `prikk setup .` in an empty directory with no keys: it makes the repository, the author and maintainer seeds and their key-id files, and adopts
/// the maintainer key. A kill part-way must leave something `setup` again (or a command the refusal names) finishes.
///
/// **`setup` again alone does not finish every kill, and this row passes those by doing what the refusal says.** Two exceptions, each an act the sentence asks for:
/// - **a kill between a key's `.key-id` and its seed** (author's, then maintainer's): the rerun refuses and names the one file to remove (*if this key never signed anything (a
///   new install), remove `…/author.key-id` …*), because prikk never deletes a key file (0.59.0 K6). The sweep removes exactly that file (`harness::named_removals`), runs `setup`
///   again, and holds the result to the same check. Measured 2026-12-04: ordinals 248-252 and 258-262 of 288.
/// - **a kill inside the adoption of the maintainer key:** see [`SETUP_ADOPTED_BY_A_RECORD`].
pub fn setup(ctx: &Ctx) -> Shape {
    let base = empty_dir(ctx, "base-setup");
    let config_base = empty_dir(ctx, "config-base-setup");
    let argv = args(&["setup", "."]);
    let clean = the_tree_of_a_clean_run(ctx, &base, &argv, Some(&config_base));
    let mut shape = shape("setup", base, argv, move |ctx, d| {
        // Done means done: both keys usable, and the maintainer key adopted here (`binding: matches`), not only a repository that verifies. **And (0.63.0 Series 3 D1)
        // the repository works**: its tree is a clean run's (the keys setup makes are random, so the files that hold them are `volatile`) and a `commit` succeeds.
        let status = text(&ctx.out(d, &["key", "status", "--format", "json"]));
        ctx.exit(d, &["verify"]) == 0
            && status.matches("\"usable\": true").count() == 2
            && status.contains("\"binding\": \"matches\"")
            && the_repository_works(ctx, d, &clean, SETUP_VOLATILE, SETUP_ADOPTED_BY_A_RECORD)
    });
    shape.config_base = Some(config_base);
    shape.never_after_a_kill = Some(Box::new(|ctx, work| {
        no_torn_key_file(ctx, work)?;
        no_torn_current_branch(ctx, work)
    }));
    shape
}

/// The files `setup` writes whose bytes differ between two clean runs: it makes a fresh maintainer key and adopts it, so the trust key container, the trust policy, the
/// chain's witness and anchor (when the chain holds a record), and the worktree record carry that key or a time. (Filled in from a measured clean-run pair; see D1's log.)
const SETUP_VOLATILE: &[&str] = &["trust/keys.container", "trust/policy-a.container"];

/// The chain file (first: its presence is the condition), its witness and its anchor: see [`the_repository_works`].
const SETUP_ADOPTED_BY_A_RECORD: &[&str] = &[
    "trust/transitions.container",
    "trust/witness.container",
    "anchor/trust.container",
];

/// `prikk key generate --out seed.out`: one seed file, mode 0600, written and never printed. There is no repository, so `verify` is not asked.
pub fn key_generate(ctx: &Ctx) -> Shape {
    let base = empty_dir(ctx, "base-key-generate");
    let mut shape = shape(
        "key generate --out",
        base,
        args(&["key", "generate", "--out", "seed.out"]),
        |_, d| std::fs::read(d.join("seed.out")).is_ok_and(|bytes| bytes.len() == 65),
    );
    shape.verify_may_fail = true;
    shape.config_base = Some(empty_dir(ctx, "config-base-key-generate"));
    shape.never_after_a_kill = Some(Box::new(no_torn_key_file));
    shape
}

/// **No key file is ever part-written** (0.59.0 K6): every seed (`*.seed`, `seed.out`) in the key directory or the working directory holds exactly 65
/// bytes, every key-id file exactly 25, and a temporary (`*.tmp.*`) is not a key file. Checked right after the kill, before any recovery.
fn no_torn_key_file(ctx: &Ctx, work: &Path) -> Result<(), String> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        if let Ok(read) = std::fs::read_dir(dir) {
            for entry in read.flatten() {
                let path = entry.path();
                if entry.file_type().unwrap().is_dir() {
                    if path.file_name().is_some_and(|name| name != ".prikk") {
                        walk(&path, out);
                    }
                } else {
                    out.push(path);
                }
            }
        }
    }
    let mut files = Vec::new();
    walk(&ctx.config, &mut files);
    walk(work, &mut files);
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name.contains(".tmp.") {
            continue;
        }
        let expected = if name.ends_with(".key-id") {
            25
        } else if name.ends_with(".seed") || name == "seed.out" {
            65
        } else {
            continue;
        };
        let len = std::fs::metadata(&path).unwrap().len();
        if len != expected {
            return Err(format!(
                "{} holds {len} bytes, not the {expected} of a whole key file",
                path.display()
            ));
        }
    }
    Ok(())
}

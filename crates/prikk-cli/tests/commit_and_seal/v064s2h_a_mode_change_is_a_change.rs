//! 0.64.0 Series 2h: **every reader that judges *clean* or *unchanged* counts what `commit` would record.** `commit` records one thing
//! about a file's permissions, whether it is executable; `worktree-status` called a `chmod` clean, and `branch switch`, checkout and `merge`
//! reset it without a word. Through the compiled binary. Unix only: the platform where there is a mode to observe.

#![cfg(unix)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::support;
use crate::v064s2e_init_over_history_writes_no_record::{record_path, run, text};

fn set_mode(repo: &Path, path: &str, mode: u32) {
    std::fs::set_permissions(repo.join(path), std::fs::Permissions::from_mode(mode)).unwrap();
}

fn mode(repo: &Path, path: &str) -> u32 {
    std::fs::metadata(repo.join(path))
        .unwrap()
        .permissions()
        .mode()
        & 0o777
}

fn done(repo: &Path, args: &[&str]) -> String {
    let out = run(repo, args);
    support::ok(&out, "command");
    text(&out)
}

fn refused(repo: &Path, args: &[&str]) -> String {
    let out = run(repo, args);
    assert_eq!(out.status.code(), Some(1), "{args:?}: {}", text(&out));
    text(&out)
}

fn status_json(repo: &Path, args: &[&str]) -> String {
    let mut command = vec!["worktree-status", "--format", "json"];
    command.extend_from_slice(args);
    text(&run(repo, &command))
}

fn tip(repo: &Path) -> String {
    let said = done(repo, &["log", "--format", "json", "--ref", "heads/main"]);
    let from = said.find("\"block_id\": \"").expect("a block") + "\"block_id\": \"".len();
    said[from..from + 64].to_string()
}

fn merge(repo: &Path, from: &str, baseline: &str) -> std::process::Output {
    support::trust_maintainer(repo);
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["merge", "--allow-no-audit", "--into", "heads/main"])
        .args(["--from", from, "--baseline-block", baseline])
        .output()
        .unwrap()
}

struct Fixture {
    repo: PathBuf,
    /// The block every branch was cut from.
    base: String,
}

/// `main`: `a.txt`, `d.txt`. `other`: `a.txt`, `e.txt`. `tool`: `a.txt` changed and executable, `d.txt`, an executable `g.txt`.
/// The worktree and the pointer on `main`, clean.
fn fixture(tag: &str) -> Fixture {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    std::fs::write(repo.join("d.txt"), "d\n").unwrap();
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "base");
    let base = tip(&repo);
    for branch in ["heads/other", "heads/tool"] {
        support::ok(
            &support::branch_create(&repo, branch, "heads/main"),
            "branch create",
        );
    }
    done(&repo, &["branch", "switch", "heads/other"]);
    std::fs::remove_file(repo.join("d.txt")).unwrap();
    support::generation(&repo, "heads/other", "e.txt", b"e\n", "other");
    done(&repo, &["branch", "switch", "heads/tool"]);
    std::fs::write(repo.join("a.txt"), "a of tool\n").unwrap();
    set_mode(&repo, "a.txt", 0o755);
    std::fs::write(repo.join("g.txt"), "g\n").unwrap();
    set_mode(&repo, "g.txt", 0o755);
    support::ok(&support::commit(&repo, "heads/tool", "tool"), "commit");
    support::ok(&support::seal(&repo, "heads/tool"), "seal");
    done(&repo, &["branch", "switch", "heads/main"]);
    assert_eq!(mode(&repo, "a.txt"), 0o644);
    Fixture { repo, base }
}

/// Perturb: judge a tracked file by its bytes alone, as 0.63.0 did: the status reads clean (red).
#[test]
fn the_status_names_a_mode_change_and_nothing_commit_would_not_record() {
    let Fixture { repo, .. } = fixture("v064s2h-status");
    for bits in [0o664, 0o600] {
        set_mode(&repo, "a.txt", bits);
        let said = status_json(&repo, &[]);
        assert!(said.contains("\"clean\": true"), "{bits:o}: {said}");
    }
    set_mode(&repo, "a.txt", 0o755);
    let said = status_json(&repo, &[]);
    assert!(said.contains("\"clean\": false"), "{said}");
    assert!(
        said.contains(
            "\"path\": \"a.txt\", \"kind\": \"modified\", \"detail\": \"tracked file mode differs from the baseline (now \
             executable)\""
        ),
        "{said}"
    );
    std::fs::write(repo.join("d.txt"), "mine\n").unwrap();
    set_mode(&repo, "d.txt", 0o755);
    let said = status_json(&repo, &[]);
    assert!(
        said.contains("tracked file bytes and mode differ from the baseline (now executable)"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(repo);
}

/// The switch and a producer refuse as for other content, name the mode, and leave it; `commit` records what they named. Perturb: label the
/// entry by its kind alone: `(mode)` is gone (red).
#[test]
fn a_switch_and_a_merge_refuse_over_a_mode_change_and_commit_records_it() {
    let Fixture { repo, base } = fixture("v064s2h-switch");
    set_mode(&repo, "a.txt", 0o755);
    let said = refused(&repo, &["branch", "switch", "heads/other"]);
    assert!(
        said.contains("not clean against heads/main: a.txt (mode);"),
        "{said}"
    );
    let out = merge(&repo, "heads/tool", &base);
    assert!(!out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("a.txt (mode)"), "{}", text(&out));
    assert_eq!(mode(&repo, "a.txt"), 0o755);

    std::fs::write(repo.join("d.txt"), "mine\n").unwrap();
    set_mode(&repo, "d.txt", 0o755);
    let said = refused(&repo, &["branch", "switch", "heads/other"]);
    assert!(said.contains("d.txt (modified, mode)"), "{said}");
    let said = done(&repo, &["commit", "-m", "mine"]);
    for operation in ["change-perm a.txt", "change-perm d.txt", "edit-text d.txt"] {
        assert!(said.contains(operation), "{operation}: {said}");
    }
    let _ = std::fs::remove_dir_all(repo);
}

/// Where the clean check is not asked (an unresolvable pointer), and for a file the branch left does not track, the plan itself keeps the
/// mode. Perturb: plan by bytes alone: each switch succeeds (red).
#[test]
fn the_switch_plan_keeps_a_mode_the_clean_check_does_not_see() {
    let Fixture { repo, .. } = fixture("v064s2h-plan");
    std::fs::write(repo.join("e.txt"), "e\n").unwrap();
    set_mode(&repo, "e.txt", 0o755);
    let said = refused(&repo, &["branch", "switch", "heads/other"]);
    assert!(
        said.contains("e.txt (its mode is not the one to be written)"),
        "{said}"
    );
    assert_eq!(mode(&repo, "e.txt"), 0o755);
    std::fs::remove_file(repo.join("e.txt")).unwrap();

    std::fs::write(repo.join(".prikk/current-branch"), "nonsense\n").unwrap();
    set_mode(&repo, "a.txt", 0o755);
    set_mode(&repo, "d.txt", 0o755);
    let said = refused(&repo, &["branch", "switch", "heads/other"]);
    assert!(
        said.contains("a.txt (its mode is not the one to be written)"),
        "{said}"
    );
    assert!(
        said.contains("d.txt (changed since the branch being left)"),
        "{said}"
    );
    assert_eq!((mode(&repo, "a.txt"), mode(&repo, "d.txt")), (0o755, 0o755));
    let _ = std::fs::remove_dir_all(repo);
}

/// A producer's own plan, past its clean check: an untracked file with the incoming bytes and another mode. Refused before the publish.
/// Perturb: plan by bytes alone: the merge sets the mode (red).
#[test]
fn a_merge_keeps_the_mode_of_an_untracked_file_it_would_write() {
    let Fixture { repo, base } = fixture("v064s2h-producer");
    std::fs::write(repo.join("e.txt"), "e\n").unwrap();
    set_mode(&repo, "e.txt", 0o755);
    let before = tip(&repo);
    let out = merge(&repo, "heads/other", &base);
    assert!(!out.status.success(), "{}", text(&out));
    assert!(
        text(&out).contains("e.txt (its mode is not the one to be written)"),
        "{}",
        text(&out)
    );
    assert_eq!(mode(&repo, "e.txt"), 0o755);
    assert_eq!(tip(&repo), before, "nothing was published");
    let _ = std::fs::remove_dir_all(repo);
}

/// Both checkout writers refuse a mode the worktree's states do not record, and still set one that only the target changes. Perturb: compare
/// bytes alone, and the mode is reset (red); refuse every difference, and the clean checkout of `tool` refuses (red).
#[test]
fn a_checkout_refuses_a_mode_it_did_not_write_and_sets_one_it_did() {
    let Fixture { repo, .. } = fixture("v064s2h-checkout");
    set_mode(&repo, "a.txt", 0o755);
    for form in [
        "--patch-materialize",
        "--patch-materialize-delete",
        "--snapshot-materialize",
    ] {
        let said = refused(&repo, &["checkout", form, "--ref", "heads/main"]);
        assert!(
            said.contains("a.txt (an existing file with a different mode)"),
            "{form}: {said}"
        );
        assert_eq!(mode(&repo, "a.txt"), 0o755, "{form}");
    }
    set_mode(&repo, "a.txt", 0o644);

    // `main`'s `d.txt` is as the record says, so a block that only makes it executable is the checkout's own to set.
    set_mode(&repo, "d.txt", 0o755);
    support::ok(&support::commit(&repo, "heads/main", "exec"), "commit");
    support::ok(&support::seal(&repo, "heads/main"), "seal");
    done(&repo, &["branch", "switch", "heads/other"]);
    done(&repo, &["branch", "switch", "heads/main"]);
    let record = std::fs::read(record_path(&repo)).unwrap();
    set_mode(&repo, "d.txt", 0o644);
    support::ok(&support::commit(&repo, "heads/main", "plain"), "commit");
    support::ok(&support::seal(&repo, "heads/main"), "seal");
    // The record and the file as before the last block: the checkout writes that block's mode.
    set_mode(&repo, "d.txt", 0o755);
    std::fs::write(record_path(&repo), record).unwrap();
    done(
        &repo,
        &["checkout", "--patch-materialize", "--ref", "heads/main"],
    );
    assert_eq!(mode(&repo, "d.txt"), 0o644);
    let _ = std::fs::remove_dir_all(repo);
}

/// The delete form removes a file only as the deletion's precondition names it, mode too. Perturb: check the bytes alone: `d.txt` is gone
/// (red).
#[test]
fn the_delete_form_keeps_a_file_whose_mode_changed() {
    let Fixture { repo, .. } = fixture("v064s2h-delete");
    set_mode(&repo, "d.txt", 0o755);
    let planned = refused(
        &repo,
        &["checkout", "--patch-delete-plan", "--ref", "heads/other"],
    );
    assert!(
        planned.contains("current file mode does not match delete precondition mode 100644"),
        "{planned}"
    );
    let said = refused(
        &repo,
        &[
            "checkout",
            "--patch-materialize-delete",
            "--ref",
            "heads/other",
        ],
    );
    assert!(
        said.contains("d.txt (current file mode does not match delete precondition mode 100644)"),
        "{said}"
    );
    assert_eq!(mode(&repo, "d.txt"), 0o755);
    set_mode(&repo, "d.txt", 0o644);
    done(
        &repo,
        &[
            "checkout",
            "--patch-materialize-delete",
            "--ref",
            "heads/other",
        ],
    );
    assert!(!repo.join("d.txt").exists());
    let _ = std::fs::remove_dir_all(repo);
}

/// A writer stopped between a file's write and its mode leaves a new, not yet executable file with the target's bytes; the same command
/// finishes it. Perturb: allow no stopped write: both reruns refuse (red).
#[test]
fn a_write_stopped_before_its_mode_is_finished_by_the_same_command() {
    for (tag, marker, command) in [
        (
            "v064s2h-stopped-switch",
            "switch heads/tool",
            &["branch", "switch", "heads/tool"][..],
        ),
        (
            "v064s2h-stopped-checkout",
            "checkout heads/tool",
            &["checkout", "--patch-materialize", "--ref", "heads/tool"][..],
        ),
    ] {
        let Fixture { repo, .. } = fixture(tag);
        for (path, bytes) in [("a.txt", "a of tool\n"), ("g.txt", "g\n")] {
            std::fs::write(repo.join(path), bytes).unwrap();
            set_mode(&repo, path, 0o600);
        }
        std::fs::write(
            repo.join(".prikk/worktree.marker"),
            format!("PRIKK-WORKTREE-DIRTY\ntarget {marker}\n"),
        )
        .unwrap();
        done(&repo, command);
        // Series 2i: the finish keeps the bits the stopped write left (`0600`) and adds `x` where it can read: `0700`, not `0755`.
        assert_eq!(
            (mode(&repo, "a.txt"), mode(&repo, "g.txt")),
            (0o700, 0o700),
            "{tag}"
        );
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// Over a record older than the files, a mode `commit` records nothing for does not make the worktree hold something else. Perturb: compare
/// the permission bits exactly, and the switch no longer says the record is what is behind (red).
#[test]
fn files_held_over_an_older_record_are_judged_as_commit_judges_them() {
    let Fixture { repo, .. } = fixture("v064s2h-held");
    let record = std::fs::read(record_path(&repo)).unwrap();
    support::generation(&repo, "heads/main", "a.txt", b"a again\n", "again");
    std::fs::write(record_path(&repo), record).unwrap();
    set_mode(&repo, "a.txt", 0o664);
    let said = refused(&repo, &["branch", "switch", "heads/other"]);
    assert!(
        said.contains("run `prikk branch switch heads/main`, which writes it"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(repo);
}

/// A declared rename says a mode changes where `commit` records one. Perturb: compare the permission bits exactly: `664` reads as a change
/// (red).
#[test]
fn a_declared_rename_says_a_mode_changes_only_where_commit_records_one() {
    let Fixture { repo, .. } = fixture("v064s2h-declared");
    done(&repo, &["mv", "a.txt", "z.txt"]);
    set_mode(&repo, "z.txt", 0o664);
    let said = text(&run(&repo, &["worktree-status"]));
    assert!(said.contains("a.txt -> z.txt [rename]"), "{said}");
    assert!(!said.contains("mode also changes"), "{said}");
    set_mode(&repo, "z.txt", 0o755);
    let said = text(&run(&repo, &["worktree-status"]));
    assert!(said.contains("mode also changes"), "{said}");
    let _ = std::fs::remove_dir_all(repo);
}

/// `uncommit` of a queued edit whose content the worktree no longer has: a `chmod` there is not that edit. Perturb: take any `modified`
/// entry for the edit: it reads as re-authored (red).
#[test]
fn uncommit_does_not_take_a_mode_change_for_a_queued_edit() {
    let Fixture { repo, .. } = fixture("v064s2h-uncommit");
    std::fs::write(repo.join("a.txt"), "mine\n").unwrap();
    done(&repo, &["commit", "-m", "edit"]);
    std::fs::write(repo.join("a.txt"), "a\n").unwrap();
    set_mode(&repo, "a.txt", 0o755);
    let said = done(&repo, &["status", "--format", "json"]);
    let from = said.find("\"patch_id\": \"").expect("queued") + "\"patch_id\": \"".len();
    let said = done(&repo, &["uncommit", &said[from..from + 64]]);
    assert!(
        said.contains("edit-text a.txt -- the worktree does not have this change"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(repo);
}

/// `commit`'s refusal over a stale record names the way past the user's own change, a mode change among them. Perturb: look for changed
/// content only: no way past is named (red).
#[test]
fn a_stale_commit_names_the_way_past_a_mode_change() {
    let Fixture { repo, .. } = fixture("v064s2h-stale");
    let record = std::fs::read(record_path(&repo)).unwrap();
    support::generation(&repo, "heads/main", "d.txt", b"d again\n", "again");
    std::fs::write(record_path(&repo), record).unwrap();
    std::fs::write(repo.join("d.txt"), "d\n").unwrap();
    set_mode(&repo, "a.txt", 0o755);
    let said = refused(&repo, &["commit", "-m", "x"]);
    assert!(said.contains("refusing to commit"), "{said}");
    assert!(said.contains("for your change to a.txt"), "{said}");
    let _ = std::fs::remove_dir_all(repo);
}

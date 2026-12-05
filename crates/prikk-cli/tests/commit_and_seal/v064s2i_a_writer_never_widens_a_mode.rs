//! 0.64.0 Series 2i, W1: **a writer never widens a mode the user narrowed.** A `branch switch` or a checkout over a tracked file the user had set
//! `0600` left it `0644`, readable by every local user, while the store keeps the same content owner-only. A file a writer keeps is not touched; a
//! file it rewrites keeps its permission bits other than the executable bit. Through the compiled binary. Unix only.

#![cfg(unix)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::support;
use crate::v064s2e_init_over_history_writes_no_record::{run, text};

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

/// When the file's inode last changed: a `chmod` moves it even to the mode the file has.
fn changed_at(repo: &Path, path: &str) -> (i64, i64) {
    use std::os::unix::fs::MetadataExt;
    let metadata = std::fs::metadata(repo.join(path)).unwrap();
    (metadata.ctime(), metadata.ctime_nsec())
}

fn done(repo: &Path, args: &[&str]) -> String {
    let out = run(repo, args);
    support::ok(&out, "command");
    text(&out)
}

fn tip(repo: &Path) -> String {
    let said = done(repo, &["log", "--format", "json", "--ref", "heads/main"]);
    let from = said.find("\"block_id\": \"").expect("a block") + "\"block_id\": \"".len();
    said[from..from + 64].to_string()
}

fn merge(repo: &Path, from: &str, baseline: &str) {
    support::trust_maintainer(repo);
    let out = support::prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["merge", "--allow-no-audit", "--into", "heads/main"])
        .args(["--from", from, "--baseline-block", baseline])
        .output()
        .unwrap();
    support::ok(&out, "merge");
}

struct Fixture {
    repo: PathBuf,
    base: String,
}

/// `main`: `a.txt`, `b.txt`, `d.txt`, all `0644`. `other`: the same files but no `d.txt`, and an `e.txt`. `tool`: `a.txt` changed and executable
/// (and `b.txt` and `d.txt` as `main` has them), an executable `g.txt`. The worktree and the pointer on `main`, clean.
fn fixture(tag: &str) -> Fixture {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    std::fs::write(repo.join("b.txt"), "b\n").unwrap();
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
    Fixture { repo, base }
}

/// A kept file is not touched, at any of the narrowings (`0600` and `0640`, which `commit` records nothing for, and an executable the user
/// narrowed to `0700`). Perturb: `chmod` a kept file to the recorded mode, as through 0.63.0 (`keep_or_set_bits` sets what `bits_to_write` says
/// whether or not the bit differs): the `0600` and `0640` rows go red.
#[test]
fn a_switch_does_not_touch_a_file_it_keeps() {
    let Fixture { repo, .. } = fixture("v064s2i-keep");
    for (bits, same) in [(0o600, 0o600), (0o640, 0o640), (0o664, 0o664)] {
        set_mode(&repo, "b.txt", bits);
        let before = changed_at(&repo, "b.txt");
        done(&repo, &["branch", "switch", "heads/other"]);
        assert_eq!(mode(&repo, "b.txt"), same, "{bits:o} over `other`");
        done(&repo, &["branch", "switch", "heads/main"]);
        assert_eq!(mode(&repo, "b.txt"), same, "{bits:o} back on `main`");
        assert_eq!(
            changed_at(&repo, "b.txt"),
            before,
            "{bits:o}: not so much as a chmod"
        );
    }
    let _ = std::fs::remove_dir_all(repo);
}

/// A file a switch rewrites keeps the permission bits other than the executable bit: `0600` over `tool`'s executable `a.txt` is `0700`, and back
/// on `main` (not executable) `0600`; `0640` is `0750` and `0640`; `0644` is `0755` and `0644`, as before. Perturb: set the recorded mode after
/// the write (`write_keeping_bits` ignores the file's bits): the `0600` and `0640` rows go red.
#[test]
fn a_switch_that_rewrites_a_file_keeps_the_bits_it_had() {
    let Fixture { repo, .. } = fixture("v064s2i-rewrite");
    for (before, on_tool) in [(0o600, 0o700), (0o640, 0o750), (0o644, 0o755)] {
        set_mode(&repo, "a.txt", before);
        done(&repo, &["branch", "switch", "heads/tool"]);
        assert_eq!(mode(&repo, "a.txt"), on_tool, "{before:o} on `tool`");
        assert_eq!(mode(&repo, "g.txt"), 0o755, "a file created is as it was");
        done(&repo, &["branch", "switch", "heads/main"]);
        assert_eq!(mode(&repo, "a.txt"), before, "{before:o} back on `main`");
        assert!(!repo.join("g.txt").exists());
    }
    let _ = std::fs::remove_dir_all(repo);
}

/// A file whose bit the state sets and the user narrowed (`0700` over a recorded `0755`) is kept, and one a state clears is cleared in all three
/// classes. Perturb: as the keep test (the kept `0700` is made `0755`: red).
#[test]
fn an_executable_the_user_narrowed_is_kept_and_a_cleared_bit_goes_from_every_class() {
    let Fixture { repo, .. } = fixture("v064s2i-exec");
    done(&repo, &["branch", "switch", "heads/tool"]);
    set_mode(&repo, "a.txt", 0o700);
    done(&repo, &["branch", "switch", "heads/tool"]);
    assert_eq!(mode(&repo, "a.txt"), 0o700, "the self-switch keeps it");
    // `main`'s `a.txt` is not executable, so the rewrite clears `x` from every class: `0750` is `0640`, `0700` is `0600`.
    set_mode(&repo, "a.txt", 0o750);
    done(&repo, &["branch", "switch", "heads/main"]);
    assert_eq!(mode(&repo, "a.txt"), 0o640);
    let _ = std::fs::remove_dir_all(repo);
}

/// A checkout that only finds the file as it is says so: `0600` is *unchanged*, counted and not touched. Perturb: compare the permission bits
/// exactly: the file is *written* (red).
#[test]
fn a_checkout_counts_a_restricted_file_as_unchanged_and_does_not_touch_it() {
    let Fixture { repo, .. } = fixture("v064s2i-checkout-keep");
    set_mode(&repo, "b.txt", 0o600);
    let before = changed_at(&repo, "b.txt");
    let said = done(
        &repo,
        &["checkout", "--patch-materialize", "--ref", "heads/main"],
    );
    assert!(said.contains("unchanged files: 3"), "{said}");
    assert!(said.contains("written files: 0"), "{said}");
    assert_eq!(mode(&repo, "b.txt"), 0o600);
    assert_eq!(changed_at(&repo, "b.txt"), before);
    let _ = std::fs::remove_dir_all(repo);
}

/// The checkouts write through the same helpers. A checkout refuses a file whose content differs, so what it writes over is a file that already holds
/// the bytes: `a.txt` as `tool` has it, at `0640`, is given `x` where it can be read (`0750`), `b.txt` as `main` has it is not touched, and a file
/// the ref adds is created as before. Perturb: the same two controls, in the checkout's writer.
#[test]
fn a_checkout_keeps_the_bits_of_a_file_it_re_modes_or_leaves() {
    let Fixture { repo, .. } = fixture("v064s2i-checkout");
    std::fs::write(repo.join("a.txt"), "a of tool\n").unwrap();
    set_mode(&repo, "a.txt", 0o640);
    set_mode(&repo, "b.txt", 0o600);
    done(
        &repo,
        &["checkout", "--patch-materialize", "--ref", "heads/tool"],
    );
    assert_eq!(mode(&repo, "a.txt"), 0o750);
    assert_eq!(mode(&repo, "b.txt"), 0o600);
    assert_eq!(mode(&repo, "g.txt"), 0o755);
    let _ = std::fs::remove_dir_all(repo);
}

/// The producers write through them too: a `merge` into the current branch rewrites `a.txt` (it is `tool`'s) and leaves `b.txt`.
/// Perturb: the same two controls, in the producers' writer.
#[test]
fn a_merge_keeps_the_bits_of_a_file_it_writes_or_leaves() {
    let Fixture { repo, base } = fixture("v064s2i-merge");
    set_mode(&repo, "a.txt", 0o640);
    set_mode(&repo, "b.txt", 0o600);
    merge(&repo, "heads/tool", &base);
    assert_eq!(mode(&repo, "a.txt"), 0o750);
    assert_eq!(mode(&repo, "b.txt"), 0o600);
    assert_eq!(mode(&repo, "g.txt"), 0o755);
    let _ = std::fs::remove_dir_all(repo);
}

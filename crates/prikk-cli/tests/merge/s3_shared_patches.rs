//! 0.69.0 Series 3 (M1): **a patch both branches hold since the baseline is part of the baseline the proof starts from, applied once** -- the kinds of operation that give the same patch id when authored twice (an edit,
//! a permission change, a delete, a binary replacement; a create and a move do not, and say so),
//! each authored independently on two branches cut from one block (the same change, the same message, so the same patch id), with one change of its own on each side:
//! the left holds the shared patch and then its own, the right its own and then the shared one (two orders). The merge goes through, says how many patches are shared, adopts
//! the right's own patch only, and writes each file once with the shared change applied once. `verify` is clean. (The criss-cross histories are
//! `s2_a_merge_finds_its_own_base`.)

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        )
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(args)
        .output()
        .unwrap()
}

fn ok(repo: &Path, args: &[&str]) -> Output {
    let out = run(repo, args);
    support::ok(&out, &args.join(" "));
    out
}

fn out_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn seal(repo: &Path, message: &str) {
    ok(repo, &["commit", "--from-worktree", "-m", message]);
    ok(repo, &["seal", "--allow-no-audit"]);
}

/// One case: `shared` is run in the worktree of each branch (the same change); the file `<side>.txt` is each side's own.
fn case(tag: &str, shared: impl Fn(&Path), check: impl Fn(&Path)) {
    case_with(tag, true, shared, check);
}

/// `expect_shared` false: the change authored twice is two patches (a file created again is a node minted again; a file moved in the worktree is read as a delete and a create),
/// so there is no shared patch and the plan says none.
fn case_with(tag: &str, expect_shared: bool, shared: impl Fn(&Path), check: impl Fn(&Path)) {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    std::fs::write(repo.join("t.txt"), "one\ntwo\nthree\nfour\nfive\n").unwrap();
    std::fs::write(repo.join("e.sh"), "echo\n").unwrap();
    std::fs::write(repo.join("m.txt"), "move me\n").unwrap();
    std::fs::write(repo.join("d.txt"), "delete me\n").unwrap();
    std::fs::write(repo.join("b.bin"), b"\xff\xfe\x00\x01").unwrap();
    seal(&repo, "base");
    for name in ["left", "right"] {
        ok(
            &repo,
            &[
                "branch",
                "create",
                &format!("heads/{name}"),
                "--from",
                "heads/main",
            ],
        );
    }
    ok(&repo, &["branch", "switch", "heads/left"]);
    shared(&repo);
    seal(&repo, "shared");
    std::fs::write(repo.join("left.txt"), "left's own\n").unwrap();
    seal(&repo, "left's own");
    ok(&repo, &["branch", "switch", "heads/right"]);
    std::fs::write(repo.join("right.txt"), "right's own\n").unwrap();
    seal(&repo, "right's own");
    shared(&repo);
    seal(&repo, "shared");
    ok(&repo, &["branch", "switch", "heads/left"]);

    let plan = run(
        &repo,
        &[
            "merge-plan",
            "--left-ref",
            "heads/left",
            "--right-ref",
            "heads/right",
        ],
    );
    let plan = format!("{}{}", out_of(&plan), String::from_utf8_lossy(&plan.stderr));
    if !expect_shared {
        assert!(!plan.contains("shared patches:"), "{plan}");
        let _ = std::fs::remove_dir_all(&repo);
        return;
    }
    assert!(
        plan.contains("shared patches: 1, held by both branches since the baseline")
            && plan.contains("action: review the evidence, then run 'prikk merge' to execute"),
        "{plan}"
    );
    let merged = run(
        &repo,
        &[
            "merge",
            "--allow-no-audit",
            "--into",
            "heads/left",
            "--from",
            "heads/right",
        ],
    );
    support::ok(&merged, "merge");
    let said = out_of(&merged);
    assert!(
        said.contains("adopted patches: 1\n")
            && said.contains("shared patches: 1, held by both branches since the baseline"),
        "{said}"
    );
    let verify = out_of(&ok(&repo, &["verify"]));
    assert!(verify.contains("merge-baseline divergences: 0"), "{verify}");
    let out: PathBuf = support::unique_repo(&format!("{tag}-out")).join("x");
    ok(
        &repo,
        &["extract", "--ref", "heads/left", out.to_str().unwrap()],
    );
    assert_eq!(
        std::fs::read(out.join("left.txt")).unwrap(),
        b"left's own\n"
    );
    assert_eq!(
        std::fs::read(out.join("right.txt")).unwrap(),
        b"right's own\n"
    );
    check(&out);
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_shared_text_edit_is_applied_once() {
    case(
        "s3-shared-edit",
        |repo| std::fs::write(repo.join("t.txt"), "ONE\ntwo\nthree\nfour\nfive\n").unwrap(),
        |out| {
            assert_eq!(
                std::fs::read(out.join("t.txt")).unwrap(),
                b"ONE\ntwo\nthree\nfour\nfive\n"
            )
        },
    );
}

#[cfg(unix)]
#[test]
fn a_shared_permission_change_is_applied_once() {
    use std::os::unix::fs::PermissionsExt;
    case(
        "s3-shared-exec",
        |repo| {
            std::fs::set_permissions(repo.join("e.sh"), std::fs::Permissions::from_mode(0o755))
                .unwrap()
        },
        |out| {
            assert_eq!(
                std::fs::metadata(out.join("e.sh"))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o755
            )
        },
    );
}

/// A file moved in the worktree is read by `commit --from-worktree` as a delete and a create (a node minted again), so the same move made twice is two patches: no shared patch.
/// A shared rename (`RenamePath`) arises only by a merge adopting it, which the criss-cross histories of `s2_a_merge_finds_its_own_base` and the sweep of the report cover.
#[test]
fn a_move_made_twice_is_two_patches() {
    case_with(
        "s3-shared-mv",
        false,
        |repo| std::fs::rename(repo.join("m.txt"), repo.join("m2.txt")).unwrap(),
        |_| {},
    );
}

#[test]
fn a_shared_delete_is_applied_once() {
    case(
        "s3-shared-del",
        |repo| std::fs::remove_file(repo.join("d.txt")).unwrap(),
        |out| assert!(!out.join("d.txt").exists()),
    );
}

#[test]
fn a_shared_binary_replacement_is_applied_once() {
    case(
        "s3-shared-bin",
        |repo| std::fs::write(repo.join("b.bin"), b"\xff\xfe\x00\x02").unwrap(),
        |out| {
            assert_eq!(
                std::fs::read(out.join("b.bin")).unwrap(),
                b"\xff\xfe\x00\x02"
            )
        },
    );
}

/// A file created again is a node minted again: the same create made twice is two patches, no shared patch (and two files at one path, a conflict as ever).
#[test]
fn a_create_made_twice_is_two_patches() {
    case_with(
        "s3-shared-new",
        false,
        |repo| std::fs::write(repo.join("new.txt"), "made twice\n").unwrap(),
        |_| {},
    );
}

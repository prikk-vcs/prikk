//! 0.61.0 Series 3 part 4, rewritten by 0.69.0 Series 1c: **the way on after `retire --at` an earlier point**, run end to end to `verify` 0.
//!
//! After `retire --at <ref>=<block>` a ref whose history passes through an object K signed after the point fails `verify` **for good**: the object stays in that ref's
//! history, and nothing re-signs history. The way on is **in place** (0.69.0; the sound-copy sequence of 0.61.0 is gone), and this test **runs the exact commands the finding names**:
//!
//! 1. `prikk branch create heads/<new> --from <the point's block>`, under an adopted key;
//! 2. `prikk branch close <ref>` for each ref the plan and `verify` name;
//! 3. `prikk diff --from <the point's block> --to <the old tip>` shows what came after the point, and **the user commits on the new branch only what they trust**.
//!
//! **A thief's change, made only in a stopped block, is absent from the new branch** after the way on unless the user commits it (`the_thiefs_change_is_not_on_the_new_branch…`); and **no
//! sentence advises copying the old tip's files** (`extract` of the old tip).
//!
//! **The refusal of a command that meets the object names the way on too**: `prikk merge` of a block K signed after the point refuses, and says so.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;
use crate::support::json::parse;

const K: &str = support::MAINTAINER_KEY_ID;

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn key_hex(seed: u8) -> String {
    support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
}

/// A command run as the `ops` maintainer (adopted, never retired) and the fixed author.
fn as_ops(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", "ops")
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&[0x22; 32])),
        )
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        )
        .args(args)
        .output()
        .unwrap()
}

fn blocks(repo: &Path) -> Vec<String> {
    let log = support::prikk(repo)
        .args(["log", "--ref", "heads/main", "--format", "json"])
        .output()
        .unwrap();
    parse(&String::from_utf8_lossy(&log.stdout))
        .get("blocks")
        .as_array()
        .iter()
        .map(|block| block.get("block_id").as_str().to_string())
        .collect()
}

/// Three blocks signed by K, `ops` adopted, K retired at the first block. Returns the repository and its blocks, newest first.
fn damaged(tag: &str) -> (PathBuf, Vec<String>) {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
    support::generation(&repo, "heads/main", "b.txt", b"b\n", "two");
    support::generation(&repo, "heads/main", "c.txt", b"c\n", "three");
    support::ok(
        &support::prikk(&repo)
            .args([
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "ops",
                "--public-key",
                &key_hex(0x22),
            ])
            .output()
            .unwrap(),
        "adopt ops",
    );
    let log = blocks(&repo);
    support::ok(
        &support::prikk(&repo)
            .args([
                "trust",
                "maintainer",
                "retire",
                "--key-id",
                K,
                "--at",
                &format!("heads/main={}", log[2]),
            ])
            .output()
            .unwrap(),
        "retire at the first block",
    );
    (repo, log)
}

/// **The way on the finding names, in place, run to `verify` 0.** The thief's change (`c.txt`, in the stopped block only) is on the old tip and not on the new branch.
#[test]
fn the_way_on_in_place_reaches_verify_0_and_the_thiefs_change_is_not_on_the_new_branch() {
    let (repo, log) = damaged("s1c-way-on");
    let point = log[2].clone();
    // The repository does not verify, and says what to do: the way on in place, and nothing that copies the old tip.
    let broken = support::prikk(&repo).arg("verify").output().unwrap();
    assert_eq!(broken.status.code(), Some(1), "{}", text(&broken));
    let said = text(&broken);
    for step in [
        "prikk branch create heads/<new> --from <point block>",
        "prikk branch close <ref>",
        "prikk diff --from <point block> --to <old tip>",
    ] {
        assert!(said.contains(step), "the way on names `{step}`: {said}");
    }
    for banned in [
        "sound-copy",
        "prikk extract",
        "bundle export",
        "bundle import",
    ] {
        assert!(!said.contains(banned), "no `{banned}`: {said}");
    }
    // 1. A new branch at the point's block, under an adopted key.
    support::ok(
        &as_ops(&repo, &["branch", "create", "heads/new", "--from", &point]),
        "1. branch create heads/new --from <the point's block>",
    );
    // 2. The stopped ref is closed.
    support::ok(
        &as_ops(&repo, &["branch", "close", "heads/main"]),
        "2. branch close heads/main",
    );
    // 3. What came after the point is read: the diff shows the thief's files, and nothing was copied.
    let diff = support::prikk(&repo)
        .args(["diff", "--from", &point, "--to", &log[0]])
        .output()
        .unwrap();
    support::ok(&diff, "3. diff --from <point> --to <old tip>");
    for after_the_point in ["b.txt", "c.txt"] {
        assert!(text(&diff).contains(after_the_point), "{}", text(&diff));
    }
    // Now `verify` agrees: the stopped work is only reached by a closed branch, which `verify` sets aside.
    let after = support::prikk(&repo).arg("verify").output().unwrap();
    assert_eq!(after.status.code(), Some(0), "{}", text(&after));
    // The new branch holds what the point holds, and not the stopped block's change.
    let files = support::unique_repo("s1c-way-on-files");
    std::fs::remove_dir_all(&files).unwrap();
    support::ok(
        &support::prikk(&repo)
            .args(["extract", "--ref", "heads/new", files.to_str().unwrap()])
            .output()
            .unwrap(),
        "extract the new branch",
    );
    assert!(
        files.join("a.txt").exists(),
        "what the point holds is there"
    );
    for thief in ["b.txt", "c.txt"] {
        assert!(
            !files.join(thief).exists(),
            "the stopped block's {thief} is not on the new branch unless it is committed"
        );
    }
    // The user commits only what they trust: b.txt, read in the diff. c.txt stays out.
    std::fs::write(repo.join("b.txt"), b"b\n").unwrap();
    support::ok(
        &as_ops(&repo, &["branch", "switch", "heads/new"]),
        "switch to the new branch",
    );
    std::fs::write(repo.join("b.txt"), b"b\n").unwrap();
    support::ok(
        &as_ops(
            &repo,
            &["commit", "--ref", "heads/new", "-m", "b, read in the diff"],
        ),
        "commit what is trusted",
    );
    support::ok(
        &as_ops(&repo, &["seal", "--allow-no-audit", "--ref", "heads/new"]),
        "seal under an adopted key",
    );
    let done = support::prikk(&repo).arg("verify").output().unwrap();
    assert_eq!(done.status.code(), Some(0), "{}", text(&done));
    let files = support::unique_repo("s1c-way-on-files-2");
    std::fs::remove_dir_all(&files).unwrap();
    support::ok(
        &support::prikk(&repo)
            .args(["extract", "--ref", "heads/new", files.to_str().unwrap()])
            .output()
            .unwrap(),
        "extract the new branch again",
    );
    assert!(files.join("b.txt").exists(), "committed on purpose");
    assert!(
        !files.join("c.txt").exists(),
        "never committed: the thief's change stays out"
    );
}

/// A copy of the repository at `from`, as a second repository that starts from the same history.
fn copy_repository(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_repository(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// **The refusal of a command that meets the object names the way on too**: `merge` will not adopt a received block K signed after the point (a received ref's
/// blocks were never gated on entry, so the merge gates them: DC-85 §3A.1), and says why and what to do.
#[test]
fn a_merge_that_meets_the_object_names_the_way_on() {
    let a = support::unique_repo("s3p4-merge-a");
    support::init(&a);
    support::generation(&a, "heads/main", "a.txt", b"a\n", "a one");
    let genesis = blocks(&a)[0].clone();
    let b = support::unique_repo("s3p4-merge-b");
    std::fs::remove_dir_all(&b).unwrap();
    copy_repository(&a, &b);
    support::generation(&b, "heads/main", "b.txt", b"from b\n", "b one");
    let bundle = b.join("b.bundle");
    support::ok(
        &support::prikk(&b)
            .args([
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                bundle.to_str().unwrap(),
            ])
            .output()
            .unwrap(),
        "export",
    );
    support::ok(
        &support::prikk(&a)
            .args([
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "ops",
                "--public-key",
                &key_hex(0x22),
            ])
            .output()
            .unwrap(),
        "adopt ops",
    );
    support::ok(
        &support::prikk(&a)
            .args(["bundle", "import", "--input", bundle.to_str().unwrap()])
            .output()
            .unwrap(),
        "import",
    );
    support::ok(
        &support::prikk(&a)
            .args(["trust", "maintainer", "retire", "--key-id", K])
            .output()
            .unwrap(),
        "retire K at A's own tips",
    );
    let merged = as_ops(
        &a,
        &[
            "merge",
            "--allow-no-audit",
            "--baseline-block",
            &genesis,
            "--into",
            "heads/main",
            "--from",
            "remotes/heads/main",
        ],
    );
    assert_eq!(merged.status.code(), Some(1), "{}", text(&merged));
    let said = text(&merged);
    assert!(
        said.contains("PRIKK-TRUST-SIGNED-AFTER-RETIREMENT"),
        "{said}"
    );
    assert!(said.contains("the way on is in place"), "{said}");
    assert!(
        said.contains("prikk branch create heads/<new> --from <point block>"),
        "{said}"
    );
    assert!(!said.contains("sound-copy sequence"), "{said}");
}

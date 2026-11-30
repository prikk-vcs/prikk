//! 0.61.0 Series 3 part 4, through the compiled binary: **the way out after `retire --at` an earlier point**, run end to end to `verify` 0.
//!
//! After `retire --at <ref>=<block>` a ref whose history passes through an object K signed after the point fails `verify` **for good**: the object stays in that ref's
//! history, and nothing re-signs history. The way out is **the sound-copy sequence from the point**, and this test **runs the exact commands the finding names**:
//!
//! 1. in the repository, `prikk branch create heads/sound --from <the point's block>` (published under an adopted key);
//! 2. `prikk bundle export --ref heads/sound --output sound.bundle`;
//! 3. in a new directory: `prikk init`, `prikk trust maintainer add` for the retired key (its history up to the point must be adopted to import) and for an adopted
//!    key, `prikk bundle import --input sound.bundle --adopt`, then `prikk trust maintainer retire --key-id <the retired key>` so it counts up to what the copy holds
//!    and no further;
//! 4. the later work, re-authored under an adopted key: `prikk extract --ref <the old tip> <dir>` in the repository, the files copied into the new worktree after
//!    `prikk branch switch heads/sound`, then `prikk commit` and `prikk seal`.
//!
//! **The refusal of a command that meets the object names the same sequence**: `prikk merge` of a block K signed after the point refuses, and says so.
//!
//! **Red controls** (`.git-exclude/logs/0.61.0-series-3/red-control-part4-*.log`): the finding's way out without the sequence; the merge refusal without it.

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

/// **The way out the finding names, run to `verify` 0.**
#[test]
fn the_sound_copy_sequence_reaches_verify_0() {
    let (repo, log) = damaged("s3p4-sequence");
    let point = log[2].clone();
    // The repository does not verify, and says what to do.
    let broken = support::prikk(&repo).arg("verify").output().unwrap();
    assert_eq!(broken.status.code(), Some(1), "{}", text(&broken));
    let said = text(&broken);
    for step in [
        "prikk branch create heads/sound --from <point block>",
        "prikk bundle export --ref heads/sound --output sound.bundle",
        "prikk bundle import --input sound.bundle --adopt",
        "prikk trust maintainer retire --key-id",
        "prikk extract --ref",
        "prikk commit",
        "prikk seal",
    ] {
        assert!(said.contains(step), "the way out names `{step}`: {said}");
    }
    // 1. A branch at the point's block, under an adopted key.
    support::ok(
        &as_ops(
            &repo,
            &["branch", "create", "heads/sound", "--from", &point],
        ),
        "1. branch create heads/sound --from <the point's block>",
    );
    // 2. Its history, as a bundle.
    let bundle = repo.join("sound.bundle");
    support::ok(
        &as_ops(
            &repo,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/sound",
                "--output",
                bundle.to_str().unwrap(),
            ],
        ),
        "2. bundle export",
    );
    // The old tip's files, for the re-authoring.
    let old_files = support::unique_repo("s3p4-sequence-files");
    std::fs::remove_dir_all(&old_files).unwrap();
    support::ok(
        &support::prikk(&repo)
            .args(["extract", "--ref", &log[0], old_files.to_str().unwrap()])
            .output()
            .unwrap(),
        "4. extract the old tip",
    );
    // 3. A new repository from the history up to the point.
    let copy = support::unique_repo("s3p4-sequence-copy");
    support::init(&copy);
    for (id, public) in [
        (K, support::maintainer_public_key_hex()),
        ("ops", key_hex(0x22)),
    ] {
        support::ok(
            &support::prikk(&copy)
                .args([
                    "trust",
                    "maintainer",
                    "add",
                    "--key-id",
                    id,
                    "--public-key",
                    &public,
                ])
                .output()
                .unwrap(),
            "3. adopt a key in the new repository",
        );
    }
    support::ok(
        &as_ops(
            &copy,
            &[
                "bundle",
                "import",
                "--input",
                bundle.to_str().unwrap(),
                "--adopt",
            ],
        ),
        "3. bundle import --adopt",
    );
    support::ok(
        &support::prikk(&copy)
            .args(["trust", "maintainer", "retire", "--key-id", K])
            .output()
            .unwrap(),
        "3. retire the compromised key at what the copy holds",
    );
    let copy_ok = support::prikk(&copy).arg("verify").output().unwrap();
    assert_eq!(
        copy_ok.status.code(),
        Some(0),
        "the history up to the point: {}",
        text(&copy_ok)
    );
    // 4. The later work, re-authored under an adopted key.
    support::ok(
        &as_ops(&copy, &["branch", "switch", "heads/sound"]),
        "4. branch switch heads/sound",
    );
    for name in ["a.txt", "b.txt", "c.txt"] {
        std::fs::copy(old_files.join(name), copy.join(name)).unwrap();
    }
    support::ok(
        &as_ops(
            &copy,
            &[
                "commit",
                "--ref",
                "heads/sound",
                "-m",
                "the work after the point, re-authored",
            ],
        ),
        "4. commit",
    );
    support::ok(
        &as_ops(&copy, &["seal", "--allow-no-audit", "--ref", "heads/sound"]),
        "4. seal under an adopted key",
    );
    let done = support::prikk(&copy).arg("verify").output().unwrap();
    assert_eq!(
        done.status.code(),
        Some(0),
        "verify 0 at the end: {}",
        text(&done)
    );
    // The copy holds the old tip's files.
    for name in ["a.txt", "b.txt", "c.txt"] {
        assert_eq!(
            std::fs::read(copy.join(name)).unwrap(),
            std::fs::read(old_files.join(name)).unwrap()
        );
    }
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

/// **The refusal of a command that meets the object names the sequence too**: `merge` will not adopt a received block K signed after the point (a received ref's
/// blocks were never gated on entry, so the merge gates them: DC-85 §3A.1), and says why and what to do.
#[test]
fn a_merge_that_meets_the_object_names_the_sequence() {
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
    assert!(said.contains("sound-copy sequence"), "{said}");
    assert!(
        said.contains("prikk bundle import --input sound.bundle --adopt"),
        "{said}"
    );
}

//! 0.67.0 Series 1 N2 (the external architect's reply 083 §3): **`trust maintainer remove` reads the ref log once, however many refs there are.**
//!
//! Its plan (`trust_retirement::plan::plan_departure`, shared by `remove`, `remove --plan-only` and `retire --plan-only`) judged each ref's
//! log records, and read and decoded the whole log container once per ref to find them: 1.98 s at 2,000 tags on 0.66.0 (0.01 s on 0.65.0).
//! Now the log is read once and its records are shared out by ref.
//!
//! **The measure is structural:** `PRIKK_TEST_COUNT_REF_LOG_READS` (a `test-support` hook, in no shipped build) counts each whole read of the
//! ref log container, and `PRIKK_TEST_COUNT_OBJECT_SNAPSHOTS` each object snapshot opened. The same commands over 5 tags and over 30 count the
//! same. `retire`'s point (every local ref's tip) read each ref's pointer and opened the object index once per ref too.
//!
//! **Red controls** (the report): the plan reading each ref's log by itself again; the point reading each ref's tip by itself again.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

fn key_hex(seed: u8) -> String {
    support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
}

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

/// A repository with one block, `first` adopted beside the maintainer, and `tags` tags at the block.
fn with_tags(tag: &str, tags: usize) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "first",
                "--public-key",
                &key_hex(0x11),
            ],
        ),
        "add first",
    );
    for n in 0..tags {
        support::ok(
            &support::prikk(&repo)
                .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
                .env(
                    "PRIKK_MAINTAINER_SEED_FILE",
                    support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
                )
                .args([
                    "tag",
                    "create",
                    &format!("tags/t{n}"),
                    "--target",
                    "heads/main",
                ])
                .output()
                .unwrap(),
            "tag create",
        );
    }
    repo
}

/// How many times `args` passes the counting hook `var`.
fn counted(repo: &Path, var: &str, args: &[&str]) -> usize {
    let count = std::env::temp_dir().join(format!("v067a-count-{}", support::unique_suffix()));
    let output = support::prikk(repo)
        .env(var, &count)
        .args(args)
        .output()
        .unwrap();
    support::ok(&output, &args.join(" "));
    let reads = std::fs::read_to_string(&count)
        .unwrap_or_default()
        .lines()
        .count();
    let _ = std::fs::remove_file(&count);
    reads
}

/// The plan, and `retire`'s point (every local ref's tip): neither the ref log nor the object index is read once per ref.
#[test]
fn a_plan_reads_the_log_and_the_index_as_often_over_thirty_tags_as_over_five() {
    let few = with_tags("v067a-n2-few", 5);
    let many = with_tags("v067a-n2-many", 30);
    let mut wrong = Vec::new();
    for (var, what) in [
        ("PRIKK_TEST_COUNT_REF_LOG_READS", "read the ref log"),
        (
            "PRIKK_TEST_COUNT_OBJECT_SNAPSHOTS",
            "opened the object index",
        ),
    ] {
        for args in [
            &[
                "trust",
                "maintainer",
                "remove",
                "--key-id",
                "first",
                "--plan-only",
            ][..],
            &[
                "trust",
                "maintainer",
                "retire",
                "--key-id",
                "first",
                "--plan-only",
            ][..],
        ] {
            let over_few = counted(&few, var, args);
            let over_many = counted(&many, var, args);
            // The hook counts: a count of nought would hold for any build.
            assert!(
                over_few > 0,
                "`{}` was not counted by {var}",
                args.join(" ")
            );
            if over_few != over_many {
                wrong.push(format!(
                    "`{}` {what} {over_few} time(s) over 5 tags and {over_many} over 30",
                    args.join(" ")
                ));
            }
        }
    }
    // `remove` itself runs the plan: counted once, as it writes.
    let args = ["trust", "maintainer", "remove", "--key-id", "first"];
    let removed_few = counted(&few, "PRIKK_TEST_COUNT_REF_LOG_READS", &args);
    let removed_many = counted(&many, "PRIKK_TEST_COUNT_REF_LOG_READS", &args);
    if removed_few != removed_many {
        wrong.push(format!(
            "`remove` read the ref log {removed_few} time(s) over 5 tags and {removed_many} over 30"
        ));
    }
    assert!(
        wrong.is_empty(),
        "a read for each ref:\n{}",
        wrong.join("\n")
    );
}

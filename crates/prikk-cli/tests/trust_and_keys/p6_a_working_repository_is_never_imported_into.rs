//! 0.61.0 release prep P6 item 1 (external review 064, finding 1), through the compiled binary: **`trust import` resumes only an import this file started.**
//!
//! The reproduction as written: repository B (history sealed, a one-record chain) is a copy of A; A then adds a second key and runs `trust export`; **`trust import` of that file
//! into B must be refused as `trust-record-exists`, with `.prikk` byte for byte unchanged** (before P6 it printed *"completed a partial import of this same file"* and adopted
//! the second key: B's record was a prefix of the file's, which is true of every repository a file was exported from, at an earlier state).
//!
//! * The import writes a journal before its first write and removes it after its last, naming the hash of the file; **a rerun resumes only when the journal names this file.**
//! * Without it, a repository that holds a record refuses; with a journal of another file, it refuses; a repository that holds **exactly** this file's record is a repeat and
//!   writes nothing (exit 0).
//! * The journal is the import's own: no other command reads it.
//!
//! **Red control** (`.git-exclude/logs/release-0.61.0-prep-P6/red-control-p6-1-*.log`): resuming without the journal.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::support;
use crate::support::json::parse;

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

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_SEED_FILE", "/definitely/not/a/seed")
        .env("PRIKK_MAINTAINER_KEY_ID", "nobody")
        .args(args)
        .output()
        .unwrap()
}

fn add(repo: &Path, id: &str, seed: u8) {
    support::ok(
        &run(
            repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                id,
                "--public-key",
                &key_hex(seed),
            ],
        ),
        "add",
    );
}

fn copy_of(repo: &Path, tag: &str) -> PathBuf {
    let dir = support::unique_repo(tag);
    let target = dir.join("copy");
    let status = Command::new("cp")
        .arg("-a")
        .arg(repo)
        .arg(&target)
        .status()
        .unwrap();
    assert!(status.success());
    target
}

fn import(repo: &Path, file: &Path) -> Output {
    run(
        repo,
        &[
            "trust",
            "import",
            file.to_str().unwrap(),
            "--format",
            "json",
        ],
    )
}

fn refusal_id(output: &Output) -> String {
    assert_eq!(output.status.code(), Some(1), "{}", text(output));
    parse(&String::from_utf8_lossy(&output.stdout))
        .get("refusal")
        .as_str()
        .to_string()
}

fn adopted(repo: &Path) -> String {
    let listed = run(repo, &["trust", "maintainer", "list", "--format", "json"]);
    parse(&String::from_utf8_lossy(&listed.stdout))
        .get("keys")
        .as_array()
        .iter()
        .map(|key| key.get("key_id").as_str().to_string())
        .collect::<Vec<_>>()
        .join(",")
}

/// **The finding as written.**
#[test]
fn a_working_repository_whose_record_is_a_prefix_of_the_files_refuses() {
    let a = support::unique_repo("p6-a");
    support::init(&a);
    support::generation(&a, "heads/main", "a.txt", b"a\n", "genesis");
    let b = copy_of(&a, "p6-b");
    add(&a, "second", 0x22);
    let file = support::unique_repo("p6-out").join("record.trust");
    support::ok(
        &run(&a, &["trust", "export", file.to_str().unwrap()]),
        "export",
    );
    let before = support::store_bytes(&b);
    let before_keys = adopted(&b);
    let refused = import(&b, &file);
    assert_eq!(
        refusal_id(&refused),
        "trust-record-exists",
        "{}",
        text(&refused)
    );
    assert!(
        !text(&refused).contains("completed a partial import"),
        "{}",
        text(&refused)
    );
    assert!(
        support::store_bytes(&b) == before,
        "`.prikk` is byte for byte unchanged"
    );
    assert_eq!(adopted(&b), before_keys, "no key was adopted");
    assert!(
        !adopted(&b).contains("second"),
        "the second key is not adopted in B"
    );
    assert!(
        !b.join(".prikk/trust/import.journal").exists(),
        "a refusal writes no journal"
    );
}

/// **A prefix of every length, without a journal, refuses; a journal of another file refuses; a repeat of a finished import is a no-op.**
#[test]
fn only_the_journal_of_this_file_resumes() {
    let a = support::unique_repo("p6-a2");
    support::init(&a);
    support::generation(&a, "heads/main", "a.txt", b"a\n", "genesis");
    let mut copies = vec![copy_of(&a, "p6-c0")];
    for (id, seed) in [("second", 0x22), ("third", 0x33)] {
        add(&a, id, seed);
        copies.push(copy_of(&a, &format!("p6-c-{id}")));
    }
    let file = support::unique_repo("p6-out2").join("record.trust");
    support::ok(
        &run(&a, &["trust", "export", file.to_str().unwrap()]),
        "export",
    );
    // Every earlier state refuses (the last copy holds exactly the file's record: a repeat).
    for earlier in &copies[..copies.len() - 1] {
        let before = support::store_bytes(earlier);
        assert_eq!(refusal_id(&import(earlier, &file)), "trust-record-exists");
        assert!(support::store_bytes(earlier) == before);
    }
    let same = copies.last().unwrap();
    let before = support::store_bytes(same);
    let repeated = import(same, &file);
    support::ok(
        &repeated,
        "a repository that holds exactly this file's record",
    );
    assert!(
        !parse(&String::from_utf8_lossy(&repeated.stdout))
            .get("imported")
            .as_bool(),
        "it wrote nothing"
    );
    assert!(support::store_bytes(same) == before);
    // A journal of ANOTHER file over an earlier state refuses, and is left as it was.
    let held = &copies[0];
    std::fs::write(
        held.join(".prikk/trust/import.journal"),
        format!("prikk-trust-import-journal-v1\n{}\n", "ab".repeat(32)),
    )
    .unwrap();
    let before = support::store_bytes(held);
    assert_eq!(refusal_id(&import(held, &file)), "trust-record-exists");
    assert!(support::store_bytes(held) == before);
    // A journal that does not read refuses too.
    std::fs::write(held.join(".prikk/trust/import.journal"), b"garbage").unwrap();
    assert_eq!(refusal_id(&import(held, &file)), "trust-record-exists");
}

//! 0.68.0 Series 3b C (review of Series 3, finding 3): **`trust export` between two appends of one trust change**, the case probe57 cannot reach because its key is already bound.
//!
//! Every trust writer appends the key container, then the policy snapshot, then the chain records; `TrustInput::read` reads the policy, then the chain, then the keys
//! (`trust_chain/derive.rs`, held by `test_gates/trust_chain_members_gate.rs`). So a reader that comes between two appends of a writer sees **keys newer than its policy**, and
//! never a policy that names a key the keys do not hold. This file makes those states with a pause in the writer (`test-support` hooks, in no shipped build):
//!
//! * **Format 8, `add` of a NEW key stopped after the key append** (`PRIKK_TEST_PAUSE_AFTER_TRUST_KEY_APPEND`): the key is bound and the policy does not hold it. The export gives exit 0; its
//!   file is the state before the change plus a key that is bound and not adopted; `trust import` of the file into a fresh repository succeeds, and `verify` there is `0`.
//! * **Format 10, `add` stopped after the chain append** (`PRIKK_TEST_PAUSE_AFTER_CHAIN_APPEND`, before the witness and the anchor): a format-9 or later `add` writes no key container entry (the
//!   chain record carries the key), so the state above does not exist there; the state it has is the chain one record ahead of its witness and anchor, which the derivation accepts
//!   (a kill leaves it). The export gives exit 0, its file holds the record, and the import into a fresh format-10 repository succeeds and `verify` is `0`.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Child, Output, Stdio};
use std::time::{Duration, Instant};

use crate::support;
use crate::support::json::{Value, parse};

fn key_hex(seed: u8) -> String {
    support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
}

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn add_args(id: &str, seed: u8) -> Vec<String> {
    ["trust", "maintainer", "add", "--key-id", id, "--public-key"]
        .iter()
        .map(|part| (*part).to_string())
        .chain([key_hex(seed)])
        .collect()
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn the_repository(tag: &str, format: Option<u8>) -> PathBuf {
    let repo = support::unique_repo(tag);
    match format {
        Some(number) => support::init_at_format(&repo, number),
        None => support::init(&repo),
    }
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    let args = add_args("first", 0x11);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    support::ok(&run(&repo, &args), "add first");
    repo
}

fn adopted_ids(repo: &Path) -> Vec<String> {
    let listed = run(repo, &["trust", "maintainer", "list", "--format", "json"]);
    assert_eq!(listed.status.code(), Some(0), "{}", said(&listed));
    let doc: Value = parse(&String::from_utf8_lossy(&listed.stdout));
    doc.get("keys")
        .as_array()
        .iter()
        .map(|key| key.get("key_id").as_str().to_string())
        .collect()
}

/// `add --key-id late` stopped at `pause`, with `PRIKK_TEST_PAUSE_*` set; `during` runs while it waits; then it is released and must succeed.
fn with_a_writer_paused<T>(repo: &Path, pause: &str, during: impl FnOnce() -> T) -> T {
    let go = std::env::temp_dir().join(format!("s3bc-go-{}", support::unique_suffix()));
    let mut waiting = go.clone().into_os_string();
    waiting.push(".waiting");
    let waiting = PathBuf::from(waiting);
    let args = add_args("late", 0x33);
    let child: Child = support::prikk(repo)
        .env(pause, &go)
        .args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while !waiting.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the writer never reached its pause ({pause})"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let result = during();
    std::fs::write(&go, b"go").unwrap();
    let output = child.wait_with_output().unwrap();
    support::ok(&output, "the paused `add` finishes");
    let _ = std::fs::remove_file(&go);
    let _ = std::fs::remove_file(&waiting);
    result
}

fn import_into_a_fresh_repository(file: &Path, format: Option<u8>, tag: &str) -> PathBuf {
    let stage = support::unique_repo(tag);
    match format {
        Some(number) => support::init_at_format(&stage, number),
        None => support::init(&stage),
    }
    let imported = run(&stage, &["trust", "import", file.to_str().unwrap()]);
    support::ok(&imported, "import into a fresh repository");
    let verified = run(&stage, &["verify"]);
    assert_eq!(verified.status.code(), Some(0), "{}", said(&verified));
    stage
}

/// Format 8: the key is bound, the policy does not hold it.
#[test]
fn format_8_export_between_the_key_append_and_the_policy_append() {
    let repo = the_repository("s3bc-f8", Some(8));
    let before_file = repo.join("before.trust");
    support::ok(
        &run(&repo, &["trust", "export", before_file.to_str().unwrap()]),
        "export before",
    );
    let before = std::fs::read(&before_file).unwrap();
    let adopted_before = adopted_ids(&repo);
    let between_file = repo.join("between.trust");
    let (output, between_ids) =
        with_a_writer_paused(&repo, "PRIKK_TEST_PAUSE_AFTER_TRUST_KEY_APPEND", || {
            let output = run(&repo, &["trust", "export", between_file.to_str().unwrap()]);
            (output, adopted_ids(&repo))
        });
    assert_eq!(
        output.status.code(),
        Some(0),
        "a sound repository is exported between a writer's two appends: {}",
        said(&output)
    );
    assert_eq!(
        between_ids, adopted_before,
        "between the appends the key is bound and not adopted"
    );
    let between = std::fs::read(&between_file).unwrap();
    assert_ne!(
        between, before,
        "the file holds the key that is bound (it is the before state plus that key)"
    );
    // The file is the before state plus the bound key: its text says the id once more, and nothing of the adoption.
    let (before_text, between_text) = (
        String::from_utf8_lossy(&before).into_owned(),
        String::from_utf8_lossy(&between).into_owned(),
    );
    assert!(
        between_text.contains("late") && !before_text.contains("late"),
        "the bound key is in the file and was not before"
    );
    let stage = import_into_a_fresh_repository(&between_file, Some(8), "s3bc-f8-stage");
    assert_eq!(
        adopted_ids(&stage),
        adopted_before,
        "the stage adopts what the source adopted before the change, and the bound key stays unadopted"
    );
    // The bound key is bound: it can still be adopted with its own key, and with no other.
    let args = add_args("late", 0x33);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    support::ok(&run(&stage, &args), "adopt the bound key with its own key");
    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_dir_all(&stage);
}

/// Format 10: the chain is one record ahead of its witness and anchor.
#[test]
fn format_10_export_between_the_chain_append_and_the_witness_append() {
    let repo = the_repository("s3bc-f10", None);
    let between_file = repo.join("between.trust");
    let output = with_a_writer_paused(&repo, "PRIKK_TEST_PAUSE_AFTER_CHAIN_APPEND", || {
        run(&repo, &["trust", "export", between_file.to_str().unwrap()])
    });
    assert_eq!(
        output.status.code(),
        Some(0),
        "a sound repository is exported between the chain's append and its witness's: {}",
        said(&output)
    );
    let stage = import_into_a_fresh_repository(&between_file, None, "s3bc-f10-stage");
    assert_eq!(
        adopted_ids(&stage),
        adopted_ids(&repo),
        "the stage holds the record the export read, which the finished `add` made whole"
    );
    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_dir_all(&stage);
}

//! 0.68.0 Series 3 W1 (the external architect's 086, `probe57`): **`trust export` of a sound repository is never refused as damaged because a trust change landed beside it.**
//!
//! `export` takes no lock. It derived the trust set, then read the key container and the policy a second and a third time to build the file, and checked that the file
//! derived to the tip it had read. A change that landed between those reads (format 8: `add` appends a key, then a policy snapshot) gave a file of two states, and the check
//! refused a sound repository: *the trust record read from the containers does not derive to this repository's trust tip; nothing is exported*, nothing written, the
//! next run right (21 of 49 reads around a change on format 8, on 0.66.0 as on 0.67.0). **Chosen: derive everything from one read** (`derive_with_input`): the policy, the keys, the
//! chain and every container's tail are the one input, and the file is built from it. Not a lock, and not a re-read: a record that disagrees with itself is the same on a
//! second read and keeps its error.
//!
//! The window is held open by `PRIKK_TEST_PAUSE_AFTER_TRUST_SET_DERIVED` (a `test-support` hook, in no shipped build), right after the derivation; `trust maintainer add` runs to
//! its end in the pause. **What the export holds is the state it read: the bytes it gives are the bytes an export made before the change gives.**
//!
//! **Red control** (the report): the export of 0.67.0 restored (the second and third reads): format 8 is refused with the sentence above.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Child, Output, Stdio};
use std::time::{Duration, Instant};

use crate::support;

fn key_hex(seed: u8) -> String {
    support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
}

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn add(repo: &Path, id: &str, seed: u8) -> Output {
    run(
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
    )
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// A repository of `format` (8: policy and key containers, no chain; 10: chain, witness and anchor) with one block and one adopted key beside the maintainer's.
fn the_repository(tag: &str, format: Option<u8>) -> PathBuf {
    let repo = support::unique_repo(tag);
    match format {
        Some(number) => support::init_at_format(&repo, number),
        None => support::init(&repo),
    }
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    support::ok(&add(&repo, "first", 0x11), "add first");
    repo
}

/// `trust export <file>` stopped after its derivation; `trust maintainer add --key-id late` runs to its end in the pause; then the export is resumed. Returns what it
/// said and the file it wrote (`None` when it wrote none).
fn export_beside_a_trust_change(repo: &Path, file: &Path) -> (Output, Option<Vec<u8>>) {
    let go = std::env::temp_dir().join(format!("s3w1-go-{}", support::unique_suffix()));
    let mut waiting = go.clone().into_os_string();
    waiting.push(".waiting");
    let waiting = PathBuf::from(waiting);
    let child: Child = support::prikk(repo)
        .env("PRIKK_TEST_PAUSE_AFTER_TRUST_SET_DERIVED", &go)
        .args(["trust", "export", file.to_str().unwrap()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while !waiting.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "`trust export` never reached its pause"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    support::ok(&add(repo, "late", 0x33), "the trust change in the pause");
    std::fs::write(&go, b"go").unwrap();
    let output = child.wait_with_output().unwrap();
    let _ = std::fs::remove_file(&go);
    let _ = std::fs::remove_file(&waiting);
    let written = std::fs::read(file).ok();
    (output, written)
}

fn export_beside_a_change_is_the_state_it_read(format: Option<u8>, tag: &str) {
    let repo = the_repository(tag, format);
    let before_file = repo.join("before.trust");
    support::ok(
        &run(&repo, &["trust", "export", before_file.to_str().unwrap()]),
        "export before the change",
    );
    let before = std::fs::read(&before_file).unwrap();
    let beside_file = repo.join("beside.trust");
    let (output, beside) = export_beside_a_trust_change(&repo, &beside_file);
    assert_eq!(
        output.status.code(),
        Some(0),
        "a sound repository is not refused because a trust change landed beside the export: {}",
        said(&output)
    );
    assert_eq!(
        beside.as_deref(),
        Some(before.as_slice()),
        "the file holds the one state the export read (the state before the change), not a mix of the two"
    );
    // And the state after, exported now, is the other one: the change did land.
    let after_file = repo.join("after.trust");
    support::ok(
        &run(&repo, &["trust", "export", after_file.to_str().unwrap()]),
        "export after the change",
    );
    assert_ne!(
        std::fs::read(&after_file).unwrap(),
        before,
        "the change landed (the export after it differs)"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// Format 8, the case 086 measured: policy and key containers, appended one after the other by `add`.
#[test]
fn format_8_export_beside_a_trust_change_gives_the_state_it_read() {
    export_beside_a_change_is_the_state_it_read(Some(8), "s3w1-f8");
}

/// The current format (10): the chain is the record; the same rule holds.
#[test]
fn format_10_export_beside_a_trust_change_gives_the_state_it_read() {
    export_beside_a_change_is_the_state_it_read(None, "s3w1-f10");
}

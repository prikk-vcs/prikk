//! 0.67.0 Series 1 N1 (the external architect's reply 083 §2): **a sound trust chain is not called damaged because a trust change landed beside a
//! reader.**
//!
//! A trust change appends to the chain, then its witness, then its anchor, under the locks; a reader takes no lock and reads them in the same order.
//! One that read the chain before the change and the witness after it found the witness a record ahead: the shape of a chain file that was cut. It
//! printed `PRIKK-TRUST-CHAIN-BROKEN` on a sound repository (`verify`: 45 of 484 runs beside 300 changes on 0.66.0). Now **a chain defect is
//! reported only when two reads in a row give the same defect, with at most three reads** (`trust_chain::derive::agreed`).
//!
//! The window is held open deterministically: `PRIKK_TEST_PAUSE_AFTER_CHAIN_READ` (a `test-support` hook, in no shipped build) stops the reader
//! after its first read of the chain file, and `trust maintainer add` runs to its end in the pause.
//!
//! **`trust maintainer list` derives once** (083 §2, its second shape): its `keys` and its `chain` held together. `PRIKK_TEST_PAUSE_AFTER_TRUST_SET_DERIVED`
//! stops it after a derivation, and the add runs in the pause.
//!
//! **Red controls** (the report): `agreed` reading once makes the first test red; `list` deriving its keys and its chain apart makes the third red.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Child, Output, Stdio};
use std::time::{Duration, Instant};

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

/// A format-10 repository (chain, witness and anchor) with one block and one adopted key beside the maintainer's.
fn the_repository(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    support::ok(&add(&repo, "first", 0x11), "add first");
    repo
}

/// `args`, stopped at the hook `var` names; `trust maintainer add --key-id late` runs to its end in the pause; then the command is resumed.
fn with_a_trust_change_in_the_pause(repo: &Path, var: &str, args: &[&str]) -> Output {
    let go = std::env::temp_dir().join(format!("v067a-go-{}", support::unique_suffix()));
    let mut waiting = go.clone().into_os_string();
    waiting.push(".waiting");
    let waiting = PathBuf::from(waiting);
    let child: Child = support::prikk(repo)
        .env(var, &go)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while !waiting.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "`{}` never reached the pause {var}",
            args.join(" ")
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    support::ok(&add(repo, "late", 0x33), "the trust change in the pause");
    std::fs::write(&go, b"go").unwrap();
    let output = child.wait_with_output().unwrap();
    let _ = std::fs::remove_file(&go);
    let _ = std::fs::remove_file(&waiting);
    output
}

/// **The window 083 §2 found:** the chain read before the add, the witness and the anchor after it. Each reader answers as it does alone.
#[test]
fn a_trust_change_between_the_chain_read_and_the_witness_read_is_not_damage() {
    let mut wrong = Vec::new();
    for (index, args) in [
        &["verify"][..],
        &["doctor"][..],
        &["trust", "maintainer", "list"][..],
        &["trust", "maintainer", "check", "--key-id", "first"][..],
        &["log", "--ref", "heads/main"][..],
    ]
    .iter()
    .enumerate()
    {
        let repo = the_repository(&format!("v067a-window-{index}"));
        let output =
            with_a_trust_change_in_the_pause(&repo, "PRIKK_TEST_PAUSE_AFTER_CHAIN_READ", args);
        let said = text(&output);
        if said.contains("PRIKK-TRUST-CHAIN-BROKEN")
            || said.contains("is damaged")
            || output.status.code() != Some(0)
        {
            wrong.push(format!(
                "`{}` beside a trust change, exit {:?}:\n{said}",
                args.join(" "),
                output.status.code()
            ));
        }
        // The repository was sound throughout: alone, verify says so.
        support::ok(&run(&repo, &["verify"]), "verify alone, after");
    }
    assert!(
        wrong.is_empty(),
        "{} reader(s) called a sound chain damaged:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// **Damage is still damage, in the same words:** a chain file cut by its last record is `PRIKK-TRUST-CHAIN-BROKEN`, as on 0.66.0 (measured on the
/// published binary, the report).
#[test]
fn a_cut_chain_is_still_chain_broken_in_the_same_words() {
    let repo = the_repository("v067a-cut");
    support::ok(&add(&repo, "second", 0x22), "add second");
    let chain = repo.join(".prikk/trust/transitions.container");
    let bytes = std::fs::read(&chain).unwrap();
    // The last frame: each is a 50-byte head (its body length at bytes 10..18, big-endian) and its body.
    let mut at = 0;
    let mut last = 0;
    while at < bytes.len() {
        last = at;
        let body = usize::try_from(u64::from_be_bytes(
            bytes[at + 10..at + 18].try_into().unwrap(),
        ))
        .unwrap();
        at += 50 + body;
    }
    std::fs::write(&chain, &bytes[..last]).unwrap();
    for args in [&["verify"][..], &["doctor"][..]] {
        let output = run(&repo, args);
        assert_eq!(
            output.status.code(),
            Some(1),
            "`{}` on a cut chain",
            args.join(" ")
        );
        let said = text(&output);
        assert!(
            said.contains(
                "[PRIKK-TRUST-CHAIN-BROKEN]: the trust chain is damaged (the chain holds 2 record(s) and its witness (outside the chain file) records 3: \
                 the chain file was lost or cut); no writer trusts a damaged chain, and nothing repairs one automatically (that would change what is trusted). \
                 The way out is the sound-copy sequence"
            ),
            "`{}` on a cut chain:\n{said}",
            args.join(" ")
        );
    }
}

/// **`trust maintainer list` derives once** (083 §2, its second shape): a trust change after its derivation changes neither its `keys` nor its
/// `chain`, so the two are of one state. Before, the keys were the state before the change and the chain the state after it.
#[test]
fn trust_maintainer_list_shows_keys_and_chain_of_one_state() {
    let repo = the_repository("v067a-list");
    let output = with_a_trust_change_in_the_pause(
        &repo,
        "PRIKK_TEST_PAUSE_AFTER_TRUST_SET_DERIVED",
        &["trust", "maintainer", "list", "--format", "json"],
    );
    support::ok(&output, "list beside a trust change");
    let listed = parse(&String::from_utf8_lossy(&output.stdout));
    let keys: Vec<String> = listed
        .get("keys")
        .as_array()
        .iter()
        .map(|key| key.get("key_id").as_str().to_string())
        .collect();
    let chain_adds_late = listed
        .get("chain")
        .as_array()
        .iter()
        .any(|record| record.get("key_id").as_str() == "late");
    assert_eq!(
        keys.iter().any(|id| id == "late"),
        chain_adds_late,
        "the keys {keys:?} and the chain (adds `late`: {chain_adds_late}) are of two states:\n{}",
        text(&output)
    );
}

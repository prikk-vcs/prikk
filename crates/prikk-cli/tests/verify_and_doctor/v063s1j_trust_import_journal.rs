//! 0.63.0 Series 1 part J (external 065 §2.3-§2.4): **a left-over `trust import` journal is a state a command names.** A kill during `trust import` leaves
//! `.prikk/trust/import.journal` in one of three states (a journal alone; a journal and a prefix of the record; the whole record and the journal), which `verify` reads as healthy
//! and which another file's import refused without a way out.
//!
//! * **`doctor` reports it** (`PRIKK-DOCTOR-TRUST-IMPORT-JOURNAL`, a warning) with the hash the journal records and **the two ways on, each typeable**: `prikk trust import <the file>`
//!   (completes it, or with everything written removes the journal) or a new stage (in a new, empty directory you have created, `prikk init`). **`verify` is as it was** (nothing is at risk).
//! * **The refusal of a different file over a journal names the same two ways** (`trust-record-exists`, unchanged).
//! * **A journal placed by hand beside a whole record is reported the same way**: `doctor` does not judge how it got there.
//! * **`doctor` repairs nothing here**, and there is no new command.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use prikk_store::TrustRecordFile;

use crate::support;
use crate::support::json::parse;

const CODE: &str = "PRIKK-DOCTOR-TRUST-IMPORT-JOURNAL";

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn key_hex(seed: u8) -> String {
    support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
}

fn add_key(repo: &Path, id: &str, seed: u8) {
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

/// A source with a root epoch and a chain: its record has keys, a policy and a chain.
fn source() -> PathBuf {
    let repo = support::unique_repo("v063j-source");
    support::init_at_format(&repo, 8);
    add_key(&repo, "first", 0x11);
    add_key(&repo, "second", 0x22);
    support::ok(&run(&repo, &["format", "upgrade"]), "upgrade");
    add_key(&repo, "third", 0x33);
    let file = support::unique_repo("v063j-out").join("record.trust");
    support::ok(
        &run(&repo, &["trust", "export", file.to_str().unwrap()]),
        "export",
    );
    file
}

/// A record of another repository, to meet a journal with.
fn other_file() -> PathBuf {
    let desk = support::unique_repo("v063j-other-source");
    support::init_at_format(&desk, 8);
    add_key(&desk, "stranger", 0x88);
    let path = support::unique_repo("v063j-other-out").join("other.trust");
    support::ok(
        &run(&desk, &["trust", "export", path.to_str().unwrap()]),
        "export",
    );
    path
}

fn hash_of(file: &Path) -> String {
    prikk_hash::to_hex(&prikk_hash::sha256(&std::fs::read(file).unwrap()))
}

fn plant_journal(stage: &Path, hash: &str) {
    std::fs::write(
        stage.join(".prikk/trust/import.journal"),
        format!("prikk-trust-import-journal-v1\n{hash}\n"),
    )
    .unwrap();
}

fn journal_exists(stage: &Path) -> bool {
    stage.join(".prikk/trust/import.journal").exists()
}

fn stage() -> PathBuf {
    let dir = support::unique_repo("v063j-stage");
    support::init(&dir);
    dir
}

fn import(stage: &Path, file: &Path) -> Output {
    run(stage, &["trust", "import", file.to_str().unwrap()])
}

fn prefix(whole: &TrustRecordFile, keys: usize, with_policy: bool, chain: usize) -> PathBuf {
    let record = TrustRecordFile {
        policy: if with_policy {
            whole.policy.clone()
        } else {
            None
        },
        keys: whole.keys[..keys].to_vec(),
        chain: whole.chain[..chain].to_vec(),
    };
    let path = support::unique_repo("v063j-prefix").join("prefix.trust");
    std::fs::write(&path, record.encode().unwrap()).unwrap();
    path
}

/// The journal finding in `doctor --format json`, if any: `(severity, message, recommendation, repair action)`.
fn finding(stage: &Path) -> Option<(String, String, String, String)> {
    let output = run(stage, &["doctor", "--format", "json"]);
    let doc = parse(&String::from_utf8_lossy(&output.stdout));
    doc.get("issues")
        .as_array()
        .iter()
        .find(|issue| issue.get("code").as_str() == CODE)
        .map(|issue| {
            (
                issue.get("severity").as_str().to_string(),
                issue.get("message").as_str().to_string(),
                issue.get("recommendation").as_str().to_string(),
                issue.get("repair").get("action").as_str().to_string(),
            )
        })
}

/// What `doctor` says of the journal in `stage`, held to the handoff's rulings: a finding of its own, the hash, **both ways on typeable**, `verify` as it was, nothing repaired.
fn assert_reported(stage: &Path, hash: &str, what: &str) {
    let (severity, message, recommendation, repair) =
        finding(stage).unwrap_or_else(|| panic!("{what}: doctor reports no journal"));
    assert_eq!(severity, "warning", "{what}");
    assert!(
        message.contains(hash),
        "{what}: the hash the journal records: {message}"
    );
    assert!(
        recommendation.contains(&format!(
            "prikk trust import <the file whose sha256 is {hash}>"
        )),
        "{what}: the same file again, typeable: {recommendation}"
    );
    assert!(
        recommendation.contains("in a new, empty directory you have created, run `prikk init`"),
        "{what}: a new stage, typeable: {recommendation}"
    );
    // The command, run as the sentence names it (the directory is made first only where it says so).
    support::run_new_repository_commands_as_named(&recommendation, "p5fix-journal");
    assert_eq!(
        repair, "manual",
        "{what}: no repair is typed, doctor decides nothing"
    );
    // `verify` reads it as it always did: healthy, and it does not mention the journal.
    let verified = run(stage, &["verify"]);
    assert_eq!(verified.status.code(), Some(0), "{what}: verify");
    assert!(
        !text(&verified).to_lowercase().contains("journal"),
        "{what}: verify does not mention it: {}",
        text(&verified)
    );
    // Every `doctor` repair leaves it alone.
    let kept = std::fs::read(stage.join(".prikk/trust/import.journal")).unwrap();
    let _ = run(stage, &["doctor", "--repair-tails"]);
    assert_eq!(
        std::fs::read(stage.join(".prikk/trust/import.journal")).unwrap(),
        kept,
        "{what}: doctor repairs nothing of the journal"
    );
}

/// **Each state a kill leaves**: a journal alone; a journal and a prefix (each length); the whole record and the journal. Each is reported, and the first way on works.
#[test]
fn doctor_names_each_state_a_kill_leaves_and_the_same_file_clears_it() {
    let file = source();
    let whole = TrustRecordFile::decode(&std::fs::read(&file).unwrap()).unwrap();
    let hash = hash_of(&file);
    let mut states: Vec<(String, Option<PathBuf>)> = vec![("a journal alone".into(), None)];
    states.push((
        "a journal and the keys".into(),
        Some(prefix(&whole, 2, false, 0)),
    ));
    states.push((
        "a journal and the keys and policy".into(),
        Some(prefix(&whole, 2, true, 0)),
    ));
    for n in 1..whole.chain.len() {
        states.push((
            format!("a journal and {n} transition(s)"),
            Some(prefix(&whole, 2, true, n)),
        ));
    }
    states.push((
        "the whole record and the journal".into(),
        Some(file.clone()),
    ));
    for (what, partial) in states {
        let stage = stage();
        if let Some(partial) = &partial {
            support::ok(&import(&stage, partial), &format!("{what}: the prefix"));
        }
        plant_journal(&stage, &hash);
        assert_reported(&stage, &hash, &what);
        // The first way on: the same file again.
        support::ok(&import(&stage, &file), &format!("{what}: the same file"));
        assert!(!journal_exists(&stage), "{what}: the journal is gone");
        assert!(
            finding(&stage).is_none(),
            "{what}: and doctor no longer reports it"
        );
        assert_eq!(run(&stage, &["verify"]).status.code(), Some(0), "{what}");
    }
}

/// **The second way on: a new stage** from the same file, which a journal in the first never touched.
#[test]
fn a_new_stage_is_a_way_on() {
    let file = source();
    let stale = stage();
    plant_journal(&stale, &hash_of(&file));
    assert!(finding(&stale).is_some());
    let fresh = stage();
    support::ok(&import(&fresh, &file), "the new stage");
    assert!(finding(&fresh).is_none());
    assert_eq!(run(&fresh, &["verify"]).status.code(), Some(0));
}

/// **A journal placed by hand beside a whole record**, with no import of it: reported the same way (the repository is a working one; `doctor` does not judge how the file got
/// there).
#[test]
fn a_hand_placed_journal_beside_a_whole_record_is_reported_the_same_way() {
    let file = source();
    let repo = stage();
    support::ok(&import(&repo, &file), "import");
    assert!(finding(&repo).is_none(), "a finished import leaves none");
    plant_journal(&repo, &hash_of(&file));
    assert_reported(&repo, &hash_of(&file), "a hand-placed journal");
}

/// **A journal that does not read** (not ours): reported, naming the stage as the way on, since no file can be named.
#[test]
fn an_unreadable_journal_is_reported_and_names_the_stage() {
    let repo = stage();
    std::fs::write(repo.join(".prikk/trust/import.journal"), b"not ours\n").unwrap();
    let (severity, message, recommendation, _) = finding(&repo).expect("reported");
    assert_eq!(severity, "warning");
    assert!(message.contains("does not read"), "{message}");
    assert!(
        recommendation.contains("in a new, empty directory you have created, run `prikk init`"),
        "{recommendation}"
    );
    assert!(
        !recommendation.contains("`prikk trust import"),
        "{recommendation}"
    );
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(0));
}

/// **The refusal of a different file over a journal names the same two ways**; its id and exit are what they were, and nothing is written.
#[test]
fn another_files_refusal_names_both_ways() {
    let file = source();
    let hash = hash_of(&file);
    let other = other_file();
    let stage = stage();
    plant_journal(&stage, &hash);
    let before = support::store_bytes(&stage);
    let refused = run(
        &stage,
        &[
            "trust",
            "import",
            other.to_str().unwrap(),
            "--format",
            "json",
        ],
    );
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    let doc = parse(&String::from_utf8_lossy(&refused.stdout));
    assert_eq!(
        doc.get("refusal").as_str(),
        "trust-record-exists",
        "the id is as it was"
    );
    let message = text(&refused);
    assert!(
        message.contains(&format!(
            "prikk trust import <the file whose sha256 is {hash}>"
        )),
        "{message}"
    );
    assert!(
        message.contains("in a new, empty directory you have created, run `prikk init`"),
        "{message}"
    );
    assert!(
        support::store_bytes(&stage) == before,
        "a refusal writes nothing"
    );
}

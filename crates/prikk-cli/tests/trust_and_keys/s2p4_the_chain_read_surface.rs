//! 0.61.0 Series 2 part 4, through the compiled binary: what a person and a program read of the trust chain.
//!
//! * **`trust maintainer list`** shows the chain, each record `unsigned` or `signed by <id>`, ends with **`trust tip: <hash>`** and **`for a statement: --trust-tip <hash>
//!   --in-history <tip block>`** (a repository with no block says a statement cannot be made yet), and **reads no seed**. A format-6, 7 or 8 repository's list reads as
//!   it always did. `trust-list-v1` gains `trust_tip`, `chain[]` and `for_a_statement`, always present.
//! * **`verify` prints nothing about a whole chain, and an unsigned transition is never a warning.** A record that does not link is `PRIKK-TRUST-CHAIN-BROKEN`, a
//!   signature that does not verify against the key adopted at that point is `PRIKK-TRUST-TRANSITION-INVALID`; both block, both have the `trust-chain` way out, and
//!   `doctor` names the sound-copy sequence. **Writers fail closed** over a damaged chain, and refuse a torn tail naming `doctor --repair-tails`.
//! * **The signed record is planted here by hand**, in this file's own independent implementation of the encoding (`trust_chain.rs`'s module doc), because no command
//!   writes one until Series 4: a valid one is read as signed and verifies, one with a bad signature is `TRANSITION-INVALID`.
//!
//! **Red controls** (`.git-exclude/logs/0.61.0-series-2/red-control-part4-*.log`): `verify` that does not check the chain; a list that hides the chain; a writer that
//! ignores a damaged chain; a signature check removed.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;
use crate::support::json::{Value, parse};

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

fn container(repo: &Path) -> PathBuf {
    repo.join(".prikk/trust/transitions.container")
}

/// A format-9 repository with one sealed generation (so a block exists) and the fixed maintainer adopted **by a transition** (record 1).
fn repository(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"hello\n", "genesis");
    repo
}

fn list_json(repo: &Path) -> Value {
    let output = run(repo, &["trust", "maintainer", "list", "--format", "json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    parse(&String::from_utf8_lossy(&output.stdout))
}

fn trust_tip(repo: &Path) -> String {
    list_json(repo).get("trust_tip").as_str().to_string()
}

fn tip_block(repo: &Path) -> String {
    let log = run(repo, &["log", "--ref", "heads/main", "--format", "json"]);
    let said = String::from_utf8_lossy(&log.stdout).to_string();
    let start = said.find("\"block_id\": \"").expect("a block") + "\"block_id\": \"".len();
    said[start..start + 64].to_string()
}

// ---- an independent implementation of the encoding, to plant a record by hand --------------------------------------------------------------------------------

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn string16(text: &str) -> Vec<u8> {
    let mut out = (text.len() as u16).to_be_bytes().to_vec();
    out.extend_from_slice(text.as_bytes());
    out
}

fn add_action(key_id: &str, public_key_hex: &str) -> Vec<u8> {
    let mut out = vec![1u8];
    out.extend(string16(key_id));
    out.extend(unhex(public_key_hex));
    out
}

/// A body: `seq`, `previous`, the action, and the signing fields (`None` = unsigned).
/// A signed record's fields: the signer's id, the statement's trust tip and block, the signature.
type Signing<'a> = (&'a str, &'a [u8], &'a [u8], &'a [u8]);

fn body(seq: u64, previous: &[u8], action: &[u8], signing: Option<Signing<'_>>) -> Vec<u8> {
    let mut out = seq.to_be_bytes().to_vec();
    out.extend_from_slice(previous);
    out.extend_from_slice(action);
    match signing {
        None => out.push(0),
        Some((signed_by, trust_tip, in_history, signature)) => {
            out.push(1);
            out.extend(string16(signed_by));
            out.extend_from_slice(trust_tip);
            out.extend_from_slice(in_history);
            out.extend_from_slice(signature);
        }
    }
    out
}

fn frame(body: &[u8]) -> Vec<u8> {
    let mut head = b"PTRUTRN1".to_vec();
    head.extend_from_slice(&1u16.to_be_bytes());
    head.extend_from_slice(&(body.len() as u64).to_be_bytes());
    let mut preimage = head.clone();
    preimage.extend_from_slice(body);
    let mut out = head;
    out.extend_from_slice(&prikk_hash::sha256(&preimage));
    out.extend_from_slice(body);
    out
}

fn append_frame(repo: &Path, frame: &[u8]) {
    use std::io::Write;
    std::fs::OpenOptions::new()
        .append(true)
        .open(container(repo))
        .unwrap()
        .write_all(frame)
        .unwrap();
}

fn signature_preimage(
    previous: &[u8],
    action: &[u8],
    signed_by: &str,
    in_history: &[u8],
) -> Vec<u8> {
    let mut out = b"prikk.trust.transition.signature.v1\0".to_vec();
    out.extend_from_slice(previous);
    out.extend_from_slice(action);
    out.extend(string16(signed_by));
    out.extend_from_slice(previous); // the statement's trust tip: it equals the previous hash
    out.extend_from_slice(in_history);
    out
}

/// Plant record `seq` (the next one), signed `valid`ly by the fixed maintainer, or with a bogus signature.
fn plant_signed(repo: &Path, valid: bool) {
    let derived = list_json(repo);
    let previous = unhex(derived.get("trust_tip").as_str());
    let seq = derived.get("chain").as_array().len() as u64 + 1;
    let action = add_action("planted-by-statement", &key_hex(77));
    let in_history = unhex(&tip_block(repo));
    let signature = if valid {
        prikk_crypto::Ed25519KeyPair::from_seed(&support::MAINTAINER_SEED)
            .sign(&signature_preimage(
                &previous,
                &action,
                support::MAINTAINER_KEY_ID,
                &in_history,
            ))
            .to_vec()
    } else {
        vec![0x5A; 64]
    };
    let record = body(
        seq,
        &previous,
        &action,
        Some((
            support::MAINTAINER_KEY_ID,
            &previous,
            &in_history,
            &signature,
        )),
    );
    append_frame(repo, &frame(&record));
}

// ---- the list --------------------------------------------------------------------------------------------------------------------------------------------

#[test]
fn the_list_shows_the_chain_the_trust_tip_and_what_a_statement_is_made_from() {
    let repo = repository("s2p4-list");
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "second",
                "--public-key",
                &key_hex(2),
            ],
        ),
        "add",
    );
    support::ok(
        &run(
            &repo,
            &["trust", "maintainer", "remove", "--key-id", "second"],
        ),
        "remove",
    );
    let said = text(&run(&repo, &["trust", "maintainer", "list"]));
    let lines: Vec<&str> = said.lines().collect();
    let tip = trust_tip(&repo);
    // Three records: the fixed maintainer's adoption (by `generation`'s seal), then `second`'s add and remove.
    assert!(
        said.contains("trust chain, 3 transition(s), oldest first:"),
        "{said}"
    );
    assert!(
        lines.iter().any(|l| l.ends_with("add second  unsigned")),
        "{said}"
    );
    assert!(
        lines.iter().any(|l| l.ends_with("remove second  unsigned")),
        "{said}"
    );
    assert_eq!(
        lines.last().copied(),
        Some(
            format!(
                "for a statement: --trust-tip {tip} --in-history {}",
                tip_block(&repo)
            )
            .as_str()
        ),
        "the list ends with the line a statement is made from: {said}"
    );
    assert!(
        lines.contains(&format!("trust tip: {tip}").as_str()),
        "{said}"
    );
    // The trust tip moves with every transition.
    let before = trust_tip(&repo);
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "third",
                "--public-key",
                &key_hex(3),
            ],
        ),
        "add",
    );
    assert_ne!(trust_tip(&repo), before);
    // An unborn repository: no block, and the line says so.
    let bare = support::unique_repo("s2p4-list-unborn");
    support::init(&bare);
    support::ok(
        &run(
            &bare,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "only",
                "--public-key",
                &key_hex(9),
            ],
        ),
        "add",
    );
    let said = text(&run(&bare, &["trust", "maintainer", "list"]));
    assert!(
        said.contains("a statement cannot be made here yet"),
        "{said}"
    );
    assert!(said.contains("--trust-tip"), "{said}");
    assert!(!said.contains("--in-history"), "{said}");
    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_dir_all(&bare);
}

#[test]
fn the_list_json_always_carries_the_tip_the_chain_and_the_statement_source() {
    let repo = repository("s2p4-json");
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "second",
                "--public-key",
                &key_hex(2),
            ],
        ),
        "add",
    );
    let doc = list_json(&repo);
    let tip = doc.get("trust_tip").as_str().to_string();
    assert_eq!(tip.len(), 64);
    assert!(
        tip.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    );
    let chain = doc.get("chain").as_array();
    assert_eq!(
        chain.len(),
        2,
        "the fixed maintainer's adoption by `generation`, then `second`"
    );
    assert_eq!(chain[0].get("seq"), &Value::Number("1".into()));
    assert_eq!(chain[1].get("action").as_str(), "add");
    assert_eq!(chain[1].get("key_id").as_str(), "second");
    assert_eq!(chain[1].get("public_key").as_str(), key_hex(2));
    assert_eq!(chain[1].get("signed_by"), &Value::Null);
    assert_eq!(chain[1].get("statement"), &Value::Null);
    assert_eq!(chain[1].get("to"), &Value::Null);
    assert_eq!(chain[1].get("point"), &Value::Null);
    let statement = doc.get("for_a_statement");
    assert_eq!(statement.get("trust_tip").as_str(), tip);
    assert_eq!(statement.get("in_history").as_str(), tip_block(&repo));
    // A repository with no chain: an empty array and a tip (the root epoch's hash); in a format-8 repository `in_history` is null.
    let old = support::unique_repo("s2p4-json-8");
    support::init_at_format(&old, 8);
    support::generation(&old, "heads/main", "a.txt", b"hello\n", "genesis");
    let doc = list_json(&old);
    assert!(doc.get("chain").as_array().is_empty());
    assert_eq!(doc.get("trust_tip").as_str().len(), 64);
    assert_eq!(doc.get("for_a_statement").get("in_history"), &Value::Null);
    let text_list = text(&run(&old, &["trust", "maintainer", "list"]));
    assert!(
        !text_list.contains("trust tip") && !text_list.contains("trust chain"),
        "a format-8 list reads as it always did: {text_list}"
    );
    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_dir_all(&old);
}

/// **The list reads no seed**: with every seed variable pointing at nothing it still lists, and the chain is what it was.
#[test]
fn the_list_reads_no_seed() {
    let repo = repository("s2p4-list-no-seed");
    let output = support::prikk(&repo)
        .env("PRIKK_MAINTAINER_SEED_FILE", "/definitely/not/a/seed")
        .env("PRIKK_AUTHOR_SEED_FILE", "/definitely/not/a/seed")
        .args(["trust", "maintainer", "list"])
        .output()
        .unwrap();
    support::ok(&output, "list with no seed");
    assert!(text(&output).contains("trust tip: "));
    let _ = std::fs::remove_dir_all(&repo);
}

// ---- verify and doctor -----------------------------------------------------------------------------------------------------------------------------------

/// **A whole chain is silent, and an unsigned transition is never a warning.**
#[test]
fn verify_says_nothing_about_a_whole_chain() {
    let repo = repository("s2p4-silent");
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "second",
                "--public-key",
                &key_hex(2),
            ],
        ),
        "add",
    );
    support::ok(
        &run(
            &repo,
            &["trust", "maintainer", "remove", "--key-id", "second"],
        ),
        "remove",
    );
    let verify = run(&repo, &["verify"]);
    assert_eq!(verify.status.code(), Some(0), "{}", text(&verify));
    let said = text(&verify).to_lowercase();
    for word in ["chain", "transition", "unsigned"] {
        assert!(
            !said.contains(word),
            "verify says {word:?} about a whole chain: {said}"
        );
    }
    let doctor = text(&run(&repo, &["doctor"])).to_lowercase();
    assert!(
        !doctor.contains("transition") && !doctor.contains("trust chain"),
        "{doctor}"
    );
    let json = run(&repo, &["verify", "--format", "json"]);
    let doc = parse(&String::from_utf8_lossy(&json.stdout));
    assert!(doc.get("publication_trust_issues").as_array().is_empty());
    assert!(doc.get("ways_out").as_array().is_empty());
    let _ = std::fs::remove_dir_all(&repo);
}

/// **A valid signed record, planted** (no command writes one yet): the list reads it as signed, with its statement, and `verify` is silent.
#[test]
fn a_planted_signed_record_that_verifies_is_read_as_signed() {
    let repo = repository("s2p4-signed");
    plant_signed(&repo, true);
    let said = text(&run(&repo, &["trust", "maintainer", "list"]));
    assert!(
        said.contains(&format!(
            "add planted-by-statement  signed by {}",
            support::MAINTAINER_KEY_ID
        )),
        "{said}"
    );
    let doc = list_json(&repo);
    let record = &doc.get("chain").as_array()[1];
    assert_eq!(record.get("signed_by").as_str(), support::MAINTAINER_KEY_ID);
    assert_eq!(
        record.get("statement").get("in_history").as_str(),
        tip_block(&repo)
    );
    let verify = run(&repo, &["verify"]);
    assert_eq!(verify.status.code(), Some(0), "{}", text(&verify));
    let _ = std::fs::remove_dir_all(&repo);
}

/// The two blocking findings, with their way out; doctor names the sound-copy sequence; every reader and writer of the set fails closed.
#[test]
fn a_damaged_chain_blocks_verify_and_every_reader_and_writer_refuses() {
    for (what, code, damage) in [
        ("a changed byte", "PRIKK-TRUST-CHAIN-BROKEN", 0),
        (
            "a signature that does not verify",
            "PRIKK-TRUST-TRANSITION-INVALID",
            1,
        ),
    ] {
        let repo = repository(&format!("s2p4-damaged-{damage}"));
        support::ok(
            &run(
                &repo,
                &[
                    "trust",
                    "maintainer",
                    "add",
                    "--key-id",
                    "second",
                    "--public-key",
                    &key_hex(2),
                ],
            ),
            "add",
        );
        if damage == 0 {
            let mut bytes = std::fs::read(container(&repo)).unwrap();
            bytes[60] ^= 0xFF;
            std::fs::write(container(&repo), bytes).unwrap();
        } else {
            plant_signed(&repo, false);
        }
        let verify = run(&repo, &["verify", "--format", "json"]);
        assert_eq!(verify.status.code(), Some(1), "{what}: {}", text(&verify));
        let doc = parse(&String::from_utf8_lossy(&verify.stdout));
        let issues = doc.get("publication_trust_issues").as_array();
        assert!(
            issues
                .iter()
                .any(|issue| issue.get("code").as_str() == code),
            "{what}: {code} is missing from {issues:?}"
        );
        assert!(
            issues
                .iter()
                .all(|issue| issue.get("code").as_str() != "PRIKK-TRUST-POLICY-INVALID"),
            "the finding is not reported twice: {issues:?}"
        );
        let ways = doc.get("ways_out").as_array();
        let way = ways
            .iter()
            .find(|w| w.get("kind").as_str() == "trust-chain")
            .unwrap_or_else(|| panic!("{what}: no trust-chain way out in {ways:?}"));
        assert_eq!(way.get("repair").get("action").as_str(), "manual");
        assert!(
            way.get("message").as_str().contains("sound-copy sequence"),
            "{way:?}"
        );
        let text_verify = text(&run(&repo, &["verify"]));
        assert!(
            text_verify.contains("way out [trust-chain]")
                || text_verify.contains("trust chain is damaged"),
            "{text_verify}"
        );
        let doctor = run(&repo, &["doctor", "--format", "json"]);
        let doctor_text = String::from_utf8_lossy(&doctor.stdout).to_string();
        assert!(
            doctor_text.contains(code),
            "{what}: doctor names {code}: {doctor_text}"
        );
        assert!(
            doctor_text.contains("sound-copy sequence"),
            "{what}: {doctor_text}"
        );
        // Fail closed: every reader and writer of the adopted set refuses, naming the sequence, and writes nothing.
        let before = support::store_bytes(&repo);
        for args in [
            vec!["trust", "maintainer", "list"],
            vec!["trust", "maintainer", "check", "--key-id", "second"],
            vec!["trust", "maintainer", "remove", "--key-id", "second"],
        ] {
            let refused = run(&repo, &args);
            assert_ne!(refused.status.code(), Some(0), "{what}: {args:?}");
            assert!(
                text(&refused).contains("sound-copy sequence"),
                "{what}: {args:?}: {}",
                text(&refused)
            );
        }
        let key = key_hex(5);
        let refused = run(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "fifth",
                "--public-key",
                &key,
            ],
        );
        assert_ne!(refused.status.code(), Some(0));
        assert!(
            text(&refused).contains("sound-copy sequence"),
            "{}",
            text(&refused)
        );
        assert!(
            support::store_bytes(&repo) == before,
            "{what}: a refusal writes nothing"
        );
        let _ = std::fs::remove_dir_all(&repo);
    }
}

/// A torn tail: the sound prefix still reads, writers refuse naming `doctor --repair-tails`, `verify` does not fail on a tail by itself (a torn tail is the remnant
/// of an interrupted append, reported by the tails row as for every other container).
#[test]
fn a_torn_tail_is_read_and_refused_by_writers_naming_the_repair() {
    let repo = repository("s2p4-torn");
    let sound = std::fs::read(container(&repo)).unwrap();
    let mut torn = sound.clone();
    torn.extend_from_slice(b"PTRUTRN1\x00\x01");
    std::fs::write(container(&repo), &torn).unwrap();
    support::ok(
        &run(&repo, &["trust", "maintainer", "list"]),
        "a reader reads the sound prefix",
    );
    let key = key_hex(5);
    let refused = run(
        &repo,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            "fifth",
            "--public-key",
            &key,
        ],
    );
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(
        text(&refused).contains("the trust chain has an incomplete tail"),
        "{}",
        text(&refused)
    );
    assert!(
        text(&refused).contains("prikk doctor --repair-tails"),
        "{}",
        text(&refused)
    );
    assert_eq!(
        std::fs::read(container(&repo)).unwrap(),
        torn,
        "nothing was written"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

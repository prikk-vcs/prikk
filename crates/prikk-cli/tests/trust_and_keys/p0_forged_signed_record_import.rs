//! 0.61.0 release prep, P0 item 3, through the compiled binary: **`trust import` of a file whose chain carries a forged signed record is refused**, and nothing is written.
//!
//! The import judges its file with the one derivation (`derive_input`) before the first write. A signed record is judged there by the fold: its statement names the
//! trust tip it sits at, its signer is adopted *at that point*, and its signature verifies against that key. Each is held here by a file that breaks exactly that:
//!
//! | forgery | what the fold says |
//! |---|---|
//! | one bit of the signature changed | the signature does not verify against the key adopted at that point |
//! | the signer is a key removed earlier | it is signed by a key not adopted at that point |
//! | the signer is a key never adopted | it is signed by a key not adopted at that point |
//! | the statement names another trust tip | its statement names a trust tip other than the one it was appended at |
//!
//! Each is refused as `imported-chain-does-not-derive` with `.prikk` byte for byte unchanged, and the file before the forgery imports. **Red controls**
//! (`.git-exclude/logs/release-0.61.0-prep/red-control-p0-3-*.log`): the fold skipping the signature check (the reviewer's), the fold skipping the adopted-signer check,
//! and the fold skipping the trust-tip check each fail their row.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use prikk_store::TrustRecordFile;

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

/// A command with the seed variables pointing at nothing: neither export nor import reads a seed.
fn plain(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_SEED_FILE", "/definitely/not/a/seed")
        .env("PRIKK_MAINTAINER_KEY_ID", "nobody")
        .env("PRIKK_AUTHOR_SEED_FILE", "/definitely/not/a/seed")
        .args(args)
        .output()
        .unwrap()
}

/// A source whose chain ends in a **signed** record: the fixed maintainer, `second` added and removed, and `third` added by a statement the fixed maintainer made with
/// no repository.
fn source_with_a_signed_record(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    support::ok(
        &plain(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "second",
                "--public-key",
                &key_hex(0x22),
            ],
        ),
        "add second",
    );
    support::ok(
        &plain(
            &repo,
            &["trust", "maintainer", "remove", "--key-id", "second"],
        ),
        "remove second",
    );
    let listed = plain(&repo, &["trust", "maintainer", "list", "--format", "json"]);
    let doc = parse(&String::from_utf8_lossy(&listed.stdout));
    let tip = doc
        .get("for_a_statement")
        .get("trust_tip")
        .as_str()
        .to_string();
    let block = doc
        .get("for_a_statement")
        .get("in_history")
        .as_str()
        .to_string();
    let desk = support::unique_repo(&format!("{tag}-desk"));
    let statement = desk.join("add-third.statement");
    support::ok(
        &support::prikk(&desk)
            .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
            )
            .args([
                "trust",
                "statement",
                "add",
                "--key-id",
                "third",
                "--public-key",
                &key_hex(0x33),
                "--trust-tip",
                &tip,
                "--in-history",
                &block,
                "--out",
                statement.to_str().unwrap(),
            ])
            .output()
            .unwrap(),
        "statement",
    );
    support::ok(
        &plain(&repo, &["trust", "apply", statement.to_str().unwrap()]),
        "apply",
    );
    repo
}

fn exported(source: &Path, tag: &str) -> Vec<u8> {
    let dir = support::unique_repo(tag);
    let file = dir.join("record.trust");
    support::ok(
        &plain(source, &["trust", "export", file.to_str().unwrap()]),
        "export",
    );
    std::fs::read(file).unwrap()
}

fn stage() -> PathBuf {
    let stage = support::unique_repo("p0-forged-stage");
    support::init(&stage);
    stage
}

/// Import `record` into a fresh stage: it must be refused as `imported-chain-does-not-derive`, say `detail`, and leave `.prikk` byte for byte as it was.
fn refused_as_not_deriving(record: &TrustRecordFile, detail: &str, name: &str) {
    let stage = stage();
    let scratch = support::unique_repo(&format!("p0-forged-{name}"));
    let file = scratch.join("forged.trust");
    std::fs::write(&file, record.encode().unwrap()).unwrap();
    let before = support::store_bytes(&stage);
    let output = plain(
        &stage,
        &[
            "trust",
            "import",
            file.to_str().unwrap(),
            "--format",
            "json",
        ],
    );
    assert_eq!(output.status.code(), Some(1), "{name}: {}", text(&output));
    let doc = parse(&String::from_utf8_lossy(&output.stdout));
    assert_eq!(doc.get("schema_version").as_str(), "refusal-v1", "{name}");
    assert_eq!(
        doc.get("refusal").as_str(),
        "imported-chain-does-not-derive",
        "{name}: {}",
        text(&output)
    );
    let message = doc.get("message").as_str().to_string();
    assert!(message.contains(detail), "{name}: {message}");
    assert!(message.contains("nothing was written"), "{name}: {message}");
    assert!(
        support::store_bytes(&stage) == before,
        "{name}: a refusal writes nothing"
    );
}

/// The record's last record is the signed one.
fn signed_record_of(record: &mut TrustRecordFile) -> &mut prikk_store::Signing {
    record
        .chain
        .last_mut()
        .and_then(|last| last.signing.as_mut())
        .expect("the chain ends in a signed record")
}

/// **The file as exported imports** (so each refusal below is the forgery's), and each forgery of its signed record is refused with nothing written.
#[test]
fn a_forged_signed_record_is_refused_and_nothing_is_written() {
    let source = source_with_a_signed_record("p0-forged-source");
    let bytes = exported(&source, "p0-forged-export");
    let good = TrustRecordFile::decode(&bytes).unwrap();
    assert_eq!(good.chain.len(), 4, "add, add, remove and the signed add");
    assert!(good.chain[3].signing.is_some());
    // The honest file imports into a fresh stage.
    let honest_stage = stage();
    let scratch = support::unique_repo("p0-forged-honest");
    let honest = scratch.join("honest.trust");
    std::fs::write(&honest, &bytes).unwrap();
    support::ok(
        &plain(
            &honest_stage,
            &["trust", "import", honest.to_str().unwrap()],
        ),
        "the file as exported imports",
    );
    // A signature that does not verify.
    let mut forged = good.clone();
    signed_record_of(&mut forged).signature[0] ^= 0x01;
    refused_as_not_deriving(
        &forged,
        "its signature does not verify against the key",
        "signature",
    );
    // A signer removed before the record.
    let mut forged = good.clone();
    signed_record_of(&mut forged).signed_by = "second".to_string();
    refused_as_not_deriving(&forged, "which is not adopted at that point", "removed");
    // A signer never adopted.
    let mut forged = good.clone();
    signed_record_of(&mut forged).signed_by = "nobody".to_string();
    refused_as_not_deriving(&forged, "which is not adopted at that point", "unknown");
    // A statement for another trust tip.
    let mut forged = good;
    signed_record_of(&mut forged).statement.trust_tip[0] ^= 0x01;
    refused_as_not_deriving(
        &forged,
        "names a trust tip other than the one it was appended at",
        "tip",
    );
}

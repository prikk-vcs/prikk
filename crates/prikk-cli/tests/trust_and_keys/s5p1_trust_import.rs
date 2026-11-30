//! 0.61.0 Series 5 part 1, through the compiled binary: **`trust import <file>`** gives a fresh repository the whole trust record `trust export` wrote (RFC 172 §8 item 3).
//!
//! * **The stage then answers every trust question as the source does**: the same adopted set, the same bindings and retirements, the same chain and **the same trust tip**
//!   (`trust maintainer list --format json` on both). Held for a never-upgraded source and for a format-9 one with adds, removes, a retirement, a rotation and a signed
//!   record.
//! * **Only into a repository with no trust record**: otherwise `trust-record-exists`, and `.prikk` is byte for byte unchanged. **A chain needs a format-9 stage** (`chain-needs-upgrade`).
//! * **Every check comes before the first write**: a damaged file (`input-undecodable`), and a file whose chain does not derive (`imported-chain-does-not-derive`), leave `.prikk` unchanged.
//! * **A removed id stays bound in the stage**, as in the source.
//! * It reads no seed, and prints `trust-import-v1` with `--format json`.
//!
//! **Red controls** (`.git-exclude/logs/0.61.0-series-5/red-control-part1-*.log`): an import that writes before it derives; an import that drops the removed bindings.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use prikk_store::{TransitionAction, TrustRecordFile};

use crate::support;
use crate::support::json::{Value, parse};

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

/// A command with the seed variables pointing at nothing: **neither export nor import reads a seed**.
fn plain(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_SEED_FILE", "/definitely/not/a/seed")
        .env("PRIKK_MAINTAINER_KEY_ID", "nobody")
        .env("PRIKK_AUTHOR_SEED_FILE", "/definitely/not/a/seed")
        .args(args)
        .output()
        .unwrap()
}

fn add(repo: &Path, id: &str, seed: u8) {
    support::ok(
        &plain(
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

fn trust_json(repo: &Path) -> Value {
    let listed = plain(repo, &["trust", "maintainer", "list", "--format", "json"]);
    assert_eq!(listed.status.code(), Some(0), "{}", text(&listed));
    parse(&String::from_utf8_lossy(&listed.stdout))
}

/// What a trust question can tell: the adopted keys (with their defects), the trust tip and the chain. (`for_a_statement.in_history` is a block of the repository's own refs, and is not trust.)
fn trust_answers(repo: &Path) -> (String, String, String) {
    let doc = trust_json(repo);
    let render = |value: &Value| format!("{value:?}");
    (
        render(doc.get("keys")),
        doc.get("trust_tip").as_str().to_string(),
        render(doc.get("chain")),
    )
}

fn export(source: &Path, tag: &str) -> PathBuf {
    let dir = support::unique_repo(tag);
    let file = dir.join("record.trust");
    support::ok(
        &plain(source, &["trust", "export", file.to_str().unwrap()]),
        "export",
    );
    file
}

fn import(stage: &Path, file: &Path, extra: &[&str]) -> Output {
    let mut args = vec!["trust", "import", file.to_str().unwrap()];
    args.extend_from_slice(extra);
    plain(stage, &args)
}

fn refusal_of(stage: &Path, file: &Path, id: &str) -> String {
    let before = support::store_bytes(stage);
    let output = import(stage, file, &["--format", "json"]);
    assert_eq!(output.status.code(), Some(1), "{id}: {}", text(&output));
    let doc = parse(&String::from_utf8_lossy(&output.stdout));
    assert_eq!(doc.get("schema_version").as_str(), "refusal-v1", "{id}");
    assert_eq!(doc.get("refusal").as_str(), id, "{}", text(&output));
    assert_eq!(doc.get("command").as_str(), "trust-import");
    assert!(
        support::store_bytes(stage) == before,
        "{id}: a refusal writes nothing"
    );
    doc.get("message").as_str().to_string()
}

/// A format-9 source with every kind of record: adds, a removal, a retirement, a rotation, and a signed record applied from a statement.
fn rich_source(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    add(&repo, "second", 0x22);
    add(&repo, "third", 0x33);
    add(&repo, "fourth", 0x44);
    support::ok(
        &plain(
            &repo,
            &["trust", "maintainer", "remove", "--key-id", "second"],
        ),
        "remove",
    );
    support::ok(
        &plain(
            &repo,
            &[
                "trust",
                "maintainer",
                "retire",
                "--key-id",
                "third",
                "--reason",
                "gone",
            ],
        ),
        "retire",
    );
    support::ok(
        &plain(
            &repo,
            &[
                "trust",
                "maintainer",
                "rotate",
                "--from",
                "fourth",
                "--to",
                "fifth",
                "--public-key",
                &key_hex(0x55),
            ],
        ),
        "rotate",
    );
    // A signed record: a statement by the fixed maintainer (adopted), made with no repository, applied here.
    let listed = trust_json(&repo);
    let (tip, block) = (
        listed
            .get("for_a_statement")
            .get("trust_tip")
            .as_str()
            .to_string(),
        listed
            .get("for_a_statement")
            .get("in_history")
            .as_str()
            .to_string(),
    );
    let desk = support::unique_repo(&format!("{tag}-desk"));
    let statement = desk.join("x.statement");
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
                "sixth",
                "--public-key",
                &key_hex(0x66),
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

/// **A format-9 source** with adds, a removal, a retirement, a rotation and a signed record: the stage answers every trust question as the source does, trust tip included.
#[test]
fn a_format_9_stage_answers_as_the_source_does() {
    let source = rich_source("s5p1-rich");
    let file = export(&source, "s5p1-rich-out");
    let stage = support::unique_repo("s5p1-rich-stage");
    support::init(&stage);
    let output = import(&stage, &file, &["--format", "json"]);
    support::ok(&output, "import");
    let doc = parse(&String::from_utf8_lossy(&output.stdout));
    assert_eq!(doc.get("schema_version").as_str(), "trust-import-v1");
    assert!(doc.get("imported").as_bool());
    assert!(!doc.get("resumed").as_bool());
    assert_eq!(
        doc.get("trust_tip").as_str(),
        trust_json(&source).get("trust_tip").as_str()
    );
    let expected = trust_json(&source).get("chain").as_array().len();
    assert!(
        format!("{:?}", doc.get("transitions")).contains(&expected.to_string()),
        "{:?} transitions, expected {expected}",
        doc.get("transitions")
    );
    assert_eq!(
        trust_answers(&stage),
        trust_answers(&source),
        "the same trust record"
    );
    let states: std::collections::BTreeMap<String, String> = doc
        .get("keys")
        .as_array()
        .iter()
        .map(|key| {
            (
                key.get("key_id").as_str().to_string(),
                key.get("state").as_str().to_string(),
            )
        })
        .collect();
    assert_eq!(states["second"], "removed");
    assert_eq!(states["third"], "retired");
    assert_eq!(states["fourth"], "retired", "a rotation retires its `from`");
    assert_eq!(states["fifth"], "adopted");
    assert_eq!(states["sixth"], "adopted");
    // The stage verifies (nothing in it to check but its trust).
    assert_eq!(plain(&stage, &["verify"]).status.code(), Some(0));
    // A repeat after the last write: exactly this record, nothing written.
    let before = support::store_bytes(&stage);
    let again = import(&stage, &file, &["--format", "json"]);
    support::ok(&again, "the repeat");
    assert!(
        !parse(&String::from_utf8_lossy(&again.stdout))
            .get("imported")
            .as_bool()
    );
    assert!(
        support::store_bytes(&stage) == before,
        "a repeat writes nothing"
    );
}

/// **A never-upgraded source** (no chain), into a format-8 stage and into a format-9 one.
#[test]
fn a_never_upgraded_source_imports_into_any_format() {
    let source = support::unique_repo("s5p1-f8");
    support::init_at_format(&source, 8);
    add(&source, "first", 0x11);
    add(&source, "second", 0x22);
    support::ok(
        &plain(
            &source,
            &["trust", "maintainer", "remove", "--key-id", "first"],
        ),
        "remove",
    );
    let file = export(&source, "s5p1-f8-out");
    for format in [8u8, 9] {
        let stage = support::unique_repo(&format!("s5p1-f8-stage-{format}"));
        if format == 8 {
            support::init_at_format(&stage, 8);
        } else {
            support::init(&stage);
        }
        support::ok(
            &import(&stage, &file, &[]),
            &format!("import into format {format}"),
        );
        assert_eq!(
            trust_answers(&stage),
            trust_answers(&source),
            "format {format}"
        );
        // The removed id stays bound: adding it with another key is refused, as in the source.
        let refused = plain(
            &stage,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "first",
                "--public-key",
                &key_hex(0x99),
            ],
        );
        assert_eq!(
            refused.status.code(),
            Some(1),
            "format {format}: {}",
            text(&refused)
        );
        assert!(
            text(&refused).contains("removed"),
            "format {format}: {}",
            text(&refused)
        );
    }
}

/// **Into a repository with a trust record: refused, and `.prikk` byte for byte unchanged**; and a chain into a format-8 stage names the upgrade.
#[test]
fn only_into_a_repository_with_no_trust_record_and_a_chain_needs_format_9() {
    let source = rich_source("s5p1-guard");
    let file = export(&source, "s5p1-guard-out");
    let with_record = support::unique_repo("s5p1-guard-stage");
    support::init(&with_record);
    add(&with_record, "mine", 0x77);
    let message = refusal_of(&with_record, &file, "trust-record-exists");
    assert!(message.contains("already has a trust record"), "{message}");
    let old = support::unique_repo("s5p1-guard-old");
    support::init_at_format(&old, 8);
    let message = refusal_of(&old, &file, "chain-needs-upgrade");
    assert!(message.contains("prikk format upgrade"), "{message}");
}

/// **A damaged file, and a file whose chain does not derive, write nothing.**
#[test]
fn a_bad_file_writes_nothing() {
    let source = rich_source("s5p1-bad");
    let file = export(&source, "s5p1-bad-out");
    let stage = support::unique_repo("s5p1-bad-stage");
    support::init(&stage);
    let scratch = support::unique_repo("s5p1-bad-files");
    // Damaged: every byte flipped is refused, and a cut.
    let bytes = std::fs::read(&file).unwrap();
    let before = support::store_bytes(&stage);
    for at in (0..bytes.len()).step_by(7) {
        let mut bad = bytes.clone();
        bad[at] ^= 0x01;
        let path = scratch.join("bad.trust");
        std::fs::write(&path, &bad).unwrap();
        assert_eq!(
            import(&stage, &path, &[]).status.code(),
            Some(1),
            "byte {at}"
        );
    }
    let cut = scratch.join("cut.trust");
    std::fs::write(&cut, &bytes[..bytes.len() - 5]).unwrap();
    refusal_of(&stage, &cut, "input-undecodable");
    assert!(support::store_bytes(&stage) == before);
    // A whole file whose chain does not derive: the second record's previous hash is not the first's.
    let mut record = TrustRecordFile::decode(&bytes).unwrap();
    record.chain[1].previous_record_hash[0] ^= 1;
    let broken = scratch.join("broken.trust");
    std::fs::write(&broken, record.encode().unwrap()).unwrap();
    let message = refusal_of(&stage, &broken, "imported-chain-does-not-derive");
    assert!(message.contains("nothing was written"), "{message}");
    // A chain that retires a key the record never adopted.
    let mut record = TrustRecordFile::decode(&bytes).unwrap();
    record.chain.truncate(1);
    record.chain[0].action = TransitionAction::Retire {
        key_id: "nobody".to_string(),
        point: prikk_store::TrustPoint { refs: Vec::new() },
        reason: None,
    };
    let unlinked = scratch.join("unlinked.trust");
    std::fs::write(&unlinked, record.encode().unwrap()).unwrap();
    refusal_of(&stage, &unlinked, "imported-chain-does-not-derive");
    // The same, with a trusted id the record binds no key for.
    let mut record = TrustRecordFile::decode(&bytes).unwrap();
    record.policy = Some(vec!["unbound".to_string()]);
    let unbound = scratch.join("unbound.trust");
    std::fs::write(&unbound, record.encode().unwrap()).unwrap();
    refusal_of(&stage, &unbound, "imported-chain-does-not-derive");
}

/// **A source with a root epoch and a chain** (made format 8, two keys adopted, then upgraded and a transition recorded): the file holds keys, a policy and a chain, and a chain
/// that does not derive leaves the stage with **no key written**: the keys are what an import writes first, so this is the case a write-before-derive would show.
#[test]
fn a_chain_that_does_not_derive_leaves_no_key_behind() {
    let source = support::unique_repo("s5p1-epoch");
    support::init_at_format(&source, 8);
    add(&source, "first", 0x11);
    add(&source, "second", 0x22);
    support::ok(&plain(&source, &["format", "upgrade"]), "format upgrade");
    add(&source, "third", 0x33);
    let file = export(&source, "s5p1-epoch-out");
    let bytes = std::fs::read(&file).unwrap();
    let mut record = TrustRecordFile::decode(&bytes).unwrap();
    assert_eq!(record.keys.len(), 2, "the root epoch's keys");
    assert_eq!(record.chain.len(), 1);
    // The good file imports and answers as the source does.
    let good = support::unique_repo("s5p1-epoch-good");
    support::init(&good);
    support::ok(&import(&good, &file, &[]), "import");
    assert_eq!(trust_answers(&good), trust_answers(&source));
    // The same file with its chain's link broken is refused, and no key was written.
    record.chain[0].previous_record_hash[0] ^= 1;
    let scratch = support::unique_repo("s5p1-epoch-bad");
    let broken = scratch.join("broken.trust");
    std::fs::write(&broken, record.encode().unwrap()).unwrap();
    let stage = support::unique_repo("s5p1-epoch-stage");
    support::init(&stage);
    refusal_of(&stage, &broken, "imported-chain-does-not-derive");
    assert!(
        !stage.join(".prikk/trust/keys.container").exists()
            || std::fs::read_dir(stage.join(".prikk/trust"))
                .unwrap()
                .all(|entry| {
                    let path = entry.unwrap().path();
                    !path.is_file()
                        || std::fs::metadata(&path).unwrap().len() == 0
                        || path.file_name().unwrap() == "transitions.container"
                }),
        "no trust container holds anything"
    );
}

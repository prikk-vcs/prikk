//! 0.60.0 J-4b (RFC 174 §4.6): `bundle verify --format json`, `bundle-verify-v1`.
//!
//! * **The document says what the text says:** the same bundle verified as text and as JSON agrees on the ref, the RefState, the tip, the object count, the author-key
//!   count, and the manifest (the format number and the tool version the text prints); a bundle with no manifest (a `PBNDL002`'s absence is the text's `manifest: not
//!   present`) is `manifest: null`. **Red control** (by hand, `.git-exclude/logs/0.60.0-J-3-J-4/red-control-J4b-counts-swapped.log`): the two counts swapped in the
//!   emitter.
//! * **It verifies structure only, and says so:** `note` is the text's own sentence, and holds "no signature is cryptographically verified".
//! * **A damaged bundle is a `refusal-v1`** with its id, on stdout beside the prose on stderr, and nothing is written; **no repository is needed** (the directory it
//!   runs in is empty before and after).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;
use crate::support::json::{Value, parse};
use std::path::PathBuf;

fn bundle_path(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("j4b-verify-{tag}-{}.bin", support::unique_suffix()))
}

fn export(tag: &str) -> (PathBuf, PathBuf) {
    let source = support::unique_repo(&format!("j4b-{tag}"));
    support::init(&source);
    support::generation(&source, "heads/main", "a.txt", b"hello\n", "genesis");
    let bundle = bundle_path(tag);
    support::ok(
        &support::prikk(&source)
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
        "bundle export",
    );
    (source, bundle)
}

fn line<'a>(text: &'a str, key: &str) -> &'a str {
    text.lines()
        .find_map(|l| l.strip_prefix(key))
        .unwrap_or_else(|| panic!("no {key:?} line in {text}"))
}

#[test]
fn the_document_says_what_the_text_says_and_needs_no_repository() {
    let (source, bundle) = export("good");
    let dir = support::unique_repo("j4b-no-repo");
    let run = |extra: &[&str]| {
        support::prikk(&dir)
            .args(["bundle", "verify", "--input", bundle.to_str().unwrap()])
            .args(extra)
            .output()
            .unwrap()
    };
    let text_out = run(&[]);
    support::ok(&text_out, "bundle verify");
    let json_out = run(&["--format", "json"]);
    support::ok(&json_out, "bundle verify --format json");
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        0,
        "nothing written, no repository"
    );
    let text = String::from_utf8_lossy(&text_out.stdout).to_string();
    let json = parse(&String::from_utf8_lossy(&json_out.stdout));
    assert_eq!(json.get("schema_version").as_str(), "bundle-verify-v1");
    assert_eq!(
        json.get("ref_name").as_str(),
        line(&text, "bundle verifies: ")
    );
    assert_eq!(json.get("ref_state_id").as_str(), line(&text, "RefState: "));
    assert_eq!(
        json.get("tip_block_id").as_str(),
        line(&text, "tip block: ")
    );
    let number = |key: &str| match json.get(key) {
        Value::Number(n) => n.clone(),
        other => panic!("{key} is {other:?}"),
    };
    assert_eq!(number("object_count"), line(&text, "objects: "));
    let key_count = line(&text, "author key material: ")
        .split(' ')
        .next()
        .unwrap();
    assert_eq!(number("author_key_count"), key_count);
    let manifest = json.get("manifest");
    assert!(!manifest.is_null(), "a PBNDL003 export carries a manifest");
    match manifest.get("repository_format") {
        Value::Number(n) => assert_eq!(n, line(&text, "repository format: ")),
        other => panic!("repository_format is {other:?}"),
    }
    assert_eq!(
        manifest.get("tool_version").as_str(),
        line(&text, "tool version: ")
    );
    // the note is the text's sentence
    assert_eq!(
        format!("note: {}", json.get("note").as_str()),
        text.lines()
            .find(|l| l.starts_with("note: this checks"))
            .expect("the text's note line")
    );
    let _ = std::fs::remove_dir_all(source);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_file(bundle);
}

#[test]
fn the_note_says_no_signature_is_verified() {
    let (source, bundle) = export("note");
    let dir = support::unique_repo("j4b-note");
    let out = support::prikk(&dir)
        .args([
            "bundle",
            "verify",
            "--input",
            bundle.to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    support::ok(&out, "bundle verify --format json");
    let json = parse(&String::from_utf8_lossy(&out.stdout));
    let note = json.get("note").as_str();
    assert!(
        note.contains("no signature is cryptographically verified"),
        "{note}"
    );
    assert!(note.contains("not yet a trusted one"), "{note}");
    let _ = std::fs::remove_dir_all(source);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_file(bundle);
}

#[test]
fn a_damaged_bundle_is_refusal_v1_with_its_id_and_writes_nothing() {
    let (source, bundle) = export("damaged");
    let mut bytes = std::fs::read(&bundle).unwrap();
    bytes[0..8].copy_from_slice(b"XXXXXXXX");
    let damaged = bundle_path("damaged-file");
    std::fs::write(&damaged, &bytes).unwrap();
    let dir = support::unique_repo("j4b-damaged");
    let out = support::prikk(&dir)
        .args([
            "bundle",
            "verify",
            "--input",
            damaged.to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let json = parse(&String::from_utf8_lossy(&out.stdout));
    assert_eq!(json.get("schema_version").as_str(), "refusal-v1");
    let id = json.get("refusal").as_str();
    assert_eq!(
        id, "input-undecodable",
        "a damaged bundle has an id of its own"
    );
    assert_eq!(json.get("command").as_str(), "bundle-verify");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("invalid bundle magic"),
        "the prose stays on stderr"
    );
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    let _ = std::fs::remove_dir_all(source);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_file(bundle);
    let _ = std::fs::remove_file(damaged);
}

#[test]
fn format_takes_json_only_and_once() {
    let dir = support::unique_repo("j4b-usage");
    for args in [
        vec!["--format", "xml"],
        vec!["--format", "json", "--format", "json"],
    ] {
        let out = support::prikk(&dir)
            .args(["bundle", "verify", "--input", "nowhere.bin"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{:?}", out);
    }
    let _ = std::fs::remove_dir_all(dir);
}

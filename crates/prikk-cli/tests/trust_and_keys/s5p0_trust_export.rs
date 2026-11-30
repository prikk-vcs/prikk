//! 0.61.0 Series 5 part 0, through the compiled binary: **`trust export <file>`** (RFC 172 §8 item 3).
//!
//! * It writes the source's **whole trust record**: the root epoch's adopted ids, **every key bound** (a removed id stays bound), and the chain's records. It carries no history and no seed.
//! * It **reads no seed** (the seed variables point at nothing) and opens the repository for reading only.
//! * It works for a **never-upgraded** source (no chain) and for a format-9 one.
//! * It refuses a repository with no trust record, a torn tail, and an existing file.
//!
//! **Red control** (`.git-exclude/logs/0.61.0-series-5/red-control-part0-*.log`): an export that drops the removed ids' bindings.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use prikk_store::TrustRecordFile;

use crate::support;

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

/// A command with the seed variables pointing at nothing: an export that reads a seed fails here.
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

fn out(tag: &str) -> PathBuf {
    let dir = support::unique_repo(tag);
    dir.join("record.trust")
}

/// A format-9 source: three keys adopted by transitions, one removed, one retired.
fn format_9_source(tag: &str) -> PathBuf {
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
    repo
}

/// **A format-9 source**: the record holds the root epoch, every bound key (the removed `second` and the retired `third` too), and all five transitions, byte for byte.
#[test]
fn a_format_9_source_exports_its_whole_record_and_reads_no_seed() {
    let repo = format_9_source("s5p0-f9");
    let file = out("s5p0-f9-out");
    let output = plain(&repo, &["trust", "export", file.to_str().unwrap()]);
    support::ok(&output, "export");
    let said = text(&output);
    assert!(said.contains("trust record written"), "{said}");
    let record = TrustRecordFile::decode(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(
        record.chain.len(),
        6,
        "the fixed maintainer's add, three adds, a remove and a retire"
    );
    // In format 9 every adoption is a chain record: the root epoch is empty (no policy, no keys), and every id is bound by an `add` in the chain, the removed
    // and the retired ones too.
    assert!(
        record.policy.is_none() && record.keys.is_empty(),
        "{record:?}"
    );
    let added: Vec<String> = record
        .chain
        .iter()
        .filter_map(|r| match &r.action {
            prikk_store::TransitionAction::Add { key_id, .. } => Some(key_id.clone()),
            _ => None,
        })
        .collect();
    for id in [support::MAINTAINER_KEY_ID, "second", "third", "fourth"] {
        assert!(
            added.iter().any(|a| a == id),
            "{id} is bound by an add: {added:?}"
        );
    }
    // The records are the container's own, byte for byte: every frame of the container is in the file, whole.
    let exported = std::fs::read(&file).unwrap();
    let container = std::fs::read(repo.join(".prikk/trust/transitions.container")).unwrap();
    let (mut at, mut frames) = (0, 0);
    while at < container.len() {
        let body_len = usize::try_from(u64::from_be_bytes(
            container[at + 10..at + 18].try_into().unwrap(),
        ))
        .unwrap();
        let frame = &container[at..at + 50 + body_len];
        assert!(
            exported.windows(frame.len()).any(|window| window == frame),
            "the container's frame at {at} is in the file"
        );
        at += frame.len();
        frames += 1;
    }
    assert_eq!(frames, record.chain.len());
}

/// **A never-upgraded source** (format 8, no chain): the policy and its keys, no transition.
#[test]
fn a_never_upgraded_source_exports_its_root_epoch() {
    let repo = support::unique_repo("s5p0-f8");
    support::init_at_format(&repo, 8);
    add(&repo, "first", 0x11);
    add(&repo, "second", 0x22);
    support::ok(
        &plain(
            &repo,
            &["trust", "maintainer", "remove", "--key-id", "first"],
        ),
        "remove",
    );
    let file = out("s5p0-f8-out");
    support::ok(
        &plain(&repo, &["trust", "export", file.to_str().unwrap()]),
        "export",
    );
    let record = TrustRecordFile::decode(&std::fs::read(&file).unwrap()).unwrap();
    assert!(record.chain.is_empty(), "no chain in a format-8 repository");
    assert_eq!(record.policy.as_deref(), Some(&["second".to_string()][..]));
    let bound: Vec<&str> = record.keys.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(
        bound,
        vec!["first", "second"],
        "the removed id stays bound, in adoption order"
    );
}

/// A repository that never adopted a key has no record to export; an existing file is never overwritten; and a torn tail is refused.
#[test]
fn the_refusals() {
    let empty = support::unique_repo("s5p0-empty");
    support::init(&empty);
    let file = out("s5p0-empty-out");
    let refused = plain(&empty, &["trust", "export", file.to_str().unwrap()]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(!file.exists());
    let repo = format_9_source("s5p0-refuse");
    let existing = out("s5p0-refuse-out");
    std::fs::write(&existing, b"mine").unwrap();
    let refused = plain(&repo, &["trust", "export", existing.to_str().unwrap()]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert_eq!(std::fs::read(&existing).unwrap(), b"mine");
    // A torn tail on the chain.
    let container = repo.join(".prikk/trust/transitions.container");
    let mut bytes = std::fs::read(&container).unwrap();
    let keep = bytes.clone();
    bytes.extend_from_slice(&keep[..keep.len().min(30)]);
    std::fs::write(&container, &bytes).unwrap();
    let again = out("s5p0-refuse-out2");
    let refused = plain(&repo, &["trust", "export", again.to_str().unwrap()]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(
        text(&refused).contains("prikk doctor --repair-tails"),
        "{}",
        text(&refused)
    );
    assert!(!again.exists());
}

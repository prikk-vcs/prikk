//! 0.61.0 Series 3 part 1, through the compiled binary: **`trust maintainer retire` and `rotate` write one unsigned chain record and read no seed.**
//!
//! * `retire --key-id K [--at <ref>=<block> …] [--reason <text>]`: with no `--at` the point is **every local ref's current tip** (heads and tags, tip block and tip
//!   ref-state); with `--at` only the named refs, each resolved to the **latest ref-state whose target is the block**. **A block that was never the tip of its ref is
//!   refused**, naming `prikk log --ref <ref>`, and nothing is written.
//! * `rotate --from K1 --to K2 --public-key <hex>`: one record; K1 retired at the point, K2 adopted from it. K2 passes `add`'s two checks.
//! * **An id that is not adopted** (unknown, removed or already retired) **is refused**, each saying which; the last adopted key is refused.
//! * **In a format-6, 7 or 8 repository both refuse, naming `prikk format upgrade`, and write nothing.**
//! * **Neither reads a seed**: the seed variables point at nothing, and both still work.
//!
//! **Red controls** (`.git-exclude/logs/0.61.0-series-3/red-control-part1-*.log`): a verb that writes in format 8; an `--at` that takes any block; a verb that reads
//! a seed; a retire that does not check the id is adopted.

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

fn key_hex(seed: u8) -> String {
    support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
}

/// A `trust maintainer …` command with the seed variables pointing at nothing: **a verb that reads a seed fails here**.
fn trust(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_SEED_FILE", "/definitely/not/a/seed")
        .env("PRIKK_MAINTAINER_KEY_ID", "nobody")
        .env("PRIKK_AUTHOR_SEED_FILE", "/definitely/not/a/seed")
        .args(["trust", "maintainer"])
        .args(args)
        .output()
        .unwrap()
}

fn add(repo: &Path, key_id: &str, seed: u8) {
    support::ok(
        &trust(
            repo,
            &["add", "--key-id", key_id, "--public-key", &key_hex(seed)],
        ),
        "add",
    );
}

fn list_json(repo: &Path) -> Value {
    let output = trust(repo, &["list", "--format", "json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output));
    parse(&String::from_utf8_lossy(&output.stdout))
}

fn adopted(repo: &Path) -> Vec<String> {
    list_json(repo)
        .get("keys")
        .as_array()
        .iter()
        .map(|key| key.get("key_id").as_str().to_string())
        .collect()
}

fn chain_actions(repo: &Path) -> Vec<String> {
    list_json(repo)
        .get("chain")
        .as_array()
        .iter()
        .map(|record| record.get("action").as_str().to_string())
        .collect()
}

fn container(repo: &Path) -> PathBuf {
    repo.join(".prikk/trust/transitions.container")
}

/// A format-9 repository with one sealed generation and the fixed maintainer adopted (record 1); `second` adopted as record 2.
fn repository(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"hello\n", "genesis");
    add(&repo, "second", 0x22);
    repo
}

fn tip_block(repo: &Path, reference: &str) -> String {
    let log = support::prikk(repo)
        .args(["log", "--ref", reference, "--format", "json"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&log.stdout).to_string();
    let start = said.find("\"block_id\": \"").expect("a block") + "\"block_id\": \"".len();
    said[start..start + 64].to_string()
}

fn record(repo: &Path, seq: usize) -> Value {
    list_json(repo).get("chain").as_array()[seq - 1].clone()
}

/// **The default point is every local ref's current tip**, with its ref-state; the reason is recorded; the key leaves the adopted set; no seed is read.
#[test]
fn retire_records_the_current_tips_and_the_reason() {
    let repo = repository("s3p1-retire");
    support::ok(
        &support::tag_create(&repo, "tags/v1", "heads/main"),
        "a tag, so the point lists a head and a tag",
    );
    let output = trust(
        &repo,
        &[
            "retire",
            "--key-id",
            "second",
            "--reason",
            "lost with the laptop",
        ],
    );
    support::ok(&output, "retire at the current tips");
    let said = text(&output);
    assert!(said.contains("retired maintainer key: second"), "{said}");
    assert!(said.contains("current tip"), "{said}");
    assert_eq!(
        adopted(&repo),
        vec![support::MAINTAINER_KEY_ID],
        "a retired key is no longer adopted"
    );
    assert_eq!(chain_actions(&repo), vec!["add", "add", "retire"]);
    let retire = record(&repo, 3);
    assert_eq!(retire.get("key_id").as_str(), "second");
    assert_eq!(retire.get("reason").as_str(), "lost with the laptop");
    assert!(retire.get("signed_by").is_null(), "unsigned");
    let point = retire.get("point").as_array();
    let names: Vec<&str> = point.iter().map(|r| r.get("ref").as_str()).collect();
    assert_eq!(
        names,
        vec!["heads/main", "tags/v1"],
        "heads and tags, sorted"
    );
    let main = &point[0];
    assert_eq!(
        main.get("tip_block").as_str(),
        tip_block(&repo, "heads/main")
    );
    assert!(
        !main.get("tip_ref_state").is_null(),
        "a point carries its ref-state"
    );
    assert!(!point[1].get("tip_ref_state").is_null());
    // The text list says why.
    let listed = text(&trust(&repo, &["list"]));
    assert!(
        listed.contains("retire second (reason: lost with the laptop)"),
        "{listed}"
    );
}

/// A retirement with no reason has none; an empty or control-character reason is refused and writes nothing.
#[test]
fn a_reason_is_optional_and_clean() {
    let repo = repository("s3p1-reason");
    let before = std::fs::read(container(&repo)).unwrap();
    for bad in ["", "two\nlines", "tab\there"] {
        let output = trust(&repo, &["retire", "--key-id", "second", "--reason", bad]);
        assert_eq!(output.status.code(), Some(1), "{bad:?}: {}", text(&output));
        assert!(
            text(&output).contains("reason"),
            "{bad:?}: {}",
            text(&output)
        );
    }
    let too_long = "x".repeat(1025);
    let output = trust(
        &repo,
        &["retire", "--key-id", "second", "--reason", &too_long],
    );
    assert_eq!(output.status.code(), Some(1), "{}", text(&output));
    assert_eq!(
        std::fs::read(container(&repo)).unwrap(),
        before,
        "nothing was written"
    );
    support::ok(
        &trust(&repo, &["retire", "--key-id", "second"]),
        "no reason",
    );
    assert!(record(&repo, 3).get("reason").is_null());
}

/// **`--at <ref>=<block>` resolves to the latest ref-state whose target is the block**; a block that was never the tip of the ref is refused, naming `log --ref`.
#[test]
fn at_names_a_tip_the_ref_once_held() {
    let repo = repository("s3p1-at");
    let first = tip_block(&repo, "heads/main");
    support::generation(&repo, "heads/main", "b.txt", b"more\n", "second");
    let second = tip_block(&repo, "heads/main");
    assert_ne!(first, second);
    // Never a tip: a well-formed id the ref never held.
    let before = std::fs::read(container(&repo)).unwrap();
    let bogus = "ab".repeat(32);
    let output = trust(
        &repo,
        &[
            "retire",
            "--key-id",
            "second",
            "--at",
            &format!("heads/main={bogus}"),
        ],
    );
    assert_eq!(output.status.code(), Some(1), "{}", text(&output));
    let said = text(&output);
    assert!(
        said.contains(&format!("{bogus} was never the tip of heads/main")),
        "{said}"
    );
    assert!(
        said.contains("prikk log --positions --ref heads/main"),
        "{said}"
    );
    assert_eq!(
        std::fs::read(container(&repo)).unwrap(),
        before,
        "nothing was written"
    );
    // A malformed one is a usage error.
    for bad in ["heads/main", "heads/main=zz", "=abc"] {
        let output = trust(&repo, &["retire", "--key-id", "second", "--at", bad]);
        assert_eq!(output.status.code(), Some(2), "{bad}: {}", text(&output));
    }
    // An earlier tip is accepted: the point names that block, and only that ref.
    let output = trust(
        &repo,
        &[
            "retire",
            "--key-id",
            "second",
            "--at",
            &format!("heads/main={first}"),
        ],
    );
    support::ok(&output, "retire at an earlier tip");
    assert!(
        text(&output).contains("point you named"),
        "{}",
        text(&output)
    );
    let point = record(&repo, 3).get("point").clone();
    let refs = point.as_array();
    assert_eq!(refs.len(), 1, "only the named ref");
    assert_eq!(refs[0].get("tip_block").as_str(), first);
    assert!(!refs[0].get("tip_ref_state").is_null());
}

/// An id that is not adopted is refused, and the three ways it can be not adopted are told apart; the last adopted key is refused.
#[test]
fn only_an_adopted_key_can_be_retired() {
    let repo = repository("s3p1-not-adopted");
    let output = trust(&repo, &["retire", "--key-id", "stranger"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        text(&output).contains("not an adopted key"),
        "{}",
        text(&output)
    );
    support::ok(&trust(&repo, &["retire", "--key-id", "second"]), "retire");
    // A repeat of the very same command (nothing moved since) is the idempotent "after the append" row: it succeeds and writes nothing.
    let before = std::fs::read(container(&repo)).unwrap();
    support::ok(
        &trust(&repo, &["retire", "--key-id", "second"]),
        "the repeat",
    );
    assert_eq!(
        std::fs::read(container(&repo)).unwrap(),
        before,
        "a repeat writes nothing"
    );
    // Once a ref has moved, the same command is a different record, and the key is retired already.
    support::generation(&repo, "heads/main", "later.txt", b"later\n", "later");
    let output = trust(&repo, &["retire", "--key-id", "second"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        text(&output).contains("already retired"),
        "{}",
        text(&output)
    );
    add(&repo, "third", 0x33);
    support::ok(&trust(&repo, &["remove", "--key-id", "third"]), "remove");
    let output = trust(&repo, &["retire", "--key-id", "third"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output).contains("removed"), "{}", text(&output));
    // The last adopted key.
    let output = trust(&repo, &["retire", "--key-id", support::MAINTAINER_KEY_ID]);
    assert_eq!(output.status.code(), Some(1));
    let said = text(&output);
    assert!(
        said.contains("last adopted key") && said.contains("rotate"),
        "{said}"
    );
    assert_eq!(adopted(&repo), vec![support::MAINTAINER_KEY_ID]);
    // A retired key is never adopted again, by `add` either.
    let output = trust(
        &repo,
        &["add", "--key-id", "second", "--public-key", &key_hex(0x22)],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output).contains("retired"), "{}", text(&output));
}

/// **`rotate` is one record**: K1 retired, K2 adopted; K2 passes `add`'s checks.
#[test]
fn rotate_hands_a_place_over_in_one_record() {
    let repo = repository("s3p1-rotate");
    let before = chain_actions(&repo).len();
    let output = trust(
        &repo,
        &[
            "rotate",
            "--from",
            "second",
            "--to",
            "successor",
            "--public-key",
            &key_hex(0x44),
        ],
    );
    support::ok(&output, "rotate");
    assert_eq!(chain_actions(&repo).len(), before + 1, "one record");
    assert_eq!(chain_actions(&repo).last().unwrap(), "rotate");
    let rotate = record(&repo, before + 1);
    assert_eq!(rotate.get("key_id").as_str(), "second");
    assert_eq!(rotate.get("to").as_str(), "successor");
    assert_eq!(rotate.get("public_key").as_str(), key_hex(0x44));
    assert!(!rotate.get("point").is_null());
    assert_eq!(
        adopted(&repo),
        vec![support::MAINTAINER_KEY_ID, "successor"]
    );
    // K2's two checks: a fingerprint-shaped id that is not the key's own (Series 1 part 2).
    let output = trust(
        &repo,
        &[
            "rotate",
            "--from",
            support::MAINTAINER_KEY_ID,
            "--to",
            "ed25519-0123456789abcdef",
            "--public-key",
            &key_hex(0x55),
        ],
    );
    assert_eq!(output.status.code(), Some(1), "{}", text(&output));
    // To an id already adopted, to itself, from one that is not adopted.
    for (from, to) in [
        (support::MAINTAINER_KEY_ID, "successor"),
        (support::MAINTAINER_KEY_ID, support::MAINTAINER_KEY_ID),
        ("second", "other"),
    ] {
        let output = trust(
            &repo,
            &[
                "rotate",
                "--from",
                from,
                "--to",
                to,
                "--public-key",
                &key_hex(0x66),
            ],
        );
        assert_eq!(
            output.status.code(),
            Some(1),
            "{from} to {to}: {}",
            text(&output)
        );
    }
    // The old id stays bound: it cannot come back as a rotation target either.
    let output = trust(
        &repo,
        &[
            "rotate",
            "--from",
            support::MAINTAINER_KEY_ID,
            "--to",
            "second",
            "--public-key",
            &key_hex(0x22),
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output).contains("retired"), "{}", text(&output));
}

/// **In a format-6, 7 or 8 repository both verbs refuse, naming `prikk format upgrade`, and write nothing.**
#[test]
fn older_formats_refuse_and_write_nothing() {
    for format in [6u8, 7, 8] {
        let repo = support::unique_repo(&format!("s3p1-old-{format}"));
        support::init_at_format(&repo, format);
        add(&repo, support::MAINTAINER_KEY_ID, 0x11);
        add(&repo, "second", 0x22);
        let snapshot = |repo: &Path| -> Vec<(String, Vec<u8>)> {
            let mut files = Vec::new();
            let mut stack = vec![repo.join(".prikk")];
            while let Some(dir) = stack.pop() {
                for entry in std::fs::read_dir(&dir).unwrap() {
                    let path = entry.unwrap().path();
                    if path.is_dir() {
                        stack.push(path);
                    } else {
                        files.push((path.display().to_string(), std::fs::read(&path).unwrap()));
                    }
                }
            }
            files.sort();
            files
        };
        let before = snapshot(&repo);
        for args in [
            vec!["retire", "--key-id", "second"],
            vec![
                "rotate",
                "--from",
                "second",
                "--to",
                "new",
                "--public-key",
                &key_hex(0x77),
            ],
        ] {
            let output = trust(&repo, &args);
            assert_eq!(
                output.status.code(),
                Some(1),
                "format {format} {args:?}: {}",
                text(&output)
            );
            let said = text(&output);
            assert!(
                said.contains("prikk format upgrade"),
                "format {format}: {said}"
            );
            assert!(
                said.contains(&format!("format-{format}")),
                "format {format}: {said}"
            );
        }
        assert_eq!(
            snapshot(&repo),
            before,
            "format {format}: nothing was written"
        );
        assert!(
            !container(&repo).exists(),
            "format {format}: no chain container"
        );
    }
}

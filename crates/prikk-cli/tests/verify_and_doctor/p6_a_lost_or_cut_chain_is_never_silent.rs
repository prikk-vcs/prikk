//! 0.61.0 release prep P6 item 2 (external review 064, finding 2), through the compiled binary: **a chain file that is lost or cut is never silent.**
//!
//! The reproduction as written: a repository whose **root epoch** holds a key, whose chain adds a second key and **retires the first (reason "key lost")**. Before P6, deleting
//! `trust/transitions.container` made the derivation fall back to the root epoch: `verify` and `doctor` exited 0 saying nothing, and the retired key was adopted again; cutting the
//! file at a record boundary did the same. Now **each is `PRIKK-TRUST-CHAIN-BROKEN`**: the chain's witness (`trust/witness.container`, outside the chain file) records its length and
//! trust tip after each append, so a chain that is missing, shorter than its witness, or whose record there is another is refused; the key is not adopted (every trust reader fails
//! closed), and `verify` and `doctor` fail, naming the sound-copy sequence.
//!
//! * **The crash rows:** a kill between the chain's append and the witness's leaves the chain one ahead, **which is accepted** and which the next writer completes first; two ahead is
//!   `CHAIN-BROKEN`. A torn witness tail is a torn tail (`doctor --repair-tails` cuts it).
//! * **What it does not catch:** a consistent rewrite of both files (RFC 172 §3A's self-attesting case).
//!
//! **Red controls** (`.git-exclude/logs/release-0.61.0-prep-P6/red-control-p6-2-*.log`): the derivation ignoring the witness; the derivation accepting a chain two ahead.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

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
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_SEED_FILE", "/definitely/not/a/seed")
        .env("PRIKK_MAINTAINER_KEY_ID", "nobody")
        .args(args)
        .output()
        .unwrap()
}

fn add(repo: &Path, id: &str, seed: u8) {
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

/// The finding's repository: the root epoch holds `first`; the chain adds `second` and retires `first`, reason "key lost". Returns the repository.
fn the_repository(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init_at_format(&repo, 8);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    add(&repo, "first", 0x11);
    support::ok(&run(&repo, &["format", "upgrade"]), "format upgrade");
    add(&repo, "second", 0x22);
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "retire",
                "--key-id",
                "first",
                "--reason",
                "key lost",
            ],
        ),
        "retire",
    );
    repo
}

/// What is adopted while the chain is whole: the fixed maintainer (the root epoch), and `second`; `first` (the root epoch's, retired) is not.
fn expected_adopted() -> String {
    format!("{},second", support::MAINTAINER_KEY_ID)
}

fn chain(repo: &Path) -> PathBuf {
    repo.join(".prikk/trust/transitions.container")
}

fn witness(repo: &Path) -> PathBuf {
    repo.join(".prikk/trust/witness.container")
}

/// The byte offset where each frame of a container of `PTRU…` frames begins (and the end).
fn boundaries(bytes: &[u8]) -> Vec<usize> {
    let mut out = vec![0];
    let mut at = 0;
    while at < bytes.len() {
        let body_len = usize::try_from(u64::from_be_bytes(
            bytes[at + 10..at + 18].try_into().unwrap(),
        ))
        .unwrap();
        at += 50 + body_len;
        out.push(at);
    }
    out
}

/// What a person reads: the key is not adopted, and nothing in the repository says it is.
fn adopted_now(repo: &Path) -> Option<String> {
    let listed = run(repo, &["trust", "maintainer", "list", "--format", "json"]);
    if listed.status.code() != Some(0) {
        return None;
    }
    Some(
        parse(&String::from_utf8_lossy(&listed.stdout))
            .get("keys")
            .as_array()
            .iter()
            .map(|key| key.get("key_id").as_str().to_string())
            .collect::<Vec<_>>()
            .join(","),
    )
}

/// Every reader and writer refuses, naming the finding and the sound-copy sequence; the retired key is not adopted.
fn assert_chain_broken(repo: &Path, what: &str) {
    let verify = run(repo, &["verify"]);
    assert_eq!(verify.status.code(), Some(1), "{what}: {}", text(&verify));
    assert!(
        text(&verify).contains("PRIKK-TRUST-CHAIN-BROKEN"),
        "{what}: {}",
        text(&verify)
    );
    let doctor = run(repo, &["doctor"]);
    assert!(
        text(&doctor).contains("PRIKK-TRUST-CHAIN-BROKEN"),
        "{what}: doctor names the finding: {}",
        text(&doctor)
    );
    assert_ne!(
        doctor.status.code(),
        Some(0),
        "{what}: doctor fails: {}",
        text(&doctor)
    );
    let listed = run(repo, &["trust", "maintainer", "list"]);
    assert_eq!(listed.status.code(), Some(1), "{what}: {}", text(&listed));
    assert!(
        text(&listed).contains("sound-copy sequence"),
        "{what}: {}",
        text(&listed)
    );
    assert!(
        !text(&listed).contains("first  ") && adopted_now(repo).is_none(),
        "{what}: the retired key is not adopted: {}",
        text(&listed)
    );
    // A writer fails closed too, writing nothing.
    let before = support::store_bytes(repo);
    let refused = run(
        repo,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            "third",
            "--public-key",
            &key_hex(0x33),
        ],
    );
    assert_eq!(refused.status.code(), Some(1), "{what}: {}", text(&refused));
    assert!(
        support::store_bytes(repo) == before,
        "{what}: a refusal writes nothing"
    );
}

/// **The finding as written: the chain file deleted, and the chain file cut at a record boundary.**
#[test]
fn a_deleted_or_cut_chain_file_is_chain_broken_and_the_retired_key_is_not_adopted() {
    // Whole: the retired key is out, and verify and doctor are quiet.
    let repo = the_repository("p6-whole");
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(0));
    assert_eq!(
        adopted_now(&repo).as_deref(),
        Some(expected_adopted().as_str())
    );
    // (1) Deleted.
    let whole = std::fs::read(chain(&repo)).unwrap();
    std::fs::remove_file(chain(&repo)).unwrap();
    assert_chain_broken(&repo, "the chain file deleted");
    // (2) Cut at a record boundary (the retirement is gone).
    let cuts = boundaries(&whole);
    assert_eq!(cuts.len(), 3, "two records");
    for (at, what) in [(cuts[1], "cut after record 1"), (0, "cut to nothing")] {
        let repo = the_repository("p6-cut");
        std::fs::write(chain(&repo), &whole_of(&repo)[..at]).unwrap();
        assert_chain_broken(&repo, what);
    }
    // (3) Written again from the same bytes: whole.
    std::fs::write(chain(&repo), &whole).unwrap();
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(0));
    assert_eq!(
        adopted_now(&repo).as_deref(),
        Some(expected_adopted().as_str())
    );
}

fn whole_of(repo: &Path) -> Vec<u8> {
    std::fs::read(chain(repo)).unwrap()
}

/// **A last record replaced by another that links to the same previous record** (the chain file cut, and written again with a different retirement): the chain is sound from its
/// own root, and **only the witness, outside the file, knows the tip was another**. (A copy of the repository's own `.prikk/` taken earlier, with the chain file of a later state,
/// is the same case.)
#[test]
fn a_last_record_that_is_not_the_one_the_witness_recorded_is_chain_broken() {
    let repo = the_repository("p6-swapped");
    // The same repository, with a different reason for the retirement: record 1 is identical, record 2 links to it and is another.
    let donor = support::unique_repo("p6-swapped-donor");
    support::init_at_format(&donor, 8);
    support::generation(&donor, "heads/main", "a.txt", b"a\n", "genesis");
    add(&donor, "first", 0x11);
    support::ok(&run(&donor, &["format", "upgrade"]), "format upgrade");
    add(&donor, "second", 0x22);
    support::ok(
        &run(
            &donor,
            &[
                "trust",
                "maintainer",
                "retire",
                "--key-id",
                "first",
                "--reason",
                "another reason",
            ],
        ),
        "retire",
    );
    let ours = std::fs::read(chain(&repo)).unwrap();
    let theirs = std::fs::read(chain(&donor)).unwrap();
    let (our_cuts, their_cuts) = (boundaries(&ours), boundaries(&theirs));
    assert_eq!(
        ours[..our_cuts[1]],
        theirs[..their_cuts[1]],
        "record 1 is the same record"
    );
    assert_ne!(
        ours[our_cuts[1]..],
        theirs[their_cuts[1]..],
        "record 2 is another"
    );
    let mut swapped = ours[..our_cuts[1]].to_vec();
    swapped.extend_from_slice(&theirs[their_cuts[1]..]);
    std::fs::write(chain(&repo), &swapped).unwrap();
    // Sound from its own root: without the witness it would derive.
    let verify = run(&repo, &["verify"]);
    assert_eq!(verify.status.code(), Some(1), "{}", text(&verify));
    assert!(
        text(&verify).contains("PRIKK-TRUST-CHAIN-BROKEN"),
        "{}",
        text(&verify)
    );
    assert!(
        text(&verify).contains("is not the one its witness recorded"),
        "{}",
        text(&verify)
    );
}

/// **The crash rows.** A chain one record ahead of its witness (a kill between the two appends) is accepted and completed by the next writer; two ahead is `CHAIN-BROKEN`;
/// a torn witness tail refuses a writer and `doctor --repair-tails` cuts it.
#[test]
fn the_chain_may_be_one_ahead_of_its_witness_and_no_more() {
    let repo = the_repository("p6-ahead");
    let witness_bytes = std::fs::read(witness(&repo)).unwrap();
    let cuts = boundaries(&witness_bytes);
    assert_eq!(
        cuts.len(),
        3,
        "two witness records (the epoch's first record is the chain's)"
    );
    // One ahead: accepted by every reader.
    std::fs::write(witness(&repo), &witness_bytes[..cuts[1]]).unwrap();
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(0));
    assert_eq!(
        adopted_now(&repo).as_deref(),
        Some(expected_adopted().as_str())
    );
    // The next writer completes the witness first, then appends.
    add(&repo, "third", 0x33);
    let healed = std::fs::read(witness(&repo)).unwrap();
    assert_eq!(
        boundaries(&healed).len(),
        4,
        "the missing record, then the new one"
    );
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(0));
    // Two ahead: broken.
    std::fs::write(witness(&repo), &healed[..boundaries(&healed)[1]]).unwrap();
    assert_chain_broken(&repo, "two ahead");
    // No witness at all, with a chain of two: broken. (A chain of one with no witness is one ahead: indistinguishable from a kill, and accepted.)
    std::fs::remove_file(witness(&repo)).unwrap();
    assert_chain_broken(&repo, "the witness lost");
    // A torn witness tail: a torn tail like every other.
    std::fs::write(witness(&repo), &healed).unwrap();
    let mut torn = healed.clone();
    torn.extend_from_slice(&healed[..20]);
    std::fs::write(witness(&repo), &torn).unwrap();
    assert_eq!(
        run(&repo, &["verify"]).status.code(),
        Some(0),
        "a torn tail is a warning"
    );
    let before = support::store_bytes(&repo);
    let refused = run(
        &repo,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            "fourth",
            "--public-key",
            &key_hex(0x44),
        ],
    );
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(
        text(&refused).contains("prikk doctor --repair-tails"),
        "{}",
        text(&refused)
    );
    assert!(support::store_bytes(&repo) == before);
    support::ok(&run(&repo, &["doctor", "--repair-tails"]), "repair");
    assert_eq!(std::fs::read(witness(&repo)).unwrap(), healed);
    add(&repo, "fourth", 0x44);
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(0));
}

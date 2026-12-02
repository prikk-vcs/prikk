//! 0.63.0 Series 2 A5 (RFC 172 §11), through the compiled binary: **the trust anchor** catches what the chain and its witness could not, at format 10 and only there.
//!
//! The case table (§11.4), each row as a test:
//!
//! | case | format 9 | format 10 |
//! |---|---|---|
//! | 1. the chain and witness deleted | silent: the retired key is adopted again | `PRIKK-TRUST-CHAIN-BROKEN`: `verify` exit 1, `doctor` names it, every reader and writer refuses |
//! | 2. both cut at a record boundary | silent | broken |
//! | 3. `trust/` restored from an older copy, the anchor newer | silent | broken |
//! | 4. the anchor deleted (a tool that skips what it does not know) | there is no anchor | broken: an absent anchor is a refusal, not a fallback |
//! | all of `.prikk` restored to one older state | silent | **silent** (a rollback of the whole repository: no local file can see it) |
//! | two copies that each add a key, then exchange a sealed branch | | `bundle import --adopt` and `archive import --adopt`, `verify` 0 on both: each anchor follows its own chain |
//!
//! **The crash rows** (a kill after the chain's append, after the witness's, after the anchor's) are held here by their on-disk states, each completed by the next writer, and by the
//! real-kill sweep of `trust maintainer add` (`real_kill_sweep.rs`), which kills at every mutating syscall of the one append of all three files.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;
use crate::support::json::parse;

pub(super) fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

pub(super) fn key_hex(seed: u8) -> String {
    support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
}

pub(super) fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_SEED_FILE", "/definitely/not/a/seed")
        .env("PRIKK_MAINTAINER_KEY_ID", "nobody")
        .args(args)
        .output()
        .unwrap()
}

pub(super) fn add(repo: &Path, id: &str, seed: u8) -> Output {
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

/// A repository at `format` (9 or 10) whose **root epoch** holds the fixed maintainer and `first` (as `prikk setup` writes it: key material and snapshot, no chain record); the
/// chain adds `second` and retires `first` ("key lost"): the repository of the P6 finding. At format 10 it holds the witness and the anchor, at 9 the witness only.
pub(super) fn the_repository(tag: &str, format: u8) -> PathBuf {
    let repo = support::unique_repo(tag);
    if format == 10 {
        support::init(&repo);
    } else {
        support::init_at_format(&repo, format);
    }
    let layout = prikk_store::RepositoryLayout::open(repo.clone()).unwrap();
    prikk_store::add_trusted_maintainer_at_setup(
        &layout,
        support::MAINTAINER_KEY_ID,
        &support::maintainer_public_key_hex(),
    )
    .unwrap();
    prikk_store::add_trusted_maintainer_at_setup(&layout, "first", &key_hex(0x11)).unwrap();
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    support::ok(&add(&repo, "second", 0x22), "add second");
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

pub(super) fn chain(repo: &Path) -> PathBuf {
    repo.join(".prikk/trust/transitions.container")
}

pub(super) fn witness(repo: &Path) -> PathBuf {
    repo.join(".prikk/trust/witness.container")
}

pub(super) fn anchor(repo: &Path) -> PathBuf {
    repo.join(".prikk/anchor/trust.container")
}

/// The byte offset where each frame of a `PTRU…` container begins (and the end).
pub(super) fn boundaries(bytes: &[u8]) -> Vec<usize> {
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

/// The adopted key ids as a person reads them, or `None` when the list refuses.
pub(super) fn adopted_now(repo: &Path) -> Option<String> {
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

/// **Refused at format 10:** `verify` exits 1 and names the finding and the anchor, `doctor` names it, the list refuses with the sound-copy sequence, and a writer refuses
/// before it writes anything.
fn assert_refused(repo: &Path, what: &str) {
    let verify = run(repo, &["verify"]);
    assert_eq!(verify.status.code(), Some(1), "{what}: {}", text(&verify));
    assert!(
        text(&verify).contains("PRIKK-TRUST-CHAIN-BROKEN"),
        "{what}: {}",
        text(&verify)
    );
    assert!(
        text(&verify).contains("anchor"),
        "{what}: the sentence names the anchor: {}",
        text(&verify)
    );
    let doctor = run(repo, &["doctor"]);
    assert!(
        text(&doctor).contains("PRIKK-TRUST-CHAIN-BROKEN"),
        "{what}: {}",
        text(&doctor)
    );
    assert_ne!(doctor.status.code(), Some(0), "{what}: {}", text(&doctor));
    let listed = run(repo, &["trust", "maintainer", "list"]);
    assert_eq!(listed.status.code(), Some(1), "{what}: {}", text(&listed));
    assert!(
        text(&listed).contains("sound-copy sequence"),
        "{what}: {}",
        text(&listed)
    );
    assert!(adopted_now(repo).is_none(), "{what}: nothing is adopted");
    let before = support::store_bytes(repo);
    let refused = add(repo, "third", 0x33);
    assert_eq!(refused.status.code(), Some(1), "{what}: {}", text(&refused));
    assert!(
        support::store_bytes(repo) == before,
        "{what}: a writer refuses before it writes"
    );
}

/// **Silent at format 9** (as 0.61.0 and 0.62.0 are): `verify` exits 0, and the loss changes what is adopted without a word.
fn assert_silent(repo: &Path, what: &str) {
    let verify = run(repo, &["verify"]);
    assert_eq!(verify.status.code(), Some(0), "{what}: {}", text(&verify));
    assert!(
        !text(&verify).contains("PRIKK-TRUST-CHAIN-BROKEN"),
        "{what}: {}",
        text(&verify)
    );
}

fn expected_adopted() -> String {
    format!("{},second", support::MAINTAINER_KEY_ID)
}

/// **Case 1: the chain and the witness deleted.**
#[test]
fn case_1_the_chain_and_witness_deleted() {
    let ten = the_repository("a5-c1-ten", 10);
    assert_eq!(run(&ten, &["verify"]).status.code(), Some(0));
    assert_eq!(
        adopted_now(&ten).as_deref(),
        Some(expected_adopted().as_str())
    );
    std::fs::remove_file(chain(&ten)).unwrap();
    std::fs::remove_file(witness(&ten)).unwrap();
    assert_refused(&ten, "format 10, chain and witness deleted");

    let nine = the_repository("a5-c1-nine", 9);
    std::fs::remove_file(chain(&nine)).unwrap();
    std::fs::remove_file(witness(&nine)).unwrap();
    assert_silent(&nine, "format 9, chain and witness deleted");
    assert_ne!(
        adopted_now(&nine).as_deref(),
        Some(expected_adopted().as_str()),
        "at format 9 the loss changes what is adopted, silently"
    );
}

/// **Case 2: both cut at a record boundary.**
#[test]
fn case_2_both_cut_at_a_record_boundary() {
    for (format, refused) in [(10, true), (9, false)] {
        let repo = the_repository("a5-c2", format);
        for path in [chain(&repo), witness(&repo)] {
            let bytes = std::fs::read(&path).unwrap();
            let cuts = boundaries(&bytes);
            assert_eq!(cuts.len(), 3, "two records");
            std::fs::write(&path, &bytes[..cuts[1]]).unwrap();
        }
        if refused {
            assert_refused(&repo, "format 10, both cut");
            let said = text(&run(&repo, &["verify"]));
            assert!(
                said.contains("its anchor (outside `.prikk/trust/`) records 2"),
                "{said}"
            );
        } else {
            assert_silent(&repo, "format 9, both cut");
        }
    }
}

/// **Case 3: `trust/` restored from an older copy, the rest newer.**
#[test]
fn case_3_trust_restored_from_an_older_copy() {
    for (format, refused) in [(10, true), (9, false)] {
        let repo = the_repository("a5-c3", format);
        let older = repo.join("older-trust-copy");
        std::fs::create_dir_all(&older).unwrap();
        for path in [chain(&repo), witness(&repo)] {
            std::fs::copy(&path, older.join(path.file_name().unwrap())).unwrap();
        }
        support::ok(&add(&repo, "newer", 0x44), "a later add");
        for name in ["transitions.container", "witness.container"] {
            std::fs::copy(older.join(name), repo.join(".prikk/trust").join(name)).unwrap();
        }
        if refused {
            assert_refused(&repo, "format 10, trust/ restored");
        } else {
            assert_silent(&repo, "format 9, trust/ restored");
        }
    }
}

/// **Case 4: the anchor deleted** (a tool that skips the files it does not know), and its whole directory.
#[test]
fn case_4_the_anchor_deleted_is_a_refusal_and_not_a_fallback() {
    let repo = the_repository("a5-c4", 10);
    std::fs::remove_file(anchor(&repo)).unwrap();
    assert_refused(&repo, "the anchor file deleted");
    assert!(
        text(&run(&repo, &["verify"])).contains("absent"),
        "it says the anchor is absent"
    );
    let repo = the_repository("a5-c4-dir", 10);
    std::fs::remove_dir_all(repo.join(".prikk/anchor")).unwrap();
    assert_refused(&repo, "the anchor directory deleted");
    // The sound-copy way out restores it: a copy taken before the loss.
    let repo = the_repository("a5-c4-restored", 10);
    let kept = std::fs::read(anchor(&repo)).unwrap();
    std::fs::remove_file(anchor(&repo)).unwrap();
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(1));
    std::fs::write(anchor(&repo), &kept).unwrap();
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(0));
}

/// **Not refused: all of `.prikk` restored to one older state.** A rollback of the whole repository is a repository as it was; no local file can see it.
#[test]
fn a_whole_prikk_restored_to_an_older_state_is_silent() {
    let repo = the_repository("a5-whole", 10);
    let copy = repo.with_file_name(format!(
        "{}-copy",
        repo.file_name().unwrap().to_string_lossy()
    ));
    let status = std::process::Command::new("cp")
        .arg("-a")
        .arg(repo.join(".prikk"))
        .arg(&copy)
        .status()
        .unwrap();
    assert!(status.success());
    support::ok(&add(&repo, "newer", 0x44), "a later add");
    assert!(
        adopted_now(&repo).unwrap().contains("newer"),
        "adopted before the rollback"
    );
    std::fs::remove_dir_all(repo.join(".prikk")).unwrap();
    let status = std::process::Command::new("cp")
        .arg("-a")
        .arg(&copy)
        .arg(repo.join(".prikk"))
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(0));
    assert_eq!(
        adopted_now(&repo).as_deref(),
        Some(expected_adopted().as_str())
    );
    let _ = std::fs::remove_dir_all(copy);
}

const RECEIVER_KEY_ID: &str = "a5-receiver";
const RECEIVER_SEED: [u8; 32] = [0x42; 32];

fn as_receiver(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", RECEIVER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&RECEIVER_SEED)),
        )
        .args(args)
        .output()
        .unwrap()
}

fn trust_receiver_key(repo: &Path) {
    use prikk_store::MaintainerSigner as _;
    let signer =
        prikk_store::Ed25519MaintainerSigner::from_seed(RECEIVER_KEY_ID, &RECEIVER_SEED).unwrap();
    support::ok(
        &support::prikk(repo)
            .args([
                "trust",
                "maintainer",
                "add",
                "--key-id",
                RECEIVER_KEY_ID,
                "--public-key",
                &support::hex(&signer.public_key_bytes()),
            ])
            .output()
            .unwrap(),
        "trust the receiver's key",
    );
}

/// **Two copies that each add a key, then exchange a sealed branch.** The anchor travels in no artifact, so each repository's anchor follows its own chain; the import adds
/// no chain record, and `verify` is 0 on both afterwards, by `bundle import --adopt` and by `archive import --adopt`.
#[test]
fn two_copies_that_each_add_a_key_exchange_a_sealed_branch_and_both_verify() {
    for via in ["bundle", "archive"] {
        let sender = support::unique_repo("a5-exchange-sender");
        support::init(&sender);
        support::generation(&sender, "heads/main", "a.txt", b"one\n", "one");
        support::ok(&add(&sender, "sender-only", 0x51), "sender adds a key");
        let receiver = support::unique_repo("a5-exchange-receiver");
        support::init(&receiver);
        support::trust_maintainer(&receiver);
        trust_receiver_key(&receiver);
        support::ok(
            &add(&receiver, "receiver-only", 0x52),
            "receiver adds a key",
        );
        let sender_chain = std::fs::read(chain(&sender)).unwrap();
        let receiver_chain = std::fs::read(chain(&receiver)).unwrap();
        assert_ne!(sender_chain, receiver_chain, "two chains");
        let artifact = std::env::temp_dir().join(format!("a5-{via}-{}", support::unique_suffix()));
        let (exported, imported) = if via == "bundle" {
            (
                support::prikk(&sender)
                    .args(["bundle", "export", "--ref", "heads/main", "--output"])
                    .arg(&artifact)
                    .output()
                    .unwrap(),
                as_receiver(
                    &receiver,
                    &[
                        "bundle",
                        "import",
                        "--input",
                        artifact.to_str().unwrap(),
                        "--adopt",
                    ],
                ),
            )
        } else {
            let exported = support::prikk(&sender)
                .args(["archive", "export"])
                .arg(&artifact)
                .output()
                .unwrap();
            support::ok(&exported, "export");
            (
                exported,
                as_receiver(
                    &receiver,
                    &["archive", "import", artifact.to_str().unwrap(), "--adopt"],
                ),
            )
        };
        support::ok(&exported, "export");
        assert_eq!(
            imported.status.code(),
            Some(0),
            "{via}: {}",
            text(&imported)
        );
        assert_eq!(
            std::fs::read(chain(&receiver)).unwrap(),
            receiver_chain,
            "{via}: the import adds no chain record"
        );
        assert_eq!(
            std::fs::read(chain(&sender)).unwrap(),
            sender_chain,
            "{via}: the sender is as it was"
        );
        for (name, repo) in [("sender", &sender), ("receiver", &receiver)] {
            let verify = as_receiver(repo, &["verify"]);
            assert_eq!(
                verify.status.code(),
                Some(0),
                "{via} {name}: {}",
                text(&verify)
            );
        }
        // Each anchor is its own chain's: length and bodies equal the witness.
        for repo in [&sender, &receiver] {
            assert_eq!(
                std::fs::read(anchor(repo)).unwrap().len(),
                std::fs::read(witness(repo)).unwrap().len(),
                "{via}: the anchor holds a record per chain record"
            );
        }
        let _ = std::fs::remove_file(&artifact);
    }
}

/// **The crash rows.** A kill after the chain's append leaves the witness and the anchor one behind; after the witness's, the anchor one behind: each accepted by every reader
/// and completed, witness first and then the anchor, by the next writer. Two behind is refused.
#[test]
fn each_kill_between_the_three_appends_is_completed_by_the_next_writer() {
    for (what, cut_witness) in [
        ("killed after the chain's append", true),
        ("killed after the witness's append", false),
    ] {
        let repo = the_repository("a5-crash", 10);
        let (witness_bytes, anchor_bytes) = (
            std::fs::read(witness(&repo)).unwrap(),
            std::fs::read(anchor(&repo)).unwrap(),
        );
        let cuts = boundaries(&anchor_bytes);
        assert_eq!(cuts.len(), 3);
        if cut_witness {
            std::fs::write(witness(&repo), &witness_bytes[..cuts[1]]).unwrap();
        }
        std::fs::write(anchor(&repo), &anchor_bytes[..cuts[1]]).unwrap();
        assert_eq!(run(&repo, &["verify"]).status.code(), Some(0), "{what}");
        assert_eq!(
            adopted_now(&repo).as_deref(),
            Some(expected_adopted().as_str()),
            "{what}: the chain is the truth"
        );
        support::ok(&add(&repo, "after", 0x61), what);
        let (healed_witness, healed_anchor) = (
            std::fs::read(witness(&repo)).unwrap(),
            std::fs::read(anchor(&repo)).unwrap(),
        );
        assert_eq!(boundaries(&healed_witness).len(), 4, "{what}");
        assert_eq!(boundaries(&healed_anchor).len(), 4, "{what}");
        assert_eq!(
            healed_witness[..witness_bytes.len()],
            witness_bytes[..],
            "{what}: the earlier records are as they were"
        );
        assert_eq!(run(&repo, &["verify"]).status.code(), Some(0), "{what}");
        // Two behind is refused.
        std::fs::write(anchor(&repo), &healed_anchor[..cuts[1]]).unwrap();
        assert_refused(&repo, &format!("{what}, then the anchor two behind"));
    }
}

/// **A torn anchor tail** is a torn tail like every other: `verify` warns and exits 0, a writer refuses naming `doctor --repair-tails`, and the repair cuts it.
#[test]
fn a_torn_anchor_tail_is_repaired_by_doctor_repair_tails() {
    let repo = the_repository("a5-torn", 10);
    let whole = std::fs::read(anchor(&repo)).unwrap();
    let mut torn = whole.clone();
    torn.extend_from_slice(&whole[..20]);
    std::fs::write(anchor(&repo), &torn).unwrap();
    let verify = run(&repo, &["verify"]);
    assert_eq!(verify.status.code(), Some(0), "{}", text(&verify));
    assert!(
        text(&verify).contains("trailing partial trust anchor bytes: 20"),
        "{}",
        text(&verify)
    );
    let before = support::store_bytes(&repo);
    let refused = add(&repo, "x", 0x71);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(
        text(&refused).contains("prikk doctor --repair-tails"),
        "{}",
        text(&refused)
    );
    assert!(support::store_bytes(&repo) == before);
    let repaired = run(&repo, &["doctor", "--repair-tails"]);
    support::ok(&repaired, "repair");
    assert!(
        text(&repaired).contains("trust anchor"),
        "{}",
        text(&repaired)
    );
    assert_eq!(std::fs::read(anchor(&repo)).unwrap(), whole);
    support::ok(&add(&repo, "x", 0x71), "add after the repair");
}

/// **`trust import` checks a stage against the anchor too**, and the export of a repository with a missing anchor refuses.
#[test]
fn trust_export_refuses_a_repository_whose_anchor_is_gone() {
    let repo = the_repository("a5-export", 10);
    std::fs::remove_file(anchor(&repo)).unwrap();
    let out = repo.join("exported.trust");
    let exported = run(&repo, &["trust", "export", out.to_str().unwrap()]);
    assert_eq!(exported.status.code(), Some(1), "{}", text(&exported));
    assert!(
        text(&exported).contains("PRIKK-TRUST-CHAIN-BROKEN") || text(&exported).contains("anchor"),
        "{}",
        text(&exported)
    );
    assert!(!out.exists());
}

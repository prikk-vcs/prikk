//! 0.61.0 Series 4 part 2, through the compiled binary: **`trust apply`** (RFC 172 §3B, §7 item 4 and §6). A statement made for one repository applies nowhere else, short of a
//! copy, and **every check comes before the first write**: `.prikk` is byte for byte what it was after every refusal.
//!
//! The checks, in order, each with the refusal id a program reads (`--format json` prints `refusal-v1`):
//!
//! | # | check | id | test |
//! |---|---|---|---|
//! | 1 | format 9 | `chain-needs-upgrade` | `an_older_format_refuses_naming_the_upgrade` |
//! | 2 | the statement decodes | `input-undecodable` | `a_changed_statement_never_applies` |
//! | 2 | the signer is adopted at this trust tip (not retired, removed or unknown) | `statement-signer-not-adopted` | `a_signer_that_is_not_adopted_now_refuses` |
//! | 2 | the signature verifies | `statement-signature-invalid` | `a_changed_statement_never_applies` |
//! | 3 | the trust tip is this repository's | `statement-trust-tip-mismatch` | `a_statement_for_another_trust_tip_and_a_replay_refuse` |
//! | 4 | a local ref's history holds the block | `block-not-in-history` | `an_unrelated_repository_with_the_same_trust_tip_refuses`, `a_block_held_only_under_remotes_refuses` |
//! | 5 | the action is valid now | `statement-action-invalid`, or the verbs' own ids | `the_action_must_be_valid_now` |
//!
//! **Red controls** (`.git-exclude/logs/0.61.0-series-4/red-control-part2-*.log`): the tip checked after the append; the ancestry check counting what only `remotes/` holds; the signature checked against any key ever bound to
//! the id, not the one adopted now.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use prikk_store::StatementFile;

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

/// A command with the seed variables pointing at nothing: **`apply` reads no seed**, so none of this may matter to it.
fn plain(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_SEED_FILE", "/definitely/not/a/seed")
        .env("PRIKK_MAINTAINER_KEY_ID", "nobody")
        .env("PRIKK_AUTHOR_SEED_FILE", "/definitely/not/a/seed")
        .args(args)
        .output()
        .unwrap()
}

/// A signer's identity: the fixed maintainer, or one of two others.
#[derive(Clone, Copy)]
enum Signer {
    Fixed,
    Other(u8),
}

impl Signer {
    fn id(self) -> String {
        match self {
            Self::Fixed => support::MAINTAINER_KEY_ID.to_string(),
            Self::Other(seed) => format!("signer-{seed:02x}"),
        }
    }
    fn seed(self) -> [u8; 32] {
        match self {
            Self::Fixed => support::MAINTAINER_SEED,
            Self::Other(seed) => [seed; 32],
        }
    }
}

/// A repository with one sealed block and the fixed maintainer adopted (record 1 of the chain).
fn repository(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    repo
}

/// `(trust tip, tip block)` from `trust maintainer list --format json`'s `for_a_statement`: what a maintainer copies.
fn for_a_statement(repo: &Path) -> (String, String) {
    let listed = plain(repo, &["trust", "maintainer", "list", "--format", "json"]);
    support::ok(&listed, "list");
    let doc = parse(&String::from_utf8_lossy(&listed.stdout));
    let target = doc.get("for_a_statement");
    (
        target.get("trust_tip").as_str().to_string(),
        target.get("in_history").as_str().to_string(),
    )
}

/// A statement file made in a directory that is no repository, by `signer`, from the values `for_a_statement` printed.
fn make_statement(signer: Signer, tip: &str, block: &str, action: &[&str], name: &str) -> PathBuf {
    let dir = support::unique_repo(&format!("s4p2-maker-{name}"));
    let file = dir.join(format!("{name}.statement"));
    let seed_file = support::seed_file(&support::hex(&signer.seed()));
    let mut args = vec!["trust", "statement"];
    args.extend_from_slice(action);
    args.extend_from_slice(&[
        "--trust-tip",
        tip,
        "--in-history",
        block,
        "--out",
        file.to_str().unwrap(),
    ]);
    let made = support::prikk(&dir)
        .env("PRIKK_MAINTAINER_KEY_ID", signer.id())
        .env("PRIKK_MAINTAINER_SEED_FILE", seed_file)
        .args(&args)
        .output()
        .unwrap();
    support::ok(&made, "trust statement");
    file
}

fn add_action(id: &str, seed: u8) -> Vec<String> {
    vec![
        "add".into(),
        "--key-id".into(),
        id.into(),
        "--public-key".into(),
        key_hex(seed),
    ]
}

fn statement_adding(repo: &Path, signer: Signer, id: &str, seed: u8, name: &str) -> PathBuf {
    let (tip, block) = for_a_statement(repo);
    let owned = add_action(id, seed);
    let action: Vec<&str> = owned.iter().map(String::as_str).collect();
    make_statement(signer, &tip, &block, &action, name)
}

fn apply(repo: &Path, file: &Path, extra: &[&str]) -> Output {
    let mut args = vec!["trust", "apply", file.to_str().unwrap()];
    args.extend_from_slice(extra);
    plain(repo, &args)
}

fn adopted(repo: &Path) -> Vec<String> {
    let listed = plain(repo, &["trust", "maintainer", "list", "--format", "json"]);
    parse(&String::from_utf8_lossy(&listed.stdout))
        .get("keys")
        .as_array()
        .iter()
        .map(|key| key.get("key_id").as_str().to_string())
        .collect()
}

/// A refusal's id, from `--format json`, and `.prikk` byte for byte unchanged.
fn assert_refused(repo: &Path, file: &Path, id: &str) -> String {
    let before = support::store_bytes(repo);
    let output = apply(repo, file, &["--format", "json"]);
    assert_eq!(output.status.code(), Some(1), "{id}: {}", text(&output));
    let doc = parse(&String::from_utf8_lossy(&output.stdout));
    assert_eq!(doc.get("schema_version").as_str(), "refusal-v1", "{id}");
    assert_eq!(doc.get("refusal").as_str(), id, "{}", text(&output));
    assert_eq!(doc.get("command").as_str(), "trust-apply");
    assert!(
        support::store_bytes(repo) == before,
        "{id}: a refusal writes nothing"
    );
    doc.get("message").as_str().to_string()
}

/// **The happy path**: applied, one signed record, no seed read, `trust-apply-v1`, and a repeat after the append writes nothing.
#[test]
fn a_statement_applies_once_and_a_repeat_writes_nothing() {
    let repo = repository("s4p2-happy");
    let (tip_before, _) = for_a_statement(&repo);
    let file = statement_adding(&repo, Signer::Fixed, "newcomer", 0x55, "add");
    let output = apply(&repo, &file, &["--format", "json"]);
    support::ok(&output, "apply");
    let doc = parse(&String::from_utf8_lossy(&output.stdout));
    assert_eq!(doc.get("schema_version").as_str(), "trust-apply-v1");
    assert!(doc.get("applied").as_bool());
    assert_eq!(doc.get("action").as_str(), "add");
    assert_eq!(doc.get("key_id").as_str(), "newcomer");
    assert_eq!(doc.get("signed_by").as_str(), support::MAINTAINER_KEY_ID);
    assert_eq!(doc.get("trust_tip_before").as_str(), tip_before);
    let (tip_after, _) = for_a_statement(&repo);
    assert_eq!(doc.get("trust_tip_after").as_str(), tip_after);
    assert_ne!(tip_before, tip_after);
    assert!(adopted(&repo).contains(&"newcomer".to_string()));
    // The chain row is signed.
    let listed = plain(&repo, &["trust", "maintainer", "list", "--format", "json"]);
    let chain = parse(&String::from_utf8_lossy(&listed.stdout));
    let last = chain.get("chain").as_array().last().unwrap().clone();
    assert_eq!(last.get("signed_by").as_str(), support::MAINTAINER_KEY_ID);
    assert_eq!(last.get("statement").get("trust_tip").as_str(), tip_before);
    let verified = plain(&repo, &["verify"]);
    assert_eq!(verified.status.code(), Some(0), "{}", text(&verified));
    // A repeat after a kill: the same file, the last record is its own. Nothing is written.
    let before = support::store_bytes(&repo);
    let again = apply(&repo, &file, &["--format", "json"]);
    support::ok(&again, "the repeat");
    let doc = parse(&String::from_utf8_lossy(&again.stdout));
    assert!(!doc.get("applied").as_bool());
    assert!(
        support::store_bytes(&repo) == before,
        "a repeat writes nothing"
    );
}

/// **An unrelated repository with the same trust tip refuses**: two repositories set up the same way (one key directory) hold the same trust tip; the statement names a block
/// only the first holds.
#[test]
fn an_unrelated_repository_with_the_same_trust_tip_refuses() {
    let first = repository("s4p2-twin-a");
    let second = repository("s4p2-twin-b");
    assert_eq!(
        for_a_statement(&first).0,
        for_a_statement(&second).0,
        "the two repositories hold the same trust record"
    );
    assert_ne!(for_a_statement(&first).1, for_a_statement(&second).1);
    let file = statement_adding(&first, Signer::Fixed, "newcomer", 0x55, "twin");
    let message = assert_refused(&second, &file, "block-not-in-history");
    assert!(message.contains(&for_a_statement(&first).1), "{message}");
    assert!(
        message.contains("--in-history"),
        "the way out names what to ask for: {message}"
    );
    support::ok(
        &apply(&first, &file, &[]),
        "it applies to the repository it was made for",
    );
}

/// **A block held only under `remotes/` refuses**: the second repository received the first's history and holds the block, but no local ref does.
#[test]
fn a_block_held_only_under_remotes_refuses() {
    let first = repository("s4p2-remote-a");
    let second = repository("s4p2-remote-b");
    let bundle = first.join("a.bundle");
    support::ok(
        &plain(
            &first,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                bundle.to_str().unwrap(),
            ],
        ),
        "export",
    );
    support::ok(
        &plain(
            &second,
            &["bundle", "import", "--input", bundle.to_str().unwrap()],
        ),
        "import",
    );
    let file = statement_adding(&first, Signer::Fixed, "newcomer", 0x55, "remote");
    assert_refused(&second, &file, "block-not-in-history");
}

/// A statement for another trust tip refuses, and so does a **replay**: applied, then applied again after another transition.
#[test]
fn a_statement_for_another_trust_tip_and_a_replay_refuse() {
    let repo = repository("s4p2-tip");
    let stale = statement_adding(&repo, Signer::Fixed, "first-key", 0x55, "stale");
    let replayed = statement_adding(&repo, Signer::Fixed, "second-key", 0x56, "replayed");
    support::ok(&apply(&repo, &stale, &[]), "the first applies");
    // `replayed` was made for the trust tip before `stale` moved it.
    let message = assert_refused(&repo, &replayed, "statement-trust-tip-mismatch");
    assert!(message.contains("--trust-tip"), "{message}");
    // The applied one again, after another transition: the tip has moved, so it is refused (not the idempotent repeat).
    support::ok(
        &plain(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "third",
                "--public-key",
                &key_hex(0x57),
            ],
        ),
        "another transition",
    );
    assert_refused(&repo, &stale, "statement-trust-tip-mismatch");
}

/// **A statement by a key that is not adopted now refuses**: unknown, retired, removed. Each is `statement-signer-not-adopted`.
#[test]
fn a_signer_that_is_not_adopted_now_refuses() {
    let repo = repository("s4p2-signer");
    // Unknown.
    let stranger = statement_adding(&repo, Signer::Other(0x60), "newcomer", 0x55, "stranger");
    assert_refused(&repo, &stranger, "statement-signer-not-adopted");
    // Adopted, then removed.
    let removed = Signer::Other(0x61);
    support::ok(
        &plain(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                &removed.id(),
                "--public-key",
                &key_hex(0x61),
            ],
        ),
        "adopt a signer",
    );
    let by_removed = statement_adding(&repo, removed, "newcomer", 0x55, "removed");
    support::ok(
        &plain(
            &repo,
            &["trust", "maintainer", "remove", "--key-id", &removed.id()],
        ),
        "remove it",
    );
    // The tip moved too, but the signer is checked first.
    assert_refused(&repo, &by_removed, "statement-signer-not-adopted");
    // Adopted, then retired.
    let retired = Signer::Other(0x62);
    support::ok(
        &plain(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                &retired.id(),
                "--public-key",
                &key_hex(0x62),
            ],
        ),
        "adopt another",
    );
    let by_retired = statement_adding(&repo, retired, "newcomer", 0x55, "retired");
    support::ok(
        &plain(
            &repo,
            &["trust", "maintainer", "retire", "--key-id", &retired.id()],
        ),
        "retire it",
    );
    assert_refused(&repo, &by_retired, "statement-signer-not-adopted");
}

/// **A statement whose bytes were changed refuses**: every byte (the checksum), and every signed field re-framed so the file is whole and the signature is not.
#[test]
fn a_changed_statement_never_applies() {
    let repo = repository("s4p2-changed");
    let file = statement_adding(&repo, Signer::Fixed, "newcomer", 0x55, "changed");
    let bytes = std::fs::read(&file).unwrap();
    let before = support::store_bytes(&repo);
    let scratch = support::unique_repo("s4p2-changed-files");
    for at in 0..bytes.len() {
        let mut bad = bytes.clone();
        bad[at] ^= 0x01;
        let path = scratch.join("bad.statement");
        std::fs::write(&path, &bad).unwrap();
        let output = apply(&repo, &path, &[]);
        assert_eq!(
            output.status.code(),
            Some(1),
            "byte {at}: {}",
            text(&output)
        );
    }
    assert!(
        support::store_bytes(&repo) == before,
        "no change applied anything"
    );
    // Each field changed, the frame rebuilt: whole, and the signature does not cover it.
    let sound = StatementFile::decode(&bytes).unwrap();
    let mutations: Vec<(&str, StatementFile)> = {
        let mut out = Vec::new();
        let mut a = sound.clone();
        if let prikk_store::TransitionAction::Add { key_id, .. } = &mut a.action {
            *key_id = "another".to_string();
        }
        out.push(("the action's key id", a));
        let mut b = sound.clone();
        if let prikk_store::TransitionAction::Add { public_key, .. } = &mut b.action {
            public_key[0] ^= 1;
        }
        out.push(("the action's public key", b));
        let mut c = sound.clone();
        c.signing.statement.trust_tip[0] ^= 1;
        out.push(("the trust tip", c));
        let mut d = sound.clone();
        d.signing.statement.in_history = prikk_object::ObjectId::from_bytes([9; 32]);
        out.push(("the block", d));
        let mut e = sound.clone();
        e.signing.signature[0] ^= 1;
        out.push(("the signature", e));
        out
    };
    for (what, changed) in mutations {
        let path = scratch.join("changed.statement");
        std::fs::write(&path, changed.encode().unwrap()).unwrap();
        assert_refused(&repo, &path, "statement-signature-invalid");
        let _ = what;
    }
    // Garbage is undecodable.
    let garbage = scratch.join("garbage.statement");
    std::fs::write(&garbage, b"not a statement").unwrap();
    assert_refused(&repo, &garbage, "input-undecodable");
}

/// **The action must be valid now**, by the one-step verbs' rules: a key id of the derived shape that is not the key's own, a key already adopted, removing a key that is not.
#[test]
fn the_action_must_be_valid_now() {
    let repo = repository("s4p2-action");
    let (tip, block) = for_a_statement(&repo);
    let misleading = make_statement(
        Signer::Fixed,
        &tip,
        &block,
        &[
            "add",
            "--key-id",
            "ed25519-0123456789abcdef",
            "--public-key",
            &key_hex(0x55),
        ],
        "misleading",
    );
    assert_refused(&repo, &misleading, "maintainer-key-id-not-the-keys");
    let stranger = make_statement(
        Signer::Fixed,
        &tip,
        &block,
        &["remove", "--key-id", "never-adopted"],
        "stranger",
    );
    assert_refused(&repo, &stranger, "statement-action-invalid");
    let last = make_statement(
        Signer::Fixed,
        &tip,
        &block,
        &["remove", "--key-id", support::MAINTAINER_KEY_ID],
        "last",
    );
    let message = assert_refused(&repo, &last, "last-maintainer-key");
    assert!(message.contains("last adopted key"), "{message}");
}

/// **A retire applies from the point the statement fixes**, and the point must name things this repository holds.
#[test]
fn a_retirement_statement_applies_from_its_own_point() {
    let repo = repository("s4p2-retire");
    support::ok(
        &plain(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "ops",
                "--public-key",
                &key_hex(0x22),
            ],
        ),
        "adopt ops",
    );
    let (tip, block) = for_a_statement(&repo);
    let log = plain(
        &repo,
        &[
            "log",
            "--positions",
            "--ref",
            "heads/main",
            "--format",
            "json",
        ],
    );
    let doc = parse(&String::from_utf8_lossy(&log.stdout));
    let state = doc.get("blocks").as_array()[0]
        .get("ref_state_id")
        .as_str()
        .to_string();
    let at = format!("heads/main={block}:{state}");
    let file = make_statement(
        Signer::Fixed,
        &tip,
        &block,
        &[
            "retire",
            "--key-id",
            "ops",
            "--reason",
            "by statement",
            "--at",
            &at,
        ],
        "retire",
    );
    support::ok(&apply(&repo, &file, &[]), "apply the retirement");
    assert!(!adopted(&repo).contains(&"ops".to_string()));
    // A point that names a block this repository does not hold is refused. (Another key is adopted first: with the fixed maintainer the last, the rules refuse it
    // before the point is read, as `last-maintainer-key`.)
    support::ok(
        &plain(
            &repo,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "spare",
                "--public-key",
                &key_hex(0x77),
            ],
        ),
        "adopt a spare key",
    );
    let (tip, block) = for_a_statement(&repo);
    let bogus = format!("heads/main={}:{}", "ee".repeat(32), "ff".repeat(32));
    let wrong = make_statement(
        Signer::Fixed,
        &tip,
        &block,
        &[
            "retire",
            "--key-id",
            support::MAINTAINER_KEY_ID,
            "--at",
            &bogus,
        ],
        "bogus",
    );
    assert_refused(&repo, &wrong, "statement-action-invalid");
}

/// A repository that has not been upgraded refuses, naming the upgrade, writing nothing.
#[test]
fn an_older_format_refuses_naming_the_upgrade() {
    let source = repository("s4p2-format-source");
    let file = statement_adding(&source, Signer::Fixed, "newcomer", 0x55, "format");
    let old = support::unique_repo("s4p2-format-8");
    support::init_at_format(&old, 8);
    let message = assert_refused(&old, &file, "chain-needs-upgrade");
    assert!(message.contains("prikk format upgrade"), "{message}");
}

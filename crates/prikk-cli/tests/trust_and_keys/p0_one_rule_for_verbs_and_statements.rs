//! 0.61.0 release prep, P0 item 1, through the compiled binary: **the rules of a trust change are one function** (`trust::rules::check_action` in the store), called by
//! `trust maintainer add`, `remove`, `retire` and `rotate` and by `trust apply`.
//!
//! * `each_refusal_a_verb_raises_a_statement_raises_too`: the class test. Every refusal of the one function (the store lists them: `ACTION_REFUSAL_NAMES`) has a row
//!   here with the verb's command and the statement for the same change on the same repository. **The verb's own id (a misleading id, a bound id) is the
//!   statement's; a refusal the verb raises with no id is `statement-action-invalid`.** The store's class test (`every_refusal_has_a_case_for_each_caller`) holds that
//!   this table is complete.
//! * `a_removed_id_of_a_repository_never_upgraded_stays_bound`: a repository moved from format 8 has the removed id in its key container and **no chain**; the verbs
//!   and a statement alike refuse a different key under it. (Before this item `rotate` and `trust apply` asked only the chain's bindings.)
//!
//! **Red controls** (`.git-exclude/logs/release-0.61.0-prep/red-control-p0-1-*.log`): a rule removed from the one function fails the verb's row and the statement's row
//! together; the derivation binding the key container's ids only when a chain exists fails the second test for `rotate` and for `trust apply`.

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

/// A command with the seed variables pointing at nothing: neither a verb of this kind nor `apply` reads a seed.
fn plain(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_SEED_FILE", "/definitely/not/a/seed")
        .env("PRIKK_MAINTAINER_KEY_ID", "nobody")
        .env("PRIKK_AUTHOR_SEED_FILE", "/definitely/not/a/seed")
        .args(args)
        .output()
        .unwrap()
}

/// The signer of every statement here: the maintainer a fresh repository adopts, or one added by id.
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

fn adopt(repo: &Path, id: &str, seed: u8) {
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
        "adopt",
    );
}

/// `(trust tip, tip block)` from `trust maintainer list --format json`: what a maintainer copies into a statement.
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

/// `heads/main=<block>:<ref-state>`: a point a retirement or rotation statement can name.
fn a_point(repo: &Path, block: &str) -> String {
    let log = plain(
        repo,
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
    format!("heads/main={block}:{state}")
}

fn make_statement(signer: Signer, repo: &Path, action: &[&str], name: &str) -> PathBuf {
    let (tip, block) = for_a_statement(repo);
    let dir = support::unique_repo(&format!("p0-maker-{name}"));
    let file = dir.join(format!("{name}.statement"));
    let seed_file = support::seed_file(&support::hex(&signer.seed()));
    let mut args = vec!["trust", "statement"];
    args.extend_from_slice(action);
    args.extend_from_slice(&[
        "--trust-tip",
        &tip,
        "--in-history",
        &block,
        "--out",
        file.to_str().unwrap(),
    ]);
    let made = support::prikk(&dir)
        .env("PRIKK_MAINTAINER_KEY_ID", signer.id())
        .env("PRIKK_MAINTAINER_SEED_FILE", seed_file)
        .args(&args)
        .output()
        .unwrap();
    support::ok(&made, &format!("trust statement ({name})"));
    file
}

/// What a command refused with: its exit code, the refusal id when it printed `refusal-v1`, and its text.
struct Said {
    code: Option<i32>,
    id: Option<String>,
    text: String,
}

fn said(output: &Output) -> Said {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let id = stdout
        .contains("refusal-v1")
        .then(|| parse(&stdout).get("refusal").as_str().to_string());
    Said {
        code: output.status.code(),
        id,
        text: text(output),
    }
}

/// The verb's words for a change. Only `add` has `--format json` (the id a refusal has shows there: `refused` is the fallback of a refusal with none); the other
/// verbs print their text.
fn verb(repo: &Path, args: &[&str]) -> Said {
    let mut full = vec!["trust", "maintainer"];
    full.extend_from_slice(args);
    if args.first() == Some(&"add") {
        full.extend_from_slice(&["--format", "json"]);
    }
    said(&plain(repo, &full))
}

/// `trust apply` of a statement for the same change.
fn statement(repo: &Path, signer: Signer, action: &[&str], name: &str) -> Said {
    let file = make_statement(signer, repo, action, name);
    let before = support::store_bytes(repo);
    let output = plain(
        repo,
        &["trust", "apply", file.to_str().unwrap(), "--format", "json"],
    );
    assert!(
        support::store_bytes(repo) == before,
        "{name}: a refused statement writes nothing"
    );
    said(&output)
}

/// A repository with one block, the fixed maintainer, `ops` (adopted), `gone` (removed) and `old` (retired).
fn repository(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    adopt(&repo, "ops", 0x22);
    adopt(&repo, "gone", 0x33);
    adopt(&repo, "old", 0x44);
    support::ok(
        &plain(
            &repo,
            &["trust", "maintainer", "remove", "--key-id", "gone"],
        ),
        "remove gone",
    );
    support::ok(
        &plain(
            &repo,
            &[
                "trust",
                "maintainer",
                "retire",
                "--key-id",
                "old",
                "--reason",
                "left",
            ],
        ),
        "retire old",
    );
    repo
}

/// One row of the class test: the change as the verb's arguments (after `trust maintainer`), as the statement's (after `trust statement`), and what each says.
struct Row {
    /// The `ActionRefusal` variant the row holds (`ACTION_REFUSAL_NAMES`).
    variant: &'static str,
    verb: Vec<String>,
    statement: Vec<String>,
    /// The verb: exit code, the id it prints (if it prints one), a phrase of its text.
    verb_code: i32,
    verb_id: Option<&'static str>,
    verb_says: &'static str,
    /// The statement: the id it must refuse with, and a phrase of its text.
    statement_id: Option<&'static str>,
    statement_says: &'static str,
}

fn strings(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_string()).collect()
}

fn rows(point: &str) -> Vec<Row> {
    let k = |seed: u8| key_hex(seed);
    let fixed = support::MAINTAINER_KEY_ID;
    let mut rows = Vec::new();
    let mut push =
        |variant, verb: Vec<String>, statement: Vec<String>, expect: [&'static str; 5]| {
            // expect: verb exit, verb id, verb phrase, statement id, statement phrase ("" = none)
            rows.push(Row {
                variant,
                verb,
                statement,
                verb_code: expect[0].parse().unwrap(),
                verb_id: (!expect[1].is_empty()).then_some(expect[1]),
                verb_says: expect[2],
                statement_id: (!expect[3].is_empty()).then_some(expect[3]),
                statement_says: expect[4],
            });
        };
    let both = |args: &[&str]| (strings(args), strings(args));
    // key: an id of the derived shape that is not the key's own.
    let (v, s) = both(&[
        "add",
        "--key-id",
        "ed25519-0123456789abcdef",
        "--public-key",
        &k(0x55),
    ]);
    push(
        "key",
        v,
        s,
        [
            "1",
            "maintainer-key-id-not-the-keys",
            "fingerprint",
            "maintainer-key-id-not-the-keys",
            "fingerprint",
        ],
    );
    // key: a case-insensitive collision with an adopted id (no id of its own: the failure is the same text from both).
    let (v, s) = both(&["add", "--key-id", "OPS", "--public-key", &k(0x66)]);
    push(
        "key",
        v,
        s,
        [
            "1",
            "refused",
            "case-insensitive maintainer key id collision",
            "refused",
            "case-insensitive maintainer key id collision",
        ],
    );
    let (v, s) = both(&["add", "--key-id", "old", "--public-key", &k(0x44)]);
    push(
        "retired",
        v,
        s,
        [
            "1",
            "refused",
            "retired by transition",
            "statement-action-invalid",
            "retired by transition",
        ],
    );
    let (v, s) = both(&["add", "--key-id", "gone", "--public-key", &k(0x77)]);
    push(
        "bound",
        v,
        s,
        [
            "1",
            "maintainer-key-id-bound-to-removed-key",
            "removed",
            "maintainer-key-id-bound-to-removed-key",
            "removed",
        ],
    );
    let (v, s) = both(&["add", "--key-id", "ops", "--public-key", &k(0x77)]);
    push(
        "bound",
        v,
        s,
        [
            "1",
            "maintainer-key-id-adopted-with-different-key",
            "already adopted",
            "maintainer-key-id-adopted-with-different-key",
            "already adopted",
        ],
    );
    // already-adopted: the verb is idempotent (exit 0, nothing to say); a statement for it is refused.
    let (v, s) = both(&["add", "--key-id", "ops", "--public-key", &k(0x22)]);
    push(
        "already-adopted",
        v,
        s,
        ["0", "", "", "statement-action-invalid", "already adopted"],
    );
    // not-adopted: `retire` and `rotate` refuse (and `remove` of an id that is not adopted is nothing to do: a statement for it is refused).
    let retire_of = |id: &str| -> (Vec<String>, Vec<String>) {
        (
            strings(&["retire", "--key-id", id]),
            strings(&["retire", "--key-id", id, "--at", point]),
        )
    };
    let (v, s) = retire_of("nobody");
    push(
        "not-adopted",
        v,
        s,
        [
            "1",
            "",
            "is not an adopted key",
            "statement-action-invalid",
            "is not an adopted key",
        ],
    );
    let (v, s) = retire_of("old");
    push(
        "not-adopted",
        v,
        s,
        [
            "1",
            "",
            "was already retired",
            "statement-action-invalid",
            "was already retired",
        ],
    );
    let (v, s) = both(&["remove", "--key-id", "nobody"]);
    push(
        "not-adopted",
        v,
        s,
        [
            "0",
            "",
            "",
            "statement-action-invalid",
            "is not an adopted key",
        ],
    );
    // 0.68.0 Series 3b: `remove` of a retired key is a refusal for the verb as well (what it signed before its point still counts), one sentence with the statement's.
    let (v, s) = both(&["remove", "--key-id", "old"]);
    push(
        "not-adopted",
        v,
        s,
        [
            "1",
            "",
            "`remove` cannot change a retired key",
            "statement-action-invalid",
            "`remove` cannot change a retired key",
        ],
    );
    // reason: a retirement's reason may not hold a control character.
    push(
        "reason",
        strings(&["retire", "--key-id", "ops", "--reason", "a\tb"]),
        strings(&[
            "retire", "--key-id", "ops", "--reason", "a\tb", "--at", point,
        ]),
        [
            "1",
            "",
            "control character",
            "statement-action-invalid",
            "control character",
        ],
    );
    // rotate: to itself, to an adopted id, to a retired id.
    let rotate = |from: &str, to: &str, seed: u8| -> (Vec<String>, Vec<String>) {
        (
            strings(&[
                "rotate",
                "--from",
                from,
                "--to",
                to,
                "--public-key",
                &k(seed),
            ]),
            strings(&[
                "rotate",
                "--from",
                from,
                "--to",
                to,
                "--public-key",
                &k(seed),
                "--at",
                point,
            ]),
        )
    };
    let (v, s) = rotate("ops", "ops", 0x22);
    push(
        "rotate-to-itself",
        v,
        s,
        [
            "1",
            "",
            "to itself",
            "statement-action-invalid",
            "to itself",
        ],
    );
    let (v, s) = rotate(fixed, "ops", 0x22);
    push(
        "rotate-to-adopted",
        v,
        s,
        [
            "1",
            "",
            "already adopted",
            "statement-action-invalid",
            "already adopted",
        ],
    );
    let (v, s) = rotate(fixed, "old", 0x44);
    push(
        "retired",
        v,
        s,
        [
            "1",
            "",
            "retired by transition",
            "statement-action-invalid",
            "retired by transition",
        ],
    );
    rows
}

/// **The class test**: every row, verb and statement, on one repository.
#[test]
fn each_refusal_a_verb_raises_a_statement_raises_too() {
    let repo = repository("p0-class");
    let (_, block) = for_a_statement(&repo);
    let point = a_point(&repo, &block);
    let all = rows(&point);
    // The table has a row for every refusal the one function has (the store's own test holds the list complete).
    let mut covered: Vec<&str> = all.iter().map(|row| row.variant).collect();
    covered.extend(["last-key"]); // held by its own test below: it needs a repository that has one key
    covered.sort_unstable();
    covered.dedup();
    assert_eq!(
        covered,
        vec![
            "already-adopted",
            "bound",
            "key",
            "last-key",
            "not-adopted",
            "reason",
            "retired",
            "rotate-to-adopted",
            "rotate-to-itself",
        ],
        "every refusal of the one rule function has a row"
    );
    for (index, row) in all.iter().enumerate() {
        let name = format!("{}-{index}", row.variant);
        let verb_args: Vec<&str> = row.verb.iter().map(String::as_str).collect();
        let verb_said = verb(&repo, &verb_args);
        assert_eq!(
            verb_said.code,
            Some(row.verb_code),
            "{name}: {}",
            verb_said.text
        );
        assert_eq!(
            verb_said.id.as_deref(),
            row.verb_id,
            "{name}: {}",
            verb_said.text
        );
        assert!(
            verb_said.text.contains(row.verb_says),
            "{name}: the verb says {}",
            verb_said.text
        );
        let statement_args: Vec<&str> = row.statement.iter().map(String::as_str).collect();
        if row.variant == "reason" {
            // A reason that is not allowed cannot be in a statement at all: the statement's encoding and its decoding both apply the rule (`check_reason`), so the
            // maker refuses it in the same words and `apply` could never be handed one.
            let (tip, block) = for_a_statement(&repo);
            let dir = support::unique_repo("p0-maker-reason");
            let mut args = vec!["trust", "statement"];
            args.extend_from_slice(&statement_args);
            let out = dir.join("reason.statement");
            args.extend_from_slice(&[
                "--trust-tip",
                &tip,
                "--in-history",
                &block,
                "--out",
                out.to_str().unwrap(),
            ]);
            let seed_file = support::seed_file(&support::hex(&Signer::Fixed.seed()));
            let made = support::prikk(&dir)
                .env("PRIKK_MAINTAINER_KEY_ID", Signer::Fixed.id())
                .env("PRIKK_MAINTAINER_SEED_FILE", seed_file)
                .args(&args)
                .output()
                .unwrap();
            assert_eq!(made.status.code(), Some(1), "{}", text(&made));
            assert!(text(&made).contains(row.statement_says), "{}", text(&made));
            continue;
        }
        let statement_said = statement(&repo, Signer::Fixed, &statement_args, &name);
        assert_eq!(
            statement_said.code,
            Some(1),
            "{name}: {}",
            statement_said.text
        );
        assert_eq!(
            statement_said.id.as_deref(),
            row.statement_id,
            "{name}: {}",
            statement_said.text
        );
        assert!(
            statement_said.text.contains(row.statement_says),
            "{name}: the statement says {}",
            statement_said.text
        );
    }
}

/// The last key cannot leave, by `retire` or by `remove` (a verb) or by a statement; `rotate` hands its place over.
#[test]
fn the_last_key_cannot_leave_by_a_verb_or_a_statement() {
    let repo = support::unique_repo("p0-last");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    let (_, block) = for_a_statement(&repo);
    let point = a_point(&repo, &block);
    let fixed = support::MAINTAINER_KEY_ID;
    let retired = verb(&repo, &["retire", "--key-id", fixed]);
    assert_eq!(retired.code, Some(1), "{}", retired.text);
    assert!(
        retired.text.contains("last adopted key"),
        "{}",
        retired.text
    );
    let removed = verb(&repo, &["remove", "--key-id", fixed]);
    assert_eq!(removed.code, Some(1), "{}", removed.text);
    assert!(
        removed
            .text
            .contains("error: precondition not met: cannot remove the last trusted maintainer key; a repository policy must not be explicitly empty"),
        "P4 item 2: the same words, no longer an integrity error: {}",
        removed.text
    );
    for (action, name) in [
        (
            vec!["retire", "--key-id", fixed, "--at", &point],
            "last-retire",
        ),
        (vec!["remove", "--key-id", fixed], "last-remove"),
    ] {
        let refused = statement(&repo, Signer::Fixed, &action, name);
        assert_eq!(refused.code, Some(1), "{name}: {}", refused.text);
        assert_eq!(
            refused.id.as_deref(),
            Some("last-maintainer-key"),
            "{name}: P4 item 2: its own id, the same for a statement as for the verbs"
        );
        assert!(
            refused.text.contains("last adopted key"),
            "{name}: {}",
            refused.text
        );
    }
}

/// **A removed id of a repository moved from format 8 stays bound**, though the chain is empty and the id lives only in the key container: `add`, `rotate` and `trust
/// apply` all refuse a different key under it, naming that the id was removed, and write nothing.
#[test]
fn a_removed_id_of_a_repository_never_upgraded_stays_bound() {
    let repo = support::unique_repo("p0-epoch-bound");
    support::init_at_format(&repo, 8);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    adopt(&repo, &Signer::Other(0x33).id(), 0x33);
    adopt(&repo, "gone", 0x44);
    support::ok(
        &plain(
            &repo,
            &["trust", "maintainer", "remove", "--key-id", "gone"],
        ),
        "remove gone",
    );
    support::ok(&plain(&repo, &["format", "upgrade"]), "format upgrade");
    let (_, block) = for_a_statement(&repo);
    let point = a_point(&repo, &block);
    let signer = Signer::Other(0x33);
    let id = "maintainer-key-id-bound-to-removed-key";
    let other = key_hex(0x77);
    let before = support::store_bytes(&repo);
    let add = verb(&repo, &["add", "--key-id", "gone", "--public-key", &other]);
    assert_eq!(add.id.as_deref(), Some(id), "{}", add.text);
    let rotate = verb(
        &repo,
        &[
            "rotate",
            "--from",
            &signer.id(),
            "--to",
            "gone",
            "--public-key",
            &other,
        ],
    );
    assert_eq!(rotate.code, Some(1), "{}", rotate.text);
    assert!(
        rotate.text.contains("it was removed"),
        "rotate says the id was removed: {}",
        rotate.text
    );
    let applied_add = statement(
        &repo,
        signer,
        &["add", "--key-id", "gone", "--public-key", &other],
        "epoch-add",
    );
    assert_eq!(applied_add.id.as_deref(), Some(id), "{}", applied_add.text);
    let applied_rotate = statement(
        &repo,
        signer,
        &[
            "rotate",
            "--from",
            &signer.id(),
            "--to",
            "gone",
            "--public-key",
            &other,
            "--at",
            &point,
        ],
        "epoch-rotate",
    );
    assert_eq!(
        applied_rotate.id.as_deref(),
        Some(id),
        "{}",
        applied_rotate.text
    );
    assert!(
        support::store_bytes(&repo) == before,
        "a refusal writes nothing"
    );
    // Its own key is still welcome back.
    adopt(&repo, "gone", 0x44);
}

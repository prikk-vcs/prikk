//! 0.68.0 Series 1d (S5 part A): **a public key is adopted under one key id, ever.** What the trust record has bound to an id is refused under any other id, whether that
//! id is adopted, retired or removed now: by `trust maintainer add`, by `rotate` (to `--from`'s own key too) and by `trust apply`, all before the first write, with the
//! `refusal-v1` id `maintainer-key-bound-to-another-id`. Every sentence is walked to its end: typed as printed, then the next command, until a seal works and `verify`
//! exits 0. A sentence whose advice is refused is a defect.
//!
//! The refusing tests also hold that nothing was written (`store_bytes` is equal before and after).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;
use crate::support::json::parse;

const ID: &str = "maintainer-key-bound-to-another-id";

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

/// A repository whose one adopted maintainer key is the suite's fixed one, `F` (`support::MAINTAINER_KEY_ID`).
fn repo_with_f(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    repo
}

fn f_public() -> String {
    support::maintainer_public_key_hex()
}

/// A key made by `prikk key generate --out <path> --role maintainer`, as a person makes one: its seed file, its id and its public key, read from what the command prints.
struct Generated {
    seed: PathBuf,
    id: String,
    public: String,
}

fn generate(tag: &str) -> Generated {
    let dir = support::unique_repo(tag);
    let seed = dir.join("maintainer.seed");
    let made = run(
        &dir,
        &[
            "key",
            "generate",
            "--out",
            seed.to_str().unwrap(),
            "--role",
            "maintainer",
        ],
    );
    support::ok(&made, "key generate");
    let said = text(&made);
    let after = |label: &str| -> String {
        said.lines()
            .find_map(|line| line.strip_prefix(label))
            .unwrap_or_else(|| panic!("no `{label}` in {said}"))
            .split_whitespace()
            .next()
            .unwrap()
            .to_string()
    };
    Generated {
        id: after("key id: "),
        public: after("public key: "),
        seed,
    }
}

fn add(repo: &Path, id: &str, public: &str) -> Output {
    run(
        repo,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            id,
            "--public-key",
            public,
        ],
    )
}

/// `add --format json`: the refusal's document.
fn add_json(repo: &Path, id: &str, public: &str) -> Output {
    run(
        repo,
        &[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            id,
            "--public-key",
            public,
            "--format",
            "json",
        ],
    )
}

/// Seal one new file as the key whose seed file is `seed` (its id from the key-id file beside it), on `heads/main`.
fn seal_as(repo: &Path, seed: Option<&Path>, what: &str) -> Output {
    std::fs::write(repo.join(format!("{what}.txt")), format!("{what}\n")).unwrap();
    support::ok(
        &support::commit(repo, "heads/main", what),
        &format!("commit {what}"),
    );
    let mut command = support::prikk(repo);
    match seed {
        Some(seed) => {
            command.env("PRIKK_MAINTAINER_SEED_FILE", seed);
        }
        None => {
            command
                .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
                .env(
                    "PRIKK_MAINTAINER_SEED_FILE",
                    support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
                );
        }
    }
    command
        .args(["seal", "--allow-no-audit", "--ref", "heads/main"])
        .output()
        .unwrap()
}

/// Commit `what` (so there is something to seal), without sealing it.
fn commit_only(repo: &Path, what: &str) {
    std::fs::write(repo.join(format!("{what}.txt")), format!("{what}\n")).unwrap();
    support::ok(
        &support::commit(repo, "heads/main", what),
        &format!("commit {what}"),
    );
}

fn verify_exit(repo: &Path) -> Option<i32> {
    support::verify(repo).status.code()
}

/// The refusal document of a `--format json` refusal.
fn refusal(output: &Output) -> (String, String) {
    assert_eq!(output.status.code(), Some(1), "{}", text(output));
    let doc = parse(&String::from_utf8_lossy(&output.stdout));
    assert_eq!(doc.get("schema_version").as_str(), "refusal-v1");
    (
        doc.get("refusal").as_str().to_string(),
        doc.get("message").as_str().to_string(),
    )
}

/// **Adopted.** `F` holds the key; adopting it as another id is refused, naming `F`, before any write. The way out is that there is nothing to adopt: it signs as `F`.
#[test]
fn an_adopted_key_is_not_adopted_under_a_second_id_and_signs_as_the_first() {
    let repo = repo_with_f("s1d-adopted");
    support::ok(&seal_as(&repo, None, "one"), "F seals");
    let before = support::store_bytes(&repo);
    let (id, message) = refusal(&add_json(&repo, "second", &f_public()));
    assert_eq!(id, ID);
    assert!(
        message.contains(&format!(
            "already adopted, as {}",
            support::MAINTAINER_KEY_ID
        )) && message.contains("one key id only"),
        "{message}"
    );
    assert_eq!(
        support::store_bytes(&repo),
        before,
        "a refusal writes nothing"
    );
    // The way out: it signs as F.
    support::ok(&seal_as(&repo, None, "two"), "F seals again");
    assert_eq!(verify_exit(&repo), Some(0));
}

/// **A rotation to `--from`'s own key** (086 row 5) is refused; the way out is a new key: `key generate`, then the same rotate with it. After it the old key no longer seals and
/// the new one does, and `verify` exits 0.
#[test]
fn a_rotation_to_its_own_key_needs_a_new_key_and_that_rotation_works() {
    let repo = repo_with_f("s1d-rotate-own");
    support::ok(&seal_as(&repo, None, "one"), "F seals");
    let before = support::store_bytes(&repo);
    let refused = run(
        &repo,
        &[
            "trust",
            "maintainer",
            "rotate",
            "--from",
            support::MAINTAINER_KEY_ID,
            "--to",
            "k-new",
            "--public-key",
            &f_public(),
        ],
    );
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(
        said.contains("a rotation hands a place over to a new key")
            && said.contains("prikk key generate --out <path> --role maintainer"),
        "{said}"
    );
    assert_eq!(support::store_bytes(&repo), before, "nothing written");
    // The way out, typed as printed.
    let new = generate("s1d-rotate-own-key");
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "rotate",
                "--from",
                support::MAINTAINER_KEY_ID,
                "--to",
                &new.id,
                "--public-key",
                &new.public,
            ],
        ),
        "rotate to the generated key",
    );
    support::ok(&seal_as(&repo, Some(&new.seed), "two"), "the new key seals");
    assert_eq!(verify_exit(&repo), Some(0));
    assert_eq!(
        seal_as(&repo, None, "three").status.code(),
        Some(1),
        "the old key no longer seals"
    );
}

/// **Retired.** `K` retired; its key is refused under any id, and `add K` too, both naming `key generate`. The way out: a generated key, adopted under its own id, seals and `verify`
/// exits 0. The refusal at `seal` (`K` is retired) names the same way, and it works.
#[test]
fn a_retired_key_is_not_adopted_again_and_a_generated_key_is() {
    let repo = repo_with_f("s1d-retired");
    let k = generate("s1d-retired-k");
    support::ok(&add(&repo, &k.id, &k.public), "adopt K");
    support::ok(&seal_as(&repo, Some(&k.seed), "one"), "K seals");
    support::ok(
        &run(&repo, &["trust", "maintainer", "retire", "--key-id", &k.id]),
        "retire K",
    );
    let before = support::store_bytes(&repo);
    // (1) the key under a new id (086 row 6)
    let (id, message) = refusal(&add_json(&repo, "k-again", &k.public));
    assert_eq!(id, ID);
    assert!(
        message.contains(&format!("retired as {} by transition", k.id))
            && message.contains("not adopted again, under any id")
            && message.contains("prikk key generate --out <path> --role maintainer"),
        "{message}"
    );
    // (2) the id itself: the sentence names `key generate`, as the one that works
    let again = add(&repo, &k.id, &k.public);
    let said = text(&again);
    assert_eq!(again.status.code(), Some(1), "{said}");
    assert!(
        said.contains("a retired key is never adopted again")
            && said.contains("prikk key generate --out <path> --role maintainer")
            && !said.contains("adopt its successor under a new id"),
        "{said}"
    );
    assert_eq!(
        support::store_bytes(&repo),
        before,
        "the two refusals wrote nothing"
    );
    // (3) `seal` as K
    let sealed = seal_as(&repo, Some(&k.seed), "two");
    let said = text(&sealed);
    assert_eq!(sealed.status.code(), Some(1), "{said}");
    assert!(
        said.contains("was retired as")
            && said.contains("not adopted again")
            && said.contains("prikk key generate --out <path> --role maintainer"),
        "{said}"
    );
    // The way out of all three: a generated key, adopted under its own id.
    let fresh = generate("s1d-retired-fresh");
    support::ok(&add(&repo, &fresh.id, &fresh.public), "adopt the new key");
    support::ok(&seal_as(&repo, Some(&fresh.seed), "three"), "it seals");
    assert_eq!(verify_exit(&repo), Some(0));
}

/// **Removed** (086 rows 4 and 7). `K` removed; its key under another id is refused, naming `K`: add it back as `K`. That works: what `K` signed verifies again.
#[test]
fn a_removed_key_is_added_back_as_its_own_id_and_what_it_signed_verifies_again() {
    let repo = repo_with_f("s1d-removed");
    let k = generate("s1d-removed-k");
    support::ok(&add(&repo, &k.id, &k.public), "adopt K");
    support::ok(&seal_as(&repo, Some(&k.seed), "one"), "K seals");
    support::ok(
        &run(&repo, &["trust", "maintainer", "remove", "--key-id", &k.id]),
        "remove K",
    );
    assert_eq!(verify_exit(&repo), Some(1), "what K signed stops verifying");
    let before = support::store_bytes(&repo);
    let (id, message) = refusal(&add_json(&repo, "k-again", &k.public));
    assert_eq!(id, ID);
    assert!(
        message.contains(&format!("adopted as {} and removed", k.id))
            && message.contains(&format!(
                "prikk trust maintainer add --key-id {} --public-key {}",
                k.id, k.public
            ))
            && message.contains("verifies again"),
        "{message}"
    );
    assert_eq!(support::store_bytes(&repo), before, "nothing written");
    // The way out, typed as printed.
    support::ok(&add(&repo, &k.id, &k.public), "add it back as K");
    assert_eq!(verify_exit(&repo), Some(0));
}

/// **`retire`'s last-key refusal** names `key generate`, then `add` (or `rotate`): walked with `add`, and the old key retires.
#[test]
fn the_last_key_refusal_names_a_route_that_runs() {
    let repo = repo_with_f("s1d-last");
    support::ok(&seal_as(&repo, None, "one"), "F seals");
    let refused = run(
        &repo,
        &[
            "trust",
            "maintainer",
            "retire",
            "--key-id",
            support::MAINTAINER_KEY_ID,
        ],
    );
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(
        said.contains("prikk key generate --out <path> --role maintainer")
            && said
                .contains("trust maintainer add --key-id <its id> --public-key <its public key>")
            && said.contains("trust maintainer rotate --from"),
        "{said}"
    );
    let new = generate("s1d-last-key");
    support::ok(&add(&repo, &new.id, &new.public), "adopt the new key first");
    support::ok(
        &run(
            &repo,
            &[
                "trust",
                "maintainer",
                "retire",
                "--key-id",
                support::MAINTAINER_KEY_ID,
            ],
        ),
        "retire F",
    );
    support::ok(&seal_as(&repo, Some(&new.seed), "two"), "the new key seals");
    assert_eq!(verify_exit(&repo), Some(0));
}

/// **`seal` under another id for a key adopted as `F`** (086 row 9: the distinct-id route in one's own repository): the sentence says the key is adopted as `F` and to sign as `F`,
/// not to run `trust maintainer add` (which is refused). Walked: without the id variable the seal works and `verify` exits 0.
#[test]
fn seal_under_a_second_id_says_to_sign_as_the_id_the_key_has() {
    let repo = repo_with_f("s1d-seal-second-id");
    commit_only(&repo, "one");
    let sealed = support::prikk(&repo)
        .env("PRIKK_MAINTAINER_KEY_ID", "a-second")
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["seal", "--allow-no-audit", "--ref", "heads/main"])
        .output()
        .unwrap();
    let said = text(&sealed);
    assert_eq!(sealed.status.code(), Some(1), "{said}");
    assert!(
        said.contains("this signer's public key is adopted here as")
            && said.contains(&format!("Sign as {}", support::MAINTAINER_KEY_ID))
            && !said.contains("run `prikk trust maintainer add` for it"),
        "{said}"
    );
    // The advice the old sentence gave is refused, and says so.
    let refused = add(&repo, "a-second", &f_public());
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    // The way out: sign as F.
    support::ok(&seal_as(&repo, None, "two"), "sealing as F works");
    assert_eq!(verify_exit(&repo), Some(0));
}

/// **A key id never adopted** keeps the advice it had: `trust maintainer add` for it, which works.
#[test]
fn an_id_never_adopted_keeps_its_advice_and_it_works() {
    let repo = repo_with_f("s1d-never");
    let k = generate("s1d-never-k");
    commit_only(&repo, "one");
    let sealed = support::prikk(&repo)
        .env("PRIKK_MAINTAINER_SEED_FILE", &k.seed)
        .args(["seal", "--allow-no-audit", "--ref", "heads/main"])
        .output()
        .unwrap();
    let said = text(&sealed);
    assert_eq!(sealed.status.code(), Some(1), "{said}");
    assert!(
        said.contains("run `prikk trust maintainer add` for it"),
        "{said}"
    );
    support::ok(&add(&repo, &k.id, &k.public), "the advice, typed");
    support::ok(&seal_as(&repo, Some(&k.seed), "two"), "it seals");
    assert_eq!(verify_exit(&repo), Some(0));
}

/// A statement for `trust apply` (086 row 8): built as `p0_one_rule_for_verbs_and_statements` builds one, signed by `signer` (an id and a seed) with no repository open.
fn statement(
    repo: &Path,
    signer_id: &str,
    signer_seed: &Path,
    action: &[&str],
    name: &str,
) -> PathBuf {
    let listed = run(repo, &["trust", "maintainer", "list", "--format", "json"]);
    support::ok(&listed, "list");
    let doc = parse(&String::from_utf8_lossy(&listed.stdout));
    let target = doc.get("for_a_statement");
    let (tip, block) = (
        target.get("trust_tip").as_str().to_string(),
        target.get("in_history").as_str().to_string(),
    );
    let dir = support::unique_repo(&format!("s1d-maker-{name}"));
    let file = dir.join(format!("{name}.statement"));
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
        .env("PRIKK_MAINTAINER_KEY_ID", signer_id)
        .env("PRIKK_MAINTAINER_SEED_FILE", signer_seed)
        .args(&args)
        .output()
        .unwrap();
    support::ok(&made, &format!("trust statement ({name})"));
    file
}

/// **`trust apply`** (086 row 8) refuses what the verb refuses, with the same id, before any write: a statement signed by the adopted `K` that adds `k-second` with `K`'s own key
/// (adopted), and one that adds a retired key under a new id (retired), whose sentence says a new statement is needed. The way out of the second, walked: a new statement for a
/// generated key applies, and it seals.
#[test]
fn a_statement_is_refused_as_the_verb_is_and_a_new_statement_applies() {
    let repo = repo_with_f("s1d-apply");
    let f_seed = support::seed_file(&support::hex(&support::MAINTAINER_SEED));
    let k = generate("s1d-apply-k");
    support::ok(&add(&repo, &k.id, &k.public), "adopt K");
    support::ok(&seal_as(&repo, Some(&k.seed), "one"), "K seals");

    // adopted: K signs a statement that adds k-second with its own key
    let adds_second = statement(
        &repo,
        &k.id,
        &k.seed,
        &["add", "--key-id", "k-second", "--public-key", &k.public],
        "k-second",
    );
    let before = support::store_bytes(&repo);
    let applied = run(
        &repo,
        &[
            "trust",
            "apply",
            adds_second.to_str().unwrap(),
            "--format",
            "json",
        ],
    );
    let (id, message) = refusal(&applied);
    assert_eq!(id, ID);
    assert!(
        message.contains(&format!("already adopted, as {}", k.id)),
        "{message}"
    );
    assert_eq!(support::store_bytes(&repo), before, "nothing written");

    // retired: F retires K; a statement signed by F adds K's key under a new id
    support::ok(
        &run(&repo, &["trust", "maintainer", "retire", "--key-id", &k.id]),
        "retire K",
    );
    let again = statement(
        &repo,
        support::MAINTAINER_KEY_ID,
        &f_seed,
        &["add", "--key-id", "k-again", "--public-key", &k.public],
        "k-again",
    );
    let before = support::store_bytes(&repo);
    let applied = run(
        &repo,
        &[
            "trust",
            "apply",
            again.to_str().unwrap(),
            "--format",
            "json",
        ],
    );
    let (id, message) = refusal(&applied);
    assert_eq!(id, ID);
    assert!(
        message.contains(&format!("retired as {} by transition", k.id))
            && message.contains("a new statement is needed")
            && message.contains("prikk key generate --out <path> --role maintainer"),
        "{message}"
    );
    assert_eq!(support::store_bytes(&repo), before, "nothing written");

    // the way out: a new statement, for a generated key
    let fresh = generate("s1d-apply-fresh");
    let new_one = statement(
        &repo,
        support::MAINTAINER_KEY_ID,
        &f_seed,
        &["add", "--key-id", &fresh.id, "--public-key", &fresh.public],
        "fresh",
    );
    support::ok(
        &run(&repo, &["trust", "apply", new_one.to_str().unwrap()]),
        "the new statement applies",
    );
    support::ok(
        &seal_as(&repo, Some(&fresh.seed), "two"),
        "the new key seals",
    );
    assert_eq!(verify_exit(&repo), Some(0));
}

/// A repository of format 8 has no chain, and the same rule holds: `add` of its key under a second id is refused before any write.
#[test]
fn a_repository_with_no_chain_refuses_the_same_pair() {
    let repo = support::unique_repo("s1d-format-8");
    support::init_at_format(&repo, 8);
    support::trust_maintainer(&repo);
    let before = support::store_bytes(&repo);
    let (id, message) = refusal(&add_json(&repo, "second", &f_public()));
    assert_eq!(id, ID);
    assert!(
        message.contains(&format!(
            "already adopted, as {}",
            support::MAINTAINER_KEY_ID
        )),
        "{message}"
    );
    assert_eq!(support::store_bytes(&repo), before, "nothing written");
    // re-adding the holder with its own key stays allowed
    support::ok(
        &add(&repo, support::MAINTAINER_KEY_ID, &f_public()),
        "the holder again",
    );
}

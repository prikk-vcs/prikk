//! 0.61.0 Series 4 part 5: **planeter's forge case, end to end** (RFC 172 §3B).
//!
//! 1. A maintainer runs `trust maintainer list` in the live repository and **copies the `for a statement:` line**.
//! 2. **They make a statement adding a key in a directory with no repository** (the signing machine holds no copy of it).
//! 3. **The forge runs `trust apply --format json` with no seed.**
//! 4. The key is adopted, `trust-apply-v1` says so, and `verify` is 0.
//! 5. **The same file is refused by a second repository set up from the same key directory** (the same trust tip, other history): `block-not-in-history`.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;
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

/// The forge's `apply`: no seed variable points anywhere.
fn forge(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env_remove("PRIKK_MAINTAINER_SEED_FILE")
        .env_remove("PRIKK_MAINTAINER_KEY_ID")
        .env_remove("PRIKK_AUTHOR_SEED_FILE")
        .args(args)
        .output()
        .unwrap()
}

fn live(tag: &str) -> std::path::PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"live\n", "genesis");
    repo
}

#[test]
fn the_forges_flow_adopts_a_key_and_the_file_applies_nowhere_else() {
    let live_repo = live("s4p5-live");
    let stage = live("s4p5-stage");
    // 1. The line a maintainer copies.
    let listed = text(&forge(&live_repo, &["trust", "maintainer", "list"]));
    let line = listed
        .lines()
        .find_map(|line| line.strip_prefix("for a statement: "))
        .unwrap_or_else(|| panic!("no `for a statement:` line: {listed}"));
    let words: Vec<&str> = line.split_whitespace().collect();
    assert_eq!(words.len(), 4, "`--trust-tip H --in-history B`: {line}");
    assert_eq!((words[0], words[2]), ("--trust-tip", "--in-history"));
    // 2. A statement adding a key, in a directory with no repository, by the maintainer's own key.
    let desk = support::unique_repo("s4p5-desk");
    let file = desk.join("add-forge-key.statement");
    let made = support::prikk(&desk)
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
            "forge-deploy",
            "--public-key",
            &key_hex(0x71),
            words[0],
            words[1],
            words[2],
            words[3],
            "--out",
            file.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    support::ok(&made, "trust statement");
    assert!(
        !desk.join(".prikk").exists(),
        "no repository was made or opened there"
    );
    // 3. The forge applies it, with no seed.
    let applied = forge(
        &live_repo,
        &["trust", "apply", file.to_str().unwrap(), "--format", "json"],
    );
    support::ok(&applied, "trust apply");
    let doc = parse(&String::from_utf8_lossy(&applied.stdout));
    assert_eq!(doc.get("schema_version").as_str(), "trust-apply-v1");
    assert!(doc.get("applied").as_bool());
    assert_eq!(doc.get("key_id").as_str(), "forge-deploy");
    assert_eq!(doc.get("signed_by").as_str(), support::MAINTAINER_KEY_ID);
    // 4. The key is adopted and `verify` is 0.
    let adopted = forge(
        &live_repo,
        &["trust", "maintainer", "check", "--key-id", "forge-deploy"],
    );
    assert_eq!(adopted.status.code(), Some(0), "{}", text(&adopted));
    let verified = forge(&live_repo, &["verify"]);
    assert_eq!(verified.status.code(), Some(0), "{}", text(&verified));
    // 5. The same file, by a second repository set up the same way: the same trust record, other history.
    let before = support::store_bytes(&stage);
    let refused = forge(
        &stage,
        &["trust", "apply", file.to_str().unwrap(), "--format", "json"],
    );
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    let refusal = parse(&String::from_utf8_lossy(&refused.stdout));
    assert_eq!(refusal.get("schema_version").as_str(), "refusal-v1");
    assert_eq!(refusal.get("refusal").as_str(), "block-not-in-history");
    assert!(
        support::store_bytes(&stage) == before,
        "the second repository is untouched"
    );
    let still_no = forge(
        &stage,
        &["trust", "maintainer", "check", "--key-id", "forge-deploy"],
    );
    assert_eq!(still_no.status.code(), Some(1), "{}", text(&still_no));
}

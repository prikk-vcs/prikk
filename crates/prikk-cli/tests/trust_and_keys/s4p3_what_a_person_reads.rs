//! 0.61.0 Series 4 part 3, through the compiled binary: **what a person reads of a statement.**
//!
//! * **`trust maintainer list`** shows a signed record as `signed by <id> (block <block>, trust tip <tip>)`.
//! * **`retire --plan-only` prints a `for a statement: --at <ref>=<block>:<ref-state> …` line** carrying each ref of the point, its tip block and its ref-state, so that the point is
//!   fixed under the signature; and **that line, as printed, is what `trust statement retire` takes** (the test copies it and applies the result).
//!
//! **Red controls** (`.git-exclude/logs/0.61.0-series-4/red-control-part3-*.log`): a plan that prints no such line; a list that shows no block.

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

fn plain(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn for_a_statement(repo: &Path) -> (String, String) {
    let listed = plain(repo, &["trust", "maintainer", "list", "--format", "json"]);
    let doc = parse(&String::from_utf8_lossy(&listed.stdout));
    (
        doc.get("for_a_statement")
            .get("trust_tip")
            .as_str()
            .to_string(),
        doc.get("for_a_statement")
            .get("in_history")
            .as_str()
            .to_string(),
    )
}

fn sign(dir: &Path, args: &[&str]) -> Output {
    support::prikk(dir)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["trust", "statement"])
        .args(args)
        .output()
        .unwrap()
}

/// A signed record in the list text, and the plan's `for a statement:` line end to end.
#[test]
fn the_list_shows_the_block_and_the_plan_prints_the_point_a_statement_takes() {
    let repo = support::unique_repo("s4p3-reads");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
    support::generation(&repo, "heads/main", "b.txt", b"b\n", "two");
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
    // The plan's line.
    let plan = plain(
        &repo,
        &[
            "trust",
            "maintainer",
            "retire",
            "--key-id",
            "ops",
            "--plan-only",
        ],
    );
    support::ok(&plan, "plan");
    let said = text(&plan);
    let line = said
        .lines()
        .find_map(|line| line.strip_prefix("for a statement: "))
        .unwrap_or_else(|| panic!("no `for a statement:` line: {said}"))
        .to_string();
    assert!(
        line.starts_with("--at heads/main=") && line.contains(':'),
        "the line names each ref, its tip block and its ref-state: {line}"
    );
    let words: Vec<&str> = line.split_whitespace().collect();
    assert_eq!(words.len(), 2, "one ref: {line}");
    // Make the statement from that line, in a directory that is no repository, and apply it.
    let (tip, block) = for_a_statement(&repo);
    let dir = support::unique_repo("s4p3-reads-maker");
    let file = dir.join("retire.statement");
    support::ok(
        &sign(
            &dir,
            &[
                "retire",
                "--key-id",
                "ops",
                "--reason",
                "from the plan",
                words[0],
                words[1],
                "--trust-tip",
                &tip,
                "--in-history",
                &block,
                "--out",
                file.to_str().unwrap(),
            ],
        ),
        "statement from the plan's line",
    );
    support::ok(
        &plain(&repo, &["trust", "apply", file.to_str().unwrap()]),
        "apply",
    );
    // The list.
    let listed = text(&plain(&repo, &["trust", "maintainer", "list"]));
    let signed = listed
        .lines()
        .find(|line| line.contains("signed by"))
        .unwrap_or_else(|| panic!("no signed record: {listed}"));
    assert!(signed.contains("retire ops"), "{signed}");
    assert!(
        signed.contains(&format!(
            "signed by {} (block {block}, trust tip {tip})",
            support::MAINTAINER_KEY_ID
        )),
        "{signed}"
    );
    // In JSON the same record carries its statement.
    let json = plain(&repo, &["trust", "maintainer", "list", "--format", "json"]);
    let doc = parse(&String::from_utf8_lossy(&json.stdout));
    let record = doc.get("chain").as_array().last().unwrap().clone();
    assert_eq!(record.get("statement").get("in_history").as_str(), block);
    assert_eq!(record.get("statement").get("trust_tip").as_str(), tip);
    assert_eq!(record.get("reason").as_str(), "from the plan");
    // And the retirement counts from the point the statement fixed: everything still verifies.
    let verified = plain(&repo, &["verify"]);
    assert_eq!(verified.status.code(), Some(0), "{}", text(&verified));
}

/// A plan for `remove` prints no `for a statement:` line (a removal has no point).
#[test]
fn a_removal_plan_has_no_point() {
    let repo = support::unique_repo("s4p3-remove");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "genesis");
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
    let plan = plain(
        &repo,
        &[
            "trust",
            "maintainer",
            "remove",
            "--key-id",
            "ops",
            "--plan-only",
        ],
    );
    support::ok(&plan, "plan");
    assert!(!text(&plan).contains("for a statement:"), "{}", text(&plan));
}

//! 0.61.0 Series 3 part 3, through the compiled binary: **`retire --plan-only` and `remove --plan-only`** (RFC 172 §3C; stikk 023). Each prints, **by object kind**,
//! what would stop verifying, and names **every ref** that holds such an object. **Neither writes anything and neither reads a seed.**
//!
//! * **At the default point `retire --plan-only` says nothing would stop verifying**, and the repository then verifies, as the plan said.
//! * **The plan is the verdict `verify` gives afterwards, by kind**: the counts the plan prints are the counts of the objects `verify` flags once the command is run
//!   for real. A plan that said less would be a promise `verify` breaks.
//!
//! **Red controls** (`.git-exclude/logs/0.61.0-series-3/red-control-part3-*.log`): a plan that finds nothing; one that names no ref; a `--plan-only` that is ignored.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;
use crate::support::json::{Value, parse};

const K: &str = support::MAINTAINER_KEY_ID;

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

/// A `trust maintainer …` command with the seed variables pointing at nothing: **a plan that reads a seed fails here**.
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

/// Three sealed blocks and a tag, all K's, with `ops` adopted (so K can leave).
fn repository(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
    support::generation(&repo, "heads/main", "b.txt", b"b\n", "two");
    support::ok(&support::tag_create(&repo, "tags/v1", "heads/main"), "tag");
    support::generation(&repo, "heads/main", "c.txt", b"c\n", "three");
    support::ok(
        &trust(
            &repo,
            &["add", "--key-id", "ops", "--public-key", &key_hex(0x22)],
        ),
        "adopt ops",
    );
    repo
}

fn blocks(repo: &Path) -> Vec<String> {
    let log = support::prikk(repo)
        .args(["log", "--ref", "heads/main", "--format", "json"])
        .output()
        .unwrap();
    parse(&String::from_utf8_lossy(&log.stdout))
        .get("blocks")
        .as_array()
        .iter()
        .map(|block| block.get("block_id").as_str().to_string())
        .collect()
}

/// Everything under `.prikk`, for "nothing was written".
fn snapshot(repo: &Path) -> Vec<(String, Vec<u8>)> {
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
}

/// What `verify` flags, by object kind.
fn flagged_by_kind(repo: &Path) -> BTreeMap<String, usize> {
    let output = support::prikk(repo)
        .args(["verify", "--format", "json"])
        .output()
        .unwrap();
    let doc: Value = parse(&String::from_utf8_lossy(&output.stdout));
    let mut counts = BTreeMap::new();
    for issue in doc.get("publication_trust_issues").as_array() {
        *counts
            .entry(issue.get("object_type").as_str().to_string())
            .or_insert(0) += 1;
    }
    counts
}

/// The kinds a plan printed, as `kind: n` lines.
fn printed_by_kind(plan: &str) -> BTreeMap<String, usize> {
    plan.lines()
        .filter_map(|line| {
            let (kind, count) = line.trim().split_once(": ")?;
            let count = count.parse::<usize>().ok()?;
            ["block", "ref-state", "tag", "ref-update"]
                .contains(&kind)
                .then(|| (kind.to_string(), count))
        })
        .collect()
}

/// **At the default point nothing would stop verifying**, the plan writes nothing, and the repository verifies afterwards.
#[test]
fn at_the_default_point_the_plan_says_nothing_would_stop_verifying() {
    let repo = repository("s3p3-default");
    let before = snapshot(&repo);
    let output = trust(&repo, &["retire", "--key-id", K, "--plan-only"]);
    support::ok(&output, "plan");
    let said = text(&output);
    assert!(said.contains("stops nothing verifying"), "{said}");
    assert!(said.contains("nothing was written"), "{said}");
    assert!(!said.contains("refs that hold them"), "{said}");
    assert_eq!(snapshot(&repo), before, "a plan writes nothing");
    // And the retirement itself, which the plan described, leaves the repository verifying.
    support::ok(&trust(&repo, &["retire", "--key-id", K]), "retire");
    let verified = support::prikk(&repo).arg("verify").output().unwrap();
    assert_eq!(verified.status.code(), Some(0), "{}", text(&verified));
}

/// **An earlier point's plan names the kinds and the refs, and is what `verify` says afterwards.**
#[test]
fn an_earlier_points_plan_is_what_verify_says_afterwards() {
    let repo = repository("s3p3-earlier");
    let log = blocks(&repo);
    let first = log[2].clone();
    let at = format!("heads/main={first}");
    let before = snapshot(&repo);
    let output = trust(
        &repo,
        &["retire", "--key-id", K, "--at", &at, "--plan-only"],
    );
    support::ok(&output, "plan");
    let said = text(&output);
    assert_eq!(snapshot(&repo), before, "a plan writes nothing");
    assert!(said.contains("stops"), "{said}");
    assert!(said.contains("refs that hold them: heads/main"), "{said}");
    assert!(said.contains("sound-copy sequence"), "{said}");
    assert!(
        said.contains("block: 2"),
        "two blocks are after the first: {said}"
    );
    let planned = printed_by_kind(&said);
    assert!(planned.contains_key("ref-state"), "{said}");
    // Now do it, and ask verify.
    support::ok(
        &trust(&repo, &["retire", "--key-id", K, "--at", &at]),
        "retire",
    );
    assert_eq!(
        flagged_by_kind(&repo),
        planned,
        "the plan is the verdict, by kind: {said}"
    );
}

/// **`remove --plan-only` lists everything the key signed that nothing else vouches for**, by kind, and names every ref (a tag included), writing nothing.
#[test]
fn remove_plan_only_lists_everything_the_key_signed() {
    let repo = repository("s3p3-remove");
    let before = snapshot(&repo);
    let output = trust(&repo, &["remove", "--key-id", K, "--plan-only"]);
    support::ok(&output, "plan");
    let said = text(&output);
    assert_eq!(snapshot(&repo), before, "a plan writes nothing");
    assert!(
        said.contains("refs that hold them: heads/main, tags/v1"),
        "{said}"
    );
    let planned = printed_by_kind(&said);
    for kind in ["block", "ref-state", "tag"] {
        assert!(planned.contains_key(kind), "{kind} in {said}");
    }
    assert_eq!(planned["block"], 3, "{said}");
    assert!(said.contains("nothing was written"), "{said}");
    assert_eq!(
        trust(&repo, &["list"]).status.code(),
        Some(0),
        "K is still adopted: the plan removed nothing"
    );
    // The plan is what verify says once the key is removed.
    support::ok(&trust(&repo, &["remove", "--key-id", K]), "remove");
    assert_eq!(flagged_by_kind(&repo), planned, "{said}");
}

/// 0.66.0 (Q4): `remove --plan-only` names the branches writers will then refuse (branches only: a tag is not built on) and that `retire`
/// keeps what the key signed; `remove` itself says the same of what it did.
///
/// **Red control:** remove `print_after_removal`'s call, or the plan's two lines.
#[test]
fn remove_names_the_branches_writers_will_refuse() {
    let repo = repository("s3p3-branches");
    let planned = text(&trust(&repo, &["remove", "--key-id", K, "--plan-only"]));
    assert!(
        planned.contains("\nwriters will then refuse to build on: heads/main\n"),
        "{planned}"
    );
    assert!(
        planned.contains(&format!(
            "`prikk trust maintainer retire --key-id {K}` instead keeps what {K} signed and refuses what it signs next"
        )),
        "{planned}"
    );
    let output = trust(&repo, &["remove", "--key-id", K]);
    support::ok(&output, "remove");
    let said = text(&output);
    assert!(
        said.contains("\nwriters will now refuse to build on: heads/main\n"),
        "{said}"
    );
    assert!(
        said.contains("add it back and `prikk trust maintainer retire` it"),
        "{said}"
    );
}

/// A removal is never stopped by the listing: with an unreadable history the key still leaves, and the output says the list is missing.
#[test]
fn a_history_that_cannot_be_read_does_not_stop_a_removal() {
    let repo = repository("s3p3-unreadable");
    let blocks = repo.join(".prikk/containers/block/a.container");
    let mut bytes = std::fs::read(&blocks).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xff;
    std::fs::write(&blocks, bytes).unwrap();
    let output = trust(&repo, &["remove", "--key-id", K]);
    support::ok(&output, "remove");
    let said = text(&output);
    assert!(
        said.contains("the branches this affects could not be listed: "),
        "{said}"
    );
    let listed = trust(&repo, &["list", "--format", "json"]);
    let listed = parse(&String::from_utf8_lossy(&listed.stdout));
    let adopted: Vec<&str> = listed
        .get("keys")
        .as_array()
        .iter()
        .map(|key| key.get("key_id").as_str())
        .collect();
    assert_eq!(adopted, ["ops"], "K is removed");
}

/// A key that is not adopted has nothing to plan: `remove` says so, as it always did; `retire` refuses.
#[test]
fn a_key_that_is_not_adopted_has_nothing_to_plan() {
    let repo = repository("s3p3-not-adopted");
    let output = trust(&repo, &["remove", "--key-id", "stranger", "--plan-only"]);
    support::ok(&output, "remove plan of a stranger");
    assert!(
        text(&output).contains("was not trusted"),
        "{}",
        text(&output)
    );
    let output = trust(&repo, &["retire", "--key-id", "stranger", "--plan-only"]);
    assert_eq!(output.status.code(), Some(1), "{}", text(&output));
    assert!(
        text(&output).contains("not an adopted key"),
        "{}",
        text(&output)
    );
    // `--at` must still name a tip.
    let bogus = "cd".repeat(32);
    let output = trust(
        &repo,
        &[
            "retire",
            "--key-id",
            K,
            "--at",
            &format!("heads/main={bogus}"),
            "--plan-only",
        ],
    );
    assert_eq!(output.status.code(), Some(1), "{}", text(&output));
    assert!(
        text(&output).contains("was never the tip"),
        "{}",
        text(&output)
    );
}

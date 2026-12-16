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
    assert!(
        said.contains(
            "The way on is in place: `prikk branch create heads/<new> --from <point block>`"
        ),
        "{said}"
    );
    assert!(
        !said.contains("sound-copy sequence") && !said.contains("extract"),
        "{said}"
    );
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

/// A key that is not adopted has nothing to plan: `remove` says so (exit 0, as the verb does), `retire` refuses (exit 1, as the verb does).
#[test]
fn a_key_that_is_not_adopted_has_nothing_to_plan() {
    let repo = repository("s3p3-not-adopted");
    let output = trust(&repo, &["remove", "--key-id", "stranger", "--plan-only"]);
    support::ok(&output, "remove plan of a stranger");
    assert!(
        text(&output).contains("nothing to plan: stranger is not an adopted key"),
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

/// 0.68.0 Series 3 W2 (external 084 §2.2): **one condition, one sentence and one exit code**, whenever the key left. A key removed before the plan started said
/// *maintainer key was not trusted* and exited 0; a key removed while it ran (between a read of the policy and the plan's own derivation) was refused, *… is not
/// adopted any more*. The command reads the trust set once now, so the answer is a function of that one read, and the sentence says how the key left.
#[test]
fn a_removed_or_retired_key_is_one_sentence_and_exit_0_for_remove_and_exit_1_for_retire() {
    let repo = repository("s3p3-left");
    support::ok(
        &trust(&repo, &["remove", "--key-id", "ops"]),
        "remove ops for real",
    );
    let removed = trust(&repo, &["remove", "--key-id", "ops", "--plan-only"]);
    support::ok(&removed, "the plan of a key removed before it started");
    assert_eq!(
        String::from_utf8_lossy(&removed.stdout).trim(),
        "nothing to plan: ops is not adopted any more (it was removed)",
        "{}",
        text(&removed)
    );
    let retire_of_removed = trust(&repo, &["retire", "--key-id", "ops", "--plan-only"]);
    assert_eq!(
        retire_of_removed.status.code(),
        Some(1),
        "{}",
        text(&retire_of_removed)
    );
    assert!(
        text(&retire_of_removed).contains("ops is not adopted any more (it was removed)"),
        "retire's refusal says the same how-it-left sentence: {}",
        text(&retire_of_removed)
    );

    // A retired key is not this shape: see `remove_of_a_key_that_is_not_adopted_is_one_sentence_per_row`.
    let _ = std::fs::remove_dir_all(&repo);
}

fn verify_output(repo: &Path) -> String {
    let output = support::prikk(repo).args(["verify"]).output().unwrap();
    format!("{}\n{}", output.status.code().unwrap_or(-1), text(&output))
}

/// 0.68.0 Series 3b A (review of Series 3, finding 1): `remove` asks for one thing, *this key's signatures never count*, and **exits 0 exactly when that already holds**.
/// A key never adopted and one removed: nothing to do, in the plan's words and the verb's, exit 0. **A retired key: refused, exit 1**, for the plan and the verb: what it
/// signed before its point still counts, and `remove` does not change that. Before, the plan said *a retired key is not retired again* (a sentence about `retire`) and
/// the verb said *maintainer key was not trusted* (false), both exit 0. A refusal writes nothing: `verify` says the same before and after.
#[test]
fn remove_of_a_key_that_is_not_adopted_is_one_sentence_per_row() {
    let repo = repository("s3b-a-rows");
    support::ok(
        &trust(&repo, &["remove", "--key-id", "ops"]),
        "remove ops for real",
    );
    support::ok(
        &trust(
            &repo,
            &["add", "--key-id", "ops2", "--public-key", &key_hex(0x33)],
        ),
        "adopt ops2",
    );
    support::ok(
        &trust(&repo, &["retire", "--key-id", "ops2"]),
        "retire ops2 for real",
    );
    // Nothing to do: what the key signed never counts already. The plan and the verb say the same words, each after its own lead.
    for (id, how) in [
        ("stranger", "stranger is not an adopted key"),
        ("ops", "ops is not adopted any more (it was removed)"),
    ] {
        let plan = trust(&repo, &["remove", "--key-id", id, "--plan-only"]);
        support::ok(&plan, "the plan");
        assert_eq!(
            String::from_utf8_lossy(&plan.stdout).trim(),
            format!("nothing to plan: {how}"),
            "{id}: {}",
            text(&plan)
        );
        let verb = trust(&repo, &["remove", "--key-id", id]);
        support::ok(&verb, "the verb");
        assert_eq!(
            String::from_utf8_lossy(&verb.stdout).trim(),
            format!("nothing to do: {how}"),
            "{id}: {}",
            text(&verb)
        );
        assert!(
            !text(&verb).contains("was not trusted"),
            "the old sentence is gone: {}",
            text(&verb)
        );
    }
    // Retired: what it signed before its point still counts, so `remove` has not done what it asks. Refused, exit 1, one sentence for both.
    let before = (
        verify_output(&repo),
        text(&trust(&repo, &["list", "--format", "json"])),
    );
    let mut sentences = Vec::new();
    for args in [
        &["remove", "--key-id", "ops2", "--plan-only"][..],
        &["remove", "--key-id", "ops2"][..],
    ] {
        let output = trust(&repo, args);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {}", text(&output));
        let said = text(&output);
        assert!(
            said.contains("cannot remove ops2: ops2 was retired by transition")
                && said.contains("what it signed before its point still counts")
                && said.contains("`remove` cannot change a retired key"),
            "{args:?}: {said}"
        );
        assert!(
            !said.contains("not retired again") && !said.contains("was not trusted"),
            "{args:?}: neither of the old sentences: {said}"
        );
        sentences.push(said);
    }
    assert_eq!(
        sentences[0], sentences[1],
        "the plan and the verb say one sentence"
    );
    let after = (
        verify_output(&repo),
        text(&trust(&repo, &["list", "--format", "json"])),
    );
    assert_eq!(
        before, after,
        "a refusal writes nothing and changes nothing `verify` says"
    );
    // `retire`'s own sentence for a retired key is its own (0.69.0 Series 1c): without `--at` it does not move the point, and the sentence names `--at`, which **works**: the plan
    // of the form it names is made (and writes nothing).
    let retire = trust(&repo, &["retire", "--key-id", "ops2", "--plan-only"]);
    assert_eq!(retire.status.code(), Some(1), "{}", text(&retire));
    assert!(
        text(&retire).contains("ops2 was already retired by transition")
            && text(&retire).contains("`retire` without `--at` does not move its point")
            && text(&retire).contains("--key-id ops2 --at <ref>=<block>"),
        "{}",
        text(&retire)
    );
    let log = support::prikk(&repo)
        .args(["log", "--ref", "heads/main", "--format", "json"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&log.stdout).to_string();
    let start = said.find("\"block_id\": \"").expect("a block") + "\"block_id\": \"".len();
    let at = format!("heads/main={}", &said[start..start + 64]);
    let named = trust(
        &repo,
        &["retire", "--key-id", "ops2", "--at", &at, "--plan-only"],
    );
    support::ok(&named, "the form the sentence names");
    assert!(
        text(&named).contains("nothing was written"),
        "{}",
        text(&named)
    );
    let _ = std::fs::remove_dir_all(&repo);
}

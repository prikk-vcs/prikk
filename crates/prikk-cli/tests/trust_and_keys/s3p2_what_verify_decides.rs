//! 0.61.0 Series 3 part 2, through the compiled binary: **what `verify` decides for an object a retired key signed** (RFC 172 §3C, "what counts"). One repository per
//! case, each held by a test, and a red control for each rule (`.git-exclude/logs/0.61.0-series-3/red-control-part2-*.log`).
//!
//! **An object signed by the retired key counts if and only if the retirement's point reaches it:** a block that is an ancestor-or-equal of a recorded tip through
//! **every parent**; a ref-state or ref-update in that ref's log up to the recorded ref-state; a tag the snapshot lists. **Nothing after the point counts.** A
//! signature by a retired key on an object the point does not reach is a signature by a key not adopted for that object: on anything a **local** ref reaches it is
//! `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT` (blocking), and on history only `remotes/` reaches it is RFC 172 D's information (`received_unadopted[]`).
//!
//! The table (case → test):
//!
//! | case | test |
//! |---|---|
//! | the default point (every tip) | `at_the_default_point_nothing_fails` |
//! | a block at the point counts; one after it does not | `a_block_after_the_point_fails_and_one_at_it_counts` |
//! | a fork from a point block does not count | `a_fork_from_a_point_block_does_not_count` |
//! | a tag listed counts, a tag made after does not | `a_listed_tag_counts_and_a_later_one_does_not` |
//! | a merge after the point: the old block counts, the merge does not | `a_merge_after_the_point_fails_and_the_block_it_took_counts` |
//! | a block reached through a merge's other parent counts | `a_block_reached_through_every_parent_counts` |
//! | received-only is information; the same block on a local branch blocks | `received_only_history_is_information_and_a_local_branch_makes_it_blocking` |
//! | a rotation: K1 before the point counts, K2 after counts | `a_rotation_counts_the_old_key_before_and_the_new_one_after` |
//! | a rollback after the point | `crates/prikk-store/src/verify/tests/retirement.rs` |

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;
use crate::support::json::{Value, parse};

const FINDING: &str = "PRIKK-TRUST-SIGNED-AFTER-RETIREMENT";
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

fn trust(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .args(["trust", "maintainer"])
        .args(args)
        .output()
        .unwrap()
}

/// A second maintainer, adopted so that K can be retired (a repository never retires its last key).
fn adopt_ops(repo: &Path) {
    support::trust_maintainer(repo);
    support::ok(
        &trust(
            repo,
            &["add", "--key-id", "ops", "--public-key", &key_hex(0x22)],
        ),
        "adopt ops",
    );
}

fn blocks(repo: &Path, reference: &str) -> Vec<String> {
    let log = support::prikk(repo)
        .args(["log", "--ref", reference, "--format", "json"])
        .output()
        .unwrap();
    support::ok(&log, "log");
    let doc = parse(&String::from_utf8_lossy(&log.stdout));
    doc.get("blocks")
        .as_array()
        .iter()
        .map(|block| block.get("block_id").as_str().to_string())
        .collect()
}

fn verify_json(repo: &Path) -> (i32, Value) {
    let output = support::prikk(repo)
        .args(["verify", "--format", "json"])
        .output()
        .unwrap();
    (
        output.status.code().unwrap(),
        parse(&String::from_utf8_lossy(&output.stdout)),
    )
}

/// What `verify` flags: `(code, object type, object id)` of each trust issue.
fn issues(doc: &Value) -> Vec<(String, String, String)> {
    doc.get("publication_trust_issues")
        .as_array()
        .iter()
        .map(|issue| {
            (
                issue.get("code").as_str().to_string(),
                issue.get("object_type").as_str().to_string(),
                issue.get("object_id").as_str().to_string(),
            )
        })
        .collect()
}

fn flagged(doc: &Value, object_type: &str) -> Vec<String> {
    issues(doc)
        .into_iter()
        .filter(|(_, kind, _)| kind == object_type)
        .map(|(_, _, id)| id)
        .collect()
}

fn retire(repo: &Path, at: &[String]) -> Output {
    let mut args: Vec<&str> = vec!["retire", "--key-id", K];
    for point in at {
        args.push("--at");
        args.push(point);
    }
    trust(repo, &args)
}

/// Every issue is the new finding (nothing else is wrong in these repositories).
fn assert_all_signed_after_retirement(doc: &Value) {
    for (code, kind, id) in issues(doc) {
        assert_eq!(code, FINDING, "{kind} {id}");
    }
}

/// **At the default point (every current tip) nothing fails**: K signed everything, and everything is before the point.
#[test]
fn at_the_default_point_nothing_fails() {
    let repo = support::unique_repo("s3p2-default");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
    support::generation(&repo, "heads/main", "b.txt", b"b\n", "two");
    support::ok(&support::tag_create(&repo, "tags/v1", "heads/main"), "tag");
    adopt_ops(&repo);
    support::ok(&retire(&repo, &[]), "retire at the default point");
    let (code, doc) = verify_json(&repo);
    assert_eq!(code, 0, "{doc:?}");
    assert!(issues(&doc).is_empty());
    // K is no longer adopted: it cannot seal.
    std::fs::write(repo.join("c.txt"), b"c\n").unwrap();
    support::ok(&support::commit(&repo, "heads/main", "three"), "commit");
    let sealed = support::seal(&repo, "heads/main");
    assert_eq!(sealed.status.code(), Some(1), "{}", text(&sealed));
}

/// **A block at the point counts; one after it does not, and fails `verify`** with the new finding, naming the key, the point and the object.
#[test]
fn a_block_after_the_point_fails_and_one_at_it_counts() {
    let repo = support::unique_repo("s3p2-after");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
    support::generation(&repo, "heads/main", "b.txt", b"b\n", "two");
    adopt_ops(&repo);
    let log = blocks(&repo, "heads/main");
    let (two, one) = (log[0].clone(), log[1].clone());
    support::ok(
        &retire(&repo, &[format!("heads/main={one}")]),
        "retire at the first block",
    );
    let (code, doc) = verify_json(&repo);
    assert_eq!(code, 1, "verify fails: {doc:?}");
    assert_all_signed_after_retirement(&doc);
    let flagged_blocks = flagged(&doc, "block");
    assert_eq!(
        flagged_blocks,
        vec![two.clone()],
        "only the block after the point"
    );
    assert!(
        !issues(&doc).iter().any(|(_, _, id)| *id == one),
        "the block at the point counts"
    );
    // The ref-state that published the second block is after the recorded ref-state too; the first one is not.
    assert_eq!(flagged(&doc, "ref-state").len(), 1, "{doc:?}");
    // The message names the key, the point and the object.
    let message = doc.get("publication_trust_issues").as_array()[0]
        .get("message")
        .as_str()
        .to_string();
    for named in [K, "transition", &format!("heads/main={one}"), &two] {
        assert!(message.contains(named), "{named} in {message}");
    }
    // Its way out is manual, and the text says it too.
    let plain = text(&support::prikk(&repo).arg("verify").output().unwrap());
    assert!(plain.contains(FINDING), "{plain}");
    assert!(plain.contains("The way on is in place: (1) here, under an adopted key, `prikk branch create heads/<new> --from <point block>`"), "{plain}");
    assert!(
        !plain.contains("sound-copy sequence") && !plain.contains("`prikk extract --ref"),
        "{plain}"
    );
}

/// **A fork from a point block does not count**: a branch made from a block the point holds, with a block of its own after the point.
#[test]
fn a_fork_from_a_point_block_does_not_count() {
    let repo = support::unique_repo("s3p2-fork");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
    support::generation(&repo, "heads/main", "b.txt", b"b\n", "two");
    let main_log = blocks(&repo, "heads/main");
    support::ok(
        &support::branch_create(&repo, "heads/fork", "heads/main"),
        "fork",
    );
    support::ok(
        &support::prikk(&repo)
            .args(["branch", "switch", "heads/fork"])
            .output()
            .unwrap(),
        "switch",
    );
    support::generation(&repo, "heads/fork", "f.txt", b"f\n", "fork work");
    let fork_block = blocks(&repo, "heads/fork")[0].clone();
    adopt_ops(&repo);
    // The point names main alone, at its tip.
    support::ok(
        &retire(&repo, &[format!("heads/main={}", main_log[0])]),
        "retire at main's tip",
    );
    let (code, doc) = verify_json(&repo);
    assert_eq!(code, 1, "{doc:?}");
    assert_all_signed_after_retirement(&doc);
    assert_eq!(
        flagged(&doc, "block"),
        vec![fork_block],
        "only the fork's own block"
    );
}

/// **A tag the snapshot lists counts; a tag made after the point does not.** Both tags are K's; the point lists `tags/v1` only.
#[test]
fn a_listed_tag_counts_and_a_later_one_does_not() {
    let repo = support::unique_repo("s3p2-tags");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
    support::ok(&support::tag_create(&repo, "tags/v1", "heads/main"), "v1");
    support::generation(&repo, "heads/main", "b.txt", b"b\n", "two");
    support::ok(&support::tag_create(&repo, "tags/v2", "heads/main"), "v2");
    adopt_ops(&repo);
    let one = blocks(&repo, "heads/main")[1].clone();
    let two = blocks(&repo, "heads/main")[0].clone();
    support::ok(
        &retire(
            &repo,
            &[format!("heads/main={one}"), format!("tags/v1={one}")],
        ),
        "retire listing v1",
    );
    let (code, doc) = verify_json(&repo);
    assert_eq!(code, 1, "{doc:?}");
    assert_all_signed_after_retirement(&doc);
    assert_eq!(
        flagged(&doc, "tag").len(),
        1,
        "v2's tag object fails, v1's counts: {doc:?}"
    );
    assert!(flagged(&doc, "block").contains(&two));
    assert!(!flagged(&doc, "block").contains(&one));
}

/// A repository with `main` at G, a sibling branch with its own sealed block F, and K's merge of the sibling into main (M, a merge block whose parents are
/// main's tip and F). Returns `(G, F, M)`.
fn merged(repo: &Path) -> (String, String, String) {
    support::init(repo);
    support::generation(repo, "heads/main", "a.txt", b"a\n", "genesis");
    let g = blocks(repo, "heads/main")[0].clone();
    support::ok(
        &support::branch_create(repo, "heads/feature", "heads/main"),
        "branch",
    );
    support::ok(
        &support::prikk(repo)
            .args(["branch", "switch", "heads/feature"])
            .output()
            .unwrap(),
        "switch to the sibling",
    );
    support::generation(repo, "heads/feature", "c.txt", b"sibling\n", "sibling work");
    let f = blocks(repo, "heads/feature")[0].clone();
    support::ok(
        &support::prikk(repo)
            .args(["branch", "switch", "heads/main"])
            .output()
            .unwrap(),
        "switch back",
    );
    support::generation(repo, "heads/main", "m.txt", b"main work\n", "main work");
    let merge = support::prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", K)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        )
        .args([
            "merge",
            "--allow-no-audit",
            "--baseline-block",
            &g,
            "--into",
            "heads/main",
            "--from",
            "heads/feature",
        ])
        .output()
        .unwrap();
    support::ok(&merge, "merge");
    let m = blocks(repo, "heads/main")[0].clone();
    (g, f, m)
}

/// **A merge after the point that takes a K-signed block from before it: the old block counts, and the merge, signed by K, does not.**
#[test]
fn a_merge_after_the_point_fails_and_the_block_it_took_counts() {
    let repo = support::unique_repo("s3p2-merge-after");
    let (_g, f, m) = merged(&repo);
    adopt_ops(&repo);
    let main_before_merge = blocks(&repo, "heads/main")[1].clone();
    support::ok(
        &retire(
            &repo,
            &[
                format!("heads/main={main_before_merge}"),
                format!("heads/feature={f}"),
            ],
        ),
        "retire before the merge",
    );
    let (code, doc) = verify_json(&repo);
    assert_eq!(code, 1, "{doc:?}");
    assert_all_signed_after_retirement(&doc);
    assert_eq!(flagged(&doc, "block"), vec![m], "only the merge");
}

/// **Through every parent**: the point holds the merge itself, and the sibling's block is reached only through the merge's second parent. It counts.
#[test]
fn a_block_reached_through_every_parent_counts() {
    let repo = support::unique_repo("s3p2-merge-parents");
    let (_g, _f, m) = merged(&repo);
    adopt_ops(&repo);
    support::ok(
        &retire(&repo, &[format!("heads/main={m}")]),
        "retire at the merge",
    );
    let (code, doc) = verify_json(&repo);
    // The sibling branch's own ref is not in the point: its ref-states are after it, and its tip block is reached through the merge.
    assert_all_signed_after_retirement(&doc);
    assert!(
        flagged(&doc, "block").is_empty(),
        "every block is an ancestor of the merge: {doc:?}"
    );
    assert_eq!(
        code, 1,
        "the sibling's own ref-states are not in the point: {doc:?}"
    );
}

/// A copy of the repository at `from` (its worktree and its `.prikk`), as a second repository that starts from the same history.
fn copy_repository(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_repository(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// **Received-only history signed by K after the point is information (D); the same block on a local branch is blocking.** B starts as a copy of A, seals one
/// more block under K, and A imports B's bundle; A then retires K at its own tips, so the received block is past the point. A merge of it into a local branch (signed
/// by `ops`, which is adopted) is what makes a local ref reach it.
#[test]
fn received_only_history_is_information_and_a_local_branch_makes_it_blocking() {
    let a = support::unique_repo("s3p2-recv-a");
    support::init(&a);
    support::generation(&a, "heads/main", "a.txt", b"a\n", "a one");
    let genesis = blocks(&a, "heads/main")[0].clone();
    let b = support::unique_repo("s3p2-recv-b");
    std::fs::remove_dir_all(&b).unwrap();
    copy_repository(&a, &b);
    support::generation(&b, "heads/main", "b.txt", b"from b\n", "b one");
    let received_block = blocks(&b, "heads/main")[0].clone();
    let bundle = b.join("b.bundle");
    support::ok(
        &support::prikk(&b)
            .args([
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                bundle.to_str().unwrap(),
            ])
            .output()
            .unwrap(),
        "export",
    );
    adopt_ops(&a);
    support::ok(
        &support::prikk(&a)
            .args(["bundle", "import", "--input", bundle.to_str().unwrap()])
            .output()
            .unwrap(),
        "import",
    );
    let (code, doc) = verify_json(&a);
    assert_eq!(code, 0, "before the retirement: {doc:?}");
    let a_before = support::unique_repo("s3p2-recv-a-before");
    std::fs::remove_dir_all(&a_before).unwrap();
    copy_repository(&a, &a_before);
    support::ok(&retire(&a, &[]), "retire K at A's own tips");
    let (code, doc) = verify_json(&a);
    assert_eq!(
        code, 0,
        "received-only history past the point is information: {doc:?}"
    );
    assert!(issues(&doc).is_empty(), "{doc:?}");
    let received = doc.get("received_unadopted").as_array();
    assert!(
        received
            .iter()
            .any(|item| item.get("object_id").as_str() == received_block
                && item.get("key_id").as_str() == K),
        "{doc:?}"
    );
    // The same block, on a local branch: a second copy of A (taken before the retirement) merges it in under K, then retires K at main's genesis.
    let merged = support::unique_repo("s3p2-recv-a2");
    std::fs::remove_dir_all(&merged).unwrap();
    copy_repository(&a_before, &merged);
    let merge = support::prikk(&merged)
        .env("PRIKK_MAINTAINER_KEY_ID", K)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        )
        .args([
            "merge",
            "--allow-no-audit",
            "--baseline-block",
            &genesis,
            "--into",
            "heads/main",
            "--from",
            "remotes/heads/main",
        ])
        .output()
        .unwrap();
    support::ok(&merge, "K merges the received block into main");
    support::ok(
        &retire(&merged, &[format!("heads/main={genesis}")]),
        "retire K at main's genesis",
    );
    let (code, doc) = verify_json(&merged);
    assert_eq!(code, 1, "{doc:?}");
    assert!(
        flagged(&doc, "block").contains(&received_block),
        "the block K signed past the point, now on a local ref: {doc:?}"
    );
    assert_all_signed_after_retirement(&doc);
}

/// **A rotation**: K's work before the point counts, and the new key's work after counts.
#[test]
fn a_rotation_counts_the_old_key_before_and_the_new_one_after() {
    let repo = support::unique_repo("s3p2-rotate");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "by k1");
    support::ok(
        &trust(
            &repo,
            &[
                "rotate",
                "--from",
                K,
                "--to",
                "k2",
                "--public-key",
                &key_hex(0x33),
            ],
        ),
        "rotate",
    );
    let (code, doc) = verify_json(&repo);
    assert_eq!(code, 0, "K1's work before the point counts: {doc:?}");
    // K2 seals after.
    std::fs::write(repo.join("b.txt"), b"b\n").unwrap();
    support::ok(&support::commit(&repo, "heads/main", "by k2"), "commit");
    let sealed = support::prikk(&repo)
        .env("PRIKK_MAINTAINER_KEY_ID", "k2")
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&[0x33; 32])),
        )
        .args(["seal", "--allow-no-audit", "--ref", "heads/main"])
        .output()
        .unwrap();
    support::ok(&sealed, "k2 seals");
    let (code, doc) = verify_json(&repo);
    assert_eq!(code, 0, "K2's work after the rotation counts: {doc:?}");
    // And K1 cannot seal any more.
    std::fs::write(repo.join("c.txt"), b"c\n").unwrap();
    support::ok(
        &support::commit(&repo, "heads/main", "by k1 again"),
        "commit",
    );
    let refused = support::seal(&repo, "heads/main");
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    let _ = PathBuf::new();
}

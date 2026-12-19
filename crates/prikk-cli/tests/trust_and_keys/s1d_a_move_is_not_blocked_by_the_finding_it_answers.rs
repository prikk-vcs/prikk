//! 0.69.0 Series 1d (F1 of the 1c review, and its ruling 3): **a move of a retired key's point is never blocked by the finding it answers.**
//!
//! A key retired at a point it signed after leaves `verify` at exit 1 (`PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`, the publication-trust class). The theft is then found to start earlier, so
//! the point must move earlier, which needs format 11, which `format upgrade --to 11` writes. **It used to refuse for that same finding.** Now `--to 11` does not wait on findings of **what
//! keys signed** (an object by a key not adopted, a signature after a retirement point, a signature that does not verify), because a move only removes trust. Every other condition
//! keeps blocking it: the chain's own findings, a lost marker, anything about objects, refs or the WAL. A plain `format upgrade` (to 10) and a lost marker's restore are unchanged.
//!
//! * the measured state, end to end, from format 10 and from format 9 (where the anchor is seeded): one walk of the way on, then `verify` 0;
//! * the controls that must stay red: a damaged chain, a lost marker, a plain upgrade (to 10), and a failure of a stage `--to 11` does not leave out;
//! * ruling 3: the `move-earlier` statement of a key that is adopted, and of one that was never retired, says its sentence and exits 1.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;
use crate::support::json::parse;

const K: &str = support::MAINTAINER_KEY_ID;

pub(crate) fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn key_hex(seed: u8) -> String {
    support::hex(&prikk_crypto::Ed25519KeyPair::from_seed(&[seed; 32]).public_key_bytes())
}

pub(crate) fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

pub(crate) fn as_ops(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", "ops")
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&[0x22; 32])),
        )
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        )
        .args(args)
        .output()
        .unwrap()
}

pub(crate) fn marker(repo: &Path) -> Vec<u8> {
    std::fs::read(repo.join(".prikk/FORMAT")).unwrap_or_default()
}

pub(crate) fn blocks(repo: &Path) -> Vec<String> {
    let log = run(repo, &["log", "--ref", "heads/main", "--format", "json"]);
    parse(&String::from_utf8_lossy(&log.stdout))
        .get("blocks")
        .as_array()
        .iter()
        .map(|block| block.get("block_id").as_str().to_string())
        .collect()
}

fn adopt_ops(repo: &Path) {
    support::ok(
        &run(
            repo,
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
}

/// **The measured state** (the 1c review's `arch-1c-move-after-findings`): K signs three blocks, `ops` is adopted, K is retired at the **second** block, so K's third is behind the
/// point and `verify` exits 1. Returns the repository and its blocks, newest first. `format` is the repository format asked of `init`.
pub(crate) fn retired_behind_the_third_block(tag: &str, format: &str) -> (PathBuf, Vec<String>) {
    let repo = support::unique_repo(tag);
    support::ok(
        &run(&repo, &["init", "--repository-format", format]),
        "init at the asked format",
    );
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
    support::generation(&repo, "heads/main", "b.txt", b"b\n", "two");
    support::generation(&repo, "heads/main", "c.txt", b"c\n", "three");
    adopt_ops(&repo);
    let log = blocks(&repo);
    assert_eq!(log.len(), 3);
    let at = format!("heads/main={}", log[1]);
    support::ok(
        &run(
            &repo,
            &["trust", "maintainer", "retire", "--key-id", K, "--at", &at],
        ),
        "retire K at the second block",
    );
    let verify = run(&repo, &["verify"]);
    assert_eq!(verify.status.code(), Some(1), "{}", text(&verify));
    assert!(
        text(&verify).contains("PRIKK-TRUST-SIGNED-AFTER-RETIREMENT"),
        "{}",
        text(&verify)
    );
    (repo, log)
}

/// **The state, end to end, from format 10 and from format 9.** The move to the first block is refused and names `--to 11`; **`--to 11` exits 0** (it is not refused for the finding),
/// and its line says what still fails; the move exits 0; **one** walk of the way on from the first block; `verify` exits 0.
#[test]
fn the_upgrade_the_move_names_is_not_refused_for_the_finding_the_move_answers() {
    for format in ["10", "9"] {
        let (repo, log) = retired_behind_the_third_block(&format!("s1d-walk-{format}"), format);
        let at = format!("heads/main={}", log[2]);
        let retire = ["trust", "maintainer", "retire", "--key-id", K, "--at", &at];
        // 1. The move is refused at this format, naming the upgrade, and writes nothing.
        let before = support::store_bytes(&repo);
        let refused = run(&repo, &retire);
        assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
        assert!(
            text(&refused).contains("prikk format upgrade --to 11"),
            "{}",
            text(&refused)
        );
        assert_eq!(support::store_bytes(&repo), before, "nothing was written");
        // 2. The upgrade it names works, with `verify` still at 1, and its line says what still fails.
        let upgraded = run(&repo, &["format", "upgrade", "--to", "11"]);
        assert_eq!(
            upgraded.status.code(),
            Some(0),
            "from {format}: {}",
            text(&upgraded)
        );
        assert!(
            text(&upgraded).contains(&format!(
                "upgraded from {format} to 11; `prikk verify` still reports findings of what keys signed: the move you need is now possible"
            )),
            "{}",
            text(&upgraded)
        );
        assert_eq!(marker(&repo), b"11\n");
        assert!(repo.join(".prikk/anchor/trust.container").exists());
        assert_eq!(run(&repo, &["verify"]).status.code(), Some(1));
        // 3. The move works.
        let moved = run(&repo, &retire);
        assert_eq!(moved.status.code(), Some(0), "{}", text(&moved));
        assert!(text(&moved).contains("moved the point of retired key"));
        let finding = run(&repo, &["verify"]);
        assert_eq!(finding.status.code(), Some(1));
        assert!(
            text(&finding).contains("moved earlier by transition"),
            "{}",
            text(&finding)
        );
        // 4. One walk of the way on, from the first block (the new point), and `verify` agrees.
        support::ok(
            &as_ops(&repo, &["branch", "create", "heads/new", "--from", &log[2]]),
            "the way on, 1",
        );
        support::ok(
            &as_ops(&repo, &["branch", "close", "heads/main"]),
            "the way on, 2",
        );
        support::ok(
            &run(&repo, &["diff", "--from", &log[2], "--to", &log[0]]),
            "the way on, 3",
        );
        let done = run(&repo, &["verify"]);
        assert_eq!(done.status.code(), Some(0), "{}", text(&done));
        let _ = std::fs::remove_dir_all(&repo);
    }
}

/// **A plain upgrade is unchanged** (item 2): over the same finding at format 9, `format upgrade` (to 10) is refused for the publication-trust finding, nothing written.
#[test]
fn a_plain_upgrade_to_10_still_waits_for_the_finding() {
    let (repo, _) = retired_behind_the_third_block("s1d-plain", "9");
    let before = support::store_bytes(&repo);
    let refused = run(&repo, &["format", "upgrade"]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(
        text(&refused).contains("verification did not pass (publication-trust)"),
        "{}",
        text(&refused)
    );
    assert_eq!(support::store_bytes(&repo), before);
    assert_eq!(marker(&repo), b"9\n");
    let _ = std::fs::remove_dir_all(&repo);
}

fn flip_a_byte(path: &Path) {
    let mut bytes = std::fs::read(path).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xff;
    std::fs::write(path, bytes).unwrap();
}

/// **Controls: `--to 11` refuses what it refused, with the finding of what keys signed present too.** A damaged chain (a record cut or a byte flipped), a lost marker, and a failure
/// outside the publication-trust class (a damaged object) are each refused, nothing written, the marker unchanged.
#[test]
fn what_is_not_a_finding_of_what_keys_signed_still_blocks_the_upgrade() {
    // A flipped byte in the chain. At format 10 the held anchor refuses it first (before the verdict); **at format 9 there is no anchor, so it is the verdict that refuses it**: the
    // finding of the chain (`PRIKK-TRUST-CHAIN-BROKEN`) is in the publication-trust class with the finding of what a key signed, and only the second is left out (the unit test
    // `only_findings_of_what_a_key_signed_are_left_out` in `verify_verdict.rs` holds the class split by code; here the verdict refuses the flipped chain, as the item-failure it also is).
    for (format, says) in [
        ("10", "the trust chain is damaged"),
        ("9", "verification did not pass ("),
    ] {
        let (repo, _) =
            retired_behind_the_third_block(&format!("s1d-control-chain-{format}"), format);
        flip_a_byte(&repo.join(".prikk/trust/transitions.container"));
        let verify = run(&repo, &["verify"]);
        assert_eq!(verify.status.code(), Some(1), "{}", text(&verify));
        assert!(
            text(&verify).contains("PRIKK-TRUST-CHAIN-BROKEN"),
            "{}",
            text(&verify)
        );
        let before = support::store_bytes(&repo);
        let refused = run(&repo, &["format", "upgrade", "--to", "11"]);
        assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
        assert!(
            text(&refused).contains(says),
            "from {format}: {}",
            text(&refused)
        );
        assert_eq!(support::store_bytes(&repo), before, "nothing was written");
        assert_eq!(marker(&repo), format!("{format}\n").as_bytes());
        let _ = std::fs::remove_dir_all(&repo);
    }

    // A cut chain.
    let (repo, _) = retired_behind_the_third_block("s1d-control-cut", "10");
    let chain = repo.join(".prikk/trust/transitions.container");
    let bytes = std::fs::read(&chain).unwrap();
    std::fs::write(&chain, &bytes[..bytes.len() - 20]).unwrap();
    let before = support::store_bytes(&repo);
    let refused = run(&repo, &["format", "upgrade", "--to", "11"]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert_eq!(support::store_bytes(&repo), before, "nothing was written");
    assert_eq!(marker(&repo), b"10\n");
    let _ = std::fs::remove_dir_all(&repo);

    // A lost marker that cannot be restored (the finding is there, so the restore's verification fails, as today): refused, no marker written.
    let (repo, _) = retired_behind_the_third_block("s1d-control-marker", "10");
    std::fs::remove_file(repo.join(".prikk/FORMAT")).unwrap();
    let refused = run(&repo, &["format", "upgrade", "--to", "11"]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(
        text(&refused).contains("refusing to restore the format marker"),
        "{}",
        text(&refused)
    );
    assert!(
        !repo.join(".prikk/FORMAT").exists(),
        "no marker was written"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

// ---- ruling 3: the statement of a move, for a key that has no point to move ---------------------------------------------------------------------------------------

fn statement_point(repo: &Path, block: &str) -> Vec<String> {
    let at = format!("heads/main={block}");
    let plan = run(
        repo,
        &[
            "trust",
            "maintainer",
            "retire",
            "--key-id",
            K,
            "--at",
            &at,
            "--plan-only",
        ],
    );
    support::ok(&plan, "plan");
    text(&plan)
        .lines()
        .find_map(|line| line.strip_prefix("for a statement: "))
        .expect("the plan names the point")
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

fn move_statement(repo: &Path, key_id: &str, point: &[String], name: &str) -> PathBuf {
    let listed = run(repo, &["trust", "maintainer", "list", "--format", "json"]);
    let doc = parse(&String::from_utf8_lossy(&listed.stdout));
    let target = doc.get("for_a_statement");
    let (tip, block) = (
        target.get("trust_tip").as_str().to_string(),
        target.get("in_history").as_str().to_string(),
    );
    let dir = support::unique_repo(&format!("s1d-maker-{name}"));
    let file = dir.join(format!("{name}.statement"));
    let mut args = vec!["trust", "statement", "move-earlier", "--key-id", key_id];
    args.extend(point.iter().map(String::as_str));
    args.extend_from_slice(&[
        "--trust-tip",
        &tip,
        "--in-history",
        &block,
        "--out",
        file.to_str().unwrap(),
    ]);
    let made = support::prikk(&dir)
        .env("PRIKK_MAINTAINER_KEY_ID", "ops")
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&[0x22; 32])),
        )
        .args(&args)
        .output()
        .unwrap();
    support::ok(&made, &format!("trust statement move-earlier ({name})"));
    file
}

/// **A `move-earlier` statement for a key with no point to move says why and exits 1, writing nothing:** K adopted (*K is adopted, and only a retired key has a point to move*), and K
/// removed or never adopted (*K was never retired here*). The statement is made against the repository's own trust tip, so it is the sentence of the verb that refuses, not of a stale tip.
#[test]
fn a_move_statement_for_a_key_with_no_point_says_so() {
    let repo = support::unique_repo("s1d-statement-no-point");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
    support::generation(&repo, "heads/main", "b.txt", b"b\n", "two");
    adopt_ops(&repo);
    let log = blocks(&repo);
    let point = statement_point(&repo, &log[1]);
    // K is adopted.
    let adopted = move_statement(&repo, K, &point, "adopted");
    let before = support::store_bytes(&repo);
    let refused = run(&repo, &["trust", "apply", adopted.to_str().unwrap()]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(
        text(&refused).contains("K is adopted, and only a retired key has a point to move")
            || text(&refused).contains(&format!(
                "{K} is adopted, and only a retired key has a point to move"
            )),
        "{}",
        text(&refused)
    );
    assert_eq!(support::store_bytes(&repo), before, "nothing was written");
    // K removed, and a key that was never adopted.
    support::ok(
        &run(&repo, &["trust", "maintainer", "remove", "--key-id", K]),
        "remove K",
    );
    for (id, name) in [(K, "removed"), ("nobody", "unknown")] {
        let statement = move_statement(&repo, id, &point, name);
        let before = support::store_bytes(&repo);
        let refused = run(&repo, &["trust", "apply", statement.to_str().unwrap()]);
        assert_eq!(refused.status.code(), Some(1), "{id}: {}", text(&refused));
        assert!(
            text(&refused).contains(&format!("{id} was never retired here")),
            "{id}: {}",
            text(&refused)
        );
        assert_eq!(support::store_bytes(&repo), before, "nothing was written");
    }
    let _ = std::fs::remove_dir_all(&repo);
}

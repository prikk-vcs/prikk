//! 0.69.0 Series 1c part C: **the words around a retired key's point.**
//!
//! * The finding names **the effective point and the transition that moved it** (and the one that retired the key).
//! * A plan of a retirement or a move names **the blocks of other keys that come after the point** (`<n> block(s) on <ref> (J: 1)`) beside the way on in place.
//! * A move of a key that is adopted as another id too prints the pair note `retire` prints.
//! * `trust maintainer list --format json` gives a move the action `move-earlier`.
//!
//! Every sentence here that names a command is run by a test, in the same state (`s3p4_the_way_out_after_an_earlier_point.rs` runs the way on end to end).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;
use crate::support::json::parse;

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

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn as_ops(repo: &Path, args: &[&str]) -> Output {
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

fn blocks(repo: &Path) -> Vec<String> {
    let log = run(repo, &["log", "--ref", "heads/main", "--format", "json"]);
    parse(&String::from_utf8_lossy(&log.stdout))
        .get("blocks")
        .as_array()
        .iter()
        .map(|block| block.get("block_id").as_str().to_string())
        .collect()
}

/// K signs three blocks, `ops` is adopted and signs a fourth, and K is retired at that tip. Newest block first.
fn retired_with_an_ops_block(tag: &str) -> (PathBuf, Vec<String>) {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    for (name, content) in [("a.txt", "a\n"), ("b.txt", "b\n"), ("c.txt", "c\n")] {
        support::generation(&repo, "heads/main", name, content.as_bytes(), name);
    }
    support::ok(
        &run(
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
    std::fs::write(repo.join("d.txt"), b"d\n").unwrap();
    support::ok(
        &as_ops(&repo, &["commit", "--ref", "heads/main", "-m", "ops d"]),
        "ops commits",
    );
    support::ok(
        &as_ops(&repo, &["seal", "--allow-no-audit", "--ref", "heads/main"]),
        "ops seals",
    );
    support::ok(
        &run(&repo, &["trust", "maintainer", "retire", "--key-id", K]),
        "retire K at the tip",
    );
    let log = blocks(&repo);
    assert_eq!(log.len(), 4);
    (repo, log)
}

/// **The plan names the other keys' blocks after the point, and the way on in place; the commands it names run.**
#[test]
fn a_plan_names_the_other_keys_blocks_after_the_point_and_the_way_on() {
    let (repo, log) = retired_with_an_ops_block("s1c-c-plan");
    // K's point is the ops block (the tip). A move to the second block leaves the third (K) stopped and the ops block (ops) after the point.
    support::ok(
        &run(&repo, &["format", "upgrade", "--to", "11"]),
        "upgrade --to 11",
    );
    let at = format!("heads/main={}", log[2]);
    let plan = run(
        &repo,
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
    let said = text(&plan);
    assert!(
        said.contains("blocks of other keys after the point, which a new branch from the point leaves out: 1 block(s) on heads/main (ops: 1)"),
        "{said}"
    );
    for step in [
        "The way on is in place: `prikk branch create heads/<new> --from <point block>`",
        "`prikk branch close <ref>` for each ref above",
        "`prikk diff --from <point block> --to <old tip>`",
    ] {
        assert!(said.contains(step), "`{step}`: {said}");
    }
    assert!(
        !said.contains("sound-copy") && !said.contains("extract"),
        "no sentence copies the old tip: {said}"
    );
    // The move is made, and the finding names the point and the transition that moved it.
    let moved = run(
        &repo,
        &["trust", "maintainer", "retire", "--key-id", K, "--at", &at],
    );
    support::ok(&moved, "the move");
    let verify = run(&repo, &["verify"]);
    assert_eq!(verify.status.code(), Some(1), "{}", text(&verify));
    let said = text(&verify);
    assert!(
        said.contains(
            "which was retired at transition 3 and moved earlier by transition 4 to heads/main="
        ) && said.contains(&format!("heads/main={}", log[2])),
        "{said}"
    );
    // The way on the finding names, run: a branch from the point's block, closing the stopped ref.
    let point = &log[2];
    support::ok(
        &as_ops(&repo, &["branch", "create", "heads/new", "--from", point]),
        "the way on, step 1",
    );
    support::ok(
        &as_ops(&repo, &["branch", "close", "heads/main"]),
        "the way on, step 2",
    );
    support::ok(
        &run(&repo, &["diff", "--from", point, "--to", &log[0]]),
        "the way on, step 3",
    );
    assert_eq!(run(&repo, &["verify"]).status.code(), Some(0));
    // The list names the move.
    let list = run(&repo, &["trust", "maintainer", "list", "--format", "json"]);
    let doc = parse(&String::from_utf8_lossy(&list.stdout));
    let actions: Vec<String> = doc
        .get("chain")
        .as_array()
        .iter()
        .map(|record| record.get("action").as_str().to_string())
        .collect();
    assert_eq!(
        actions,
        ["add", "add", "retire", "move-earlier"],
        "{actions:?}"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// **A move of a key that is adopted as another id too prints the pair note** `retire` prints, and `retire` of the id still does.
#[test]
fn a_move_of_a_pair_id_prints_the_pair_note() {
    let repo = support::unique_repo("s1c-c-pair");
    support::init(&repo);
    let layout = prikk_store::RepositoryLayout::open(&repo).unwrap();
    let public = support::maintainer_public_key_hex();
    let mut bytes = [0_u8; 32];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&public[index * 2..index * 2 + 2], 16).unwrap();
    }
    let other = prikk_crypto::Ed25519KeyPair::from_seed(&[0x33; 32]).public_key_bytes();
    for (id, key) in [(K, bytes), ("y-second", bytes), ("g-other", other)] {
        prikk_store::adopt_unchecked_for_test_support(&layout, id, key).unwrap();
    }
    for (name, content) in [("a.txt", "a\n"), ("b.txt", "b\n"), ("c.txt", "c\n")] {
        support::generation(&repo, "heads/main", name, content.as_bytes(), name);
    }
    let retired = run(&repo, &["trust", "maintainer", "retire", "--key-id", K]);
    support::ok(&retired, "retire the id of the pair");
    assert!(
        text(&retired).contains(&format!("the key of {K} is also adopted as y-second")),
        "{}",
        text(&retired)
    );
    support::ok(
        &run(&repo, &["format", "upgrade", "--to", "11"]),
        "upgrade --to 11",
    );
    let log = blocks(&repo);
    let at = format!("heads/main={}", log[1]);
    let moved = run(
        &repo,
        &["trust", "maintainer", "retire", "--key-id", K, "--at", &at],
    );
    support::ok(&moved, "the move");
    let said = text(&moved);
    assert!(
        said.contains(&format!("note: the key of {K} is also adopted as y-second"))
            && said.contains("to stop it: "),
        "{said}"
    );
    // The way to stop it the note names works.
    support::ok(
        &run(
            &repo,
            &["trust", "maintainer", "retire", "--key-id", "y-second"],
        ),
        "retire the other id of the pair",
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// **`remove` of a retired key names `retire --at`, with `format upgrade --to 11` where the format needs it; both commands run, in that order, and the move works.**
#[test]
fn remove_of_a_retired_key_names_the_way_and_the_way_works() {
    let (repo, log) = retired_with_an_ops_block("s1c-c-remove");
    let refused = run(&repo, &["trust", "maintainer", "remove", "--key-id", K]);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    let said = text(&refused);
    for named in [
        &format!(
            "`prikk trust maintainer retire --key-id {K} --at <ref>=<block>` moves it earlier"
        ),
        "`prikk format upgrade --to 11`",
    ] {
        assert!(said.contains(named), "`{named}`: {said}");
    }
    // The repository is at 10: the move is refused first, naming the upgrade; the upgrade runs; then the move.
    let at = format!("heads/main={}", log[2]);
    let early = run(
        &repo,
        &["trust", "maintainer", "retire", "--key-id", K, "--at", &at],
    );
    assert_eq!(early.status.code(), Some(1), "{}", text(&early));
    assert!(text(&early).contains("prikk format upgrade --to 11"));
    support::ok(
        &run(&repo, &["format", "upgrade", "--to", "11"]),
        "the upgrade the refusal names",
    );
    let moved = run(
        &repo,
        &["trust", "maintainer", "retire", "--key-id", K, "--at", &at],
    );
    support::ok(&moved, "the move the remove names");
    assert!(text(&moved).contains(&format!("moved the point of retired key {K} earlier")));
    let _ = std::fs::remove_dir_all(&repo);
}

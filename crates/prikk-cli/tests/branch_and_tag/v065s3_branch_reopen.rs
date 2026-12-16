//! `prikk branch reopen` (0.65.0 Series 3, rules 1, 2, 3 and 5), end to end on the compiled binary.
//!
//! The one way a closed branch opens again: close's gate, the closed RefState's own target, the next sequence, a compare-and-swap against the RefState read,
//! and a refusal where the repository no longer trusts the branch's history (a removed signer's work, a middle block's as much as the tip's; a retired
//! signer's stays accepted, Series 2's columns 3 and 4).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use prikk_object::{ObjectId, ObjectType, RefStatePayload};
use prikk_store::{
    Ed25519MaintainerSigner, FileObjectStore, MaintainerSigner, ObjectReader, RefStore,
    RepositoryLayout,
};

pub(super) const SEED_ONE: &str =
    "111122223333444455556666777788889999aaaabbbbccccddddeeeeffff0000";
const SEED_TWO: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const SEED_STRANGER: &str = "3333333333333333333333333333333333333333333333333333333333333333";

pub(super) fn prikk(repo: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_prikk"));
    cmd.current_dir(repo);
    support::isolate_key_environment(&mut cmd);
    cmd
}

pub(super) fn as_maintainer(repo: &Path, key_id: &str, seed: &str, args: &[&str]) -> Output {
    prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", key_id)
        .env("PRIKK_MAINTAINER_SEED_FILE", support::seed_file(seed))
        .args(args)
        .output()
        .unwrap()
}

pub(super) fn one(repo: &Path, args: &[&str]) -> Output {
    as_maintainer(repo, "key-one", SEED_ONE, args)
}

pub(super) fn ok(output: &Output, what: &str) {
    assert!(
        output.status.success(),
        "{what} failed (status {:?})\nstdout: {}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

pub(super) fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

fn hex_of(seed_hex: &str, key_id: &str) -> String {
    let mut seed = [0_u8; 32];
    for (index, byte) in seed.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&seed_hex[index * 2..index * 2 + 2], 16).unwrap();
    }
    let signer = Ed25519MaintainerSigner::from_seed(key_id, &seed).unwrap();
    signer
        .public_key_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(super) fn unique_repo(tag: &str) -> PathBuf {
    let mut dir = std::env::temp_dir();
    dir.push(format!(
        "prikk-cli-v065s3-{tag}-{}",
        support::unique_suffix()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub(super) fn adopt(repo: &Path, key_id: &str, seed: &str) {
    let out = prikk(repo)
        .args([
            "trust",
            "maintainer",
            "add",
            "--key-id",
            key_id,
            "--public-key",
            &hex_of(seed, key_id),
        ])
        .output()
        .unwrap();
    ok(&out, "trust maintainer add");
}

pub(super) fn commit_on_main(repo: &Path, content: &str) {
    std::fs::write(repo.join("s.txt"), content).unwrap();
    let out = prikk(repo)
        .env("PRIKK_AUTHOR_KEY_ID", "e2e-author")
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file("00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff"),
        )
        .args(["commit", "--ref", "heads/main", "-m", content])
        .output()
        .unwrap();
    ok(&out, "commit heads/main");
}

pub(super) fn seal_main(repo: &Path, key_id: &str, seed: &str) {
    ok(
        &as_maintainer(
            repo,
            key_id,
            seed,
            &["seal", "--allow-no-audit", "--ref", "heads/main"],
        ),
        "seal heads/main",
    );
}

/// `init`, key one adopted, `heads/main` sealed once by key one.
pub(super) fn seeded(tag: &str) -> PathBuf {
    let repo = unique_repo(tag);
    ok(&prikk(&repo).arg("init").output().unwrap(), "init");
    adopt(&repo, "key-one", SEED_ONE);
    commit_on_main(&repo, "one\n");
    seal_main(&repo, "key-one", SEED_ONE);
    repo
}

/// `heads/x` created from `heads/main` and closed, by key one.
pub(super) fn closed_x(repo: &Path) {
    ok(
        &one(
            repo,
            &["branch", "create", "heads/x", "--from", "heads/main"],
        ),
        "branch create heads/x",
    );
    ok(
        &one(repo, &["branch", "close", "heads/x"]),
        "branch close heads/x",
    );
}

pub(super) fn pointer(repo: &Path, name: &str) -> ObjectId {
    let layout = RepositoryLayout::open(repo).unwrap();
    RefStore::new(layout)
        .read_current_ref_state_id(name)
        .unwrap()
        .unwrap()
}

pub(super) fn state_of(repo: &Path, id: ObjectId) -> RefStatePayload {
    let layout = RepositoryLayout::open(repo).unwrap();
    let envelope = FileObjectStore::new(layout)
        .read_typed(id, ObjectType::RefState)
        .unwrap()
        .unwrap();
    RefStatePayload::decode_canonical(&envelope.canonical_payload, envelope.schema_version).unwrap()
}

pub(super) fn verify_exit(repo: &Path) -> Option<i32> {
    prikk(repo).arg("verify").output().unwrap().status.code()
}

/// Rule 2: same target, next sequence, the closed state as its predecessor, the field cleared; `verify` passes and the branch lists again.
#[test]
fn reopen_publishes_the_same_target_open_and_says_so() {
    let repo = seeded("reopen-shape");
    closed_x(&repo);
    let closed_id = pointer(&repo, "heads/x");
    let closed = state_of(&repo, closed_id);
    assert!(closed.closed);

    let out = one(&repo, &["branch", "reopen", "heads/x"]);
    ok(&out, "branch reopen heads/x");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        stdout.trim(),
        format!(
            "reopened branch heads/x at block {}; nothing in its history changed",
            closed.target_object_id
        )
    );

    let reopened_id = pointer(&repo, "heads/x");
    assert_ne!(reopened_id, closed_id);
    let reopened = state_of(&repo, reopened_id);
    assert!(!reopened.closed, "{reopened:?}");
    assert_eq!(reopened.target_object_id, closed.target_object_id);
    assert_eq!(reopened.update_seq, closed.update_seq + 1);
    assert_eq!(reopened.previous_ref_state_id, Some(closed_id));
    assert_eq!(verify_exit(&repo), Some(0));
    let list = prikk(&repo).args(["branch", "list"]).output().unwrap();
    assert!(String::from_utf8_lossy(&list.stdout).contains("heads/x"));
    let _ = std::fs::remove_dir_all(&repo);
}

/// Rule 2: a missing branch, an open one and anything outside `heads/` each refuse in their own sentence, and write nothing.
#[test]
fn reopen_refuses_a_missing_an_open_and_a_foreign_ref_each_in_its_own_sentence() {
    let repo = seeded("reopen-refusals");
    let main_before = pointer(&repo, "heads/main");

    let missing = one(&repo, &["branch", "reopen", "heads/nope"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(
        stderr(&missing).contains("ref heads/nope does not exist in this repository"),
        "{}",
        stderr(&missing)
    );

    let open = one(&repo, &["branch", "reopen", "heads/main"]);
    assert_eq!(open.status.code(), Some(1));
    assert!(
        stderr(&open).contains("branch heads/main is already open; there is nothing to reopen"),
        "{}",
        stderr(&open)
    );

    let tag = one(&repo, &["branch", "reopen", "tags/v1"]);
    assert_eq!(tag.status.code(), Some(1));
    assert!(stderr(&tag).contains("reserved"), "{}", stderr(&tag));
    let bare = one(&repo, &["branch", "reopen", "main"]);
    assert_eq!(bare.status.code(), Some(1));
    assert!(
        stderr(&bare).contains("expected heads/<name>"),
        "{}",
        stderr(&bare)
    );

    let none = one(&repo, &["branch", "reopen"]);
    assert_eq!(none.status.code(), Some(2));
    let two = one(&repo, &["branch", "reopen", "heads/a", "heads/b"]);
    assert_eq!(two.status.code(), Some(2));

    assert_eq!(pointer(&repo, "heads/main"), main_before);
    let _ = std::fs::remove_dir_all(&repo);
}

/// Rule 1: close's gate, before any write. A key that was never adopted reopens nothing, and the branch stays exactly as it was.
#[test]
fn reopen_by_a_key_that_is_not_adopted_refuses_and_writes_nothing() {
    let repo = seeded("reopen-gate");
    closed_x(&repo);
    let closed_id = pointer(&repo, "heads/x");
    let out = as_maintainer(
        &repo,
        "key-stranger",
        SEED_STRANGER,
        &["branch", "reopen", "heads/x"],
    );
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert_eq!(pointer(&repo, "heads/x"), closed_id);
    assert!(state_of(&repo, pointer(&repo, "heads/x")).closed);
    assert_eq!(verify_exit(&repo), Some(0));
    let _ = std::fs::remove_dir_all(&repo);
}

/// A second adopted key seals a middle block of `heads/main`; key one seals the tip. `heads/x` is made from that tip and closed.
fn middle_signed_by_key_two(tag: &str) -> PathBuf {
    let repo = seeded(tag);
    adopt(&repo, "key-two", SEED_TWO);
    commit_on_main(&repo, "two\n");
    seal_main(&repo, "key-two", SEED_TWO);
    commit_on_main(&repo, "three\n");
    seal_main(&repo, "key-one", SEED_ONE);
    closed_x(&repo);
    repo
}

/// Rule 3, column 4: a middle block's removed signer refuses, naming the finding and the ways out, and writes nothing; `verify` agrees it is untrusted.
#[test]
fn reopen_refuses_where_a_middle_blocks_signer_was_removed() {
    let repo = middle_signed_by_key_two("reopen-middle-removed");
    ok(
        &one(
            &repo,
            &["trust", "maintainer", "remove", "--key-id", "key-two"],
        ),
        "trust maintainer remove",
    );
    assert_eq!(
        verify_exit(&repo),
        Some(1),
        "the fixture must be untrusted to `verify`"
    );
    let closed_id = pointer(&repo, "heads/x");

    let out = one(&repo, &["branch", "reopen", "heads/x"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    let said = stderr(&out);
    assert!(said.contains("cannot reopen heads/x"), "{said}");
    assert!(said.contains("PRIKK-TRUST-PUBLICATION-UNTRUSTED"), "{said}");
    assert!(
        said.contains("has no trusted MAINTAINER signature"),
        "{said}"
    );
    // F3: the two cases apart. A key removed by mistake, or whose holder left, is added back and retired; a compromised key is never added back, and the
    // refusal names the block to start from (the block before the removed key's, here the root).
    assert!(
        said.contains("if the key was removed by mistake, or its holder simply left, add it back (`prikk trust maintainer add --key-id <id> --public-key <hex>`; a public key is adopted under one key id only, so a key already adopted under another id signs as that id, and a retired key is not adopted again (`prikk trust maintainer list` shows both)) and `prikk trust maintainer retire` it"),
        "{said}"
    );
    assert!(
        said.contains("which keeps what it signed and refuses what it signs next, then run `prikk branch reopen heads/x` again"),
        "{said}"
    );
    let root = oldest_block_of(&repo, "heads/main");
    assert!(
        said.contains(&format!(
            "if the key was compromised, leave heads/x closed and start a new branch from {root}, the newest block of heads/x whose whole history this repository trusts: `prikk branch create heads/<new> --from {root}`"
        )),
        "{said}"
    );
    assert!(
        !said.contains("instead of removing it") && !said.contains("log --ref"),
        "the old single way out and the log pointer are gone: {said}"
    );
    assert_eq!(
        pointer(&repo, "heads/x"),
        closed_id,
        "a refusal writes nothing"
    );
    assert!(state_of(&repo, closed_id).closed);
    let _ = std::fs::remove_dir_all(&repo);
}

/// The block a refusal names: the id after `start a new branch from `.
fn printed_block(said: &str) -> Option<String> {
    let rest = said.split("start a new branch from ").nth(1)?;
    Some(rest.split(',').next()?.to_string())
}

/// The oldest block of `reference`'s own RefState chain (`log` lists newest first): for `heads/main` in these fixtures, its root.
fn oldest_block_of(repo: &Path, reference: &str) -> String {
    let log = one(repo, &["log", "--ref", reference]);
    ok(&log, "log");
    let text = String::from_utf8_lossy(&log.stdout).to_string();
    text.lines()
        .filter_map(|line| line.strip_prefix("block "))
        .next_back()
        .unwrap()
        .to_string()
}

pub(super) fn commit_on(repo: &Path, reference: &str, file: &str, content: &str) {
    std::fs::write(repo.join(file), content).unwrap();
    let out = prikk(repo)
        .env("PRIKK_AUTHOR_KEY_ID", "e2e-author")
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file("00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff"),
        )
        .args(["commit", "--ref", reference, "-m", content])
        .output()
        .unwrap();
    ok(&out, "commit");
}

/// F3: the compromised-key route, walked to the end **with the block the refusal prints**. The refusal names the block before the removed key's; the branch is
/// made from it, switched to, committed and sealed on, and the closed branch is untouched.
#[test]
fn the_compromise_route_the_refusal_names_works_to_the_end() {
    let repo = middle_signed_by_key_two("reopen-compromise-route");
    ok(
        &one(
            &repo,
            &["trust", "maintainer", "remove", "--key-id", "key-two"],
        ),
        "trust maintainer remove",
    );
    let refused = one(&repo, &["branch", "reopen", "heads/x"]);
    assert_eq!(refused.status.code(), Some(1), "{}", stderr(&refused));
    let closed_id = pointer(&repo, "heads/x");
    let printed = printed_block(&stderr(&refused)).expect("the refusal names a block");
    assert_eq!(printed, oldest_block_of(&repo, "heads/main"));

    ok(
        &one(
            &repo,
            &["branch", "create", "heads/new", "--from", &printed],
        ),
        "branch create heads/new --from <the printed block>",
    );
    ok(
        &one(&repo, &["branch", "switch", "heads/new"]),
        "branch switch heads/new",
    );
    std::fs::write(repo.join("s.txt"), "again\n").unwrap();
    let commit = prikk(&repo)
        .env("PRIKK_AUTHOR_KEY_ID", "e2e-author")
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file("00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff"),
        )
        .args(["commit", "-m", "again"])
        .output()
        .unwrap();
    ok(&commit, "commit on heads/new");
    ok(
        &one(&repo, &["seal", "--allow-no-audit"]),
        "seal on heads/new",
    );

    assert_eq!(
        pointer(&repo, "heads/x"),
        closed_id,
        "the closed branch is untouched"
    );
    assert!(state_of(&repo, closed_id).closed);
    let _ = std::fs::remove_dir_all(&repo);
}

/// F3: the untrusted block is on a **merged side branch**: the printed block is the mainline block before the merge (the merge block's own history holds the
/// side branch's block, so it is not free of that work).
#[test]
fn the_printed_block_skips_a_merge_whose_side_branch_holds_the_untrusted_block() {
    let repo = seeded("reopen-merge-side");
    adopt(&repo, "key-two", SEED_TWO);
    let base = pointer(&repo, "heads/main");
    let base_block = state_of(&repo, base).target_object_id;
    ok(
        &one(
            &repo,
            &["branch", "create", "heads/side", "--from", "heads/main"],
        ),
        "branch create heads/side",
    );
    ok(
        &one(&repo, &["branch", "switch", "heads/side"]),
        "branch switch heads/side",
    );
    commit_on(&repo, "heads/side", "side.txt", "side\n");
    ok(
        &as_maintainer(
            &repo,
            "key-two",
            SEED_TWO,
            &["seal", "--allow-no-audit", "--ref", "heads/side"],
        ),
        "seal heads/side by key two",
    );
    ok(
        &one(&repo, &["branch", "switch", "heads/main"]),
        "branch switch heads/main",
    );
    commit_on(&repo, "heads/main", "main.txt", "main\n");
    seal_main(&repo, "key-one", SEED_ONE);
    let mainline_before_merge = state_of(&repo, pointer(&repo, "heads/main")).target_object_id;
    ok(
        &one(
            &repo,
            &[
                "merge",
                "--allow-no-audit",
                "--baseline-block",
                &base_block.to_string(),
                "--into",
                "heads/main",
                "--from",
                "heads/side",
            ],
        ),
        "merge heads/side into heads/main",
    );
    let merged = state_of(&repo, pointer(&repo, "heads/main")).target_object_id;
    assert_ne!(merged, mainline_before_merge, "the merge sealed a block");
    ok(
        &one(
            &repo,
            &["branch", "create", "heads/x", "--from", "heads/main"],
        ),
        "branch create heads/x",
    );
    ok(
        &one(&repo, &["branch", "close", "heads/x"]),
        "branch close heads/x",
    );
    ok(
        &one(
            &repo,
            &["trust", "maintainer", "remove", "--key-id", "key-two"],
        ),
        "trust maintainer remove",
    );
    let out = one(&repo, &["branch", "reopen", "heads/x"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    let said = stderr(&out);
    assert_eq!(
        printed_block(&said).as_deref(),
        Some(mainline_before_merge.to_string().as_str()),
        "the mainline block before the merge: {said}"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// F3: the **root** is the untrusted block: no block is free of that work, so the refusal says so and names no command for the compromise case.
#[test]
fn a_root_signed_by_the_removed_key_leaves_no_block_to_name() {
    let repo = unique_repo("reopen-root-untrusted");
    ok(&prikk(&repo).arg("init").output().unwrap(), "init");
    adopt(&repo, "key-one", SEED_ONE);
    adopt(&repo, "key-two", SEED_TWO);
    commit_on_main(&repo, "one\n");
    seal_main(&repo, "key-two", SEED_TWO);
    commit_on_main(&repo, "two\n");
    seal_main(&repo, "key-one", SEED_ONE);
    closed_x(&repo);
    ok(
        &one(
            &repo,
            &["trust", "maintainer", "remove", "--key-id", "key-two"],
        ),
        "trust maintainer remove",
    );
    let closed_id = pointer(&repo, "heads/x");
    let out = one(&repo, &["branch", "reopen", "heads/x"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    let said = stderr(&out);
    assert!(
        said.contains(
            "if the key was compromised, leave heads/x closed: no block of heads/x is free of that work"
        ),
        "{said}"
    );
    assert!(
        !said.contains("branch create") && !said.contains("--from"),
        "no command is named where there is no block: {said}"
    );
    assert_eq!(pointer(&repo, "heads/x"), closed_id);
    let _ = std::fs::remove_dir_all(&repo);
}

/// Rule 3, column 3 (the control): a **retired** signer's work stays accepted, as `verify` accepts it, so the reopen goes through.
#[test]
fn reopen_passes_where_a_middle_blocks_signer_was_retired() {
    let repo = middle_signed_by_key_two("reopen-middle-retired");
    ok(
        &one(
            &repo,
            &["trust", "maintainer", "retire", "--key-id", "key-two"],
        ),
        "trust maintainer retire",
    );
    assert_eq!(
        verify_exit(&repo),
        Some(0),
        "a retired signer's work verifies"
    );
    let out = one(&repo, &["branch", "reopen", "heads/x"]);
    ok(&out, "branch reopen heads/x after a retire");
    assert!(!state_of(&repo, pointer(&repo, "heads/x")).closed);
    assert_eq!(verify_exit(&repo), Some(0));
    let _ = std::fs::remove_dir_all(&repo);
}

/// `branch close` now says how the branch opens again, where it said it was *recoverable*.
#[test]
fn close_names_reopen() {
    let repo = seeded("close-names-reopen");
    ok(
        &one(
            &repo,
            &["branch", "create", "heads/x", "--from", "heads/main"],
        ),
        "branch create",
    );
    let out = one(&repo, &["branch", "close", "heads/x"]);
    ok(&out, "branch close");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("`prikk branch reopen heads/x` opens it again"),
        "{stdout}"
    );
    assert!(!stdout.contains("recoverable"), "{stdout}");
    let _ = std::fs::remove_dir_all(&repo);
}

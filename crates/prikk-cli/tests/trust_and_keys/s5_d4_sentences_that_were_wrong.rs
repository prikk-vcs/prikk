//! 0.69.0 Series 5, D4: **sentences of the binary that were wrong or confusing**, each held as the review of Series 4 listed it (the others are pinned where they were: the key-id refusal in
//! `distinct_default_key_ids`, `init` over format 11 in `v062s1p1_init_at_a_format`, the uncommit sentence in the store's `uncommit` tests).
//!
//! * `bundle import --adopt` with a maintainer key id that is not adopted said *precondition not met:* twice;
//! * `tag create --target` and `branch create --from` of a patch id say what they take;
//! * `format upgrade --to 11`'s note prints no markup;
//! * `extract`'s help shows `--ref` and `--claim` as optional.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// A command run with the test maintainer and author seeds, the maintainer's key id as given.
fn signed(repo: &Path, maintainer_key_id: &str) -> std::process::Command {
    let mut command = support::prikk(repo);
    command
        .env("PRIKK_MAINTAINER_KEY_ID", maintainer_key_id)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        );
    command
}

fn run(repo: &Path, args: &[&str]) -> Output {
    signed(repo, support::MAINTAINER_KEY_ID)
        .args(args)
        .output()
        .unwrap()
}

fn bundle_of(sender: &Path, tag: &str) -> PathBuf {
    let bundle =
        std::env::temp_dir().join(format!("s5d4-{tag}-{}.pbndl", support::unique_suffix()));
    support::ok(
        &signed(sender, support::MAINTAINER_KEY_ID)
            .args(["bundle", "export", "--ref", "heads/main", "--output"])
            .arg(&bundle)
            .output()
            .unwrap(),
        "bundle export",
    );
    bundle
}

#[test]
fn a_maintainer_key_that_is_not_adopted_is_refused_with_one_prefix() {
    let sender = support::unique_repo("s5d4-sender");
    support::init(&sender);
    support::generation(&sender, "heads/main", "a.txt", b"one\n", "one");
    let bundle = bundle_of(&sender, "prefix");
    let receiver = support::unique_repo("s5d4-receiver");
    support::init(&receiver);
    support::trust_maintainer(&receiver);
    let refused = signed(&receiver, "stranger")
        .args(["bundle", "import", "--input"])
        .arg(&bundle)
        .arg("--adopt")
        .output()
        .unwrap();
    let said = text(&refused);
    assert_eq!(refused.status.code(), Some(1), "{said}");
    assert!(
        said.contains(
            "error: precondition not met: maintainer signer key id stranger is not trusted"
        ),
        "{said}"
    );
    assert!(
        !said.contains("precondition not met: precondition not met"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&sender);
    let _ = std::fs::remove_dir_all(&receiver);
}

#[test]
fn a_patch_id_given_for_a_block_is_told_what_the_command_takes() {
    let repo = support::unique_repo("s5d4-patch-id");
    support::init(&repo);
    support::trust_maintainer(&repo);
    std::fs::write(repo.join("a.txt"), b"one\n").unwrap();
    support::ok(
        &run(&repo, &["commit", "--from-worktree", "-m", "one"]),
        "commit",
    );
    let status = run(&repo, &["status", "--format", "json"]);
    let doc = support::json::parse(&String::from_utf8_lossy(&status.stdout));
    let patch = doc
        .get("queue")
        .get("patches")
        .as_array()
        .first()
        .expect("one queued patch")
        .get("patch_id")
        .as_str()
        .to_string();
    support::ok(&run(&repo, &["seal", "--allow-no-audit"]), "seal");
    let before = support::store_bytes(&repo);

    let tag = run(&repo, &["tag", "create", "t1", "--target", &patch]);
    assert_eq!(tag.status.code(), Some(1), "{}", text(&tag));
    let said = text(&tag);
    assert!(
        said.contains(&format!(
            "--target {patch} names an object of type patch, not a block"
        )) && said
            .contains("takes a block id, or a ref name; `prikk log` lists the blocks of a ref"),
        "{said}"
    );
    assert!(!said.contains("object type mismatch"), "{said}");

    let branch = support::branch_create(&repo, "heads/x", &patch);
    assert_eq!(branch.status.code(), Some(1), "{}", text(&branch));
    let said = text(&branch);
    assert!(
        said.contains(&format!("object {patch} is a patch, not a block"))
            && said.contains(
                "`branch create --from` takes a block id, or a ref name; `prikk log` lists the blocks of a ref"
            ),
        "{said}"
    );
    assert!(
        support::store_bytes(&repo) == before,
        "a refusal writes nothing"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn the_note_of_the_upgrade_to_11_prints_no_markup() {
    let repo = support::unique_repo("s5d4-note");
    support::init(&repo);
    let upgraded = run(&repo, &["format", "upgrade", "--to", "11"]);
    support::ok(&upgraded, "upgrade to 11");
    let said = text(&upgraded);
    assert!(
        said.contains("prikk older than 0.69.0 cannot open this repository any more"),
        "{said}"
    );
    assert!(!said.contains("**"), "{said}");
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn extract_help_shows_ref_and_claim_as_optional() {
    let repo = support::unique_repo("s5d4-help");
    support::init(&repo);
    let help = run(&repo, &["help", "extract"]);
    let said = text(&help);
    assert!(
        said.contains("prikk extract [--ref <ref|block-id>|--claim <claim-id>] <dir>"),
        "{said}"
    );
    assert!(
        said.contains("with neither --ref nor --claim it extracts the current branch's tip"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn the_trust_list_help_says_format_9_or_later() {
    let repo = support::unique_repo("s5d4-trust-help");
    support::init(&repo);
    let help = run(&repo, &["help", "trust"]);
    let said = text(&help);
    assert!(
        said.contains("in a repository of format 9 or later also the trust chain"),
        "{said}"
    );
    assert!(!said.contains("format-9 or format-10"), "{said}");
    let _ = std::fs::remove_dir_all(&repo);
}

/// 0.69.0 preparation, P1: `retire --at` of a key that is already retired moves its point earlier (format 11), and the help said nothing of it.
#[test]
fn the_retire_help_says_at_moves_a_retired_keys_point_earlier() {
    let repo = support::unique_repo("s5d4-retire-help");
    support::init(&repo);
    let help = run(&repo, &["help", "trust"]);
    let said = text(&help);
    assert!(
        said.contains(
            "of a key that is already retired, --at moves its point earlier, never later, in a format-11 repository (`prikk format upgrade --to 11`)"
        ),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

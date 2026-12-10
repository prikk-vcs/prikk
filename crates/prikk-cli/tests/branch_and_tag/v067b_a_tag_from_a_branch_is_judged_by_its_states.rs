//! 0.67.0 Series 1 T1 (the external architect's reply 082 §9.3): **`tag create --target heads/<name>` judges what `branch create --from
//! heads/<name>` judges.** A name is judged by the states that put it there; a block id by the block.
//!
//! Key two moves `heads/x` (a state key two signed, over key one's block), then key two is removed. Before T1, `tag create --target heads/x`
//! judged only the block, which key one signed, and passed where `branch create --from heads/x` refused. Now both refuse; `--target <the block
//! id>` passes, as `branch create --from <the block id>` does.
//!
//! **Red control** (the report): `tag create` judging the block for a branch name again: the first assertion goes red.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use super::v065s3_branch_reopen::{
    adopt, as_maintainer, ok, one, pointer, seeded, state_of, stderr,
};

const SEED_TWO: &str = "2222222222222222222222222222222222222222222222222222222222222222";

fn tip(repo: &Path, name: &str) -> String {
    state_of(repo, pointer(repo, name))
        .target_object_id
        .to_string()
}

fn refs(repo: &Path) -> String {
    let mut out = one(repo, &["branch", "list", "--all"]).stdout;
    out.extend(one(repo, &["tag", "list"]).stdout);
    String::from_utf8_lossy(&out).to_string()
}

/// `heads/main` sealed by key one; `heads/x` made from it by key two (a state key two signed over key one's block); key two removed.
fn moved_by_a_removed_key(tag: &str) -> (PathBuf, String) {
    let repo = seeded(tag);
    adopt(&repo, "key-two", SEED_TWO);
    ok(
        &as_maintainer(
            &repo,
            "key-two",
            SEED_TWO,
            &["branch", "create", "heads/x", "--from", "heads/main"],
        ),
        "key two makes heads/x",
    );
    ok(
        &one(
            &repo,
            &["trust", "maintainer", "remove", "--key-id", "key-two"],
        ),
        "remove key two",
    );
    let block = tip(&repo, "heads/x");
    assert_eq!(
        block,
        tip(&repo, "heads/main"),
        "heads/x is at key one's block"
    );
    (repo, block)
}

fn refused_over_heads_x(out: &Output, action: &str) {
    let said = stderr(out);
    assert_eq!(out.status.code(), Some(1), "{action}: {said}");
    assert!(
        said.contains(&format!(
            "precondition not met: cannot {action}: the history of heads/x holds records this repository does not trust ("
        )) && said.contains("PRIKK-TRUST-PUBLICATION-UNTRUSTED"),
        "{action}: {said}"
    );
}

#[test]
fn a_tag_from_a_branch_name_is_judged_by_its_states_and_from_a_block_id_by_the_block() {
    let (repo, block) = moved_by_a_removed_key("v067b-t1");
    let before = refs(&repo);
    refused_over_heads_x(
        &one(&repo, &["tag", "create", "tags/a", "--target", "heads/x"]),
        "create tags/a",
    );
    assert_eq!(refs(&repo), before, "nothing was written");
    refused_over_heads_x(
        &one(&repo, &["branch", "create", "heads/y", "--from", "heads/x"]),
        "create heads/y",
    );
    // The block is key one's: named by its id, it is judged by itself, by both writers.
    ok(
        &one(&repo, &["tag", "create", "tags/b", "--target", &block]),
        "tag create --target <block id>",
    );
    ok(
        &one(&repo, &["branch", "create", "heads/z", "--from", &block]),
        "branch create --from <block id>",
    );
    let _ = std::fs::remove_dir_all(&repo);
}

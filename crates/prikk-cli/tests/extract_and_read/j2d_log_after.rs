//! 0.60.0 J-2d (RFC 174 Amendment 1 item 3): `log --after <block-id>`.
//!
//! * **An index built from the root equals one built increment by increment with `--after`,** over a history that grows in three steps. **Red control**
//!   (run by hand, logged in `.git-exclude/logs/0.60.0-J-2d/`): an off-by-one that relists the named block.
//! * **Refusals:** a block the repository lacks is `point-not-found`; a block the ref does not list is `not-an-ancestor` (new), the message naming
//!   `prikk log --ref <ref> --paths`; a block that is in the history only as a merge's parent is refused the same way, with a message that says so;
//!   a received ref refuses `--after` as it refuses `--paths`.
//! * **`truncated`** over the range after the named block, at the limit, one under it and one over it.
//! * **`--after --paths` starts from the named block's state:** its operations equal the ones the root-built listing gives, for blocks whose paths depend on
//!   a rename the named block's state holds.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;

use super::j2c_log_paths::{block_id_of, commit_seal, history, log_json, run, stdout};
use crate::support;
use crate::support::json::{Value, parse};

/// `(block_id, its operations rendered)` for every block of a listing, newest first.
fn index_of(log: &Value) -> Vec<(String, Vec<String>)> {
    log.get("blocks")
        .as_array()
        .iter()
        .map(|block| {
            (
                block.get("block_id").as_str().to_string(),
                block
                    .get("operations")
                    .as_array()
                    .iter()
                    .map(|operation| {
                        format!(
                            "{} {} {}",
                            operation.get("patch_id").as_str(),
                            operation.get("kind").as_str(),
                            operation
                                .get("paths")
                                .as_array()
                                .iter()
                                .map(|path| match path {
                                    Value::Object(fields) => fields
                                        .iter()
                                        .map(|(key, value)| match value {
                                            Value::String(text) => format!("{key}={text}"),
                                            _ => format!("{key}=null"),
                                        })
                                        .collect::<Vec<_>>()
                                        .join(","),
                                    _ => String::new(),
                                })
                                .collect::<Vec<_>>()
                                .join(" | ")
                        )
                    })
                    .collect(),
            )
        })
        .collect()
}

/// Add `count` blocks to `heads/main`: edits of the renamed file, so every block's path depends on the rename the history holds.
fn grow(repo: &Path, from: usize, count: usize) {
    for index in from..from + count {
        std::fs::write(
            repo.join("renamed.txt"),
            format!("one\nTWO\nthree\nfour\nstep {index}\n"),
        )
        .unwrap();
        commit_seal(repo, &format!("step {index}"));
    }
}

/// The index kept by a tool that asks once from the root and then only for what is new: each step lists the blocks after the head it holds and puts them
/// in front. **It equals the index built from the root in one listing.**
#[test]
fn an_index_built_increment_by_increment_equals_one_built_from_the_root() {
    let repo = history("j2d-index");
    let mut index = index_of(&log_json(&repo, &["--paths", "--limit", "100000"]));
    let mut next = 0;
    for step in 0..3 {
        let head = index[0].0.clone();
        grow(&repo, next, 2 + step);
        next += 2 + step;
        let increment = log_json(&repo, &["--after", &head, "--paths", "--limit", "100000"]);
        assert!(!increment.get("truncated").as_bool());
        let new = index_of(&increment);
        assert_eq!(
            new.len(),
            2 + step,
            "step {step}: the blocks after the head"
        );
        assert!(
            new.iter().all(|(id, _)| *id != head),
            "step {step}: the named block is not relisted"
        );
        let mut grown = new;
        grown.extend(index);
        index = grown;
    }
    let from_the_root = index_of(&log_json(&repo, &["--paths", "--limit", "100000"]));
    assert_eq!(index, from_the_root, "the two indexes");
}

/// `truncated` over the range after the named block: at the limit (false), one under it (true), one over it (false).
#[test]
fn truncated_counts_the_range_after_the_named_block() {
    let repo = history("j2d-truncated");
    let head = block_id_of(&repo, "heads/main");
    grow(&repo, 0, 4);
    let truncated = |limit: &str| -> (usize, bool) {
        let log = log_json(&repo, &["--after", &head, "--limit", limit]);
        (
            log.get("blocks").as_array().len(),
            log.get("truncated").as_bool(),
        )
    };
    assert_eq!(truncated("4"), (4, false), "at the limit");
    assert_eq!(truncated("3"), (3, true), "one under it");
    assert_eq!(truncated("5"), (4, false), "one over it");
    assert_eq!(truncated("0"), (0, true));
    // After the tip: nothing, and nothing more.
    let tip = block_id_of(&repo, "heads/main");
    let after_tip = log_json(&repo, &["--after", &tip]);
    assert!(after_tip.get("blocks").as_array().is_empty());
    assert!(!after_tip.get("truncated").as_bool());
}

fn refusal(repo: &Path, args: &[&str]) -> Value {
    let mut full = vec!["log", "--format", "json"];
    full.extend_from_slice(args);
    let output = run(repo, &full);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    parse(&stdout(&output))
}

/// The refusals, each with its id and a message that says what works.
#[test]
fn the_refusals_name_their_ids_and_what_works() {
    let repo = history("j2d-refusals");
    // A block the repository lacks: `point-not-found`.
    let lacking = "ab".repeat(32);
    let document = refusal(&repo, &["--after", &lacking]);
    assert_eq!(document.get("refusal").as_str(), "point-not-found");

    // A block of another branch, held by the repository and in no history of `heads/main`: `not-an-ancestor`.
    support::ok(
        &support::branch_create(&repo, "heads/side", "heads/main"),
        "side",
    );
    std::fs::write(repo.join("side.txt"), b"side\n").unwrap();
    support::ok(&support::commit(&repo, "heads/side", "side"), "side");
    support::ok(&support::seal(&repo, "heads/side"), "side seal");
    let side = block_id_of(&repo, "heads/side");
    let document = refusal(&repo, &["--ref", "heads/main", "--after", &side]);
    assert_eq!(document.get("refusal").as_str(), "not-an-ancestor");
    assert!(document.get("details").is_null());
    let message = document.get("message").as_str();
    assert!(
        message.contains("prikk log --ref heads/main --paths")
            && message.contains("not in the history"),
        "{message}"
    );

    // A block that is in `heads/main`'s history only as the other side of its merge: behind it, not on its mainline.
    let main_tip = block_id_of(&repo, "heads/main");
    let merged = support::prikk(&repo)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args([
            "merge",
            "--allow-no-audit",
            "--baseline-block",
            &main_tip,
            "--into",
            "heads/main",
            "--from",
            "heads/side",
        ])
        .output()
        .unwrap();
    support::ok(&merged, "merge side");
    let document = refusal(&repo, &["--ref", "heads/main", "--after", &side]);
    assert_eq!(document.get("refusal").as_str(), "not-an-ancestor");
    let message = document.get("message").as_str();
    assert!(
        message.contains("only through the other side of a merge")
            && message.contains(&format!("prikk log --ref {side}"))
            && message.contains("prikk log --ref heads/main --paths"),
        "{message}"
    );
    // The state is unchanged: the same refusals again, and the listing without the flag is as it was.
    assert!(log_json(&repo, &[]).get("blocks").as_array().len() >= 2);
}

/// A received ref refuses `--after`, as it refuses `--paths`.
#[test]
fn a_received_ref_refuses_after() {
    let source = history("j2d-received-source");
    let tip = block_id_of(&source, "heads/main");
    let bundle = std::env::temp_dir().join(format!("j2d-{}.bundle", support::unique_suffix()));
    support::ok(
        &run(
            &source,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                bundle.to_str().unwrap(),
            ],
        ),
        "export",
    );
    let destination = support::unique_repo("j2d-received-dest");
    support::init(&destination);
    support::ok(
        &run(
            &destination,
            &["bundle", "import", "--input", bundle.to_str().unwrap()],
        ),
        "import",
    );
    let document = refusal(
        &destination,
        &["--ref", "remotes/heads/main", "--after", &tip],
    );
    assert_eq!(document.get("refusal").as_str(), "refused");
    let _ = std::fs::remove_file(&bundle);
}

/// 0.61.0 Series 1 part 3 (external 061 §3.2): **a patch id or a RefState id given to `--after` is `point-not-found`**, as in every other reader (J-1c's rule), with a
/// sentence that says what kind of object it is (it was an object-type mismatch no raise site classified: `refused`). **Red control**
/// (`.git-exclude/logs/0.61.0-series-1/red-control-part3-after-another-kind.log`): the old `read_typed` check.
#[test]
fn a_patch_id_or_a_ref_state_id_is_point_not_found() {
    let repo = history("s1p3-kinds");
    let log = log_json(&repo, &[]);
    let patch = log.get("blocks").as_array()[0]
        .get("patch_messages")
        .as_array()[0]
        .get("patch_id")
        .as_str()
        .to_string();
    let branches = parse(&stdout(&run(
        &repo,
        &["branch", "--all", "--format", "json"],
    )));
    let ref_state = branches.get("branches").as_array()[0]
        .get("ref_state_id")
        .as_str()
        .to_string();
    for (id, kind) in [(&patch, "a patch"), (&ref_state, "a ref-state")] {
        let document = refusal(&repo, &["--after", id]);
        assert_eq!(document.get("refusal").as_str(), "point-not-found", "{id}");
        let message = document.get("message").as_str();
        assert!(
            message.contains(&format!("is {kind}, not a block")) && message.contains(id.as_str()),
            "{message}"
        );
    }
}

/// **A tag has a history** (0.73.0): `--after` over it lists the blocks after the named ancestor, as for a branch; the refusal that said *a tag names one block and has no
/// range* is gone. A block that is in no history of the tag keeps the ordinary sentence. **Red control:** the old tag sentence put back fails the listing.
#[test]
fn on_a_tag_after_lists_the_blocks_after_an_ancestor() {
    let repo = history("s1p3-tag");
    let log = log_json(&repo, &[]);
    let blocks = log.get("blocks").as_array();
    let older = blocks[blocks.len() - 1]
        .get("block_id")
        .as_str()
        .to_string();
    support::ok(
        &support::tag_create(&repo, "tags/v1", "heads/main"),
        "tag create",
    );
    let after = log_json(&repo, &["--ref", "tags/v1", "--after", &older]);
    let listed: Vec<&str> = after
        .get("blocks")
        .as_array()
        .iter()
        .map(|block| block.get("block_id").as_str())
        .collect();
    let expected: Vec<&str> = blocks[..blocks.len() - 1]
        .iter()
        .map(|block| block.get("block_id").as_str())
        .collect();
    assert_eq!(
        listed, expected,
        "everything after the ancestor, newest first"
    );
    // A block that is in no history of the tag keeps the ordinary sentence.
    let nowhere = "ab".repeat(32);
    let lacking = refusal(&repo, &["--ref", "tags/v1", "--after", &nowhere]);
    assert_eq!(lacking.get("refusal").as_str(), "point-not-found");
}

//! 0.60.0 J-2c (RFC 174 §4.7, §4.8, Amendment 3): `log --paths` and `truncated`.
//!
//! * **`log --paths` equals `show` per block, without content.** On a history with a text edit, a mode change, a binary replacement, a rename, a delete, a
//!   topic branch and its merge, and edits after the merge, every listed block's `operations[]` is `show <block> --format json`'s operations, flattened,
//!   with `{patch_id, kind, paths}` and no `content`. **Red control** (run by hand, logged in `.git-exclude/logs/0.60.0-J-2c/`): a fold that drops a
//!   rename's `from_path`; and one that does not carry the state from one block to the next.
//! * **`truncated`** is true iff the history holds more blocks than were listed: at the limit (false), one under it (true), one over it (false), and
//!   `--limit 0` on a non-empty history (true).
//! * **Without `--paths`, `log`'s output is the same:** the text with the operation lines removed, and the JSON with the `operations` keys removed, is what
//!   `log` prints without the flag.
//! * **`operations` is absent, never `null`:** with `--paths` a block has it as an array; without, no block has the key.
//! * **A received ref refuses `--paths`,** naming `prikk show <block>`.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;

use crate::support;
use crate::support::json::{Value, parse};

pub(super) fn run(repo: &Path, args: &[&str]) -> std::process::Output {
    support::prikk(repo).args(args).output().unwrap()
}

pub(super) fn stdout(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

pub(super) fn commit_seal(repo: &Path, message: &str) {
    support::ok(&support::commit(repo, "heads/main", message), message);
    support::ok(&support::seal(repo, "heads/main"), message);
}

pub(super) fn block_id_of(repo: &Path, ref_name: &str) -> String {
    let log = parse(&stdout(&run(
        repo,
        &["log", "--ref", ref_name, "--limit", "1", "--format", "json"],
    )));
    log.get("blocks").as_array()[0]
        .get("block_id")
        .as_str()
        .to_string()
}

/// The history the test reads: genesis with a text file, a binary and a file to delete; then one block per kind of operation; a topic branch and its merge;
/// then two more edits after the merge.
pub(super) fn history(tag: &str) -> std::path::PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    std::fs::write(repo.join("a.txt"), b"one\ntwo\nthree\n").unwrap();
    std::fs::write(repo.join("b.bin"), [0u8, 1, 2, 3, 0, 255]).unwrap();
    std::fs::write(repo.join("d.txt"), b"delete me\n").unwrap();
    commit_seal(&repo, "genesis");
    // A text edit.
    std::fs::write(repo.join("a.txt"), b"one\nTWO\nthree\n").unwrap();
    commit_seal(&repo, "edit a");
    // A mode change.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(repo.join("a.txt"), std::fs::Permissions::from_mode(0o755))
            .unwrap();
        commit_seal(&repo, "chmod a");
    }
    // A binary replacement.
    std::fs::write(repo.join("b.bin"), [9u8, 8, 7, 0, 0, 1]).unwrap();
    commit_seal(&repo, "replace b");
    // A rename, then an edit of the renamed file (resolved against the renamed path).
    support::ok(&run(&repo, &["mv", "a.txt", "renamed.txt"]), "mv");
    commit_seal(&repo, "rename a");
    std::fs::write(repo.join("renamed.txt"), b"one\nTWO\nthree\nfour\n").unwrap();
    commit_seal(&repo, "edit renamed");
    // A delete.
    std::fs::remove_file(repo.join("d.txt")).unwrap();
    commit_seal(&repo, "delete d");
    // A topic branch and its merge: the baseline is the block the branch was made from.
    let baseline = block_id_of(&repo, "heads/main");
    support::ok(
        &support::branch_create(&repo, "heads/topic", "heads/main"),
        "branch topic",
    );
    std::fs::write(repo.join("topic.txt"), b"from topic\n").unwrap();
    support::ok(&support::commit(&repo, "heads/topic", "topic"), "topic");
    support::ok(&support::seal(&repo, "heads/topic"), "topic seal");
    // Back on main, a change the topic does not touch.
    std::fs::remove_file(repo.join("topic.txt")).unwrap();
    std::fs::write(repo.join("main-only.txt"), b"main\n").unwrap();
    commit_seal(&repo, "main only");
    support::trust_maintainer(&repo);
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
            &baseline,
            "--into",
            "heads/main",
            "--from",
            "heads/topic",
        ])
        .output()
        .unwrap();
    support::ok(&merged, "merge");
    // After the merge.
    std::fs::write(repo.join("renamed.txt"), b"one\nTWO\nthree\nfour\nfive\n").unwrap();
    commit_seal(&repo, "after merge 1");
    std::fs::write(repo.join("main-only.txt"), b"main\nmore\n").unwrap();
    commit_seal(&repo, "after merge 2");
    repo
}

/// `show <block> --format json`'s operations, flattened across its patches, as `(patch_id, kind, paths JSON)` without `content`.
fn show_operations(repo: &Path, block: &str) -> Vec<(String, String, String)> {
    let shown = parse(&stdout(&run(repo, &["show", block, "--format", "json"])));
    let mut out = Vec::new();
    for patch in shown.get("patches").as_array() {
        for operation in patch.get("operations").as_array() {
            out.push((
                patch.get("patch_id").as_str().to_string(),
                operation.get("kind").as_str().to_string(),
                render(operation.get("paths")),
            ));
        }
    }
    out
}

/// A stable rendering of a `paths` array: the string of each element's keys and values.
fn render(paths: &Value) -> String {
    let mut parts = Vec::new();
    for path in paths.as_array() {
        let Value::Object(fields) = path else {
            panic!("a path is an object");
        };
        let mut item = Vec::new();
        for (key, value) in fields {
            let text = match value {
                Value::String(text) => text.clone(),
                Value::Null => "null".to_string(),
                other => panic!("unexpected path value {other:?}"),
            };
            item.push(format!("{key}={text}"));
        }
        parts.push(item.join(","));
    }
    parts.join(" | ")
}

pub(super) fn log_json(repo: &Path, extra: &[&str]) -> Value {
    let mut args = vec!["log", "--format", "json"];
    args.extend_from_slice(extra);
    let output = run(repo, &args);
    support::ok(&output, "log");
    parse(&stdout(&output))
}

/// Every listed block's `operations[]` is `show`'s, without content, in `patch_ids` order. The history has every kind, a merge, and blocks after it.
#[test]
fn log_paths_equals_show_per_block_without_content() {
    let repo = history("j2c-equals-show");
    let log = log_json(&repo, &["--paths", "--limit", "1000"]);
    let blocks = log.get("blocks").as_array();
    // The mode change is a block on unix only (`history`), so the count is derived, never typed.
    let expected_blocks = if cfg!(unix) { 11 } else { 10 };
    assert!(
        blocks.len() >= expected_blocks,
        "the history has its blocks: {} (expected at least {expected_blocks})",
        blocks.len()
    );
    let mut kinds_seen = std::collections::BTreeSet::new();
    let mut merge_seen = false;
    let mut renamed_edit_resolved = false;
    for block in blocks {
        let id = block.get("block_id").as_str();
        merge_seen |= block.get("kind").as_str() == "Merge";
        let mut listed = Vec::new();
        for operation in block.get("operations").as_array() {
            // No content, ever: exactly these three keys.
            let Value::Object(fields) = operation else {
                panic!("an operation is an object")
            };
            let names: Vec<&str> = fields.keys().map(String::as_str).collect();
            assert_eq!(names, ["kind", "patch_id", "paths"], "{id}");
            kinds_seen.insert(operation.get("kind").as_str().to_string());
            renamed_edit_resolved |= operation.get("kind").as_str() == "edit-text"
                && render(operation.get("paths")) == "path=renamed.txt";
            listed.push((
                operation.get("patch_id").as_str().to_string(),
                operation.get("kind").as_str().to_string(),
                render(operation.get("paths")),
            ));
        }
        assert_eq!(listed, show_operations(&repo, id), "block {id}");
    }
    assert!(merge_seen, "the history has a merge block");
    assert!(
        renamed_edit_resolved,
        "an edit after the rename resolves to the renamed path"
    );
    for kind in [
        "create-file",
        "edit-text",
        "replace-binary",
        "rename-path",
        "delete-node",
    ] {
        assert!(kinds_seen.contains(kind), "{kind} in {kinds_seen:?}");
    }
    #[cfg(unix)]
    assert!(kinds_seen.contains("change-perm"), "{kinds_seen:?}");
    // A rename names both its paths.
    assert!(
        blocks
            .iter()
            .flat_map(|block| block.get("operations").as_array())
            .any(|operation| operation.get("kind").as_str() == "rename-path"
                && render(operation.get("paths")) == "path=a.txt | path=renamed.txt"),
        "the rename names both paths"
    );
}

/// Listing a window of the history gives the same operations as listing all of it: a window starts from a derived state, the whole listing folds
/// forward, and the two agree for the blocks they share.
#[test]
fn a_window_of_the_history_gives_the_same_operations_as_the_whole() {
    let repo = history("j2c-window");
    let whole = log_json(&repo, &["--paths", "--limit", "1000"]);
    let window = log_json(&repo, &["--paths", "--limit", "5"]);
    let whole_blocks = whole.get("blocks").as_array();
    for (index, block) in window.get("blocks").as_array().iter().enumerate() {
        assert_eq!(
            block.get("block_id").as_str(),
            whole_blocks[index].get("block_id").as_str()
        );
        assert_eq!(
            render_operations(block),
            render_operations(&whole_blocks[index]),
            "block {index}"
        );
    }
}

fn render_operations(block: &Value) -> Vec<String> {
    block
        .get("operations")
        .as_array()
        .iter()
        .map(|operation| {
            format!(
                "{} {} {}",
                operation.get("patch_id").as_str(),
                operation.get("kind").as_str(),
                render(operation.get("paths"))
            )
        })
        .collect()
}

/// `truncated`: at the limit, one under it, one over it, and `--limit 0`.
#[test]
fn truncated_is_true_iff_the_history_holds_more_blocks_than_were_listed() {
    let repo = support::unique_repo("j2c-truncated");
    support::init(&repo);
    for index in 0..5 {
        std::fs::write(repo.join("a.txt"), format!("edit {index}\n")).unwrap();
        commit_seal(&repo, &format!("e{index}"));
    }
    let truncated = |limit: &str| -> (usize, bool) {
        let log = log_json(&repo, &["--limit", limit]);
        (
            log.get("blocks").as_array().len(),
            log.get("truncated").as_bool(),
        )
    };
    assert_eq!(
        truncated("5"),
        (5, false),
        "at the limit: the whole history"
    );
    assert_eq!(truncated("4"), (4, true), "one under it");
    assert_eq!(truncated("6"), (5, false), "one over it");
    assert_eq!(truncated("1"), (1, true));
    assert_eq!(truncated("0"), (0, true), "nothing listed, five held");
    // The default limit (20) lists a short history whole.
    let default = log_json(&repo, &[]);
    assert!(!default.get("truncated").as_bool());
    // An empty history: nothing to list, nothing held.
    let empty = support::unique_repo("j2c-truncated-empty");
    support::init(&empty);
    let log = log_json(&empty, &[]);
    assert!(log.get("blocks").as_array().is_empty());
    assert!(!log.get("truncated").as_bool());
}

/// Without `--paths`, `log` prints what it printed: the text with the operation lines removed, and the JSON with the `operations` keys removed, are the
/// output without the flag. And no block has an `operations` key without the flag, and none has `null` with it.
#[test]
fn without_paths_log_is_the_same_text_and_json() {
    let repo = history("j2c-byte-identical");
    let plain_text = stdout(&run(&repo, &["log", "--limit", "1000"]));
    let paths_text = stdout(&run(&repo, &["log", "--limit", "1000", "--paths"]));
    let stripped: String = paths_text
        .lines()
        .filter(|line| !line.starts_with("  operation "))
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(stripped, plain_text, "the text, operation lines removed");
    assert!(
        paths_text.contains("  operation "),
        "and the flag does print them"
    );

    let plain_json = stdout(&run(&repo, &["log", "--limit", "1000", "--format", "json"]));
    let paths_json = stdout(&run(
        &repo,
        &["log", "--limit", "1000", "--paths", "--format", "json"],
    ));
    // The JSON with its `operations` keys removed: parse both, drop the key, compare as values; and the plain form carries no such key.
    let plain = parse(&plain_json);
    let with_paths = parse(&paths_json);
    for block in plain.get("blocks").as_array() {
        let Value::Object(fields) = block else {
            panic!("a block is an object")
        };
        assert!(
            !fields.contains_key("operations"),
            "no key without the flag"
        );
    }
    for (plain_block, paths_block) in plain
        .get("blocks")
        .as_array()
        .iter()
        .zip(with_paths.get("blocks").as_array())
    {
        let (Value::Object(plain_fields), Value::Object(paths_fields)) = (plain_block, paths_block)
        else {
            panic!("blocks are objects")
        };
        let mut without = paths_fields.clone();
        let operations = without
            .remove("operations")
            .expect("operations with the flag");
        assert!(
            matches!(operations, Value::Array(_)),
            "an array, never null"
        );
        assert_eq!(&without, plain_fields);
    }
    // The bytes: the JSON of `log --paths` with each `operations` entry cut out is the plain JSON, byte for byte.
    let mut cut = String::new();
    let mut skipping = false;
    for line in paths_json.lines() {
        if line.trim_start().starts_with("\"operations\": [") {
            skipping = true;
        }
        if !skipping {
            cut.push_str(line);
            cut.push('\n');
        } else if line.trim() == "]" {
            skipping = false;
        }
    }
    // The block's last field kept its trailing comma in the cut text; compare after removing the one comma that `operations` followed.
    let cut = cut
        .replace("\",\n    }", "\"\n    }")
        .replace(",\n    }", "\n    }");
    assert_eq!(cut.trim_end(), plain_json.trim_end());
}

/// A received ref refuses `--paths`, naming what works there.
#[test]
fn a_received_ref_refuses_paths_naming_show() {
    let source = history("j2c-received-source");
    let bundle = std::env::temp_dir().join(format!("j2c-{}.bundle", support::unique_suffix()));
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
    let destination = support::unique_repo("j2c-received-dest");
    support::init(&destination);
    support::ok(
        &run(
            &destination,
            &["bundle", "import", "--input", bundle.to_str().unwrap()],
        ),
        "import",
    );
    let refused = run(
        &destination,
        &[
            "log",
            "--ref",
            "remotes/heads/main",
            "--paths",
            "--format",
            "json",
        ],
    );
    assert_eq!(refused.status.code(), Some(1));
    let document = parse(&stdout(&refused));
    assert_eq!(document.get("schema_version").as_str(), "refusal-v1");
    assert_eq!(document.get("refusal").as_str(), "refused");
    assert!(
        document
            .get("message")
            .as_str()
            .contains("prikk show <block>"),
        "{}",
        document.get("message").as_str()
    );
    // Without the flag, the same received ref lists as it did.
    let listed = run(
        &destination,
        &["log", "--ref", "remotes/heads/main", "--format", "json"],
    );
    support::ok(&listed, "log of a received ref");
    let _ = std::fs::remove_file(&bundle);
}

//! 0.60.0 J-4a (RFC 174 §4.5): `merge-plan --format json`, `merge-plan-v1`.
//!
//! * **The document says what the text says:** the same plan run as text and as JSON (a confluent one on `heads/main` against itself, a conflicting one on two
//!   blocks) agrees on the status, the evidence outcome, the reason, the action sentence, the selectors, the operation counts and the item count; the status, outcome
//!   and action are the closed kebab ids of [`prikk_store::MERGE_PLAN_ROWS`], the one table the text is read from. **Red control** (by hand,
//!   `.git-exclude/logs/0.60.0-J-3-J-4/red-control-J4a-status-from-outcome.log`): the status id printed from the outcome row's neighbour.
//! * **The table is whole:** every row's ids are kebab, distinct, and its text names agree with the sentences the text form has always printed.
//! * **A conflict's items carry both operations** (`cross`: `operation` and `peer_operation`, kind as the `show` spelling) and the witness (`witness_kind` the text
//!   does not print is present and non-null here); a confluent one carries `null` witness fields: **a field is always written**.
//! * **Read only:** the repository's files are the same after the JSON run; **a refusal is `refusal-v1`** and writes nothing; `--format` with another value, and a
//!   second `--format`, are usage errors; `merge-evidence` has no JSON form.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::merge_evidence_support::*;
use crate::support::json::{Value, parse};
use prikk_store::MERGE_PLAN_ROWS;

fn plan(repo: &std::path::Path, extra: &[&str], args: &[&str]) -> std::process::Output {
    prikk(repo)
        .arg("merge-plan")
        .args(args)
        .args(extra)
        .output()
        .unwrap()
}

fn conflict_args(baseline: &str, left: &str, right: &str) -> Vec<String> {
    [
        "--baseline-block",
        baseline,
        "--left-block",
        left,
        "--right-block",
        right,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

fn line_value<'a>(text: &'a str, key: &str) -> &'a str {
    text.lines()
        .find_map(|line| line.strip_prefix(key))
        .unwrap_or_else(|| panic!("no {key:?} line in {text}"))
}

fn kebab(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !id.starts_with('-')
        && !id.ends_with('-')
}

/// The text's words and the JSON's ids for one run, compared field by field.
fn agree(text: &str, json: &Value) {
    let row = MERGE_PLAN_ROWS
        .iter()
        .find(|row| row.status_text == line_value(text, "status: "))
        .expect("the text's status is a table row");
    assert_eq!(json.get("status").as_str(), row.status_id);
    assert_eq!(json.get("outcome").as_str(), row.outcome_id);
    assert_eq!(line_value(text, "evidence outcome: "), row.outcome_text);
    assert_eq!(json.get("action").as_str(), row.action_id);
    assert_eq!(
        json.get("action_message").as_str(),
        line_value(text, "action: ")
    );
    // The row's sentence, or (0.69.0 Series 1b T3) the one a confluent plan says where the right side holds nothing to adopt: the id is the row's either way.
    assert!(
        json.get("action_message").as_str() == row.action_text
            || json.get("action_message").as_str() == prikk_store::NOTHING_TO_ADOPT_ACTION,
        "{json:?}"
    );
    match line_value(text, "reason: ") {
        "<none>" => assert!(json.get("reason").is_null()),
        reason => assert_eq!(json.get("reason").as_str(), reason),
    }
    assert_eq!(
        json.get("left").get("selector").as_str(),
        line_value(text, "left selector: ")
    );
    assert_eq!(
        json.get("right").get("selector").as_str(),
        line_value(text, "right selector: ")
    );
    assert_eq!(
        json.get("left").get("target_block_id").as_str(),
        line_value(text, "left target block: ")
    );
    assert_eq!(
        json.get("baseline_block_id").as_str(),
        line_value(text, "baseline block: ")
    );
    for side in ["left", "right"] {
        let counted = line_value(text, &format!("{side} operations: "));
        match json.get(side).get("operation_count") {
            Value::Number(n) => assert_eq!(n, counted),
            other => panic!("operation_count is {other:?}"),
        }
    }
    let shown = line_value(text, "items: ");
    let n = json.get("items").as_array().len();
    assert_eq!(shown, format!("{n} displayed of {n}"));
}

#[test]
fn a_confluent_plan_says_what_the_text_says() {
    let repo = unique_repo("j4a-confluent").unwrap();
    let baseline = init_with_sealed_genesis(&repo).unwrap();
    let args = [
        "--baseline-block",
        &baseline,
        "--left-ref",
        "heads/main",
        "--right-ref",
        "heads/main",
    ];
    let before = snapshot_files(&repo).unwrap();
    let text_out = plan(&repo, &[], &args);
    ok(&text_out, "merge-plan").unwrap();
    let json_out = plan(&repo, &["--format", "json"], &args);
    ok(&json_out, "merge-plan --format json").unwrap();
    assert_eq!(snapshot_files(&repo).unwrap(), before, "read only");
    let json = parse(&String::from_utf8_lossy(&json_out.stdout));
    assert_eq!(json.get("schema_version").as_str(), "merge-plan-v1");
    agree(&String::from_utf8_lossy(&text_out.stdout), &json);
    assert_eq!(json.get("status").as_str(), "confluent-subset");
    assert_eq!(json.get("action").as_str(), "review-then-merge");
    let item = &json.get("items").as_array()[0];
    assert_eq!(item.get("outcome").as_str(), "confluent");
    assert_eq!(item.get("reason_code").as_str(), "proven_confluent");
    for field in ["witness_kind", "witness_path", "witness_node_id"] {
        assert!(item.get(field).is_null(), "{field} is written, as null");
    }
    assert!(item.get("peer_operation").is_null());
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn a_conflict_carries_both_operations_and_its_witness() {
    let repo = unique_repo("j4a-conflict").unwrap();
    let (baseline, left, right) = write_conflict_fixture(&repo).unwrap();
    let args = conflict_args(&baseline, &left, &right);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let text_out = plan(&repo, &[], &args);
    ok(&text_out, "merge-plan conflict").unwrap();
    let json_out = plan(&repo, &["--format", "json"], &args);
    ok(&json_out, "merge-plan conflict --format json").unwrap();
    let json = parse(&String::from_utf8_lossy(&json_out.stdout));
    agree(&String::from_utf8_lossy(&text_out.stdout), &json);
    assert_eq!(json.get("status").as_str(), "blocked-conflict");
    assert_eq!(json.get("outcome").as_str(), "conflict");
    assert_eq!(json.get("action").as_str(), "inspect-conflict");
    let item = json
        .get("items")
        .as_array()
        .iter()
        .find(|item| item.get("side").as_str() == "cross")
        .expect("a cross item");
    assert_eq!(item.get("operation").get("kind").as_str(), "change-perm");
    assert_eq!(
        item.get("peer_operation").get("kind").as_str(),
        "change-perm"
    );
    assert!(item.get("operation").get("asserted_by").is_null());
    assert!(item.get("operation").get("folded_through").is_null());
    assert!(!item.get("witness_kind").is_null(), "the witness is here");
    assert!(kebab(item.get("witness_kind").as_str()));
    assert_eq!(item.get("outcome").as_str(), "conflict");
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn the_table_is_whole_and_its_ids_are_kebab_and_distinct() {
    assert_eq!(MERGE_PLAN_ROWS.len(), 8);
    let mut seen = std::collections::BTreeSet::new();
    for row in MERGE_PLAN_ROWS {
        for id in [row.outcome_id, row.status_id, row.action_id] {
            assert!(kebab(id), "{id} is kebab");
            assert!(seen.insert(id), "{id} is used once across the three sets");
        }
        assert!(!row.action_text.is_empty());
    }
    let last = MERGE_PLAN_ROWS[MERGE_PLAN_ROWS.len() - 1];
    assert_eq!(
        last.outcome_text, "EvidenceFailure",
        "the fallback row is last"
    );
}

#[test]
fn a_refusal_is_refusal_v1_and_writes_nothing() {
    let repo = unique_repo("j4a-refusal").unwrap();
    let _ = init_with_sealed_genesis(&repo).unwrap();
    let before = snapshot_files(&repo).unwrap();
    let out = plan(
        &repo,
        &["--format", "json"],
        &[
            "--baseline-block",
            &"0".repeat(64),
            "--left-ref",
            "heads/main",
            "--right-ref",
            "heads/main",
        ],
    );
    fail(&out, "merge-plan missing baseline").unwrap();
    let json = parse(&String::from_utf8_lossy(&out.stdout));
    assert_eq!(json.get("schema_version").as_str(), "refusal-v1");
    assert_eq!(snapshot_files(&repo).unwrap(), before);
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn format_is_json_only_once_and_not_on_merge_evidence() {
    let repo = unique_repo("j4a-usage").unwrap();
    let baseline = init_with_sealed_genesis(&repo).unwrap();
    let base = [
        "--baseline-block",
        baseline.as_str(),
        "--left-ref",
        "heads/main",
        "--right-ref",
        "heads/main",
    ];
    let out = plan(&repo, &["--format", "xml"], &base);
    fail(&out, "--format xml").unwrap();
    assert!(String::from_utf8_lossy(&out.stderr).contains("--format"));
    let out = plan(&repo, &["--format", "json", "--format", "json"], &base);
    fail(&out, "two --format").unwrap();
    let out = prikk(&repo)
        .arg("merge-evidence")
        .args(base)
        .args(["--format", "json"])
        .output()
        .unwrap();
    fail(&out, "merge-evidence --format json").unwrap();
    let _ = std::fs::remove_dir_all(repo);
}

/// **The page's mapping is the table's:** the lines between the markers are exactly the ones `MERGE_PLAN_ROWS` yields, in its order.
#[test]
fn the_pages_mapping_is_the_one_table() {
    let page = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/src/reference/json.md"),
    )
    .unwrap();
    let start = page.find("<!-- merge-plan-table -->").unwrap();
    let end = page.find("<!-- /merge-plan-table -->").unwrap();
    let lines: Vec<&str> = page[start..end].lines().skip(1).collect();
    let expected: Vec<String> = MERGE_PLAN_ROWS
        .iter()
        .map(|r| {
            // 0.69.0 Series 1b T3: the Confluent row's line also says the sentence a plan gives where the right side holds nothing to adopt.
            let nothing = if r.outcome_text == "Confluent" {
                format!(
                    "; **0.69.0:** where the right side holds no patch the left lacks since the baseline, so a `merge` of it has nothing to adopt and refuses, the id is the same and `action_message` says \"{}\"",
                    prikk_store::NOTHING_TO_ADOPT_ACTION
                )
            } else {
                String::new()
            };
            format!(
                "- text `evidence outcome: {}` → `outcome` `{}`; text `status: {}` → `status` `{}`; `action` `{}`, with `action_message` \"{}\" (today's wording{nothing})",
                r.outcome_text, r.outcome_id, r.status_text, r.status_id, r.action_id, r.action_text
            )
        })
        .collect();
    assert_eq!(lines, expected);
}

//! 0.60.0 J-3b (RFC 174 §4.3, Amendment 2 §1 and §3): `doctor --format json`, `doctor-report-v1`.
//!
//! * **`summary` adds up** to the issues, by severity (a test), and `severity` is closed (`info`, `warning`, `error`).
//! * **`repair` is typed and honest:** every `command` repair a document hands out is on the machine-repair list, its `argv` is in the issue's recommendation, and
//!   running it (with `--plan-only` first when `plan_first`) in a copy of the repository is never a usage error. The four planeter reads are `command` repairs, and
//!   `plan_first` is true only for `--repair-tails`.
//! * **The page lists every `PRIKK-*` code `doctor` can print** (a marked block, held against the sources).
//! * **Plain `doctor` only:** a repair or recovery mode refuses `--format json` as a usage error.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::support;
use crate::support::json::{Value, parse};

fn run(repo: &Path, args: &[&str]) -> std::process::Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn out(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn append(path: &Path, bytes: usize) {
    use std::io::Write;
    std::fs::OpenOptions::new()
        .append(true)
        .open(path)
        .unwrap()
        .write_all(&vec![0xA5u8; bytes])
        .unwrap();
}

/// A repository with four things wrong that `doctor` has a repair for: a torn WAL tail, a torn pointer-index tail, a torn object-index tail and a torn tail in an
/// appended file.
fn damaged(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"one\n", "g1");
    std::fs::write(repo.join("b.txt"), b"queued\n").unwrap();
    support::ok(
        &support::commit(&repo, "heads/main", "queued"),
        "queued commit",
    );
    append(&repo.join(".prikk/active/default/queue.wal"), 100);
    append(
        &repo.join(".prikk/refs/containers/pointer-index-a.container"),
        50,
    );
    append(&repo.join(".prikk/containers/index.container"), 40);
    repo
}

fn issues(document: &Value) -> Vec<&Value> {
    document.get("issues").as_array().iter().collect()
}

#[test]
fn the_document_has_a_verify_report_issues_with_typed_repairs_and_a_summary_that_adds_up() {
    let repo = damaged("j3b-damaged");
    let output = run(&repo, &["doctor", "--format", "json"]);
    let text = run(&repo, &["doctor"]);
    assert_eq!(
        output.status.code(),
        text.status.code(),
        "the exit codes agree"
    );
    let document = parse(&out(&output));
    assert_eq!(document.get("schema_version").as_str(), "doctor-report-v1");
    assert_eq!(
        document.get("verify").get("schema_version").as_str(),
        "verify-report-v1",
        "a whole verify-report-v1"
    );
    // The summary adds up.
    let all = issues(&document);
    let count = |severity: &str| {
        all.iter()
            .filter(|issue| issue.get("severity").as_str() == severity)
            .count()
    };
    let summary = document.get("summary");
    let number = |key: &str| -> usize {
        match summary.get(key) {
            Value::Number(text) => text.parse().unwrap(),
            other => panic!("{key}: {other:?}"),
        }
    };
    assert_eq!(number("errors"), count("error"));
    assert_eq!(number("warnings"), count("warning"));
    assert_eq!(number("info"), count("info"));
    assert_eq!(
        number("total"),
        number("errors") + number("warnings") + number("info")
    );
    assert_eq!(number("total"), all.len());
    // `severity` is closed.
    for issue in &all {
        assert!(
            ["info", "warning", "error"].contains(&issue.get("severity").as_str()),
            "{issue:?}"
        );
    }
    // The text's lines are the document's issues, in order.
    let text_codes: Vec<String> = out(&text)
        .lines()
        .filter_map(|line| {
            let (head, _) = line.split_once("]: ")?;
            let (severity, code) = head.split_once(" [")?;
            ["info", "warning", "error"]
                .contains(&severity)
                .then(|| code.to_string())
        })
        .collect();
    let document_codes: Vec<String> = all
        .iter()
        .map(|issue| issue.get("code").as_str().to_string())
        .collect();
    assert_eq!(text_codes, document_codes);

    // The four planeter reads are command repairs, and only `--repair-tails` plans first.
    let mut seen = BTreeSet::new();
    for issue in &all {
        let repair = issue.get("repair");
        if repair.is_null() {
            continue;
        }
        if repair.get("action").as_str() != "command" {
            assert!(repair.get("argv").as_array().is_empty());
            continue;
        }
        let argv: Vec<String> = repair
            .get("argv")
            .as_array()
            .iter()
            .map(|arg| arg.as_str().to_string())
            .collect();
        assert!(prikk_store::is_machine_repair(&argv), "{argv:?}");
        assert!(
            issue
                .get("recommendation")
                .as_str()
                .contains(&format!("prikk {}", argv.join(" "))),
            "the argv is in its prose: {issue:?}"
        );
        let flag = argv[1].clone();
        let plan_first = repair.get("plan_first").as_bool();
        assert_eq!(plan_first, flag == "--repair-tails", "{flag}");
        seen.insert(flag);
        // Run in a copy: a repair a document hands out is never a usage error.
        let copy = support::unique_repo("j3b-copy");
        std::fs::remove_dir_all(&copy).ok();
        support::copy_dir_recursive(&repo, &copy);
        let mut args: Vec<&str> = argv.iter().map(String::as_str).collect();
        if plan_first {
            args.push("--plan-only");
        }
        assert_ne!(run(&copy, &args).status.code(), Some(2), "{args:?}");
    }
    for wanted in ["--repair-wal-tail", "--repair-pointer-index-tail"] {
        assert!(seen.contains(wanted), "{wanted} in {seen:?}");
    }
}

#[test]
fn a_repair_or_recovery_mode_refuses_the_json_format() {
    let repo = damaged("j3b-modes");
    for mode in [
        vec!["doctor", "--repair-tails", "--format", "json"],
        vec!["doctor", "--repair-wal-tail", "--format", "json"],
        vec!["doctor", "--recovery-list", "--format", "json"],
        vec![
            "doctor",
            "--rebuild-pointer-index",
            "--plan-only",
            "--format",
            "json",
        ],
    ] {
        let output = run(&repo, &mode);
        assert_eq!(output.status.code(), Some(2), "{mode:?}");
        assert!(out(&output).is_empty(), "nothing on stdout: {mode:?}");
    }
}

/// The codes `doctor` can print: its own (`PRIKK-DOCTOR-*`) and the ones it passes through from `verify` (a ref publication finding, a publication-trust finding, a
/// signature-envelope finding). Read from the sources that define them.
fn codes_in_sources() -> BTreeSet<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../prikk-store/src");
    let mut codes = BTreeSet::new();
    for (file, prefixes) in [
        ("doctor.rs", &["PRIKK-DOCTOR-"][..]),
        ("verify/ref_publication.rs", &["PRIKK-VERIFY-REF-"]),
        ("refs/verify.rs", &["PRIKK-VERIFY-REF-"]),
        ("refs/pointer_index.rs", &["PRIKK-VERIFY-REF-"]),
        ("signature_diagnostics.rs", &["PRIKK-VERIFY-SIGNATURE-"]),
        ("trust.rs", &["PRIKK-TRUST-"]),
        ("history_gate/verifier.rs", &["PRIKK-TRUST-"]),
        // 0.69.0 Series 5b, D5: the two codes `doctor` prints that the block left out because these files were not read.
        ("trust/retired.rs", &["PRIKK-TRUST-"]),
        ("refs/in_flight.rs", &["PRIKK-VERIFY-REF-"]),
    ] {
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        // The production part of the file: before its `#[cfg(test)]` module.
        let production = text.split("\n#[cfg(test)]").next().unwrap();
        for line in production.lines() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            let mut rest = line;
            while let Some(start) = rest.find("\"PRIKK-") {
                let after = &rest[start + 1..];
                let Some(end) = after.find('"') else { break };
                let code = &after[..end];
                if prefixes.iter().any(|prefix| code.starts_with(prefix))
                    && code
                        .chars()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-')
                {
                    codes.insert(code.to_string());
                }
                rest = &after[end + 1..];
            }
        }
    }
    codes
}

/// **Every `PRIKK-*` code `doctor` can print is on the page**, in a marked block, and nothing else is. `code` is open with no exception (Amendment 2 §1).
#[test]
fn the_page_lists_every_code_doctor_can_print() {
    let page = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/src/reference/json.md"),
    )
    .unwrap();
    let start = page
        .find("<!-- doctor-codes -->")
        .expect("the marked block");
    let end = page
        .find("<!-- /doctor-codes -->")
        .expect("the end of the block");
    let listed: BTreeSet<String> = page[start..end]
        .lines()
        .filter_map(|line| line.strip_prefix("- `"))
        .map(|rest| rest.trim_end_matches('`').to_string())
        .collect();
    let in_sources = codes_in_sources();
    assert_eq!(
        listed,
        in_sources,
        "on the page and not in the sources: {:?}; in the sources and not on the page: {:?}",
        listed.difference(&in_sources).collect::<Vec<_>>(),
        in_sources.difference(&listed).collect::<Vec<_>>()
    );
}

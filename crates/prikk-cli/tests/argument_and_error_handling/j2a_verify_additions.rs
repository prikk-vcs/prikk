//! 0.60.0 J-2a (RFC 174 §4.1): `verify-report-v1`'s additions, held against the text form and against the commands they name.
//!
//! * **`ways_out[].repair.argv` is never a usage error.** For every repair the corpus emits with `action: command`, and for every kind of way out
//!   `prikk_store` has (a sample of each), `prikk <argv…>` (with `--plan-only` when `plan_first`) run in a copy of a repository exits anything but 2.
//!   **Red control:** a way out whose `argv` names a subcommand that does not exist.
//! * **`warning_counts`** sums to the text's `warning:` lines plus its `signature-envelope` lines, on every `verify` of the corpus, and the corpus has
//!   states that warn. **Red control:** a count off by one.
//! * **`trailing_partial_bytes[]`** is the text's non-zero `trailing partial … bytes:` lines, one for one.
//! * **`unreached_withheld`** is true with a live writer holding the active lock and false with the lock free, on one repository with one unreached block.
//! * **`ref_publication_issues[]`:** a publication in flight is `blocking: false`, `verdict.ok` stays true and the exit code is 0 (measured, text and JSON).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::j1d_conformance::{Doc, corpus};
use crate::support;
use crate::support::json::{Value, parse};

fn verify_docs() -> impl Iterator<Item = &'static Doc> {
    corpus().iter().filter(|d| d.schema == "verify-report-v1")
}

fn plain(doc: &Doc) -> &str {
    &doc.plain
        .as_ref()
        .expect("a verify case has its text form")
        .1
}

/// Run `prikk <argv>` (`--plan-only` added when `plan_first`) in `dir`.
fn run_repair(dir: &Path, repair: &Value) -> i32 {
    let mut command = support::prikk(dir);
    for arg in repair.get("argv").as_array() {
        command.arg(arg.as_str());
    }
    if repair.get("plan_first").as_bool() {
        command.arg("--plan-only");
    }
    command.output().unwrap().status.code().unwrap_or(-1)
}

/// A repository that verifies clean, to run a repair in.
fn healthy_repo(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    must_ok(&support::prikk(&repo).args(["setup", "."]).output().unwrap());
    std::fs::write(repo.join("a.txt"), b"a\n").unwrap();
    must_ok(
        &support::prikk(&repo)
            .args(["commit", "-m", "a"])
            .output()
            .unwrap(),
    );
    must_ok(
        &support::prikk(&repo)
            .args(["seal", "--allow-no-audit"])
            .output()
            .unwrap(),
    );
    repo
}

fn must_ok(output: &std::process::Output) {
    support::ok(output, "setup step");
}

/// **No repair a document hands out is a usage error.** (1) Every `command` repair the corpus emits, run in a copy of the repository it was emitted for.
/// (2) Every kind of way out the store has: a sample of each variant, its repair run in a healthy repository. A repair may be refused (exit 1) or
/// succeed (0); exit 2 means `prikk` did not understand its own argument.
#[test]
fn a_repair_is_never_a_usage_error() {
    let mut seen_in_corpus = 0;
    for doc in verify_docs() {
        for way_out in doc.value.get("ways_out").as_array() {
            let repair = way_out.get("repair");
            if repair.get("action").as_str() != "command" {
                continue;
            }
            // The allowlist, as the store's `MACHINE_REPAIRS`: a consumer that runs repairs without a person is handed only these.
            let line: Vec<&str> = repair
                .get("argv")
                .as_array()
                .iter()
                .map(|a| a.as_str())
                .collect();
            let line = line.join(" ");
            assert!(
                [
                    "doctor --rebuild-pointer-index",
                    "doctor --discard-damaged-commits",
                    "doctor --rebuild-caches",
                    "doctor --remove-ref-candidates",
                    "received remove",
                    "ref complete",
                ]
                .iter()
                .any(|allowed| line.starts_with(allowed)),
                "{}: prikk {line}",
                doc.case
            );
            let copy = support::unique_repo("j2a-argv-copy");
            std::fs::remove_dir_all(&copy).unwrap();
            support::copy_dir_recursive(&doc.dir, &copy);
            let code = run_repair(&copy, repair);
            assert_ne!(code, 2, "{}: {repair:?}", doc.case);
            seen_in_corpus += 1;
        }
    }
    assert!(seen_in_corpus > 0, "the corpus emits no command repair");

    use prikk_store::WayOut;
    let healthy = healthy_repo("j2a-argv-healthy");
    let ref_issue = |code: &str, ref_name: Option<&str>| WayOut::RefPublication {
        code: code.to_string(),
        ref_name: ref_name.map(str::to_string),
    };
    let samples = vec![
        WayOut::StageIncomplete,
        WayOut::StoredObject,
        WayOut::BlockState,
        WayOut::RefFile,
        WayOut::WalRecord,
        WayOut::Connectivity,
        WayOut::AppendedFileInterior,
        WayOut::ActiveMetadata,
        WayOut::AcknowledgedCommit,
        WayOut::OwnershipMismatch,
        WayOut::SubstitutedRecord,
        WayOut::MergeBaseline,
        WayOut::WalOrdering,
        WayOut::ReceivedRef("remotes/heads/main".to_string()),
        WayOut::CommitIndex,
        WayOut::LifecycleCache,
        WayOut::PublicationTrust,
        WayOut::PublicationKeyNotAdopted,
        WayOut::RefLogLeadsPointer,
        WayOut::RefStateMissing,
        WayOut::RefTmpNonFile {
            name: "x".to_string(),
            removable: true,
        },
        WayOut::RefLeadUnproved,
        WayOut::RefLeadWithSealedQueue("heads/main".to_string()),
        ref_issue("PRIKK-VERIFY-REF-POINTER-LEADS-LOG", Some("heads/main")),
        ref_issue("PRIKK-VERIFY-REF-LEGACY-LOG-LEADS", Some("heads/main")),
        ref_issue(
            "PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING",
            Some("heads/main"),
        ),
        ref_issue("PRIKK-VERIFY-REF-CANDIDATE-DEBRIS", None),
    ];
    let mut commands = 0;
    for way_out in samples {
        let repair = way_out.repair();
        if repair.action != prikk_store::RepairAction::Command {
            assert!(repair.argv.is_empty(), "{way_out:?}");
            continue;
        }
        let mut command = support::prikk(&healthy);
        command.args(&repair.argv);
        if repair.plan_first {
            command.arg("--plan-only");
        }
        let code = command.output().unwrap().status.code().unwrap_or(-1);
        assert_ne!(code, 2, "{way_out:?}: prikk {:?}", repair.argv);
        commands += 1;
    }
    assert!(commands >= 8, "{commands} command repairs sampled");
}

/// The text's warning lines: `warning:` and `signature-envelope [`.
fn text_warning_lines(text: &str) -> usize {
    text.lines()
        .filter(|line| line.starts_with("warning:") || line.starts_with("signature-envelope ["))
        .count()
}

/// **`warning_counts` is the text's warning lines, by kind.** The sum agrees with the text on every `verify` of the corpus (the text and the document
/// are one report run twice at the same moment); every kind is present, an integer; and the corpus has a state that warns, or this would be vacuous.
/// **Perturb:** one count off by one in `verify_summary.rs`: the sum disagrees with the text.
#[test]
fn warning_counts_sum_to_the_texts_warning_lines() {
    let mut warned = 0;
    for doc in verify_docs() {
        let counts = doc.value.get("warning_counts");
        let sum: usize = match counts {
            Value::Object(map) => map
                .values()
                .map(|v| match v {
                    Value::Number(n) => n.parse::<usize>().unwrap(),
                    other => panic!("{}: a count that is {other:?}", doc.case),
                })
                .sum(),
            other => panic!("{}: warning_counts is {other:?}", doc.case),
        };
        assert_eq!(
            sum,
            text_warning_lines(plain(doc)),
            "{}: {}",
            doc.case,
            plain(doc)
        );
        warned += usize::from(sum > 0);
    }
    assert!(warned >= 1, "no verify of the corpus warns");
}

/// `trailing_partial_bytes[]` is the text's `trailing partial … bytes: N` lines with `N` not `0` (and `N` known), one for one, with the same `N`.
#[test]
fn trailing_partial_bytes_are_the_texts_nonzero_lines() {
    let mut listed = 0;
    for doc in verify_docs() {
        let text = plain(doc);
        let mut from_text: BTreeSet<(String, u64)> = BTreeSet::new();
        for line in text.lines() {
            let Some(rest) = line.strip_prefix("trailing partial ") else {
                continue;
            };
            let Some((what, count)) = rest.rsplit_once(" bytes: ") else {
                continue;
            };
            let Ok(n) = count.trim().parse::<u64>() else {
                continue;
            };
            if n == 0 {
                continue;
            }
            let id = match what {
                "WAL" => "active-wal".to_string(),
                "object index" => "object-index".to_string(),
                "pointer index" => "pointer-index".to_string(),
                other => match other.strip_suffix(" container") {
                    Some(object_type) => format!("{object_type}-objects"),
                    None => other.replace(' ', "-"),
                },
            };
            from_text.insert((id, n));
        }
        let from_json: BTreeSet<(String, u64)> = doc
            .value
            .get("trailing_partial_bytes")
            .as_array()
            .iter()
            .map(|item| {
                (
                    item.get("container").as_str().to_string(),
                    match item.get("bytes") {
                        Value::Number(n) => n.parse().unwrap(),
                        other => panic!("{other:?}"),
                    },
                )
            })
            .collect();
        assert_eq!(from_json, from_text, "{}", doc.case);
        listed += from_json.len();
    }
    assert!(
        listed >= 2,
        "the corpus has {listed} trailing partial containers"
    );
}

/// **A publication in flight is information, not a failure** (measured): `blocking: false`, `verdict.ok` true, exit 0 in the text and in JSON; the text
/// prints `ref publication issues: 0` and the finding on its own line. **A lead the publisher left behind** is `blocking: true`, `verdict.ok` false,
/// exit 1. **Perturb:** `blocking` true for the in-flight code: the first assertion fails.
#[test]
fn a_publication_in_flight_is_not_blocking_and_a_stopped_one_is() {
    let inflight = verify_docs().find(|d| d.case == "verify-inflight").unwrap();
    let items = inflight.value.get("ref_publication_issues").as_array();
    assert_eq!(items.len(), 1, "{}", inflight.text_for_failure());
    assert_eq!(
        items[0].get("code").as_str(),
        "PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT"
    );
    assert!(!items[0].get("blocking").as_bool());
    assert_eq!(items[0].get("ref_name").as_str(), "tags/lead");
    assert!(inflight.value.get("verdict").get("ok").as_bool());
    let (code, text) = inflight.plain.as_ref().unwrap();
    assert_eq!(*code, 0, "{text}");
    assert!(text.contains("ref publication issues: 0"), "{text}");
    assert!(
        text.contains("ref-publication [PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT]"),
        "{text}"
    );
    assert!(
        inflight.value.get("ways_out").as_array().is_empty(),
        "an in-flight publication asks nothing: no way out"
    );

    let lead = verify_docs().find(|d| d.case == "verify-lead").unwrap();
    let item = &lead.value.get("ref_publication_issues").as_array()[0];
    assert!(item.get("blocking").as_bool());
    assert!(!lead.value.get("verdict").get("ok").as_bool());
    assert_eq!(lead.plain.as_ref().unwrap().0, 1);
}

impl Doc {
    fn text_for_failure(&self) -> String {
        format!("{}: {:?}", self.case, self.value)
    }
}

/// `publication_trust_issues[]` keeps its meaning (every item blocks) and gains `message`.
#[test]
fn publication_trust_issues_carry_a_message_and_every_item_blocks() {
    let untrusted = verify_docs()
        .find(|d| d.case == "verify-untrusted")
        .unwrap();
    let issues = untrusted.value.get("publication_trust_issues").as_array();
    assert!(!issues.is_empty());
    for issue in issues {
        assert!(!issue.get("message").as_str().is_empty());
    }
    assert!(!untrusted.value.get("verdict").get("ok").as_bool());
    // And the text prints the same message.
    for issue in issues {
        assert!(
            plain(untrusted).contains(issue.get("message").as_str()),
            "{}",
            plain(untrusted)
        );
    }
}

/// **`unreached_withheld`:** one repository, one unreached block. With the active lock free the flag is false and the text lists the block; with a live
/// writer holding the lock it is true, the text withholds the list (no `unreached objects:` line), and `unreached_objects[]` still lists what the read
/// found. **Perturb:** the flag always false: the second half fails.
#[cfg(unix)]
#[test]
fn unreached_withheld_follows_a_live_writer_holding_the_lock() {
    use prikk_object::{
        BlockKind, BlockPayload, CanonicalEncode, ObjectEnvelope, ObjectId, ObjectType,
    };
    use prikk_store::{
        Ed25519MaintainerSigner, FileObjectStore, ObjectWriter, RepositoryLayout,
        compute_state_root, maintainer_signature,
    };

    let repo = healthy_repo("j2a-withheld");
    let log = parse(&String::from_utf8_lossy(
        &support::prikk(&repo)
            .args(["log", "--format", "json"])
            .output()
            .unwrap()
            .stdout,
    ));
    let tip: ObjectId = log.get("blocks").as_array()[0]
        .get("block_id")
        .as_str()
        .parse()
        .unwrap();
    // A block nothing reaches: written, never published.
    let layout = RepositoryLayout::open(&repo).unwrap();
    let mut store = FileObjectStore::new(layout.clone());
    let payload = BlockPayload {
        parent_block_ids: vec![tip],
        kind: BlockKind::Normal,
        patch_ids: Vec::new(),
        state_merkle_root: compute_state_root(&[]).unwrap(),
        snapshot_blob_ref: None,
        mainline_parent_id: None,
        merge_baseline_block_id: None,
    };
    let mut envelope =
        ObjectEnvelope::unsigned(ObjectType::Block, 2, payload.to_canonical_bytes().unwrap());
    let id = envelope.object_id();
    let signer =
        Ed25519MaintainerSigner::from_seed(support::MAINTAINER_KEY_ID, &support::MAINTAINER_SEED)
            .unwrap();
    envelope
        .add_signature(maintainer_signature(&signer, ObjectType::Block, id).unwrap())
        .unwrap();
    store.write_object(&envelope).unwrap();

    let verify = |repo: &Path| -> (Value, String) {
        let json = support::prikk(repo)
            .args(["verify", "--format", "json"])
            .output()
            .unwrap();
        let text = support::prikk(repo).arg("verify").output().unwrap();
        (
            parse(&String::from_utf8_lossy(&json.stdout)),
            String::from_utf8_lossy(&text.stdout).into_owned(),
        )
    };
    let (free, free_text) = verify(&repo);
    assert!(!free.get("unreached_withheld").as_bool());
    assert!(free_text.contains("unreached objects: 1"), "{free_text}");

    let child = Command::new("sleep").arg("60").spawn().unwrap();
    let lock = repo.join(".prikk/active/default/active.lock");
    std::fs::write(
        &lock,
        prikk_store::lock_body_naming_running_process_for_test("active", child.id()),
    )
    .unwrap();
    let (held, held_text) = verify(&repo);
    let mut child = child;
    let _ = child.kill();
    let _ = child.wait();
    assert!(held.get("unreached_withheld").as_bool(), "{held:?}");
    assert!(!held_text.contains("unreached objects:"), "{held_text}");
    assert!(
        held.get("unreached_objects")
            .as_array()
            .iter()
            .any(|o| o.get("object_id").as_str() == id.to_string()),
        "the list keeps what the read found"
    );
}

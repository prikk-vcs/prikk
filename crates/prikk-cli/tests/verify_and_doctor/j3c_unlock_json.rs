//! 0.60.0 J-3c (RFC 174 §4.4): `unlock --format json`, `unlock-listing-v1`.
//!
//! * **Each lock is listed with the text's liveness:** a live holder, a dead one, a held lock with no pid (an incomplete body) and a body whose kind this version
//!   does not name; `liveness` and `liveness_reason` are the text's words (a closed table of the 3 and the 12), `pid` and `start` are `null` exactly where the text
//!   says *not read*.
//! * **`path` is relative to the repository and starts with `.prikk/`;** joined with the repository's path it names the lock the text lists. **Red control** (by hand,
//!   `.git-exclude/logs/0.60.0-J-3-J-4/red-control-J3c-path-without-prikk.log`): a path printed without `.prikk/`.
//! * `kind` is one of the closed eight; **listing only:** `--lock`, `--yes` and `--force` with `--format json` are usage errors.

#![cfg(unix)]
#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;
use std::process::{Child, Command};

use crate::support;
use crate::support::json::parse;
use prikk_store::{LOCK_KINDS, LivenessReason, LockableContainer, RepositoryLayout};

fn run(repo: &Path, args: &[&str]) -> std::process::Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn out(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn lock_path(repo: &Path, container: LockableContainer) -> std::path::PathBuf {
    RepositoryLayout::open(repo)
        .unwrap()
        .lockable_container_lock_path(container)
}

fn live_holder(kind: &str) -> (Child, String) {
    let child = Command::new("sleep").arg("60").spawn().unwrap();
    let body = prikk_store::lock_body_naming_running_process_for_test(kind, child.id());
    (child, body)
}

/// A pid that is gone: a child that has exited and been waited for.
fn dead_pid() -> u32 {
    let mut child = Command::new("true").spawn().unwrap();
    let pid = child.id();
    child.wait().unwrap();
    pid
}

/// `liveness`'s ids and the first words the text prints for each.
const LIVENESS_WORDS: [(&str, &str); 3] = [
    ("appears-running", "appears running"),
    ("does-not-appear-running", "does not appear to be running"),
    ("unknown", "unknown"),
];

#[test]
fn each_lock_is_listed_with_the_texts_liveness_and_a_path_that_starts_with_prikk() {
    let repo = support::unique_repo("j3c-listing");
    support::init(&repo);
    let (live, live_body) = live_holder("container:object-store");
    std::fs::write(lock_path(&repo, LockableContainer::ObjectStore), live_body).unwrap();
    std::fs::write(
        lock_path(&repo, LockableContainer::RefLog),
        prikk_store::lock_body_naming_pid_for_test("container:ref-log", dead_pid()),
    )
    .unwrap();
    // A held lock with no pid: an incomplete body.
    std::fs::write(
        lock_path(&repo, LockableContainer::ReceivedIndex),
        "prikk-lock-v2\n",
    )
    .unwrap();
    // A body whose kind this version does not name.
    std::fs::write(
        lock_path(&repo, LockableContainer::TrustPolicy),
        prikk_store::lock_body_naming_pid_for_test("container:a-future-kind", dead_pid()),
    )
    .unwrap();

    let json = run(&repo, &["unlock", "--format", "json"]);
    support::ok(&json, "unlock --format json");
    let document = parse(&out(&json));
    assert_eq!(document.get("schema_version").as_str(), "unlock-listing-v1");
    let locks = document.get("locks").as_array();
    assert_eq!(locks.len(), 4, "{document:?}");
    let text = out(&run(&repo, &["unlock"]));
    let root = std::fs::canonicalize(&repo).unwrap();
    let mut kinds = Vec::new();
    for lock in locks {
        let path = lock.get("path").as_str();
        assert!(path.starts_with(".prikk/"), "{path}");
        // Joined with the repository's path it is the path the text lists, and the lines under it are this lock's.
        let joined = root.join(path).display().to_string();
        let at = text
            .lines()
            .position(|line| line == joined)
            .unwrap_or_else(|| panic!("{joined} in the text:\n{text}"));
        let own: Vec<&str> = text.lines().skip(at + 1).take(5).collect();
        let line_of = |label: &str| {
            own.iter()
                .find(|line| line.trim_start().starts_with(label))
                .copied()
        };
        let kind = lock.get("kind").as_str();
        assert!(LOCK_KINDS.contains(&kind), "{kind}");
        kinds.push(kind.to_string());
        let liveness = lock.get("liveness").as_str();
        let words = LIVENESS_WORDS
            .iter()
            .find(|(id, _)| *id == liveness)
            .unwrap_or_else(|| panic!("liveness is closed: {liveness}"))
            .1;
        let reason_id = lock.get("liveness_reason").as_str();
        let reason = LivenessReason::ALL
            .iter()
            .find(|candidate| candidate.id() == reason_id)
            .unwrap_or_else(|| panic!("liveness_reason is closed: {reason_id}"));
        let liveness_line = line_of("liveness: ").unwrap();
        assert!(
            liveness_line
                .trim_start()
                .starts_with(&format!("liveness: {words}")),
            "{liveness_line}"
        );
        assert!(liveness_line.contains(reason.sentence()), "{liveness_line}");
        // `pid` is null exactly where the text says it was not read, and `start` where the text prints no start.
        assert_eq!(
            lock.get("pid").is_null(),
            line_of("recorded pid: ").unwrap().contains("(not read"),
            "{path}"
        );
        assert_eq!(
            lock.get("start").is_null(),
            line_of("recorded start: ").is_none(),
            "{path}"
        );
    }
    kinds.sort();
    let mut expected = vec![
        "container:object-store".to_string(),
        "container:ref-log".to_string(),
        // The incomplete body names no kind, and the future one names a kind this version does not know: both are `other`.
        "other".to_string(),
        "other".to_string(),
    ];
    expected.sort();
    assert_eq!(kinds, expected);
    let by_kind = |kind: &str| {
        locks
            .iter()
            .find(|lock| lock.get("kind").as_str() == kind)
            .unwrap()
    };
    assert_eq!(
        by_kind("container:object-store").get("liveness").as_str(),
        "appears-running"
    );
    assert_eq!(
        by_kind("container:ref-log").get("liveness").as_str(),
        "does-not-appear-running"
    );
    let no_pid = locks
        .iter()
        .find(|lock| lock.get("pid").is_null())
        .expect("a held lock with no pid");
    assert_eq!(no_pid.get("liveness").as_str(), "unknown");
    assert_eq!(no_pid.get("liveness_reason").as_str(), "incomplete-body");
    assert!(no_pid.get("start").is_null());
    let mut live = live;
    let _ = live.kill();
    let _ = live.wait();
}

/// The listing only: a clearing flag with the JSON format is a usage error, and nothing is cleared.
#[test]
fn clearing_flags_refuse_the_json_format() {
    let repo = support::unique_repo("j3c-modes");
    support::init(&repo);
    for args in [
        vec!["unlock", "--format", "json", "--lock", "x"],
        vec!["unlock", "--format", "json", "--yes"],
        vec!["unlock", "--format", "json", "--force"],
    ] {
        let output = run(&repo, &args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(out(&output).is_empty(), "{args:?}");
    }
    // No locks: an empty array.
    let empty = parse(&out(&run(&repo, &["unlock", "--format", "json"])));
    assert!(empty.get("locks").as_array().is_empty());
}

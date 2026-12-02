//! 0.63.0 Series 3 D3, through the compiled binary: **each production site that creates a file and then writes content into it leaves a state a command clears.**
//!
//! `crates/prikk-store/src/test_gates/content_creators_gate.rs` lists the sites and holds the list (a new site is red until judged); its table says, for each, what a
//! kill between the create and the write leaves, who reads it and which command clears it. These tests are the *measured* half: each builds the state the kill
//! leaves (an empty file under the name, or a prefix of the frame), runs the reader, and runs the command the table names. A row whose clearing command did not
//! work would be a site to convert, as `init`'s `current-branch` was in D2.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use super::v063s2a5_the_trust_anchor::text;
use crate::support;

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn active(repo: &Path, name: &str) -> PathBuf {
    repo.join(".prikk/active/default").join(name)
}

/// A `setup`-made repository (a key adopted, so a plain `commit` works).
fn repository(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::ok(&run(&repo, &["setup", "."]), "setup");
    repo
}

fn commit(repo: &Path, message: &str) -> Output {
    std::fs::write(repo.join("d3.txt"), message).unwrap();
    run(repo, &["commit", "--from-worktree", "-m", message])
}

fn code(output: &Output) -> Option<i32> {
    output.status.code()
}

/// Row `rename_declaration.rs`: `declarations`, absent or empty. A fresh repository's own state is empty, so a kill that leaves it empty is no state at all.
#[test]
fn an_empty_or_absent_declarations_file_is_a_working_repository() {
    for absent in [false, true] {
        let repo = repository("s3d3-declarations");
        let file = active(&repo, "declarations");
        if absent {
            std::fs::remove_file(&file).unwrap();
        } else {
            std::fs::write(&file, b"").unwrap();
        }
        assert_eq!(code(&run(&repo, &["verify"])), Some(0), "absent={absent}");
        let committed = commit(&repo, "a");
        assert_eq!(
            code(&committed),
            Some(0),
            "absent={absent}: {}",
            text(&committed)
        );
        let moved = run(&repo, &["mv", "d3.txt", "d3-moved.txt"]);
        assert_eq!(code(&moved), Some(0), "absent={absent}: {}", text(&moved));
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// Row `worktree_baseline.rs`: an empty `worktree.baseline` reads as no record. `commit` works, and `branch switch <the current branch>` writes the record.
#[test]
fn an_empty_worktree_record_is_cleared_by_switching_to_the_current_branch() {
    let repo = repository("s3d3-baseline");
    support::ok(&commit(&repo, "a"), "commit");
    let record = repo.join(".prikk/worktree.baseline");
    assert!(std::fs::metadata(&record).unwrap().len() > 0);
    std::fs::write(&record, b"").unwrap();
    assert_eq!(code(&run(&repo, &["verify"])), Some(0));
    let committed = commit(&repo, "b");
    assert_eq!(code(&committed), Some(0), "{}", text(&committed));
    std::fs::write(&record, b"").unwrap();
    let switched = run(&repo, &["branch", "switch", "heads/main"]);
    assert_eq!(code(&switched), Some(0), "{}", text(&switched));
    assert!(
        std::fs::metadata(&record).unwrap().len() > 0,
        "the switch wrote the record"
    );
    let _ = std::fs::remove_dir_all(repo);
}

/// Row `commit_boundary/witness.rs`: an empty or absent `witness` over a queued commit reads as no witness; `verify` passes and the next `commit` writes it.
#[test]
fn an_empty_or_absent_witness_is_written_by_the_next_commit() {
    for absent in [false, true] {
        let repo = repository("s3d3-witness");
        support::ok(&commit(&repo, "a"), "commit");
        let file = active(&repo, "witness");
        assert!(std::fs::metadata(&file).unwrap().len() > 0);
        if absent {
            std::fs::remove_file(&file).unwrap();
        } else {
            std::fs::write(&file, b"").unwrap();
        }
        assert_eq!(code(&run(&repo, &["verify"])), Some(0), "absent={absent}");
        let committed = commit(&repo, "b");
        assert_eq!(
            code(&committed),
            Some(0),
            "absent={absent}: {}",
            text(&committed)
        );
        assert!(
            std::fs::metadata(&file).unwrap().len() > 0,
            "absent={absent}: the commit wrote the witness"
        );
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// Row `doctor/restore_queue_target.rs`: an empty or absent `ref-name` over a queued commit is a queue with no owner. `commit` and `seal` refuse naming the verb, and the
/// verb, run again, gives the queue its ref back.
#[test]
fn an_empty_or_absent_ref_name_is_cleared_by_restore_queue_target() {
    for absent in [false, true] {
        let repo = repository("s3d3-ref-name");
        support::ok(&commit(&repo, "a"), "commit");
        let file = active(&repo, "ref-name");
        if absent {
            std::fs::remove_file(&file).unwrap();
        } else {
            std::fs::write(&file, b"").unwrap();
        }
        let refused = commit(&repo, "b");
        assert_ne!(code(&refused), Some(0), "absent={absent}");
        assert!(
            text(&refused).contains("--restore-queue-target"),
            "absent={absent}: {}",
            text(&refused)
        );
        let restored = run(
            &repo,
            &["doctor", "--restore-queue-target", "--ref", "heads/main"],
        );
        assert_eq!(
            code(&restored),
            Some(0),
            "absent={absent}: {}",
            text(&restored)
        );
        let committed = commit(&repo, "c");
        assert_eq!(
            code(&committed),
            Some(0),
            "absent={absent}: {}",
            text(&committed)
        );
        let sealed = run(&repo, &["seal", "--allow-no-audit"]);
        assert_eq!(code(&sealed), Some(0), "absent={absent}: {}", text(&sealed));
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// Row `branch_switch.rs` (`write_current_branch`): an empty pointer under the switch marker, in a populated repository. `commit` refuses naming the switch, and that
/// switch, run again, completes it.
#[test]
fn an_empty_pointer_under_the_switch_marker_is_cleared_by_the_switch_it_names() {
    let repo = repository("s3d3-pointer");
    support::ok(&commit(&repo, "a"), "commit");
    support::ok(&run(&repo, &["seal", "--allow-no-audit"]), "seal");
    support::ok(&run(&repo, &["branch", "create", "heads/other"]), "create");
    std::fs::write(repo.join(".prikk/current-branch"), b"").unwrap();
    std::fs::write(
        repo.join(".prikk/worktree.marker"),
        b"PRIKK-WORKTREE-DIRTY\ntarget switch heads/other\n",
    )
    .unwrap();
    let refused = commit(&repo, "b");
    assert_ne!(code(&refused), Some(0));
    assert!(
        text(&refused).contains("prikk branch switch heads/other"),
        "{}",
        text(&refused)
    );
    // The refused `commit` wrote its file into the worktree; put the worktree back as the interrupted switch left it.
    let _ = std::fs::remove_file(repo.join("d3.txt"));
    let switched = run(&repo, &["branch", "switch", "heads/other"]);
    assert_eq!(code(&switched), Some(0), "{}", text(&switched));
    assert_eq!(
        std::fs::read(repo.join(".prikk/current-branch")).unwrap(),
        b"heads/other\n"
    );
    let committed = commit(&repo, "c");
    assert_eq!(code(&committed), Some(0), "{}", text(&committed));
    let _ = std::fs::remove_dir_all(repo);
}

/// Row `recovery_log.rs`: the log, empty, absent or with a torn frame at its end, is read as what it holds. `verify` passes, the listing names the torn tail, and the next
/// repair that saves something appends.
#[test]
fn a_torn_absent_or_empty_recovery_log_is_a_working_repository() {
    let repo = repository("s3d3-recovery-log");
    support::ok(&commit(&repo, "a"), "commit");
    let wal = active(&repo, "queue.wal");
    let mut bytes = std::fs::read(&wal).unwrap();
    bytes.extend_from_slice(b"\0torn-tail");
    std::fs::write(&wal, &bytes).unwrap();
    support::ok(&run(&repo, &["doctor", "--repair-tails"]), "repair-tails");
    let log = repo.join(".prikk/recovery/log");
    let whole = std::fs::read(&log).unwrap();
    assert!(!whole.is_empty(), "the repair saved an entry");
    std::fs::write(&log, &whole[..whole.len() - 5]).unwrap();
    assert_eq!(code(&run(&repo, &["verify"])), Some(0), "a torn frame");
    let listed = run(&repo, &["doctor", "--recovery-list"]);
    assert_eq!(code(&listed), Some(0), "{}", text(&listed));
    assert!(text(&listed).contains("a torn tail"), "{}", text(&listed));
    support::ok(&commit(&repo, "b"), "commit over a torn log");
    for state in [&b""[..], b"absent"] {
        if state == b"absent" {
            std::fs::remove_file(&log).unwrap();
        } else {
            std::fs::write(&log, state).unwrap();
        }
        assert_eq!(code(&run(&repo, &["verify"])), Some(0), "{state:?}");
        support::ok(&commit(&repo, &format!("c{state:?}")), "commit");
    }
    let _ = std::fs::remove_dir_all(repo);
}

/// Row `recovery_log/restore.rs` (`Act::Create`): a candidate the restore created and did not write is an empty file the restore itself names, and the restore, run
/// again, writes it whole.
#[test]
fn an_interrupted_restore_of_a_removed_candidate_is_finished_by_running_it_again() {
    let repo = repository("s3d3-restore-create");
    let candidate = repo.join(".prikk/refs/tmp/legacy.candidate");
    std::fs::write(&candidate, b"legacy candidate bytes\n").unwrap();
    let removed = run(&repo, &["doctor", "--remove-ref-candidates"]);
    assert_eq!(code(&removed), Some(0), "{}", text(&removed));
    assert!(!candidate.exists());
    let listed = text(&run(&repo, &["doctor", "--recovery-list"]));
    let id = listed
        .lines()
        .find_map(|line| line.strip_prefix("run "))
        .and_then(|rest| rest.split(':').next())
        .unwrap_or_else(|| panic!("a run id in: {listed}"))
        .to_string();
    // The kill: the restore created the file and did not write it.
    std::fs::write(&candidate, b"").unwrap();
    assert_eq!(code(&run(&repo, &["verify"])), Some(0));
    support::ok(&commit(&repo, "a"), "commit over an empty candidate");
    let restored = run(&repo, &["doctor", "--recovery-restore", &id]);
    assert_eq!(code(&restored), Some(0), "{}", text(&restored));
    assert!(
        text(&restored).contains("interrupted restore leaves a file it created and did not write"),
        "{}",
        text(&restored)
    );
    assert_eq!(
        std::fs::read(&candidate).unwrap(),
        b"legacy candidate bytes\n"
    );
    let _ = std::fs::remove_dir_all(repo);
}

/// Row `archive/import.rs` (`write_journal`): an empty `import/journal` reads as no import in progress. `doctor` says nothing about it, and **the import, run, goes through**
/// (it removes the empty one and creates its own). Run through the binary, so a reader that took the empty journal for damage turns it red.
#[test]
fn an_empty_import_journal_is_no_import_in_progress() {
    let source = repository("s3d3-journal-source");
    support::ok(&commit(&source, "a"), "commit");
    support::ok(&run(&source, &["seal", "--allow-no-audit"]), "seal");
    // Its own directory, so a run that stopped before its cleanup cannot make the next one refuse to overwrite.
    let archive_dir = support::unique_repo("s3d3-journal-archive");
    let archive = archive_dir
        .join("source.prepo")
        .to_str()
        .unwrap()
        .to_string();
    support::ok(&run(&source, &["archive", "export", &archive]), "export");

    let repo = repository("s3d3-journal");
    std::fs::create_dir_all(repo.join(".prikk/import")).unwrap();
    std::fs::write(repo.join(".prikk/import/journal"), b"").unwrap();
    assert_eq!(code(&run(&repo, &["verify"])), Some(0));
    let imported = run(&repo, &["archive", "import", &archive]);
    assert_eq!(code(&imported), Some(0), "{}", text(&imported));
    assert!(
        text(&imported).contains("resumed: false"),
        "{}",
        text(&imported)
    );
    assert_eq!(code(&run(&repo, &["verify"])), Some(0));
    let _ = std::fs::remove_dir_all(archive_dir);
    let _ = std::fs::remove_dir_all(source);
    let _ = std::fs::remove_dir_all(repo);
}

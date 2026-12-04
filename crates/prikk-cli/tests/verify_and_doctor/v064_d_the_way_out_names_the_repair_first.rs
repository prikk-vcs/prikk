//! 0.64.0 D, through the compiled binary: **where nothing is published and the queue is damaged or has lost its owner, the pointer's way out names the repair
//! first, then the switch** -- the general sentence asked for a switch to a branch that exists, and none does. Each repairable state is walked with 3b's own walk, to a
//! working `commit`. Where no repair verb takes the queue the sentence says so, and the verbs are asked here so that it stays true.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use super::v063s2a5_the_trust_anchor::text;
use super::v063s3b_every_named_way_out_works::{
    Made, advice, pointer, repository, run, walk, write_and_commit,
};

const BOTH: [Made; 2] = [Made::ByInit, Made::BySetup];

fn session(repo: &Path, file: &str) -> PathBuf {
    repo.join(".prikk/active/default").join(file)
}

/// A repository with nothing published, one commit queued for each of `files`, to `ref_name` where given. Returns the queue's length after each.
fn queued(tag: &str, made: Made, ref_name: Option<&str>, files: &[&str]) -> (PathBuf, Vec<usize>) {
    let repo = repository(tag, made);
    let mut ends = Vec::new();
    for file in files {
        let extra: Vec<&str> = ref_name
            .into_iter()
            .flat_map(|name| ["--ref", name])
            .collect();
        let out = write_and_commit(&repo, made, file, &extra);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out));
        ends.push(std::fs::read(session(&repo, "queue.wal")).unwrap().len());
    }
    (repo, ends)
}

/// An unfinished record at the queue's end.
fn tear(repo: &Path) {
    let path = session(repo, "queue.wal");
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.extend_from_slice(b"PRIKKtorn");
    std::fs::write(path, bytes).unwrap();
}

/// One byte changed at `at`.
fn damage(repo: &Path, at: usize) {
    let path = session(repo, "queue.wal");
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[at] ^= 0xFF;
    std::fs::write(path, bytes).unwrap();
}

fn lose_the_owner(repo: &Path) {
    std::fs::remove_file(session(repo, "ref-name")).unwrap();
}

fn break_the_pointer(repo: &Path) {
    std::fs::write(pointer(repo), b"").unwrap();
}

#[test]
fn an_unfinished_record_is_repaired_then_switched() {
    for made in BOTH {
        let (repo, _) = queued("v064d-torn", made, None, &["a.txt"]);
        tear(&repo);
        break_the_pointer(&repo);
        let said = walk(
            &repo,
            made,
            &format!("{made:?} torn"),
            &[
                "prikk doctor --repair-wal-tail",
                "prikk branch switch heads/main",
            ],
        );
        assert!(!said.contains("prikk seal"), "{said}");
        let _ = std::fs::remove_dir_all(repo);

        let (repo, _) = queued("v064d-torn-x", made, Some("heads/x"), &["a.txt"]);
        tear(&repo);
        break_the_pointer(&repo);
        walk(
            &repo,
            made,
            &format!("{made:?} torn, heads/x"),
            &[
                "prikk doctor --repair-wal-tail",
                "--ref heads/x",
                "prikk branch switch heads/x",
            ],
        );
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// With no record left after the discard, the switch alone; with records left, their worktree record is behind them, so `seal` comes before the switch.
#[test]
fn a_damaged_commit_is_discarded_then_switched() {
    for made in BOTH {
        let (repo, ends) = queued("v064d-only", made, None, &["a.txt"]);
        damage(&repo, ends[0] / 2);
        break_the_pointer(&repo);
        let said = walk(
            &repo,
            made,
            &format!("{made:?} the only commit"),
            &[
                "prikk doctor --discard-damaged-commits",
                "prikk branch switch heads/main",
            ],
        );
        assert!(!said.contains("prikk seal"), "{said}");
        let _ = std::fs::remove_dir_all(repo);

        let (repo, ends) = queued("v064d-second", made, None, &["a.txt", "b.txt"]);
        damage(&repo, ends[0] + (ends[1] - ends[0]) / 2);
        break_the_pointer(&repo);
        walk(
            &repo,
            made,
            &format!("{made:?} the second commit"),
            &[
                "prikk doctor --discard-damaged-commits",
                "prikk seal",
                "prikk branch switch heads/main",
            ],
        );
        let _ = std::fs::remove_dir_all(repo);

        // The queue emptied: no byte of it is damaged, and a switch alone was the advice, after which `commit` refused.
        let (repo, _) = queued("v064d-emptied", made, None, &["a.txt"]);
        std::fs::write(session(&repo, "queue.wal"), b"").unwrap();
        break_the_pointer(&repo);
        walk(
            &repo,
            made,
            &format!("{made:?} emptied"),
            &[
                "prikk doctor --discard-damaged-commits",
                "prikk branch switch heads/main",
            ],
        );
        let _ = std::fs::remove_dir_all(repo);
    }
}

#[test]
fn a_lost_owner_is_restored_then_switched() {
    for made in BOTH {
        for (name, ref_name) in [("heads/main", None), ("heads/x", Some("heads/x"))] {
            let (repo, _) = queued("v064d-owner", made, ref_name, &["a.txt"]);
            lose_the_owner(&repo);
            break_the_pointer(&repo);
            let restore = format!("prikk doctor --restore-queue-target --ref {name}");
            let switch = format!("prikk branch switch {name}");
            walk(
                &repo,
                made,
                &format!("{made:?} owner lost, {name}"),
                &[&restore, &switch],
            );
            let _ = std::fs::remove_dir_all(repo);
        }
    }
}

/// No repair verb takes these two queues, and the sentence says so instead of naming one. **The verbs are run:** where one comes to take such a queue, this fails and
/// the sentence is out of date.
#[test]
fn where_no_command_repairs_the_queue_the_way_out_says_so() {
    let made = Made::BySetup;
    let (torn, _) = queued("v064d-lost-and-torn", made, None, &["a.txt"]);
    lose_the_owner(&torn);
    tear(&torn);
    let (interior, ends) = queued("v064d-first-of-two", made, None, &["a.txt", "b.txt"]);
    damage(&interior, ends[0] / 2);
    for repo in [torn, interior] {
        break_the_pointer(&repo);
        let said = advice(&repo, made);
        assert!(
            said.contains("no command repairs it in place")
                && said.contains("prikk setup <new-dir>"),
            "{said}"
        );
        assert!(!said.contains("branch switch"), "{said}");
        let before = std::fs::read(session(&repo, "queue.wal")).unwrap();
        for args in [
            &["doctor", "--repair-wal-tail"][..],
            &["doctor", "--repair-tails"],
            &["doctor", "--discard-damaged-commits"],
            &["doctor", "--restore-queue-target", "--ref", "heads/main"],
        ] {
            let out = run(&repo, made, args);
            assert_ne!(out.status.code(), Some(0), "{args:?}: {}", text(&out));
        }
        assert_eq!(std::fs::read(session(&repo, "queue.wal")).unwrap(), before);
        let _ = std::fs::remove_dir_all(repo);
    }
}

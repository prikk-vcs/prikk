//! 0.64.0 D, through the compiled binary: **where nothing is published and the queue is damaged or has lost its owner, the pointer's way out names the repair
//! first, then the switch** -- the general sentence asked for a switch to a branch that exists, and none does. Each repairable state is walked with 3b's own walk, to a
//! working `commit`. Where no repair verb takes the queue the sentence says so, and the verbs are asked here so that it stays true.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use crate::support;
use crate::support::json::parse;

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

/// Every file and directory under `repo`, with each file's bytes.
fn everything(repo: &Path) -> std::collections::BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut seen = std::collections::BTreeMap::new();
    let mut open = vec![repo.to_path_buf()];
    while let Some(dir) = open.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                seen.insert(path.clone(), None);
                open.push(path);
            } else {
                seen.insert(path.clone(), Some(std::fs::read(&path).unwrap()));
            }
        }
    }
    seen
}

/// 0.64.0 D2: a discarded second commit leaves the first one's worktree record behind it, and the self-switch refuses until `seal`. **Over an unusable pointer it used to
/// write the pointer first and then say "(nothing was written)".** It now writes nothing, with the pointer sound or not; the refusal's own commands then work.
#[test]
fn a_refused_switch_to_the_unborn_default_writes_nothing() {
    for made in BOTH {
        for broken in [true, false] {
            let (repo, ends) = queued("v064d2-refused", made, None, &["a.txt", "b.txt"]);
            damage(&repo, ends[0] + (ends[1] - ends[0]) / 2);
            if broken {
                break_the_pointer(&repo);
            }
            let discard = run(&repo, made, &["doctor", "--discard-damaged-commits"]);
            assert_eq!(discard.status.code(), Some(0), "{}", text(&discard));
            let before = everything(&repo);
            let refused = run(&repo, made, &["branch", "switch", "heads/main"]);
            assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
            assert!(
                text(&refused).contains("(nothing was written)"),
                "{}",
                text(&refused)
            );
            assert_eq!(
                everything(&repo),
                before,
                "{made:?}, pointer broken {broken}"
            );
            for args in [
                &["seal", "--allow-no-audit", "--ref", "heads/main"][..],
                &["branch", "switch", "heads/main"],
            ] {
                let out = run(&repo, made, args);
                assert_eq!(out.status.code(), Some(0), "{args:?}: {}", text(&out));
            }
            let out = write_and_commit(&repo, made, "after.txt", &[]);
            assert_eq!(out.status.code(), Some(0), "{}", text(&out));
            let _ = std::fs::remove_dir_all(repo);
        }
    }
}

/// A repository whose queued record at an acknowledged sequence is not the one that was acknowledged; with `published`, a block is sealed first.
fn a_substituted_record(tag: &str, published: bool) -> PathBuf {
    let made = Made::BySetup;
    let (repo, _) = queued(tag, made, None, &["a.txt"]);
    if published {
        let out = run(&repo, made, &["seal", "--allow-no-audit"]);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out));
        let out = write_and_commit(&repo, made, "q.txt", &[]);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    }
    let state = |name: &str| std::fs::read(session(&repo, name)).unwrap();
    let before: Vec<(&str, Vec<u8>)> = ["queue.wal", "witness", "ref-name", "declarations"]
        .into_iter()
        .filter(|name| session(&repo, name).exists())
        .map(|name| (name, state(name)))
        .collect();
    let out = write_and_commit(&repo, made, "b.txt", &[]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let acknowledged = state("witness");
    for (name, bytes) in before {
        std::fs::write(session(&repo, name), bytes).unwrap();
    }
    let out = write_and_commit(&repo, made, "c.txt", &[]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    std::fs::write(session(&repo, "witness"), acknowledged).unwrap();
    repo
}

fn write_files(repo: &std::path::Path, name: &str) {
    std::fs::write(repo.join(name), format!("{name}\n")).unwrap();
}

/// 0.64.0 S2 0c: **where nothing is published, the substituted-record finding says what the pointer's way out says** -- there is no sealed history to restore. Its kind is
/// unchanged and its repair is `manual`. Where something is published it names the sound copy, as before.
#[test]
fn a_substituted_record_names_a_backup_only_where_something_is_published() {
    for published in [false, true] {
        let repo = a_substituted_record("v064s2-0c", published);
        for (args, list, kind) in [
            (&["doctor", "--format", "json"][..], "issues", "code"),
            (&["verify", "--format", "json"], "ways_out", "kind"),
        ] {
            let out = run(&repo, Made::BySetup, args);
            let document = parse(&String::from_utf8_lossy(&out.stdout));
            let entry = document
                .get(list)
                .as_array()
                .iter()
                .find(|entry| {
                    let id = entry.get(kind).as_str();
                    id == "PRIKK-DOCTOR-COMMIT-WITNESS-SUBSTITUTED-RECORD"
                        || id == "substituted-record"
                })
                .unwrap_or_else(|| panic!("no substituted entry: {}", text(&out)));
            let said = entry
                .get(if list == "issues" {
                    "recommendation"
                } else {
                    "message"
                })
                .as_str();
            let action = entry.get("repair").get("action").as_str();
            if published {
                assert!(said.contains("restore a sound copy"), "{list}: {said}");
                assert_eq!(action, "sound-copy", "{list}");
            } else {
                assert!(
                    said.contains("nothing is published: keep this directory")
                        && said.contains("prikk setup <new-dir>")
                        && !said.contains("archive"),
                    "{list}: {said}"
                );
                assert_eq!(action, "manual", "{list}");
            }
        }
        // 0.64.0 Series 2b W: the refusals and the warnings over the same record say the same thing -- "a copy" only where there is one to take.
        write_files(&repo, "x.txt");
        for args in [
            &["commit", "-m", "x"][..],
            &["seal", "--allow-no-audit"],
            &["status"],
            &["verify"],
            &["doctor", "--discard-damaged-commits"],
        ] {
            let out = run(&repo, Made::BySetup, args);
            let said = text(&out);
            if published {
                assert!(said.contains("a copy"), "{args:?}: {said}");
                assert!(!said.contains("nothing is published"), "{args:?}: {said}");
            } else {
                assert!(
                    said.contains("run `prikk setup <new-dir>`, copy your files there"),
                    "{args:?}: {said}"
                );
                assert!(!said.contains("a copy is the way out"), "{args:?}: {said}");
            }
        }
        // And the sentence for a session that is not the default one, over the same bytes copied to one.
        let second = repo.join(".prikk/active/second");
        std::fs::create_dir_all(&second).unwrap();
        for name in ["queue.wal", "witness", "ref-name"] {
            std::fs::copy(session(&repo, name), second.join(name)).unwrap();
        }
        let out = run(&repo, Made::BySetup, &["doctor", "--format", "json"]);
        let document = parse(&String::from_utf8_lossy(&out.stdout));
        let said = document
            .get("issues")
            .as_array()
            .iter()
            .find(|entry| {
                entry.get("code").as_str()
                    == "PRIKK-DOCTOR-ACTIVE-SESSION-COMMIT-WITNESS-SUBSTITUTED-RECORD"
            })
            .unwrap_or_else(|| panic!("no entry for the second session: {}", text(&out)))
            .get("recommendation")
            .as_str();
        assert_eq!(
            said.contains("a copy is the way out"),
            published,
            "{published}: {said}"
        );
        assert_eq!(
            said.contains("run `prikk setup <new-dir>`"),
            !published,
            "{published}: {said}"
        );
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// 0.64.0 D2: the substituted-record state, walked through the no-command sentence to a `commit` that works in the new directory. `prikk setup <new-dir>` is run from the
/// old one, and the keys it holds serve the new one.
#[test]
fn the_no_command_sentence_leads_to_a_commit_in_a_new_directory() {
    let made = Made::BySetup;
    let old = a_substituted_record("v064d2-substituted", false);
    break_the_pointer(&old);
    let said = advice(&old, made);
    assert!(
        said.contains("no command repairs it in place") && said.contains("prikk setup <new-dir>"),
        "{said}"
    );
    assert!(
        text(&run(&old, made, &["doctor"])).contains("COMMIT-WITNESS-SUBSTITUTED-RECORD"),
        "the state this walks"
    );

    let new = support::unique_repo("v064d2-new-directory");
    let setup = run(&old, made, &["setup", new.to_str().unwrap()]);
    assert_eq!(setup.status.code(), Some(0), "{}", text(&setup));
    for name in ["a.txt", "b.txt", "c.txt"] {
        std::fs::copy(old.join(name), new.join(name)).unwrap();
    }
    let home = support::isolated_key_dir(&old);
    let home = home.parent().unwrap();
    let in_new = |args: &[&str]| {
        let out = support::prikk(&new)
            .env("XDG_CONFIG_HOME", home)
            .env("HOME", home)
            .env("APPDATA", home)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}: {}", text(&out));
        text(&out)
    };
    let committed = in_new(&["commit", "-m", "again"]);
    for name in ["a.txt", "b.txt", "c.txt"] {
        assert!(
            committed.contains(&format!("create-file {name}")),
            "{committed}"
        );
    }
    in_new(&["seal", "--allow-no-audit"]);
    in_new(&["verify"]);
    in_new(&["doctor"]);
    let _ = std::fs::remove_dir_all(old);
    let _ = std::fs::remove_dir_all(new);
}

/// 0.64.0 S2 0b: **a second reading of `doctor`, after the discard,** names `seal` before the switch: a commit stays queued, its worktree record is behind it, and the switch
/// alone refuses. Walked to a working `commit`.
#[test]
fn after_a_discard_leaves_a_commit_the_way_out_names_seal_then_switch() {
    for made in BOTH {
        let (repo, ends) = queued("v064s2-0b", made, None, &["a.txt", "b.txt"]);
        damage(&repo, ends[0] + (ends[1] - ends[0]) / 2);
        break_the_pointer(&repo);
        let discard = run(&repo, made, &["doctor", "--discard-damaged-commits"]);
        assert_eq!(discard.status.code(), Some(0), "{}", text(&discard));
        walk(
            &repo,
            made,
            &format!("{made:?} one commit left, behind"),
            &[
                "prikk seal --allow-no-audit --ref heads/main",
                "prikk branch switch heads/main",
            ],
        );
        let _ = std::fs::remove_dir_all(repo);
    }
}

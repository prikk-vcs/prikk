//! 0.69.0 Series 2: **a cut-back import takes its worktree files with it** (`doctor --cancel-import`, and the cut a resumed import makes when it refuses).
//!
//! An `archive import --adopt` onto the current branch publishes the branch, writes its files into the worktree behind a switch marker, and records the
//! worktree's baseline. 0.68.0 cut the ref back and left the files: a branch gone and its files behind, which `commit` then recorded as the user's own
//! (external review 087 §3.2). The cut now removes the files the import wrote that are unchanged since, keeps and names the ones the user changed, keeps
//! the ones that were there before the import (journal version 3), clears the marker it set, and puts the worktree's record back.
//!
//! Real processes, killed with `SIGKILL` at each mutating syscall (`prikk_test_support::ptrace_sweep`, Linux x86_64 only): the table of
//! `0.69.0-series-2-report.md` §2, one run per row, and the whole of it (every state the import's journal can be in).
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;
use prikk_store::MaintainerSigner as _;
use prikk_test_support::ptrace_sweep::{self, When};
use std::path::{Path, PathBuf};
use std::process::Output;

const RECEIVER_KEY_ID: &str = "s2-receiver";
const RECEIVER_SEED: [u8; 32] = [0x2b; 32];
const FILES: [(&str, &[u8]); 3] = [
    ("f0.txt", b"zero\n"),
    ("f1.txt", b"one one\n"),
    ("f2.txt", b"two two two\n"),
];

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn as_receiver(repo: &Path) -> std::process::Command {
    let mut command = support::prikk(repo);
    command.env("PRIKK_MAINTAINER_KEY_ID", RECEIVER_KEY_ID).env(
        "PRIKK_MAINTAINER_SEED_FILE",
        support::seed_file(&support::hex(&RECEIVER_SEED)),
    );
    command
}

fn run(repo: &Path, args: &[&str]) -> Output {
    as_receiver(repo).args(args).output().unwrap()
}

/// A receiver that trusts the sender's key and its own: what `--adopt` needs. Its current branch, heads/main, is unborn.
fn receiver(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    let signer =
        prikk_store::Ed25519MaintainerSigner::from_seed(RECEIVER_KEY_ID, &RECEIVER_SEED).unwrap();
    support::ok(
        &support::prikk(&repo)
            .args([
                "trust",
                "maintainer",
                "add",
                "--key-id",
                RECEIVER_KEY_ID,
                "--public-key",
                &support::hex(&signer.public_key_bytes()),
            ])
            .output()
            .unwrap(),
        "trust the receiver's key",
    );
    repo
}

/// An archive of a sender whose three generations add `f0.txt`, `f1.txt` and `f2.txt`.
fn archive_of_a_sender(tag: &str) -> PathBuf {
    let sender = support::unique_repo(tag);
    support::init(&sender);
    for (name, bytes) in FILES {
        support::generation(&sender, "heads/main", name, bytes, name);
    }
    let archive = std::env::temp_dir().join(format!("s2-{}.parchive", support::unique_suffix()));
    support::ok(
        &support::prikk(&sender)
            .args(["archive", "export"])
            .arg(&archive)
            .output()
            .unwrap(),
        "archive export",
    );
    let _ = std::fs::remove_dir_all(&sender);
    archive
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn import_command(repo: &Path, archive: &Path) -> std::process::Command {
    let mut command = as_receiver(repo);
    command
        .args(["archive", "import"])
        .arg(archive)
        .arg("--adopt");
    command
}

fn lock_files(repo: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "lock") {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(&repo.join(".prikk"), &mut out);
    out
}

/// The import of `archive` into a copy of `base`, killed at its mutating syscall `n`; the dead process's locks cleared.
fn killed_at(base: &Path, archive: &Path, n: u64, tag: &str) -> PathBuf {
    let work = std::env::temp_dir().join(format!("s2-{tag}-{}", support::unique_suffix()));
    copy_tree(base, &work);
    let sink = work.with_extension("trace");
    ptrace_sweep::trace(&import_command(&work, archive), &sink, Some(n), When::Entry).unwrap();
    let _ = std::fs::remove_file(&sink);
    for lock in lock_files(&work) {
        let _ = run(
            &work,
            &["unlock", "--lock", lock.to_str().unwrap(), "--force"],
        );
    }
    work
}

fn mutating_total(base: &Path, archive: &Path) -> u64 {
    let work = std::env::temp_dir().join(format!("s2-dry-{}", support::unique_suffix()));
    copy_tree(base, &work);
    let sink = work.with_extension("trace");
    let total = ptrace_sweep::trace(&import_command(&work, archive), &sink, None, When::Entry)
        .unwrap()
        .mutating
        .len() as u64;
    let _ = std::fs::remove_file(&sink);
    let _ = std::fs::remove_dir_all(&work);
    total
}

#[derive(Debug)]
struct State {
    id: Option<String>,
    files: Vec<String>,
    marker: bool,
    published: bool,
}

fn state(repo: &Path) -> State {
    let doctor = text(&run(repo, &["doctor"]));
    let id = doctor.split("(id ").nth(1).map(|rest| {
        rest.chars()
            .take_while(char::is_ascii_hexdigit)
            .collect::<String>()
    });
    let mut files: Vec<String> = std::fs::read_dir(repo)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name != ".prikk")
        .collect();
    files.sort();
    State {
        id,
        files,
        marker: std::fs::metadata(repo.join(".prikk/worktree.marker")).is_ok_and(|m| m.len() > 0),
        published: text(&run(repo, &["branch", "list"])).lines().any(|line| {
            let mut words = line.trim_start_matches("* ").split_whitespace();
            words.next() == Some("heads/main") && words.next().is_some_and(|id| id.len() == 64)
        }),
    }
}

/// The last ordinal whose kill leaves the import unfinished with `want` true of its state (the one 087 measures is the last that leaves the marker set).
fn find(
    base: &Path,
    archive: &Path,
    total: u64,
    want: impl Fn(&State) -> bool,
) -> (PathBuf, State) {
    for n in (1..=total).rev() {
        let work = killed_at(base, archive, n, "find");
        let st = state(&work);
        if st.id.is_some() && want(&st) {
            return (work, st);
        }
        let _ = std::fs::remove_dir_all(&work);
    }
    panic!("no kill point leaves the wanted state");
}

fn the_marker_is_set_and_the_files_are_written(st: &State) -> bool {
    st.marker && st.published && st.files.len() == 3
}

fn sound_and_empty(repo: &Path, what: &str) {
    let st = state(repo);
    assert!(!st.published, "{what}: heads/main is still published");
    assert!(!st.marker, "{what}: the switch marker is still set");
    assert!(st.id.is_none(), "{what}: an import is still unfinished");
    assert_eq!(
        run(repo, &["verify"]).status.code(),
        Some(0),
        "{what}: verify"
    );
    assert_eq!(
        run(repo, &["doctor"]).status.code(),
        Some(0),
        "{what}: doctor"
    );
}

#[test]
fn at_every_state_a_cancel_ends_with_nothing_left_and_the_honest_import_again_ends_sound() {
    let archive = archive_of_a_sender("s2-every-sender");
    let base = receiver("s2-every-base");
    let total = mutating_total(&base, &archive);
    let (mut unfinished, mut with_files_behind) = (0, 0);
    for n in 1..=total {
        let work = killed_at(&base, &archive, n, "every");
        let before = state(&work);
        let Some(id) = before.id.clone() else {
            let _ = std::fs::remove_dir_all(&work);
            continue;
        };
        unfinished += 1;
        with_files_behind += usize::from(before.published && !before.files.is_empty());
        // A cancel after something built the lifecycle cache (`worktree-status` does) is the F-C row.
        let _ = run(&work, &["worktree-status"]);
        let cancelled = run(&work, &["doctor", "--cancel-import", &id]);
        assert!(cancelled.status.success(), "kill {n}: {}", text(&cancelled));
        let after = state(&work);
        assert!(
            after.files.is_empty(),
            "kill {n}: the import's files are left behind a cancelled import: {:?} ({before:?})",
            after.files
        );
        sound_and_empty(&work, &format!("kill {n}"));
        if n % 4 == 0 {
            // The way on named, run: the honest import again, over the cancelled repository.
            let again = import_command(&work, &archive).output().unwrap();
            assert!(again.status.success(), "kill {n}: {}", text(&again));
            let st = state(&work);
            assert!(
                st.published && st.files.len() == 3 && !st.marker,
                "kill {n}: {st:?}"
            );
            assert_eq!(run(&work, &["verify"]).status.code(), Some(0), "kill {n}");
        }
        let _ = std::fs::remove_dir_all(&work);
    }
    eprintln!(
        "S2 every state: {total} kills, {unfinished} leave a journal, {with_files_behind} of them with a published branch and files"
    );
    assert!(
        unfinished > 90 && with_files_behind > 20,
        "{unfinished} {with_files_behind}"
    );
}

#[test]
fn the_honest_file_gone_row_cancel_removes_the_files_and_says_so() {
    let archive = archive_of_a_sender("s2-hf-sender");
    let base = receiver("s2-hf-base");
    let total = mutating_total(&base, &archive);
    let (work, st) = find(
        &base,
        &archive,
        total,
        the_marker_is_set_and_the_files_are_written,
    );
    let id = st.id.clone().unwrap();
    let doctor = text(&run(&work, &["doctor"]));
    assert!(
        doctor.contains("it has published heads/main and written 3 file(s) into the worktree, and has not reached its commit point"),
        "{doctor}"
    );
    assert!(!doctor.contains("landed no ref"), "{doctor}");
    assert!(
        doctor.contains(&format!("prikk doctor --cancel-import {id}")),
        "{doctor}"
    );
    let held = std::fs::read(&archive).unwrap();
    std::fs::remove_file(&archive).unwrap();
    let import = import_command(&work, &archive).output().unwrap();
    assert!(
        !import.status.success(),
        "the import of a file that is gone"
    );
    // The plan lists what the cancel will do and writes nothing.
    let plan = text(&run(
        &work,
        &["doctor", "--cancel-import", &id, "--plan-only"],
    ));
    assert!(
        plan.contains("would be removed: f0.txt, f1.txt, f2.txt"),
        "{plan}"
    );
    assert!(state(&work).published, "plan-only wrote");
    let said = text(&run(&work, &["doctor", "--cancel-import", &id]));
    assert!(
        said.contains("ref heads/main: published by this import, unpublished"),
        "{said}"
    );
    assert!(
        said.contains(
            "3 file(s) the import wrote, unchanged since, removed: f0.txt, f1.txt, f2.txt"
        ),
        "{said}"
    );
    assert!(
        said.contains("the switch marker the import set was cleared, and the worktree's record put back, to the branch's state before the import"),
        "{said}"
    );
    assert!(!said.contains("untouched"), "{said}");
    sound_and_empty(&work, "after the cancel");
    // And nothing is left that `commit` could take for the user's own work.
    let commit = run(&work, &["commit", "--from-worktree", "-m", "mine"]);
    assert!(!commit.status.success(), "{}", text(&commit));
    // The way on from here: the archive again, from its source.
    std::fs::write(&archive, held).unwrap();
    let again = import_command(&work, &archive).output().unwrap();
    assert!(again.status.success(), "{}", text(&again));
    assert_eq!(state(&work).files.len(), 3);
    assert_eq!(run(&work, &["verify"]).status.code(), Some(0));
}

#[test]
fn the_edited_file_row_cancel_keeps_it_and_names_it_and_a_resumed_refusal_does_not_cut() {
    let archive = archive_of_a_sender("s2-ue-sender");
    let base = receiver("s2-ue-base");
    let total = mutating_total(&base, &archive);
    let (work, st) = find(
        &base,
        &archive,
        total,
        the_marker_is_set_and_the_files_are_written,
    );
    let id = st.id.clone().unwrap();
    std::fs::write(work.join("f1.txt"), b"one one\nmine\n").unwrap();
    // The resumed import that refuses (the worktree is not clean against the branch it would finish) does not cut: the journal stays, and its words
    // name both ways on.
    let refused = import_command(&work, &archive).output().unwrap();
    let said = text(&refused);
    assert!(!refused.status.success(), "{said}");
    assert!(
        said.contains("the import was not cut back, and it is still unfinished"),
        "{said}"
    );
    assert!(
        said.contains("f1.txt was changed since the import wrote it"),
        "{said}"
    );
    assert!(!said.contains("nothing was kept"), "{said}");
    assert!(
        said.contains(&format!("prikk doctor --cancel-import {id}")),
        "{said}"
    );
    assert!(state(&work).id.is_some(), "the journal must stay");
    assert!(state(&work).published, "the ref must stay");
    // Way on 1, run: the file restored, the same import again.
    let way_one = std::env::temp_dir().join(format!("s2-ue-way-{}", support::unique_suffix()));
    copy_tree(&work, &way_one);
    std::fs::write(way_one.join("f1.txt"), b"one one\n").unwrap();
    let again = import_command(&way_one, &archive).output().unwrap();
    assert!(again.status.success(), "{}", text(&again));
    assert_eq!(run(&way_one, &["verify"]).status.code(), Some(0));
    // Way on 2, run: the cancel keeps f1.txt, removes the other two, and says so.
    let cancelled = text(&run(&work, &["doctor", "--cancel-import", &id]));
    assert!(
        cancelled.contains("2 file(s) the import wrote, unchanged since, removed: f0.txt, f2.txt"),
        "{cancelled}"
    );
    assert!(
        cancelled.contains("kept f1.txt (changed since the import wrote it; it is untracked now"),
        "{cancelled}"
    );
    assert_eq!(state(&work).files, vec!["f1.txt".to_string()]);
    sound_and_empty(&work, "after the cancel");
    let status = text(&run(&work, &["worktree-status"]));
    assert!(status.contains("untracked files: 1"), "{status}");
    // It is the user's own file now, and committing it commits only that one.
    support::ok(
        &support::prikk(&work)
            .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
            .env(
                "PRIKK_AUTHOR_SEED_FILE",
                support::seed_file(support::AUTHOR_SEED_HEX),
            )
            .args(["commit", "--from-worktree", "-m", "mine"])
            .output()
            .unwrap(),
        "commit f1",
    );
    support::ok(&support::seal(&work, "heads/main"), "seal");
    let tree = text(&run(&work, &["tree"]));
    assert!(
        tree.contains("f1.txt") && !tree.contains("f0.txt") && !tree.contains("f2.txt"),
        "{tree}"
    );
}

#[test]
fn a_file_that_was_there_before_the_import_is_kept() {
    let archive = archive_of_a_sender("s2-before-sender");
    let base = receiver("s2-before-base");
    // The user's own copy of f0.txt, byte-equal to the archive's: the import accepts it (it is "unchanged"), and does not write it.
    std::fs::write(base.join("f0.txt"), FILES[0].1).unwrap();
    let total = mutating_total(&base, &archive);
    let (work, st) = find(
        &base,
        &archive,
        total,
        the_marker_is_set_and_the_files_are_written,
    );
    let id = st.id.clone().unwrap();
    let said = text(&run(&work, &["doctor", "--cancel-import", &id]));
    assert!(
        said.contains("2 file(s) the import wrote, unchanged since, removed: f1.txt, f2.txt"),
        "{said}"
    );
    assert!(
        said.contains("kept f0.txt (there before the import, with the same bytes)"),
        "{said}"
    );
    assert_eq!(state(&work).files, vec!["f0.txt".to_string()]);
    assert_eq!(std::fs::read(work.join("f0.txt")).unwrap(), FILES[0].1);
    let st = state(&work);
    assert!(!st.published && !st.marker && st.id.is_none());
    assert_eq!(run(&work, &["verify"]).status.code(), Some(0));
}

/// Rewrites the journal as an older prikk wrote it (`version`, with no list of the files that were there before), or as a newer one would.
fn rewrite_journal(repo: &Path, version: u16) {
    let path = repo.join(".prikk/import/journal");
    let bytes = std::fs::read(&path).unwrap();
    let mut body = bytes[..bytes.len() - 32].to_vec();
    if version < 3 {
        // The version-3 tail is a u32 count and the paths; with none present it is four zero bytes.
        assert_eq!(
            &body[body.len() - 4..],
            &[0, 0, 0, 0],
            "a journal with paths in it"
        );
        body.truncate(body.len() - 4);
    }
    body[8..10].copy_from_slice(&version.to_be_bytes());
    let checksum = prikk_hash::sha256(&body);
    body.extend_from_slice(&checksum);
    std::fs::write(path, body).unwrap();
}

#[test]
fn a_journal_an_older_prikk_wrote_cannot_say_what_was_there_before_and_a_newer_one_is_named() {
    let archive = archive_of_a_sender("s2-v2-sender");
    let base = receiver("s2-v2-base");
    let total = mutating_total(&base, &archive);
    let (work, st) = find(
        &base,
        &archive,
        total,
        the_marker_is_set_and_the_files_are_written,
    );
    let id = st.id.clone().unwrap();
    let newer = std::env::temp_dir().join(format!("s2-v4-{}", support::unique_suffix()));
    copy_tree(&work, &newer);
    rewrite_journal(&newer, 4);
    let refused = text(&run(&newer, &["doctor", "--cancel-import", &id]));
    assert!(
        refused.contains(
            "was written by a newer prikk; finish or cancel it with that prikk, or upgrade"
        ),
        "{refused}"
    );
    assert!(!refused.contains("knows how to read"), "{refused}");
    rewrite_journal(&work, 2);
    let said = text(&run(&work, &["doctor", "--cancel-import", &id]));
    assert!(
        said.contains(
            "3 file(s) the import wrote, unchanged since, removed: f0.txt, f1.txt, f2.txt"
        ),
        "{said}"
    );
    assert!(said.contains("this import's journal is from an older prikk and cannot say which files were there before it, so any of these may have been"), "{said}");
    sound_and_empty(&work, "after the cancel of a version-2 journal");
}

#[test]
fn a_resumed_import_that_refuses_never_leaves_files_behind_a_cut_branch() {
    // The second run is held before stage 3; one bit of the archive is changed under it, at offsets spread through the file; then it goes on.
    // At every offset it completes, or refuses and cuts back **with** the files, or refuses and does not cut: never a branch gone with files left.
    let archive = archive_of_a_sender("s2-resume-sender");
    let original = std::fs::read(&archive).unwrap();
    let base = receiver("s2-resume-base");
    let total = mutating_total(&base, &archive);
    let (killed, st) = find(
        &base,
        &archive,
        total,
        the_marker_is_set_and_the_files_are_written,
    );
    let id = st.id.clone().unwrap();
    let step = (original.len() / 25).max(1);
    let (mut completed, mut cut, mut kept) = (0, 0, 0);
    for offset in (0..original.len()).step_by(step) {
        let work = std::env::temp_dir().join(format!("s2-resume-{}", support::unique_suffix()));
        copy_tree(&killed, &work);
        std::fs::write(&archive, &original).unwrap();
        let go = std::env::temp_dir().join(format!("s2-go-{}", support::unique_suffix()));
        let mut waiting = go.clone().into_os_string();
        waiting.push(".waiting");
        let waiting = PathBuf::from(waiting);
        let mut command = import_command(&work, &archive);
        command.env("PRIKK_TEST_PAUSE_BEFORE_ARCHIVE_STAGE_3", &go);
        let child = command
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !waiting.exists() {
            assert!(
                std::time::Instant::now() < deadline,
                "never reached stage 3"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let mut changed = original.clone();
        changed[offset] ^= 1;
        std::fs::write(&archive, &changed).unwrap();
        std::fs::write(&go, b"go").unwrap();
        let output = child.wait_with_output().unwrap();
        let said = text(&output);
        let after = state(&work);
        assert!(
            !(after.id.is_none() && !after.published && !after.files.is_empty()),
            "offset {offset}: the branch is gone and its files are left: {after:?}: {said}"
        );
        if output.status.success() {
            completed += 1;
        } else if after.id.is_some() {
            kept += 1;
            assert!(
                after.published && after.files.len() == 3,
                "offset {offset}: {after:?}"
            );
            assert!(
                said.contains("not cut back")
                    || said.contains("cutting the import back failed")
                    || !said.contains("cut back"),
                "{said}"
            );
            // Both named ways on are runnable: the cancel.
            let cancelled = run(&work, &["doctor", "--cancel-import", &id]);
            assert!(cancelled.status.success(), "{}", text(&cancelled));
            sound_and_empty(&work, &format!("offset {offset}, after the cancel"));
        } else {
            cut += 1;
            assert!(
                after.files.is_empty() && !after.marker,
                "offset {offset}: {after:?}: {said}"
            );
            assert_eq!(
                run(&work, &["verify"]).status.code(),
                Some(0),
                "offset {offset}"
            );
        }
        let _ = std::fs::remove_dir_all(&work);
    }
    std::fs::write(&archive, &original).unwrap();
    eprintln!(
        "S2 resumed refusals: {completed} completed, {cut} cut back with their files, {kept} not cut"
    );
}

fn branch_names(repo: &Path) -> Vec<String> {
    text(&run(repo, &["branch", "list", "--all"]))
        .lines()
        .filter_map(|line| line.trim_start_matches("* ").split_whitespace().next())
        .filter(|name| name.contains("heads/"))
        .map(str::to_string)
        .collect()
}

/// 0.69.0 Series 2 B2 (F-A): the way on a refusal and `doctor` both name, *run the same import again*, works from **every** state the import can be
/// left in, kills of the ref's own chain included: the resume takes a ref at a state of its own chain as its own and publishes the rest, and finishes a
/// pointer that leads the log. Before it, a ref at a prefix of the chain made the resume land the whole history as `remotes/heads/main`.
#[test]
fn at_every_state_the_honest_import_again_ends_sound_with_the_branch_and_no_remote_copy() {
    let archive = archive_of_a_sender("s2-again-sender");
    let base = receiver("s2-again-base");
    let total = mutating_total(&base, &archive);
    let (mut unfinished, mut at_a_prefix) = (0, 0);
    for n in 1..=total {
        let work = killed_at(&base, &archive, n, "again");
        let before = state(&work);
        if before.id.is_none() {
            let _ = std::fs::remove_dir_all(&work);
            continue;
        }
        unfinished += 1;
        at_a_prefix += usize::from(before.published && before.files.is_empty());
        let again = import_command(&work, &archive).output().unwrap();
        assert!(again.status.success(), "kill {n}: {}", text(&again));
        let st = state(&work);
        assert!(
            st.published && !st.marker && st.id.is_none() && st.files.len() == 3,
            "kill {n}: {st:?} ({before:?})"
        );
        assert_eq!(
            branch_names(&work),
            vec!["heads/main".to_string()],
            "kill {n}: the history must be the local branch, with no copy under remotes/"
        );
        assert_eq!(
            run(&work, &["verify"]).status.code(),
            Some(0),
            "kill {n}: verify"
        );
        let doctor = text(&run(&work, &["doctor"]));
        assert!(
            doctor
                .lines()
                .all(|line| !line.starts_with("error") && !line.starts_with("warning")),
            "kill {n}: a resume that ends with exit 0 leaves a warning: {doctor}"
        );
        let _ = std::fs::remove_dir_all(&work);
    }
    eprintln!(
        "S2 B2 every state: {unfinished} unfinished, {at_a_prefix} with the ref published and no file written"
    );
    assert!(
        unfinished > 90 && at_a_prefix > 10,
        "{unfinished} {at_a_prefix}"
    );
}

/// 0.69.0 Series 2 B2, the race: `doctor --cancel-import` runs to its end in the window between a resumed import's first read of the journal and its
/// locks. The import goes on with a journal that is empty now, over containers that were cut: before, it published and wrote as if the journal were
/// there (and a kill then left an import nothing could name); now it reads the journal again under the locks and refuses, having written nothing.
/// Criteria, written before the run: at every state, (1) the import refuses and says the journal changed; (2) nothing of the import is left (no branch,
/// no file of it, no marker, no journal); (3) `verify` exits `0`; (4) the import run again finishes sound. A file the user changed is kept by the
/// cancel and still there at the end.
#[test]
fn a_cancel_that_runs_to_its_end_beside_a_resumed_import_leaves_nothing_the_import_goes_on_with() {
    let archive = archive_of_a_sender("s2-race-sender");
    let base = receiver("s2-race-base");
    let total = mutating_total(&base, &archive);
    let (mut raced, mut kept_edits) = (0, 0);
    for n in (1..=total).filter(|n| n % 3 == 0 || *n > total - 70) {
        let work = killed_at(&base, &archive, n, "race");
        let before = state(&work);
        let Some(id) = before.id.clone() else {
            let _ = std::fs::remove_dir_all(&work);
            continue;
        };
        let edited = n % 2 == 0 && work.join("f1.txt").exists();
        if edited {
            std::fs::write(work.join("f1.txt"), b"one one\nmine\n").unwrap();
        }
        let go = std::env::temp_dir().join(format!("s2-race-go-{}", support::unique_suffix()));
        let mut waiting = go.clone().into_os_string();
        waiting.push(".waiting");
        let waiting = PathBuf::from(waiting);
        let mut command = import_command(&work, &archive);
        command.env("PRIKK_TEST_PAUSE_AFTER_ARCHIVE_JOURNAL_READ", &go);
        let child = command
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !waiting.exists() {
            assert!(
                std::time::Instant::now() < deadline,
                "kill {n}: never reached the journal read"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let cancelled = run(&work, &["doctor", "--cancel-import", &id]);
        assert!(cancelled.status.success(), "kill {n}: {}", text(&cancelled));
        std::fs::write(&go, b"go").unwrap();
        let output = child.wait_with_output().unwrap();
        let said = text(&output);
        assert!(
            !output.status.success(),
            "kill {n}: the import went on over a journal a cancel emptied: {said}"
        );
        assert!(
            said.contains("the import journal changed while this import was starting"),
            "kill {n}: {said}"
        );
        let after = state(&work);
        assert!(
            !after.published && !after.marker && after.id.is_none(),
            "kill {n}: {after:?}"
        );
        let want: Vec<String> = if edited {
            vec!["f1.txt".to_string()]
        } else {
            Vec::new()
        };
        assert_eq!(after.files, want, "kill {n}");
        assert_eq!(
            run(&work, &["verify"]).status.code(),
            Some(0),
            "kill {n}: verify"
        );
        if edited {
            kept_edits += 1;
            std::fs::write(work.join("f1.txt"), FILES[1].1).unwrap();
        }
        let again = import_command(&work, &archive).output().unwrap();
        assert!(again.status.success(), "kill {n}: {}", text(&again));
        assert_eq!(
            run(&work, &["verify"]).status.code(),
            Some(0),
            "kill {n}: verify after the import again"
        );
        raced += 1;
        let _ = std::fs::remove_dir_all(&work);
    }
    eprintln!("S2 B2 race: {raced} states, {kept_edits} with an edited file kept");
    assert!(raced > 30 && kept_edits > 3, "{raced} {kept_edits}");
}

/// The HF row (the archive file is gone) and the UE row (a file edited since), each **with** a file that was there before the import, byte-equal to
/// the archive's: the cancel keeps it in both, removes the other unchanged files, and keeps and names the edited one.
#[test]
fn the_honest_file_gone_and_edited_file_rows_with_a_file_that_was_there_before() {
    let archive = archive_of_a_sender("s2-hfue-sender");
    let base = receiver("s2-hfue-base");
    std::fs::write(base.join("f0.txt"), FILES[0].1).unwrap();
    let total = mutating_total(&base, &archive);
    let (work, st) = find(
        &base,
        &archive,
        total,
        the_marker_is_set_and_the_files_are_written,
    );
    let id = st.id.clone().unwrap();
    let edited = std::env::temp_dir().join(format!("s2-hfue-ue-{}", support::unique_suffix()));
    copy_tree(&work, &edited);
    // HF with: the archive is gone, nothing edited.
    std::fs::remove_file(&archive).unwrap();
    let said = text(&run(&work, &["doctor", "--cancel-import", &id]));
    assert!(
        said.contains("2 file(s) the import wrote, unchanged since, removed: f1.txt, f2.txt"),
        "{said}"
    );
    assert!(
        said.contains("kept f0.txt (there before the import, with the same bytes)"),
        "{said}"
    );
    assert_eq!(state(&work).files, vec!["f0.txt".to_string()]);
    sound_and_empty(&work, "HF with a file before");
    // UE with: f1.txt edited, f0.txt there before.
    std::fs::write(edited.join("f1.txt"), b"one one\nmine\n").unwrap();
    let said = text(&run(&edited, &["doctor", "--cancel-import", &id]));
    assert!(
        said.contains("1 file(s) the import wrote, unchanged since, removed: f2.txt"),
        "{said}"
    );
    assert!(
        said.contains("kept f0.txt (there before the import, with the same bytes)"),
        "{said}"
    );
    assert!(
        said.contains("kept f1.txt (changed since the import wrote it"),
        "{said}"
    );
    assert_eq!(
        state(&edited).files,
        vec!["f0.txt".to_string(), "f1.txt".to_string()]
    );
    sound_and_empty(&edited, "UE with a file before");
    assert_eq!(
        std::fs::read(edited.join("f1.txt")).unwrap(),
        b"one one\nmine\n"
    );
}

/// 0.69.0 Series 3 Part 0: a cancel removes files, not directories, and says so on its last line where it leaves some it may have created.
#[test]
fn a_cancel_says_on_its_last_line_which_empty_directories_it_leaves() {
    let sender = support::unique_repo("s2-dirs-sender");
    support::init(&sender);
    std::fs::create_dir_all(sender.join("a/b")).unwrap();
    support::generation(&sender, "heads/main", "a/b/deep.txt", b"deep\n", "deep");
    support::generation(&sender, "heads/main", "a/side.txt", b"side\n", "side");
    support::generation(&sender, "heads/main", "top.txt", b"top\n", "top");
    let archive =
        std::env::temp_dir().join(format!("s2-dirs-{}.parchive", support::unique_suffix()));
    support::ok(
        &support::prikk(&sender)
            .args(["archive", "export"])
            .arg(&archive)
            .output()
            .unwrap(),
        "archive export",
    );
    let base = receiver("s2-dirs-base");
    let total = mutating_total(&base, &archive);
    let (work, st) = find(&base, &archive, total, |st| {
        st.marker && st.published && st.files.len() == 2
    });
    let id = st.id.clone().unwrap();
    assert!(work.join("a/b/deep.txt").exists() && work.join("top.txt").exists());
    let plan = text(&run(
        &work,
        &["doctor", "--cancel-import", &id, "--plan-only"],
    ));
    assert!(
        plan.trim_end().ends_with("would leave 2 empty directories the import may have created (it removes files, not directories): a, a/b"),
        "{plan}"
    );
    let said = text(&run(&work, &["doctor", "--cancel-import", &id]));
    assert!(
        said.trim_end().ends_with("left 2 empty directories the import may have created (it removes files, not directories): a, a/b"),
        "{said}"
    );
    assert!(work.join("a/b").is_dir() && !work.join("top.txt").exists());
    assert_eq!(run(&work, &["verify"]).status.code(), Some(0));
}

/// 0.69.0 Series 3 Part B ruling 1: a cancel removes the stale temporary of a killed cache write under `.prikk`, by the judgement a resume and `doctor --remove-stale-temps`
/// use: a writer judged **gone** only. A live writer's temporary and one whose writer cannot be judged (an old-style name) are kept; `--plan-only` says what it would remove and
/// removes nothing. Planted in a state the import left (a kill after the files), so the temporary is the one such a kill leaves.
#[test]
fn a_cancel_removes_the_stale_cache_temporary_of_a_gone_writer_and_keeps_the_rest() {
    let sender = support::unique_repo("s3-cancel-temp-sender");
    support::init(&sender);
    support::generation(&sender, "heads/main", "a.txt", b"one\n", "one");
    support::generation(&sender, "heads/main", "top.txt", b"top\n", "top");
    let archive = std::env::temp_dir().join(format!(
        "s3-cancel-temp-{}.parchive",
        support::unique_suffix()
    ));
    support::ok(
        &support::prikk(&sender)
            .args(["archive", "export"])
            .arg(&archive)
            .output()
            .unwrap(),
        "archive export",
    );
    let base = receiver("s3-cancel-temp-base");
    let total = mutating_total(&base, &archive);
    let (work, st) = find(&base, &archive, total, |st| {
        st.marker && st.published && !st.files.is_empty()
    });
    let id = st.id.clone().unwrap();

    let token = prikk_store::writer_token_for_test_support().expect("this machine has an identity");
    let mut gone_child = std::process::Command::new(env!("CARGO_BIN_EXE_prikk"))
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let gone = gone_child.id();
    gone_child.wait().unwrap();
    let mut live = std::process::Command::new("sleep")
        .arg("60")
        .spawn()
        .unwrap();
    let random = "0123456789abcdef0123456789abcdef";
    let cache = work.join(".prikk").join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    let stale = cache.join(format!("commit-index.v1.tmp.{gone}.{token}.{random}"));
    let alive = cache.join(format!(
        "replay-verified-blocks.v1.tmp.{}.{token}.{random}",
        live.id()
    ));
    let old_style = cache.join(format!("lifecycle-state.v1.tmp.{gone}.{random}"));
    for path in [&stale, &alive, &old_style] {
        std::fs::write(path, b"a copy written beside its destination\n").unwrap();
    }

    let plan = text(&run(
        &work,
        &["doctor", "--cancel-import", &id, "--plan-only"],
    ));
    assert!(
        plan.contains("1 stale temporary file(s) of a killed write in .prikk")
            && plan.contains("would be removed"),
        "{plan}"
    );
    assert!(stale.exists(), "--plan-only removed it");
    let said = text(&run(&work, &["doctor", "--cancel-import", &id]));
    assert!(
        said.contains("1 stale temporary file(s) of a killed write in .prikk")
            && said.contains("removed\n"),
        "{said}"
    );
    assert!(!stale.exists(), "the gone writer's temporary is left");
    assert!(alive.exists(), "a live writer's temporary was removed");
    assert!(
        old_style.exists(),
        "a temporary whose writer cannot be judged was removed"
    );
    live.kill().unwrap();
    live.wait().unwrap();
}

/// 0.69.0 fix 3 (the external architect's reply 090, §5.3): **while an import is unfinished, no sentence sends the reader to `branch switch`, and none loops.** With a file changed after the kill,
/// the import again refused with *run `prikk branch switch heads/main` to finish it*, and `branch switch` refused with *run the same import again (it resumes)*. The refusals now name the ways that
/// work, and each is walked to its end here: the file put back and the import again; `doctor --cancel-import` (keeps the changed file and names it); the file moved aside and the import again
/// (it cuts the import back and exits 1, and the run after it imports).
#[test]
fn a_changed_file_in_the_way_of_a_resumed_import_names_ways_that_work_and_none_loops() {
    let archive = archive_of_a_sender("fix3-cm-sender");
    let base = receiver("fix3-cm-base");
    let total = mutating_total(&base, &archive);
    let (work, st) = find(
        &base,
        &archive,
        total,
        the_marker_is_set_and_the_files_are_written,
    );
    let id = st.id.clone().unwrap();
    std::fs::write(work.join("f1.txt"), b"one one\nmine\n").unwrap();

    // The two refusals, in the state: neither names `branch switch` as the way on, neither names the other as the way.
    let again = import_command(&work, &archive).output().unwrap();
    let said = text(&again);
    assert_eq!(again.status.code(), Some(1), "{said}");
    assert!(
        said.contains("an archive import did not finish")
            && said.contains(
                "; nothing was written, and `prikk branch switch` refuses while it is unfinished."
            ),
        "{said}"
    );
    // (nothing was written) is said once, about this refused command, and not at the end of the last way.
    assert_eq!(said.matches("nothing was written").count(), 1, "{said}");
    assert!(
        said.contains("and is followed by a run that imports;")
            && !said.contains("a run that imports (nothing was written)"),
        "{said}"
    );
    assert!(
        !said.contains("run `prikk branch switch heads/main` to finish it"),
        "{said}"
    );
    // 0.70.0 Series 5a: **each way is named once** (the cut-back's tail used to name the cancel and *put each file back* again, after the worktree sentence had).
    for (what, phrase) in [
        ("the cancel", "prikk doctor --cancel-import"),
        ("put the files back", "put each back as the import wrote it"),
        (
            "put the files back (the tail's wording)",
            "put each changed file back",
        ),
        ("the resume", "(it resumes)"),
        ("move aside", "move the changed files aside"),
        ("the cut-back run", "which cuts the import back"),
    ] {
        let wanted = usize::from(phrase != "put each changed file back");
        assert_eq!(said.matches(phrase).count(), wanted, "{what}: {said}");
    }
    assert!(
        said.contains("the import was not cut back, and it is still unfinished: f1.txt was changed since the import wrote it"),
        "the tail says why the cut was not made: {said}"
    );
    let switch = run(&work, &["branch", "switch", "heads/main"]);
    let switch_said = text(&switch);
    assert_eq!(switch.status.code(), Some(1), "{switch_said}");
    assert!(
        switch_said
            .contains("where a file it wrote has been changed it refuses and names what to do")
            && switch_said.contains(&format!("prikk doctor --cancel-import {id}")),
        "{switch_said}"
    );
    assert!(state(&work).id.is_some(), "the journal stays");

    // Way 1: the file put back as the import wrote it, the same import again: it resumes and ends sound.
    let one = std::env::temp_dir().join(format!("fix3-cm-one-{}", support::unique_suffix()));
    copy_tree(&work, &one);
    std::fs::write(one.join("f1.txt"), b"one one\n").unwrap();
    let resumed = import_command(&one, &archive).output().unwrap();
    assert_eq!(resumed.status.code(), Some(0), "{}", text(&resumed));
    assert_eq!(run(&one, &["verify"]).status.code(), Some(0));
    assert!(state(&one).id.is_none());

    // Way 2: the cancel keeps the changed file and names it.
    let two = std::env::temp_dir().join(format!("fix3-cm-two-{}", support::unique_suffix()));
    copy_tree(&work, &two);
    // The command as the refusal gives it: `prikk doctor --cancel-import <id>`.
    let given = said
        .split("`prikk doctor ")
        .nth(1)
        .and_then(|rest| rest.split('`').next())
        .unwrap_or_else(|| panic!("the refusal names the cancel: {said}"));
    let cancel_args: Vec<&str> = given.split_whitespace().collect();
    assert_eq!(cancel_args, ["--cancel-import", id.as_str()], "{said}");
    let mut doctor_args = vec!["doctor"];
    doctor_args.extend(cancel_args);
    let cancelled = text(&run(&two, &doctor_args));
    assert!(
        cancelled.contains("kept f1.txt (changed since the import wrote it"),
        "{cancelled}"
    );
    sound_and_empty(&two, "after the cancel");
    assert_eq!(state(&two).files, vec!["f1.txt".to_string()]);

    // Way 3: the changed file moved aside, the same import again: it cuts the import back (exit 1, nothing kept), and the run after it imports.
    let three = std::env::temp_dir().join(format!("fix3-cm-three-{}", support::unique_suffix()));
    copy_tree(&work, &three);
    std::fs::rename(three.join("f1.txt"), three.join("f1.mine")).unwrap();
    let cut = import_command(&three, &archive).output().unwrap();
    let cut_said = text(&cut);
    assert_eq!(cut.status.code(), Some(1), "{cut_said}");
    assert!(
        cut_said.contains("the import was then cut back: nothing of it was kept")
            && cut_said.contains("there is nothing to resume"),
        "{cut_said}"
    );
    assert!(
        state(&three).id.is_none() && !state(&three).published,
        "cut back"
    );
    let imports = import_command(&three, &archive).output().unwrap();
    assert_eq!(imports.status.code(), Some(0), "{}", text(&imports));
    assert_eq!(run(&three, &["verify"]).status.code(), Some(0));
    assert_eq!(
        std::fs::read(three.join("f1.mine")).unwrap(),
        b"one one\nmine\n"
    );
}

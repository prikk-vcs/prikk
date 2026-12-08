//! 0.66.0 Series 3 (R): `cat` and `tree` read a point by the lazy replay -- the anchor's files unread until a reader asks, a file an operation after the
//! anchor names read by the replay itself (`anchor::load_files_named_by`). **This is the control that holds the lazy replay to the truth**: a repository
//! whose blocks after the first (the anchor: the root block carries a snapshot) each apply one kind of operation -- edit-text, replace-binary,
//! rename-path (`prikk mv`), change-perm, delete-node, create-file, a swap of two names, a delete and a re-create of one path, an edit and a rename in
//! one block -- and, at **every** point, `tree` and `cat` must say what the worktree held when that block was sealed. The expectation is the test's own
//! record of the worktree (path, bytes, executable bit), never another build's output.
//!
//! **Red control:** delete one arm of `load_files_named_by` (the `RenamePath`, `EditText`/`ReplaceBinary`, or `CreateFile`/`DeleteNode` arm) and the
//! block that operation lands in refuses (`has no file content`, `path is absent`, a text edit onto a file that is not there), or reads another path's
//! bytes, and this goes red naming the point and the path.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Output;

use crate::support;

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

fn ok(repo: &Path, args: &[&str]) -> Output {
    let output = run(repo, args);
    support::ok(&output, &args.join(" "));
    output
}

fn stdout(repo: &Path, args: &[&str]) -> String {
    String::from_utf8_lossy(&ok(repo, args).stdout).into_owned()
}

fn tip(repo: &Path) -> String {
    stdout(repo, &["log", "--limit", "1"])
        .lines()
        .find_map(|line| line.strip_prefix("block "))
        .expect("log names a block")
        .trim()
        .to_string()
}

/// What the worktree holds: path -> (bytes, executable).
type State = BTreeMap<String, (Vec<u8>, bool)>;

const BINARY_FILES: [&str; 3] = ["bin.dat", "newbin.dat", "other.dat"];

#[cfg(unix)]
fn set_executable(path: &Path, executable: bool) {
    use std::os::unix::fs::PermissionsExt;
    let mode = if executable { 0o755 } else { 0o644 };
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(not(unix))]
fn set_executable(_path: &Path, _executable: bool) {}

const EXECUTABLE_BIT_IS_AVAILABLE: bool = cfg!(unix);

fn write(repo: &Path, state: &mut State, path: &str, bytes: &[u8], executable: bool) {
    let full = repo.join(path);
    std::fs::create_dir_all(full.parent().unwrap()).unwrap();
    std::fs::write(&full, bytes).unwrap();
    set_executable(&full, executable);
    state.insert(path.to_string(), (bytes.to_vec(), executable));
}

fn remove(repo: &Path, state: &mut State, path: &str) {
    std::fs::remove_file(repo.join(path)).unwrap();
    state.remove(path);
}

/// `prikk mv old new`, declared (a rename-path operation in the next commit), and the oracle follows.
fn declare_move(repo: &Path, state: &mut State, old: &str, new: &str) {
    ok(repo, &["mv", old, new]);
    let entry = state.remove(old).unwrap();
    state.insert(new.to_string(), entry);
}

fn seal(repo: &Path, message: &str) -> String {
    ok(repo, &["commit", "-m", message]);
    ok(repo, &["seal", "--allow-no-audit"]);
    tip(repo)
}

fn expected_mode(executable: bool) -> u64 {
    if executable && EXECUTABLE_BIT_IS_AVAILABLE {
        0o100_755
    } else {
        0o100_644
    }
}

/// The operation kinds `prikk show` names for `block`.
fn kinds_in(repo: &Path, block: &str) -> Vec<String> {
    stdout(repo, &["show", block])
        .lines()
        .filter_map(|line| line.trim().strip_prefix("operation "))
        .filter_map(|rest| rest.split_once(": "))
        .map(|(_, kind)| kind.trim().to_string())
        .collect()
}

#[test]
fn at_every_point_after_the_anchor_tree_and_cat_say_what_the_worktree_held() {
    let repo = support::unique_repo("s066r-every-operation");
    ok(&repo, &["setup", "."]);
    let mut state = State::new();
    let mut points: Vec<(String, State)> = Vec::new();
    let mut kinds: Vec<String> = Vec::new();

    write(&repo, &mut state, "a.txt", b"one\ntwo\nthree\n", false);
    write(&repo, &mut state, "b.txt", b"bee\n", false);
    write(&repo, &mut state, "c.txt", b"sea\n", false);
    write(
        &repo,
        &mut state,
        "bin.dat",
        b"\xff\xfe\x00first\x01",
        false,
    );
    write(&repo, &mut state, "d/e.txt", b"deep\n", false);
    write(&repo, &mut state, "gone.txt", b"to be deleted\n", false);
    write(&repo, &mut state, "run.sh", b"#!/bin/sh\necho hi\n", false);
    write(
        &repo,
        &mut state,
        "untouched.txt",
        b"nothing names me\n",
        false,
    );
    write(
        &repo,
        &mut state,
        "other.dat",
        b"\xfe\xff\x00untouched\x02",
        false,
    );
    let anchor = seal(&repo, "anchor");
    points.push((anchor, state.clone()));

    // One kind of operation per block, so a failure names the one that broke.
    write(
        &repo,
        &mut state,
        "a.txt",
        b"one\ntwo\nthree\nfour\n",
        false,
    );
    points.push((seal(&repo, "edit text"), state.clone()));

    write(
        &repo,
        &mut state,
        "bin.dat",
        b"\xff\xfe\x00second, longer\x01\x02",
        false,
    );
    points.push((seal(&repo, "replace binary"), state.clone()));

    declare_move(&repo, &mut state, "d/e.txt", "d/f.txt");
    points.push((seal(&repo, "rename"), state.clone()));

    if EXECUTABLE_BIT_IS_AVAILABLE {
        let (bytes, _) = state["run.sh"].clone();
        write(&repo, &mut state, "run.sh", &bytes, true);
        points.push((seal(&repo, "chmod"), state.clone()));
    }

    remove(&repo, &mut state, "gone.txt");
    points.push((seal(&repo, "delete"), state.clone()));

    write(&repo, &mut state, "new.txt", b"brand new\n", false);
    write(
        &repo,
        &mut state,
        "newbin.dat",
        b"\xff\x00\x01new binary",
        false,
    );
    points.push((seal(&repo, "create"), state.clone()));

    // A swap: two names exchanged in one run of renames.
    declare_move(&repo, &mut state, "b.txt", "swap-tmp.txt");
    declare_move(&repo, &mut state, "c.txt", "b.txt");
    declare_move(&repo, &mut state, "swap-tmp.txt", "c.txt");
    points.push((seal(&repo, "swap"), state.clone()));

    // One path deleted and created again in the same block.
    remove(&repo, &mut state, "new.txt");
    write(&repo, &mut state, "new.txt", b"brand new, again\n", false);
    points.push((seal(&repo, "delete and recreate"), state.clone()));

    // An edit and a rename of the same file in one block.
    declare_move(&repo, &mut state, "c.txt", "z.txt");
    write(&repo, &mut state, "z.txt", b"sea\nmore\n", false);
    points.push((seal(&repo, "rename and edit"), state.clone()));

    for (block, _) in &points[1..] {
        kinds.extend(kinds_in(&repo, block));
    }
    for kind in [
        "edit-text",
        "replace-binary",
        "rename-path",
        "delete-node",
        "create-file",
    ] {
        assert!(
            kinds.iter().any(|found| found == kind),
            "the fixture must exercise {kind}; the blocks after the anchor held {kinds:?}"
        );
    }
    if EXECUTABLE_BIT_IS_AVAILABLE {
        assert!(
            kinds.iter().any(|found| found == "change-perm"),
            "{kinds:?}"
        );
    }

    for (block, expected) in &points {
        let listing = support::json::parse(&stdout(
            &repo,
            &["tree", "--ref", block, "--format", "json"],
        ));
        let entries = listing.get("entries").as_array();
        let listed: Vec<&str> = entries.iter().map(|e| e.get("path").as_str()).collect();
        let want: Vec<&str> = expected.keys().map(String::as_str).collect();
        assert_eq!(listed, want, "tree at {block}");
        for entry in entries {
            let path = entry.get("path").as_str();
            let (bytes, executable) = &expected[path];
            assert_eq!(
                entry.get("size"),
                &support::json::Value::Number(bytes.len().to_string()),
                "size of {path} at {block}"
            );
            assert_eq!(
                entry.get("mode"),
                &support::json::Value::Number(expected_mode(*executable).to_string()),
                "mode of {path} at {block}"
            );
            let want_encoding = if BINARY_FILES.contains(&path) {
                "binary"
            } else {
                "text"
            };
            assert_eq!(
                entry.get("encoding").as_str(),
                want_encoding,
                "{path} at {block}"
            );
        }
        for (path, (bytes, _)) in expected {
            let output = run(&repo, &["cat", "--ref", block, "--path", path]);
            assert_eq!(output.status.code(), Some(0), "cat {path} at {block}");
            assert_eq!(&output.stdout, bytes, "cat {path} at {block}");
        }
        let absent = run(
            &repo,
            &["cat", "--ref", block, "--path", "never-was-here.txt"],
        );
        assert_eq!(
            absent.status.code(),
            Some(1),
            "an absent path refuses at {block}"
        );
        // A prefix lists exactly the files under it.
        let under_d = support::json::parse(&stdout(
            &repo,
            &["tree", "--ref", block, "--prefix", "d", "--format", "json"],
        ));
        let want_d: Vec<&str> = expected
            .keys()
            .filter(|p| p.starts_with("d/"))
            .map(String::as_str)
            .collect();
        let got_d: Vec<&str> = under_d
            .get("entries")
            .as_array()
            .iter()
            .map(|e| e.get("path").as_str())
            .collect();
        assert_eq!(got_d, want_d, "tree --prefix d at {block}");
    }
    let _ = std::fs::remove_dir_all(&repo);
}

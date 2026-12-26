//! 0.63.0 Series 3e J1, through the compiled binary: **no `commit` records a temporary prikk left in the worktree.** A write stopped by a kill leaves
//! `<file>.tmp.<pid>.<32 hex>`. The run that writes the file again removes one that holds the start of what it writes, and `commit` refuses any that is
//! left. The states are made here by writing the files (as an earlier release's kill leaves them); the real kills are `real_kill_sweep`'s.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use super::v063s2a5_the_trust_anchor::text;
use super::v063s3b_every_named_way_out_works::{Made, repository, run};

const MADE: Made = Made::ByInit;
const RANDOM: &str = "0123456789abcdef0123456789abcdef";

fn temporary(of: &str, pid: u32) -> String {
    format!("{of}.tmp.{pid}.{RANDOM}")
}

fn ok(repo: &Path, args: &[&str]) -> Output {
    let out = run(repo, MADE, args);
    assert_eq!(out.status.code(), Some(0), "{args:?}: {}", text(&out));
    out
}

fn write(repo: &Path, name: &str, bytes: &str) {
    std::fs::create_dir_all(repo.join(name).parent().unwrap()).unwrap();
    std::fs::write(repo.join(name), bytes).unwrap();
}

fn commit(repo: &Path) -> Output {
    run(repo, MADE, &["commit", "--from-worktree", "-m", "mine"])
}

/// Commit and seal; the sealed block's id.
fn record(repo: &Path, message: &str) -> String {
    ok(repo, &["commit", "--from-worktree", "-m", message]);
    let said = text(&ok(repo, &["seal", "--allow-no-audit"]));
    let (_, rest) = said.split_once("block id: ").expect("the sealed block");
    rest.chars().take(64).collect()
}

/// Every byte under `.prikk/containers` and the queue: what a commit that records anything changes.
fn history(repo: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(dir: &Path, found: &mut Vec<(PathBuf, Vec<u8>)>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if entry.file_type().unwrap().is_dir() {
                walk(&entry.path(), found);
            } else {
                found.push((entry.path(), std::fs::read(entry.path()).unwrap()));
            }
        }
    }
    let mut found = Vec::new();
    walk(&repo.join(".prikk/containers"), &mut found);
    walk(&repo.join(".prikk/active"), &mut found);
    found.retain(|(path, _)| !path.to_string_lossy().ends_with(".lock"));
    found.sort();
    found
}

#[test]
fn a_leftover_temporary_is_refused_by_name_and_nothing_is_written() {
    let repo = repository("s3e-leftover", MADE);
    write(&repo, "a.txt", "one\n");
    record(&repo, "base");
    // A tracked file changed and a new one beside the leftover: neither is recorded while it is there.
    write(&repo, "a.txt", "changed\n");
    write(&repo, "w.txt", "new\n");
    let left = temporary("a.txt", 4242);
    write(&repo, &left, "on");
    let before = history(&repo);

    let out = commit(&repo);
    assert_ne!(out.status.code(), Some(0), "{}", text(&out));
    let said = text(&out);
    assert!(
        said.contains(&format!(
            "refusing to commit: {left} is a temporary file prikk leaves when it is stopped while writing a.txt; delete it, or rename it if it is yours (nothing was written)"
        )),
        "{said}"
    );
    assert!(before == history(&repo), "the refusal wrote something");

    let deeper = temporary("sub/b.bin", 7);
    write(&repo, &deeper, "");
    let said = text(&commit(&repo));
    assert!(said.contains("2 files are temporaries"), "{said}");
    assert!(
        said.contains(&format!("{left} (left while writing a.txt)")),
        "{said}"
    );
    assert!(
        said.contains(&format!("{deeper} (left while writing sub/b.bin)")),
        "{said}"
    );

    // Both ways out work: rename one that is the user's, delete the other.
    std::fs::rename(repo.join(&left), repo.join("kept-by-me.txt")).unwrap();
    std::fs::remove_file(repo.join(&deeper)).unwrap();
    let out = commit(&repo);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(said.contains("create-file kept-by-me.txt"), "{said}");
    assert!(!said.contains(".tmp."), "{said}");
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn only_the_exact_shape_is_refused() {
    let repo = repository("s3e-near", MADE);
    let near = [
        format!("a.tmp.4242.{}", &RANDOM[..31]),
        format!("b.tmp.4242.{}", RANDOM.to_uppercase()),
        format!("c.tmp.4242.{RANDOM}.bak"),
        format!("d.tmp.4242.{RANDOM}0"),
        format!("e.tmp.42x.{RANDOM}"),
        format!("f.tmp..{RANDOM}"),
        format!("g.tmp.{RANDOM}"),
        format!(".tmp.4242.{RANDOM}"),
        // 0.71.0 Series 3e: a token that is not 16 lowercase hex digits is not the writer-token shape.
        format!("h.tmp.4242.0123456789abcde.{RANDOM}"),
        format!("i.tmp.4242.0123456789ABCDEF.{RANDOM}"),
    ];
    for name in &near {
        write(&repo, name, name);
    }
    let out = commit(&repo);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    for name in &near {
        assert!(
            said.contains(&format!("create-file {name}\n")),
            "{name}: {said}"
        );
    }
    let _ = std::fs::remove_dir_all(repo);
}

/// `heads/main` (current): `a.txt`, `s.txt`, `m.txt`. `heads/topic`: `a.txt` changed, `t.txt` added. With the repository, the block they part at.
fn two_branches() -> (PathBuf, String) {
    let repo = repository("s3e-pair", MADE);
    write(&repo, "a.txt", "one\n");
    write(&repo, "s.txt", "same\n");
    let base = record(&repo, "base");
    ok(
        &repo,
        &["branch", "create", "heads/topic", "--from", "heads/main"],
    );
    ok(&repo, &["branch", "switch", "heads/topic"]);
    write(&repo, "a.txt", "two\n");
    write(&repo, "t.txt", "topic only\n");
    record(&repo, "topic");
    ok(&repo, &["branch", "switch", "heads/main"]);
    write(&repo, "m.txt", "main only\n");
    record(&repo, "main");
    (repo, base)
}

/// Plant the leftovers, run `args`, and require: those holding the start of what the run writes are gone, every other one stays byte for byte, and the
/// run says how many it removed.
fn removes_only_prefixes(
    repo: &Path,
    args: &[&str],
    removed: &[(&str, &str)],
    kept: &[(&str, &str)],
) {
    let plant = |of: &[(&str, &str)], from: u32| -> Vec<String> {
        of.iter()
            .zip(from..)
            .map(|((file, bytes), pid)| {
                let name = temporary(file, pid);
                write(repo, &name, bytes);
                name
            })
            .collect()
    };
    let gone = plant(removed, 100);
    let stay = plant(kept, 200);
    let out = ok(repo, args);
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        said.contains(&format!("removed {} temporary file(s)", removed.len())),
        "{args:?}: {said}"
    );
    for name in &gone {
        assert!(!repo.join(name).exists(), "{args:?}: {name} is still there");
    }
    for (name, (_, bytes)) in stay.iter().zip(kept) {
        assert_eq!(
            std::fs::read_to_string(repo.join(name)).ok().as_deref(),
            Some(*bytes),
            "{args:?}: {name}"
        );
    }
}

#[test]
fn a_branch_switch_removes_the_start_of_what_it_writes_and_nothing_else() {
    let (repo, _) = two_branches();
    // The switch writes `a.txt` ("two\n") and `t.txt`, deletes `m.txt`, and leaves `s.txt` alone.
    removes_only_prefixes(
        &repo,
        &["branch", "switch", "heads/topic"],
        &[("t.txt", "topi"), ("t.txt", ""), ("a.txt", "two\n")],
        &[
            ("t.txt", "other bytes"),
            ("t.txt", "topic only\nand more"),
            ("a.txt", "one"),
            ("s.txt", "sa"),
            ("m.txt", "main"),
        ],
    );
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn both_checkouts_remove_the_start_of_what_they_write() {
    for mode in ["--patch-materialize", "--snapshot-materialize"] {
        let repo = repository("s3e-checkout", MADE);
        write(&repo, "dir/a.txt", "one\n");
        record(&repo, "base");
        std::fs::remove_file(repo.join("dir/a.txt")).unwrap();
        removes_only_prefixes(
            &repo,
            &["checkout", mode],
            &[("dir/a.txt", "on")],
            &[("dir/a.txt", "xx")],
        );
        let _ = std::fs::remove_dir_all(repo);
    }
}

#[test]
fn a_merge_onto_the_current_branch_removes_the_start_of_what_it_writes() {
    let (repo, base) = two_branches();
    removes_only_prefixes(
        &repo,
        &[
            "merge",
            "--allow-no-audit",
            "--baseline-block",
            &base,
            "--into",
            "heads/main",
            "--from",
            "heads/topic",
        ],
        &[("t.txt", "topic")],
        &[("t.txt", "TOPIC")],
    );
    let _ = std::fs::remove_dir_all(repo);
}

/// A repository whose history **already holds** a file of the shape (0.62.0 committed one after a kill): it is the repository's file, not a leftover.
/// Made here by committing it under another name and moving it with `mv`, which declares the new path rather than authoring an untracked file. Each
/// run writes `a.txt`, and the tracked file beside it holds the start of those bytes. The cases ask each source of what is tracked: the target (the
/// switch), and the files a merge is replacing. Where the worktree's record alone holds it (`heads/old` does not have the file), a checkout refuses
/// before its first write (0.64.0 Series 2c G1). (The snapshot checkout shares the patch checkout's write function.)
#[test]
fn a_tracked_file_of_the_shape_is_never_removed() {
    for case in ["switch", "checkout", "checkout-older", "merge"] {
        let repo = repository("s3e-tracked", MADE);
        write(&repo, "a.txt", "one\n");
        write(&repo, "held.bin", "on");
        record(&repo, "base");
        ok(
            &repo,
            &["branch", "create", "heads/old", "--from", "heads/main"],
        );
        let tracked = temporary("a.txt", 4242);
        ok(&repo, &["mv", "held.bin", &tracked]);
        let parted = record(&repo, "holds a temporary");
        ok(
            &repo,
            &["branch", "create", "heads/topic", "--from", "heads/main"],
        );
        ok(&repo, &["branch", "switch", "heads/topic"]);
        write(&repo, "a.txt", "one more\n");
        record(&repo, "topic changes a.txt");
        ok(&repo, &["branch", "switch", "heads/main"]);
        let args: Vec<&str> = match case {
            "switch" => vec!["branch", "switch", "heads/topic"],
            "checkout" => vec!["checkout", "--patch-materialize"],
            "checkout-older" => vec!["checkout", "--patch-materialize", "--ref", "heads/old"],
            _ => {
                write(&repo, "m.txt", "main only\n");
                record(&repo, "main moves");
                vec![
                    "merge",
                    "--allow-no-audit",
                    "--baseline-block",
                    &parted,
                    "--into",
                    "heads/main",
                    "--from",
                    "heads/topic",
                ]
            }
        };
        if case.starts_with("checkout") {
            std::fs::remove_file(repo.join("a.txt")).unwrap();
        }
        // 0.64.0 Series 2c G1: `heads/old` does not have the tracked file, so its checkout refuses before it writes anything.
        if case == "checkout-older" {
            let out = run(&repo, MADE, &args);
            assert_eq!(out.status.code(), Some(1), "{}", text(&out));
            assert!(
                text(&out).contains("would leave them") && text(&out).contains(&tracked),
                "{}",
                text(&out)
            );
            assert!(!repo.join("a.txt").exists());
            assert_eq!(
                std::fs::read_to_string(repo.join(&tracked)).ok().as_deref(),
                Some("on")
            );
            let _ = std::fs::remove_dir_all(repo);
            continue;
        }
        let out = ok(&repo, &args);
        assert_eq!(
            std::fs::read_to_string(repo.join(&tracked)).ok().as_deref(),
            Some("on"),
            "{case}: {}",
            text(&out)
        );
        assert!(
            !text(&out).contains("temporary file(s)"),
            "{case}: {}",
            text(&out)
        );
        let said = text(&commit(&repo));
        assert!(!said.contains("delete-file"), "{case}: {said}");
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// 0.71.0 Series 3e: the name a worktree writer gives now carries the writer token (`<file>.tmp.<pid>.<16 hex>.<random>`); `commit` refuses it as it refuses the shape without one.
#[test]
fn the_name_with_a_writer_token_is_refused_like_the_one_without() {
    let repo = repository("s3e-token", MADE);
    write(&repo, "a.txt", "one\n");
    record(&repo, "base");
    let left = format!("a.txt.tmp.4242.0123456789abcdef.{RANDOM}");
    write(&repo, &left, "on");
    let out = commit(&repo);
    let said = text(&out);
    assert_ne!(out.status.code(), Some(0), "{said}");
    assert!(
        said.contains(&format!(
            "refusing to commit: {left} is a temporary file prikk leaves when it is stopped while writing a.txt"
        )),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(repo);
}

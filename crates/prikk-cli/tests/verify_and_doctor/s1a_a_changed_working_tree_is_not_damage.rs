//! 0.72.0 Series 1a, through the compiled binary: **no state of the working files reads as damage.**
//!
//! A tracked file replaced by a folder, a link or a pipe, or the folder above it replaced by a file or a link, made `verify` and `doctor` exit `1` (*stage commit-index: failed: … stat target is
//! not a regular file*, or *Not a directory (os error 20)*), with the advice *restore a sound copy*, when nothing was damaged (0.60.0 to 0.71.0). It showed only when the file was older than the
//! commit's clock tick, which is why a quick test missed it: **every row here waits** before the commit, and asserts the entry is in the cache.
//!
//! One row for each member of the class: folder, link, dangling link, pipe, a parent that became a file, a link, a dangling link or a pipe, the file gone, the folder gone, the file or the
//! folder not readable. **Red on 0.71.0's source** (`.git-exclude/logs/0.72.0-s1a/`). The control: an entry that hides a rewrite behind an equal stat is still found, beside a path that is a folder now.
//! Unix-only rows (links, pipes, mode bits) are gated by `cfg(unix)`; the Windows rows (a junction, a symbolic link where one can be made) by `cfg(windows)`; a folder, a file and a gone path run everywhere.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use crate::support;
use std::path::{Path, PathBuf};
use std::process::Output;

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

/// A repository with `files` committed, **each older than the commit's clock tick**, and the cache holding an entry for each: the state in which the defect showed.
fn committed(tag: &str, files: &[&str]) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    for file in files {
        let path = repo.join(file);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&path, b"one\n").unwrap();
        support::backdate_mtime(&path);
    }
    std::thread::sleep(std::time::Duration::from_millis(1100));
    support::ok(&support::commit(&repo, "heads/main", "c"), "commit");
    let cache = std::fs::read_to_string(repo.join(".prikk/cache/commit-index.v2")).unwrap();
    for file in files {
        assert!(
            cache.contains(&format!("{file}\t")),
            "the cache holds an entry for {file}: {cache}"
        );
    }
    repo
}

/// `verify` and `doctor` are 0, and say nothing of the commit-index.
fn is_not_damage(repo: &Path, row: &str) {
    for command in ["verify", "doctor"] {
        let output = run(repo, &[command]);
        let text = said(&output);
        assert!(
            output.status.success() && !text.contains("commit-index: failed"),
            "{row}: `{command}` is {:?}: {text}",
            output.status.code()
        );
    }
}

#[test]
fn a_file_replaced_by_a_folder() {
    let repo = committed("s1a-file-folder", &["one.txt"]);
    std::fs::remove_file(repo.join("one.txt")).unwrap();
    std::fs::create_dir(repo.join("one.txt")).unwrap();
    is_not_damage(&repo, "file -> folder");
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_folder_replaced_by_a_file() {
    let repo = committed("s1a-folder-file", &["d/one.txt"]);
    std::fs::remove_dir_all(repo.join("d")).unwrap();
    std::fs::write(repo.join("d"), b"x\n").unwrap();
    is_not_damage(&repo, "folder -> file");
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_file_or_a_folder_gone() {
    let repo = committed("s1a-gone", &["one.txt", "d/two.txt"]);
    std::fs::remove_file(repo.join("one.txt")).unwrap();
    std::fs::remove_dir_all(repo.join("d")).unwrap();
    is_not_damage(&repo, "gone");
    let _ = std::fs::remove_dir_all(&repo);
}

/// Windows rows (0.72.0 round 1 review, F7): a parent that became a **junction** (`mklink /J`, no privilege needed), and a file or a folder that became a symbolic link where this
/// user may make one (it needs the privilege or developer mode: where `symlink_*` is refused the row says so and passes). The refusal of such a parent has **no kind** on Windows, so
/// the rule asks again what stands at each component. Run by the Windows CI job; not run on the machine the change was written on.
#[cfg(windows)]
mod windows_only {
    use super::*;

    fn junction(link: &Path, target: &Path) {
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .unwrap();
        assert!(
            status.status.success(),
            "mklink /J: {}",
            String::from_utf8_lossy(&status.stdout)
        );
    }

    #[test]
    fn a_folder_replaced_by_a_junction() {
        let repo = committed("s1a-folder-junction", &["d/one.txt"]);
        std::fs::rename(repo.join("d"), repo.join("e")).unwrap();
        junction(&repo.join("d"), &repo.join("e"));
        is_not_damage(&repo, "folder -> junction");
        let _ = std::fs::remove_dir(repo.join("d"));
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn a_file_replaced_by_a_junction_to_a_folder() {
        let repo = committed("s1a-file-junction", &["one.txt"]);
        std::fs::remove_file(repo.join("one.txt")).unwrap();
        std::fs::create_dir(repo.join("e")).unwrap();
        junction(&repo.join("one.txt"), &repo.join("e"));
        is_not_damage(&repo, "file -> junction");
        let _ = std::fs::remove_dir(repo.join("one.txt"));
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn a_file_or_a_folder_replaced_by_a_symbolic_link_where_one_can_be_made() {
        use std::os::windows::fs::{symlink_dir, symlink_file};
        let repo = committed("s1a-file-symlink", &["one.txt", "d/two.txt"]);
        std::fs::remove_file(repo.join("one.txt")).unwrap();
        std::fs::rename(repo.join("d"), repo.join("e")).unwrap();
        if symlink_file(repo.join("e").join("two.txt"), repo.join("one.txt")).is_err()
            || symlink_dir(repo.join("e"), repo.join("d")).is_err()
        {
            eprintln!("no symbolic link can be made by this user here: row not run");
            let _ = std::fs::remove_dir_all(&repo);
            return;
        }
        is_not_damage(&repo, "file and folder -> symbolic link");
        let _ = std::fs::remove_dir(repo.join("d"));
        let _ = std::fs::remove_file(repo.join("one.txt"));
        let _ = std::fs::remove_dir_all(&repo);
    }
}

#[cfg(unix)]
mod unix_only {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn make_a_pipe(path: &Path) {
        let made = std::process::Command::new("mkfifo")
            .arg(path)
            .status()
            .expect("mkfifo");
        assert!(made.success());
    }

    #[test]
    fn a_file_replaced_by_a_link_a_dangling_link_or_a_pipe() {
        for (row, make) in [
            (
                "link",
                (|path: &Path| symlink("other.txt", path).unwrap()) as fn(&Path),
            ),
            ("dangling link", |path: &Path| {
                symlink("nowhere", path).unwrap();
            }),
            ("pipe", make_a_pipe),
        ] {
            let repo = committed(&format!("s1a-file-{}", row.replace(' ', "-")), &["one.txt"]);
            std::fs::write(repo.join("other.txt"), b"x\n").unwrap();
            std::fs::remove_file(repo.join("one.txt")).unwrap();
            make(&repo.join("one.txt"));
            is_not_damage(&repo, &format!("file -> {row}"));
            let _ = std::fs::remove_dir_all(&repo);
        }
    }

    #[test]
    fn a_folder_replaced_by_a_link_a_dangling_link_or_a_pipe() {
        for (row, make) in [
            (
                "link",
                (|path: &Path| symlink("e", path).unwrap()) as fn(&Path),
            ),
            ("dangling link", |path: &Path| {
                symlink("nowhere", path).unwrap();
            }),
            ("pipe", make_a_pipe),
        ] {
            let repo = committed(
                &format!("s1a-folder-{}", row.replace(' ', "-")),
                &["d/one.txt"],
            );
            std::fs::rename(repo.join("d"), repo.join("e")).unwrap();
            make(&repo.join("d"));
            is_not_damage(&repo, &format!("folder -> {row}"));
            let _ = std::fs::remove_dir_all(&repo);
        }
    }

    /// A file, or the folder above it, that this user may not read or enter. A test run as a user that the mode bits do not bind (root) has nothing to show and passes.
    #[test]
    fn a_file_or_a_folder_not_readable() {
        let repo = committed("s1a-unreadable", &["one.txt", "d/two.txt"]);
        std::fs::set_permissions(repo.join("one.txt"), std::fs::Permissions::from_mode(0o000))
            .unwrap();
        std::fs::set_permissions(repo.join("d"), std::fs::Permissions::from_mode(0o000)).unwrap();
        let bound = std::fs::read(repo.join("one.txt")).is_err();
        if bound {
            is_not_damage(&repo, "not readable");
        }
        std::fs::set_permissions(repo.join("d"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::set_permissions(repo.join("one.txt"), std::fs::Permissions::from_mode(0o644))
            .unwrap();
        let _ = std::fs::remove_dir_all(&repo);
    }

    /// Whether `text` names `path`: as written, or as what it names (macOS: `/var/…` is a link to `/private/var/…`, and a command may print either).
    fn names_it(text: &str, path: &Path) -> bool {
        let resolved = path.parent().and_then(|parent| {
            let name = path.file_name()?;
            Some(parent.canonicalize().ok()?.join(name))
        });
        text.contains(&path.display().to_string())
            || resolved.is_some_and(|resolved| text.contains(&resolved.display().to_string()))
    }

    /// `commit` and `worktree-status` over a file or a folder they may not read **say which**: the whole path, not *Permission denied* alone.
    #[test]
    fn commit_and_worktree_status_name_what_they_may_not_read() {
        let repo = committed("s1a-names-it", &["one.txt", "d/two.txt"]);
        let hidden_file = repo.join("one.txt");
        let hidden_folder = repo.join("d");
        let both = |repo: &Path| -> Vec<(&'static str, String)> {
            vec![
                ("worktree-status", said(&run(repo, &["worktree-status"]))),
                ("commit", said(&support::commit(repo, "heads/main", "x"))),
            ]
        };
        std::fs::set_permissions(&hidden_file, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&hidden_file).is_err() {
            for (command, text) in both(&repo) {
                assert!(
                    names_it(&text, &hidden_file) && text.contains("Permission denied"),
                    "{command} names the file: {text}"
                );
            }
        }
        std::fs::set_permissions(&hidden_file, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::set_permissions(&hidden_folder, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read_dir(&hidden_folder).is_err() {
            for (command, text) in both(&repo) {
                assert!(
                    names_it(&text, &hidden_folder) && text.contains("Permission denied"),
                    "{command} names the folder: {text}"
                );
            }
        }
        std::fs::set_permissions(&hidden_folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        let _ = std::fs::remove_dir_all(&repo);
    }
}

/// **The control, held.** An entry whose stat still matches and whose recorded content is the old one is found by `verify` and `doctor`, as before, beside a path that is a folder now (which
/// is skipped, and does not hide it). The entry is made to hide a rewrite as `dc56_commit_index.rs` does it: rebuilt from the new bytes, then the old hash put back.
#[test]
fn an_entry_that_hides_a_rewrite_is_still_found_beside_a_path_that_is_a_folder_now() {
    let repo = committed("s1a-control", &["a.txt", "b.txt"]);
    let index_path = repo.join(".prikk/cache/commit-index.v2");
    let hash_of = |name: &str| {
        let index = std::fs::read_to_string(&index_path).unwrap();
        let line = index
            .lines()
            .find(|line| line.starts_with(&format!("{name}\t")))
            .unwrap()
            .to_string();
        let hash = line.rsplit('\t').next().unwrap().to_string();
        (index, line, hash)
    };
    let (_, _, old_hash) = hash_of("a.txt");
    std::fs::write(repo.join("a.txt"), b"two\n").unwrap();
    support::backdate_mtime(&repo.join("a.txt"));
    support::ok(
        &run(&repo, &["doctor", "--rebuild-caches"]),
        "rebuild the cache",
    );
    let (index, line, new_hash) = hash_of("a.txt");
    assert_ne!(new_hash, old_hash);
    std::fs::write(
        &index_path,
        index.replace(&line, &line.replace(&new_hash, &old_hash)),
    )
    .unwrap();
    std::fs::remove_file(repo.join("b.txt")).unwrap();
    std::fs::create_dir(repo.join("b.txt")).unwrap();
    let verify = run(&repo, &["verify"]);
    let text = said(&verify);
    assert!(
        !verify.status.success() && text.contains("commit-index [divergence] a.txt"),
        "{text}"
    );
    assert!(
        !text.contains("commit-index: failed") && !text.contains("b.txt"),
        "the folder is not named as damage: {text}"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

//! 0.73.0 step 1, part 14: **a checkout of a tag refuses before it writes anything**, through the compiled binary. `checkout --patch-materialize`, `--patch-materialize-delete` and
//! `--snapshot-materialize` write a worktree, which needs a branch: the next `commit` authors against one. A tag, like a block id, names none. Before 0.73.0 the three modes refused a tag at the record of
//! the worktree, the last write; where the worktree already held the tag's files, the interrupted-checkout marker was set by then, and `commit`, `branch switch` and every checkout refused from then on,
//! naming a command that refuses. Now the refusal comes first (`refuse_block_point_for_worktree_write`), and a marker that names a tag counts as one that names nothing, so a repository blocked by 0.72.0
//! gets out by the ordinary sentence.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn prikk(home: &Path, cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_prikk"))
        .current_dir(cwd)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home)
        .env("APPDATA", home)
        .env_remove("PRIKK_AUTHOR_SEED")
        .env_remove("PRIKK_MAINTAINER_SEED")
        .env_remove("PRIKK_AUTHOR_SEED_FILE")
        .env_remove("PRIKK_MAINTAINER_SEED_FILE")
        .env_remove("PRIKK_AUTHOR_KEY_ID")
        .env_remove("PRIKK_MAINTAINER_KEY_ID")
        .args(args)
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn ok(home: &Path, cwd: &Path, args: &[&str]) -> String {
    let output = prikk(home, cwd, args);
    assert!(output.status.success(), "{args:?}: {}", text(&output));
    text(&output)
}

/// Every file under `dir`, with its bytes: what a refusal must leave as it was.
fn every_file(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(path) = stack.pop() {
        for entry in std::fs::read_dir(&path).unwrap().flatten() {
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                stack.push(path);
            } else {
                let relative = path.strip_prefix(dir).unwrap().to_path_buf();
                found.insert(relative, std::fs::read(&path).unwrap());
            }
        }
    }
    found
}

/// A repository with one sealed commit, another branch, a closed one, a tag and a received ref; the home it was made under.
fn repository(tag: &str) -> (PathBuf, PathBuf, String) {
    let home = support::unique_repo(&format!("p14-{tag}-home"));
    let repo = support::unique_repo(&format!("p14-{tag}"));
    let source = support::unique_repo(&format!("p14-{tag}-src"));
    let parent = repo.parent().unwrap().to_path_buf();
    for dir in [&repo, &source] {
        let _ = std::fs::remove_dir_all(dir);
        ok(&home, &parent, &["setup", dir.to_str().unwrap()]);
    }
    std::fs::write(repo.join("a.txt"), "a\n").unwrap();
    ok(&home, &repo, &["commit", "-m", "one"]);
    ok(&home, &repo, &["seal", "--allow-no-audit"]);
    ok(
        &home,
        &repo,
        &["branch", "create", "heads/other", "--from", "heads/main"],
    );
    ok(
        &home,
        &repo,
        &["branch", "create", "heads/closed", "--from", "heads/main"],
    );
    ok(&home, &repo, &["branch", "close", "heads/closed"]);
    ok(
        &home,
        &repo,
        &["tag", "create", "tags/v1", "--target", "heads/main"],
    );
    std::fs::write(source.join("s.txt"), "s\n").unwrap();
    ok(&home, &source, &["commit", "-m", "s"]);
    ok(&home, &source, &["seal", "--allow-no-audit"]);
    let bundle = source.join("s.bundle");
    ok(
        &home,
        &source,
        &[
            "bundle",
            "export",
            "--ref",
            "heads/main",
            "--output",
            bundle.to_str().unwrap(),
        ],
    );
    ok(
        &home,
        &repo,
        &["bundle", "import", "--input", bundle.to_str().unwrap()],
    );
    let log = ok(&home, &repo, &["log"]);
    let block = log
        .split(|c: char| !c.is_ascii_hexdigit())
        .find(|word| word.len() == 64)
        .expect("a block id in the log")
        .to_string();
    (home, repo, block)
}

const MODES: [&str; 3] = [
    "--patch-materialize",
    "--patch-materialize-delete",
    "--snapshot-materialize",
];

/// **The three writing modes, each with an open branch, another branch, a closed one, a tag, an absent tag, an absent branch, a received ref and a block id: a refusal leaves every file as it was, byte
/// for byte (the worktree and `.prikk/`), and `commit` works afterwards.** The tag is refused with the sentence that says a worktree is written from a branch and names `prikk extract --ref <tag> <new
/// directory>`; the others keep their sentences (a branch, open or closed, is written; an absent ref does not exist; a received ref is not accepted; a block id names no branch). Fails on the 0.72.0 order,
/// which set the marker for a tag before it refused.
#[test]
fn every_refusal_leaves_every_file_as_it_was_and_commit_works_afterwards() {
    let (home, repo, block) = repository("matrix");
    let refused: [(&str, &str); 5] = [
        ("tags/v1", "which needs a branch"),
        ("tags/none", "does not exist"),
        ("heads/none", "does not exist"),
        ("remotes/heads/main", "received ref"),
        (&block, "a block id names no branch"),
    ];
    let written = ["heads/main", "heads/other", "heads/closed"];
    for mode in MODES {
        for (name, said) in refused {
            let before = every_file(&repo);
            let output = prikk(&home, &repo, &["checkout", mode, "--ref", name]);
            let told = text(&output);
            assert_eq!(output.status.code(), Some(1), "{mode} {name}: {told}");
            assert!(told.contains(said), "{mode} {name}: {told}");
            assert!(
                before == every_file(&repo),
                "{mode} {name} refused and changed a file: {told}"
            );
            if name == "tags/v1" {
                assert!(
                    told.contains(&format!("prikk extract --ref {name} <new directory>"))
                        && told.contains("(nothing was written)"),
                    "{mode}: {told}"
                );
            }
            std::fs::write(repo.join("n.txt"), format!("{mode}{name}\n")).unwrap();
            ok(&home, &repo, &["commit", "-m", "after the refusal"]);
            ok(&home, &repo, &["seal", "--allow-no-audit"]);
        }
        for name in written {
            // A branch is written as it always was; the worktree here has made no commit of its own, so nothing stands in the way.
            let (home, repo, _block) = repository(&format!("w{}{}", mode.len(), name.len()));
            let output = prikk(&home, &repo, &["checkout", mode, "--ref", name]);
            assert!(output.status.success(), "{mode} {name}: {}", text(&output));
            std::fs::write(repo.join("m.txt"), format!("{mode}{name}\n")).unwrap();
            ok(&home, &repo, &["commit", "-m", "after the checkout"]);
        }
    }
}

/// **A repository blocked by 0.72.0 gets out.** The marker 0.72.0 left after a checkout of a tag names the tag (written as the old program wrote it, byte for byte): `status` names a command and `commit`
/// names a command, and the command works; a marker that names a tag counts as one that names nothing. Fails where the marker's tag is read as the stopped run's target (`status` and `commit` then name the
/// checkout of the tag, which refuses).
#[test]
fn a_repository_blocked_by_0_72_0_gets_out_by_the_command_it_names() {
    let (home, repo, _block) = repository("blocked");
    std::fs::write(
        repo.join(".prikk/worktree.marker"),
        b"PRIKK-WORKTREE-DIRTY\ntarget checkout tags/v1\n",
    )
    .unwrap();
    let status = ok(&home, &repo, &["status"]);
    let line = status
        .lines()
        .find(|line| line.starts_with("interrupted materialization:"))
        .unwrap_or_else(|| panic!("status says the materialization was interrupted: {status}"));
    assert!(!line.contains("tags/v1"), "{line}");
    std::fs::write(repo.join("n.txt"), "n\n").unwrap();
    let refused = prikk(&home, &repo, &["commit", "-m", "n"]);
    let told = text(&refused);
    assert_eq!(refused.status.code(), Some(1), "{told}");
    assert!(
        told.contains("prikk branch switch <the current branch>") && !told.contains("tags/v1"),
        "{told}"
    );
    // The command the sentence names, typed with the branch `status` names.
    let switch = line
        .split("`")
        .chain(line.split(" or "))
        .find_map(|piece| piece.trim().strip_prefix("prikk branch switch "))
        .map(|branch| branch.trim().trim_end_matches(['.', '`']).to_string())
        .expect("status names the switch");
    ok(&home, &repo, &["branch", "switch", &switch]);
    ok(&home, &repo, &["commit", "-m", "n"]);
    assert_eq!(
        prikk(&home, &repo, &["verify"]).status.code(),
        Some(0),
        "{}",
        text(&prikk(&home, &repo, &["verify"]))
    );
}

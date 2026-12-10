//! 0.67.0 Series 1 A1 (and A2): **a command that does not write to the branch answers without `--ref` exactly what it answers with `--ref <the current
//! branch>`**, where the current branch is closed. Through 0.66.0 every reader refused (*.prikk/current-branch names heads/main, which is closed; …*) and
//! answered with `--ref heads/main`. The writers (`commit`, `seal`, `rollback-draft --append-inverse`) still refuse, in their own sentence.
//!
//! Each reader runs on its own fresh copy of one repository, once without `--ref` and once with it; exit code, standard output and standard error must be
//! equal, with the copy's path written as `<repo>`.
//!
//! **Red controls** (the report): each call site given the writers' resolution again, one at a time: this test names that reader and goes red.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use super::v065s3_branch_reopen::{
    SEED_ONE, commit_on, ok, one, seal_main, seeded, stderr, unique_repo,
};

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// `heads/main` sealed twice by key one, then closed; it stays current. Beside it, `other.bundle`: the same history and one block more.
fn closed_and_current(tag: &str) -> (PathBuf, PathBuf) {
    let repo = seeded(tag);
    commit_on(&repo, "heads/main", "t.txt", "t\n");
    seal_main(&repo, "key-one", SEED_ONE);
    let other = unique_repo(&format!("{tag}-other"));
    std::fs::remove_dir_all(&other).unwrap();
    copy_tree(&repo, &other);
    commit_on(&other, "heads/main", "u.txt", "u\n");
    seal_main(&other, "key-one", SEED_ONE);
    let bundle = other.with_extension("bundle");
    ok(
        &one(
            &other,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                bundle.to_str().unwrap(),
            ],
        ),
        "bundle export",
    );
    let _ = std::fs::remove_dir_all(&other);
    ok(&one(&repo, &["branch", "close", "heads/main"]), "close");
    (repo, bundle)
}

/// `args` run on a fresh copy of `repo`, with `<out>` standing for a path beside the copy that does not exist yet.
fn on_a_copy(repo: &Path, name: &str, args: &[&str]) -> (Option<i32>, String) {
    let copy = repo.with_file_name(format!(
        "{}-{name}",
        repo.file_name().unwrap().to_str().unwrap()
    ));
    let _ = std::fs::remove_dir_all(&copy);
    copy_tree(repo, &copy);
    let out_dir = copy.with_extension("out");
    let out_text = out_dir.to_str().unwrap().to_string();
    let args: Vec<String> = args
        .iter()
        .map(|arg| arg.replace("<out>", &out_text))
        .collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = one(&copy, &args);
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
    .replace(&out_text, "<out>")
    .replace(copy.to_str().unwrap(), "<repo>");
    let _ = std::fs::remove_dir_all(&copy);
    let _ = std::fs::remove_dir_all(&out_dir);
    (out.status.code(), said)
}

#[test]
fn every_reader_answers_without_ref_what_it_answers_with_it() {
    let (repo, bundle) = closed_and_current("v067c-readers");
    let bundle = bundle.to_str().unwrap();
    // (the reader, whether it answers exit 0 here)
    let readers: Vec<(Vec<&str>, bool)> = vec![
        (vec!["log"], true),
        (vec!["log", "--format", "json"], true),
        (vec!["worktree-status"], true),
        (vec!["tree"], true),
        (vec!["cat", "--path", "s.txt"], true),
        (vec!["extract", "<out>"], true),
        (vec!["checkout", "--plan-only"], true),
        (vec!["checkout", "--patch-plan"], true),
        (vec!["checkout", "--patch-delete-plan"], true),
        (vec!["checkout", "--patch-materialize"], true),
        (vec!["checkout", "--patch-materialize-delete"], true),
        // No checkpoint at this tip: the same refusal either way.
        (vec!["checkout", "--snapshot-plan"], false),
        (vec!["checkout", "--snapshot-materialize"], false),
        (vec!["inverse-plan"], true),
        (vec!["rollback-preview"], true),
        // No active rollback patch: the same refusal either way.
        (vec!["rollback-draft-verify"], false),
        (vec!["bundle", "preview", "--input", bundle], true),
        (
            vec!["bundle", "preview", "--input", bundle, "--adopt"],
            true,
        ),
    ];
    let mut failures = Vec::new();
    for (index, (reader, answers)) in readers.iter().enumerate() {
        let without = on_a_copy(&repo, &format!("a{index}"), reader);
        let mut with_ref = reader.clone();
        if reader[0] == "extract" {
            with_ref.insert(1, "heads/main");
            with_ref.insert(1, "--ref");
        } else {
            with_ref.extend(["--ref", "heads/main"]);
        }
        let with = on_a_copy(&repo, &format!("b{index}"), &with_ref);
        if without != with || (*answers && without.0 != Some(0)) {
            failures.push(format!(
                "prikk {}\n  without --ref: {:?} {}\n  with --ref:    {:?} {}",
                reader.join(" "),
                without.0,
                without.1,
                with.0,
                with.1
            ));
        }
    }
    // `diff` takes no `--ref`: with no point it reads the current branch's baseline, as `--from heads/main` does.
    for (index, args) in [vec!["diff"], vec!["diff", "--from", "heads/main"]]
        .iter()
        .enumerate()
    {
        let said = on_a_copy(&repo, &format!("d{index}"), args);
        if said.0 != Some(0) {
            failures.push(format!("prikk {}: {:?} {}", args.join(" "), said.0, said.1));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_file(bundle);
}

/// A2: the preview says what the import does; the import exits 0 and keeps the history under `remotes/`.
#[test]
fn bundle_preview_adopt_says_what_bundle_import_adopt_does() {
    let (repo, bundle) = closed_and_current("v067c-preview");
    let bundle = bundle.to_str().unwrap();
    let preview = one(&repo, &["bundle", "preview", "--input", bundle, "--adopt"]);
    ok(&preview, "bundle preview --adopt");
    let previewed = String::from_utf8_lossy(&preview.stdout).to_string();
    assert!(
        previewed.contains(
            "bundle import --adopt of this delivery would land: remotes/heads/main (not adopted)"
        ),
        "{previewed}"
    );
    let import = one(&repo, &["bundle", "import", "--input", bundle, "--adopt"]);
    ok(&import, "bundle import --adopt");
    let imported = String::from_utf8_lossy(&import.stdout).to_string();
    assert!(
        imported.contains("received remotes/heads/main"),
        "{imported}"
    );
    assert!(imported.contains("not adopted: "), "{imported}");
    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_file(bundle);
}

fn refused_as_a_writer(out: &Output, what: &str) {
    let said = stderr(out);
    assert_eq!(out.status.code(), Some(1), "{what}: {said}");
    assert!(
        said.contains(
            "precondition not met: heads/main is closed; `prikk branch reopen heads/main` opens it again"
        ),
        "{what}: {said}"
    );
}

#[test]
fn the_writers_still_refuse_a_closed_current_branch() {
    let (repo, bundle) = closed_and_current("v067c-writers");
    std::fs::write(repo.join("v.txt"), "v\n").unwrap();
    refused_as_a_writer(
        &one(&repo, &["commit", "--from-worktree", "-m", "v"]),
        "commit",
    );
    refused_as_a_writer(&one(&repo, &["seal", "--allow-no-audit"]), "seal");
    refused_as_a_writer(
        &one(&repo, &["rollback-draft", "--append-inverse", "-m", "x"]),
        "rollback-draft --append-inverse",
    );
    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_file(&bundle);
}

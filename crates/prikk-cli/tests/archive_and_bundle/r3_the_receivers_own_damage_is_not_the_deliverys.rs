//! 0.71.0 release preparation, review 3: **an id that judges the delivery is given only where the delivery is judged.**
//!
//! A sound delivery (an archive and a bundle of the same history, a step ahead of what the receiver holds) is brought to a receiver one of whose own files under `.prikk/` is damaged, **cut in half or with one bit flipped**,
//! one file at a time. The receiver's damage is not the sender's: `admission-refused` ("an object the delivery carries is not admitted"), `author-key-conflict` ("a key id has another key": the sign of an impersonation) and
//! `delivered-history-fails-verify` ("what the sender sent fails `verify`") are verdicts on what was carried, and a program that acts on one asks the sender for a new file or raises an alarm.
//!
//! Every file, both damages, and `archive import`, `bundle import` and `bundle preview`, each with and without `--adopt`: **no row of the JSON carries one of those ids.** The sweep must also find damage (the rows are not all
//! `ok`), so that it cannot pass by looking at nothing: the object containers and the author keys are refused, as `refused`. The rows whose id is the delivery's (a bad AUTHOR signature, a second key under one id, a
//! queued commit that owns the name, a file in the way) are the existing tests of those ids (`bundle/tests.rs`, `b_prime_one_decision.rs`, `fix3_`, `fix4_`, `fix5_`).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;
use std::path::{Path, PathBuf};
use std::process::Output;

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        )
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(args)
        .output()
        .unwrap()
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn commit_and_seal(repo: &Path, message: &str) {
    support::ok(&support::commit(repo, "heads/main", message), message);
    support::ok(&support::seal(repo, "heads/main"), "seal");
}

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

/// Every non-empty file under `dir`, but the lock files, as a path relative to `dir`.
fn damageable_files(dir: &Path, relative: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let name = relative.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            damageable_files(&path, &name, found);
        } else if std::fs::metadata(&path).unwrap().len() > 0
            && path.extension().is_none_or(|extension| extension != "lock")
        {
            found.push(name);
        }
    }
}

/// The delivery's ids this sweep forbids.
const DELIVERY_IDS: [&str; 3] = [
    "\"admission-refused\"",
    "\"author-key-conflict\"",
    "\"delivered-history-fails-verify\"",
];

#[test]
fn a_receivers_own_damaged_file_is_never_the_deliverys_fault() {
    // The receiver holds the first two states; the delivery is the third, from the sender, as an archive and as a bundle.
    let sender = support::unique_repo("r3-sender");
    support::init(&sender);
    support::trust_maintainer(&sender);
    for step in 1..=2 {
        std::fs::write(sender.join("s.txt"), format!("step{step}\n")).unwrap();
        commit_and_seal(&sender, &format!("step {step}"));
    }
    let first = sender.join("first.bundle");
    support::ok(
        &run(
            &sender,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                first.to_str().unwrap(),
            ],
        ),
        "bundle export, first two states",
    );
    let receiver = support::unique_repo("r3-receiver");
    support::init(&receiver);
    support::trust_maintainer(&receiver);
    support::ok(
        &run(
            &receiver,
            &[
                "bundle",
                "import",
                "--input",
                first.to_str().unwrap(),
                "--adopt",
            ],
        ),
        "the receiver adopts the first two states",
    );
    std::fs::write(sender.join("s.txt"), "step3\n").unwrap();
    commit_and_seal(&sender, "step 3");
    let archive = sender.join("all.prepo");
    support::ok(
        &run(&sender, &["archive", "export", archive.to_str().unwrap()]),
        "archive export",
    );
    let bundle = sender.join("all.bundle");
    support::ok(
        &run(
            &sender,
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

    let mut files = Vec::new();
    damageable_files(&receiver.join(".prikk"), Path::new(""), &mut files);
    files.sort();
    assert!(
        files
            .iter()
            .any(|file| file.ends_with("author-keys.container"))
            && files
                .iter()
                .any(|file| file.starts_with(Path::new("containers").join("blob"))),
        "the sweep reaches the author keys and the object containers: {files:?}"
    );
    let archive_arg = archive.to_str().unwrap().to_string();
    let bundle_arg = bundle.to_str().unwrap().to_string();
    let commands: Vec<Vec<&str>> = vec![
        vec!["archive", "import", &archive_arg],
        vec!["archive", "import", &archive_arg, "--adopt"],
        vec!["bundle", "import", "--input", &bundle_arg],
        vec!["bundle", "import", "--input", &bundle_arg, "--adopt"],
        vec!["bundle", "preview", "--input", &bundle_arg],
        vec!["bundle", "preview", "--input", &bundle_arg, "--adopt"],
    ];
    let mut refused_rows = 0usize;
    let mut wrong = Vec::new();
    let damaged = support::unique_repo("r3-damaged");
    for file in &files {
        for how in ["half", "flip"] {
            for command in &commands {
                let _ = std::fs::remove_dir_all(&damaged);
                copy_tree(&receiver, &damaged);
                let target = damaged.join(".prikk").join(file);
                let mut bytes = std::fs::read(&target).unwrap();
                if how == "half" {
                    bytes.truncate(bytes.len() / 2);
                } else {
                    let at = bytes.len() * 3 / 4;
                    bytes[at] ^= 1;
                }
                std::fs::write(&target, bytes).unwrap();
                let mut args = command.clone();
                args.extend(["--format", "json"]);
                let output = run(&damaged, &args);
                let text = said(&output);
                if text.contains("\"refused\"") {
                    refused_rows += 1;
                }
                for id in DELIVERY_IDS {
                    if text.contains(id) {
                        wrong.push(format!(
                            "{how} {} {}: {id}",
                            file.display(),
                            command.join(" ")
                        ));
                    }
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "an id that judges the delivery is given for the receiver's own damage:\n{}",
        wrong.join("\n")
    );
    assert!(
        refused_rows >= 40,
        "the sweep found no damage to refuse ({refused_rows} rows say `refused`)"
    );
    for repo in [sender, receiver, damaged] {
        let _ = std::fs::remove_dir_all(&repo);
    }
}

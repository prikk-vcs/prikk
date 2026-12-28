//! 0.72.0 Series 2, through the compiled binary: **what an adopting import reads grows in proportion to the delivery**, not as its square.
//!
//! `bundle import --adopt` and `archive import --adopt` publish the delivered branch **one RefState at a time**, and each publication asked, before its pointer write, *is the previous state
//! closed?* (`ref_extension::ensure_closed_stays_closed`): it read the previous RefState through a **fresh** object store, which decodes the whole object index. N states, N whole reads of
//! an index that has N states' objects in it: 22.8, 85.6 and 331.4 MB read for a 0.22, 0.45 and 0.91 MB bundle at 200, 400 and 800 commits (published 0.71.0, `strace`), four times for each doubling.
//!
//! **A count of bytes, not of time**: `PRIKK_TEST_COUNT_READ_BYTES` (a `test-support` hook) appends each read through the store's own reader, `<file>\t<bytes>`. At N and at 2N states the
//! total read, and the object index's own share of it, grow by at most 2.5 times (they grow by 4 on 0.71.0). **Red on 0.71.0's source** (`.git-exclude/logs/0.72.0-s2/`): the same two tests with
//! `ensure_closed_stays_closed` reading through `FileObjectStore::new`.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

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

/// A repository with `states` sealed states on `heads/main` (one commit and one seal each), and its two deliveries.
fn sender(tag: &str, states: usize) -> (PathBuf, PathBuf, PathBuf) {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    for n in 1..=states {
        std::fs::write(repo.join(format!("f{}.txt", n % 20)), format!("line {n}\n")).unwrap();
        support::ok(
            &support::commit(&repo, "heads/main", &format!("c{n}")),
            "commit",
        );
        support::ok(&support::seal(&repo, "heads/main"), "seal");
    }
    let bundle = repo.join("delivery.bundle");
    support::ok(
        &run(
            &repo,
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
    let archive = repo.join("delivery.prepo");
    support::ok(
        &run(&repo, &["archive", "export", archive.to_str().unwrap()]),
        "archive export",
    );
    (repo, bundle, archive)
}

/// `(everything read, the object index's share)` in bytes by an adopting import of the delivery, into a receiver that trusts the sender's key.
fn read_by_the_import(tag: &str, args: &[&str]) -> (u64, u64) {
    let receiver = support::unique_repo(tag);
    support::init(&receiver);
    support::trust_maintainer(&receiver);
    let tally = receiver.join("reads.tsv");
    let mut command = support::prikk(&receiver);
    command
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
        .env("PRIKK_TEST_COUNT_READ_BYTES", &tally)
        .args(args);
    let output = command.output().unwrap();
    support::ok(&output, "the adopting import");
    assert!(said(&output).contains("heads/main"), "{}", said(&output));
    let (mut total, mut index) = (0u64, 0u64);
    for line in std::fs::read_to_string(&tally).unwrap_or_default().lines() {
        let (file, bytes) = line.rsplit_once('\t').unwrap();
        let bytes: u64 = bytes.parse().unwrap();
        total += bytes;
        // By the path's last component, not by text with `/` in it.
        if Path::new(file).file_name().and_then(|n| n.to_str()) == Some("index.container") {
            index += bytes;
        }
    }
    support::ok(&run(&receiver, &["verify"]), "verify after the import");
    let _ = std::fs::remove_dir_all(&receiver);
    (total, index)
}

fn grows_in_proportion(kind: &str, tag: &str, import: impl Fn(&Path, &Path) -> Vec<String>) {
    let (few, many) = (60usize, 120usize);
    let (repo_a, bundle_a, archive_a) = sender(&format!("{tag}-few"), few);
    let (repo_b, bundle_b, archive_b) = sender(&format!("{tag}-many"), many);
    let (a, b) = match kind {
        "bundle" => (bundle_a, bundle_b),
        _ => (archive_a, archive_b),
    };
    let args_a = import(&a, &a);
    let args_b = import(&b, &b);
    let refs_a: Vec<&str> = args_a.iter().map(String::as_str).collect();
    let refs_b: Vec<&str> = args_b.iter().map(String::as_str).collect();
    let (total_few, index_few) = read_by_the_import(&format!("{tag}-rf"), &refs_a);
    let (total_many, index_many) = read_by_the_import(&format!("{tag}-rm"), &refs_b);
    assert!(index_few > 0 && total_few > 0, "the hook counted nothing");
    // 2N states: the whole read at most 2.5 times (0.71.0: about 3.6 for the total, 4 for the index), and the index's own share too.
    assert!(
        total_many * 10 <= total_few * 25,
        "{kind}: read {total_few} bytes at {few} states and {total_many} at {many}: more than 2.5 times"
    );
    assert!(
        index_many * 10 <= index_few * 25,
        "{kind}: the object index: {index_few} bytes at {few} states and {index_many} at {many}: more than 2.5 times"
    );
    for repo in [repo_a, repo_b] {
        let _ = std::fs::remove_dir_all(&repo);
    }
}

#[test]
fn a_bundle_adopted_reads_in_proportion_to_its_states() {
    grows_in_proportion("bundle", "s2-bundle", |file, _| {
        vec![
            "bundle".to_string(),
            "import".to_string(),
            "--input".to_string(),
            file.display().to_string(),
            "--adopt".to_string(),
        ]
    });
}

#[test]
fn an_archive_adopted_reads_in_proportion_to_its_states() {
    grows_in_proportion("archive", "s2-archive", |file, _| {
        vec![
            "archive".to_string(),
            "import".to_string(),
            file.display().to_string(),
            "--adopt".to_string(),
        ]
    });
}

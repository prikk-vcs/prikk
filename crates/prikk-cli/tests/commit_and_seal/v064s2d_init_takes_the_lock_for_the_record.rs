//! 0.64.0 Series 2d I1: **`init` takes the active lock where it writes the worktree record.** It was the one writer of the record that held
//! no lock: a rerun over a missing record could replace the record a `branch switch` had just written. Through the compiled binary.

#![cfg(unix)]
#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use crate::support;

fn record_path(repo: &Path) -> PathBuf {
    repo.join(".prikk/worktree.baseline")
}

fn active_lock(repo: &Path) -> PathBuf {
    repo.join(".prikk/active/default/active.lock")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo).args(args).output().unwrap()
}

/// A lock on the default session naming `holder`.
fn plant_lock(repo: &Path, holder: &Child) {
    std::fs::write(
        active_lock(repo),
        prikk_store::lock_body_naming_running_process_for_test("active", holder.id()),
    )
    .unwrap();
}

fn running_process() -> Child {
    Command::new("sleep").arg("60").spawn().unwrap()
}

/// A lock whose holder is gone: what a killed run leaves.
fn plant_lock_of_a_killed_run(repo: &Path) {
    let mut holder = running_process();
    plant_lock(repo, &holder);
    holder.kill().unwrap();
    holder.wait().unwrap();
}

/// **A record written while `init` waits is left.** Perturb: write without the lock: `init` does not wait, red.
#[test]
fn init_waits_for_the_lock_and_leaves_a_record_written_meanwhile() {
    let repo = support::unique_repo("v064s2d-init-waits");
    support::init(&repo);
    // What a switch to `heads/side` writes under the lock held below.
    let theirs = std::fs::read_to_string(record_path(&repo))
        .unwrap()
        .replace("heads/main", "heads/side");
    std::fs::remove_file(record_path(&repo)).unwrap();
    let mut holder = running_process();
    plant_lock(&repo, &holder);
    let mut waiter = support::prikk(&repo)
        .env("PRIKK_LOCK_WAIT_SECONDS", "30")
        .arg("init")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = BufReader::new(waiter.stderr.take().unwrap());
    let mut line = String::new();
    said.read_line(&mut line).unwrap();
    assert!(line.contains("waiting for the active lock"), "{line}");
    std::fs::write(record_path(&repo), &theirs).unwrap();
    std::fs::remove_file(active_lock(&repo)).unwrap();
    let mut rest = String::new();
    said.read_to_string(&mut rest).unwrap();
    let status = waiter.wait().unwrap();
    let _ = holder.kill();
    let _ = holder.wait();

    assert_eq!(status.code(), Some(0), "{rest}");
    assert_eq!(std::fs::read_to_string(record_path(&repo)).unwrap(), theirs);
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn init_over_an_existing_record_takes_no_lock() {
    let repo = support::unique_repo("v064s2d-init-record-there");
    support::init(&repo);
    let record = std::fs::read(record_path(&repo)).unwrap();
    plant_lock_of_a_killed_run(&repo);
    let out = run(&repo, &["init"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(std::fs::read(record_path(&repo)).unwrap(), record);
    let _ = std::fs::remove_dir_all(repo);
}

/// A run killed while it held the lock: `init` names `prikk unlock`, and after it the repository is whole.
#[test]
fn init_over_a_killed_runs_lock_names_unlock() {
    let repo = support::unique_repo("v064s2d-init-killed");
    support::init(&repo);
    std::fs::remove_file(record_path(&repo)).unwrap();
    plant_lock_of_a_killed_run(&repo);
    let refused = run(&repo, &["init"]);
    assert_eq!(refused.status.code(), Some(1), "{}", stderr(&refused));
    assert!(
        stderr(&refused).contains("prikk unlock"),
        "{}",
        stderr(&refused)
    );
    assert!(!record_path(&repo).exists());

    let lock = active_lock(&repo);
    support::ok(
        &run(
            &repo,
            &["unlock", "--lock", lock.to_str().unwrap(), "--yes"],
        ),
        "unlock",
    );
    support::ok(&run(&repo, &["init"]), "init");
    assert!(record_path(&repo).exists());
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "works");
    let _ = std::fs::remove_dir_all(repo);
}

/// The same for `setup`, whose "holds nothing yet" question met the lock as something in use. With and without the record: the kill can
/// land on either side of the write.
#[test]
fn setup_over_a_killed_runs_lock_names_unlock_and_finishes() {
    for record_written in [false, true] {
        let repo = support::unique_repo("v064s2d-setup-killed");
        support::init(&repo);
        if !record_written {
            std::fs::remove_file(record_path(&repo)).unwrap();
        }
        plant_lock_of_a_killed_run(&repo);
        let keys = repo.join("keys");
        let setup = || {
            support::prikk(&repo)
                .env("XDG_CONFIG_HOME", &keys)
                .arg("setup")
                .output()
                .unwrap()
        };
        let refused = setup();
        let said = stderr(&refused);
        assert_eq!(refused.status.code(), Some(1), "{record_written}: {said}");
        assert!(said.contains("prikk unlock"), "{record_written}: {said}");
        assert!(
            !said.contains("already holds a repository"),
            "{record_written}: {said}"
        );
        assert!(!keys.exists(), "{record_written}: nothing was made");

        let lock = active_lock(&repo);
        support::ok(
            &run(
                &repo,
                &["unlock", "--lock", lock.to_str().unwrap(), "--yes"],
            ),
            "unlock",
        );
        support::ok(&setup(), "setup");
        let _ = std::fs::remove_dir_all(repo);
    }
}

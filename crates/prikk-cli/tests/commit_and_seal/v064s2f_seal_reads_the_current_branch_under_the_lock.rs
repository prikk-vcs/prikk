//! 0.64.0 Series 2f S3: **without `--ref`, `seal` reads the current branch under the active lock**, as every other writer does. It read it
//! before, so a switch finishing while `seal` waited left it sealing for the branch left. Through the compiled binary.

#![cfg(unix)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};

use crate::support;

/// The queue is `twin`'s. The pointer moves from `main` to `twin` while `seal` waits for the lock, as a switch finishing then would move it,
/// and `seal` seals onto `twin`. Perturb: resolve before the lock: it refuses, naming `heads/main` as the requested ref: red.
#[test]
fn a_seal_without_ref_reads_the_current_branch_under_the_lock() {
    let repo = support::unique_repo("v064s2f-seal-lock");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "base");
    support::ok(
        &support::branch_create(&repo, "heads/twin", "heads/main"),
        "branch create",
    );
    std::fs::write(repo.join("u.txt"), "u\n").unwrap();
    support::ok(
        &support::prikk(&repo)
            .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
            .env(
                "PRIKK_AUTHOR_SEED_FILE",
                support::seed_file(support::AUTHOR_SEED_HEX),
            )
            .args(["commit", "--ref", "heads/twin", "-m", "u"])
            .output()
            .unwrap(),
        "commit for twin",
    );
    let lock = repo.join(".prikk/active/default/active.lock");
    let mut holder = Command::new("sleep").arg("60").spawn().unwrap();
    std::fs::write(
        &lock,
        prikk_store::lock_body_naming_running_process_for_test("active", holder.id()),
    )
    .unwrap();
    let mut waiter = support::prikk(&repo)
        .env("PRIKK_LOCK_WAIT_SECONDS", "30")
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(["seal", "--allow-no-audit"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = BufReader::new(waiter.stderr.take().unwrap());
    let mut line = String::new();
    said.read_line(&mut line).unwrap();
    assert!(line.contains("waiting for the active lock"), "{line}");
    std::fs::write(repo.join(".prikk/current-branch"), "heads/twin\n").unwrap();
    std::fs::remove_file(&lock).unwrap();
    let mut rest = String::new();
    said.read_to_string(&mut rest).unwrap();
    let out = waiter.wait_with_output().unwrap();
    let _ = holder.kill();
    let _ = holder.wait();

    assert_eq!(out.status.code(), Some(0), "{rest}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("heads/twin"), "{stdout}");
    let _ = std::fs::remove_dir_all(repo);
}

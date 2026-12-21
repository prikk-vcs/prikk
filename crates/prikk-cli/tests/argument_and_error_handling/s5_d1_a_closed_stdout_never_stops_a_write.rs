//! 0.69.0 Series 5, D1: **a closed stdout stops the printing, never the work** (RFC 121 §2.1, *and never stops a write*). A closed stdout used to `exit(0)` in place: a destructor never ran and nothing was
//! finished, so `sync seal heads/main --claims c.txt | head -1` left `active.lock`, sealed some of the claims, wrote none of the files, and said it had succeeded (found in the 0.69.0 Series 4
//! review, measured on 0.67.0 and 0.68.0); `setup . | head -c0` left no key files and a trust record without its second key.
//!
//! The reader is gone **before the command starts**: the parent drops the read end of the pipe at once, as `rfc121_epipe` does, so the first write the command makes finds it closed. Each test
//! sets the run beside the same run with an open stdout and asserts the repository ends the same.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::support;

pub(super) fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// `command` with its stdout closed before it starts: the parent holds the only read end and drops it.
fn with_a_closed_stdout(mut command: Command) -> Output {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn prikk");
    drop(child.stdout.take().expect("stdout was piped"));
    let mut stderr = Vec::new();
    child
        .stderr
        .take()
        .expect("stderr was piped")
        .read_to_end(&mut stderr)
        .expect("read stderr");
    let status = child.wait().expect("wait for prikk");
    Output {
        status,
        stdout: Vec::new(),
        stderr,
    }
}

pub(super) fn maintainer(command: &mut Command) -> &mut Command {
    command
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
}

/// Every lock file under `.prikk` that is not empty: what a run that stopped at its first print would have left held.
pub(super) fn held_locks(repo: &Path) -> Vec<PathBuf> {
    let mut held = Vec::new();
    let mut stack = vec![repo.join(".prikk")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "lock")
                && std::fs::metadata(&path).unwrap().len() > 0
            {
                held.push(path);
            }
        }
    }
    held
}

/// A sender with `blocks` sealed generations and a receiver that holds none of them, with the claims of the artifact the sender builds for it.
fn receiver_with_claims(tag: &str, blocks: usize) -> (PathBuf, PathBuf, PathBuf) {
    let sender = support::unique_repo(&format!("{tag}-sender"));
    support::init(&sender);
    for index in 0..blocks {
        support::generation(
            &sender,
            "heads/main",
            &format!("f{index}.txt"),
            format!("{index}\n").as_bytes(),
            &format!("g{index}"),
        );
    }
    let receiver = support::unique_repo(&format!("{tag}-receiver"));
    support::init(&receiver);
    support::trust_maintainer(&receiver);
    let have = std::env::temp_dir().join(format!("s5d1-have-{}", support::unique_suffix()));
    let artifact = std::env::temp_dir().join(format!("s5d1-art-{}", support::unique_suffix()));
    let claims = std::env::temp_dir().join(format!("s5d1-claims-{}", support::unique_suffix()));
    support::ok(
        &support::prikk(&receiver)
            .args(["sync", "have", "heads/main", "--output"])
            .arg(&have)
            .output()
            .unwrap(),
        "sync have",
    );
    support::ok(
        &maintainer(&mut support::prikk(&sender))
            .args(["sync", "build", "heads/main", "--have"])
            .arg(&have)
            .arg("--output")
            .arg(&artifact)
            .output()
            .unwrap(),
        "sync build",
    );
    support::ok(
        &support::prikk(&receiver)
            .args(["sync", "accept"])
            .arg(&artifact)
            .arg("--claims-out")
            .arg(&claims)
            .output()
            .unwrap(),
        "sync accept",
    );
    (sender, receiver, claims)
}

pub(super) fn sync_seal(receiver: &Path, claims: &Path) -> Command {
    let mut command = support::prikk(receiver);
    maintainer(&mut command)
        .args(["sync", "seal", "heads/main", "--claims"])
        .arg(claims);
    command
}

pub(super) fn block_count(repo: &Path) -> usize {
    let log = support::prikk(repo)
        .args(["log", "--limit", "1000"])
        .output()
        .unwrap();
    support::ok(&log, "log");
    String::from_utf8_lossy(&log.stdout)
        .lines()
        .filter(|line| line.starts_with("block "))
        .count()
}

/// The architect's reproduction: five claims, the output closed after the first line. All five are sealed, their files written, no lock left, exit 0.
#[test]
fn sync_seal_of_several_claims_into_a_closed_stdout_seals_them_all() {
    let (_sender, receiver, claims) = receiver_with_claims("s5d1-seal", 5);
    let claim_lines = std::fs::read_to_string(&claims).unwrap().lines().count();
    assert_eq!(claim_lines, 5, "fixture: five claims");

    let closed = with_a_closed_stdout(sync_seal(&receiver, &claims));
    assert_eq!(closed.status.code(), Some(0), "{}", text(&closed));
    assert!(
        closed.stderr.is_empty(),
        "a closed stdout is not an error: {}",
        text(&closed)
    );
    assert!(
        held_locks(&receiver).is_empty(),
        "no lock is left: {:?}",
        held_locks(&receiver)
    );
    assert_eq!(block_count(&receiver), 5, "every claim is sealed");
    for index in 0..5 {
        assert_eq!(
            std::fs::read(receiver.join(format!("f{index}.txt"))).unwrap(),
            format!("{index}\n").as_bytes(),
            "f{index}.txt is written"
        );
    }
    support::ok(
        &support::prikk(&receiver).arg("verify").output().unwrap(),
        "verify",
    );
}

/// A second writer that prints while it works: `setup` names each step as it takes it. The keys, the repository and the trust record are the same as with an open stdout.
#[test]
fn setup_into_a_closed_stdout_finishes_what_an_open_one_finishes() {
    fn setup(tag: &str, closed: bool) -> (PathBuf, PathBuf, Output) {
        let home = support::unique_repo(&format!("{tag}-home"));
        let repo = support::unique_repo(&format!("{tag}-repo"));
        let mut command = Command::new(env!("CARGO_BIN_EXE_prikk"));
        command
            .current_dir(&repo)
            .env("XDG_CONFIG_HOME", &home)
            .env("HOME", &home)
            .env("APPDATA", &home)
            .args(["setup", "."]);
        for var in [
            "PRIKK_AUTHOR_SEED",
            "PRIKK_MAINTAINER_SEED",
            "PRIKK_AUTHOR_SEED_FILE",
            "PRIKK_MAINTAINER_SEED_FILE",
            "PRIKK_AUTHOR_KEY_ID",
            "PRIKK_MAINTAINER_KEY_ID",
        ] {
            command.env_remove(var);
        }
        let output = if closed {
            with_a_closed_stdout(command)
        } else {
            command.output().unwrap()
        };
        (home, repo, output)
    }
    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }
    let trust = |home: &Path, repo: &Path| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_prikk"));
        command
            .current_dir(repo)
            .env("XDG_CONFIG_HOME", home)
            .env("HOME", home)
            .env("APPDATA", home)
            .args(["trust", "maintainer", "list"]);
        text(&command.output().unwrap()).lines().count()
    };

    let (open_home, open_repo, open) = setup("s5d1-setup-open", false);
    support::ok(&open, "setup with an open stdout");
    let (closed_home, closed_repo, closed) = setup("s5d1-setup-closed", true);
    assert_eq!(closed.status.code(), Some(0), "{}", text(&closed));
    assert!(closed.stderr.is_empty(), "{}", text(&closed));

    assert_eq!(
        names(&closed_home.join("prikk")),
        names(&open_home.join("prikk")),
        "the same key files"
    );
    assert!(
        names(&closed_home.join("prikk")).contains(&"maintainer.seed".to_string()),
        "the keys are written"
    );
    assert_eq!(
        trust(&closed_home, &closed_repo),
        trust(&open_home, &open_repo),
        "the same trust record"
    );
    support::ok(
        &Command::new(env!("CARGO_BIN_EXE_prikk"))
            .current_dir(&closed_repo)
            .env("XDG_CONFIG_HOME", &closed_home)
            .env("HOME", &closed_home)
            .env("APPDATA", &closed_home)
            .arg("verify")
            .output()
            .unwrap(),
        "verify after a setup into a closed stdout",
    );
}

/// A reader into a closed stdout is still exit 0 with nothing on stderr (the rule of RFC 121 §2.1, unchanged), and its exit code is its own: a refusal into a closed stdout is still exit 1.
#[test]
fn a_reader_into_a_closed_stdout_is_still_exit_zero_and_a_refusal_keeps_its_code() {
    let repo = support::unique_repo("s5d1-reader");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "a");
    let mut log = support::prikk(&repo);
    log.arg("log");
    let read = with_a_closed_stdout(log);
    assert_eq!(read.status.code(), Some(0), "{}", text(&read));
    assert!(read.stderr.is_empty(), "{}", text(&read));

    let mut refused = support::prikk(&repo);
    refused.args(["log", "--ref", "heads/no-such-branch"]);
    let refused = with_a_closed_stdout(refused);
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
}

/// A stdout that **fails** (`/dev/full`) does not stop the work either: a seal into it seals every claim, then says printing failed and exits 1.
#[cfg(target_os = "linux")]
#[test]
fn a_stdout_that_fails_finishes_the_work_and_then_exits_one_saying_so() {
    let (_sender, receiver, claims) = receiver_with_claims("s5d1-full", 3);
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .expect("open /dev/full");
    let output = sync_seal(&receiver, &claims)
        .stdout(full)
        .output()
        .expect("spawn prikk");
    assert_eq!(output.status.code(), Some(1), "{}", text(&output));
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        said.contains("failed printing to stdout")
            && said.contains("the command itself ran to its end"),
        "{said}"
    );
    assert!(held_locks(&receiver).is_empty());
    assert_eq!(block_count(&receiver), 3, "every claim is sealed");
    support::ok(
        &support::prikk(&receiver).arg("verify").output().unwrap(),
        "verify",
    );
}

/// 0.69.0 Series 5b, F3: a command that itself failed (a dirty worktree is exit 1 and a report on stdout) into `/dev/full` keeps its own code and does not say what it *did* to the repository: that reads as
/// success after a refusal. It says only that the command ran to its end.
#[cfg(target_os = "linux")]
#[test]
fn a_command_that_failed_into_a_failing_stdout_does_not_say_its_work_was_done() {
    let repo = support::unique_repo("s5d1-failed-full");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "a");
    std::fs::write(repo.join("a.txt"), b"changed\n").unwrap();
    let open = support::prikk(&repo)
        .arg("worktree-status")
        .output()
        .unwrap();
    assert_eq!(
        open.status.code(),
        Some(1),
        "fixture: a dirty worktree is exit 1: {}",
        text(&open)
    );
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .expect("open /dev/full");
    let output = support::prikk(&repo)
        .arg("worktree-status")
        .stdout(full)
        .output()
        .expect("spawn prikk");
    assert_eq!(output.status.code(), Some(1), "{}", text(&output));
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        said.contains("failed printing to stdout")
            && said
                .trim_end()
                .ends_with("the command itself ran to its end"),
        "{said}"
    );
    assert!(!said.contains("was done"), "{said}");
}

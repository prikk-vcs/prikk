//! 0.70.0 Series 4, Part 4a: **a closed or failing standard error stops the printing, never the work** (RFC 121 §2.1 for standard error; D1 of 0.69.0 was standard output).
//! `eprintln!` panics when its write fails, and the panic is exit `101` **after** the command had taken its locks or begun to write: `sync seal heads/main --claims c.txt 2>/dev/full`
//! sealed none of five claims, left `PRIKK-DOCTOR-INTERRUPTED-MATERIALIZATION` and made `commit` refuse (measured, 10 of 10 runs; external 092: 24 of 228 runs).
//!
//! **Three conditions, each a standard error that cannot take a write.** On Windows a closed pipe is the one that applies (`2>&-` and `/dev/full` do not exist there), and the rows that need only it
//! run there: the `error:` line, the measured `sync seal` case and `archive`'s lines. **Unix only, and why:** the lock wait (it holds a lock with a real `sleep` process and a body the liveness judge reads from `/proc`
//! or `ps`), `doctor`'s lost ids (the report compares repository paths, which I cannot check on Windows paths), and the both-streams row (`/dev/full`):
//! - `ClosedPipe`: the parent drops the read end of the pipe before the command's first write, as `s5_d1` does for standard output (`2>&1 | head -c0`, a dropped `ssh`);
//! - `DevFull`: `2>/dev/full`, every write fails with `ENOSPC`;
//! - `ClosedDescriptor`: `2>&-`. **A control, not a failure:** Rust's start-up gives a closed descriptor 2 to `/dev/null`, so on 0.68.0 and 0.69.0 too nothing failed and the command ended `0` (measured, 3 runs of 3). It stays so that a change which made it fail would be seen.
//!
//! One test for each kind of writer: the history notice (the measured case), the error line, the lock wait announcement, `archive`'s lines, and `doctor`'s lost-ids block. Each asserts the
//! three things the rule asks: **the exit code is the command's own** (the same as with an open standard error), **the work is done** (or the refusal's own code with nothing written), and **no lock is left**.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
#[cfg(unix)]
use std::time::Duration;

use super::s5_d1_a_closed_stdout_never_stops_a_write::{
    block_count, held_locks, maintainer, sync_seal, text,
};
use crate::support;

#[derive(Clone, Copy, Debug)]
enum Condition {
    ClosedPipe,
    /// Linux only: macOS and Windows have no `/dev/full`.
    #[cfg(target_os = "linux")]
    DevFull,
    #[cfg(unix)]
    ClosedDescriptor,
}

#[cfg(target_os = "linux")]
const CONDITIONS: [Condition; 3] = [
    Condition::ClosedPipe,
    Condition::DevFull,
    Condition::ClosedDescriptor,
];
#[cfg(all(unix, not(target_os = "linux")))]
const CONDITIONS: [Condition; 2] = [Condition::ClosedPipe, Condition::ClosedDescriptor];
#[cfg(not(unix))]
const CONDITIONS: [Condition; 1] = [Condition::ClosedPipe];

/// `command` started with its standard error in `how`, and its standard output piped to the caller.
fn spawn_under(mut command: Command, how: Condition) -> Child {
    match how {
        Condition::ClosedPipe => {
            let mut child = command
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("spawn prikk");
            drop(child.stderr.take().expect("stderr was piped"));
            child
        }
        #[cfg(target_os = "linux")]
        Condition::DevFull => {
            let full = std::fs::OpenOptions::new()
                .write(true)
                .open("/dev/full")
                .expect("open /dev/full");
            command
                .stdout(Stdio::piped())
                .stderr(Stdio::from(full))
                .spawn()
                .expect("spawn prikk")
        }
        #[cfg(unix)]
        Condition::ClosedDescriptor => {
            // `sh -c 'exec "$0" "$@" 2>&-' prikk args...`, with the same directory and environment.
            let mut shell = Command::new("sh");
            shell
                .arg("-c")
                .arg("exec \"$0\" \"$@\" 2>&-")
                .arg(command.get_program())
                .args(command.get_args());
            if let Some(dir) = command.get_current_dir() {
                shell.current_dir(dir);
            }
            for (key, value) in command.get_envs() {
                match value {
                    Some(value) => shell.env(key, value),
                    None => shell.env_remove(key),
                };
            }
            shell
                .stdout(Stdio::piped())
                .spawn()
                .expect("spawn sh around prikk")
        }
    }
}

/// What the child said on standard output and how it ended.
fn finish(mut child: Child) -> Output {
    let mut stdout = Vec::new();
    child
        .stdout
        .take()
        .expect("stdout was piped")
        .read_to_end(&mut stdout)
        .expect("read stdout");
    let status = child.wait().expect("wait for prikk");
    Output {
        status,
        stdout,
        stderr: Vec::new(),
    }
}

fn run_under(command: Command, how: Condition) -> Output {
    finish(spawn_under(command, how))
}

const NOTICE: &str = "note: judging the whole history this write builds on (";

/// `sync have`, `sync build` and `sync accept` from `sender` into `receiver`: the claims of what the receiver does not hold yet.
fn deliver(sender: &Path, receiver: &Path, tag: &str) -> PathBuf {
    let have = std::env::temp_dir().join(format!("s4a-have-{tag}-{}", support::unique_suffix()));
    let artifact = std::env::temp_dir().join(format!("s4a-art-{tag}-{}", support::unique_suffix()));
    let claims =
        std::env::temp_dir().join(format!("s4a-claims-{tag}-{}", support::unique_suffix()));
    support::ok(
        &support::prikk(receiver)
            .args(["sync", "have", "heads/main", "--output"])
            .arg(&have)
            .output()
            .unwrap(),
        "sync have",
    );
    support::ok(
        &maintainer(&mut support::prikk(sender))
            .args(["sync", "build", "heads/main", "--have"])
            .arg(&have)
            .arg("--output")
            .arg(&artifact)
            .output()
            .unwrap(),
        "sync build",
    );
    support::ok(
        &support::prikk(receiver)
            .args(["sync", "accept"])
            .arg(&artifact)
            .arg("--claims-out")
            .arg(&claims)
            .output()
            .unwrap(),
        "sync accept",
    );
    claims
}

/// The architect's reproduction: a receiver that already holds one sealed block, then adopts a second maintainer key (so the next write judges the whole history and **says so on
/// standard error, once, before it seals anything**), and a sender with five more sealed generations. Returns the sender, the receiver and the claims of the five.
fn receiver_that_will_say_it_is_judging(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
    let sender = support::unique_repo(&format!("{tag}-sender"));
    support::init(&sender);
    support::generation(&sender, "heads/main", "f0.txt", b"0\n", "g0");
    let receiver = support::unique_repo(&format!("{tag}-receiver"));
    support::init(&receiver);
    support::trust_maintainer(&receiver);
    let first = deliver(&sender, &receiver, &format!("{tag}-1"));
    support::ok(
        &sync_seal(&receiver, &first).output().unwrap(),
        "sync seal of the first block",
    );
    for index in 1..=5 {
        support::generation(
            &sender,
            "heads/main",
            &format!("f{index}.txt"),
            format!("{index}\n").as_bytes(),
            &format!("g{index}"),
        );
    }
    // A second maintainer key: the trusted keys changed since the last judgement.
    let signer = prikk_store::Ed25519MaintainerSigner::from_seed("key-two", &[0x22; 32]).unwrap();
    let public: String = prikk_store::MaintainerSigner::public_key_bytes(&signer)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    support::ok(
        &support::prikk(&receiver)
            .args([
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "key-two",
                "--public-key",
                &public,
            ])
            .output()
            .unwrap(),
        "trust maintainer add key-two",
    );
    let claims = deliver(&sender, &receiver, &format!("{tag}-2"));
    (sender, receiver, claims)
}

/// **The measured case** (the architect's reproduction): five claims after a change of trusted keys, standard error closed. The first thing the command prints is the notice, and the
/// write of it must not stop anything: all five are sealed, their files written, no lock left, exit 0, and the next `commit` works.
#[test]
fn sync_seal_of_several_claims_with_a_closed_stderr_seals_them_all() {
    // The reference: with an open standard error the fixture does say it, and does seal five.
    let (_sender, reference, claims) = receiver_that_will_say_it_is_judging("s4a-seal-open");
    assert_eq!(std::fs::read_to_string(&claims).unwrap().lines().count(), 5);
    let open = sync_seal(&reference, &claims).output().unwrap();
    support::ok(&open, "sync seal with an open standard error");
    assert!(
        String::from_utf8_lossy(&open.stderr).contains(NOTICE),
        "the fixture reaches the notice: {}",
        text(&open)
    );
    assert_eq!(block_count(&reference), 6);

    for how in CONDITIONS {
        let (_sender, receiver, claims) =
            receiver_that_will_say_it_is_judging(&format!("s4a-seal-{how:?}"));
        let closed = run_under(sync_seal(&receiver, &claims), how);
        assert_eq!(closed.status.code(), Some(0), "{how:?}: {}", text(&closed));
        assert!(
            held_locks(&receiver).is_empty(),
            "{how:?}: no lock is left: {:?}",
            held_locks(&receiver)
        );
        assert_eq!(
            block_count(&receiver),
            6,
            "{how:?}: the first block and every claim are sealed"
        );
        for index in 0..=5 {
            assert_eq!(
                std::fs::read(receiver.join(format!("f{index}.txt"))).unwrap(),
                format!("{index}\n").as_bytes(),
                "{how:?}: f{index}.txt is written"
            );
        }
        support::ok(
            &support::prikk(&receiver).arg("verify").output().unwrap(),
            "verify",
        );
        std::fs::write(receiver.join("next.txt"), "next\n").unwrap();
        support::ok(
            &support::commit(&receiver, "heads/main", "the next commit works"),
            &format!("{how:?}: the next commit"),
        );
    }
}

/// **The error line:** a refusal prints `error: …` to standard error and leaves with its own code. With standard error closed the code is the same and nothing was written.
#[test]
fn a_refusal_with_a_closed_stderr_keeps_its_own_exit_code_and_writes_nothing() {
    for how in CONDITIONS {
        let repo = support::unique_repo(&format!("s4a-refusal-{how:?}"));
        support::init(&repo);
        support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
        let refusal = |repo: &Path| {
            let mut command = support::prikk(repo);
            command.args(["verify", "--no-such-flag"]);
            command
        };
        let open = refusal(&repo).output().unwrap();
        assert_eq!(open.status.code(), Some(2), "the reference: a usage error");
        let before = support::store_bytes(&repo);
        let closed = run_under(refusal(&repo), how);
        assert_eq!(
            closed.status.code(),
            open.status.code(),
            "{how:?}: the refusal's own code, not 101: {}",
            text(&closed)
        );
        assert_eq!(
            support::store_bytes(&repo),
            before,
            "{how:?}: nothing written"
        );
        assert!(held_locks(&repo).is_empty(), "{how:?}: no lock is left");
    }
}

/// **The lock wait announcement** (`waiting for …`, printed once after a second): a command that waits for a live holder, with standard error closed, still waits, takes the lock when it
/// is released, does its work and exits 0. (It used to panic on the announcement, with the lock wait half done.)
#[test]
#[cfg(unix)]
fn a_lock_wait_announcement_into_a_closed_stderr_still_waits_and_does_the_work() {
    for how in CONDITIONS {
        let repo = support::unique_repo(&format!("s4a-wait-{how:?}"));
        support::init(&repo);
        support::generation(&repo, "heads/main", "a.txt", b"a\n", "c1");
        let lock = repo.join(".prikk/active/default/active.lock");
        let holder = Command::new("sleep").arg("60").spawn().unwrap();
        let body = prikk_store::lock_body_naming_running_process_for_test("active", holder.id());
        std::fs::write(&lock, body).unwrap();
        std::fs::write(repo.join("d.txt"), "d\n").unwrap();
        let mut commit = support::prikk(&repo);
        commit
            .env("PRIKK_LOCK_WAIT_SECONDS", "6")
            .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
            .env(
                "PRIKK_AUTHOR_SEED_FILE",
                support::seed_file(support::AUTHOR_SEED_HEX),
            )
            .args(["commit", "--ref", "heads/main", "-m", "d"]);
        let waiter = spawn_under(commit, how);
        // Past the announcement (one second), then the holder lets go.
        std::thread::sleep(Duration::from_millis(1_600));
        std::fs::remove_file(&lock).unwrap();
        let output = finish(waiter);
        let mut holder = holder;
        let _ = holder.kill();
        let _ = holder.wait();
        assert_eq!(output.status.code(), Some(0), "{how:?}: {}", text(&output));
        assert!(
            String::from_utf8_lossy(&output.stdout)
                .contains("recorded worktree patch in active WAL"),
            "{how:?}: the work is done: {}",
            text(&output)
        );
        assert_eq!(support::verify(&repo).status.code(), Some(0), "{how:?}");
        assert!(held_locks(&repo).is_empty(), "{how:?}: no lock is left");
    }
}

/// **`archive`'s lines:** `archive verify` in a directory whose repository cannot be read prints one line about it to standard error and still reports the archive. With standard error closed the
/// report and the exit code are the same. Two sites print it: the repository does not open (a damaged `FORMAT` marker), and it opens but its trust policy cannot be loaded.
fn archive_verify_with_a_closed_stderr(damage: impl Fn(&Path), tag: &str) {
    let source = support::unique_repo(&format!("{tag}-source"));
    support::init(&source);
    support::generation(&source, "heads/main", "a.txt", b"a\n", "one");
    let archive = std::env::temp_dir().join(format!("s4a-{}.prepo", support::unique_suffix()));
    support::ok(
        &support::prikk(&source)
            .args(["archive", "export"])
            .arg(&archive)
            .output()
            .unwrap(),
        "archive export",
    );
    let here = |label: &str| -> PathBuf {
        let dir = support::unique_repo(&format!("{tag}-{label}"));
        support::init(&dir);
        support::trust_maintainer(&dir);
        damage(&dir);
        dir
    };
    let verify = |dir: &Path| {
        let mut command = support::prikk(dir);
        command.args(["archive", "verify"]).arg(&archive);
        command
    };
    let open_dir = here("open");
    let open = verify(&open_dir).output().unwrap();
    assert!(
        String::from_utf8_lossy(&open.stderr)
            .contains("a repository is here, but it could not be read"),
        "the fixture reaches the line: {}",
        text(&open)
    );
    for how in CONDITIONS {
        let dir = here(&format!("{how:?}"));
        let closed = run_under(verify(&dir), how);
        assert_eq!(
            closed.status.code(),
            open.status.code(),
            "{how:?}: the archive's own code, not 101: {}",
            text(&closed)
        );
        assert_eq!(
            closed.stdout.len(),
            open.stdout.len(),
            "{how:?}: the same report on standard output"
        );
        assert!(
            String::from_utf8_lossy(&closed.stdout).contains("structurally sound:"),
            "{how:?}: the archive's report is printed"
        );
    }
}

#[test]
fn archive_verify_over_an_unreadable_repository_with_a_closed_stderr_reports_the_archive() {
    archive_verify_with_a_closed_stderr(
        |dir| std::fs::write(dir.join(".prikk/FORMAT"), b"not a format marker").unwrap(),
        "s4a-archive-format",
    );
}

#[test]
fn archive_verify_with_an_unreadable_trust_policy_and_a_closed_stderr_reports_the_archive() {
    archive_verify_with_a_closed_stderr(
        |dir| {
            let layout = prikk_store::RepositoryLayout::open(dir).expect("the repository opens");
            // As `step3i_archive_verify_carried_key_status` damages it: bytes in front of an otherwise valid container.
            let mut bytes: Vec<u8> = b"this container has been damaged beyond its own header length and carries no valid magic anywhere in it".to_vec();
            const MAGIC: &[u8; 8] = b"PTRUPOL1";
            let body = 0_u32.to_be_bytes().to_vec();
            let body_len = (body.len() as u64).to_be_bytes();
            let mut preimage = MAGIC.to_vec();
            preimage.extend_from_slice(&1_u16.to_be_bytes());
            preimage.extend_from_slice(&body_len);
            preimage.extend_from_slice(&body);
            bytes.extend_from_slice(MAGIC);
            bytes.extend_from_slice(&1_u16.to_be_bytes());
            bytes.extend_from_slice(&body_len);
            bytes.extend_from_slice(&prikk_hash::sha256(&preimage));
            bytes.extend_from_slice(&body);
            std::fs::write(
                layout.trust_policy_container_slot_path(prikk_store::ContainerSlot::A),
                bytes,
            )
            .unwrap();
        },
        "s4a-archive-policy",
    );
}

/// **`doctor`'s lost-ids block** (RFC 162 rule 2: *`--repair-index` never forgets silently*): the ids the repair could not re-derive are named on standard error. With it closed the repair is
/// done as it is with an open one, the command exits with its own code (1: the repository is still damaged) and `verify` still fails.
#[test]
#[cfg(unix)]
fn doctor_repair_index_with_a_closed_stderr_repairs_and_exits_with_its_own_code() {
    let damaged = |tag: &str| -> PathBuf {
        let repo = support::unique_repo(tag);
        support::init(&repo);
        std::fs::write(repo.join("a.txt"), "a\n".repeat(50)).unwrap();
        support::ok(
            &support::commit(&repo, "heads/main", "queued commit"),
            "queued commit",
        );
        let container = repo.join(".prikk/containers/blob/a.container");
        let mut bytes = std::fs::read(&container).unwrap();
        *bytes.last_mut().unwrap() ^= 0x01;
        std::fs::write(&container, &bytes).unwrap();
        repo
    };
    let repair = |repo: &Path| {
        let mut command = support::prikk(repo);
        command.args(["doctor", "--repair-index"]);
        command
    };
    let open_repo = damaged("s4a-doctor-open");
    let open = repair(&open_repo).output().unwrap();
    assert_eq!(open.status.code(), Some(1), "{}", text(&open));
    assert!(
        String::from_utf8_lossy(&open.stderr).contains("could not be re-derived"),
        "the fixture reaches the block: {}",
        text(&open)
    );
    let open_verify = support::verify(&open_repo).status.code();
    // The report with this repository's path and every patch id (which differs between two repositories) made the same.
    let said = |output: &Output, repo: &Path| {
        let text = String::from_utf8_lossy(&output.stdout)
            .replace(repo.to_string_lossy().as_ref(), "<repo>");
        text.split("queued patch ")
            .enumerate()
            .map(|(index, part)| match (index, part.get(..64)) {
                (0, _) => part.to_string(),
                (_, Some(_)) => format!("<patch>{}", &part[64..]),
                _ => part.to_string(),
            })
            .collect::<Vec<_>>()
            .join("queued patch ")
    };
    for how in CONDITIONS {
        let repo = damaged(&format!("s4a-doctor-{how:?}"));
        let closed = run_under(repair(&repo), how);
        assert_eq!(
            closed.status.code(),
            open.status.code(),
            "{how:?}: the command's own code, not 101: {}",
            text(&closed)
        );
        assert_eq!(
            said(&closed, &repo),
            said(&open, &open_repo),
            "{how:?}: the same report on standard output"
        );
        assert_eq!(
            support::verify(&repo).status.code(),
            open_verify,
            "{how:?}: the repository ends as an open standard error leaves it"
        );
        assert!(held_locks(&repo).is_empty(), "{how:?}: no lock is left");
    }
}

/// **The same block when nothing references the lost id:** a blob whose only commit was taken back (`uncommit`), then damaged. The line says *not referenced by anything this scan can see*, and with
/// standard error closed the repair is finished and the command leaves with its own code.
#[test]
#[cfg(unix)]
fn doctor_repair_index_with_an_unreferenced_lost_id_and_a_closed_stderr_finishes() {
    let damaged = |tag: &str| -> PathBuf {
        let repo = support::unique_repo(tag);
        support::init(&repo);
        std::fs::write(repo.join("a.txt"), "a\n".repeat(50)).unwrap();
        let queued = support::commit(&repo, "heads/main", "queued commit");
        support::ok(&queued, "queued commit");
        let patch_id = String::from_utf8_lossy(&queued.stdout)
            .lines()
            .find_map(|line| line.strip_prefix("patch id: ").map(str::to_string))
            .expect("the commit names its patch id");
        support::ok(
            &support::prikk(&repo)
                .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
                .env(
                    "PRIKK_AUTHOR_SEED_FILE",
                    support::seed_file(support::AUTHOR_SEED_HEX),
                )
                .args(["uncommit", &patch_id])
                .output()
                .unwrap(),
            "uncommit",
        );
        let container = repo.join(".prikk/containers/blob/a.container");
        let mut bytes = std::fs::read(&container).unwrap();
        *bytes.last_mut().unwrap() ^= 0x01;
        std::fs::write(&container, &bytes).unwrap();
        repo
    };
    let repair = |repo: &Path| {
        let mut command = support::prikk(repo);
        command.args(["doctor", "--repair-index"]);
        command
    };
    let open_repo = damaged("s4a-unreferenced-open");
    let open = repair(&open_repo).output().unwrap();
    assert!(
        String::from_utf8_lossy(&open.stderr)
            .contains("not referenced by anything this scan can see"),
        "the fixture reaches the line: {}",
        text(&open)
    );
    for how in CONDITIONS {
        let repo = damaged(&format!("s4a-unreferenced-{how:?}"));
        let closed = run_under(repair(&repo), how);
        assert_eq!(
            closed.status.code(),
            open.status.code(),
            "{how:?}: the command's own code, not 101: {}",
            text(&closed)
        );
        assert!(held_locks(&repo).is_empty(), "{how:?}: no lock is left");
    }
}

/// **Both streams failing** (`>/dev/full 2>/dev/full`): the outcome is the exit code and nothing is printed. A command that succeeded and could not print leaves with `1` (D1 of 0.69.0: it did
/// its work, and the report of it was lost); one that refused keeps its own code. Neither is `101`, and the repository is as an open run leaves it.
#[test]
#[cfg(target_os = "linux")]
fn a_command_whose_stdout_and_stderr_both_fail_leaves_with_its_exit_code() {
    let repo = support::unique_repo("s4a-both");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
    let both_full = |args: &[&str]| -> Option<i32> {
        let out = || {
            Stdio::from(
                std::fs::OpenOptions::new()
                    .write(true)
                    .open("/dev/full")
                    .expect("open /dev/full"),
            )
        };
        support::prikk(&repo)
            .args(args)
            .stdout(out())
            .stderr(out())
            .status()
            .unwrap()
            .code()
    };
    assert_eq!(
        both_full(&["verify"]),
        Some(1),
        "it succeeded and could not say so"
    );
    assert_eq!(
        both_full(&["verify", "--no-such-flag"]),
        Some(2),
        "a refusal keeps its own code"
    );
    assert_eq!(support::verify(&repo).status.code(), Some(0));
    assert!(held_locks(&repo).is_empty());
}

/// **Both streams a closed pipe** (a form every platform can make, macOS and Windows included): the reader of each is gone before the command's first write. A closed standard output is not a
/// failure (D1 of 0.69.0): `verify` leaves `0`, a refusal keeps its own code `2`, and neither is `101`; nothing is printed and the repository is as an open run leaves it.
#[test]
fn a_command_whose_stdout_and_stderr_are_both_closed_pipes_leaves_with_its_own_exit_code() {
    let repo = support::unique_repo("s4a-both-pipes");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "one");
    let both_closed = |args: &[&str]| -> Option<i32> {
        let mut command = support::prikk(&repo);
        command
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().expect("spawn prikk");
        drop(child.stdout.take());
        drop(child.stderr.take());
        child.wait().expect("wait for prikk").code()
    };
    assert_eq!(
        both_closed(&["verify"]),
        Some(0),
        "a closed reader changes nothing: the command's own code"
    );
    assert_eq!(
        both_closed(&["verify", "--no-such-flag"]),
        Some(2),
        "a refusal keeps its own code"
    );
    assert_eq!(support::verify(&repo).status.code(), Some(0));
    assert!(held_locks(&repo).is_empty());
}

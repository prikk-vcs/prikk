//! 0.72.0 Series 1b, through the compiled binary: **`prikk unlock --pid <pid>` clears all the locks one stopped prikk left** (a killed `bundle import --adopt` leaves five or six, one pid, each
//! with its own long path), and is **not a wider `--force`**.
//!
//! The control: two stopped holders and one running; the named holder's locks go, the other stopped holder's and the running one's stay. A group any of whose locks does not read *does not appear to
//! be running* is refused whole, and nothing is cleared. A lock taken again by a new process between the listing and the removal stays (the store's own test, `unlock::tests`,
//! holds that window; here the CLI shows the listing and the refusals). The locks are planted with the writer's own body (`lock_body_naming_pid_for_test`), the running holder is a real `sleep`.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

use crate::support::{init, ok, prikk, unique_repo};

const GONE_A: u32 = 999_999;
const GONE_B: u32 = 999_998;

/// How prikk spells a path it names: **by what the path names, not by how the test wrote it.** On macOS the temp folder is `/var/folders/…`, a link to `/private/var/folders/…`, and prikk
/// prints the second. The folder is resolved while it exists; the file keeps its name. (Windows: the path as written; a verbatim `\\?\` spelling is not what prikk prints.)
fn spelled(path: &Path) -> String {
    #[cfg(unix)]
    {
        if let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
            if let Ok(parent) = parent.canonicalize() {
                return parent.join(name).display().to_string();
            }
        }
    }
    path.display().to_string()
}

fn plant(repo: &Path, relative: &str, kind: &str, pid: u32) -> PathBuf {
    let path = repo.join(relative);
    std::fs::write(&path, prikk_store::lock_body_naming_pid_for_test(kind, pid)).unwrap();
    path
}

/// Holder A (gone): three locks. Holder B (gone): two. Both stand in a repository a killed import left.
fn two_stopped_holders(tag: &str) -> (PathBuf, Vec<PathBuf>, Vec<PathBuf>) {
    let repo = unique_repo(tag);
    init(&repo);
    let a = vec![
        plant(&repo, ".prikk/active/default/active.lock", "active", GONE_A),
        plant(
            &repo,
            ".prikk/containers/objects.lock",
            "container:object-store",
            GONE_A,
        ),
        plant(
            &repo,
            ".prikk/refs/containers/log.lock",
            "container:ref-log",
            GONE_A,
        ),
    ];
    let b = vec![
        plant(
            &repo,
            ".prikk/refs/containers/pointer-index.lock",
            "container:ref-pointer-index",
            GONE_B,
        ),
        plant(
            &repo,
            ".prikk/refs/containers/received-index.lock",
            "container:received-index",
            GONE_B,
        ),
    ];
    (repo, a, b)
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn with_stdin(repo: &Path, args: &[&str], line: &str) -> Output {
    let mut child = prikk(repo)
        .arg("unlock")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let _ = stdin.write_all(line.as_bytes());
    drop(stdin);
    child.wait_with_output().unwrap()
}

#[test]
fn the_listing_names_the_command_when_one_holder_left_more_than_one_lock() {
    let (repo, _a, _b) = two_stopped_holders("s1b-unlock-listing");
    let listing = text(&prikk(&repo).arg("unlock").output().unwrap());
    assert!(
        listing.contains(&format!(
            "3 of these were left by one process (recorded pid {GONE_A}): `prikk unlock --pid {GONE_A}`"
        )),
        "{listing}"
    );
    assert!(
        listing.contains(&format!("`prikk unlock --pid {GONE_B}`")),
        "{listing}"
    );
    // The JSON listing is unchanged: the listing and nothing else.
    let json = text(
        &prikk(&repo)
            .args(["unlock", "--format", "json"])
            .output()
            .unwrap(),
    );
    assert!(
        json.contains("\"unlock-listing-v1\"") && !json.contains("--pid"),
        "{json}"
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// Needs a running process to hold a lock: `sleep`, which Windows has not (the stopped-holder rows run there).
#[cfg(unix)]
#[test]
fn two_stopped_holders_and_a_running_one_only_the_named_holders_locks_go() {
    let (repo, a, b) = two_stopped_holders("s1b-unlock-named");
    // A running holder of its own lock (a real process the test kills afterward).
    let mut sleeper = std::process::Command::new("sleep")
        .arg("60")
        .spawn()
        .unwrap();
    let live = repo.join(".prikk/trust/policy.lock");
    std::fs::write(
        &live,
        prikk_store::lock_body_naming_running_process_for_test(
            "container:trust-policy",
            sleeper.id(),
        ),
    )
    .unwrap();

    // The spelling is taken while the locks exist (their folder is what is resolved).
    let spelled_before: std::collections::HashMap<PathBuf, String> =
        a.iter().map(|lock| (lock.clone(), spelled(lock))).collect();
    let output = prikk(&repo)
        .args(["unlock", "--pid", &GONE_A.to_string(), "--yes"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    ok(&output, "unlock --pid --yes");
    let said = text(&output);
    for lock in &a {
        assert!(!lock.exists(), "{lock:?} is cleared: {said}");
        assert!(
            said.contains(&format!("cleared: {}", spelled_before[lock])),
            "{said}"
        );
    }
    for lock in b.iter().chain(std::iter::once(&live)) {
        assert!(
            lock.is_file(),
            "{lock:?} is another holder's and stays: {said}"
        );
    }
    let _ = sleeper.kill();
    let _ = sleeper.wait();
    let _ = std::fs::remove_dir_all(&repo);
}

/// Needs a running process to hold a lock: `sleep`, which Windows has not (the stopped-holder rows run there).
#[cfg(unix)]
#[test]
fn a_holder_that_appears_running_is_refused_and_nothing_is_cleared() {
    let (repo, a, b) = two_stopped_holders("s1b-unlock-live-group");
    // Two locks of one running process (a real `sleep`: its pid and its start time).
    let mut sleeper = std::process::Command::new("sleep")
        .arg("60")
        .spawn()
        .unwrap();
    let pid = sleeper.id();
    let live = [
        repo.join(".prikk/trust/policy.lock"),
        repo.join(".prikk/refs/containers/log.lock"),
    ];
    for (lock, kind) in live
        .iter()
        .zip(["container:trust-policy", "container:ref-log"])
    {
        std::fs::write(
            lock,
            prikk_store::lock_body_naming_running_process_for_test(kind, pid),
        )
        .unwrap();
    }
    for yes in [true, false] {
        let mut args = vec!["unlock".to_string(), "--pid".to_string(), pid.to_string()];
        if yes {
            args.push("--yes".to_string());
        }
        let output = prikk(&repo)
            .args(&args)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{}", text(&output));
        let said = text(&output);
        assert!(
            said.contains("appears running")
                && said.contains("nothing was cleared")
                && said.contains("--lock <path> --force")
                && !said.contains("cleared: ")
                && !said.contains(".. What these words mean"),
            "{said}"
        );
    }
    for lock in live.iter().chain(a.iter().skip(2)).chain(b.iter()) {
        assert!(lock.is_file(), "{lock:?} stays");
    }
    let _ = sleeper.kill();
    let _ = sleeper.wait();
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_holder_whose_liveness_is_unknown_is_refused_whole() {
    let (repo, a, _b) = two_stopped_holders("s1b-unlock-unknown");
    // One lock of holder A's pid, written by an older prikk (a pid and no start time: *unknown*).
    std::fs::write(
        &a[2],
        format!("pid={GONE_A}\nkind=container:ref-log\nnote=PR-007 lock has no stale-lock stealing yet\n"),
    )
    .unwrap();
    let output = prikk(&repo)
        .args(["unlock", "--pid", &GONE_A.to_string(), "--yes"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", text(&output));
    assert!(
        text(&output).contains("cannot be established")
            && text(&output).contains("nothing was cleared")
            && !text(&output).contains(".. What these words mean"),
        "{}",
        text(&output)
    );
    for lock in &a {
        assert!(lock.is_file(), "{lock:?} stays");
    }
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn it_asks_once_and_a_decline_clears_nothing() {
    let (repo, a, _b) = two_stopped_holders("s1b-unlock-asks");
    let declined = with_stdin(&repo, &["--pid", &GONE_A.to_string()], "no\n");
    assert_eq!(declined.status.code(), Some(1), "{}", text(&declined));
    assert!(
        text(&declined).contains("confirmation was not given"),
        "{}",
        text(&declined)
    );
    assert!(a.iter().all(|lock| lock.is_file()));
    let accepted = with_stdin(&repo, &["--pid", &GONE_A.to_string()], "yes\n");
    ok(&accepted, "a typed yes");
    assert!(a.iter().all(|lock| !lock.exists()));
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_pid_no_lock_records_and_the_flags_it_does_not_take_are_refused() {
    let (repo, a, _b) = two_stopped_holders("s1b-unlock-usage");
    let none = prikk(&repo)
        .args(["unlock", "--pid", "12345", "--yes"])
        .output()
        .unwrap();
    assert_eq!(none.status.code(), Some(1));
    assert!(
        text(&none).contains("no held lock records pid 12345"),
        "{}",
        text(&none)
    );
    for args in [
        vec!["--pid", "x"],
        vec!["--pid", "999999", "--force"],
        vec!["--pid", "999999", "--lock", "a"],
        vec!["--pid", "999999", "--format", "json"],
    ] {
        let output = prikk(&repo).arg("unlock").args(&args).output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}: {}", text(&output));
        assert!(
            a.iter().all(|lock| lock.is_file()),
            "{args:?}: nothing cleared"
        );
    }
    let _ = std::fs::remove_dir_all(&repo);
}

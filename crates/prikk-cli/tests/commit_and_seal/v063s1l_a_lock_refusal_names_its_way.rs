//! 0.63.0 Series 1 part L (ROADMAP row "HALF DONE, found 2026-11-12"): **every `lock conflict` refusal names its way out.** Whether it did was last measured on 0.54.1, where it did
//! not. Measured on this tree's build (`.git-exclude/logs/0.63.0-series-1/lock-probe-*.txt`): a lock of each of the nine kinds (the active lock, a ref lock, the five containers'
//! locks), planted with a holder that is gone and with one that is alive, under each command that takes it, and a real `bundle import` killed mid-write
//! (`bundle_import_real_kill`).
//!
//! * **A holder that is gone** (or never judged: the wait is off): the sentence names **`prikk unlock`** to list held locks and **`prikk unlock --lock <path>`** to clear **this** one,
//!   with the lock's own path, and following it works. It did for all nine kinds before this part; these tests hold it.
//! * **A holder that appears to be running** (the wait ran out): **names waiting, not `unlock`**, which refuses such a holder. **This was the one thing missing**: the sentence sent the
//!   reader to `prikk unlock` beside the words for the wait.
//!
//! **Red controls** (`.git-exclude/logs/0.63.0-series-1/red-control-l-*.log`): the gone-holder sentence without `prikk unlock` fails every kind; the running-holder sentence with it
//! fails the second test.

#![cfg(unix)]
#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output};

use prikk_store::LockableContainer as C;

use crate::support;

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn gone_pid() -> u32 {
    let mut child = Command::new("true").spawn().unwrap();
    let pid = child.id();
    child.wait().unwrap();
    pid
}

/// `a.txt` committed (and sealed when `stage` is 2) on `heads/main`, with `b.txt` dirty.
fn fixture(stage: u8) -> PathBuf {
    let repo = support::unique_repo("v063l");
    support::init(&repo);
    support::trust_maintainer(&repo);
    std::fs::write(repo.join("a.txt"), "one\n").unwrap();
    support::ok(&support::commit(&repo, "heads/main", "a"), "commit");
    if stage == 2 {
        support::ok(&support::seal(&repo, "heads/main"), "seal");
    }
    std::fs::write(repo.join("b.txt"), "two\n").unwrap();
    repo
}

fn bundle_of_a_sealed_repository() -> PathBuf {
    let source = fixture(2);
    let out = support::unique_repo("v063l-bundle").join("b.bundle");
    support::ok(
        &support::prikk(&source)
            .args(["bundle", "export", "--ref", "heads/main", "--output"])
            .arg(&out)
            .output()
            .unwrap(),
        "bundle export",
    );
    out
}

/// What each case runs.
enum Run {
    Commit,
    Seal,
    Args(Vec<String>),
}

fn args(words: &[&str]) -> Run {
    Run::Args(words.iter().map(|w| (*w).to_string()).collect())
}

fn run(repo: &Path, what: &Run, wait: &str) -> Output {
    match what {
        Run::Commit => support::prikk(repo)
            .env("PRIKK_LOCK_WAIT_SECONDS", wait)
            .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
            .env(
                "PRIKK_AUTHOR_SEED_FILE",
                support::seed_file(support::AUTHOR_SEED_HEX),
            )
            .args(["commit", "--ref", "heads/main", "-m", "b"])
            .output()
            .unwrap(),
        Run::Seal => support::prikk(repo)
            .env("PRIKK_LOCK_WAIT_SECONDS", wait)
            .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
            )
            .args(["seal", "--allow-no-audit", "--ref", "heads/main"])
            .output()
            .unwrap(),
        Run::Args(words) => support::prikk(repo)
            .env("PRIKK_LOCK_WAIT_SECONDS", wait)
            .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
            )
            .args(words)
            .output()
            .unwrap(),
    }
}

/// One lock kind and a command that takes it: `(label, the kind the body records, the lock's path in a repository, the fixture stage, the command)`. A stage of 0 is an empty
/// receiving repository (for `bundle import`).
struct Case {
    label: &'static str,
    kind: &'static str,
    path: fn(&Path) -> PathBuf,
    stage: u8,
    command: Run,
}

fn layout(repo: &Path) -> prikk_store::RepositoryLayout {
    prikk_store::RepositoryLayout::open(repo).unwrap()
}

fn cases(bundle: &Path) -> Vec<Case> {
    let bundle_import = || args(&["bundle", "import", "--input", bundle.to_str().unwrap()]);
    let trust_add = || {
        args(&[
            "trust",
            "maintainer",
            "add",
            "--key-id",
            "k2",
            "--public-key",
            "0000000000000000000000000000000000000000000000000000000000000002",
        ])
    };
    vec![
        Case {
            label: "the active lock (commit)",
            kind: "active",
            path: |repo| repo.join(".prikk/active/default/active.lock"),
            stage: 1,
            command: Run::Commit,
        },
        Case {
            label: "a ref lock (seal, heads/main)",
            kind: "ref",
            path: |repo| layout(repo).ref_lock_path("heads/main"),
            stage: 1,
            command: Run::Seal,
        },
        Case {
            label: "a ref lock (branch create)",
            kind: "ref",
            path: |repo| layout(repo).ref_lock_path("heads/lk"),
            stage: 2,
            command: args(&["branch", "create", "heads/lk"]),
        },
        Case {
            label: "a ref lock (tag create)",
            kind: "ref",
            path: |repo| layout(repo).ref_lock_path("tags/t1"),
            stage: 2,
            command: args(&["tag", "create", "tags/t1", "--target", "heads/main"]),
        },
        Case {
            label: "the ref pointer index's lock (seal)",
            kind: "container:ref-pointer-index",
            path: |repo| layout(repo).lockable_container_lock_path(C::RefPointerIndex),
            stage: 1,
            command: Run::Seal,
        },
        Case {
            label: "the ref log's lock (seal)",
            kind: "container:ref-log",
            path: |repo| layout(repo).lockable_container_lock_path(C::RefLog),
            stage: 1,
            command: Run::Seal,
        },
        Case {
            label: "the received index's lock (bundle import)",
            kind: "container:received-index",
            path: |repo| layout(repo).lockable_container_lock_path(C::ReceivedIndex),
            stage: 0,
            command: bundle_import(),
        },
        Case {
            label: "the trust policy's lock (trust maintainer add)",
            kind: "container:trust-policy",
            path: |repo| layout(repo).lockable_container_lock_path(C::TrustPolicy),
            stage: 2,
            command: trust_add(),
        },
        Case {
            label: "the object store's lock (commit)",
            kind: "container:object-store",
            path: |repo| layout(repo).lockable_container_lock_path(C::ObjectStore),
            stage: 1,
            command: Run::Commit,
        },
    ]
}

fn repository_for(stage: u8) -> PathBuf {
    if stage == 0 {
        let repo = support::unique_repo("v063l-target");
        support::init(&repo);
        support::trust_maintainer(&repo);
        repo
    } else {
        fixture(stage)
    }
}

fn plant(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

fn stop(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// **A holder that is gone: every kind's refusal names `prikk unlock`, with this lock's own path, and following it works.**
#[test]
fn a_stale_lock_of_every_kind_names_prikk_unlock_and_it_clears_it() {
    let bundle = bundle_of_a_sealed_repository();
    for case in cases(&bundle) {
        let repo = repository_for(case.stage);
        let lock = (case.path)(&repo);
        plant(
            &lock,
            &prikk_store::lock_body_naming_running_process_for_test(case.kind, gone_pid()),
        );
        let refused = run(&repo, &case.command, "0");
        let said = text(&refused);
        assert_eq!(refused.status.code(), Some(1), "{}: {said}", case.label);
        assert!(said.contains("lock conflict:"), "{}: {said}", case.label);
        assert!(
            said.contains(&lock.display().to_string()),
            "{}: the sentence carries the lock's own path: {said}",
            case.label
        );
        assert!(
            said.contains("run `prikk unlock` to list held locks"),
            "{}: names the listing: {said}",
            case.label
        );
        assert!(
            said.contains("`prikk unlock --lock <path>` to clear one once the process that held it is confirmed gone"),
            "{}: names the clearing: {said}",
            case.label
        );
        assert!(
            !said.contains("appears to be running"),
            "{}: a gone holder is not called running: {said}",
            case.label
        );
        // The way it names works: the listing shows the lock, `--lock <path>` clears it, and the command runs.
        let listing = support::prikk(&repo).arg("unlock").output().unwrap();
        assert!(
            text(&listing).contains(&lock.display().to_string()),
            "{}: `prikk unlock` lists it: {}",
            case.label,
            text(&listing)
        );
        support::ok(
            &support::prikk(&repo)
                .args(["unlock", "--lock"])
                .arg(&lock)
                .arg("--yes")
                .output()
                .unwrap(),
            &format!("{}: unlock --lock", case.label),
        );
        assert!(!lock.exists(), "{}: cleared", case.label);
        support::ok(
            &run(&repo, &case.command, "0"),
            &format!("{}: the command after the unlock", case.label),
        );
    }
}

/// **A holder that appears to be running** (the wait ran out): the sentence names waiting and the holder's pid, and **does not name `prikk unlock`**, which refuses such a holder.
#[test]
fn a_lock_held_by_a_running_process_names_waiting_not_unlock() {
    let bundle = bundle_of_a_sealed_repository();
    for case in cases(&bundle) {
        let repo = repository_for(case.stage);
        let lock = (case.path)(&repo);
        let holder = Command::new("sleep").arg("60").spawn().unwrap();
        let pid = holder.id();
        plant(
            &lock,
            &prikk_store::lock_body_naming_running_process_for_test(case.kind, pid),
        );
        let refused = run(&repo, &case.command, "1");
        stop(holder);
        let said = text(&refused);
        assert_eq!(refused.status.code(), Some(1), "{}: {said}", case.label);
        assert!(said.contains("lock conflict:"), "{}: {said}", case.label);
        assert!(
            said.contains(&format!(
                "its holder, pid {pid}, appears to be running: wait for that process to finish, then run the command again"
            )),
            "{}: names waiting: {said}",
            case.label
        );
        assert!(
            said.contains(&format!(
                "(waited 1 s: pid {pid} still appears to be running)"
            )),
            "{}: and the words for the wait: {said}",
            case.label
        );
        assert!(
            !said.contains("prikk unlock"),
            "{}: and does not send the reader to `prikk unlock`: {said}",
            case.label
        );
    }
}

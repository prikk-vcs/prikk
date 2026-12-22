//! 0.70.0 Series 4, Part 4b, 4.2: **a restore adopts on the first run.** A fresh `init`, then `trust import` of a record in which key K is retired, then `archive import --adopt`: the first run
//! landed `remotes/heads/main` (*ref-update … has no trusted MAINTAINER signature*) and the same command again adopted it (measured by the architect on 0.62.0 to 0.69.0, external 090).
//!
//! **The cause:** the import loaded the receiver's trust policy once, before any block was stored. The policy makes the walk of a retired key's point **once, when the first object that key signed is
//! judged, and keeps it for the run** (`trust::retired`), and the first such object was judged by a refusal that runs *before the first write* (`refuse_forged_publication_signatures_before_admission`):
//! the store held none of the archive's blocks, so the walk reached the point's own tip block and nothing below it. Stage 3 asked that same policy whether K's signature counts on the RefUpdates it
//! adopts, and the answer was no for the whole run. **The fix:** stage 3 judges with a policy loaded after stage 1, which has made no walk yet.
//!
//! **The two points** (K retired at the branch's tip, which the archive's blocks reach, and moved earlier than K's last blocks, which they do not):
//! - reached: the first run adopts, `verify` 0, the second run finds the branch already there;
//! - not reached (format 11, `retire --at`): both runs land `remotes/heads/main` and say that K was **retired** and **the point does not reach** the object (B4's sentence), not a key never adopted.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::support;
use prikk_store::MaintainerSigner as _;

pub(super) const K_ID: &str = "s4b-k";
pub(super) const K_SEED: [u8; 32] = [0x22; 32];

pub(super) fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// `commit` and `seal` of one file under the maintainer key `key_id`.
fn generation_by(repo: &Path, path: &str, key_id: &str, seed: &[u8; 32]) {
    std::fs::write(repo.join(path), format!("{path}\n")).unwrap();
    support::ok(&support::commit(repo, "heads/main", path), "commit");
    support::ok(
        &support::prikk(repo)
            .env("PRIKK_MAINTAINER_KEY_ID", key_id)
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(seed)),
            )
            .args(["seal", "--allow-no-audit", "--ref", "heads/main"])
            .output()
            .unwrap(),
        &format!("seal {path} under {key_id}"),
    );
}

/// The newest block of `heads/main` (the first 64-digit id `log` prints).
fn tip(repo: &Path) -> String {
    let log = support::prikk(repo)
        .args(["log", "--ref", "heads/main", "--limit", "1"])
        .output()
        .unwrap();
    support::ok(&log, "log");
    String::from_utf8_lossy(&log.stdout)
        .split(|c: char| !c.is_ascii_hexdigit())
        .find(|word| word.len() == 64)
        .expect("log names a block")
        .to_string()
}

pub(super) struct Backup {
    pub(super) trust_record: PathBuf,
    pub(super) archive: PathBuf,
    /// The source repository (0.70.0 Series 4b-fix: a bundle is exported from it).
    pub(super) source_repo: PathBuf,
}

/// A source whose `heads/main` is a1 (the fixed maintainer), k1 and k2 (key K), a2 (the fixed maintainer); K retired. With `move_to_k1` the retirement's point is then moved to the block of k1
/// (format 11), so that k2 is past it. Returns the trust record and the archive a restore reads.
pub(super) fn source(tag: &str, move_to_k1: bool) -> Backup {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "a1.txt", b"a1\n", "a1");
    let signer = prikk_store::Ed25519MaintainerSigner::from_seed(K_ID, &K_SEED).unwrap();
    support::ok(
        &support::prikk(&repo)
            .args([
                "trust",
                "maintainer",
                "add",
                "--key-id",
                K_ID,
                "--public-key",
                &support::hex(&signer.public_key_bytes()),
            ])
            .output()
            .unwrap(),
        "adopt K",
    );
    generation_by(&repo, "k1.txt", K_ID, &K_SEED);
    let k1 = tip(&repo);
    generation_by(&repo, "k2.txt", K_ID, &K_SEED);
    generation_by(
        &repo,
        "a2.txt",
        support::MAINTAINER_KEY_ID,
        &support::MAINTAINER_SEED,
    );
    support::ok(
        &support::prikk(&repo)
            .args(["trust", "maintainer", "retire", "--key-id", K_ID])
            .output()
            .unwrap(),
        "retire K at the tips",
    );
    if move_to_k1 {
        support::ok(
            &support::prikk(&repo)
                .args(["format", "upgrade", "--to", "11"])
                .output()
                .unwrap(),
            "format upgrade --to 11",
        );
        support::ok(
            &support::prikk(&repo)
                .args(["trust", "maintainer", "retire", "--key-id", K_ID, "--at"])
                .arg(format!("heads/main={k1}"))
                .output()
                .unwrap(),
            "move K's point to k1",
        );
    }
    let trust_record =
        std::env::temp_dir().join(format!("s4b-{tag}-{}.trust", support::unique_suffix()));
    let archive =
        std::env::temp_dir().join(format!("s4b-{tag}-{}.prepo", support::unique_suffix()));
    support::ok(
        &support::prikk(&repo)
            .args(["trust", "export"])
            .arg(&trust_record)
            .output()
            .unwrap(),
        "trust export",
    );
    support::ok(
        &support::prikk(&repo)
            .args(["archive", "export"])
            .arg(&archive)
            .output()
            .unwrap(),
        "archive export",
    );
    Backup {
        trust_record,
        archive,
        source_repo: repo,
    }
}

/// A fresh repository that has restored the trust record, and nothing else (no key of its own).
pub(super) fn restoring(tag: &str, backup: &Backup, format_11: bool) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    if format_11 {
        support::ok(
            &support::prikk(&repo)
                .args(["format", "upgrade", "--to", "11"])
                .output()
                .unwrap(),
            "format upgrade --to 11",
        );
    }
    support::ok(
        &support::prikk(&repo)
            .args(["trust", "import"])
            .arg(&backup.trust_record)
            .output()
            .unwrap(),
        "trust import",
    );
    repo
}

fn adopt(repo: &Path, backup: &Backup) -> Output {
    support::prikk(repo)
        .args(["archive", "import"])
        .arg(&backup.archive)
        .arg("--adopt")
        .output()
        .unwrap()
}

pub(super) fn has_local_branch(repo: &Path) -> bool {
    let list = support::prikk(repo)
        .args(["branch", "list"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&list.stdout).lines().any(|line| {
        line.trim_start_matches(['*', ' '])
            .starts_with("heads/main")
    })
}

/// **The measured case.** K retired at the tips, a point the archive's own blocks reach: the first run adopts, with `verify` 0 and the files written; the second finds it already there.
/// Perturb: stage 3 judges with the policy loaded before stage 1 (the shadowing `load_maintainer_trust_policy_or_empty` removed): red, the first run lands `remotes/heads/main`.
#[test]
fn a_restore_with_a_retired_key_adopts_on_the_first_run() {
    let backup = source("s4b-reached-source", false);
    let repo = restoring("s4b-reached", &backup, false);
    let first = adopt(&repo, &backup);
    let said = text(&first);
    assert_eq!(first.status.code(), Some(0), "{said}");
    assert!(
        said.contains("heads/main: adopted as a local branch"),
        "the first run adopts: {said}"
    );
    assert!(
        !said.contains("no trusted MAINTAINER signature"),
        "no sentence that reads as distrust of the backup: {said}"
    );
    assert!(has_local_branch(&repo), "heads/main is a local branch");
    assert!(
        repo.join("a2.txt").exists() && repo.join("k2.txt").exists(),
        "the files of the tip are written"
    );
    assert_eq!(support::verify(&repo).status.code(), Some(0));
    let again = text(&adopt(&repo, &backup));
    assert!(
        !again.contains("no trusted MAINTAINER signature"),
        "the second run is not a retry of the first: {again}"
    );
    assert_eq!(support::verify(&repo).status.code(), Some(0));
}

/// **A point the archive's own blocks do not reach** (K's point moved to k1, so k2 is past it): the first run **still refuses**, and says what is true: K was retired and the point does not reach the
/// object (B4's sentence), not that a key was never adopted. Nothing is adopted and `verify` is 0. The second run says the same.
/// Perturb: the archive route stops asking the policy for `after_retirement` (the plain *has no trusted MAINTAINER signature* sentence): red.
#[test]
fn a_restore_past_the_retirement_point_still_refuses_and_says_it_was_retired() {
    let backup = source("s4b-past-source", true);
    let repo = restoring("s4b-past", &backup, true);
    for run in ["first", "second"] {
        let out = adopt(&repo, &backup);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(0), "{run}: {said}");
        assert!(
            said.contains("landed as remotes/heads/main"),
            "{run}: not adopted: {said}"
        );
        assert!(
            said.contains("retired") && said.contains("the point does not reach it"),
            "{run}: the sentence names the retirement and the point: {said}"
        );
        assert!(
            !said.contains("has not adopted that key"),
            "{run}: not the sentence for a key never adopted: {said}"
        );
        assert!(
            !has_local_branch(&repo),
            "{run}: nothing is adopted past the point"
        );
        assert_eq!(support::verify(&repo).status.code(), Some(0), "{run}");
    }
}

//! 0.64.0 C2, through the compiled binary: **`verify` and `doctor` judge a commit-index entry that disagrees with its file by what `commit` would do with it.** One it would trust
//! (every stat field matches the file, and the recorded hash is the current branch's) is **exit 1 in both**: the file's edit would be left out of the commit. Every other one is a
//! **warning, exit 0, in both**: `commit` reads the file again. Until 0.64.0 `verify` failed on both and `doctor` on neither.
//!
//! **Red control** (`.git-exclude/logs/0.64.0-series-1b/c2-red.log`): every disagreeing entry judged as trusted.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;

use super::v063s2a5_the_trust_anchor::{run, text};
use crate::support;
use crate::support::json::{Value, parse};

const CODE: &str = "PRIKK-DOCTOR-COMMIT-INDEX-DIVERGENCE";
const WARNING: &str = "warning: commit-index entry for a.txt records content hash";

fn index(repo: &Path) -> std::path::PathBuf {
    repo.join(".prikk/cache/commit-index.v2")
}

fn line_of(repo: &Path, name: &str) -> String {
    std::fs::read_to_string(index(repo))
        .unwrap()
        .lines()
        .find(|line| line.starts_with(&format!("{name}\t")))
        .unwrap()
        .to_string()
}

fn set_hash(repo: &Path, name: &str, hash: &str) {
    let line = line_of(repo, name);
    let kept = line.rsplit_once('\t').unwrap().0;
    let text = std::fs::read_to_string(index(repo)).unwrap();
    std::fs::write(index(repo), text.replace(&line, &format!("{kept}\t{hash}"))).unwrap();
}

/// A repository with `a.txt` committed (queued) and its entry recorded.
pub(super) fn with_a_cached(tag: &str) -> std::path::PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    std::fs::write(repo.join("a.txt"), "alpha\n").unwrap();
    support::backdate_mtime(&repo.join("a.txt"));
    support::ok(&support::commit(&repo, "heads/main", "a"), "commit a");
    repo
}

/// Rewrite `a.txt` and leave the cache saying it is unchanged: rebuild from the new bytes, then put the old content's hash back. This is what a file system that keeps no change
/// time leaves after a rewrite with the same size and modification time.
pub(super) fn make_the_entry_hide_a_rewrite(repo: &Path) {
    let old = line_of(repo, "a.txt")
        .rsplit('\t')
        .next()
        .unwrap()
        .to_string();
    std::fs::write(repo.join("a.txt"), "omega\n").unwrap();
    support::backdate_mtime(&repo.join("a.txt"));
    support::ok(&run(repo, &["doctor", "--rebuild-caches"]), "rebuild");
    set_hash(repo, "a.txt", &old);
}

/// `(verify's exit, doctor's exit, doctor's severity for the code)`, with the JSON and text forms held to each other.
fn judged(repo: &Path) -> (i32, i32, String) {
    let verify = run(repo, &["verify"]);
    let verify_json = parse(&String::from_utf8_lossy(
        &run(repo, &["verify", "--format", "json"]).stdout,
    ));
    let warned = text(&verify).matches(WARNING).count();
    assert_eq!(
        verify_json
            .get("warning_counts")
            .get("commit_index_stale_entries"),
        &Value::Number(warned.to_string()),
        "{}",
        text(&verify)
    );
    let doctor = run(repo, &["doctor", "--format", "json"]);
    let document = parse(&String::from_utf8_lossy(&doctor.stdout));
    let mine: Vec<&Value> = document
        .get("issues")
        .as_array()
        .iter()
        .filter(|issue| issue.get("code").as_str() == CODE)
        .collect();
    assert_eq!(mine.len(), 1, "{}", text(&doctor));
    assert!(
        text(&doctor).contains("--rebuild-caches"),
        "{}",
        text(&doctor)
    );
    (
        verify.status.code().unwrap(),
        doctor.status.code().unwrap(),
        mine[0].get("severity").as_str().to_string(),
    )
}

#[test]
fn an_entry_commit_reads_again_is_a_warning_in_both() {
    let repo = with_a_cached("v064-c2-reread");
    set_hash(&repo, "a.txt", &"0".repeat(64));
    assert_eq!(judged(&repo), (0, 0, "warning".to_string()));
    let said = text(&run(&repo, &["verify"]));
    assert!(said.contains(WARNING), "{said}");
    assert!(
        said.contains("commit-index divergences: 0 that `commit` would trust, 1 it reads again"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(repo);
}

/// The baseline hash here is a queued commit's, then a sealed one's. A repair is not refused over it, and the rebuild cures it.
#[test]
fn an_entry_commit_would_trust_is_exit_1_in_both_and_blocks_no_repair() {
    for sealed in [false, true] {
        let repo = with_a_cached("v064-c2-trusted");
        if sealed {
            support::ok(&support::seal(&repo, "heads/main"), "seal");
        }
        make_the_entry_hide_a_rewrite(&repo);
        assert_eq!(
            judged(&repo),
            (1, 1, "error".to_string()),
            "sealed {sealed}"
        );
        let said = text(&run(&repo, &["verify"]));
        assert!(
            said.contains(
                "commit-index divergences: 1 that `commit` would trust, 0 it reads again"
            ),
            "{said}"
        );
        let repair = run(&repo, &["doctor", "--repair-tails"]);
        assert!(
            !text(&repair).contains("doctor repair refused"),
            "{}",
            text(&repair)
        );
        support::ok(&run(&repo, &["doctor", "--rebuild-caches"]), "rebuild");
        support::ok(&run(&repo, &["verify"]), "verify");
        support::ok(&run(&repo, &["doctor"]), "doctor");
        let _ = std::fs::remove_dir_all(repo);
    }
}

/// Where the current branch cannot be resolved there is no baseline to judge by, and a disagreeing entry counts as trusted.
#[test]
fn with_no_baseline_to_judge_by_the_entry_counts_as_trusted() {
    let repo = with_a_cached("v064-c2-unjudged");
    set_hash(&repo, "a.txt", &"0".repeat(64));
    std::fs::write(repo.join(".prikk/current-branch"), "not a branch\n").unwrap();
    assert_eq!(judged(&repo), (1, 1, "error".to_string()));
    let _ = std::fs::remove_dir_all(repo);
}

//! 0.71.0 Series 3f (addendum 1): **a lost object index is not a lost history.** With `containers/index.container` missing, or cut at an entry, `commit`, `log`, `verify` and `doctor` used to say
//! *heads/main names RefState …, which this repository does not hold; no command repairs a missing RefState in place: restore a sound copy*, and that unsealed work is made again -- in a repository where
//! `prikk doctor --repair-index` cures it with nothing lost. Now, where a container holds a record of the object, the sentence says that the object index lost it and names the repair; where **no**
//! container holds it, it says what it said.
//!
//! The control: the command the sentence names is run, then `commit`, `seal` and `verify` 0, and the queued commit is still there.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use crate::support;

const INDEX_ENTRY: usize = 133;

fn run(repo: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = support::prikk(repo).args(args).output().unwrap();
    (
        output.status.code(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}

/// Two sealed generations and one queued commit (`QUEUEDCOMMIT`) after the last seal.
fn repo_with_a_queued_commit(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"a\n", "a");
    support::generation(&repo, "heads/main", "b.txt", b"b\n", "b");
    std::fs::write(repo.join("q.txt"), "queued\n").unwrap();
    support::ok(
        &support::commit(&repo, "heads/main", "QUEUEDCOMMIT"),
        "the queued commit",
    );
    repo
}

const CURE: &str = "run `prikk doctor --repair-index`";
const INDEX_LOST: &str = "which the object index does not list although a container holds it";

#[test]
fn a_missing_or_cut_object_index_says_it_lost_the_object_and_the_repair_cures_it() {
    for how in ["missing", "cut 1 entry", "cut 3 entries", "cut 8 entries"] {
        let repo = repo_with_a_queued_commit(&format!("s3f-{}", how.replace(' ', "-")));
        let index = repo.join(".prikk/containers/index.container");
        match how {
            "missing" => std::fs::remove_file(&index).unwrap(),
            other => {
                let entries: usize = other.split(' ').nth(1).unwrap().parse().unwrap();
                let bytes = std::fs::read(&index).unwrap();
                std::fs::write(&index, &bytes[..bytes.len() - entries * INDEX_ENTRY]).unwrap();
            }
        }
        std::fs::write(repo.join("z.txt"), "z\n").unwrap();

        // `commit`, `log` and `verify` say that the index lost it, and name the repair; none says that nothing can be done.
        let commit = support::commit(&repo, "heads/main", "zz");
        let commit_text = format!(
            "{}{}",
            String::from_utf8_lossy(&commit.stdout),
            String::from_utf8_lossy(&commit.stderr)
        );
        let seal = support::seal(&repo, "heads/main");
        let seal_text = format!(
            "{}{}",
            String::from_utf8_lossy(&seal.stdout),
            String::from_utf8_lossy(&seal.stderr)
        );
        let mut said = vec![
            ("commit", commit.status.code(), commit_text),
            ("seal", seal.status.code(), seal_text),
        ];
        for (what, args) in [("verify", vec!["verify"]), ("doctor", vec!["doctor"])] {
            let (code, text) = run(&repo, &args);
            said.push((what, code, text));
        }
        for (what, code, text) in said {
            assert_ne!(code, Some(0), "{how}: {what} refuses\n{text}");
            assert!(
                text.contains(CURE) && text.contains("a container holds it"),
                "{how}: {what} says the index lost it and names the repair\n{text}"
            );
            assert!(
                !text.contains("no command repairs a missing RefState in place"),
                "{how}: {what} does not say that nothing can be done\n{text}"
            );
        }
        // `verify`'s typed way out: the repair is a command.
        // Where the RefState itself is the lost entry, the typed way out is the repair; a cut that lost only a blob says it in the connectivity sentence above.
        if how == "missing" {
            let (_, json) = run(&repo, &["verify", "--format", "json"]);
            assert!(
                json.contains("\"kind\": \"ref-state-index-lost\"")
                    || json.contains("\"kind\":\"ref-state-index-lost\""),
                "{how}: the way out is ref-state-index-lost\n{json}"
            );
            assert!(
                json.contains("\"doctor\"") && json.contains("\"--repair-index\""),
                "{how}: its repair is a command\n{json}"
            );
            assert!(
                !json.contains("ref-state-missing"),
                "{how}: and not ref-state-missing\n{json}"
            );
        }

        // The command the sentence names, then the work goes on and nothing was lost.
        let (code, text) = run(&repo, &["doctor", "--repair-index"]);
        assert_eq!(code, Some(0), "{how}: the repair\n{text}");
        assert_eq!(support::verify(&repo).status.code(), Some(0), "{how}");
        support::ok(
            &support::commit(&repo, "heads/main", "zz"),
            &format!("{how}: commit"),
        );
        support::ok(&support::seal(&repo, "heads/main"), &format!("{how}: seal"));
        assert_eq!(support::verify(&repo).status.code(), Some(0), "{how}");
        let (_, log) = run(&repo, &["log"]);
        assert!(
            log.contains("QUEUEDCOMMIT"),
            "{how}: the queued commit is still there\n{log}"
        );
    }
}

/// The control: where **no container** holds the RefState (every container empty, and the index gone), the sentence is the one before, and the repair is not offered.
#[test]
fn an_object_no_container_holds_is_still_the_sound_copy() {
    let repo = repo_with_a_queued_commit("s3f-none");
    std::fs::remove_file(repo.join(".prikk/containers/index.container")).unwrap();
    std::fs::write(repo.join(".prikk/containers/ref-state/a.container"), b"").unwrap();
    let (code, text) = run(&repo, &["log"]);
    assert_ne!(code, Some(0), "{text}");
    assert!(
        text.contains("no command repairs a missing RefState in place")
            && !text.contains(INDEX_LOST),
        "{text}"
    );
    let (_, json) = run(&repo, &["verify", "--format", "json"]);
    assert!(
        json.contains("ref-state-missing") && !json.contains("ref-state-index-lost"),
        "{json}"
    );
}

//! 0.71.0 Series 1b, item 5: **`refusal-v1`'s `refusal` is `unsupported-repository-format` for a repository whose `.prikk/FORMAT` marker holds a number this prikk does not read**, in every command
//! with a JSON form that opens the repository (0.70.0 printed the fallback `refused`; `cat` and `extract` printed `not-a-repository`). The id does not say *newer*: the number may be a newer
//! prikk's, and the sentence says so, as it always did.
//!
//! The raisers of `PrikkError::UnsupportedFormatVersion` were listed first (`.git-exclude/logs/0.71.0-series-1/`): **one** is about the repository's format (the marker reader); eight read a
//! record's own version (the WAL, a container, the pointer index, the received index, a generation, an index, the commit witness) and one an envelope's schema version of `0`. Those keep
//! the variant and the fallback id; the marker has a variant of its own (`UnsupportedRepositoryFormat`), with the same sentence.
//!
//! **Red control:** the marker reader raising `UnsupportedFormatVersion` again: every command below prints `refused` (`cat` and `extract`, `not-a-repository`).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;
use std::path::Path;

const ID: &str = "unsupported-repository-format";

fn refusal_id(repo: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = support::prikk(repo)
        .args(args)
        .args(["--format", "json"])
        .output()
        .unwrap();
    let json = support::json::parse(&String::from_utf8_lossy(&out.stdout));
    (
        out.status.code(),
        json.get("refusal").as_str().to_string(),
        json.get("message").as_str().to_string(),
    )
}

fn repository_with_marker(tag: &str, marker: &[u8]) -> std::path::PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    std::fs::write(repo.join(".prikk").join("FORMAT"), marker).unwrap();
    repo
}

/// The commands with a JSON form that open the repository: the generic seam, `cat`, `extract`, and the two commands that carry their own ids (`archive`, `bundle`).
#[test]
fn every_command_with_a_json_form_prints_the_id_for_a_marker_this_prikk_does_not_read() {
    let repo = repository_with_marker("s1b-format-99", b"99\n");
    let somewhere = support::unique_repo("s1b-format-99-out");
    let dest = somewhere.join("x");
    let dest = dest.to_str().unwrap();
    for args in [
        vec!["status"],
        vec!["verify"],
        vec!["doctor"],
        vec!["log"],
        vec!["tree"],
        vec!["worktree-status"],
        vec!["format", "show"],
        vec!["trust", "maintainer", "list"],
        vec!["trust", "author", "list"],
        vec!["unlock"],
        vec!["cat", "--path", "a.txt"],
        vec!["extract", dest],
        vec!["archive", "export", dest],
    ] {
        let (code, id, message) = refusal_id(&repo, &args);
        assert_eq!(code, Some(1), "{args:?}");
        assert_eq!(id, ID, "{args:?}: {message}");
        assert!(
            message.contains("unsupported format version: 99"),
            "{args:?}: the sentence is the one it always was: {message}"
        );
    }
}

/// A marker that is **not a number** (empty, or words) is damage, not an unsupported format: it keeps `damaged-repository`; and a number this prikk reads does not refuse at all.
#[test]
fn a_damaged_marker_keeps_its_id_and_a_marker_that_is_read_is_not_refused() {
    for (tag, marker) in [("empty", &b""[..]), ("words", &b"abc\n"[..])] {
        let repo = repository_with_marker(&format!("s1b-format-{tag}"), marker);
        let (code, id, message) = refusal_id(&repo, &["status"]);
        assert_eq!(code, Some(1), "{tag}");
        assert_eq!(id, "damaged-repository", "{tag}: {message}");
    }
    let repo = support::unique_repo("s1b-format-read");
    support::init(&repo);
    let out = support::prikk(&repo)
        .args(["status", "--format", "json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
}

/// `init` over a repository whose marker it does not read is **not changed** (it is an integrity refusal of its own, not a raiser of `UnsupportedFormatVersion`; reported, not decided).
#[test]
fn init_over_an_unread_marker_is_the_refusal_it_was() {
    let repo = repository_with_marker("s1b-format-init", b"99\n");
    let (code, id, _message) = refusal_id(&repo, &["init"]);
    assert_eq!(code, Some(1));
    assert_eq!(id, "damaged-repository");
}

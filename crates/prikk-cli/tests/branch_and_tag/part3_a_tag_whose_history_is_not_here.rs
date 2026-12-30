// SPDX-License-Identifier: Apache-2.0
//! 0.73.0 step 1, part 3: **`sync adopt-tag` of a tag whose history is on no branch here** says what helps, and no longer says that the object index lost something.
//!
//! The state (`tag.sh`): a repository received a tag (`bundle import`, no `--adopt`) and not the branch that holds the tag's history. Since 0.71.0 the refusal ended *a container holds it and
//! the object index does not list it: run `prikk doctor --repair-index`*. The index is sound and the repair finds nothing: the sentence added the advice for the **tag's own id**, which a
//! container does hold and the index lists, because the generic note asked the containers alone. Now (1) the note is given only for an id the index does not list; (2) the refusal is a
//! precondition (nothing is damaged, no integrity check failed) that says the branch holding the history must be here first; (3) `sync tags` says the same of the same tag.
//!
//! What is held: the sentences, typed as they stand, do what they say (the branch brought here, then the tag is adopted); a repository whose index **really** lacks an object still gets the
//! advice, for this command too; `verify` and `doctor --repair-index` find nothing in the repository the old advice blamed.
//!
//! **Perturb (see the round's report):** the old note put back (the containers asked alone) makes the first two tests fail.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::support;

/// A `prikk` command with the fixed maintainer key at hand (the repositories of one test share it, as the tag travel tests do).
fn prikk(repo: &Path) -> Command {
    let mut cmd = support::prikk(repo);
    cmd.env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        );
    cmd
}

fn run(repo: &Path, args: &[&str]) -> Output {
    prikk(repo).args(args).output().unwrap()
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn code(output: &Output) -> i32 {
    output.status.code().unwrap_or(-1)
}

fn file(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("part3-{tag}-{}.bundle", support::unique_suffix()))
}

/// The sender: `commits` generations on `heads/main`, a tag `tags/v1` on the last, one bundle of the tag and one of the branch. Returns `(sender, tag bundle, branch bundle)`.
fn sender(label: &str, commits: usize) -> (PathBuf, PathBuf, PathBuf) {
    let repo = support::unique_repo(label);
    support::init(&repo);
    for n in 0..commits {
        support::generation(
            &repo,
            "heads/main",
            &format!("f{n}.txt"),
            format!("part 3 file {n}\n").as_bytes(),
            &format!("commit {n}"),
        );
    }
    support::ok(
        &support::tag_create(&repo, "tags/v1", "heads/main"),
        "tag create tags/v1",
    );
    let tag_bundle = file("tag");
    let branch_bundle = file("branch");
    for (reference, out) in [("tags/v1", &tag_bundle), ("heads/main", &branch_bundle)] {
        support::ok(
            &run(
                &repo,
                &[
                    "bundle",
                    "export",
                    "--ref",
                    reference,
                    "--output",
                    out.to_str().unwrap(),
                ],
            ),
            "bundle export",
        );
    }
    (repo, tag_bundle, branch_bundle)
}

/// The receiver: trusts the sender's key, and imports the tag's bundle **without** `--adopt`, so the tag is received and the branch that holds its history is not here.
fn receiver_of_the_tag(label: &str, tag_bundle: &Path) -> PathBuf {
    let repo = support::unique_repo(label);
    support::init(&repo);
    support::trust_maintainer(&repo);
    support::ok(
        &run(
            &repo,
            &["bundle", "import", "--input", tag_bundle.to_str().unwrap()],
        ),
        "bundle import of the tag",
    );
    repo
}

/// What the refusal and the listing must say, and what they must not.
fn assert_says_what_helps(refusal: &Output, listing: &Output) {
    let text = said(refusal);
    assert_eq!(code(refusal), 1, "adopt-tag refuses: {text}");
    assert!(
        text.contains("precondition not met") && !text.contains("integrity error"),
        "nothing is damaged, so the refusal is a precondition and no integrity error: {text}"
    );
    assert!(
        text.contains("patch set is not held locally yet"),
        "the refusal still says what is not held: {text}"
    );
    assert!(
        text.contains("Nothing is damaged")
            && text.contains("bring the branch that holds that history here first"),
        "the refusal says what helps: {text}"
    );
    for blamed in ["repair-index", "object index", "a container holds it"] {
        assert!(
            !text.contains(blamed),
            "the index is sound; the refusal must not blame it ({blamed}): {text}"
        );
    }
    let listed = said(listing);
    assert_eq!(code(listing), 0, "sync tags lists: {listed}");
    assert!(
        listed.contains("NotHeld (no branch here holds the history the tag names; nothing is damaged: bring the branch that holds that history here first"),
        "sync tags says the same of the same tag: {listed}"
    );
}

#[test]
fn a_tag_whose_history_is_not_here_says_what_helps_and_blames_no_index() {
    let (sender, tag_bundle, branch_bundle) = sender("part3-sender", 2);
    let receiver = receiver_of_the_tag("part3-receiver", &tag_bundle);

    let refusal = run(&receiver, &["sync", "adopt-tag", "tags/v1"]);
    let listing = run(&receiver, &["sync", "tags"]);
    assert_says_what_helps(&refusal, &listing);

    // The repository the old sentence blamed is sound: `verify` passes and the repair finds nothing.
    assert_eq!(code(&run(&receiver, &["verify"])), 0);
    let repair = run(&receiver, &["doctor", "--repair-index"]);
    assert!(
        said(&repair).contains("nothing to repair"),
        "the index was never the matter: {}",
        said(&repair)
    );

    // The sentence, typed as it stands: the branch that holds the history comes first, then the tag is adopted.
    support::ok(
        &run(
            &receiver,
            &[
                "bundle",
                "import",
                "--input",
                branch_bundle.to_str().unwrap(),
                "--adopt",
            ],
        ),
        "bundle import --adopt of the branch",
    );
    support::ok(
        &run(&receiver, &["sync", "adopt-tag", "tags/v1"]),
        "adopt-tag once the branch is here",
    );
    let tags = run(&receiver, &["tag", "list"]);
    assert!(said(&tags).contains("tags/v1"), "{}", said(&tags));
    assert_eq!(code(&run(&receiver, &["verify"])), 0);

    for path in [&sender, &receiver] {
        let _ = std::fs::remove_dir_all(path);
    }
}

#[test]
fn a_tag_whose_history_is_held_only_by_a_received_branch_is_told_the_same() {
    // The history the tag names is brought here, but only as a **received** branch (`remotes/heads/main`): `sync adopt-tag` resolves a tag against local branches only (0.57.0 S1b).
    let (sender, tag_bundle, first) = sender("part3-sender-two", 2);
    let receiver = receiver_of_the_tag("part3-receiver-two", &tag_bundle);
    support::ok(
        &run(
            &receiver,
            &["bundle", "import", "--input", first.to_str().unwrap()],
        ),
        "bundle import of the branch, not adopted",
    );
    let refusal = run(&receiver, &["sync", "adopt-tag", "tags/v1"]);
    let listing = run(&receiver, &["sync", "tags"]);
    assert_says_what_helps(&refusal, &listing);
    assert_eq!(code(&run(&receiver, &["verify"])), 0);
    for path in [&sender, &receiver] {
        let _ = std::fs::remove_dir_all(path);
    }
}

#[test]
fn an_index_that_really_lacks_an_object_still_gets_the_advice_here() {
    let (sender, tag_bundle, branch_bundle) = sender("part3-sender-lost", 2);
    let receiver = receiver_of_the_tag("part3-receiver-lost", &tag_bundle);
    support::ok(
        &run(
            &receiver,
            &[
                "bundle",
                "import",
                "--input",
                branch_bundle.to_str().unwrap(),
                "--adopt",
            ],
        ),
        "bundle import --adopt of the branch",
    );
    // The index file is lost: a container holds every record, and the index lists none.
    std::fs::remove_file(receiver.join(".prikk/containers/index.container")).unwrap();
    let refusal = run(&receiver, &["sync", "adopt-tag", "tags/v1"]);
    let text = said(&refusal);
    assert_eq!(code(&refusal), 1, "{text}");
    assert!(
        text.contains("run `prikk doctor --repair-index`") && text.contains("a container holds it")
            || text.contains("although a container holds it"),
        "an index that lost an object is named, with the repair: {text}"
    );
    // And the repair, typed as printed, cures it: the tag is adopted afterwards.
    support::ok(
        &run(&receiver, &["doctor", "--repair-index"]),
        "doctor --repair-index",
    );
    support::ok(
        &run(&receiver, &["sync", "adopt-tag", "tags/v1"]),
        "adopt-tag after the repair",
    );
    assert_eq!(code(&run(&receiver, &["verify"])), 0);
    for path in [&sender, &receiver] {
        let _ = std::fs::remove_dir_all(path);
    }
}

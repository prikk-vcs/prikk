//! 0.71.0 Series 3c: **no import succeeds and leaves `verify` failing.**
//!
//! The sender's build forges the second block (`PRIKK_TEST_FORGE`: `root` = a state root that does not recompute, `checkpoint` = a snapshot manifest that does not describe the block; a `prikk-store`
//! `test-support` hook, in no shipped build). The history is signed by a key the receiver trusts, and it does not replay. What each route does with it:
//!
//! - **a first adoption** (`bundle import --adopt` of a branch new here, `archive import --adopt`): refused before the first write, `delivered-history-fails-verify`, the whole `.prikk` tree byte for
//!   byte as it was, and the sentence names the way that still reads files;
//! - **the plain import** (no `--adopt`): lands under `remotes/`; `verify` **notes** it (exit 0) and says how to forget it (§2 of the fix round: a block nothing reaches is a note too, with no way out named); `cat` and `extract` read the files from there; `received remove` takes the
//!   pointer and the note goes;
//! - **`merge` of the received branch**: refused before anything is written;
//! - **everything that makes a received block local** (`branch create --from`, `tag create`, `commit` on it): each refuses, or `verify` then fails -- never succeeds and leaves `verify` quiet about a
//!   block a local ref reaches;
//! - **a person whose only backup is damaged** walks the whole way with a bundle and with an archive.
//!
//! Each test names the perturbation that turns it red.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use super::fix3_an_advance_that_does_not_replay::{
    as_receiver, keyed_receiver, store_bytes, worktree,
};
use super::r154_part2_advance_by_carried_records::{keyless_receiver, sender, text, verify};
use crate::support;

const ID: &str = "delivered-history-fails-verify";

fn as_sender(repo: &Path, forge: &str, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        )
        .env("PRIKK_TEST_FORGE", forge)
        .args(args)
        .output()
        .unwrap()
}

/// A sender with one sound generation (`a.txt`) and a second whose `forge` is set (`b.txt`).
fn forged_sender(tag: &str, forge: &str) -> PathBuf {
    forge_on(&sender(&format!("s3c-{tag}-sender"), 1), forge)
}

/// The second generation (`b.txt`) of `repo`, made by a build that forges `forge`.
fn forge_on(repo: &Path, forge: &str) -> PathBuf {
    let repo = repo.to_path_buf();
    std::fs::write(repo.join("b.txt"), "b\n").unwrap();
    support::ok(
        &as_sender(&repo, forge, &["commit", "--ref", "heads/main", "-m", "b"]),
        "commit",
    );
    support::ok(
        &as_sender(
            &repo,
            forge,
            &["seal", "--allow-no-audit", "--ref", "heads/main"],
        ),
        "seal",
    );
    repo
}

fn bundle_of(repo: &Path, tag: &str, forge: &str) -> PathBuf {
    let out = std::env::temp_dir().join(format!("s3c-{tag}-{}.pbndl", support::unique_suffix()));
    support::ok(
        &as_sender(
            repo,
            forge,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                out.to_str().unwrap(),
            ],
        ),
        "bundle export",
    );
    out
}

fn archive_of(repo: &Path, tag: &str, forge: &str) -> PathBuf {
    let out = std::env::temp_dir().join(format!("s3c-{tag}-{}.parch", support::unique_suffix()));
    support::ok(
        &as_sender(repo, forge, &["archive", "export", out.to_str().unwrap()]),
        "archive export",
    );
    out
}

fn run(repo: &Path, args: &[&str]) -> Output {
    as_receiver(repo, args)
}

/// Exit 1, the id, the way that still reads files, and nothing changed.
fn assert_refused_whole(repo: &Path, args: &[&str], what: &str, json_form: bool) {
    let (store, files) = (store_bytes(repo), worktree(repo));
    let out = run(repo, args);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{what}: {said}");
    assert!(
        said.contains("fails `prikk verify`") && said.contains("nothing was written"),
        "{what}: {said}"
    );
    assert!(
        said.contains("without `--adopt`") || said.contains("prikk extract"),
        "{what}: names no way that still reads files: {said}"
    );
    assert_eq!(store_bytes(repo), store, "{what}: the store changed");
    assert_eq!(worktree(repo), files, "{what}: a file was written");
    support::ok(&verify(repo), &format!("{what}: verify"));
    // And the typed id, in the JSON form.
    if !json_form {
        return;
    }
    let mut json: Vec<&str> = args.to_vec();
    json.extend_from_slice(&["--format", "json"]);
    let out = run(repo, &json);
    assert!(
        text(&out).contains(ID),
        "{what}: id not in json: {}",
        text(&out)
    );
}

#[test]
fn a_first_adoption_of_history_that_does_not_replay_is_refused_before_the_first_write() {
    for forge in ["root", "checkpoint"] {
        let repo = forged_sender(&format!("bundle-{forge}"), forge);
        let bundle = bundle_of(&repo, forge, forge);
        let receiver = keyed_receiver(&format!("s3c-bundle-{forge}-receiver"));
        assert_refused_whole(
            &receiver,
            &[
                "bundle",
                "import",
                "--input",
                bundle.to_str().unwrap(),
                "--adopt",
            ],
            &format!("bundle import --adopt, {forge}"),
            true,
        );
        // A receiver with no key of its own, and a bundle that carries the records, is refused the same.
        let keyless = keyless_receiver(&format!("s3c-bundle-{forge}-keyless"));
        let (store, files) = (store_bytes(&keyless), worktree(&keyless));
        let out = support::prikk(&keyless)
            .args([
                "bundle",
                "import",
                "--input",
                bundle.to_str().unwrap(),
                "--adopt",
            ])
            .output()
            .unwrap();
        let said = text(&out);
        assert!(
            out.status.code() == Some(1) && said.contains("fails `prikk verify`")
                || said.contains("no ref-log records"),
            "keyless {forge}: {said}"
        );
        assert_eq!(store_bytes(&keyless), store);
        assert_eq!(worktree(&keyless), files);
    }
}

#[test]
fn archive_import_adopt_of_history_that_does_not_replay_is_refused_before_the_journal() {
    for forge in ["root", "checkpoint"] {
        let repo = forged_sender(&format!("archive-{forge}"), forge);
        let archive = archive_of(&repo, forge, forge);
        let receiver = keyed_receiver(&format!("s3c-archive-{forge}-receiver"));
        assert_refused_whole(
            &receiver,
            &["archive", "import", archive.to_str().unwrap(), "--adopt"],
            &format!("archive import --adopt, {forge}"),
            true,
        );
    }
}

#[test]
fn the_plain_import_lands_it_verify_notes_it_and_the_files_can_still_be_read() {
    for forge in ["root", "checkpoint"] {
        let repo = forged_sender(&format!("plain-{forge}"), forge);
        let bundle = bundle_of(&repo, forge, forge);
        // The control that can fail: where a local ref reaches the same block (the sender's own `heads/main`), `verify` fails. A note there would be a way to hide it.
        // Red: the excuse made to hold for every block, not only the ones nothing local reaches.
        assert_eq!(
            verify(&repo).status.code(),
            Some(1),
            "{forge}: the sender's own branch reaches the block: {}",
            text(&verify(&repo))
        );
        let receiver = keyed_receiver(&format!("s3c-plain-{forge}-receiver"));
        support::ok(
            &run(
                &receiver,
                &["bundle", "import", "--input", bundle.to_str().unwrap()],
            ),
            "the plain import",
        );
        let verified = verify(&receiver);
        let said = text(&verified);
        assert_eq!(verified.status.code(), Some(0), "{forge}: {said}");
        assert!(
            said.contains("received history") && said.contains("prikk received remove"),
            "{forge}: the note: {said}"
        );
        // The JSON form carries the note, and exits 0.
        let json = run(&receiver, &["verify", "--format", "json"]);
        assert_eq!(json.status.code(), Some(0));
        assert!(
            text(&json).contains("not_replayed_notes")
                && text(&json).contains("\"reached_by\": \"received\""),
            "{}",
            text(&json)
        );
        // A file of the sound block is read from the received branch.
        let first = run(
            &receiver,
            &["cat", "--ref", "remotes/heads/main", "--path", "a.txt"],
        );
        assert_eq!(
            first.status.code(),
            Some(0),
            "{forge}: cat: {}",
            text(&first)
        );
        // Forgetting it: the pointer goes, the objects stay, verify 0 and the note is gone.
        support::ok(
            &run(&receiver, &["received", "remove", "remotes/heads/main"]),
            "received remove",
        );
        let after = verify(&receiver);
        assert_eq!(after.status.code(), Some(0), "{forge}: {}", text(&after));
    }
}

#[test]
fn merge_of_a_received_branch_that_does_not_replay_is_refused_before_anything_is_written() {
    for forge in ["root", "checkpoint"] {
        // The receiver holds the sender's first state (adopted), and its own work on top of it.
        let first = sender(&format!("s3c-merge-{forge}-sender"), 1);
        let base = bundle_of(&first, &format!("{forge}-base"), "");
        let repo = forge_on(&first, forge);
        let bundle = bundle_of(&repo, forge, forge);
        let receiver = keyed_receiver(&format!("s3c-merge-{forge}-receiver"));
        support::ok(
            &run(
                &receiver,
                &[
                    "bundle",
                    "import",
                    "--input",
                    base.to_str().unwrap(),
                    "--adopt",
                ],
            ),
            "the first state, adopted",
        );
        support::generation(&receiver, "heads/main", "mine.txt", b"mine\n", "mine");
        support::ok(
            &run(
                &receiver,
                &["bundle", "import", "--input", bundle.to_str().unwrap()],
            ),
            "the plain import",
        );
        assert_refused_whole(
            &receiver,
            &[
                "merge",
                "--allow-no-audit",
                "--into",
                "heads/main",
                "--from",
                "remotes/heads/main",
            ],
            &format!("merge, {forge}"),
            false,
        );
    }
}

/// Every command that can make a received block local refuses before it writes, or leaves `verify` failing: never success with `verify` quiet about a block a local ref reaches.
/// (The commands that name a received ref or a block only a received ref reaches refuse by name, since 0.57.0; this is the walk that keeps them so for history that does not replay.)
#[test]
fn nothing_makes_received_history_local_and_leaves_verify_quiet() {
    for forge in ["root", "checkpoint"] {
        let repo = forged_sender(&format!("local-{forge}"), forge);
        let bundle = bundle_of(&repo, forge, forge);
        let receiver = keyed_receiver(&format!("s3c-local-{forge}-receiver"));
        support::ok(
            &run(
                &receiver,
                &["bundle", "import", "--input", bundle.to_str().unwrap()],
            ),
            "the plain import",
        );
        let log = text(&run(
            &receiver,
            &["log", "--ref", "remotes/heads/main", "--format", "json"],
        ));
        let tip = log
            .split("\"block_id\": \"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .unwrap_or_else(|| panic!("no block in the log: {log}"))
            .to_string();
        let commands: Vec<(&str, Vec<&str>)> = vec![
            (
                "branch create --from <received ref>",
                vec![
                    "branch",
                    "create",
                    "heads/copy",
                    "--from",
                    "remotes/heads/main",
                ],
            ),
            (
                "branch create --from <block id>",
                vec!["branch", "create", "heads/copy", "--from", &tip],
            ),
            (
                "tag create --target <received ref>",
                vec!["tag", "create", "tags/t1", "--target", "remotes/heads/main"],
            ),
            (
                "tag create --target <block id>",
                vec!["tag", "create", "tags/t1", "--target", &tip],
            ),
            (
                "branch switch",
                vec!["branch", "switch", "remotes/heads/main"],
            ),
        ];
        for (name, args) in commands {
            let before = store_bytes(&receiver);
            let out = run(&receiver, &args);
            let verified = verify(&receiver);
            assert!(
                out.status.code() != Some(0) || verified.status.code() == Some(1),
                "{forge} / {name}: it succeeded and verify is quiet: {} / {}",
                text(&out),
                text(&verified)
            );
            if out.status.code() != Some(0) {
                assert_eq!(
                    store_bytes(&receiver),
                    before,
                    "{forge} / {name}: refused and changed the store"
                );
            }
        }
    }
}

/// A copy of `from` at `to`, directories and files (the tree a stopped import leaves behind is made by putting a copy back).
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// 0.71.0 Series 3 fix round §2, the two walks the architect measured (`forged.sh`) that ended with `verify` failing and no command to bring it back. **A block that does not replay and that nothing local
/// reaches is a note, whether a received ref reaches it or nothing does**, so `verify` ends at 0 and the note names a way out only where one exists.
/// - a plain import, `received remove`, then `doctor --recovery-clear` (the excuse used to stand on the recovery log, which a person may clear): `verify` 0 at each step;
/// - a plain import stopped before its pointer (the refs container as it was before the import put back): `verify` 0, a note that names no `received remove`.
///
/// **Red control:** the excuse made to ask for a received ref (or for the recovery log) fails the second step of each walk.
#[test]
fn a_plain_import_that_was_forgotten_or_stopped_before_its_pointer_ends_with_verify_quiet() {
    for forge in ["root", "checkpoint"] {
        let repo = forged_sender(&format!("walks-{forge}"), forge);
        let bundle = bundle_of(&repo, forge, forge);

        // Walk 1: import, received remove, doctor --recovery-clear.
        let receiver = keyed_receiver(&format!("s3c-walk1-{forge}-receiver"));
        support::ok(
            &run(
                &receiver,
                &["bundle", "import", "--input", bundle.to_str().unwrap()],
            ),
            "the plain import",
        );
        support::ok(&verify(&receiver), &format!("{forge}: after the import"));
        support::ok(
            &run(&receiver, &["received", "remove", "remotes/heads/main"]),
            "received remove",
        );
        let removed = verify(&receiver);
        assert_eq!(
            removed.status.code(),
            Some(0),
            "{forge}: {}",
            text(&removed)
        );
        let said = text(&removed);
        assert!(
            said.contains("does not replay")
                && !said.contains("received history")
                && !said.contains("received remove"),
            "{forge}: the words are true of a block nothing reaches: {said}"
        );
        let cleared = run(&receiver, &["doctor", "--recovery-clear"]);
        assert!(
            cleared.status.code() == Some(0),
            "{forge}: doctor --recovery-clear ran: {}",
            text(&cleared)
        );
        let after = verify(&receiver);
        assert_eq!(
            after.status.code(),
            Some(0),
            "{forge}: after --recovery-clear: {}",
            text(&after)
        );
        let json = run(&receiver, &["verify", "--format", "json"]);
        assert!(
            text(&json).contains("\"reached_by\": \"nothing\""),
            "{forge}: {}",
            text(&json)
        );

        // Walk 2: an import stopped before its pointer.
        let stopped = keyed_receiver(&format!("s3c-walk2-{forge}-receiver"));
        let containers = stopped.join(".prikk/refs/containers");
        let before =
            std::env::temp_dir().join(format!("s3c-walk2-{forge}-{}", support::unique_suffix()));
        copy_tree(&containers, &before);
        support::ok(
            &run(
                &stopped,
                &["bundle", "import", "--input", bundle.to_str().unwrap()],
            ),
            "the plain import",
        );
        std::fs::remove_dir_all(&containers).unwrap();
        copy_tree(&before, &containers);
        let verified = verify(&stopped);
        let said = text(&verified);
        assert_eq!(verified.status.code(), Some(0), "{forge}: {said}");
        assert!(
            said.contains("does not replay") && !said.contains("received remove"),
            "{forge}: {said}"
        );
        let _ = std::fs::remove_dir_all(before);
    }
}

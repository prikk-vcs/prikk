//! 0.71.0 release preparation, F1, end to end through the compiled binary: **the old content a file delete names is a statement that replay checks, not an object the repository must hold.**
//!
//! A file that is edited and later deleted (an ordinary history) has a delete whose old content no object holds (DC-65: after text edits no blob was stored for it). The review's controls:
//!
//! 1. the candidate's archive of it is adopted by `archive import --adopt`, `verify` is 0, and a `bundle export` from the restored repository, imported elsewhere, is 0 (it derives what it does not hold);
//! 2. the same history received by archive, then `merge`; and the same by a later `archive import --adopt` over the branch (an advance);
//! 3. with a file taken back by `uncommit` beside it, `archive export` prints `left out:` and the text is in no byte of the archive;
//! 4. the queued delete (edited, sealed, deleted, committed, **not yet sealed**): `verify` and `doctor` 0 before the seal and after it.
//!
//! Each fails before the fix (1, 2: the adoption and the merge are refused; 3: `not filtered:`; 4: `verify` 1). The rows that stay failures are `verify_and_doctor/f1_a_delete_names_its_old_content.rs`.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use crate::support;
use std::path::{Path, PathBuf};
use std::process::Output;

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn run(repo: &Path, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        )
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .args(args)
        .output()
        .unwrap()
}

fn commit_and_seal(repo: &Path, message: &str) {
    support::ok(&support::commit(repo, "heads/main", message), message);
    support::ok(&support::seal(repo, "heads/main"), "seal");
}

fn receiver(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    repo
}

/// `notes.txt` created and sealed. The archive of this first state is `first.prepo`.
fn sender_with_first_state(tag: &str) -> (PathBuf, PathBuf) {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::trust_maintainer(&repo);
    std::fs::write(repo.join("notes.txt"), b"line one\nline two\n").unwrap();
    commit_and_seal(&repo, "create notes.txt");
    let first = repo.join("first.prepo");
    support::ok(
        &run(&repo, &["archive", "export", first.to_str().unwrap()]),
        "archive export, first state",
    );
    (repo, first)
}

/// Then edited and sealed, deleted and sealed: the deletion's old content is a blob nothing holds.
fn edit_then_delete(repo: &Path) {
    std::fs::write(repo.join("notes.txt"), b"line one\nline two, edited\n").unwrap();
    commit_and_seal(repo, "edit notes.txt");
    std::fs::remove_file(repo.join("notes.txt")).unwrap();
    commit_and_seal(repo, "delete notes.txt");
}

fn export_archive(repo: &Path, name: &str) -> (PathBuf, String) {
    let archive = repo.join(name);
    let output = run(repo, &["archive", "export", archive.to_str().unwrap()]);
    support::ok(&output, "archive export");
    (archive, said(&output))
}

fn bytes_hold(path: &Path, marker: &str) -> bool {
    std::fs::read(path)
        .unwrap()
        .windows(marker.len())
        .any(|window| window == marker.as_bytes())
}

#[test]
fn an_archive_of_an_edited_then_deleted_file_is_adopted_and_the_restored_repository_exports_it() {
    let (sender, _) = sender_with_first_state("f1-adopt-sender");
    edit_then_delete(&sender);
    let (archive, export_said) = export_archive(&sender, "all.prepo");
    assert!(
        !export_said.contains("not filtered:"),
        "the export filters: {export_said}"
    );
    support::ok(&run(&sender, &["verify"]), "verify on the sender");

    let restored = receiver("f1-adopt-restored");
    let adopt = run(
        &restored,
        &["archive", "import", archive.to_str().unwrap(), "--adopt"],
    );
    support::ok(
        &adopt,
        "archive import --adopt of an edited-then-deleted history",
    );
    support::ok(&run(&restored, &["verify"]), "verify after the adoption");

    // The restored repository does not hold the deletion's old content; its bundle export derives and carries it, and another repository takes that.
    let bundle = restored.join("again.bundle");
    support::ok(
        &run(
            &restored,
            &[
                "bundle",
                "export",
                "--ref",
                "heads/main",
                "--output",
                bundle.to_str().unwrap(),
            ],
        ),
        "bundle export from the restored repository",
    );
    let third = receiver("f1-adopt-third");
    support::ok(
        &run(
            &third,
            &["bundle", "import", "--input", bundle.to_str().unwrap()],
        ),
        "bundle import of that bundle",
    );
    support::ok(&run(&third, &["verify"]), "verify after that import");
    for repo in [sender, restored, third] {
        let _ = std::fs::remove_dir_all(&repo);
    }
}

#[test]
fn the_same_history_received_by_archive_merges_and_advances() {
    let (sender, first) = sender_with_first_state("f1-merge-sender");
    edit_then_delete(&sender);
    let (all, _) = export_archive(&sender, "all.prepo");

    // The follower holds the first state; the whole archive lands as a received branch, and `merge` takes it.
    let follower = receiver("f1-merge-follower");
    support::ok(
        &run(
            &follower,
            &["archive", "import", first.to_str().unwrap(), "--adopt"],
        ),
        "adopt the first state",
    );
    support::ok(
        &run(&follower, &["archive", "import", all.to_str().unwrap()]),
        "plain archive import of the whole history",
    );
    let merge = run(
        &follower,
        &[
            "merge",
            "--allow-no-audit",
            "--into",
            "heads/main",
            "--from",
            "remotes/heads/main",
        ],
    );
    assert!(
        merge.status.success() && !said(&merge).contains("fails `prikk verify`"),
        "merge of a branch received by archive: {}",
        said(&merge)
    );
    support::ok(&run(&follower, &["verify"]), "verify after the merge");

    // And the same by a later `--adopt` over the branch (an advance).
    let advanced = receiver("f1-merge-advanced");
    support::ok(
        &run(
            &advanced,
            &["archive", "import", first.to_str().unwrap(), "--adopt"],
        ),
        "adopt the first state",
    );
    let advance = run(
        &advanced,
        &["archive", "import", all.to_str().unwrap(), "--adopt"],
    );
    assert!(advance.status.success(), "{}", said(&advance));
    support::ok(&run(&advanced, &["verify"]), "verify after the advance");
    for repo in [sender, follower, advanced] {
        let _ = std::fs::remove_dir_all(&repo);
    }
}

/// With a file taken back by `uncommit` beside it, the export still filters: one ordinary delete no longer switches the leave-out off.
#[test]
fn a_delete_of_an_edited_file_does_not_switch_off_the_leave_out() {
    let (sender, _) = sender_with_first_state("f1-leave-out");
    std::fs::write(sender.join("s.txt"), b"SECRET-F1-MARKER\n").unwrap();
    let commit = support::commit(&sender, "heads/main", "secret");
    support::ok(&commit, "commit the secret");
    let patch_id = said(&commit)
        .split(|c: char| !c.is_ascii_hexdigit())
        .find(|token| token.len() == 64)
        .expect("commit prints the patch id")
        .to_string();
    support::ok(&run(&sender, &["uncommit", &patch_id]), "uncommit");
    std::fs::remove_file(sender.join("s.txt")).unwrap();
    edit_then_delete(&sender);
    support::ok(&run(&sender, &["verify"]), "verify on the sender");
    let (archive, export_said) = export_archive(&sender, "left-out.prepo");
    assert!(
        export_said.contains("left out:") && !export_said.contains("not filtered:"),
        "{export_said}"
    );
    assert!(
        !bytes_hold(&archive, "SECRET-F1-MARKER"),
        "the text is in no byte of the archive"
    );
    let _ = std::fs::remove_dir_all(&sender);
}

/// A queued delete (the edit sealed, the delete committed and **not yet sealed**) is not damage: `verify` and `doctor` are 0 before the seal and after it.
#[test]
fn a_queued_delete_of_an_edited_file_is_not_damage() {
    let (repo, _) = sender_with_first_state("f1-queued");
    std::fs::write(repo.join("notes.txt"), b"line one\nline two, edited\n").unwrap();
    commit_and_seal(&repo, "edit notes.txt");
    std::fs::remove_file(repo.join("notes.txt")).unwrap();
    support::ok(
        &support::commit(&repo, "heads/main", "delete notes.txt"),
        "the queued delete",
    );
    for when in ["before the seal", "after the seal"] {
        support::ok(&run(&repo, &["verify"]), &format!("verify {when}"));
        support::ok(&run(&repo, &["doctor"]), &format!("doctor {when}"));
        if when == "before the seal" {
            support::ok(&support::seal(&repo, "heads/main"), "seal");
        }
    }
    let _ = std::fs::remove_dir_all(&repo);
}

fn forged(repo: &Path, forge: &str, args: &[&str]) -> Output {
    support::prikk(repo)
        .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
        .env(
            "PRIKK_AUTHOR_SEED_FILE",
            support::seed_file(support::AUTHOR_SEED_HEX),
        )
        .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
        )
        .env("PRIKK_TEST_FORGE", forge)
        .args(args)
        .output()
        .unwrap()
}

/// **Stays a failure** (the review's controls 5 and 6): what replay needs and what it checks are still enforced. A delete that names an id which is not the file's content is refused by replay at the seal;
/// so is a history whose `CreateFile` blob was never stored.
#[test]
fn a_delete_that_names_the_wrong_content_and_a_create_whose_blob_is_lost_are_still_refused() {
    let (repo, _) = sender_with_first_state("f1-still-refused");
    std::fs::write(repo.join("other.txt"), b"other\n").unwrap();
    commit_and_seal(&repo, "create other.txt");
    std::fs::remove_file(repo.join("other.txt")).unwrap();
    support::ok(
        &forged(
            &repo,
            "delete-wrong-preimage",
            &["commit", "--ref", "heads/main", "-m", "delete other.txt"],
        ),
        "the commit of a delete that names the wrong content is queued",
    );
    let seal = forged(
        &repo,
        "delete-wrong-preimage",
        &["seal", "--allow-no-audit"],
    );
    assert!(!seal.status.success(), "{}", said(&seal));
    assert!(
        said(&seal).contains("does not match the replayed live node"),
        "replay refuses a delete that names the wrong content: {}",
        said(&seal)
    );
    let _ = std::fs::remove_dir_all(&repo);

    let (repo, _) = sender_with_first_state("f1-still-refused-create");
    std::fs::write(repo.join("lost.txt"), b"never stored\n").unwrap();
    support::ok(
        &forged(
            &repo,
            "blob-not-stored",
            &["commit", "--ref", "heads/main", "-m", "create lost.txt"],
        ),
        "the commit whose blob is not stored is queued",
    );
    let seal = forged(&repo, "blob-not-stored", &["seal", "--allow-no-audit"]);
    assert!(!seal.status.success(), "{}", said(&seal));
    assert!(
        said(&seal).contains("is missing"),
        "a blob a CreateFile needs is still needed: {}",
        said(&seal)
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// The one non-empty file of the blob container directory.
fn blob_container(repo: &Path) -> PathBuf {
    std::fs::read_dir(repo.join(".prikk/containers/blob"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| std::fs::metadata(path).unwrap().len() > 0)
        .expect("a blob container with a record")
}

/// **Stays a failure, made by commands alone** (the review's question 2): exactly **one needed blob is gone** and everything else is sound -- `k.txt` is sealed, the blob container's length is noted, `t.txt` is
/// sealed, the container is cut back to the noted length, the object index removed and rebuilt (`doctor --repair-index`). `verify` is 1 (the replay needs the blob), `archive verify` is 0 (an archive
/// is judged by what it holds), and **`archive import --adopt` refuses**, `delivered-history-fails-verify`, naming the blob: `verify_advance`'s refusal of a needed blob that is not held, with nothing before it.
/// The same with the file deleted afterwards (the delete names the same id, which the `CreateFile` needs). Perturbation: read a needed blob as only named (`patch_blob_ids`) and both rows go red.
#[test]
fn a_needed_blob_that_is_gone_is_refused_by_a_first_adoption_with_and_without_a_delete_after() {
    for with_delete in [false, true] {
        let tag = if with_delete {
            "f1-lost-delete"
        } else {
            "f1-lost"
        };
        let repo = support::unique_repo(tag);
        support::init(&repo);
        support::trust_maintainer(&repo);
        std::fs::write(repo.join("k.txt"), b"k\n").unwrap();
        commit_and_seal(&repo, "k");
        let container = blob_container(&repo);
        let kept = std::fs::metadata(&container).unwrap().len();
        std::fs::write(repo.join("t.txt"), b"one\n").unwrap();
        commit_and_seal(&repo, "t");
        if with_delete {
            std::fs::remove_file(repo.join("t.txt")).unwrap();
            commit_and_seal(&repo, "delete t");
        }
        assert!(std::fs::metadata(&container).unwrap().len() > kept);
        std::fs::OpenOptions::new()
            .write(true)
            .open(&container)
            .unwrap()
            .set_len(kept)
            .unwrap();
        std::fs::remove_file(repo.join(".prikk/containers/index.container")).unwrap();
        // The repair rebuilds the index; its own verdict is 1 (the repository is damaged, which is the point).
        let repair = run(&repo, &["doctor", "--repair-index"]);
        assert!(
            said(&repair).contains("object index: rebuilt from containers"),
            "{tag}: {}",
            said(&repair)
        );

        assert_eq!(
            run(&repo, &["verify"]).status.code(),
            Some(1),
            "{tag}: verify"
        );
        let archive = repo.join("lost.prepo");
        let export = run(&repo, &["archive", "export", archive.to_str().unwrap()]);
        support::ok(&export, "archive export");
        assert!(
            said(&export).contains("not filtered:")
                && said(&export).contains("is named and not held"),
            "{tag}: {}",
            said(&export)
        );
        // 0.72.0 round 1 review, F1: the archive agrees with itself and says what it lacks, and the exit is 1 for the content the history needs and the archive does not carry.
        let verified = run(&repo, &["archive", "verify", archive.to_str().unwrap()]);
        assert_eq!(verified.status.code(), Some(1), "{}", {
            String::from_utf8_lossy(&verified.stdout)
        });
        assert!(
            String::from_utf8_lossy(&verified.stdout).contains("structurally sound: true")
                && String::from_utf8_lossy(&verified.stdout).contains("missing content: blob "),
            "archive verify judges what the archive holds"
        );

        let receiver = receiver(&format!("{tag}-receiver"));
        let adopt = run(
            &receiver,
            &[
                "archive",
                "import",
                archive.to_str().unwrap(),
                "--adopt",
                "--format",
                "json",
            ],
        );
        let adopt_said = said(&adopt);
        assert!(!adopt.status.success(), "{tag}: {adopt_said}");
        assert!(
            adopt_said.contains("delivered-history-fails-verify")
                && adopt_said.contains("of the archive's history fails `prikk verify`")
                && adopt_said.contains("is missing"),
            "{tag}: {adopt_said}"
        );
        support::ok(&run(&receiver, &["verify"]), "nothing was written");
        for repo in [repo, receiver] {
            let _ = std::fs::remove_dir_all(&repo);
        }
    }
}

//! 0.70.0 fix 5, Part 2 §6 (review 100 §2.4), through the compiled binary: **a sentence that names a way names one that works**, each walked to its end.
//!
//! Each test names the perturbation that turns it red: put the old sentence back (the test asserts the new words and walks the way they name).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::r154_part2_advance_by_carried_records::{
    export_records, grow, import, keyless_receiver, preview, sender, text, verify,
};
use crate::support;
use std::path::PathBuf;

/// A delivery that **closes the current branch**, in a repository with **no key**: the sentence does not send it to `branch create`, which signs; it names whose command that is. Walked: `branch create`
/// without a key does exit 1, and with the key holder's own key the way named ends with the close adopted at `verify` 0.
/// Perturbation: print the old sentence (*create one with `prikk branch create …`* to a repository with no key).
#[test]
fn a_delivery_that_closes_the_current_branch_does_not_send_a_keyless_repository_to_a_command_that_signs()
 {
    let source = sender("fix5-w-close-sender", 2);
    let first = export_records(&source, "w-close-1");
    support::trust_maintainer(&source);
    support::ok(
        &support::prikk(&source)
            .env("PRIKK_MAINTAINER_KEY_ID", support::MAINTAINER_KEY_ID)
            .env(
                "PRIKK_MAINTAINER_SEED_FILE",
                support::seed_file(&support::hex(&support::MAINTAINER_SEED)),
            )
            .args(["branch", "close", "heads/main"])
            .output()
            .unwrap(),
        "the sender closes heads/main",
    );
    let second = export_records(&source, "w-close-2");
    let receiver = keyless_receiver("fix5-w-close-receiver");
    support::ok(&import(&receiver, &first, &["--adopt"]), "adopt first");
    let said = text(&import(&receiver, &second, &["--adopt"]));
    assert!(said.contains("not adopted:"), "{said}");
    assert!(
        said.contains("signs a state, which needs a maintainer key this repository does not have")
            && said.contains(
                "whoever holds one runs `prikk branch create heads/<name> --from heads/main`"
            ),
        "{said}"
    );
    assert!(
        !said.contains("create one with `prikk branch create"),
        "the old way, which a repository with no key cannot run: {said}"
    );
    // The command it used to name does not work here, as the new sentence says.
    let create = support::prikk(&receiver)
        .args(["branch", "create", "heads/work", "--from", "heads/main"])
        .output()
        .unwrap();
    assert_eq!(create.status.code(), Some(1), "{}", text(&create));
    assert!(
        text(&create).contains("maintainer signing is required"),
        "{}",
        text(&create)
    );
    support::ok(&verify(&receiver), "verify after the sentence");
}

/// A **tag** bundle with `--adopt` and no key: the refusal does not name `--with-ref-log` as the way (the export refuses it for a tag); it names the import without `--adopt`, and that works.
/// Perturbation: print `NO_RECORDS_NO_KEY` for a tag.
#[test]
fn a_tag_bundle_with_adopt_and_no_key_names_the_import_without_adopt() {
    let source = sender("fix5-w-tag-sender", 2);
    support::ok(
        &support::tag_create(&source, "tags/v1", "heads/main"),
        "tag create",
    );
    let bundle =
        std::env::temp_dir().join(format!("fix5-w-tag-{}.pbndl", support::unique_suffix()));
    support::ok(
        &support::prikk(&source)
            .args(["bundle", "export", "--ref", "tags/v1", "--output"])
            .arg(&bundle)
            .output()
            .unwrap(),
        "export a tag",
    );
    // What the old sentence named does not work for a tag.
    let with_log = support::prikk(&source)
        .args([
            "bundle",
            "export",
            "--ref",
            "tags/v1",
            "--with-ref-log",
            "--output",
        ])
        .arg(bundle.with_extension("log"))
        .output()
        .unwrap();
    assert_ne!(with_log.status.code(), Some(0), "{}", text(&with_log));

    let receiver = keyless_receiver("fix5-w-tag-receiver");
    for output in [
        import(&receiver, &bundle, &["--adopt"]),
        preview(&receiver, &bundle, false),
    ] {
        let said = text(&output);
        assert!(
            said.contains("tags/v1 is a tag, and `--adopt` adopts branches only")
                && said.contains(
                    "run the import without `--adopt`, which keeps it as remotes/tags/v1"
                ),
            "{said}"
        );
        assert!(
            !said.contains("ask for a bundle made with"),
            "the old sentence names the export flag a tag refuses: {said}"
        );
    }
    // The way named: the import without `--adopt` lands it.
    let plain = import(&receiver, &bundle, &[]);
    support::ok(&plain, "the import without --adopt");
    assert!(
        text(&plain).contains("received remotes/tags/v1"),
        "{}",
        text(&plain)
    );
    support::ok(&verify(&receiver), "verify after the plain import");
    let _ = std::fs::remove_file(&bundle);
}

/// After a delivery kept **as received for the worktree's sake**, in a repository where the sealing key is **already adopted**, the note no longer says `verify` reports the history as not verified.
/// Perturbation: print the old note.
#[test]
fn the_note_after_a_delivery_kept_for_the_worktrees_sake_is_true_where_the_key_is_adopted() {
    let source = sender("fix5-w-note-sender", 2);
    let first = export_records(&source, "w-note-1");
    grow(&source, 2);
    let second = export_records(&source, "w-note-2");
    let receiver = keyless_receiver("fix5-w-note-receiver");
    support::ok(&import(&receiver, &first, &["--adopt"]), "adopt first");
    std::fs::write(receiver.join("a.txt"), "the receiver's own words\n").unwrap();
    let kept = import(&receiver, &second, &["--adopt"]);
    let said = text(&kept);
    assert!(said.contains("not adopted:"), "{said}");
    assert!(
        !said.contains("reports it as not verified, and still exits 0, until"),
        "the old note says what `verify` does not say here: {said}"
    );
    assert!(
        said.contains(
            "where the key that sealed it is already adopted here, it reports nothing of the kind"
        ),
        "{said}"
    );
    let verified = verify(&receiver);
    assert_eq!(verified.status.code(), Some(0), "{}", text(&verified));
    assert!(
        !text(&verified).contains("not verified"),
        "{}",
        text(&verified)
    );
}

/// A **file or a link where the delivery needs a directory**: refused before the first write, naming the path and the parent in the way, in the import and in the preview; with the parent moved
/// aside the same import adopts at `verify` 0.
/// Perturbation: let the inspection's error through (*i/o error: Not a directory (os error 20)*).
#[test]
fn a_file_or_a_link_where_the_delivery_needs_a_directory_is_named() {
    let source = support::unique_repo("fix5-w-dir-sender");
    support::init(&source);
    std::fs::create_dir_all(source.join("d")).unwrap();
    support::generation(&source, "heads/main", "d/x.txt", b"in a directory\n", "d");
    let bundle = export_records(&source, "w-dir");
    for (kind, make) in [("a file", 0_u8), ("a link", 1_u8)] {
        let receiver: PathBuf = keyless_receiver(&format!("fix5-w-dir-receiver-{make}"));
        if make == 0 {
            std::fs::write(receiver.join("d"), "a file\n").unwrap();
        } else {
            #[cfg(unix)]
            std::os::unix::fs::symlink("/nonexistent-link-target", receiver.join("d")).unwrap();
            #[cfg(not(unix))]
            continue;
        }
        for output in [
            import(&receiver, &bundle, &["--adopt"]),
            preview(&receiver, &bundle, false),
        ] {
            let said = text(&output);
            assert!(
                said.contains(&format!(
                    "d/x.txt (it needs d to be a directory, and that is {kind} here)"
                )) && said.contains("move them aside before adopting heads/main"),
                "{said}"
            );
            assert!(!said.contains("Not a directory"), "{said}");
        }
        let refused = import(&receiver, &bundle, &["--adopt"]);
        assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
        // Nothing was written: no branch yet, and the parent is as it was.
        assert!(
            std::fs::symlink_metadata(receiver.join("d"))
                .unwrap()
                .file_type()
                .is_file()
                || std::fs::symlink_metadata(receiver.join("d"))
                    .unwrap()
                    .file_type()
                    .is_symlink()
        );
        // The way named: move it aside, and the same import adopts.
        std::fs::remove_file(receiver.join("d")).unwrap();
        let adopted = import(&receiver, &bundle, &["--adopt"]);
        support::ok(&adopted, "the same import with the parent moved aside");
        assert_eq!(
            std::fs::read(receiver.join("d/x.txt")).unwrap(),
            b"in a directory\n"
        );
        support::ok(&verify(&receiver), "verify after the way named");
    }
}

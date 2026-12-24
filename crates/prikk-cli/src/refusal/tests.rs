//! 0.60.0 J-1a: the seam's own rules, each with the perturbation that turns it red.

#![allow(clippy::unwrap_used)]

use prikk_error::{PrikkError, RefusalKind};

use super::*;

fn args(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| (*w).to_string()).collect()
}

/// The document is, byte for byte, what the five emitters this replaced printed: the five fields in this order, the separators `": "` and `", "`,
/// `reason` `null` or a string, the message escaped. **Perturb:** swap two fields, or print `"reason":null`: the literal below no longer matches.
#[test]
fn the_document_is_the_five_fields_in_the_order_the_emitters_printed_them() {
    let refusal = Refusal::new(
        "point-not-found",
        "precondition not met: ref heads/nope does not exist",
    );
    assert_eq!(
        document("log", &refusal),
        "{\"schema_version\": \"refusal-v1\", \"command\": \"log\", \"refusal\": \"point-not-found\", \"reason\": null, \"message\": \"precondition not met: ref heads/nope does not exist\", \"details\": null}"
    );
    let with_reason = Refusal::new("no-checkpoint-in-reach", "a \"quoted\" word\nand a line")
        .with_reason(Some("signer-not-adopted"));
    assert_eq!(
        document("extract", &with_reason),
        "{\"schema_version\": \"refusal-v1\", \"command\": \"extract\", \"refusal\": \"no-checkpoint-in-reach\", \"reason\": \"signer-not-adopted\", \"message\": \"a \\\"quoted\\\" word\\nand a line\", \"details\": null}"
    );
}

/// **`details` is built from the variant's typed values, never from the message** (0.60.0 J-1b). The message below names a different pid and a
/// different ref than the variant carries; the object must carry the variant's. **Perturb:** read the pid from the message: the first assertion fails.
#[test]
fn details_come_from_the_typed_values_and_not_from_the_words() {
    let held = classify_with_details(&PrikkError::LockConflict {
        message: "pid 1 holds it".to_string(),
        holder_pid: Some(4242),
    });
    assert_eq!(
        held,
        Some((LOCK_CONFLICT, Some("{\"holder_pid\": 4242}".to_string())))
    );
    let in_flight = classify_with_details(&PrikkError::Refusal {
        kind: RefusalKind::LockConflict { holder_pid: None },
        message: "pid 9 (from its lock)".to_string(),
    });
    assert_eq!(in_flight, Some((LOCK_CONFLICT, Some("{}".to_string()))));
    assert_eq!(
        classify_with_details(&PrikkError::lock_conflict("pid 5")),
        Some((LOCK_CONFLICT, Some("{}".to_string())))
    );
    let interrupted = classify_with_details(&PrikkError::Refusal {
        kind: RefusalKind::InterruptedPublication {
            ref_name: "heads/a\"b".into(),
        },
        message: "for heads/other".to_string(),
    });
    assert_eq!(
        interrupted,
        Some((
            INTERRUPTED_PUBLICATION,
            Some("{\"ref_name\": \"heads/a\\\"b\"}".to_string())
        ))
    );
    // A state that names no ref is still an object (an id that defines one always prints one), without `ref_name`.
    assert_eq!(
        classify_with_details(&PrikkError::IncompletePublication("x".into())),
        Some((INTERRUPTED_PUBLICATION, Some("{}".to_string())))
    );
}

/// The `command` field spells a subcommand the way the original emitters did. **Perturb:** drop the `trust` arm: `trust-maintainer-add` becomes `trust`.
#[test]
fn the_command_label_names_the_subcommand_as_the_emitters_did() {
    for (words, label) in [
        (vec!["status", "--format", "json"], "status"),
        (vec!["bundle", "import", "--input", "x"], "bundle-import"),
        (vec!["bundle", "preview"], "bundle-preview"),
        (vec!["archive", "verify", "f.archive"], "archive-verify"),
        (vec!["sync", "pending"], "sync-pending"),
        (vec!["key", "status", "--role", "x"], "key-status"),
        (
            vec!["trust", "maintainer", "add", "--key-id", "k"],
            "trust-maintainer-add",
        ),
        (vec!["trust", "maintainer", "list"], "trust-maintainer-list"),
        (vec!["checkout", "--patch-plan"], "checkout"),
        (vec!["cat", "--path", "a"], "cat"),
    ] {
        assert_eq!(command_label(&args(&words)), label, "{words:?}");
    }
}

/// 0.71.0 Series 1b: only the marker reader's variant is `unsupported-repository-format`; a record's own version (`UnsupportedFormatVersion`) is not about the repository's format and keeps
/// the fallback. **Perturb:** classify `UnsupportedFormatVersion` too: the second assertion is red.
#[test]
fn only_the_markers_variant_is_the_unsupported_repository_format() {
    assert_eq!(
        classify(&PrikkError::UnsupportedRepositoryFormat(99)),
        Some(UNSUPPORTED_REPOSITORY_FORMAT)
    );
    assert_eq!(classify(&PrikkError::UnsupportedFormatVersion(99)), None);
    assert_eq!(
        PrikkError::UnsupportedRepositoryFormat(99).to_string(),
        PrikkError::UnsupportedFormatVersion(99).to_string(),
        "the sentence is the same"
    );
    assert_eq!(
        PrikkError::UnsupportedRepositoryFormat(0).to_string(),
        PrikkError::UnsupportedFormatVersion(0).to_string()
    );
}

/// The id comes from the error's **variant**, never its message: two errors with the same words and different variants get different ids, and a
/// `Precondition` that says "no prikk repository" is not a `not-a-repository`. **Perturb:** classify by `message.contains(..)`: the second half fails.
#[test]
fn the_id_comes_from_the_variant_and_not_from_the_words() {
    let by_kind = |kind| PrikkError::Refusal {
        kind,
        message: "x".to_string(),
    };
    assert_eq!(
        classify(&by_kind(RefusalKind::NotARepository)),
        Some(NOT_A_REPOSITORY)
    );
    assert_eq!(
        classify(&by_kind(RefusalKind::PointNotFound)),
        Some(POINT_NOT_FOUND)
    );
    assert_eq!(
        classify(&by_kind(RefusalKind::ObjectNotFound)),
        Some(OBJECT_NOT_FOUND)
    );
    assert_eq!(
        classify(&by_kind(RefusalKind::LockConflict { holder_pid: None })),
        Some(LOCK_CONFLICT)
    );
    assert_eq!(
        classify(&by_kind(RefusalKind::InterruptedPublication {
            ref_name: "heads/main".into()
        })),
        Some(INTERRUPTED_PUBLICATION)
    );
    assert_eq!(
        classify(&PrikkError::lock_conflict("x")),
        Some(LOCK_CONFLICT)
    );
    assert_eq!(
        classify(&PrikkError::IncompletePublication("x".into())),
        Some(INTERRUPTED_PUBLICATION)
    );
    assert_eq!(
        classify(&PrikkError::Integrity("x".into())),
        Some(DAMAGED_REPOSITORY)
    );
    // The same words, the wrong variant: nothing is decided from them.
    assert_eq!(
        classify(&PrikkError::Precondition(
            "no prikk repository at /x".into()
        )),
        None
    );
    assert_eq!(
        classify(&PrikkError::Precondition(
            "ref heads/x does not exist in this repository".into()
        )),
        None
    );
    assert!(matches!(
        CliError::from(PrikkError::Precondition("no prikk repository at /x".into())),
        CliError::Failure(_)
    ));
}

/// **The seam's three conditions.** A document is due only when the run asked for JSON, the error is not a usage error, and nothing was written to
/// stdout; an unclassified failure is `refused`; a classified one keeps its id and its own `command`. **Perturb:** drop the `stdout_untouched`
/// condition: the third assertion fails (and `j1a_one_json_document::no_second_document_after_a_report` fails on the real binary).
#[test]
fn a_document_is_due_only_under_the_three_conditions() {
    disarm_json_requested_for_test();
    let failure = CliError::Failure("boom".into());
    // Not asked for JSON: nothing.
    assert!(due_document(&failure, &args(&["status"]), true).is_none());
    arm_json_requested();
    // Asked, nothing written: the fallback id.
    let due = due_document(&failure, &args(&["status"]), true).unwrap();
    assert!(
        due.contains("\"command\": \"status\", \"refusal\": \"refused\""),
        "{due}"
    );
    // Asked, but a report was already written: nothing.
    assert!(due_document(&failure, &args(&["status"]), false).is_none());
    // A usage error is never a document.
    assert!(
        due_document(
            &CliError::Usage("bad flag".into()),
            &args(&["status"]),
            true
        )
        .is_none()
    );
    // A classified refusal keeps its id; a raise site that names its command is believed over the command line.
    let classified = CliError::Refused(
        Refusal::new(INPUT_NOT_FOUND, "no such file").with_command("bundle-import"),
    );
    let due = due_document(&classified, &args(&["bundle", "preview"]), true).unwrap();
    assert!(
        due.contains("\"command\": \"bundle-import\", \"refusal\": \"input-not-found\""),
        "{due}"
    );
    disarm_json_requested_for_test();
}

/// **The loser of two concurrent `init`s** (0.60.0 J-1c): an `Io` error of the kind `AlreadyExists` is `concurrent-init`, whatever its words say, and the
/// sentence names the way out. Any other `Io` error is `io-failure` as before. **Perturb:** match on the text `File exists`: the first assertion's error
/// carries other words and fails.
#[test]
fn the_loser_of_two_concurrent_inits_is_told_to_run_init_again() {
    let root = std::path::Path::new("/tmp/x");
    let lost = init_error(
        PrikkError::Io {
            kind: Some(std::io::ErrorKind::AlreadyExists),
            context: "somewhere else entirely".to_string(),
        },
        root,
    );
    match &lost {
        CliError::Refused(refusal) => {
            assert_eq!(refusal.id, CONCURRENT_INIT);
            assert!(
                refusal.message.contains("run `prikk init` again"),
                "{}",
                refusal.message
            );
            // Derived, never typed: `Path::join` uses the platform's separator (`/tmp/x\.prikk` on Windows).
            assert!(
                refusal
                    .message
                    .contains(&root.join(".prikk").display().to_string()),
                "{}",
                refusal.message
            );
            // True for both kinds: no claim that a name was made (the vanished entry made none).
            assert!(
                !refusal.message.contains("made a name"),
                "{}",
                refusal.message
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(lost.exit_code(), 1);
    // A vanished entry (`NotFound`, the kind the store gives it) in a directory that exists is the other `init`'s doing; `NotFound` for a directory that is
    // not there is `init` of a path that does not exist.
    let vanished = || PrikkError::Io {
        kind: Some(std::io::ErrorKind::NotFound),
        context: "directory entry disappeared: FORMAT.tmp.1.x".to_string(),
    };
    match init_error(vanished(), std::env::temp_dir().as_path()) {
        CliError::Refused(refusal) => {
            assert_eq!(refusal.id, CONCURRENT_INIT);
            // The same sentence as for `AlreadyExists`, and it does not say a name was made: for a vanished entry none was.
            assert!(
                !refusal.message.contains("made a name"),
                "{}",
                refusal.message
            );
            assert!(
                refusal.message.contains("something else is changing"),
                "{}",
                refusal.message
            );
        }
        other => panic!("{other:?}"),
    }
    match init_error(vanished(), std::path::Path::new("/no/such/dir/j1c2")) {
        CliError::Refused(refusal) => assert_eq!(refusal.id, IO_FAILURE),
        other => panic!("{other:?}"),
    }
    let other = init_error(
        PrikkError::Io {
            kind: Some(std::io::ErrorKind::PermissionDenied),
            context: "File exists".to_string(),
        },
        root,
    );
    match other {
        CliError::Refused(refusal) => assert_eq!(refusal.id, IO_FAILURE),
        other => panic!("{other:?}"),
    }
}

/// 0.65.0 Series 3 (A1): a writer onto a closed branch refuses with the id `branch-closed`, from the error's variant (the store's own refusal), and
/// the one place a defaulted closed current branch is refused as a *reader* keeps no id (`refused`), so only the writers carry it.
#[test]
fn a_writer_onto_a_closed_branch_carries_the_branch_closed_id() {
    let error = prikk_store::branch_closed_refusal("heads/x");
    assert_eq!(classify(&error), Some("branch-closed"));
    assert_eq!(prikk_store::BRANCH_CLOSED_REFUSAL, "branch-closed");
    let cli = CliError::from(error);
    let CliError::Refused(refusal) = cli else {
        panic!("a closed branch's refusal must keep its id on the CliError");
    };
    assert_eq!(refusal.id, "branch-closed");
    // The prose is the one every refusal of a `Precondition`'s shape carries: its prefix, then the one sentence.
    assert_eq!(
        refusal.message,
        "precondition not met: heads/x is closed; `prikk branch reopen heads/x` opens it again"
    );
    // The words alone make no id: a `Precondition` with this sentence is the fallback.
    assert_eq!(
        classify(&PrikkError::Precondition(
            "heads/x is closed; `prikk branch reopen heads/x` opens it again".to_string()
        )),
        None
    );
}

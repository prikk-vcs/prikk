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
        "{\"schema_version\": \"refusal-v1\", \"command\": \"log\", \"refusal\": \"point-not-found\", \"reason\": null, \"message\": \"precondition not met: ref heads/nope does not exist\"}"
    );
    let with_reason = Refusal::new("no-checkpoint-in-reach", "a \"quoted\" word\nand a line")
        .with_reason(Some("signer-not-adopted"));
    assert_eq!(
        document("extract", &with_reason),
        "{\"schema_version\": \"refusal-v1\", \"command\": \"extract\", \"refusal\": \"no-checkpoint-in-reach\", \"reason\": \"signer-not-adopted\", \"message\": \"a \\\"quoted\\\" word\\nand a line\"}"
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
        classify(&by_kind(RefusalKind::LockConflict)),
        Some(LOCK_CONFLICT)
    );
    assert_eq!(
        classify(&PrikkError::LockConflict("x".into())),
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

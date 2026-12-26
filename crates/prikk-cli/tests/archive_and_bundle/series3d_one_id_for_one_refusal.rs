//! 0.71.0 Series 3d: **one id for one refusal.** The id a refusal has where the delivery is *previewed* is the id it has where the delivery is *imported*, and `archive import` names the same
//! refusals by the same ids: the raise site gives the id, and `bundle import`, `bundle preview` and `archive import` all print it. Where `bundle import --format json` said `refused` (or
//! `damaged-repository`) for a refusal the preview listed as `admission-refused`, it says `admission-refused` now; a file in the way of `--adopt` is `worktree-files-in-the-way` in the preview too.
//!
//! Each row builds the delivery, asks the preview (JSON, `import_refusals[0].id`) and the import (JSON, the `refusal-v1` `id`), and holds that they agree, with the id each row has.
//! The three ids that were read from code only (`store-refused`, `author-key-conflict`, `forged-publication-signature`) are measured here with a delivery that raises them, where one can be made.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Output;

use super::fix3_an_advance_that_does_not_replay::{as_receiver, keyed_receiver, store_bytes};
use super::r154_part2_advance_by_carried_records::text;
use crate::support;

/// The value of the first `"<field>": "…"` after `after` in `json`.
fn value_after(json: &str, after: &str, field: &str) -> Option<String> {
    let rest = &json[json.find(after)? + after.len()..];
    let key = format!("\"{field}\": \"");
    let rest = &rest[rest.find(&key)? + key.len()..];
    Some(rest[..rest.find('"')?].to_string())
}

/// The id a `refusal-v1` document carries (`"refusal"`).
fn refusal_id(json: &str) -> Option<String> {
    value_after(json, "\"schema_version\": \"refusal-v1\"", "refusal")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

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

fn bundle_of(repo: &Path, ref_name: &str, forge: &str) -> PathBuf {
    let out = std::env::temp_dir().join(format!("s3d-{}.pbndl", support::unique_suffix()));
    support::ok(
        &as_sender(
            repo,
            forge,
            &[
                "bundle",
                "export",
                "--ref",
                ref_name,
                "--output",
                out.to_str().unwrap(),
            ],
        ),
        "bundle export",
    );
    out
}

fn archive_of(repo: &Path, forge: &str) -> PathBuf {
    let out = std::env::temp_dir().join(format!("s3d-{}.parch", support::unique_suffix()));
    support::ok(
        &as_sender(repo, forge, &["archive", "export", out.to_str().unwrap()]),
        "archive export",
    );
    out
}

/// What each of the three commands says of one delivery: `(preview id, import id, archive-import id)`.
struct Ids {
    preview: Option<String>,
    import: Option<String>,
}

fn bundle_ids(receiver: &Path, bundle: &Path, flags: &[&str]) -> Ids {
    let mut preview = vec![
        "bundle",
        "preview",
        "--input",
        bundle.to_str().unwrap(),
        "--format",
        "json",
    ];
    preview.extend_from_slice(flags);
    let previewed = as_receiver(receiver, &preview);
    let mut import = vec![
        "bundle",
        "import",
        "--input",
        bundle.to_str().unwrap(),
        "--format",
        "json",
    ];
    import.extend_from_slice(flags);
    let before = store_bytes(receiver);
    let imported = as_receiver(receiver, &import);
    assert_eq!(
        imported.status.code(),
        Some(1),
        "the import refuses: {}",
        text(&imported)
    );
    assert_eq!(
        store_bytes(receiver),
        before,
        "a refused import wrote nothing"
    );
    Ids {
        preview: value_after(&stdout(&previewed), "\"import_refusals\"", "id"),
        import: refusal_id(&stdout(&imported)),
    }
}

fn archive_id(receiver: &Path, archive: &Path, flags: &[&str]) -> Option<String> {
    let mut args = vec![
        "archive",
        "import",
        archive.to_str().unwrap(),
        "--format",
        "json",
    ];
    args.extend_from_slice(flags);
    let imported = as_receiver(receiver, &args);
    assert_eq!(
        imported.status.code(),
        Some(1),
        "the archive import refuses: {}",
        text(&imported)
    );
    refusal_id(&stdout(&imported))
}

/// A sender whose second delivery carries an AUTHOR key under the first's key id with another key, on `heads/other`.
fn author_key_conflict() -> (PathBuf, PathBuf, PathBuf, PathBuf) {
    let first = support::unique_repo("s3d-ak-first");
    support::init(&first);
    support::generation(&first, "heads/main", "k.txt", b"first\n", "first");
    let first_bundle = bundle_of(&first, "heads/main", "");
    let first_archive = archive_of(&first, "");
    let second = support::unique_repo("s3d-ak-second");
    support::init(&second);
    std::fs::write(second.join("k2.txt"), b"second\n").unwrap();
    support::ok(
        &support::prikk(&second)
            .env("PRIKK_AUTHOR_KEY_ID", support::AUTHOR_KEY_ID)
            .env(
                "PRIKK_AUTHOR_SEED_FILE",
                support::seed_file(&"11".repeat(32)),
            )
            .args(["commit", "--ref", "heads/other", "-m", "second"])
            .output()
            .unwrap(),
        "commit with another author key under the same id",
    );
    support::ok(&support::seal(&second, "heads/other"), "seal");
    let second_bundle = bundle_of(&second, "heads/other", "");
    let second_archive = archive_of(&second, "");
    (first_bundle, second_bundle, first_archive, second_archive)
}

#[test]
fn an_author_key_conflict_has_one_id_in_the_preview_the_import_and_the_archive_import() {
    let (first, second, first_archive, second_archive) = author_key_conflict();
    let receiver = keyed_receiver("s3d-ak-receiver");
    support::ok(
        &as_receiver(
            &receiver,
            &["bundle", "import", "--input", first.to_str().unwrap()],
        ),
        "the first delivery",
    );
    let ids = bundle_ids(&receiver, &second, &[]);
    assert_eq!(ids.preview.as_deref(), Some("author-key-conflict"));
    assert_eq!(
        ids.import, ids.preview,
        "the import says what the preview says"
    );
    let archive_receiver = keyed_receiver("s3d-ak-archive-receiver");
    support::ok(
        &as_receiver(
            &archive_receiver,
            &["archive", "import", first_archive.to_str().unwrap()],
        ),
        "the first archive",
    );
    assert_eq!(
        archive_id(&archive_receiver, &second_archive, &[]).as_deref(),
        Some("author-key-conflict"),
        "the archive import says it by the same id"
    );
}

#[test]
fn an_author_signature_that_does_not_verify_is_admission_refused_everywhere() {
    let sender = support::unique_repo("s3d-adm-sender");
    support::init(&sender);
    support::trust_maintainer(&sender);
    std::fs::write(sender.join("a.txt"), b"a\n").unwrap();
    support::ok(
        &as_sender(
            &sender,
            "author",
            &["commit", "--ref", "heads/main", "-m", "a"],
        ),
        "a commit whose author signature is flipped",
    );
    support::ok(
        &as_sender(
            &sender,
            "author",
            &["seal", "--allow-no-audit", "--ref", "heads/main"],
        ),
        "seal",
    );
    let bundle = bundle_of(&sender, "heads/main", "author");
    let receiver = keyed_receiver("s3d-adm-receiver");
    let ids = bundle_ids(&receiver, &bundle, &[]);
    assert_eq!(ids.preview.as_deref(), Some("admission-refused"));
    assert_eq!(
        ids.import, ids.preview,
        "the import says what the preview says"
    );
    let archive = archive_of(&sender, "author");
    let archive_receiver = keyed_receiver("s3d-adm-archive-receiver");
    // The archive's own check finds it first (`archive verify`: an unresolvable signature), before any object is admitted: that raise site has its own id.
    assert_eq!(
        archive_id(&archive_receiver, &archive, &[]).as_deref(),
        Some("archive-not-consistent")
    );
}

#[test]
fn the_refusals_of_an_adopting_import_have_their_own_ids_in_the_preview_and_the_import() {
    let sender = support::unique_repo("s3d-adopt-sender");
    support::init(&sender);
    support::generation(&sender, "heads/main", "a.txt", b"one\n", "one");
    let bundle = bundle_of(&sender, "heads/main", "");
    let archive = archive_of(&sender, "");

    // A file in the way of the tip: `worktree-files-in-the-way`, in the preview as in the import.
    let in_the_way = keyed_receiver("s3d-adopt-way");
    std::fs::write(in_the_way.join("a.txt"), b"not what the branch holds\n").unwrap();
    let ids = bundle_ids(&in_the_way, &bundle, &["--adopt"]);
    assert_eq!(ids.preview.as_deref(), Some("worktree-files-in-the-way"));
    assert_eq!(ids.import, ids.preview);
    assert_eq!(
        archive_id(&in_the_way, &archive, &["--adopt"]).as_deref(),
        Some("worktree-files-in-the-way")
    );

    // A queued commit owns the branch name: a hard adoption refusal with no id of its own.
    let queued = keyed_receiver("s3d-adopt-queued");
    std::fs::write(queued.join("q.txt"), b"queued\n").unwrap();
    support::ok(
        &support::commit(&queued, "heads/main", "queued"),
        "an unsealed commit",
    );
    let ids = bundle_ids(&queued, &bundle, &["--adopt"]);
    assert_eq!(ids.preview.as_deref(), Some("adoption-refused"));
    assert_eq!(ids.import, ids.preview);
}

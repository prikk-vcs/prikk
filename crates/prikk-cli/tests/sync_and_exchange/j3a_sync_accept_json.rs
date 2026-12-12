//! 0.60.0 J-3a (RFC 174 §4.2, Amendment 2 §2): `sync accept --format json`, `sync-accept-v1`.
//!
//! * **The counts equal the text's,** on a delivery that writes (two identical receivers, one run as text and one as JSON) and on one that **only merges signatures**
//!   (the same claim, signed a second time by another maintainer the receiver has since adopted: no new object, one gaining a signature). **Red control** (by hand,
//!   `.git-exclude/logs/0.60.0-J-3-J-4/red-control-J3a-counts-swapped.log`): `written_object_count` and `merged_object_count` swapped in the emitter.
//! * `claims_file` is the path `--claims-out` named, and `null` without it; the file holds the claim ids the document lists.
//! * A refusal is `refusal-v1` and carries no count (the `lock-conflict` row is `sync_accept_meeting_a_held_lock_changes_nothing`, in `j1b_details_and_the_store`).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use crate::support;
use crate::support::json::{Value, parse};

pub(super) fn run(repo: &Path, args: &[&str]) -> std::process::Output {
    support::prikk(repo).args(args).output().unwrap()
}

pub(super) fn out(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

pub(super) fn sender() -> PathBuf {
    let repo = support::unique_repo("j3a-sender");
    support::init(&repo);
    support::generation(&repo, "heads/main", "a.txt", b"one\n", "gen1");
    support::generation(&repo, "heads/main", "b.txt", b"two\n", "gen2");
    repo
}

pub(super) fn receiver(tag: &str) -> PathBuf {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    repo
}

/// `sync build` of `heads/main` for a receiver that holds nothing, signing claims as `key_id` with `seed`.
pub(super) fn build(
    sender: &Path,
    have_from: &Path,
    key_id: &str,
    seed: &[u8; 32],
    name: &str,
) -> PathBuf {
    let scratch = support::unique_repo("j3a-files");
    let have = scratch.join("have.bin");
    support::ok(
        &run(
            have_from,
            &[
                "sync",
                "have",
                "heads/main",
                "--output",
                have.to_str().unwrap(),
            ],
        ),
        "sync have",
    );
    let artifact = scratch.join(name);
    let built = support::prikk(sender)
        .env("PRIKK_MAINTAINER_KEY_ID", key_id)
        .env(
            "PRIKK_MAINTAINER_SEED_FILE",
            support::seed_file(&support::hex(seed)),
        )
        .args([
            "sync",
            "build",
            "heads/main",
            "--have",
            have.to_str().unwrap(),
            "--output",
            artifact.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    support::ok(&built, "sync build");
    artifact
}

fn number(document: &Value, key: &str) -> u64 {
    match document.get(key) {
        Value::Number(text) => text.parse().unwrap(),
        other => panic!("{key} is a number: {other:?}"),
    }
}

/// The value after `label: ` on the text's line, or `None` when the line is absent.
fn text_count(text: &str, label: &str) -> Option<u64> {
    text.lines()
        .find_map(|line| line.strip_prefix(&format!("{label}: ")))
        .map(|rest| rest.trim().parse().unwrap())
}

#[test]
fn the_counts_equal_the_texts_on_a_delivery_that_writes() {
    let sender = sender();
    let first = receiver("j3a-recv-text");
    let second = receiver("j3a-recv-json");
    let artifact = build(
        &sender,
        &first,
        support::MAINTAINER_KEY_ID,
        &support::MAINTAINER_SEED,
        "x.bin",
    );
    let text = out(&run(
        &first,
        &["sync", "accept", artifact.to_str().unwrap()],
    ));
    let claims_out =
        std::env::temp_dir().join(format!("j3a-claims-{}.txt", support::unique_suffix()));
    let json_output = run(
        &second,
        &[
            "sync",
            "accept",
            artifact.to_str().unwrap(),
            "--claims-out",
            claims_out.to_str().unwrap(),
            "--format",
            "json",
        ],
    );
    support::ok(&json_output, "sync accept --format json");
    let document = parse(&out(&json_output));
    assert_eq!(document.get("schema_version").as_str(), "sync-accept-v1");
    for (label, key) in [
        ("patches", "patch_count"),
        ("blobs", "blob_count"),
        ("claims", "claim_count"),
        ("tags", "tag_count"),
        ("new objects", "written_object_count"),
        ("author key material", "recorded_author_key_count"),
    ] {
        let wanted = if label == "author key material" {
            // `author key material: N recorded (…)`
            text.lines()
                .find_map(|line| line.strip_prefix("author key material: "))
                .and_then(|rest| rest.split_whitespace().next())
                .map(|n| n.parse().unwrap())
        } else {
            text_count(&text, label)
        };
        assert_eq!(Some(number(&document, key)), wanted, "{label}\n{text}");
    }
    assert!(number(&document, "written_object_count") > 0, "it writes");
    assert_eq!(number(&document, "merged_object_count"), 0);
    assert!(!text.contains("objects gaining signatures"), "{text}");
    // The claim signatures are the text's `claim <id>: <Outcome> (<key>)` lines, and the file holds the same ids.
    let listed: Vec<String> = document
        .get("claim_signatures")
        .as_array()
        .iter()
        .map(|item| item.get("claim_id").as_str().to_string())
        .collect();
    assert!(!listed.is_empty());
    for item in document.get("claim_signatures").as_array() {
        let outcome = item.get("signature").get("outcome").as_str();
        assert!(outcome == "sound" || outcome == "unverifiable");
        assert!(
            text.lines()
                .any(|line| line.contains(item.get("claim_id").as_str())
                    && line.to_lowercase().contains(outcome)),
            "{text}"
        );
    }
    let file = std::fs::read_to_string(&claims_out).unwrap();
    assert_eq!(file.lines().map(str::to_string).collect::<Vec<_>>(), listed);
    assert_eq!(
        document.get("claims_file").as_str(),
        claims_out.to_str().unwrap()
    );
    // Every patch carries an AUTHOR signature the text does not print: `sound`, a key id each.
    assert!(!document.get("author_signatures").as_array().is_empty());
    // Accepting it again writes nothing and asks for no file: `claims_file` is `null`.
    let again = parse(&out(&run(
        &second,
        &[
            "sync",
            "accept",
            artifact.to_str().unwrap(),
            "--format",
            "json",
        ],
    )));
    assert_eq!(number(&again, "written_object_count"), 0);
    assert!(again.get("claims_file").is_null());
    let _ = std::fs::remove_file(&claims_out);
}

/// A delivery that **only merges signatures**: the same claim, signed a second time by another maintainer the receiver has adopted since. Nothing is written; the
/// held claim gains the signature.
#[test]
fn the_counts_equal_the_texts_on_a_delivery_that_only_merges_signatures() {
    use prikk_store::{Ed25519MaintainerSigner, MaintainerSigner};
    let sender = sender();
    let receiver = receiver("j3a-recv-merge");
    let second_seed = [0x42u8; 32];
    let second = Ed25519MaintainerSigner::from_seed("j3a-second-maintainer", &second_seed).unwrap();
    let first_artifact = build(
        &sender,
        &receiver,
        support::MAINTAINER_KEY_ID,
        &support::MAINTAINER_SEED,
        "x1.bin",
    );
    support::ok(
        &run(
            &receiver,
            &["sync", "accept", first_artifact.to_str().unwrap()],
        ),
        "the first accept",
    );
    // The sender signs as the second maintainer, so the sender adopts that key too.
    support::ok(
        &run(
            &sender,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "j3a-second-maintainer",
                "--public-key",
                &support::hex(&second.public_key_bytes()),
            ],
        ),
        "the sender adopts the second maintainer",
    );
    let second_artifact = build(
        &sender,
        &receiver,
        "j3a-second-maintainer",
        &second_seed,
        "x2.bin",
    );
    support::ok(
        &run(
            &receiver,
            &[
                "trust",
                "maintainer",
                "add",
                "--key-id",
                "j3a-second-maintainer",
                "--public-key",
                &support::hex(&second.public_key_bytes()),
            ],
        ),
        "adopt the second maintainer",
    );
    // A clone of the receiver, so the same delivery runs once as text and once as JSON.
    let twin = support::unique_repo("j3a-recv-merge-twin");
    std::fs::remove_dir_all(&twin).ok();
    support::copy_dir_recursive(&receiver, &twin);
    let text = out(&run(
        &receiver,
        &["sync", "accept", second_artifact.to_str().unwrap()],
    ));
    let json_output = run(
        &twin,
        &[
            "sync",
            "accept",
            second_artifact.to_str().unwrap(),
            "--format",
            "json",
        ],
    );
    support::ok(&json_output, "sync accept --format json");
    let document = parse(&out(&json_output));
    assert_eq!(text_count(&text, "new objects"), Some(0), "{text}");
    assert_eq!(number(&document, "written_object_count"), 0, "{text}");
    assert_eq!(
        text_count(&text, "objects gaining signatures"),
        Some(number(&document, "merged_object_count")),
        "{text}"
    );
    assert_eq!(
        number(&document, "merged_object_count"),
        number(&document, "claim_count"),
        "one signature gained by each claim: {text}"
    );
    assert_eq!(number(&document, "merged_object_count"), 2, "{text}");
}

/// A refusal carries no count: an artifact that is not one.
#[test]
fn a_refusal_is_refusal_v1_and_carries_no_count() {
    let receiver = receiver("j3a-refusal");
    let garbage = std::env::temp_dir().join(format!("j3a-garbage-{}", support::unique_suffix()));
    std::fs::write(&garbage, b"not an artifact").unwrap();
    let output = run(
        &receiver,
        &[
            "sync",
            "accept",
            garbage.to_str().unwrap(),
            "--format",
            "json",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    let document = parse(&out(&output));
    assert_eq!(document.get("schema_version").as_str(), "refusal-v1");
    assert_eq!(document.get("command").as_str(), "sync-accept");
    assert!(!out(&output).contains("written_object_count"));
    let _ = std::fs::remove_file(&garbage);
}

/// 0.68.0 Series 1a: **a received signature's time is accepted and stored as 0.** An exchange artifact whose signatures carry a `created_at` is
/// accepted (0.67.0 refused it with `signature-created-at-not-zero`, and 0.67.0's fix gave that id here); the document is the ordinary
/// `sync-accept-v1`, and the stored signature carries 0.
#[test]
fn a_received_signature_time_is_accepted_and_stored_as_zero() {
    let sender = sender();
    let receiver = receiver("j3a-recv-time");
    let artifact = build(
        &sender,
        &receiver,
        support::MAINTAINER_KEY_ID,
        &support::MAINTAINER_SEED,
        "x.bin",
    );
    // `created_at` (8 bytes, unsigned) follows the key id and precedes the 64-byte signature's length.
    let mut unsigned_field = support::MAINTAINER_KEY_ID.as_bytes().to_vec();
    unsigned_field.extend([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 64]);
    let mut bytes = std::fs::read(&artifact).unwrap();
    let mut forged = 0;
    let mut from = 0;
    while let Some(found) = bytes[from..]
        .windows(unsigned_field.len())
        .position(|window| window == unsigned_field)
    {
        let at = from + found;
        bytes[at + support::MAINTAINER_KEY_ID.len() + 7] = 7;
        from = at + unsigned_field.len();
        forged += 1;
    }
    assert!(forged > 0, "a maintainer signature in the artifact");
    std::fs::write(&artifact, bytes).unwrap();

    let output = run(
        &receiver,
        &[
            "sync",
            "accept",
            artifact.to_str().unwrap(),
            "--format",
            "json",
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{}", out(&output));
    let document = parse(&out(&output));
    assert_eq!(document.get("schema_version").as_str(), "sync-accept-v1");
    assert!(number(&document, "written_object_count") > 0);
    // Every claim the delivery carried is stored with 0 in its signatures.
    let layout = prikk_store::RepositoryLayout::open(&receiver).unwrap();
    let claim_ids: Vec<String> = document
        .get("claim_signatures")
        .as_array()
        .iter()
        .map(|item| item.get("claim_id").as_str().to_string())
        .collect();
    assert!(!claim_ids.is_empty());
    use prikk_store::ObjectReader as _;
    let store = prikk_store::FileObjectStore::new(layout);
    for claim_id in claim_ids {
        let id = claim_id.parse().expect("a claim id");
        let stored = store.read_object(id).unwrap().expect("the claim is stored");
        assert!(
            stored
                .signatures
                .iter()
                .all(|signature| signature.created_at == 0),
            "{claim_id}"
        );
    }
}

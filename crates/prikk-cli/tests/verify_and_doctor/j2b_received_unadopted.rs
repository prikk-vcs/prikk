//! 0.60.0 J-2b (RFC 172 §3D): received history signed by a key this repository has not adopted is **information**, only while it is reachable from
//! nothing but `remotes/` refs. **One repository, one block moved between the two sides:**
//!
//! | the block (signed by an unadopted key) is reached by | `verify` | `publication_trust_issues[]` | `received_unadopted[]` |
//! |---|---|---|---|
//! | a received ref only | **exit 0** | empty | the block and the received RefState |
//! | the received ref **and** a local branch made at it | **exit 1** | the block | the received RefState only |
//! | the received ref **and** a local tag at it | **exit 1** | the block | the received RefState only |
//! | the received ref only again (the local ref gone) | **exit 0** | empty | the block and the received RefState |
//!
//! The last row is the first state restored from a copy taken before the local ref was published: no command deletes a local ref, so "deleted
//! again" is the repository as it was. `doctor` classifies each state as `verify` does (an `info`, never an error, for the first and last).
//!
//! **Red controls** (run by hand, logged in `.git-exclude/logs/0.60.0-J-2b/`): classify by "reachable from some `remotes/` ref" instead of "only
//! from `remotes/`" (the branch row must fail), and drop tags from the local side (the tag row must fail).

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use crate::support;
use crate::support::json::{Value, parse};
use prikk_object::{
    BlockKind, BlockPayload, CanonicalEncode, ObjectEnvelope, ObjectId, ObjectType, RefKind,
    RefStatePayload, RefUpdatePayload,
};
use prikk_store::{
    Ed25519MaintainerSigner, FileObjectStore, MaintainerSigner, ObjectWriteSession, ObjectWriter,
    RefPublication, RefStore, RepositoryLayout, compute_patch_set_digest_and_count_from_block,
    create_local_tag, maintainer_signature,
};

pub(super) fn adopted() -> Ed25519MaintainerSigner {
    Ed25519MaintainerSigner::from_seed(support::MAINTAINER_KEY_ID, &support::MAINTAINER_SEED)
        .unwrap()
}

const STRANGER_KEY_ID: &str = "stranger-key";

fn stranger() -> Ed25519MaintainerSigner {
    Ed25519MaintainerSigner::from_seed(STRANGER_KEY_ID, &[9u8; 32]).unwrap()
}

fn signed(
    object_type: ObjectType,
    schema_version: u32,
    payload: Vec<u8>,
    signer: &Ed25519MaintainerSigner,
) -> ObjectEnvelope {
    let mut envelope = ObjectEnvelope::unsigned(object_type, schema_version, payload);
    let id = envelope.object_id();
    envelope
        .add_signature(maintainer_signature(signer, object_type, id).unwrap())
        .unwrap();
    envelope
}

/// A repository with its genesis on `heads/main` (adopted key), and one more block over it, **signed by a key this repository has not adopted**, held
/// only through the received ref `remotes/heads/side` (whose RefState the same stranger signed).
fn repository_with_received_block(tag: &str) -> (PathBuf, ObjectId) {
    repository_with_received_block_signed_by(tag, Some(&stranger()))
}

fn repository_with_received_block_signed_by(
    tag: &str,
    block_signer: Option<&Ed25519MaintainerSigner>,
) -> (PathBuf, ObjectId) {
    match block_signer {
        Some(signer) => repository_with_received_block_signed_by_all(tag, &[signer]),
        None => repository_with_received_block_signed_by_all(tag, &[]),
    }
}

/// As above, the block carrying **every** signature in `block_signers`, in order (none: an unsigned block).
fn repository_with_received_block_signed_by_all(
    tag: &str,
    block_signers: &[&Ed25519MaintainerSigner],
) -> (PathBuf, ObjectId) {
    let (repo, genesis) = repository_with_genesis(tag);
    let block_id = add_received_block(&repo, genesis, block_signers);
    (repo, block_id)
}

/// A repository with its genesis on `heads/main`, signed by the adopted key. (0.70.0 Series 4b-fix2: split from the builder below, so a test can copy the repository before the
/// received block arrives.)
pub(super) fn repository_with_genesis(tag: &str) -> (PathBuf, ObjectId) {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    support::generation(&repo, "heads/main", "README.md", b"genesis\n", "genesis");
    let genesis = {
        let output = support::prikk(&repo)
            .args(["log", "--format", "json"])
            .output()
            .unwrap();
        let value = parse(&String::from_utf8_lossy(&output.stdout));
        value.get("blocks").as_array()[0]
            .get("block_id")
            .as_str()
            .parse::<ObjectId>()
            .unwrap()
    };
    (repo, genesis)
}

/// One more block over `genesis`, carrying **every** signature in `block_signers`, held only through the received ref `remotes/heads/side` (whose RefState the stranger signed).
pub(super) fn add_received_block(
    repo: &Path,
    genesis: ObjectId,
    block_signers: &[&Ed25519MaintainerSigner],
) -> ObjectId {
    let layout = RepositoryLayout::open(repo).unwrap();
    let mut store = FileObjectStore::new(layout.clone());
    // A child with no patches of its own has its parent's state.
    let genesis_state_root = {
        use prikk_store::ObjectReader;
        let envelope = store
            .read_typed(genesis, ObjectType::Block)
            .unwrap()
            .unwrap();
        BlockPayload::decode_canonical(&envelope.canonical_payload)
            .unwrap()
            .state_merkle_root
    };
    let block_payload = BlockPayload {
        parent_block_ids: vec![genesis],
        kind: BlockKind::Normal,
        patch_ids: Vec::new(),
        state_merkle_root: genesis_state_root,
        snapshot_blob_ref: None,
        mainline_parent_id: None,
        merge_baseline_block_id: None,
    };
    let mut block = ObjectEnvelope::unsigned(
        ObjectType::Block,
        2,
        block_payload.to_canonical_bytes().unwrap(),
    );
    let signed_id = block.object_id();
    for signer in block_signers {
        block
            .add_signature(maintainer_signature(*signer, ObjectType::Block, signed_id).unwrap())
            .unwrap();
    }
    let block_id = store.write_object(&block).unwrap();
    let state_payload = RefStatePayload {
        ref_name: "heads/side".to_string(),
        kind: RefKind::Branch,
        target_object_id: block_id,
        update_seq: 1,
        previous_ref_state_id: None,
        required_attestation_ids: Vec::new(),
        closed: false,
    };
    let state = signed(
        ObjectType::RefState,
        1,
        state_payload.to_canonical_bytes().unwrap(),
        &stranger(),
    );
    let state_id = store.write_object(&state).unwrap();
    prikk_store::write_received_pointer_for_test(&layout, "remotes/heads/side", state_id).unwrap();
    block_id
}

/// A local branch `heads/topic` at `target`, published by the adopted key (a branch this repository made).
pub(super) fn publish_local_branch(repo: &Path, target: ObjectId) {
    let layout = RepositoryLayout::open(repo).unwrap();
    let signer = adopted();
    let state_payload = RefStatePayload {
        ref_name: "heads/topic".to_string(),
        kind: RefKind::Branch,
        target_object_id: target,
        update_seq: 1,
        previous_ref_state_id: None,
        required_attestation_ids: Vec::new(),
        closed: false,
    };
    let ref_state = signed(
        ObjectType::RefState,
        1,
        state_payload.to_canonical_bytes().unwrap(),
        &signer,
    );
    let ref_state_id = ref_state.object_id();
    let update_payload = RefUpdatePayload {
        ref_name: "heads/topic".to_string(),
        old_ref_state_id: None,
        new_ref_state_id: ref_state_id,
        new_target_object_id: target,
        update_seq: 1,
        created_at: 0,
        author_key_id: signer.key_id().to_string(),
    };
    let ref_update = signed(
        ObjectType::RefUpdate,
        1,
        update_payload.to_canonical_bytes().unwrap(),
        &signer,
    );
    RefStore::new(layout)
        .publish(&RefPublication {
            ref_name: "heads/topic".to_string(),
            expected_previous_ref_state_id: None,
            ref_state,
            ref_update,
        })
        .unwrap();
}

/// A local tag `tags/pin` at `target`, through the one function `tag create` and `sync adopt-tag` both write a tag with.
fn publish_local_tag(repo: &Path, target: ObjectId) {
    let layout = RepositoryLayout::open(repo).unwrap();
    let reader = FileObjectStore::new(layout.clone());
    let (digest, count) = compute_patch_set_digest_and_count_from_block(&reader, target).unwrap();
    // 0.66.0: no tag is written on history the repository does not trust, so the stranger's key is adopted for the write and removed
    // again, which leaves the same repository: a local tag over a block no adopted key signed.
    let stranger = stranger();
    let public_key: String = stranger
        .public_key_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    prikk_store::add_trusted_maintainer(&layout, stranger.key_id(), &public_key).unwrap();
    let mut session = ObjectWriteSession::open(&layout).unwrap();
    create_local_tag(
        &layout,
        &mut session,
        "tags/pin",
        target,
        None,
        digest,
        count,
        &adopted(),
    )
    .unwrap();
    drop(session);
    assert_eq!(
        prikk_store::remove_trusted_maintainer(&layout, stranger.key_id()).unwrap(),
        prikk_store::Removal::Removed
    );
}

pub(super) struct Run {
    pub(super) code: i32,
    pub(super) text: String,
    pub(super) json: Value,
}

pub(super) fn verify(repo: &Path) -> Run {
    let text = support::prikk(repo).args(["verify"]).output().unwrap();
    let json = support::prikk(repo)
        .args(["verify", "--format", "json"])
        .output()
        .unwrap();
    let json_value = parse(&String::from_utf8_lossy(&json.stdout));
    assert_eq!(
        text.status.code(),
        json.status.code(),
        "text and JSON exit codes agree"
    );
    Run {
        code: text.status.code().unwrap_or(-1),
        text: format!(
            "{}{}",
            String::from_utf8_lossy(&text.stdout),
            String::from_utf8_lossy(&text.stderr)
        ),
        json: json_value,
    }
}

fn ids(value: &Value, field: &str) -> Vec<(String, String)> {
    value
        .get(field)
        .as_array()
        .iter()
        .map(|item| {
            (
                item.get("object_type").as_str().to_string(),
                item.get("object_id").as_str().to_string(),
            )
        })
        .collect()
}

fn received_only(run: &Run, block: ObjectId) {
    assert_eq!(run.code, 0, "{}", run.text);
    assert!(run.json.get("verdict").get("ok").as_bool());
    assert!(
        run.json
            .get("publication_trust_issues")
            .as_array()
            .is_empty()
    );
    let rows = ids(&run.json, "received_unadopted");
    assert!(
        rows.contains(&("block".to_string(), block.to_string())),
        "{rows:?}"
    );
    assert!(rows.iter().any(|(kind, _)| kind == "ref-state"), "{rows:?}");
    for row in run.json.get("received_unadopted").as_array() {
        assert_eq!(row.get("code").as_str(), "PRIKK-TRUST-RECEIVED-UNADOPTED");
        assert_eq!(row.get("key_id").as_str(), STRANGER_KEY_ID);
        let message = row.get("message").as_str();
        assert!(
            message.contains("which this repository has not adopted, is not verified"),
            "{message}"
        );
        assert!(
            message.contains("prikk trust maintainer add --key-id stranger-key"),
            "{message}"
        );
        // An adoption is a trust decision a person makes: no repair, no argv, on the item.
        // (the item's own fields are exactly these five)
        let Value::Object(fields) = row else {
            panic!("an item is an object")
        };
        let names: Vec<&str> = fields.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            ["code", "key_id", "message", "object_id", "object_type"]
        );
    }
    assert!(
        run.text.contains("publication trust issues: 0"),
        "{}",
        run.text
    );
    assert!(
        run.text.contains("received-unadopted [PRIKK-TRUST-RECEIVED-UNADOPTED]: received history signed by stranger-key, which this repository has not adopted, is not verified"),
        "{}",
        run.text
    );
}

fn blocking(run: &Run, block: ObjectId) {
    assert_eq!(run.code, 1, "{}", run.text);
    assert!(!run.json.get("verdict").get("ok").as_bool());
    let issues = ids(&run.json, "publication_trust_issues");
    assert!(
        issues.contains(&("block".to_string(), block.to_string())),
        "the block blocks: {issues:?}"
    );
    for issue in run.json.get("publication_trust_issues").as_array() {
        assert_eq!(
            issue.get("code").as_str(),
            "PRIKK-TRUST-PUBLICATION-UNTRUSTED"
        );
    }
    // The block is no longer information: a local ref reaches it.
    let rows = ids(&run.json, "received_unadopted");
    assert!(
        !rows.contains(&("block".to_string(), block.to_string())),
        "{rows:?}"
    );
    // The received RefState is still reached by the received ref alone.
    assert!(rows.iter().any(|(kind, _)| kind == "ref-state"), "{rows:?}");
    assert!(run.text.contains(&format!(
        "publication-trust [PRIKK-TRUST-PUBLICATION-UNTRUSTED]: block {block} has no trusted MAINTAINER signature"
    )), "{}", run.text);
}

fn doctor_says(repo: &Path, info: bool) {
    let output = support::prikk(repo).args(["doctor"]).output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let info_line = "info [PRIKK-TRUST-RECEIVED-UNADOPTED]";
    let error_line = "error [PRIKK-TRUST-PUBLICATION-UNTRUSTED]";
    assert!(text.contains(info_line), "{text}");
    assert_eq!(text.contains(error_line), !info, "{text}");
    assert_eq!(output.status.code() == Some(0), info, "{text}");
}

#[test]
fn a_block_moves_between_received_only_and_local_and_back() {
    let (repo, block) = repository_with_received_block("j2b-four-cases");
    // The state before any local ref reaches the block, copied twice: one for the branch, one for the tag.
    let for_tag = support::unique_repo("j2b-four-cases-tag");
    std::fs::remove_dir_all(&for_tag).ok();
    support::copy_dir_recursive(&repo, &for_tag);
    let before = support::unique_repo("j2b-four-cases-before");
    std::fs::remove_dir_all(&before).ok();
    support::copy_dir_recursive(&repo, &before);

    // 1. A received ref only: information, exit 0.
    received_only(&verify(&repo), block);
    doctor_says(&repo, true);

    // 2. A local branch made at it: blocking, exit 1.
    publish_local_branch(&repo, block);
    blocking(&verify(&repo), block);
    doctor_says(&repo, false);

    // 3. A tag at it (a fresh copy of state 1): blocking, exit 1.
    publish_local_tag(&for_tag, block);
    blocking(&verify(&for_tag), block);

    // 4. The local ref gone again (the repository as it was): information, exit 0.
    received_only(&verify(&before), block);
    doctor_says(&before, true);
}

/// An object that is **unsigned** is not "received history signed by an unadopted key": it blocks even when only a received ref reaches it (RFC 172 §3D
/// names one finding, and it has a key).
#[test]
fn an_unsigned_received_block_is_still_an_issue() {
    let (repo, block) = repository_with_received_block_signed_by("j2b-unsigned", None);
    let run = verify(&repo);
    assert_eq!(run.code, 1, "{}", run.text);
    let issues = ids(&run.json, "publication_trust_issues");
    assert!(
        issues.contains(&("block".to_string(), block.to_string())),
        "{issues:?}"
    );
    let rows = ids(&run.json, "received_unadopted");
    assert!(
        !rows.contains(&("block".to_string(), block.to_string())),
        "{rows:?}"
    );
}

/// J-2 review follow-up 1: **a forged signature on received-only history stays a failure.** A block only a received ref reaches, signed under the **adopted** key's id
/// with another key's bytes (what a hostile peer sends), is an item of `publication_trust_issues[]` (`PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`), never of
/// `received_unadopted[]`: exit 1 in text and JSON, and `doctor` says `error`. **The same with a second signature, by an unadopted key, on the same block** (the
/// forgery is not diluted by a signature that alone would only be information).
///
/// **Red control** (by hand, `.git-exclude/logs/0.60.0-J-3-J-4/red-control-I0-both-guards-removed.log`): remove both guards in `received_unadopted_of` (the code check
/// and the outcome check) and this fails.
#[test]
fn a_forged_signature_on_received_only_history_stays_a_failure() {
    let forger =
        Ed25519MaintainerSigner::from_seed(support::MAINTAINER_KEY_ID, &[5u8; 32]).unwrap();
    let stranger = stranger();
    for (tag, signers) in [
        ("j2b-forged", vec![&forger]),
        ("j2b-forged-and-unadopted", vec![&forger, &stranger]),
    ] {
        let (repo, block) = repository_with_received_block_signed_by_all(tag, &signers);
        let run = verify(&repo);
        assert_eq!(run.code, 1, "{tag}: {}", run.text);
        assert!(!run.json.get("verdict").get("ok").as_bool(), "{tag}");
        let issues = run.json.get("publication_trust_issues").as_array();
        assert!(
            issues.iter().any(|issue| {
                issue.get("object_id").as_str() == block.to_string()
                    && issue.get("code").as_str() == "PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE"
            }),
            "{tag}: the forged block is a publication-trust issue: {:?}",
            run.json.get("publication_trust_issues")
        );
        let rows = ids(&run.json, "received_unadopted");
        assert!(
            !rows.contains(&("block".to_string(), block.to_string())),
            "{tag}: a forged block is never information: {rows:?}"
        );
        assert!(
            run.text.contains(&format!(
                "publication-trust [PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE]: block {block}"
            )),
            "{tag}: {}",
            run.text
        );
        let output = support::prikk(&repo).args(["doctor"]).output().unwrap();
        let doctor = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            doctor.contains("error [PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE]"),
            "{tag}: {doctor}"
        );
        assert_ne!(output.status.code(), Some(0), "{tag}: {doctor}");
    }
}

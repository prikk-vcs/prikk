//! 0.60.0 J-2d (RFC 172 §3E): `recognized by <key id> (<outcome>)`, who first sealed a block, in `show <block>` and `log` (text and JSON).
//!
//! * A block with **one** claim that recognizes it: the text line, and `recognized_by[]` with one item, `{claim_id, signature: {outcome, key_id}}`.
//! * A block with **several** claims (a sound one, an unverifiable one and an invalid one): one text line each and one item each, in claim-id order; **an array
//!   serves one or several**, so a consumer never meets a `null`. **Red control** (by hand, `.git-exclude/logs/0.60.0-J-2d/`): `log` lists only the first claim.
//! * A block **no claim recognizes:** no text line, `recognized_by: []` (always written, P).
//! * `show <patch id>` has none: `recognized_by: []`, no line.
//! * **No claim-format change:** the claims are written with the format the store always had.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;

use super::j2c_log_paths::{log_json, run, stdout};
use crate::support;
use crate::support::json::{Value, parse};
use prikk_object::{
    CanonicalEncode, ObjectEnvelope, ObjectId, ObjectType, RecognitionClaimPayload,
};
use prikk_store::{
    Ed25519MaintainerSigner, FileObjectStore, ObjectWriter, RepositoryLayout, maintainer_signature,
};

fn write_claim(
    repo: &Path,
    block_id: ObjectId,
    patch_ids: Vec<ObjectId>,
    parents: Vec<ObjectId>,
    signer: &Ed25519MaintainerSigner,
) -> ObjectId {
    let layout = RepositoryLayout::open(repo).unwrap();
    let mut store = FileObjectStore::new(layout);
    let payload = RecognitionClaimPayload {
        block_id,
        patch_ids,
        parent_block_ids: parents,
    };
    let mut envelope = ObjectEnvelope::unsigned(
        ObjectType::RecognitionClaim,
        1,
        payload.to_canonical_bytes().unwrap(),
    );
    let claim_id = envelope.object_id();
    envelope
        .add_signature(
            maintainer_signature(signer, ObjectType::RecognitionClaim, claim_id).unwrap(),
        )
        .unwrap();
    store.write_object(&envelope).unwrap()
}

/// A repository of three blocks and the ids of the first two (genesis and the one after it), with their patches.
fn repository(tag: &str) -> (std::path::PathBuf, Vec<(String, Vec<String>)>) {
    let repo = support::unique_repo(tag);
    support::init(&repo);
    for index in 0..3 {
        std::fs::write(repo.join("a.txt"), format!("edit {index}\n")).unwrap();
        super::j2c_log_paths::commit_seal(&repo, &format!("e{index}"));
    }
    let log = log_json(&repo, &["--limit", "10"]);
    let blocks = log
        .get("blocks")
        .as_array()
        .iter()
        .map(|block| {
            (
                block.get("block_id").as_str().to_string(),
                block
                    .get("patch_messages")
                    .as_array()
                    .iter()
                    .map(|patch| patch.get("patch_id").as_str().to_string())
                    .collect(),
            )
        })
        .collect();
    (repo, blocks)
}

fn id(text: &str) -> ObjectId {
    text.parse().unwrap()
}

fn items(value: &Value) -> Vec<(String, String, Option<String>)> {
    value
        .get("recognized_by")
        .as_array()
        .iter()
        .map(|item| {
            let signature = item.get("signature");
            (
                item.get("claim_id").as_str().to_string(),
                signature.get("outcome").as_str().to_string(),
                match signature.get("key_id") {
                    Value::String(key) => Some(key.clone()),
                    Value::Null => None,
                    other => panic!("key_id is a string or null: {other:?}"),
                },
            )
        })
        .collect()
}

#[test]
fn log_and_show_name_who_recognized_a_block() {
    let (repo, blocks) = repository("j2d-recognized");
    // blocks are newest first: [tip, middle, genesis]
    let (tip_id, _) = &blocks[0];
    let (genesis_id, genesis_patches) = &blocks[2];
    let (middle_id, middle_patches) = &blocks[1];

    // Before any claim: always written, empty; no text line.
    let log = log_json(&repo, &[]);
    for block in log.get("blocks").as_array() {
        assert!(items(block).is_empty());
        let Value::Object(fields) = block else {
            panic!()
        };
        assert!(fields.contains_key("recognized_by"), "P: always present");
    }
    assert!(!stdout(&run(&repo, &["log"])).contains("recognized by"));

    // One claim for the middle block, signed by the adopted maintainer key: sound.
    let adopted =
        Ed25519MaintainerSigner::from_seed(support::MAINTAINER_KEY_ID, &support::MAINTAINER_SEED)
            .unwrap();
    let middle_claim = write_claim(
        &repo,
        id(middle_id),
        middle_patches.iter().map(|p| id(p)).collect(),
        vec![id(genesis_id)],
        &adopted,
    );
    // Three for the genesis block: sound, unverifiable (a key not adopted here) and invalid (the adopted key's id, another key's signature).
    let stranger = Ed25519MaintainerSigner::from_seed("stranger-key", &[9u8; 32]).unwrap();
    let forger =
        Ed25519MaintainerSigner::from_seed(support::MAINTAINER_KEY_ID, &[5u8; 32]).unwrap();
    let genesis_patch_ids: Vec<ObjectId> = genesis_patches.iter().map(|p| id(p)).collect();
    let sound = write_claim(
        &repo,
        id(genesis_id),
        genesis_patch_ids.clone(),
        vec![],
        &adopted,
    );
    let unverifiable = write_claim(
        &repo,
        id(genesis_id),
        genesis_patch_ids
            .iter()
            .copied()
            .chain([id(middle_id)])
            .collect(),
        vec![],
        &stranger,
    );
    let invalid = write_claim(
        &repo,
        id(genesis_id),
        genesis_patch_ids
            .iter()
            .copied()
            .chain([id(tip_id)])
            .collect(),
        vec![],
        &forger,
    );
    let mut expected_genesis = vec![
        (
            sound.to_string(),
            "sound".to_string(),
            Some(support::MAINTAINER_KEY_ID.to_string()),
        ),
        (
            unverifiable.to_string(),
            "unverifiable".to_string(),
            Some("stranger-key".to_string()),
        ),
        (
            invalid.to_string(),
            "invalid".to_string(),
            Some(support::MAINTAINER_KEY_ID.to_string()),
        ),
    ];
    expected_genesis.sort();

    let log = log_json(&repo, &[]);
    let by_block = |block_id: &str| -> Vec<(String, String, Option<String>)> {
        let block = log
            .get("blocks")
            .as_array()
            .iter()
            .find(|block| block.get("block_id").as_str() == block_id)
            .unwrap();
        items(block)
    };
    assert!(by_block(tip_id).is_empty(), "no claim recognizes the tip");
    assert_eq!(
        by_block(middle_id),
        vec![(
            middle_claim.to_string(),
            "sound".to_string(),
            Some(support::MAINTAINER_KEY_ID.to_string())
        )]
    );
    let mut genesis_items = by_block(genesis_id);
    assert_eq!(
        genesis_items.len(),
        3,
        "an array serves several claims: {genesis_items:?}"
    );
    genesis_items.sort();
    assert_eq!(genesis_items, expected_genesis);
    // In claim-id order as printed.
    let printed: Vec<String> = log
        .get("blocks")
        .as_array()
        .iter()
        .find(|block| block.get("block_id").as_str() == genesis_id)
        .map(|block| items(block).into_iter().map(|item| item.0).collect())
        .unwrap();
    let mut sorted = printed.clone();
    sorted.sort();
    assert_eq!(printed, sorted, "claim-id order");

    // The text: one line per claim, `recognized by <key id> (<outcome>)`.
    let text = stdout(&run(&repo, &["log"]));
    assert_eq!(
        text.matches("recognized by ").count(),
        4,
        "one line per claim: {text}"
    );
    for line in [
        format!("recognized by {} (sound)", support::MAINTAINER_KEY_ID),
        "recognized by stranger-key (unverifiable)".to_string(),
        format!("recognized by {} (invalid)", support::MAINTAINER_KEY_ID),
    ] {
        assert!(text.contains(&format!("  {line}\n")), "{line} in {text}");
    }

    // `show <block>`: the same, text and JSON.
    let shown = parse(&stdout(&run(
        &repo,
        &["show", genesis_id, "--format", "json"],
    )));
    let mut shown_items = items(&shown);
    shown_items.sort();
    assert_eq!(shown_items, expected_genesis);
    let shown_text = stdout(&run(&repo, &["show", genesis_id]));
    assert_eq!(
        shown_text.matches("recognized by ").count(),
        3,
        "{shown_text}"
    );
    assert!(shown_text.contains("recognized by stranger-key (unverifiable)\n"));
    // A block no claim recognizes: none. A patch id: none.
    let tip_shown = parse(&stdout(&run(&repo, &["show", tip_id, "--format", "json"])));
    assert!(items(&tip_shown).is_empty());
    assert!(!stdout(&run(&repo, &["show", tip_id])).contains("recognized by"));
    let patch_shown = parse(&stdout(&run(
        &repo,
        &["show", &genesis_patches[0], "--format", "json"],
    )));
    assert!(
        items(&patch_shown).is_empty(),
        "a patch id is recognized by nothing"
    );
    // The claims do not change what the block or the repository says: `verify` and the sealed history are as they were.
    support::ok(&run(&repo, &["verify"]), "verify with claims held");
}

/// Not a test: `PRIKK_J2D_CLAIMS_REPO=<repo> cargo test … write_one_claim_per_block -- --ignored` writes one claim, signed by the adopted maintainer key of
/// `support`, for each block `log` lists (the whole history), so the cost of `recognized by` on a long history can be measured. Writes nothing without the
/// variable.
#[test]
#[ignore = "a measurement harness: it writes claims into the repository PRIKK_J2D_CLAIMS_REPO names"]
fn write_one_claim_per_block_for_the_cost_measurement() {
    let Ok(repo) = std::env::var("PRIKK_J2D_CLAIMS_REPO") else {
        return;
    };
    let repo = std::path::PathBuf::from(repo);
    // Adopt the test maintainer key in this repository, so the claims read `sound` (and cost the Ed25519 verification a sound claim costs).
    support::trust_maintainer(&repo);
    let log = log_json(&repo, &["--limit", "100000"]);
    let signer =
        Ed25519MaintainerSigner::from_seed(support::MAINTAINER_KEY_ID, &support::MAINTAINER_SEED)
            .unwrap();
    let mut written = 0;
    for block in log.get("blocks").as_array() {
        let parents: Vec<ObjectId> = block
            .get("parent_block_ids")
            .as_array()
            .iter()
            .map(|parent| id(parent.as_str()))
            .collect();
        let patches: Vec<ObjectId> = block
            .get("patch_messages")
            .as_array()
            .iter()
            .map(|patch| id(patch.get("patch_id").as_str()))
            .collect();
        write_claim(
            &repo,
            id(block.get("block_id").as_str()),
            patches,
            parents,
            &signer,
        );
        written += 1;
    }
    eprintln!("wrote {written} claims");
}

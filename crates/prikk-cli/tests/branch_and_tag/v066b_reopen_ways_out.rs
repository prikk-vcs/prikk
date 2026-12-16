//! 0.66.0 Series 4b (owner ruling Q6), through the compiled binary: **`branch reopen`'s ways out are chosen by the kind of the first
//! finding.** A removed key keeps 0.65.0's words (`v065s3_branch_reopen`). A retirement is not undone, and a record with no signature or
//! with one that does not verify is not mended by any change of keys, so none of those three offers to add a key back. And a cut policy
//! file says so, where it said that no key had been adopted.
//!
//! **Red controls:** give every kind the removed key's sentence; remove the partial-bytes arm of the policy read.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::path::Path;

use prikk_object::{
    BlockKind, BlockPayload, CanonicalEncode, ObjectEnvelope, ObjectId, ObjectType, RefKind,
    RefStatePayload, RefUpdatePayload,
};
use prikk_store::{
    Ed25519MaintainerSigner, FileObjectStore, ObjectReader, ObjectWriteSession, ObjectWriter,
    RefPublication, RefStore, RepositoryLayout, maintainer_signature,
};

use super::v065s3_branch_reopen::{
    SEED_ONE, adopt, commit_on_main, ok, one, pointer, prikk, seal_main, seeded, state_of, stderr,
    unique_repo,
};
use crate::support;

const SEED_TWO: &str = "2222222222222222222222222222222222222222222222222222222222222222";

/// The refusal of `branch reopen <name>`, which writes nothing.
fn refused(repo: &Path, name: &str) -> String {
    let before = pointer(repo, name);
    let out = one(repo, &["branch", "reopen", name]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert_eq!(pointer(repo, name), before, "a refusal writes nothing");
    stderr(&out)
}

fn tip_block(repo: &Path, name: &str) -> ObjectId {
    state_of(repo, pointer(repo, name)).target_object_id
}

/// The way out the three kinds share, followed to the end: the named block takes a new branch.
fn start_over_from(repo: &Path, said: &str, block: ObjectId) {
    assert!(
        said.contains(&format!(
            "start a new branch from {block}, the newest block of "
        )),
        "{said}"
    );
    ok(
        &one(
            repo,
            &[
                "branch",
                "create",
                "heads/new",
                "--from",
                &block.to_string(),
            ],
        ),
        "branch create --from the named block",
    );
}

#[test]
fn a_retired_key_past_its_point_is_not_offered_back() {
    let repo = seeded("v066b-retired");
    let root = tip_block(&repo, "heads/main");
    adopt(&repo, "key-two", SEED_TWO);
    commit_on_main(&repo, "two\n");
    seal_main(&repo, "key-two", SEED_TWO);
    ok(
        &one(
            &repo,
            &["branch", "create", "heads/x", "--from", "heads/main"],
        ),
        "branch create",
    );
    ok(&one(&repo, &["branch", "close", "heads/x"]), "branch close");
    ok(
        &one(
            &repo,
            &[
                "trust",
                "maintainer",
                "retire",
                "--key-id",
                "key-two",
                "--at",
                &format!("heads/main={root}"),
            ],
        ),
        "retire at the root",
    );

    let said = refused(&repo, "heads/x");
    assert!(
        // 0.67.0 W: the way out that works in place first, then the finding.
        said.contains("`. The first finding, PRIKK-TRUST-SIGNED-AFTER-RETIREMENT: "),
        "{said}"
    );
    assert!(
        said.contains("Ways out: a retirement is not undone, so no change of keys makes that work count: leave heads/x closed and "),
        "{said}"
    );
    assert!(!said.contains("add it back"), "{said}");
    start_over_from(&repo, &said, root);
    let _ = std::fs::remove_dir_all(&repo);
}

/// A closed `heads/y` whose tip is a Block on top of `heads/main`'s, signed as `signers` says (none: unsigned). The Block is written and
/// published through the library, as no command makes one.
fn closed_branch_with_a_planted_tip(
    tag: &str,
    signers: &[Ed25519MaintainerSigner],
) -> (std::path::PathBuf, ObjectId) {
    let repo = seeded(tag);
    let root = tip_block(&repo, "heads/main");
    let layout = RepositoryLayout::open(&repo).unwrap();
    let mut store = FileObjectStore::new(layout.clone());
    let parent = store.read_typed(root, ObjectType::Block).unwrap().unwrap();
    let payload = BlockPayload {
        parent_block_ids: vec![root],
        kind: BlockKind::Normal,
        patch_ids: Vec::new(),
        state_merkle_root: BlockPayload::decode_canonical(&parent.canonical_payload)
            .unwrap()
            .state_merkle_root,
        snapshot_blob_ref: None,
        mainline_parent_id: None,
        merge_baseline_block_id: None,
    };
    let mut block =
        ObjectEnvelope::unsigned(ObjectType::Block, 2, payload.to_canonical_bytes().unwrap());
    let id = block.object_id();
    for signer in signers {
        block
            .add_signature(maintainer_signature(signer, ObjectType::Block, id).unwrap())
            .unwrap();
    }
    let planted = store.write_object(&block).unwrap();

    let key_one = signer(SEED_ONE);
    let signed = |object_type, bytes: Vec<u8>| {
        let mut envelope = ObjectEnvelope::unsigned(object_type, 1, bytes);
        let id = envelope.object_id();
        envelope
            .add_signature(maintainer_signature(&key_one, object_type, id).unwrap())
            .unwrap();
        envelope
    };
    let state = RefStatePayload {
        ref_name: "heads/y".to_string(),
        kind: RefKind::Branch,
        target_object_id: planted,
        update_seq: 1,
        previous_ref_state_id: None,
        required_attestation_ids: Vec::new(),
        closed: false,
    };
    let state = signed(ObjectType::RefState, state.to_canonical_bytes().unwrap());
    let update = RefUpdatePayload {
        ref_name: "heads/y".to_string(),
        old_ref_state_id: None,
        new_ref_state_id: state.object_id(),
        new_target_object_id: planted,
        update_seq: 1,
        created_at: 0,
        author_key_id: "key-one".to_string(),
    };
    let publication = RefPublication {
        ref_name: "heads/y".to_string(),
        expected_previous_ref_state_id: None,
        ref_state: state,
        ref_update: signed(ObjectType::RefUpdate, update.to_canonical_bytes().unwrap()),
    };
    let mut session = ObjectWriteSession::open(&layout).unwrap();
    RefStore::new(layout)
        .publish_with_object_store(&mut session, &publication)
        .unwrap();
    drop(session);
    ok(&one(&repo, &["branch", "close", "heads/y"]), "branch close");
    (repo, root)
}

fn signer(seed_hex: &str) -> Ed25519MaintainerSigner {
    let mut seed = [0_u8; 32];
    for (index, byte) in seed.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&seed_hex[index * 2..index * 2 + 2], 16).unwrap();
    }
    Ed25519MaintainerSigner::from_seed("key-one", &seed).unwrap()
}

#[test]
fn a_record_with_no_signature_is_not_mended_by_keys() {
    let (repo, root) = closed_branch_with_a_planted_tip("v066b-unsigned", &[]);
    let said = refused(&repo, "heads/y");
    assert!(
        said.contains("Ways out: the record carries no maintainer signature, so no change of keys makes it count: restore `.prikk/` from a sound copy, or leave heads/y closed and "),
        "{said}"
    );
    assert!(!said.contains("add it back"), "{said}");
    start_over_from(&repo, &said, root);
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_signature_that_does_not_verify_is_not_mended_by_keys() {
    // Key one's name over another seed's bytes.
    let forged = signer(SEED_TWO);
    let (repo, root) = closed_branch_with_a_planted_tip("v066b-forged", &[forged]);
    let said = refused(&repo, "heads/y");
    assert!(
        said.contains("the first, PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE: "),
        "{said}"
    );
    assert!(
        said.contains("Ways out: a signature that does not verify means the record was damaged or altered, and no change of keys mends it: restore `.prikk/` from a sound copy, or leave heads/y closed and "),
        "{said}"
    );
    assert!(!said.contains("add it back"), "{said}");
    start_over_from(&repo, &said, root);
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_cut_policy_file_says_so_and_its_way_out_works() {
    let repo = unique_repo("v066b-cut-policy");
    // `setup` writes a policy snapshot, and its keys are the ones the commands below find.
    let run = |args: &[&str]| prikk(&repo).args(args).output().unwrap();
    ok(&run(&["setup"]), "setup");
    std::fs::write(repo.join("a.md"), "a\n").unwrap();
    ok(&run(&["commit", "-m", "a"]), "commit");
    ok(&run(&["seal", "--allow-no-audit"]), "seal");
    ok(&run(&["branch", "create", "heads/x"]), "branch create");
    ok(&run(&["branch", "close", "heads/x"]), "branch close");
    let listed = prikk(&repo)
        .args(["trust", "maintainer", "list", "--format", "json"])
        .output()
        .unwrap();
    let listed = support::json::parse(&String::from_utf8_lossy(&listed.stdout));
    let key = &listed.get("keys").as_array()[0];
    let key_id = key.get("key_id").as_str().to_string();
    let public_key = key.get("public_key").as_str().to_string();
    let policy = repo.join(".prikk/trust/policy-a.container");
    let bytes = std::fs::read(&policy).unwrap();
    std::fs::write(&policy, &bytes[..20]).unwrap();

    let out = run(&["branch", "reopen", "heads/x"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    let said = stderr(&out);
    assert!(
        said.contains("precondition not met: no adopted maintainer key can be read: the trust policy container holds 20 byte(s) that are not a whole snapshot"),
        "{said}"
    );
    assert!(
        !said.contains("is adopted in this repository yet"),
        "{said}"
    );
    // 0.67.0 Series 3 A1 (F-2b-1): the repair first, then the key; `trust maintainer add` refuses over the partial bytes in format 8.
    assert!(
        said.contains("run `prikk doctor --repair-tails`, which drops the partial bytes, then `prikk trust maintainer add --key-id <id> --public-key <hex>` with the key's original public key"),
        "{said}"
    );
    let repaired = prikk(&repo)
        .args(["doctor", "--repair-tails"])
        .output()
        .unwrap();
    let repair_said = String::from_utf8_lossy(&repaired.stdout).to_string() + &stderr(&repaired);
    assert!(
        repair_said.contains("trust policy: truncated 20 trailing byte(s)"),
        "{repair_said}"
    );
    // Its closing scan finds no key adopted (a sealed block needs one), exits 1, and names the next step.
    assert!(
        repair_said.contains("PRIKK-TRUST-POLICY-INVALID")
            && repair_said.contains("prikk trust maintainer add"),
        "{repair_said}"
    );
    ok(
        &prikk(&repo)
            .args([
                "trust",
                "maintainer",
                "add",
                "--key-id",
                &key_id,
                "--public-key",
                &public_key,
            ])
            .output()
            .unwrap(),
        "add the key again",
    );
    ok(&run(&["branch", "reopen", "heads/x"]), "reopen");
    ok(&run(&["verify"]), "verify");
    let _ = std::fs::remove_dir_all(&repo);
}

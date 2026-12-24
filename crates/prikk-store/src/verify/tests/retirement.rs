//! 0.61.0 Series 3 part 2: **a rollback record after a retirement's point** (RFC 172 §3C). A ref-state after the point that moves a ref back to an old block is **not
//! counted, though the block it names is**: the key's work up to the point still counts, and a record the key made afterwards, whatever it names, does not.
//!
//! The command line has no way to move a ref back, so this builds the repository in the store: K signs two blocks and the ref-states that publish them, K is retired
//! at the current tips, and a third ref-state (signed by K, the way a holder of a stolen key would) moves `heads/main` back to the first block.
//!
//! **Red control** (`.git-exclude/logs/0.61.0-series-3/red-control-part2-a-rollback-ref-state-counts.log`): a point that counts every ref-state of the ref.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use prikk_error::Result;
use prikk_object::{
    BlobKind, BlobPayload, BlockKind, BlockPayload, CanonicalEncode, CreateFile, NodeId,
    ObjectEnvelope, ObjectId, ObjectType, Operation, OperationKind, PatchPayload, PatchPurpose,
    RefKind, RefStatePayload, RefUpdatePayload,
};

use super::{maintainer_signature, unique_temp_dir};
use crate::maintainer_signing::MaintainerSigner;
use crate::{
    Ed25519MaintainerSigner, FileObjectStore, ObjectWriter, RefPublication, RefStore,
    RepositoryLayout, derive_next_state_root, verify_repository,
};

pub(super) fn signed(envelope: &mut ObjectEnvelope, signer: &Ed25519MaintainerSigner) {
    let id = envelope.object_id();
    envelope
        .add_signature(crate::maintainer_signature(signer, envelope.object_type, id).unwrap())
        .unwrap();
}

pub(super) fn block(
    store: &mut FileObjectStore,
    signer: &Ed25519MaintainerSigner,
    parent: Option<ObjectId>,
    path: &str,
    node_byte: u8,
) -> Result<ObjectId> {
    let (parents, kind, patches) = match parent {
        None => (Vec::new(), BlockKind::Root, Vec::new()),
        Some(parent) => {
            let blob = BlobPayload::new(BlobKind::Text, format!("{path}\n").into_bytes());
            let mut blob_env =
                ObjectEnvelope::unsigned(ObjectType::Blob, 1, blob.to_canonical_bytes()?);
            blob_env.add_signature(maintainer_signature())?;
            let blob_id = store.write_object(&blob_env)?;
            let patch = PatchPayload {
                operations: vec![Operation {
                    op_seq: 1,
                    op_id: None,
                    preconditions: Vec::new(),
                    kind: OperationKind::CreateFile(CreateFile {
                        path: path.to_string(),
                        node_id: NodeId::from_bytes([node_byte; 32]),
                        blob_id,
                        mode: 0o100_644,
                    }),
                }],
                intent: None,
                preconditions: Vec::new(),
                purpose: PatchPurpose::Normal,
                message: None,
            };
            let mut patch_env =
                ObjectEnvelope::unsigned(ObjectType::Patch, 1, patch.to_canonical_bytes()?);
            patch_env.add_signature(maintainer_signature())?;
            let patch_id = store.write_object(&patch_env)?;
            (vec![parent], BlockKind::Normal, vec![patch_id])
        }
    };
    let state_merkle_root = derive_next_state_root(store, parent, &patches)?;
    let payload = BlockPayload {
        parent_block_ids: parents,
        kind,
        patch_ids: patches,
        state_merkle_root,
        snapshot_blob_ref: None,
        mainline_parent_id: None,
        merge_baseline_block_id: None,
    };
    let mut envelope =
        ObjectEnvelope::unsigned(ObjectType::Block, 2, payload.to_canonical_bytes()?);
    signed(&mut envelope, signer);
    store.write_object(&envelope)
}

/// Publish `heads/main` at `target`, every object signed by `signer`. Returns the new ref-state's id.
pub(super) fn publish(
    layout: &RepositoryLayout,
    signer: &Ed25519MaintainerSigner,
    previous: Option<ObjectId>,
    target: ObjectId,
    update_seq: u64,
) -> Result<ObjectId> {
    let state = RefStatePayload {
        ref_name: "heads/main".to_string(),
        kind: RefKind::Branch,
        target_object_id: target,
        update_seq,
        previous_ref_state_id: previous,
        required_attestation_ids: Vec::new(),
        closed: false,
    };
    let mut ref_state =
        ObjectEnvelope::unsigned(ObjectType::RefState, 1, state.to_canonical_bytes()?);
    signed(&mut ref_state, signer);
    let ref_state_id = ref_state.object_id();
    let update = RefUpdatePayload {
        ref_name: "heads/main".to_string(),
        old_ref_state_id: previous,
        new_ref_state_id: ref_state_id,
        new_target_object_id: target,
        update_seq,
        created_at: 0,
        author_key_id: signer.key_id().to_string(),
    };
    let mut ref_update =
        ObjectEnvelope::unsigned(ObjectType::RefUpdate, 1, update.to_canonical_bytes()?);
    signed(&mut ref_update, signer);
    RefStore::new(layout.clone()).publish(&RefPublication {
        ref_name: "heads/main".to_string(),
        expected_previous_ref_state_id: previous,
        ref_state,
        ref_update,
    })?;
    Ok(ref_state_id)
}

pub(super) fn adopt(layout: &RepositoryLayout, signer: &Ed25519MaintainerSigner) -> Result<()> {
    let hex: String = signer
        .public_key_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    crate::add_trusted_maintainer(layout, signer.key_id(), &hex)?;
    Ok(())
}

/// **A rollback record after the point is not counted, and the block it names is.**
#[test]
fn a_rollback_ref_state_after_the_point_is_not_counted_though_its_block_is() -> Result<()> {
    let root = unique_temp_dir("retire-rollback");
    let layout = RepositoryLayout::init(root.clone())?;
    let k = Ed25519MaintainerSigner::from_seed("k", &[0x71; 32])?;
    let other = Ed25519MaintainerSigner::from_seed("other", &[0x72; 32])?;
    adopt(&layout, &k)?;
    adopt(&layout, &other)?;
    let mut store = FileObjectStore::new(layout.clone());
    let b1 = block(&mut store, &k, None, "a.txt", 1)?;
    let b2 = block(&mut store, &k, Some(b1), "b.txt", 2)?;
    let s1 = publish(&layout, &k, None, b1, 1)?;
    let s2 = publish(&layout, &k, Some(s1), b2, 2)?;
    // Before the retirement every object verifies.
    let report = verify_repository(&layout)?;
    assert!(
        report.publication_trust_issues.is_empty(),
        "{:?}",
        report.publication_trust_issues
    );
    // K is retired at the current tips: main at b2, s2.
    crate::retire_trusted_maintainer(&layout, "k", &[], Some("stolen"))?;
    let report = verify_repository(&layout)?;
    assert!(
        report.publication_trust_issues.is_empty(),
        "at the default point nothing fails: {:?}",
        report.publication_trust_issues
    );
    // The thief moves main back to b1, with a ref-state K signs after the retirement.
    let s3 = publish(&layout, &k, Some(s2), b1, 3)?;
    let report = verify_repository(&layout)?;
    let flagged: Vec<(&str, String)> = report
        .publication_trust_issues
        .iter()
        .filter_map(|issue| {
            issue
                .subject
                .as_ref()
                .map(|subject| (issue.code, subject.object_id.to_hex()))
        })
        .collect();
    let named = |id: ObjectId| flagged.iter().any(|(_, flagged)| *flagged == id.to_hex());
    assert!(
        named(s3),
        "the rollback record, after the point, is not counted: {flagged:?}"
    );
    for (code, _) in &flagged {
        assert_eq!(*code, "PRIKK-TRUST-SIGNED-AFTER-RETIREMENT");
    }
    for counts in [b1, b2, s1, s2] {
        assert!(
            !named(counts),
            "{counts} is reached by the point and counts: {flagged:?}"
        );
    }
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// **Part 2's cost measurement** (an instrument, `#[ignore]`d: it needs a release build and a repository named by `PRIKK_COST_REPO`, made by
/// `.git-exclude/logs/0.61.0-series-3/cost-build.py`). It times, three times each, **one walk of the point** (`PointReach::compute`, what a retirement adds) and a whole
/// `verify_repository`, so the added cost can be read against the walk it is bounded by.
#[test]
#[ignore = "an instrument: needs PRIKK_COST_REPO and a release build"]
fn measure_one_walk_and_a_verify() {
    let Ok(path) = std::env::var("PRIKK_COST_REPO") else {
        return;
    };
    let layout = RepositoryLayout::open(std::path::PathBuf::from(path)).unwrap();
    let point = crate::trust_retirement::current_point_for_test(&layout).unwrap();
    for sample in 1..=3 {
        let started = std::time::Instant::now();
        let reach = crate::trust_chain::point_reach::PointReach::compute(&layout, &point).unwrap();
        println!(
            "sample {sample}: one walk of the point: {:?}",
            started.elapsed()
        );
        drop(reach);
    }
    for sample in 1..=3 {
        let started = std::time::Instant::now();
        let report = verify_repository(&layout).unwrap();
        println!(
            "sample {sample}: verify_repository: {:?} (trust issues {})",
            started.elapsed(),
            report.publication_trust_issues.len()
        );
    }
}

/// **0.70.0 Series 4b-fix: a point is walked over a delivery, and an object the delivery serves under another object's id ends the walk.** A reader that answers every id with one block (whose parent
/// is `root`) makes a walk that believes it follow the edge to `root`; the walk over the delivery checks each object against the id it asked for ([`crate::trust_chain::point_reach::IdChecked`]) and
/// ends at the lie, so the point reaches the tip it names and nothing the lie names. Perturb: the check removed from `IdChecked::read_object`: the point holds `root` and this test is red.
#[test]
fn a_walk_over_a_delivery_ends_at_an_object_that_is_not_the_one_asked_for() {
    use crate::object_store::ObjectReader;
    use crate::trust_chain::point_reach::{IdChecked, PointReach};
    use crate::trust_chain::{PointRef, TrustPoint};
    use prikk_object::MerkleRoot;

    struct AnswersEveryIdWith(ObjectEnvelope);
    impl ObjectReader for AnswersEveryIdWith {
        fn read_object(&self, _id: ObjectId) -> Result<Option<ObjectEnvelope>> {
            Ok(Some(self.0.clone()))
        }
    }

    let block = |parents: Vec<ObjectId>, kind: BlockKind| {
        let payload = BlockPayload {
            parent_block_ids: parents,
            kind,
            patch_ids: Vec::new(),
            state_merkle_root: MerkleRoot([0u8; 32]),
            snapshot_blob_ref: None,
            mainline_parent_id: None,
            merge_baseline_block_id: None,
        };
        ObjectEnvelope::unsigned(ObjectType::Block, 2, payload.to_canonical_bytes().unwrap())
    };
    let root = block(Vec::new(), BlockKind::Root).object_id();
    let child = block(vec![root], BlockKind::Normal);
    let asked_for = ObjectId::from_bytes([0x7a; 32]);
    assert_ne!(
        child.object_id(),
        asked_for,
        "fixture: the answer is not what was asked for"
    );
    let point = TrustPoint {
        refs: vec![PointRef {
            ref_name: "heads/main".to_string(),
            tip_block: asked_for,
            tip_ref_state: None,
        }],
    };
    let liar = AnswersEveryIdWith(child);

    let believed = PointReach::compute_over(&liar, &point).unwrap();
    assert!(
        believed.holds_block(&root),
        "fixture: a walk that does not check the id follows the edge the lie names"
    );
    let checked = PointReach::compute_over(&IdChecked(&liar), &point).unwrap();
    assert!(
        checked.holds_block(&asked_for),
        "the point holds the tip it names"
    );
    assert!(
        !checked.holds_block(&root),
        "and nothing a served object names under the wrong id"
    );
}

/// **0.71.0 Series 1b: a walk that stopped at an object the reader does not hold says so** (`first_unheld`), and a walk that read everything the point names says nothing. This is what turns
/// *the point does not reach it* into *it is not known here* (`PRIKK-TRUST-RETIREMENT-POINT-NOT-HELD`). Perturb: `compute_over` stops recording the missing tip: the first assertion is red.
#[test]
fn a_walk_names_the_first_object_the_reader_does_not_hold() {
    use crate::object_store::ObjectReader;
    use crate::trust_chain::point_reach::PointReach;
    use crate::trust_chain::{PointRef, TrustPoint};
    use prikk_object::MerkleRoot;
    use std::collections::BTreeMap;

    struct Holds(BTreeMap<ObjectId, ObjectEnvelope>);
    impl ObjectReader for Holds {
        fn read_object(&self, id: ObjectId) -> Result<Option<ObjectEnvelope>> {
            Ok(self.0.get(&id).cloned())
        }
    }
    let block = |parents: Vec<ObjectId>, kind: BlockKind| {
        let payload = BlockPayload {
            parent_block_ids: parents,
            kind,
            patch_ids: Vec::new(),
            state_merkle_root: MerkleRoot([0u8; 32]),
            snapshot_blob_ref: None,
            mainline_parent_id: None,
            merge_baseline_block_id: None,
        };
        ObjectEnvelope::unsigned(ObjectType::Block, 2, payload.to_canonical_bytes().unwrap())
    };
    let root = block(Vec::new(), BlockKind::Root);
    let child = block(vec![root.object_id()], BlockKind::Normal);
    let point_at = |tip: ObjectId| TrustPoint {
        refs: vec![PointRef {
            ref_name: "heads/main".to_string(),
            tip_block: tip,
            tip_ref_state: None,
        }],
    };
    let everything = Holds(BTreeMap::from([
        (root.object_id(), root.clone()),
        (child.object_id(), child.clone()),
    ]));
    // The tip is held, and so is everything behind it: nothing is missing.
    let whole = PointReach::compute_over(&everything, &point_at(child.object_id())).unwrap();
    assert_eq!(whole.first_unheld(), None);
    // The tip is not held: the walk names it.
    let only_root = Holds(BTreeMap::from([(root.object_id(), root.clone())]));
    let ahead = PointReach::compute_over(&only_root, &point_at(child.object_id())).unwrap();
    assert_eq!(ahead.first_unheld(), Some(child.object_id()));
    // The tip is held and a parent behind it is not: the walk names the parent.
    let only_child = Holds(BTreeMap::from([(child.object_id(), child.clone())]));
    let behind = PointReach::compute_over(&only_child, &point_at(child.object_id())).unwrap();
    assert_eq!(behind.first_unheld(), Some(root.object_id()));
}

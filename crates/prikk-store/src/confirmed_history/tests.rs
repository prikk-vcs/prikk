//! 0.58.0 R2: the history an adopting import walks and records (option (i)), and the commit's miss that walks instead of replaying
//! (option (ii)). Both write `verify`'s record, and both use the walk `seal` makes.
//!
//! Pinned by **counts**, not bytes: the walks made (`confirm_lineage_calls_for_test`) and the whole-lineage text replays made
//! (`whole_lineage_text_replays_for_test`). **Red controls**, each shown red when named: (1) record from the unchecked replay -- the
//! damaged-lineage tests; (2) skip the record -- `the_second_miss_anchors_instead_of_walking_again`; (3) run the walk and the old
//! replay both -- `a_miss_walks_and_never_also_replays`.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use std::collections::BTreeSet;

use prikk_object::CanonicalEncode as _;
use prikk_object::{BlockKind, BlockPayload, MerkleRoot, ObjectEnvelope, ObjectId, ObjectType};

use super::record_lineage;
use crate::block_state::confirm_lineage::confirm_lineage_calls_for_test;
use crate::confirmed_history::materialize_edited_text_recording;
use crate::lifecycle_cache::anchored_text::anchored_text_uses_for_test;
use crate::lifecycle_cache::materialize_edited_text;
use crate::lifecycle_cache::whole_lineage_text_replays_for_test;
use crate::object_store::{FileObjectStore, ObjectWriter};
use crate::test_gates::test_support::{
    AnchoredHistory, NODE_A, anchored_node, maintainer_signature,
};
use crate::verified_blocks::{load_verified_blocks, record_path};

/// A history as a receiver holds it: every Block present, no record of having confirmed any.
fn received(name: &str, total: usize) -> AnchoredHistory {
    let history = AnchoredHistory::standard(name, total);
    let _ = std::fs::remove_file(record_path(&history.layout));
    assert!(
        load_verified_blocks(&history.layout).is_empty(),
        "a receiver starts with an empty record"
    );
    history
}

fn recorded(history: &AnchoredHistory) -> BTreeSet<ObjectId> {
    (*load_verified_blocks(&history.layout)).clone()
}

/// A Block on `parent` that claims a state root its (empty) patch list does not produce: shape-valid, schema-valid, signed, and wrong
/// only in what it claims. A replay that applies its patches passes it; a walk that checks the root does not.
fn write_block_with_a_wrong_root(history: &mut AnchoredHistory, parent: ObjectId) -> ObjectId {
    let payload = BlockPayload {
        parent_block_ids: vec![parent],
        kind: BlockKind::Normal,
        patch_ids: Vec::new(),
        state_merkle_root: MerkleRoot([0xEE_u8; 32]),
        snapshot_blob_ref: None,
        mainline_parent_id: None,
        merge_baseline_block_id: None,
    };
    let mut block =
        ObjectEnvelope::unsigned(ObjectType::Block, 2, payload.to_canonical_bytes().unwrap());
    block.add_signature(maintainer_signature()).unwrap();
    let store: &mut FileObjectStore = &mut history.store;
    store.write_object(&block).unwrap()
}

fn a_id(history: &AnchoredHistory) -> ObjectId {
    crate::text_span::text_blob_id(history.text(NODE_A)).unwrap()
}

/// (i). The import records the adopted lineage -- exactly the Blocks the walk confirmed, every one of them a held Block (S6's shape) --
/// and nothing past the tip it adopted.
#[test]
fn an_adopted_tip_records_its_lineage_and_only_that() {
    let history = received("r2-adopt-lineage", 9);
    let tip = history.blocks[5];
    let walks = confirm_lineage_calls_for_test();

    assert_eq!(record_lineage(&history.layout, &history.store, tip), None);

    assert_eq!(confirm_lineage_calls_for_test() - walks, 1);
    let record = recorded(&history);
    assert_eq!(
        record,
        history.blocks[..=5]
            .iter()
            .copied()
            .collect::<BTreeSet<_>>(),
        "the tip and its ancestors, not the Blocks after the tip"
    );
    for id in &record {
        assert!(
            crate::object_store::ObjectReader::read_typed(&history.store, *id, ObjectType::Block)
                .unwrap()
                .is_some(),
            "every recorded id is a held Block"
        );
    }
}

/// An import run again over a tip the record already holds walks nothing.
#[test]
fn an_import_over_a_recorded_tip_walks_nothing() {
    let history = received("r2-adopt-twice", 9);
    let tip = *history.blocks.last().unwrap();
    assert_eq!(record_lineage(&history.layout, &history.store, tip), None);
    let walks = confirm_lineage_calls_for_test();
    assert_eq!(record_lineage(&history.layout, &history.store, tip), None);
    assert_eq!(confirm_lineage_calls_for_test(), walks, "no second walk");
}

/// A Block that does not replay to the root it signs: the import is told which, the Blocks before it are recorded, it and everything
/// after it are not. **Red control 1 (record from the unchecked replay):** recording the lineage without the root check records the
/// bad Block and this goes red.
#[test]
fn a_block_that_does_not_replay_is_named_and_not_recorded() {
    let mut history = received("r2-adopt-damaged", 9);
    let good_tip = *history.blocks.last().unwrap();
    let bad = write_block_with_a_wrong_root(&mut history, good_tip);

    let note =
        record_lineage(&history.layout, &history.store, bad).expect("the walk names the Block");

    assert_eq!(note.block_id, bad);
    assert!(
        note.to_string().contains(&bad.to_string()) && note.to_string().contains("prikk verify"),
        "{note}"
    );
    let record = recorded(&history);
    assert!(
        !record.contains(&bad),
        "the Block that does not replay is not recorded"
    );
    assert_eq!(
        record,
        history.blocks.iter().copied().collect::<BTreeSet<_>>(),
        "the Blocks before it are"
    );
}

/// (ii). A miss on a repository that never confirmed this lineage: the walk replaces the unrecorded replay (0 whole-lineage replays),
/// the text is the old replay's, and the lineage is recorded. **Red control 3 (the walk and the old replay both):** a miss that also
/// replays makes the replay count 1 and this goes red.
#[test]
fn a_miss_walks_and_never_also_replays() {
    let history = received("r2-miss-walks", 9);
    let baseline = *history.blocks.last().unwrap();
    let horizon = history.blocks[0];
    let (walks, replays) = (
        confirm_lineage_calls_for_test(),
        whole_lineage_text_replays_for_test(),
    );

    let text = materialize_edited_text_recording(
        &history.layout,
        &history.store,
        baseline,
        horizon,
        anchored_node(NODE_A),
        a_id(&history),
    )
    .unwrap();

    assert_eq!(text.as_deref(), Some(history.text(NODE_A)));
    assert_eq!(confirm_lineage_calls_for_test() - walks, 1);
    assert_eq!(
        whole_lineage_text_replays_for_test() - replays,
        0,
        "the walk replaces the replay"
    );
    assert_eq!(
        recorded(&history),
        history.blocks.iter().copied().collect::<BTreeSet<_>>(),
        "and records what it confirmed"
    );
    // The text is the text the unrecorded replay yields.
    assert_eq!(
        materialize_edited_text(&history.store, baseline, horizon, anchored_node(NODE_A)).unwrap(),
        text
    );
}

/// The second miss reads the anchor: no walk, no whole-lineage replay. **Red control 2 (skip the record):** a miss that does not record
/// walks again, and this goes red.
#[test]
fn the_second_miss_anchors_instead_of_walking_again() {
    let history = received("r2-miss-twice", 9);
    let baseline = *history.blocks.last().unwrap();
    let horizon = history.blocks[0];
    let ask = || {
        materialize_edited_text_recording(
            &history.layout,
            &history.store,
            baseline,
            horizon,
            anchored_node(NODE_A),
            a_id(&history),
        )
        .unwrap()
    };
    assert!(ask().is_some());
    let (walks, replays, anchors) = (
        confirm_lineage_calls_for_test(),
        whole_lineage_text_replays_for_test(),
        anchored_text_uses_for_test(),
    );

    let again = ask();

    assert_eq!(again.as_deref(), Some(history.text(NODE_A)));
    assert_eq!(confirm_lineage_calls_for_test(), walks, "no second walk");
    assert_eq!(
        whole_lineage_text_replays_for_test(),
        replays,
        "0 whole-lineage replays"
    );
    assert_eq!(
        anchored_text_uses_for_test() - anchors,
        1,
        "it read the anchor"
    );
}

/// A lineage that does not replay: the commit's miss refuses, by Block, naming `prikk verify`, and records nothing. The old replay would
/// have authored on top of it. **Red control 1:** an unchecked replay that records would pass this lineage and record the bad Block.
#[test]
fn a_miss_over_a_damaged_lineage_refuses_and_records_nothing() {
    let mut history = received("r2-miss-damaged", 9);
    let good_tip = *history.blocks.last().unwrap();
    let bad = write_block_with_a_wrong_root(&mut history, good_tip);
    let replays = whole_lineage_text_replays_for_test();

    let refused = materialize_edited_text_recording(
        &history.layout,
        &history.store,
        bad,
        history.blocks[0],
        anchored_node(NODE_A),
        a_id(&history),
    )
    .expect_err("the walk refuses as verify would");

    let said = refused.to_string();
    assert!(
        said.contains(&bad.to_string()) && said.contains("prikk verify"),
        "{said}"
    );
    assert!(recorded(&history).is_empty(), "nothing is recorded");
    assert_eq!(
        whole_lineage_text_replays_for_test(),
        replays,
        "and no replay ran beside it"
    );
}

/// 0.70.0 fix 4: an advance is judged **before it is written, with `verify`'s own checks**, over **what it brings** only (every Block reachable from the new tip and not from the
/// branch's own tip): a Block in the tip, or in the middle with a sound Block after it, is the Block named; a Block the branch's own history already fails at is not the
/// delivery's; a sound lineage is handed back to be recorded, and walked once; what the record already holds is not replayed again.
/// **Red control (judge only the tip, or refuse whatever fails, or walk what is recorded again):** the middle shape reads as sound, the branch's own failure is refused, or the walk count moves.
#[test]
fn an_advance_is_judged_before_it_is_written_and_only_what_it_brings_is_refused() {
    use crate::bundle::advance_check::{AdvanceVerdict, verify_advance};
    let mut history = received("fix4-advance-walk", 9);
    let good_tip = *history.blocks.last().unwrap();
    let local = history.blocks[4];
    let judge = |history: &AnchoredHistory, from, to| {
        verify_advance(&history.layout, &history.store, &[], Some(from), to).unwrap()
    };

    // Sound: the lineage the walk confirmed comes back, to be recorded after the publication; the record is not written by the walk.
    let walks = confirm_lineage_calls_for_test();
    match judge(&history, local, good_tip) {
        AdvanceVerdict::Sound { confirmed } => {
            let confirmed: BTreeSet<_> = confirmed.into_iter().collect();
            assert!(
                history.blocks[5..]
                    .iter()
                    .all(|block| confirmed.contains(block)),
                "every Block the advance brings is confirmed"
            );
        }
        AdvanceVerdict::Fails(failure) => panic!("a sound advance is confirmed: {failure:?}"),
    }
    assert_eq!(confirm_lineage_calls_for_test() - walks, 1, "walked once");
    assert!(recorded(&history).is_empty(), "the walk records nothing");

    // The tip does not replay.
    let bad = write_block_with_a_wrong_root(&mut history, good_tip);
    match judge(&history, local, bad) {
        AdvanceVerdict::Fails(failure) => assert_eq!(failure.object_id, bad),
        AdvanceVerdict::Sound { .. } => panic!("a tip that does not replay is refused"),
    }
    // A Block in the middle does not replay, and one follows it: it is still the Block named.
    let after = write_block_with_a_wrong_root(&mut history, bad);
    match judge(&history, local, after) {
        AdvanceVerdict::Fails(failure) => assert_eq!(failure.object_id, bad),
        AdvanceVerdict::Sound { .. } => panic!("a middle Block that does not replay is refused"),
    }
    // 0.71.0 Series 3c: a first adoption has no base, so everything behind the tip is judged: the same Block is named, and a sound whole history is sound.
    match verify_advance(&history.layout, &history.store, &[], None, after).unwrap() {
        AdvanceVerdict::Fails(failure) => assert_eq!(failure.object_id, bad),
        AdvanceVerdict::Sound { .. } => {
            panic!("a first adoption of history that does not replay is refused")
        }
    }
    assert!(matches!(
        verify_advance(&history.layout, &history.store, &[], None, good_tip).unwrap(),
        AdvanceVerdict::Sound { .. }
    ));
    // The branch's own history already fails at that Block: the delivery brings nothing worse, and the advance is as it was.
    assert!(matches!(
        judge(&history, bad, after),
        AdvanceVerdict::Sound { .. }
    ));
    // A lineage already recorded is not replayed again.
    crate::verified_blocks::record_verified_blocks(&history.layout, history.blocks.clone());
    let walks = confirm_lineage_calls_for_test();
    assert!(matches!(
        judge(&history, local, good_tip),
        AdvanceVerdict::Sound { .. }
    ));
    assert_eq!(confirm_lineage_calls_for_test(), walks);
}

/// A reader over a history that serves some objects **as a delivery could carry them** (an envelope with another schema) or not at all. A delivery cannot be built this way by prikk
/// (the sender's own write refuses it), so this is the only way to make the check that would refuse it fail: the unit test of each row the CLI cannot reach.
struct Tampered<'a> {
    inner: &'a crate::object_store::FileObjectStore,
    replaced: std::collections::BTreeMap<ObjectId, ObjectEnvelope>,
    hidden: BTreeSet<ObjectId>,
}

impl crate::object_store::ObjectReader for Tampered<'_> {
    fn read_object(&self, id: ObjectId) -> prikk_error::Result<Option<ObjectEnvelope>> {
        if self.hidden.contains(&id) {
            return Ok(None);
        }
        if let Some(envelope) = self.replaced.get(&id) {
            return Ok(Some(envelope.clone()));
        }
        self.inner.read_object(id)
    }
}

/// 0.70.0 fix 4, the rows of the table the compiled binary cannot reach: an object an advance brings with a schema `verify` refuses (Block, Patch, Blob), and a Blob a Patch
/// names that is not there. Each is the object named, with `verify`'s own reason, and only if it is what the advance brings (the same shapes under the branch's own tip are not).
/// **Red controls:** leave the Block's, the Patch's or the Blob's schema and signature-envelope read out of `verify_advance`, or the Blobs a Patch names unjudged: the matching assertion fails.
#[test]
fn an_object_an_advance_brings_with_a_schema_verify_refuses_or_a_blob_that_is_missing_is_the_object_named()
 {
    use crate::bundle::advance_check::{AdvanceVerdict, verify_advance};
    use crate::object_store::ObjectReader as _;
    let history = received("fix4-advance-tampered", 9);
    let (local, tip) = (history.blocks[4], *history.blocks.last().unwrap());
    let brought_block = history.blocks[6];
    let judge = |reader: &Tampered<'_>, from, to| {
        verify_advance(&history.layout, reader, &[], Some(from), to).unwrap()
    };
    let named = |verdict: AdvanceVerdict, object_type, object_id, expected: &str| match verdict {
        AdvanceVerdict::Fails(failure) => {
            assert_eq!(
                (failure.object_type, failure.object_id),
                (object_type, object_id)
            );
            // The reason is `verify`'s own for that check (the schema `validate_read_schema` refuses), not the reason of a later check that happens to refuse the same object too.
            assert!(
                failure.reason.contains(expected),
                "{object_type:?}: {}",
                failure.reason
            );
        }
        AdvanceVerdict::Sound { .. } => panic!("{object_type:?} {object_id} is refused"),
    };
    let tamper = |id: ObjectId| {
        let mut envelope = history.store.read_object(id).unwrap().unwrap();
        envelope.schema_version = 9;
        envelope
    };
    let reader = |replaced: Vec<(ObjectId, ObjectEnvelope)>, hidden: Vec<ObjectId>| Tampered {
        inner: &history.store,
        replaced: replaced.into_iter().collect(),
        hidden: hidden.into_iter().collect(),
    };

    // A Block whose signature envelope `verify` refuses (the same signature twice): the strict read, the same call as the schema's.
    let duplicated = |id: ObjectId| {
        let mut envelope = history.store.read_object(id).unwrap().unwrap();
        let first = envelope.signatures[0].clone();
        envelope.signatures.push(first);
        envelope
    };
    named(
        judge(
            &reader(vec![(brought_block, duplicated(brought_block))], vec![]),
            local,
            tip,
        ),
        ObjectType::Block,
        brought_block,
        "duplicate",
    );
    // A Block whose schema `verify` refuses.
    named(
        judge(
            &reader(vec![(brought_block, tamper(brought_block))], vec![]),
            local,
            tip,
        ),
        ObjectType::Block,
        brought_block,
        "does not accept envelope schema 9",
    );
    // The same Block under the branch's own tip is not the delivery's.
    assert!(matches!(
        judge(
            &reader(vec![(history.blocks[2], tamper(history.blocks[2]))], vec![]),
            local,
            tip
        ),
        AdvanceVerdict::Sound { .. }
    ));

    // A Patch of a brought Block, whose schema `verify` refuses; and a Blob it names, whose schema `verify` refuses, and one that is missing.
    let (patch_id, blob_id) = history.blocks[5..]
        .iter()
        .flat_map(|block| {
            let envelope = history.store.read_object(*block).unwrap().unwrap();
            BlockPayload::decode_canonical(&envelope.canonical_payload)
                .unwrap()
                .patch_ids
        })
        .find_map(|patch_id| {
            let patch = history.store.read_object(patch_id).unwrap().unwrap();
            crate::patch_replay::decode::patch_referenced_blob_ids(
                &patch.canonical_payload,
                patch.schema_version,
            )
            .unwrap()
            .into_iter()
            .next()
            .map(|blob_id| (patch_id, blob_id))
        })
        .expect("a brought Patch names a Blob");
    named(
        judge(
            &reader(vec![(patch_id, tamper(patch_id))], vec![]),
            local,
            tip,
        ),
        ObjectType::Patch,
        patch_id,
        "does not accept envelope schema 9",
    );
    named(
        judge(
            &reader(vec![(blob_id, tamper(blob_id))], vec![]),
            local,
            tip,
        ),
        ObjectType::Blob,
        blob_id,
        "does not accept envelope schema 9",
    );
    named(
        judge(&reader(vec![], vec![blob_id]), local, tip),
        ObjectType::Blob,
        blob_id,
        "is missing",
    );
}

/// 0.70.0 fix 4, the rows of the table about **reading** what an advance brings: a brought Block that is missing, one whose payload does not decode, a Patch a brought Block names
/// that is missing, and a Patch whose operations do not decode. A Block that cannot be read stops the walk, so it is the new tip that is named (with the reason); a Patch that is missing or does not decode is
/// refused by `verify_block_payload` first, so the Block that names it is named.
/// **Red controls:** the walk's read error not refused, the Patch loop's missing-Patch refusal or its operation decode left out: the matching assertion fails.
#[test]
fn a_delivered_block_or_patch_that_cannot_be_read_or_decoded_is_refused() {
    use crate::bundle::advance_check::{AdvanceVerdict, verify_advance};
    use crate::object_store::ObjectReader as _;
    let history = received("fix4-advance-unreadable", 9);
    let (local, tip) = (history.blocks[4], *history.blocks.last().unwrap());
    let brought_block = history.blocks[6];
    let judge = |replaced: Vec<(ObjectId, ObjectEnvelope)>, hidden: Vec<ObjectId>| {
        let reader = Tampered {
            inner: &history.store,
            replaced: replaced.into_iter().collect(),
            hidden: hidden.into_iter().collect(),
        };
        verify_advance(&history.layout, &reader, &[], Some(local), tip).unwrap()
    };
    let fails = |verdict: AdvanceVerdict, object_type, object_id, expected: &str| match verdict {
        AdvanceVerdict::Fails(failure) => {
            assert_eq!(
                (failure.object_type, failure.object_id),
                (object_type, object_id),
                "{}",
                failure.reason
            );
            assert!(
                failure.reason.contains(expected),
                "wanted {expected:?}: {}",
                failure.reason
            );
        }
        AdvanceVerdict::Sound { .. } => panic!("{object_type:?} {object_id} is refused"),
    };

    // A Block of the delivery that is not there.
    fails(
        judge(vec![], vec![brought_block]),
        ObjectType::Block,
        tip,
        "missing Block",
    );
    // A Block whose payload does not decode.
    let mut garbage = history.store.read_object(brought_block).unwrap().unwrap();
    garbage.canonical_payload = vec![0xFF; 3];
    let verdict = judge(vec![(brought_block, garbage)], vec![]);
    assert!(
        matches!(&verdict, AdvanceVerdict::Fails(failure) if failure.object_type == ObjectType::Block && failure.object_id == tip),
        "{verdict:?}"
    );

    // A Patch a brought Block names, missing; and one whose operations do not decode.
    let envelope = history.store.read_object(brought_block).unwrap().unwrap();
    let patch_id = BlockPayload::decode_canonical(&envelope.canonical_payload)
        .unwrap()
        .patch_ids[0];
    let verdict = judge(vec![], vec![patch_id]);
    assert!(
        matches!(&verdict, AdvanceVerdict::Fails(failure) if failure.reason.contains("issing")),
        "{verdict:?}"
    );
    let mut undecodable = history.store.read_object(patch_id).unwrap().unwrap();
    undecodable.canonical_payload = vec![0xFF; 3];
    let verdict = judge(vec![(patch_id, undecodable)], vec![]);
    // `verify_block_payload` reads the Patches a Block names before the Patch loop does, so it is the Block that names the Patch that is the object named, with the decode's reason.
    assert!(
        matches!(&verdict, AdvanceVerdict::Fails(failure) if failure.object_type == ObjectType::Block && failure.reason.contains("canonical")),
        "{verdict:?}"
    );
}

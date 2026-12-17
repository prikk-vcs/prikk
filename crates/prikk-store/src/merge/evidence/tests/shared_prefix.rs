//! 0.69.0 Series 3 (M1): a patch both tips hold since the baseline is part of the baseline the proof starts from -- **only if** the two steps that make that so
//! hold: the patches both hold apply on the baseline (and, in either side's order, end in one state), and each tip's state is that baseline plus the side's own
//! patches. Equal ids are the same claim about the same node, not the same landing: a schema-1 `EditText` names its span by its **rank among the occurrences
//! whose anchors match**, so the one patch edits a different place once an earlier edit has changed which occurrences match. These tests build exactly that,
//! by hand (production authoring no longer writes schema 1), and say what the merge does with it: it does **not** adopt the shared patch as part of the baseline.
//!
//! * `a_shared_patch_that_lands_elsewhere_is_not_taken_as_the_baseline` -- step 3: the left tip is `c + L1 + P`, the right `c + P`; `P` is the same patch and lands
//!   at byte 206 on the left and byte 140 on the right; `c + P + L1` is not the left tip. **Red control:** the comparison removed (see the report): the merge is judged
//!   from a baseline neither tip is built on, and `shared_patch_count` is 1.
//! * `patches_that_do_not_apply_on_the_baseline_fall_back` -- step 2: the shared patch creates a path the baseline holds.
//! * `a_shared_patch_that_lands_the_same_way_is_the_baseline` -- the same shape where the edit lands the same place on both sides: the shared patch is taken.

use prikk_error::Result;
use prikk_object::{
    BlockKind, CanonicalEncode, CreateFile, DeleteNode, DeleteNodePreimage, EditText, NodeId,
    NodeKind, ObjectEnvelope, ObjectId, ObjectType, Operation, OperationKind, PatchPayload,
    PatchPurpose,
};

use super::{MergeEvidenceTarget, prepare_merge_evidence, write_blob};
use crate::test_gates::test_support::{
    dummy_signature, signed_block_with_state_root, unique_temp_dir,
};
use crate::{FileObjectStore, ObjectWriter, RepositoryLayout};

const NODE: [u8; 32] = [0x71; 32];

/// 300 bytes, `ab` repeated: every interior `a` (bytes 64 to 234, even) has the same 64-byte anchors, so a schema-1 span is told apart only by rank.
fn periodic() -> Vec<u8> {
    "ab".repeat(150).into_bytes()
}

fn with_byte(text: &[u8], at: usize, byte: u8) -> Vec<u8> {
    let mut out = text.to_vec();
    if let Some(slot) = out.get_mut(at) {
        *slot = byte;
    }
    out
}

fn patch_of(operations: Vec<OperationKind>) -> PatchPayload {
    PatchPayload {
        operations: operations
            .into_iter()
            .enumerate()
            .map(|(i, kind)| Operation {
                op_seq: i as u32 + 1,
                op_id: None,
                preconditions: Vec::new(),
                kind,
            })
            .collect(),
        intent: None,
        preconditions: Vec::new(),
        purpose: PatchPurpose::Normal,
        message: None,
    }
}

/// The schema-1 `EditText` that turns `old` into `new` (one byte changed), as the pre-RFC-134 §8 authoring wrote it.
fn v1_edit(old: &[u8], new: &[u8]) -> PatchPayload {
    let span =
        match crate::text_span::plan_authored_text_span_v1(old, new, NodeId::from_bytes(NODE)) {
            Ok(Some(span)) => span,
            other => panic!("the fixture's edit has no span: {other:?}"),
        };
    patch_of(vec![OperationKind::EditText(EditText {
        node_id: NodeId::from_bytes(NODE),
        span_id: span.span_id,
        old_span_hash: span.old_span_hash,
        left_anchor_hash: span.left_anchor_hash,
        right_anchor_hash: span.right_anchor_hash,
        replacement_text: span.replacement_text,
        presentation_hint_line: None,
        presentation_hint_column: None,
        old_span_text: span.old_span_text,
        left_anchor_len: None,
        right_anchor_len: None,
    })])
}

fn create(
    layout: &RepositoryLayout,
    path: &str,
    node: [u8; 32],
    text: &[u8],
) -> Result<PatchPayload> {
    let blob_id = write_blob(layout, text)?;
    Ok(patch_of(vec![OperationKind::CreateFile(CreateFile {
        path: path.to_string(),
        node_id: NodeId::from_bytes(node),
        blob_id,
        mode: 0o100644,
    })]))
}

/// Write `patch` and a block on `parent` holding it, with the state root its replay gives.
fn block_on(
    layout: &RepositoryLayout,
    parent: Option<ObjectId>,
    patch: &PatchPayload,
) -> Result<(ObjectId, ObjectId)> {
    let mut store = FileObjectStore::new(layout.clone());
    let mut envelope = ObjectEnvelope::unsigned(
        ObjectType::Patch,
        // A message needs schema 4; the schema-1 edits above carry none.
        if patch.message.is_some() { 4 } else { 1 },
        patch.to_canonical_bytes()?,
    );
    envelope.add_signature(dummy_signature())?;
    let patch_id = store.write_object(&envelope)?;
    let root = crate::derive_next_state_root(&store, parent, &[patch_id])?;
    let kind = if parent.is_none() {
        BlockKind::Root
    } else {
        BlockKind::Normal
    };
    let block = signed_block_with_state_root(
        kind,
        parent.into_iter().collect(),
        vec![patch_id],
        None,
        root,
    );
    Ok((store.write_object(&block)?, patch_id))
}

#[test]
fn a_shared_patch_that_lands_elsewhere_is_not_taken_as_the_baseline() -> Result<()> {
    let root = unique_temp_dir("shared-prefix-lands-elsewhere");
    let layout = RepositoryLayout::init(root.clone())?;
    let c_text = periodic();
    let (c, _) = block_on(&layout, None, &create(&layout, "f.txt", NODE, &c_text)?)?;

    // The right: P edits byte 140 of c (its rank among the matching `a`s is 38).
    let p_right = v1_edit(&c_text, &with_byte(&c_text, 140, b'X'));
    let (right, p_id) = block_on(&layout, Some(c), &p_right)?;
    // The left: L1 edits byte 64 -- every `a` within 64 bytes after it stops matching -- then P, the same rank 38, which now lands at byte 206.
    let l1 = v1_edit(&c_text, &with_byte(&c_text, 64, b'Z'));
    let (left_1, _) = block_on(&layout, Some(c), &l1)?;
    let after_l1 = with_byte(&c_text, 64, b'Z');
    let p_left = v1_edit(&after_l1, &with_byte(&after_l1, 206, b'X'));
    let (left, p_left_id) = block_on(&layout, Some(left_1), &p_left)?;
    assert_eq!(
        p_left_id, p_id,
        "the fixture needs one patch, landing in two places"
    );

    let report = prepare_merge_evidence(
        &layout,
        Some(c),
        MergeEvidenceTarget::Block(left),
        MergeEvidenceTarget::Block(right),
    )?;
    assert_eq!(
        report.shared_patch_count, 0,
        "c + P + L1 is not the left tip, so P is not part of a baseline the proof starts from: {report:?}"
    );
    assert_ne!(report.outcome, "Confluent", "{report:?}");
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// Step 2's second half: the patches both sides hold must end in **one state in either side's order**. The left holds `P1` then `P2`, the right `P2` then `P1` (and a
/// create of its own, `R`): `P2` is the same patch, and lands at byte 206 after `P1` and at byte 140 before it. Each side's tip is its own order plus its own patches,
/// so the tip comparison alone passes on both; **only the agreement of the two orders says the baseline is not one both sides are built on**. Without it, the merge
/// would adopt `R` onto the left and the right's `P2` at byte 140 would be lost without a word.
#[test]
fn shared_patches_that_end_in_two_states_by_side_are_not_a_baseline() -> Result<()> {
    let root = unique_temp_dir("shared-prefix-two-orders");
    let layout = RepositoryLayout::init(root.clone())?;
    let c_text = periodic();
    let (c, _) = block_on(&layout, None, &create(&layout, "f.txt", NODE, &c_text)?)?;
    let after_p1 = with_byte(&c_text, 64, b'Z');
    let p1 = v1_edit(&c_text, &after_p1);
    // Left: P1, then P2 authored on c + P1 (rank 38 lands at byte 206).
    let (left_1, p1_id) = block_on(&layout, Some(c), &p1)?;
    let p2_left = v1_edit(&after_p1, &with_byte(&after_p1, 206, b'X'));
    let (left, p2_id) = block_on(&layout, Some(left_1), &p2_left)?;
    // Right: P2 authored on c (rank 38 lands at byte 140), then P1, then R.
    let p2_right = v1_edit(&c_text, &with_byte(&c_text, 140, b'X'));
    let (right_1, p2_right_id) = block_on(&layout, Some(c), &p2_right)?;
    let (right_2, p1_right_id) = block_on(&layout, Some(right_1), &p1)?;
    let (right, _) = block_on(
        &layout,
        Some(right_2),
        &create(&layout, "r.txt", [0x75; 32], b"r\n")?,
    )?;
    assert_eq!(
        (p1_id, p2_id),
        (p1_right_id, p2_right_id),
        "the fixture needs the same two patches, in two orders"
    );

    let report = prepare_merge_evidence(
        &layout,
        Some(c),
        MergeEvidenceTarget::Block(left),
        MergeEvidenceTarget::Block(right),
    )?;
    assert_eq!(
        report.shared_patch_count, 0,
        "P1 and P2 end in two states by side: {report:?}"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

#[test]
fn a_shared_patch_that_lands_the_same_way_is_the_baseline() -> Result<()> {
    let root = unique_temp_dir("shared-prefix-lands-the-same");
    let layout = RepositoryLayout::init(root.clone())?;
    let c_text = periodic();
    let (c, _) = block_on(&layout, None, &create(&layout, "f.txt", NODE, &c_text)?)?;
    // P edits byte 140 on both sides; the left also holds L1, a create of another file (it touches nothing P does).
    let p = v1_edit(&c_text, &with_byte(&c_text, 140, b'X'));
    let (right, p_id) = block_on(&layout, Some(c), &p)?;
    let (left_1, _) = block_on(
        &layout,
        Some(c),
        &create(&layout, "g.txt", [0x72; 32], b"g\n")?,
    )?;
    let (left, p_left_id) = block_on(&layout, Some(left_1), &p)?;
    assert_eq!(p_left_id, p_id);

    let report = prepare_merge_evidence(
        &layout,
        Some(c),
        MergeEvidenceTarget::Block(left),
        MergeEvidenceTarget::Block(right),
    )?;
    assert_eq!(report.shared_patch_count, 1, "{report:?}");
    assert!(
        report.right_adopts_nothing,
        "the right holds nothing the left lacks: {report:?}"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// Step 2: the patches both sides hold must apply on the baseline. `P` creates `q.txt` after each side has deleted the file the baseline holds there (by a patch of
/// its own); on the baseline itself `q.txt` is taken, so `P` does not apply there and is **not** part of a baseline: the merge is judged as it always was.
#[test]
fn patches_that_do_not_apply_on_the_baseline_fall_back() -> Result<()> {
    let root = unique_temp_dir("shared-prefix-does-not-apply");
    let layout = RepositoryLayout::init(root.clone())?;
    let (c, _) = block_on(
        &layout,
        None,
        &create(&layout, "q.txt", [0x73; 32], b"a\n")?,
    )?;
    let delete_a = |message: &str| -> Result<PatchPayload> {
        let mut patch = patch_of(vec![OperationKind::DeleteNode(DeleteNode {
            path: "q.txt".to_string(),
            node_id: NodeId::from_bytes([0x73; 32]),
            old_node_kind: NodeKind::TextFile,
            preimage: DeleteNodePreimage::File {
                old_blob_id: write_blob(&layout, b"a\n")?,
                old_mode: 0o100_644,
            },
        })]);
        patch.message = Some(message.to_string());
        Ok(patch)
    };
    let p = create(&layout, "q.txt", [0x74; 32], b"b\n")?;
    let (left_1, _) = block_on(&layout, Some(c), &delete_a("left deletes it")?)?;
    let (left, p_id) = block_on(&layout, Some(left_1), &p)?;
    let (right_1, _) = block_on(&layout, Some(c), &delete_a("right deletes it")?)?;
    let (right, p_right_id) = block_on(&layout, Some(right_1), &p)?;
    assert_eq!(p_id, p_right_id);

    let report = prepare_merge_evidence(
        &layout,
        Some(c),
        MergeEvidenceTarget::Block(left),
        MergeEvidenceTarget::Block(right),
    )?;
    assert_eq!(
        report.shared_patch_count, 0,
        "P does not apply on c: {report:?}"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

use prikk_error::Result;
use prikk_object::{BlockKind, ChangePerm, CreateFile, NodeId, ObjectId, OperationKind};

use super::{write_blob, write_block, write_create_block, write_operation_block};
use crate::test_gates::test_support::unique_temp_dir;
use crate::{
    MergeEvidenceDisplay, MergeEvidenceDisplaySelector, MergeEvidenceTarget, MergePlanDisplay,
    RepositoryLayout, prepare_merge_plan,
};

#[test]
fn maps_confluent_evidence_to_confluent_subset() -> Result<()> {
    let root = unique_temp_dir("merge-plan-confluent-status");
    let layout = RepositoryLayout::init(root.clone())?;
    let baseline = write_block(&layout, BlockKind::Root, Vec::new(), Vec::new())?;
    let left = write_create_block(&layout, BlockKind::Normal, vec![baseline], "left.txt", 0x31)?;
    let right = write_create_block(
        &layout,
        BlockKind::Normal,
        vec![baseline],
        "right.txt",
        0x32,
    )?;

    let plan = prepare_merge_plan(
        &layout,
        Some(baseline),
        MergeEvidenceTarget::Block(left),
        MergeEvidenceTarget::Block(right),
    )?;

    assert_eq!(plan.status, "ConfluentSubset");
    assert_eq!(
        plan.action,
        "review the evidence, then run 'prikk merge' to execute"
    );
    assert_eq!(plan.evidence.outcome, "Confluent");
    assert_eq!(plan.evidence.reason, Some("proven_confluent"));
    assert_eq!(plan.evidence.left_selector.target_block_id, left);
    assert_eq!(plan.evidence.right_selector.target_block_id, right);
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

#[test]
fn maps_conflict_evidence_to_blocked_conflict() -> Result<()> {
    let root = unique_temp_dir("merge-plan-conflict-status");
    let layout = RepositoryLayout::init(root.clone())?;
    let node_id = NodeId::from_bytes([0x51; 32]);
    let blob_id = write_blob(&layout, b"tracked.txt\n")?;
    let baseline = write_operation_block(
        &layout,
        BlockKind::Root,
        Vec::new(),
        OperationKind::CreateFile(CreateFile {
            path: "tracked.txt".to_string(),
            node_id,
            blob_id,
            mode: 0o100_644,
        }),
    )?;
    let left = write_operation_block(
        &layout,
        BlockKind::Normal,
        vec![baseline],
        OperationKind::ChangePerm(ChangePerm {
            node_id,
            old_mode: 0o100_644,
            new_mode: 0o100_755,
        }),
    )?;
    let right = write_operation_block(
        &layout,
        BlockKind::Normal,
        vec![baseline],
        OperationKind::ChangePerm(ChangePerm {
            node_id,
            old_mode: 0o100_644,
            new_mode: 0o100_755,
        }),
    )?;

    let plan = prepare_merge_plan(
        &layout,
        Some(baseline),
        MergeEvidenceTarget::Block(left),
        MergeEvidenceTarget::Block(right),
    )?;

    assert_eq!(plan.status, "BlockedConflict");
    assert_eq!(
        plan.action,
        "inspect evidence; conflict resolution is not implemented"
    );
    assert_eq!(plan.evidence.outcome, "Conflict");
    assert_eq!(plan.evidence.reason, Some("pair_conflict"));
    assert_eq!(plan.displayed_item_count(), plan.total_item_count());
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

#[test]
fn status_mapping_covers_all_evidence_outcomes() {
    let cases = [
        (
            "Confluent",
            "ConfluentSubset",
            "review the evidence, then run 'prikk merge' to execute",
        ),
        (
            "Conflict",
            "BlockedConflict",
            "inspect evidence; conflict resolution is not implemented",
        ),
        (
            "OrderedDependency",
            "BlockedOrderedDependency",
            "inspect ordering evidence; execution ordering policy is not implemented",
        ),
        (
            "Unsupported",
            "BlockedUnsupported",
            "inspect unsupported operation evidence",
        ),
        (
            "Deferred",
            "BlockedDeferred",
            "inspect deferred design evidence",
        ),
        (
            "NotConfluent",
            "BlockedNotConfluent",
            "inspect replay/final-state mismatch evidence",
        ),
        (
            "EvidenceFailure",
            "BlockedEvidenceFailure",
            "repair or verify repository evidence before planning",
        ),
        (
            "InvalidCandidate",
            "BlockedInvalidCandidate",
            "select valid sealed candidates before planning",
        ),
    ];

    for (outcome, status, action) in cases {
        let plan = MergePlanDisplay::from_evidence(display_with_outcome(outcome));
        assert_eq!(plan.status, status);
        assert_eq!(plan.action, action);
    }
}

fn display_with_outcome(outcome: &'static str) -> MergeEvidenceDisplay {
    let id = ObjectId::from_bytes([0x77; 32]);
    MergeEvidenceDisplay {
        baseline_block_id: id,
        baseline_computed: false,
        left_selector: MergeEvidenceDisplaySelector {
            selector: "block left".to_string(),
            target_block_id: id,
        },
        right_selector: MergeEvidenceDisplaySelector {
            selector: "block right".to_string(),
            target_block_id: id,
        },
        outcome,
        reason: None,
        left_operation_count: 0,
        right_operation_count: 0,
        right_adopts_nothing: false,
        shared_patch_count: 0,
        adopted_patch_ids: Vec::new(),
        newest_common_blocks: 0,
        bases_tried: 1,
        items: Vec::new(),
    }
}

/// 0.69.0 Series 1b T3: a confluent plan whose right side holds nothing since the baseline says so (the row's id is the same); one that holds something names the merge.
#[test]
fn a_confluent_plan_over_a_right_side_with_nothing_to_adopt_says_so() {
    let mut display = display_with_outcome("Confluent");
    let named = MergePlanDisplay::from_evidence(display.clone());
    assert_eq!(
        named.action,
        "review the evidence, then run 'prikk merge' to execute"
    );
    display.right_adopts_nothing = true;
    let nothing = MergePlanDisplay::from_evidence(display.clone());
    assert_eq!(
        nothing.action,
        super::super::merge_plan::NOTHING_TO_ADOPT_ACTION
    );
    assert_eq!(nothing.row().action_id, "review-then-merge");
    // Only a confluent plan: a blocked plan keeps its own sentence whatever the right side holds.
    let mut blocked = display_with_outcome("Conflict");
    blocked.right_adopts_nothing = true;
    assert_eq!(
        MergePlanDisplay::from_evidence(blocked).action,
        "inspect evidence; conflict resolution is not implemented"
    );
}

/// 0.60.0 J-4a: **every outcome the text can print maps to exactly one row of the table `merge-plan --format json` is read from, and every row is an outcome the text
/// can print.** The list below is an exhaustive `match`, so a ninth outcome does not compile until it is listed here, and the assertion then names the row it lacks.
/// **Red control** (by hand, `.git-exclude/logs/0.60.0-J-3-J-4/red-control-J4a-row-removed.log`): one row removed from `MERGE_PLAN_ROWS`.
#[test]
fn every_outcome_the_text_can_print_has_one_row_and_every_row_is_an_outcome() {
    use crate::MERGE_PLAN_ROWS;
    use crate::merge::evidence::display::outcome_name;
    use crate::patch_algebra::MergeEvidenceOutcome as O;
    fn listed(o: O) -> O {
        match o {
            O::Confluent
            | O::Conflict
            | O::OrderedDependency
            | O::Unsupported
            | O::Deferred
            | O::NotConfluent
            | O::EvidenceFailure
            | O::InvalidCandidate => o,
        }
    }
    let all = [
        O::Confluent,
        O::Conflict,
        O::OrderedDependency,
        O::Unsupported,
        O::Deferred,
        O::NotConfluent,
        O::EvidenceFailure,
        O::InvalidCandidate,
    ]
    .map(listed);
    let printed: Vec<&str> = all.iter().map(|o| outcome_name(*o)).collect();
    for name in &printed {
        let rows = MERGE_PLAN_ROWS
            .iter()
            .filter(|row| row.outcome_text == *name)
            .count();
        assert_eq!(rows, 1, "the outcome {name} has {rows} rows, not one");
    }
    for row in MERGE_PLAN_ROWS {
        assert!(
            printed.contains(&row.outcome_text),
            "the row for {} is no outcome the text prints",
            row.outcome_text
        );
    }
    assert_eq!(MERGE_PLAN_ROWS.len(), printed.len());
    // the text's status and action are the table's: a plan built from each outcome says the row's sentences (the fallback row for a name no row has)
    for row in MERGE_PLAN_ROWS {
        assert_eq!(
            super::super::merge_outcome_id(row.outcome_text),
            Some(row.outcome_id)
        );
    }
}

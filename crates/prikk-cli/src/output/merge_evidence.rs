//! Output for read-only merge evidence reports.

// RFC 121 §2.1: shadows the prelude's `println!`/`print!` -- see `crate::stdout`'s module doc.
use crate::stdout::{print, println};
use prikk_store::{
    MergeEvidenceDisplay, MergeEvidenceDisplayOperation, MergeEvidenceDisplayOperationContent,
    MergePlanDisplay,
};

/// The `baseline block:` line of `merge`, `merge-plan` and `merge-evidence`. A baseline the command was given prints as it always has; one the
/// command found (0.68.0) says so, with what it is. **With several newest blocks both branches reach (0.69.0 Series 3)** it says how many, and that the
/// proof goes through from this one, with how many it tried: one is as good as another, since the merge is the same from any.
pub(crate) fn baseline_line(
    baseline: prikk_object::ObjectId,
    computed: bool,
    newest_common_blocks: usize,
    bases_tried: usize,
) -> String {
    if !computed {
        format!("baseline block: {baseline}")
    } else if newest_common_blocks > 1 {
        format!(
            "baseline block: {baseline}, one of {newest_common_blocks} newest blocks both branches reach: the merge is proven from this one ({bases_tried} tried, in block id order)"
        )
    } else {
        format!("baseline block: {baseline}, the newest block both branches reach")
    }
}

/// The line after the baseline's when the two branches hold patches in common since it (0.69.0 Series 3): they are part of the baseline the proof starts from and
/// are applied once, never adopted a second time. Nothing at all when there are none, so a history without any prints what it always did.
pub(crate) fn shared_patches_line(shared_patch_count: usize) -> Option<String> {
    (shared_patch_count > 0).then(|| {
        format!(
            "shared patches: {shared_patch_count}, held by both branches since the baseline: they are part of the baseline the proof starts from, and applied once"
        )
    })
}

/// Print a read-only merge evidence report.
pub(crate) fn print_merge_evidence(report: &MergeEvidenceDisplay) {
    println!("merge evidence");
    println!(
        "{}",
        baseline_line(
            report.baseline_block_id,
            report.baseline_computed,
            report.newest_common_blocks,
            report.bases_tried
        )
    );
    if let Some(line) = shared_patches_line(report.shared_patch_count) {
        println!("{line}");
    }
    println!("left selector: {}", report.left_selector.selector);
    println!(
        "left target block: {}",
        report.left_selector.target_block_id
    );
    println!("left operations: {}", report.left_operation_count);
    println!("right selector: {}", report.right_selector.selector);
    println!(
        "right target block: {}",
        report.right_selector.target_block_id
    );
    println!("right operations: {}", report.right_operation_count);
    println!("outcome: {}", report.outcome);
    match report.reason {
        Some(reason) => println!("reason: {reason}"),
        None => println!("reason: <none>"),
    }
    println!(
        "items: {} displayed of {}",
        report.displayed_item_count(),
        report.total_item_count()
    );
    print_items(&report.items);
    println!(
        "note: read-only evidence; no merge commit, ref update, WAL write, or worktree change was performed"
    );
}

/// Print a read-only merge plan.
pub(crate) fn print_merge_plan(plan: &MergePlanDisplay) {
    let report = &plan.evidence;
    println!("merge plan");
    println!(
        "{}",
        baseline_line(
            report.baseline_block_id,
            report.baseline_computed,
            report.newest_common_blocks,
            report.bases_tried
        )
    );
    if let Some(line) = shared_patches_line(report.shared_patch_count) {
        println!("{line}");
    }
    println!("left selector: {}", report.left_selector.selector);
    println!(
        "left target block: {}",
        report.left_selector.target_block_id
    );
    println!("left operations: {}", report.left_operation_count);
    println!("right selector: {}", report.right_selector.selector);
    println!(
        "right target block: {}",
        report.right_selector.target_block_id
    );
    println!("right operations: {}", report.right_operation_count);
    println!("status: {}", plan.status);
    println!("evidence outcome: {}", report.outcome);
    match report.reason {
        Some(reason) => println!("reason: {reason}"),
        None => println!("reason: <none>"),
    }
    println!("action: {}", plan.action);
    println!(
        "items: {} displayed of {}",
        plan.displayed_item_count(),
        plan.total_item_count()
    );
    print_items(&report.items);
    println!(
        "note: read-only plan; no merge commit, ref update, WAL write, object write, or worktree change was performed"
    );
}

fn print_items(items: &[prikk_store::MergeEvidenceDisplayItem]) {
    for item in items {
        println!();
        println!("{}:", item.side);
        match item.side {
            "cross" => {
                print_labeled_operation("left", item.operation.as_ref());
                print_labeled_operation("right", item.peer_operation.as_ref());
            }
            "left" | "right" => print_labeled_operation(item.side, item.operation.as_ref()),
            "report" => {}
            side => {
                println!("  {side}");
            }
        }
        println!("  outcome: {}", item.outcome);
        println!("  reason: {}", item.reason_code);
        println!("  phase: {}", item.proof_phase);
        if let Some(scope) = item.evidence_scope {
            println!("  evidence-scope: {scope}");
        }
    }
}

fn print_labeled_operation(label: &str, operation: Option<&MergeEvidenceDisplayOperation>) {
    let Some(operation) = operation else {
        println!("  {label}");
        return;
    };
    print!("  {label}[{}]", operation.index);
    if let Some(op_seq) = operation.op_seq {
        print!(" op_seq={op_seq}");
    }
    if let Some(kind) = operation.kind {
        print!(" {kind}");
    }
    if let Some(path) = &operation.path {
        print!(" {path}");
    }
    if let MergeEvidenceDisplayOperationContent::RenamePath { author_key_id } = &operation.content {
        print!(" asserted-by={author_key_id}");
    }
    if let Some(last) = operation.folded_through {
        print!(" folded-through={label}[{}]", last.index);
        if let Some(op_seq) = last.op_seq {
            print!(" op_seq={op_seq}");
        }
    }
    println!();
}

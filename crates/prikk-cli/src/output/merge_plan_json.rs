//! `prikk merge-plan --format json` (0.60.0 J-4a; RFC 174 §4.5, Amendment 1 §1 and §2): `merge-plan-v1`.
//!
//! * `status`, `outcome` and `action` are **closed** and kebab; **the page's text-to-JSON mapping table is [`prikk_store::MERGE_PLAN_ROWS`]**, the one table the
//!   text's `status:`, `evidence outcome:` and `action:` are read from.
//! * `action_message` is prikk's own words for the next step (the text's `action:` line): **P, prose, not promised in its wording**, so a screen shows prikk's
//!   sentence and never writes a paraphrase.
//! * `merge-evidence` has no JSON form and stays text.

use prikk_store::{
    MergeEvidenceDisplayOperation, MergeEvidenceDisplayOperationContent, MergePlanDisplay,
};

use super::verification::escape_json_string;
use crate::stdout::println;

fn opt_string(value: Option<&str>) -> String {
    value.map_or_else(|| "null".to_string(), escape_json_string)
}

fn operation_json(operation: Option<&MergeEvidenceDisplayOperation>) -> String {
    let Some(operation) = operation else {
        return "null".to_string();
    };
    let kind = operation
        .kind
        .and_then(prikk_store::merge_operation_kind_id);
    let asserted_by = match &operation.content {
        MergeEvidenceDisplayOperationContent::RenamePath { author_key_id } => {
            escape_json_string(author_key_id)
        }
        _ => "null".to_string(),
    };
    let folded = operation.folded_through.map_or_else(
        || "null".to_string(),
        |last| {
            format!(
                "{{\"index\": {}, \"op_seq\": {}}}",
                last.index,
                last.op_seq
                    .map_or_else(|| "null".to_string(), |n| n.to_string())
            )
        },
    );
    format!(
        "{{\"index\": {}, \"op_seq\": {}, \"kind\": {}, \"path\": {}, \"asserted_by\": {}, \"folded_through\": {}}}",
        operation.index,
        operation
            .op_seq
            .map_or_else(|| "null".to_string(), |n| n.to_string()),
        opt_string(kind),
        opt_string(operation.path.as_deref()),
        asserted_by,
        folded
    )
}

/// Print the document. **Refuses** (an `Err`, which the seam turns into `refusal-v1`) when the plan names an outcome or an operation kind the mapping table does
/// not: a value the table does not name is never guessed.
pub(crate) fn print_merge_plan_json(plan: &MergePlanDisplay) -> Result<(), String> {
    let report = &plan.evidence;
    let row = plan.row();
    let unknown = |what: &str, value: &str| {
        format!("merge-plan: the {what} {value:?} is not in the table `--format json` maps it with")
    };
    let mut json = String::new();
    json.push_str("{\n  \"schema_version\": \"merge-plan-v1\",\n");
    json.push_str(&format!(
        "  \"baseline_block_id\": {},\n",
        escape_json_string(&report.baseline_block_id.to_string())
    ));
    for (key, selector, count) in [
        ("left", &report.left_selector, report.left_operation_count),
        (
            "right",
            &report.right_selector,
            report.right_operation_count,
        ),
    ] {
        json.push_str(&format!(
            "  \"{key}\": {{\"selector\": {}, \"target_block_id\": {}, \"operation_count\": {count}}},\n",
            escape_json_string(&selector.selector),
            escape_json_string(&selector.target_block_id.to_string())
        ));
    }
    json.push_str(&format!(
        "  \"status\": {},\n  \"outcome\": {},\n",
        escape_json_string(row.status_id),
        escape_json_string(row.outcome_id)
    ));
    json.push_str(&format!("  \"reason\": {},\n", opt_string(report.reason)));
    json.push_str(&format!(
        "  \"action\": {},\n  \"action_message\": {},\n",
        escape_json_string(row.action_id),
        escape_json_string(plan.action)
    ));
    json.push_str("  \"items\": [");
    for (index, item) in report.items.iter().enumerate() {
        let outcome = prikk_store::merge_outcome_id(item.outcome)
            .ok_or_else(|| unknown("item outcome", item.outcome))?;
        for operation in [&item.operation, &item.peer_operation]
            .into_iter()
            .flatten()
        {
            if let Some(kind) = operation.kind {
                prikk_store::merge_operation_kind_id(kind)
                    .ok_or_else(|| unknown("operation kind", kind))?;
            }
        }
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {");
        json.push_str(&format!("\"side\": {}, ", escape_json_string(item.side)));
        json.push_str(&format!(
            "\"operation\": {}, \"peer_operation\": {}, ",
            operation_json(item.operation.as_ref()),
            operation_json(item.peer_operation.as_ref())
        ));
        json.push_str(&format!(
            "\"outcome\": {}, \"reason_code\": {}, \"proof_phase\": {}, \"evidence_scope\": {}, ",
            escape_json_string(outcome),
            escape_json_string(item.reason_code),
            escape_json_string(item.proof_phase),
            opt_string(item.evidence_scope)
        ));
        json.push_str(&format!(
            "\"witness_kind\": {}, \"witness_path\": {}, \"witness_node_id\": {}",
            opt_string(item.witness_kind),
            opt_string(item.witness_path.as_deref()),
            item.witness_node_id.as_ref().map_or_else(
                || "null".to_string(),
                |node| escape_json_string(&prikk_hash::to_hex(node.as_bytes()))
            )
        ));
        json.push('}');
    }
    if !report.items.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("]\n}");
    println!("{json}");
    Ok(())
}

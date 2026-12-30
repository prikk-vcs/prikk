//! `prikk log`: **the history** of a point (0.73.0), text and `log-report-v2`. What a ref's states were (`--positions`) is `worktree.rs`'s, and its document is `log-report-v1`.
//!
//! **The text head holds no id.** Scripts take the first id they find as the newest block, and the first id is the one on the first `block` line: the head says
//! `update-seq: N` for where the ref stands and nothing more of its state, and a block id given as the point is not repeated above its own line. An entry says nothing of
//! positions: it is a block. A merge names the other side and the command that lists it.

use std::collections::BTreeMap;

use prikk_object::ObjectId;
use prikk_store::{BlockEntry, BlockHistory, LogOperation, RecognizingClaim, RepositoryLayout};

use super::verification::escape_json_string;
use super::worktree::{push_current_branch_field, push_json_string_array};
use crate::stdout::println;

/// What the head says the point is: a ref's name, or, for a bare block id, that it is one (its id stands on the first `block` line, and nothing above it holds an id).
fn point_words(history: &BlockHistory) -> String {
    if prikk_store::is_bare_block_id(&history.ref_name) {
        "a block id (the first block below)".to_string()
    } else {
        history.ref_name.clone()
    }
}

/// The sides of a merge the history does not follow: every parent but the mainline.
fn other_sides(entry: &BlockEntry) -> impl Iterator<Item = &ObjectId> {
    entry
        .parent_block_ids
        .iter()
        .filter(move |parent| Some(**parent) != entry.mainline_parent_id)
        .filter(|_| entry.parent_count > 1)
}

/// Print the history of a point.
pub(crate) fn print_block_history(
    layout: &RepositoryLayout,
    history: &BlockHistory,
    current_branch: Option<&str>,
    operations: Option<&[Option<Vec<LogOperation>>]>,
    recognized: &BTreeMap<ObjectId, Vec<RecognizingClaim>>,
) {
    println!("history repository: {}", layout.prikk_dir().display());
    println!("ref: {}", point_words(history));
    println!(
        "{}",
        crate::current_branch::current_branch_line(layout, current_branch)
    );
    if let Some(position) = &history.position {
        println!("update-seq: {}", position.update_seq);
    }
    if history.is_empty() {
        println!("history: <empty>");
        return;
    }
    for (index, entry) in history.entries.iter().enumerate() {
        println!("block {}", entry.block_id);
        println!("  kind: {:?}", entry.block_kind);
        println!("  rollback-block: {}", entry.is_rollback_block);
        println!("  parents: {}", entry.parent_count);
        for other in other_sides(entry) {
            println!("  merged from: {other} (`prikk log --ref {other}` lists it)");
        }
        println!("  patches: {}", entry.patch_count);
        println!("  rollback-patches: {}", entry.rollback_patch_count);
        // RFC 123 §8: a patch with no message contributes no line here at all -- absence is the truth, not a placeholder.
        for patch_message in &entry.patch_messages {
            // 0.71.0 fix 1.3: a message another person wrote is shown with its control characters made visible (its lines are kept as they were).
            println!(
                "  patch {}: {}",
                patch_message.patch_id,
                super::visible::visible(&patch_message.message)
            );
        }
        // 0.60.0 J-2d (RFC 172 §3E): one line per claim that recognizes the block; none when none does.
        for claim in recognized
            .get(&entry.block_id)
            .map_or(&[][..], Vec::as_slice)
        {
            println!("  {}", super::recognized_by::text_line(claim));
        }
        // 0.60.0 J-2c: only with `--paths`, and only for a block that has one starting state.
        if let Some(Some(block_operations)) = operations.and_then(|all| all.get(index)) {
            for operation in block_operations {
                super::log_operations::print_operation(operation);
            }
        }
    }
}

/// `prikk log --format json`: `log-report-v2`. Where the ref stands is `position` once, for the document: `null` for a block id and for a branch with no block.
/// An entry is a block: it holds no position, so it holds no `null` for one. `mainline_parent_id` is the side a merge was made into, the one parent of an
/// ordinary block, `null` for the root.
pub(crate) fn print_block_history_json(
    layout: &RepositoryLayout,
    history: &BlockHistory,
    current_branch: Option<&str>,
    operations: Option<&[Option<Vec<LogOperation>>]>,
    recognized: &BTreeMap<ObjectId, Vec<RecognizingClaim>>,
) {
    let mut json = String::new();
    json.push_str("{\n");
    json.push_str("  \"schema_version\": \"log-report-v2\",\n");
    json.push_str(&format!(
        "  \"repository\": {},\n",
        escape_json_string(&layout.prikk_dir().display().to_string())
    ));
    json.push_str(&format!(
        "  \"ref\": {},\n",
        escape_json_string(&history.ref_name)
    ));
    push_current_branch_field(&mut json, current_branch);
    match &history.position {
        Some(position) => json.push_str(&format!(
            "  \"position\": {{\"ref_state_id\": {}, \"update_seq\": {}, \"required_attestation_count\": {}}},\n",
            escape_json_string(&position.ref_state_id.to_string()),
            position.update_seq,
            position.required_attestation_count
        )),
        None => json.push_str("  \"position\": null,\n"),
    }
    json.push_str("  \"blocks\": [");
    for (index, entry) in history.entries.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    ");
        let block_operations = operations
            .and_then(|all| all.get(index))
            .and_then(Option::as_deref);
        let claims = recognized
            .get(&entry.block_id)
            .map_or(&[][..], Vec::as_slice);
        push_block_entry(&mut json, entry, block_operations, claims);
    }
    if !history.entries.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("],\n");
    json.push_str(&format!("  \"truncated\": {}\n", history.truncated));
    json.push('}');
    println!("{json}");
}

fn push_block_entry(
    json: &mut String,
    entry: &BlockEntry,
    operations: Option<&[LogOperation]>,
    recognized_by: &[RecognizingClaim],
) {
    json.push_str("{\n");
    json.push_str(&format!(
        "      \"block_id\": {},\n",
        escape_json_string(&entry.block_id.to_string())
    ));
    json.push_str(&format!(
        "      \"kind\": {},\n",
        escape_json_string(&format!("{:?}", entry.block_kind))
    ));
    json.push_str(&format!(
        "      \"rollback_block\": {},\n",
        entry.is_rollback_block
    ));
    json.push_str(&format!(
        "      \"parent_count\": {},\n",
        entry.parent_count
    ));
    json.push_str("      \"parent_block_ids\": ");
    push_json_string_array(json, entry.parent_block_ids.iter().map(ToString::to_string));
    json.push_str(",\n      \"sealed_by\": ");
    push_json_string_array(json, entry.sealed_by.iter().cloned());
    json.push_str(",\n");
    json.push_str(&format!("      \"patch_count\": {},\n", entry.patch_count));
    json.push_str(&format!(
        "      \"rollback_patch_count\": {},\n",
        entry.rollback_patch_count
    ));
    json.push_str("      \"patch_messages\": [");
    for (index, patch_message) in entry.patch_messages.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n        {\"patch_id\": ");
        json.push_str(&escape_json_string(&patch_message.patch_id.to_string()));
        json.push_str(", \"message\": ");
        json.push_str(&escape_json_string(&patch_message.message));
        json.push('}');
    }
    if !entry.patch_messages.is_empty() {
        json.push_str("\n      ");
    }
    json.push_str("],\n");
    json.push_str("      \"recognized_by\": ");
    json.push_str(&super::recognized_by::json_array(recognized_by));
    json.push_str(",\n");
    match entry.mainline_parent_id {
        Some(parent) => json.push_str(&format!(
            "      \"mainline_parent_id\": {}",
            escape_json_string(&parent.to_string())
        )),
        None => json.push_str("      \"mainline_parent_id\": null"),
    }
    if let Some(operations) = operations {
        super::log_operations::push_operations(json, operations);
    }
    json.push_str("\n    }");
}

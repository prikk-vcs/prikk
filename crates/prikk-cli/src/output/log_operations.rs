//! `log --paths`'s emitters (0.60.0 J-2c; RFC 174 §4.7, Amendment 3): each listed block's operations, kind and paths, **no content**.
//!
//! `operations` is **A**: present exactly when `--paths` was given **and** the block has one starting state (what `show` answers); **never `null`**. A block
//! that has none (more than one parent and no mainline) prints no `operations` key -- its `kind` says why, and `show` refuses it too.

use prikk_store::{LogOperation, ShowPathResolution};

use super::verification::escape_json_string;
use crate::stdout::println;

/// One path as `show` prints it in JSON: `{"path"}`, or `{"unresolved_node_id", "reason"}`.
pub(super) fn push_path(json: &mut String, path: &ShowPathResolution) {
    match path {
        ShowPathResolution::Path(path) => {
            json.push_str("{\"path\": ");
            json.push_str(&escape_json_string(path));
            json.push('}');
        }
        ShowPathResolution::Unresolved {
            node_id, reason, ..
        } => {
            json.push_str("{\"unresolved_node_id\": ");
            json.push_str(&escape_json_string(node_id));
            json.push_str(", \"reason\": ");
            match reason {
                Some(reason) => json.push_str(&escape_json_string(reason)),
                None => json.push_str("null"),
            }
            json.push('}');
        }
    }
}

/// `,\n      "operations": [...]` after a block's last field, for a block that has them.
pub(super) fn push_operations(json: &mut String, operations: &[LogOperation]) {
    json.push_str(",\n      \"operations\": [");
    for (index, operation) in operations.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n        {\"patch_id\": ");
        json.push_str(&escape_json_string(&operation.patch_id.to_string()));
        json.push_str(", \"kind\": ");
        json.push_str(&escape_json_string(operation.kind));
        json.push_str(", \"paths\": [");
        for (path_index, path) in operation.paths.iter().enumerate() {
            if path_index > 0 {
                json.push(',');
            }
            push_path(json, path);
        }
        json.push_str("]}");
    }
    if !operations.is_empty() {
        json.push_str("\n      ");
    }
    json.push(']');
}

/// The prose line for one operation: `  operation <patch id>: <kind>: <path>[ -> <path>]`.
pub(super) fn print_operation(operation: &LogOperation) {
    let paths: Vec<String> = operation
        .paths
        .iter()
        .map(|path| match path {
            ShowPathResolution::Path(path) => path.clone(),
            ShowPathResolution::Unresolved { node_id, .. } => {
                format!("<unresolved node {node_id}>")
            }
        })
        .collect();
    println!(
        "  operation {}: {}: {}",
        operation.patch_id,
        operation.kind,
        paths.join(" -> ")
    );
}

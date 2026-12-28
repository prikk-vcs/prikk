//! Output for `prikk show` (RFC 142): what a block or patch changed.
//!
//! RFC 142 §6: renders `EditText`'s own before/after span, never a synthesized line-oriented
//! diff -- no hunk header, no line-number gutter, in either the prose or the JSON form.

use prikk_store::{PatchState, RecognizingClaim, ShowOperation, ShowPatch};
use prikk_store::{ShowBlobContent, ShowDeletePreimage, ShowOperationContent, ShowPathResolution};

use crate::stdout::println;

use super::verification::escape_json_string;

fn print_path(label: &str, path: &ShowPathResolution) {
    match path {
        ShowPathResolution::Path(path) => println!("    {label}: {path}"),
        ShowPathResolution::Unresolved {
            node_id,
            reason: None,
            ..
        } => {
            println!("    {label}: <unresolved node {node_id}>");
        }
        ShowPathResolution::Unresolved {
            node_id,
            reason: Some(reason),
            ..
        } => {
            println!("    {label}: <unresolved node {node_id}: {reason}>");
        }
    }
}

fn state_label(state: PatchState) -> &'static str {
    match state {
        PatchState::Queued => "queued",
        PatchState::Pending => "pending",
        PatchState::Sealed => "sealed",
        // 0.56.0 step 3g, A1 ruling: additive within `show-report-v1`.
        PatchState::Unclaimed => "unclaimed",
        // A state a later version adds: claims no seal.
        _ => "unclaimed",
    }
}

fn print_text(label: &str, bytes: &[u8]) {
    println!("    {label}:");
    println!(
        "{}",
        super::visible::for_stdout(&String::from_utf8_lossy(bytes))
    );
}

fn print_blob_content(label: &str, content: &ShowBlobContent) {
    match content {
        ShowBlobContent::Text(bytes) => print_text(label, bytes),
        ShowBlobContent::Binary { blob_id, size } => {
            println!("    {label}: <binary blob {blob_id}, {size} bytes>");
        }
        ShowBlobContent::Unavailable { blob_id } => {
            println!("    {label}: <unavailable blob {blob_id}>");
        }
    }
}

fn print_operation(index: usize, operation: &ShowOperation) {
    println!("  operation {}: {}", index + 1, operation.kind);
    match &operation.content {
        ShowOperationContent::CreateFile { content, mode } => {
            let [path] = operation.paths.as_slice() else {
                println!("    (expected exactly one path)");
                return;
            };
            print_path("path", path);
            println!("    mode: {:o}", mode & 0o7777);
            print_blob_content("content", content);
        }
        ShowOperationContent::DeleteNode { preimage } => {
            let [path] = operation.paths.as_slice() else {
                println!("    (expected exactly one path)");
                return;
            };
            print_path("path", path);
            match preimage {
                ShowDeletePreimage::File(content) => print_blob_content("content", content),
                ShowDeletePreimage::Symlink { old_target } => {
                    println!("    target: {old_target}");
                }
            }
        }
        ShowOperationContent::EditText {
            old_span_text,
            replacement_text,
        } => {
            let [path] = operation.paths.as_slice() else {
                println!("    (expected exactly one path)");
                return;
            };
            print_path("path", path);
            print_text("old", old_span_text);
            print_text("new", replacement_text);
        }
        ShowOperationContent::ReplaceBinary { old, new } => {
            let [path] = operation.paths.as_slice() else {
                println!("    (expected exactly one path)");
                return;
            };
            print_path("path", path);
            print_blob_content("old", old);
            print_blob_content("new", new);
        }
        ShowOperationContent::RenamePath {
            author_key_id,
            author_key_ids,
        } => {
            let [old_path, new_path] = operation.paths.as_slice() else {
                println!("    (expected exactly two paths)");
                return;
            };
            print_path("old path", old_path);
            print_path("new path", new_path);
            // RFC 156 Stage 4: one signer keeps the line it always had; several are all named.
            if author_key_ids.len() > 1 {
                println!(
                    "    asserted by (AUTHOR key ids): {}",
                    author_key_ids.join(", ")
                );
            } else {
                println!("    asserted by (AUTHOR key id): {author_key_id}");
            }
        }
        ShowOperationContent::ChangePerm { old_mode, new_mode } => {
            let [path] = operation.paths.as_slice() else {
                println!("    (expected exactly one path)");
                return;
            };
            print_path("path", path);
            println!(
                "    mode: {:o} -> {:o}",
                old_mode & 0o7777,
                new_mode & 0o7777
            );
        }
        ShowOperationContent::CreateSymlink { target } => {
            let [path] = operation.paths.as_slice() else {
                println!("    (expected exactly one path)");
                return;
            };
            print_path("path", path);
            println!("    target: {target}");
        }
    }
}

/// Print `prikk show`'s prose form.
pub(crate) fn print_show(patches: &[ShowPatch], recognized_by: &[RecognizingClaim]) {
    println!("patches: {}", patches.len());
    // 0.60.0 J-2d (RFC 172 §3E): who first sealed the block, one line per claim that recognizes it; none for a patch id or a block no claim recognizes.
    for claim in recognized_by {
        println!("{}", super::recognized_by::text_line(claim));
    }
    for patch in patches {
        println!();
        println!("patch {}", patch.patch_id);
        // 0.60.0 J-3d: the AUTHOR key the patch names -- the id its signature names, not a verified author unless `sound`.
        if let Some(author) = &patch.author {
            println!("{}", super::patch_author::text(author));
        }
        if patch.queued {
            println!("queued: yes");
        }
        // 0.56.0 step 1b2, R4: printed only when relevant -- a pending patch whose path actually
        // resolved through a claim -- the same conditional convention `queued: yes` above already
        // uses, never printed otherwise.
        if let Some(claim_id) = patch.resolved_through_claim_id {
            println!("resolved through claim: {claim_id}");
        }
        // 0.72.0 (format 12): one line when the log of work taken back says something about the patch.
        match patch.acceptance_note {
            Some(prikk_store::AcceptanceNote::TakenBack) => println!(
                "no longer accepted here: `prikk sync unaccept` took back every claim that named this patch; it is still held on this disk, and `prikk sync accept` of an artifact that carries it brings it back (the same one, or a later one from the same branch)"
            ),
            Some(prikk_store::AcceptanceNote::NotKnown) => println!(
                "not known whether it is still accepted here: the log of work taken back (.prikk/unaccepted.container) cannot be read (`prikk doctor --unaccept-all --plan-only` is the way out; `prikk verify` names the damage)"
            ),
            _ => {}
        }
        for (index, operation) in patch.operations.iter().enumerate() {
            print_operation(index, operation);
        }
    }
}

fn push_path(json: &mut String, path: &ShowPathResolution) {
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

fn push_blob_content(json: &mut String, content: &ShowBlobContent) {
    match content {
        ShowBlobContent::Text(bytes) => {
            json.push_str("{\"kind\": \"text\", \"text\": ");
            json.push_str(&escape_json_string(&String::from_utf8_lossy(bytes)));
            json.push('}');
        }
        ShowBlobContent::Binary { blob_id, size } => {
            json.push_str("{\"kind\": \"binary\", \"blob_id\": ");
            json.push_str(&escape_json_string(&blob_id.to_string()));
            json.push_str(&format!(", \"size\": {size}}}"));
        }
        ShowBlobContent::Unavailable { blob_id } => {
            json.push_str("{\"kind\": \"unavailable\", \"blob_id\": ");
            json.push_str(&escape_json_string(&blob_id.to_string()));
            json.push('}');
        }
    }
}

fn push_operation(json: &mut String, operation: &ShowOperation) {
    json.push_str("{\"kind\": ");
    json.push_str(&escape_json_string(operation.kind));
    json.push_str(", \"paths\": [");
    for (index, path) in operation.paths.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        push_path(json, path);
    }
    json.push_str("], \"content\": ");
    match &operation.content {
        ShowOperationContent::CreateFile { content, mode } => {
            json.push_str("{\"kind\": \"create-file\", \"content\": ");
            push_blob_content(json, content);
            json.push_str(&format!(", \"mode\": {mode}}}"));
        }
        ShowOperationContent::DeleteNode { preimage } => {
            json.push_str("{\"kind\": \"delete-node\", \"preimage\": ");
            match preimage {
                ShowDeletePreimage::File(content) => {
                    json.push_str("{\"kind\": \"file\", \"content\": ");
                    push_blob_content(json, content);
                    json.push('}');
                }
                ShowDeletePreimage::Symlink { old_target } => {
                    json.push_str("{\"kind\": \"symlink\", \"old_target\": ");
                    json.push_str(&escape_json_string(old_target));
                    json.push('}');
                }
            }
            json.push('}');
        }
        ShowOperationContent::EditText {
            old_span_text,
            replacement_text,
        } => {
            json.push_str("{\"kind\": \"edit-text\", \"old_span_text\": ");
            json.push_str(&escape_json_string(&String::from_utf8_lossy(old_span_text)));
            json.push_str(", \"replacement_text\": ");
            json.push_str(&escape_json_string(&String::from_utf8_lossy(
                replacement_text,
            )));
            json.push('}');
        }
        ShowOperationContent::ReplaceBinary { old, new } => {
            json.push_str("{\"kind\": \"replace-binary\", \"old\": ");
            push_blob_content(json, old);
            json.push_str(", \"new\": ");
            push_blob_content(json, new);
            json.push('}');
        }
        ShowOperationContent::RenamePath {
            author_key_id,
            author_key_ids,
        } => {
            json.push_str("{\"kind\": \"rename-path\", \"author_key_id\": ");
            json.push_str(&escape_json_string(author_key_id));
            // RFC 156 Stage 4: additive within `show-report-v1`.
            json.push_str(", \"author_key_ids\": [");
            for (index, key_id) in author_key_ids.iter().enumerate() {
                if index > 0 {
                    json.push_str(", ");
                }
                json.push_str(&escape_json_string(key_id));
            }
            json.push_str("]}");
        }
        ShowOperationContent::ChangePerm { old_mode, new_mode } => {
            json.push_str(&format!(
                "{{\"kind\": \"change-perm\", \"old_mode\": {old_mode}, \"new_mode\": {new_mode}}}"
            ));
        }
        ShowOperationContent::CreateSymlink { target } => {
            json.push_str("{\"kind\": \"create-symlink\", \"target\": ");
            json.push_str(&escape_json_string(target));
            json.push('}');
        }
    }
    json.push('}');
}

/// Print `prikk show --format json`: `show-report-v1`, settling the format for `show` and nothing
/// else (RFC 142 §5, scoped the same way RFC 138 §7.2 scoped its own).
pub(crate) fn print_show_json(patches: &[ShowPatch], recognized_by: &[RecognizingClaim]) {
    let mut json = String::new();
    json.push_str("{\n");
    json.push_str("  \"schema_version\": \"show-report-v1\",\n");
    json.push_str("  \"patches\": [");
    for (index, patch) in patches.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"patch_id\": ");
        json.push_str(&escape_json_string(&patch.patch_id.to_string()));
        // RFC 142 §7a: additive within `show-report-v1` -- `true` for a committed, unsealed patch.
        json.push_str(&format!(", \"queued\": {}", patch.queued));
        // 0.56.0 step 1b: additive within `show-report-v1`.
        json.push_str(", \"state\": ");
        json.push_str(&escape_json_string(state_label(patch.state)));
        // 0.72.0 (format 12), additive within `show-report-v1`: `"taken-back"` (every claim that named the patch was taken back), `"not-known"` (the log of work taken back
        // cannot be read), else `null`.
        json.push_str(", \"acceptance_note\": ");
        match patch.acceptance_note {
            Some(note) => json.push_str(&escape_json_string(note.word())),
            None => json.push_str("null"),
        }
        // 0.56.0 step 1b2, R4: additive within `show-report-v1`. `null` unless a pending patch's
        // own path actually resolved through a claim -- see `push_path`'s own `Some`/`None` idiom
        // for `"reason"`, reused here the same way.
        json.push_str(", \"resolved_through_claim_id\": ");
        match patch.resolved_through_claim_id {
            Some(claim_id) => json.push_str(&escape_json_string(&claim_id.to_string())),
            None => json.push_str("null"),
        }
        // 0.60.0 J-3d, additive within `show-report-v1`: the author key the patch names (always written, N).
        json.push_str(", \"author\": ");
        json.push_str(&super::patch_author::json(patch.author.as_ref()));
        json.push_str(", \"operations\": [");
        for (op_index, operation) in patch.operations.iter().enumerate() {
            if op_index > 0 {
                json.push(',');
            }
            json.push_str("\n      ");
            push_operation(&mut json, operation);
        }
        if !patch.operations.is_empty() {
            json.push_str("\n    ");
        }
        json.push_str("]}");
    }
    if !patches.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("],\n");
    // 0.60.0 J-2d, additive within `show-report-v1`: always written, `[]` when no held claim recognizes the block (and for a patch id).
    json.push_str("  \"recognized_by\": ");
    json.push_str(&super::recognized_by::json_array(recognized_by));
    json.push_str("\n}");
    println!("{json}");
}

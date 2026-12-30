//! `prikk status --format json` (RFC 140): `status-report-v1` -- named for the tool (`status`) and
//! versioned like this repository's other machine-readable schemas. It settles the format for
//! `status` and for nothing else (RFC 140 §6); a third command adopting `--format json` is a third
//! decision.
//!
//! **Carries everything the prose form carries** (RFC 140 §2), plus the queue enumeration the
//! prose form cannot: for each queued patch, in queue order, its patch id, its operations' kinds,
//! and the paths those operations affect -- resolved against the folded worktree baseline for
//! node-addressed operations (`prikk_store::enumerate_queued_patches`), never fatal on an
//! unresolved node id (RFC 140 §4).

use crate::CliError;
use crate::stdout::println;
use prikk_object::ObjectId;
use prikk_store::{
    QueuedOperationContent, QueuedOperationEntry, QueuedPatchEntry, QueuedPathResolution,
    RepositoryLayout,
};

use super::verification::escape_json_string;

/// Which of the two DC-57 warn/hard-limit conditions currently holds, if either -- the same
/// three-way state the prose form's own `if`/`else if` renders as at most one warning line.
pub(crate) enum QueueThresholdStatus {
    /// Below both thresholds: no warning line in the prose form, and no `threshold_status` key.
    None,
    /// At or above the recommended threshold, below the hard limit.
    Warn,
    /// At or above the configured hard limit; `commit` refuses until `seal` runs.
    HardLimit,
}

impl QueueThresholdStatus {
    const fn as_str(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Warn => "warn",
            Self::HardLimit => "hard-limit",
        }
    }
}

/// Which of the three states `ActiveRefMetadata` was in when the queue's owning ref was read, for
/// a non-empty queue -- `None` values below mean "queue is empty," not "unknown."
pub(crate) enum QueueTarget {
    /// The queue's owning ref, read successfully.
    Ref(String),
    /// `ActiveRefMetadata::Missing` -- the prose form prints `<missing metadata>`.
    MissingMetadata,
    /// `ActiveRefMetadata::Invalid` -- the prose form prints `<malformed metadata>`.
    MalformedMetadata,
}

/// The commands `status` names while a checkout or switch is stopped part-way, `None` while none is (0.63.0 Series 3f K1): the marker's own,
/// the one `commit` names. Only a marker that names no target gets the current branch's commands; a branch with no published history has no
/// checkout (0.63.0 Series 3c G1).
pub(crate) fn interrupted_routes(
    layout: &RepositoryLayout,
    current_branch: Option<&str>,
) -> Result<Option<Vec<String>>, CliError> {
    if !prikk_store::worktree_materialization_interrupted(layout).map_err(CliError::from)? {
        return Ok(None);
    }
    if let Some(command) =
        prikk_store::interrupted_materialization_command(layout).map_err(CliError::from)?
    {
        return Ok(Some(vec![command]));
    }
    let branch = current_branch.unwrap_or("<the current branch>");
    let mut routes = Vec::new();
    if !prikk_store::is_unpublished_local_branch(layout, branch).unwrap_or(false) {
        routes.push(format!("prikk checkout --patch-materialize --ref {branch}"));
    }
    routes.push(format!("prikk branch switch {branch}"));
    Ok(Some(routes))
}

/// Print `prikk status --format json`. `queue_target`/`threshold` are `None` only when the queue
/// is empty (RFC 140 §2: an empty queue is a valid, complete answer, not an absent field -- the
/// document still carries `"queue": {"count": 0, ..., "patches": []}`).
// One parameter per field group of `status-report-v1`, rendered in document order; RFC 151's
// `current_branch` made it eight. A struct here would only restate the document's own field list.
#[allow(clippy::too_many_arguments)]
pub(crate) fn print_status_json(
    layout: &RepositoryLayout,
    active_wal_records: usize,
    trailing_partial_wal_bytes: usize,
    heads_main_ref_state: Option<ObjectId>,
    current_branch: Option<&str>,
    provisional: Option<&prikk_store::ProvisionalWorktree>,
    interrupted_materialization: Option<&[String]>,
    queue_target: Option<&QueueTarget>,
    threshold: Option<(&QueueThresholdStatus, usize, usize)>,
    patches: &[QueuedPatchEntry],
    already_sealed_in: Option<ObjectId>,
    next_commit_refusal: Option<&str>,
) {
    let mut json = String::new();
    json.push_str("{\n");
    json.push_str("  \"schema_version\": \"status-report-v1\",\n");
    json.push_str(&format!(
        "  \"repository\": {},\n",
        escape_json_string(&layout.prikk_dir().display().to_string())
    ));
    json.push_str(&format!(
        "  \"active_wal_records\": {active_wal_records},\n"
    ));
    json.push_str(&format!(
        "  \"trailing_partial_wal_bytes\": {trailing_partial_wal_bytes},\n"
    ));
    match heads_main_ref_state {
        Some(id) => json.push_str(&format!(
            "  \"heads_main_ref_state\": {},\n",
            escape_json_string(&id.to_string())
        )),
        None => json.push_str("  \"heads_main_ref_state\": null,\n"),
    }
    // RFC 151 increment 2: additive within `status-report-v1`; `null` is a pointer the default
    // cannot resolve, never an omitted field.
    match current_branch {
        Some(branch) => json.push_str(&format!(
            "  \"current_branch\": {},\n",
            escape_json_string(branch)
        )),
        None => json.push_str("  \"current_branch\": null,\n"),
    }
    // RFC 136 §10.3b.2: additive within `status-report-v1`; `null` when the worktree is not
    // provisional, never an omitted field.
    match provisional {
        Some(provisional) => json.push_str(&format!(
            "  \"provisional_worktree\": {{\"ref\": {}, \"block_id\": {}, \"replay_verified\": false}},\n",
            escape_json_string(&provisional.ref_name),
            escape_json_string(&provisional.block_id)
        )),
        None => json.push_str("  \"provisional_worktree\": null,\n"),
    }
    // Checkout-refusal round §2.4: additive within `status-report-v1`; `null` when no checkout or
    // switch stopped part-way, never an omitted field.
    if let Some(routes) = interrupted_materialization {
        let routes = routes
            .iter()
            .map(|route| escape_json_string(route))
            .collect::<Vec<_>>()
            .join(", ");
        json.push_str(&format!(
            "  \"interrupted_materialization\": {{\"routes\": [{routes}]}},\n"
        ));
    } else {
        json.push_str("  \"interrupted_materialization\": null,\n");
    }
    json.push_str("  \"queue\": {\n");
    json.push_str(&format!("    \"count\": {},\n", patches.len()));
    match queue_target {
        Some(QueueTarget::Ref(ref_name)) => {
            json.push_str(&format!(
                "    \"target_ref\": {},\n",
                escape_json_string(ref_name)
            ));
            json.push_str("    \"target_ref_status\": null,\n");
        }
        Some(QueueTarget::MissingMetadata) => {
            json.push_str("    \"target_ref\": null,\n");
            json.push_str("    \"target_ref_status\": \"missing-metadata\",\n");
        }
        Some(QueueTarget::MalformedMetadata) => {
            json.push_str("    \"target_ref\": null,\n");
            json.push_str("    \"target_ref_status\": \"malformed-metadata\",\n");
        }
        None => {
            json.push_str("    \"target_ref\": null,\n");
            json.push_str("    \"target_ref_status\": null,\n");
        }
    }
    match threshold {
        Some((status, warn, limit)) => {
            json.push_str(&format!(
                "    \"threshold_status\": {},\n",
                escape_json_string(status.as_str())
            ));
            json.push_str(&format!("    \"warn_threshold\": {warn},\n"));
            json.push_str(&format!("    \"hard_limit\": {limit},\n"));
        }
        None => {
            json.push_str("    \"threshold_status\": null,\n");
            json.push_str("    \"warn_threshold\": null,\n");
            json.push_str("    \"hard_limit\": null,\n");
        }
    }
    // 0.58.0 step 0b: additive within `status-report-v1`; `null` unless a `seal` published and was stopped before it cleaned the
    // queue, in which case the queue is exactly the patches of `block_id` and `route` finishes it. (`block_id` means the Block, as in
    // `provisional_worktree`; `route` is the typed command, as in `interrupted_materialization`.)
    match already_sealed_in {
        Some(block) => json.push_str(&format!(
            "    \"already_sealed\": {{\"block_id\": {}, \"route\": \"prikk seal --allow-no-audit\"}},\n",
            escape_json_string(&block.to_string())
        )),
        None => json.push_str("    \"already_sealed\": null,\n"),
    }
    // 0.73.0 part 15: additive within `status-report-v1`; the reason the next `commit` or `seal` will refuse, the sentence the text warns with; `null` where nothing refuses, never an omitted field.
    match next_commit_refusal {
        Some(reason) => json.push_str(&format!(
            "    \"next_commit_refusal\": {},\n",
            escape_json_string(reason)
        )),
        None => json.push_str("    \"next_commit_refusal\": null,\n"),
    }
    json.push_str("    \"patches\": [");
    for (index, patch) in patches.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n      {\"patch_id\": ");
        json.push_str(&escape_json_string(&patch.patch_id.to_string()));
        // RFC 142 §7a / RFC 140: additive within `status-report-v1`; `null` when the patch carries
        // no message, exactly as `log` distinguishes.
        json.push_str(", \"message\": ");
        match &patch.message {
            Some(message) => json.push_str(&escape_json_string(message)),
            None => json.push_str("null"),
        }
        // 0.60.0 J-3d, additive within `status-report-v1`: the author key the patch names (always written, N).
        json.push_str(", \"author\": ");
        json.push_str(&super::patch_author::json(patch.author.as_ref()));
        json.push_str(", \"operations\": [");
        for (op_index, operation) in patch.operations.iter().enumerate() {
            if op_index > 0 {
                json.push(',');
            }
            json.push_str("\n        ");
            push_operation(&mut json, operation);
        }
        if !patch.operations.is_empty() {
            json.push_str("\n      ");
        }
        json.push_str("]}");
    }
    if !patches.is_empty() {
        json.push_str("\n    ");
    }
    json.push_str("]\n");
    json.push_str("  }\n");
    json.push('}');
    println!("{json}");
}

fn push_operation(json: &mut String, operation: &QueuedOperationEntry) {
    json.push_str("{\"kind\": ");
    json.push_str(&escape_json_string(operation.kind));
    json.push_str(", \"paths\": [");
    for (index, path) in operation.paths.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        match path {
            QueuedPathResolution::Path(path) => {
                json.push_str("{\"path\": ");
                json.push_str(&escape_json_string(path));
                json.push('}');
            }
            QueuedPathResolution::Unresolved { node_id } => {
                json.push_str("{\"unresolved_node_id\": ");
                json.push_str(&escape_json_string(node_id));
                json.push('}');
            }
        }
    }
    json.push(']');
    if let QueuedOperationContent::RenamePath { author_key_id } = &operation.content {
        json.push_str(", \"author_key_id\": ");
        json.push_str(&escape_json_string(author_key_id));
    }
    json.push('}');
}

// RFC 121 §2.1: shadows the prelude's `println!`/`print!` -- see `crate::stdout`'s module doc.
use crate::stdout::println;
use prikk_object::ObjectId;
use prikk_store::{
    DeclarationOutcome, DeclarationResolution, LogOperation, PositionEntry, RecognizingClaim,
    RefPositions, RepositoryLayout, WorktreeChangeKind, WorktreeStatusReport,
};
use std::collections::BTreeMap;

use super::verification::escape_json_string;

/// The prose line naming the current branch (RFC 151 §2.4), shared by `status`, `worktree-status` and `log` so they cannot word it differently: it is worded in
/// one place, [`crate::current_branch::current_branch_line`]. `None` is a pointer the default could not resolve; where it names a closed branch the line says so.
fn print_current_branch_line(layout: &RepositoryLayout, current_branch: Option<&str>) {
    println!(
        "{}",
        crate::current_branch::current_branch_line(layout, current_branch)
    );
}

/// Print a worktree status report.
pub(crate) fn print_worktree_status(
    layout: &RepositoryLayout,
    report: &WorktreeStatusReport,
    current_branch: Option<&str>,
) {
    println!(
        "worktree-status repository: {}",
        layout.prikk_dir().display()
    );
    println!("ref: {}", report.ref_name);
    print_current_branch_line(layout, current_branch);
    println!("tracked files: {}", report.tracked_files);
    println!("unchanged files: {}", report.unchanged_files);
    println!(
        "missing files: {}",
        report.count_kind(WorktreeChangeKind::Missing)
    );
    println!(
        "modified files: {}",
        report.count_kind(WorktreeChangeKind::Modified)
    );
    println!(
        "untracked files: {}",
        report.count_kind(WorktreeChangeKind::Untracked)
    );
    println!(
        "unsupported paths: {}",
        report.count_kind(WorktreeChangeKind::UnsupportedPath)
    );
    // RFC 147 §2e: beside `unsupported paths:`, never folded into it -- an unrepresentable *name*
    // and an unauthorable *entry* are different facts, and a path can be one without the other.
    println!("refused paths: {}", report.refused_count());
    if report.is_clean() {
        println!("worktree: clean against baseline");
    } else {
        println!("worktree: changed against baseline");
        for change in &report.changes {
            // 0.56.0 step W2 (R2): when the record shows this worktree behind `ref`, a `Missing`
            // entry here is a file the ref gained since, never a deletion candidate -- reported once
            // below as "behind <ref>" instead of one line per path.
            if report.behind_ref.is_some() && change.kind == WorktreeChangeKind::Missing {
                continue;
            }
            // The marker is a bracketed suffix, deliberately: the entry line's first word is still
            // the change kind, so a consumer splitting on it reads exactly what it read before.
            let refused = match &change.refusal {
                Some(reason) => format!(" [refused: {reason}]"),
                None => String::new(),
            };
            println!(
                "  {} {} — {}{}",
                change.kind.as_str(),
                change.path,
                change.detail,
                refused
            );
        }
    }
    // 0.70.0 Series 4c, 4.4: a nested repository's directory, which `commit` skips. Printed only when there is one, so a repository with none reads the text it always read.
    if !report.skipped_nested_repositories.is_empty() {
        println!(
            "skipped paths: {}",
            report.skipped_nested_repositories.len()
        );
        for path in &report.skipped_nested_repositories {
            println!(
                "  skipped {path} — {}",
                prikk_store::NESTED_REPOSITORY_SKIPPED
            );
        }
    }
    // Only when the queue added a file this worktree lacks: a queue that adds none (a file created and deleted again) leaves
    // the sentence it always had, so "adding 0 file(s)" is never printed.
    let missing = report.count_kind(WorktreeChangeKind::Missing);
    if let (Some(behind_ref), Some(queued), true) =
        (&report.behind_ref, report.behind_queue, missing > 0)
    {
        // 0.59.0 step W2: behind the queue of commits, not behind a sealed block: the files here are the queue's, and the
        // sealed tip does not hold them. `seal` publishes the queue; the switch then writes what the record lacks.
        println!(
            "worktree: behind {behind_ref} (its queue holds {queued} commit(s) this worktree was not written with, adding {missing} \
             file(s) not here yet; not a deletion); run `prikk seal --allow-no-audit --ref {behind_ref}`, then \
             `prikk branch switch {behind_ref}`, to catch up"
        );
    } else if let Some(behind_ref) = &report.behind_ref {
        // 0.67.0 Series 3 C6 (F-2d-3): what the branch added is not here yet (not a deletion of yours), and what it deleted is still here;
        // each is counted and named as what it is. Before, a branch that only deleted files read "0 file(s) it added … not a deletion".
        let mut since = Vec::new();
        if missing > 0 {
            since.push(format!(
                "added {missing} file(s) that are not here yet, which is not a deletion of yours"
            ));
        }
        if !report.behind_deleted.is_empty() {
            since.push(format!(
                "deleted {} file(s) that are still here: {}",
                report.behind_deleted.len(),
                report.behind_deleted.join(", ")
            ));
        }
        let what = if since.is_empty() {
            "it changed since this worktree was last written from it".to_string()
        } else {
            format!(
                "since this worktree was last written from it, {behind_ref} {}",
                since.join(", and ")
            )
        };
        println!(
            "worktree: behind {behind_ref} ({what}); run `prikk branch switch <the current branch>` (`prikk status` names the \
             current branch) to catch up"
        );
    }
    // RFC 144 §4o.3: a declaration made and forgotten becomes permanent history at the next
    // commit, so it must be visible in the command whose job is what this commit will do.
    if report.declarations.is_empty() {
        println!("live rename declarations: 0");
    } else {
        println!("live rename declarations: {}", report.declarations.len());
        // RFC 147 §2f: each line says what the next commit will do with that declaration, and a
        // refused one carries commit's own message in the §2e `[refused: …]` style.
        for outcome in &report.declarations {
            let resolution = outcome.resolution.as_str();
            match outcome.resolution.refusal() {
                // `[refused: …]` alone, exactly as a refused change entry reads: the resolution
                // name is the word inside the bracket, and printing it twice says nothing more.
                Some(refusal) => println!(
                    "  {} -> {} [refused: {refusal}]",
                    outcome.old_path, outcome.new_path
                ),
                None => println!(
                    "  {} -> {} [{resolution}]{}",
                    outcome.old_path,
                    outcome.new_path,
                    rename_detail(&outcome.resolution)
                ),
            }
        }
        println!(
            "refused declarations: {}",
            report.refused_declaration_count()
        );
        println!(
            "note: each declaration above is authored into the next `prikk commit` as its \
             resolution says; a refused one names, in its own message, the commands that clear it \
             from the state the worktree is actually in"
        );
    }
    if let Some(other_ref) = &report.queued_elsewhere {
        println!(
            "note: the active WAL has queued (unsealed) patches for {other_ref}, not {} -- that \
             is real, committed work, not shown above; any \"untracked\" file here may be exactly \
             that work seen from this ref's own baseline, so do not delete based on this report \
             alone (see `prikk status`)",
            report.ref_name
        );
    }
    println!(
        "note: use `prikk commit -m <message>` to author node-addressed worktree changes; \
         text nodes use deterministic arbitrary-span EditText"
    );
}

/// `prikk worktree-status --format json` (RFC 144 §4o.3): `worktree-status-report-v1`, carrying
/// everything the prose form above does, plus the same live rename declarations as a
/// machine-branchable field rather than prose lines -- the reason this format exists at all.
/// Independent of `print_worktree_status`'s prose body above by design, the same way
/// `status.rs::print_status_json` is independent of `run_status`'s own prose (RFC 140).
pub(crate) fn print_worktree_status_json(
    layout: &RepositoryLayout,
    report: &WorktreeStatusReport,
    current_branch: Option<&str>,
) {
    let mut json = String::new();
    json.push_str("{\n");
    json.push_str("  \"schema_version\": \"worktree-status-report-v1\",\n");
    json.push_str(&format!(
        "  \"repository\": {},\n",
        escape_json_string(&layout.prikk_dir().display().to_string())
    ));
    json.push_str(&format!(
        "  \"ref\": {},\n",
        escape_json_string(&report.ref_name)
    ));
    push_current_branch_field(&mut json, current_branch);
    json.push_str(&format!("  \"tracked_files\": {},\n", report.tracked_files));
    json.push_str(&format!(
        "  \"unchanged_files\": {},\n",
        report.unchanged_files
    ));
    json.push_str(&format!("  \"clean\": {},\n", report.is_clean()));
    // RFC 147 §2e: additive within `worktree-status-report-v1`, on the `declarations` precedent --
    // a consumer reading the old field set reads this document unchanged.
    json.push_str(&format!(
        "  \"refused_count\": {},\n",
        report.refused_count()
    ));
    // RFC 147 §2f: additive, and counted separately from `refused_count` -- a declaration is not a
    // path, so a refused declaration can sit in a `clean` worktree.
    json.push_str(&format!(
        "  \"refused_declaration_count\": {},\n",
        report.refused_declaration_count()
    ));
    match &report.queued_elsewhere {
        Some(other_ref) => json.push_str(&format!(
            "  \"queued_elsewhere\": {},\n",
            escape_json_string(other_ref)
        )),
        None => json.push_str("  \"queued_elsewhere\": null,\n"),
    }
    // 0.56.0 step W2 (R2): additive within `worktree-status-report-v1`, on `queued_elsewhere`'s own
    // precedent -- `null` unless the record shows this worktree behind `ref`. `changes` itself is
    // left exactly as a live replay would report it (including any `Missing` entries this causes),
    // so a JSON consumer that wants the raw per-path facts keeps them; this field only adds context.
    match &report.behind_ref {
        Some(behind_ref) => json.push_str(&format!(
            "  \"behind_ref\": {},\n",
            escape_json_string(behind_ref)
        )),
        None => json.push_str("  \"behind_ref\": null,\n"),
    }
    json.push_str("  \"changes\": [");
    for (index, change) in report.changes.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"path\": ");
        json.push_str(&escape_json_string(&change.path));
        json.push_str(", \"kind\": ");
        json.push_str(&escape_json_string(change.kind.as_str()));
        json.push_str(", \"detail\": ");
        json.push_str(&escape_json_string(&change.detail));
        // RFC 147 §2e: `authoring` is always present so a consumer branches on a field rather than
        // on a field's absence; `refusal` is `null` unless there is one, since "no refusal" is not
        // an empty reason.
        match &change.refusal {
            Some(reason) => {
                json.push_str(", \"authoring\": \"refused\", \"refusal\": ");
                json.push_str(&escape_json_string(reason));
            }
            None => json.push_str(", \"authoring\": \"authored\", \"refusal\": null"),
        }
        json.push('}');
    }
    if !report.changes.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("],\n");
    // 0.70.0 Series 4c, 4.4: additive within `worktree-status-report-v1`, always written (empty when there is none): a `.prikk` below the root, which `commit` skips at any depth.
    json.push_str("  \"skipped\": [");
    for (index, path) in report.skipped_nested_repositories.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"path\": ");
        json.push_str(&escape_json_string(path));
        json.push_str(", \"kind\": \"nested-repository\", \"detail\": ");
        json.push_str(&escape_json_string(prikk_store::NESTED_REPOSITORY_SKIPPED));
        json.push('}');
    }
    if !report.skipped_nested_repositories.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("],\n");
    json.push_str("  \"declarations\": [");
    for (index, declaration) in report.declarations.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    ");
        push_declaration(&mut json, declaration);
    }
    if !report.declarations.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("]\n");
    json.push('}');
    println!("{json}");
}

/// RFC 151 §2.4: `"current_branch"` beside `"ref"`, additive within `worktree-status-report-v1` and
/// `log-report-v1`. `null` is a pointer the default could not resolve, never an omitted field.
pub(super) fn push_current_branch_field(json: &mut String, current_branch: Option<&str>) {
    match current_branch {
        Some(branch) => json.push_str(&format!(
            "  \"current_branch\": {},\n",
            escape_json_string(branch)
        )),
        None => json.push_str("  \"current_branch\": null,\n"),
    }
}

/// RFC 147 §2f: additive within `worktree-status-report-v1`. `resolution` is always present so a
/// consumer branches on a field rather than on a field's absence; `refusal` is `null` unless commit
/// refuses this declaration; `content_changed`/`mode_changed` say whether commit also authors an edit
/// or a mode change beside a `"rename"`, and are `null` for every other resolution **and** for a rename
/// whose destination is not a regular file (a symlink, FIFO or socket), which is never opened (RFC 147
/// §2h).
fn push_declaration(json: &mut String, outcome: &DeclarationOutcome) {
    json.push_str("{\"old_path\": ");
    json.push_str(&escape_json_string(&outcome.old_path));
    json.push_str(", \"new_path\": ");
    json.push_str(&escape_json_string(&outcome.new_path));
    json.push_str(", \"resolution\": ");
    json.push_str(&escape_json_string(outcome.resolution.as_str()));
    json.push_str(", \"refusal\": ");
    match outcome.resolution.refusal() {
        Some(refusal) => json.push_str(&escape_json_string(refusal)),
        None => json.push_str("null"),
    }
    match &outcome.resolution {
        DeclarationResolution::Rename {
            content_changed,
            mode_changed,
        } => {
            json.push_str(&format!(
                ", \"content_changed\": {}, \"mode_changed\": {}",
                json_optional_bool(*content_changed),
                json_optional_bool(*mode_changed)
            ));
        }
        _ => json.push_str(", \"content_changed\": null, \"mode_changed\": null"),
    }
    json.push('}');
}

fn json_optional_bool(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "true",
        Some(false) => "false",
        None => "null",
    }
}

/// What a `"rename"` line adds in prose: whether commit also authors an edit or a mode change.
fn rename_detail(resolution: &DeclarationResolution) -> String {
    match resolution {
        DeclarationResolution::Rename {
            content_changed,
            mode_changed,
        } => match (content_changed, mode_changed) {
            (Some(true), Some(true)) => " (content and mode also change)".to_string(),
            (Some(true), _) => " (content also changes)".to_string(),
            (_, Some(true)) => " (mode also changes)".to_string(),
            // Unchanged, or a destination that is not a regular file and so was never compared.
            _ => String::new(),
        },
        _ => String::new(),
    }
}

/// Print the positions of a ref (`log --positions`: what `log` listed before 0.73.0).
pub(crate) fn print_positions(
    layout: &RepositoryLayout,
    history: &RefPositions,
    current_branch: Option<&str>,
    operations: Option<&[Option<Vec<LogOperation>>]>,
    recognized: &BTreeMap<ObjectId, Vec<RecognizingClaim>>,
) {
    println!("history repository: {}", layout.prikk_dir().display());
    println!("ref: {}", history.ref_name);
    print_current_branch_line(layout, current_branch);
    if history.is_empty() {
        println!("history: <empty>");
        return;
    }
    for (index, entry) in history.entries.iter().enumerate() {
        println!("block {}", entry.block_id);
        println!("  ref-state: {}", entry.ref_state_id);
        println!("  update-seq: {}", entry.update_seq);
        println!("  kind: {:?}", entry.block_kind);
        println!("  rollback-block: {}", entry.is_rollback_block);
        println!("  parents: {}", entry.parent_count);
        println!("  patches: {}", entry.patch_count);
        println!("  rollback-patches: {}", entry.rollback_patch_count);
        println!(
            "  required-attestations: {}",
            entry.required_attestation_count
        );
        // RFC 123 §8: a patch with no message (schema 1/2/3, or a genuinely absent RFC 113
        // import) contributes no line here at all -- absence is the truth, not a placeholder.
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
        match entry.previous_ref_state_id {
            Some(previous) => println!("  previous-ref-state: {previous}"),
            None => println!("  previous-ref-state: <none>"),
        }
        // 0.60.0 J-2c: only with `--paths`, and only for a block that has one starting state.
        if let Some(Some(block_operations)) = operations.and_then(|all| all.get(index)) {
            for operation in block_operations {
                super::log_operations::print_operation(operation);
            }
        }
    }
}

/// `prikk log --format json` (RFC 146): `log-report-v1`, carrying every fact
/// [`print_positions`] does, mirroring `PositionEntry`'s own nesting rather than flattening it. The
/// `repository` field matches `status-report-v1`/`worktree-status-report-v1`'s own precedent
/// (`layout.prikk_dir().display()`), for the same reason: it is already crate-wide convention
/// (RFC 146 §5's own deliberate-choice question is answered by following it, not departing from
/// it for this one schema alone).
///
/// **`previous_ref_state_id: None` becomes `null`, never an error** (RFC 146 rule 2, the genesis
/// block's own case) — `patch_messages` mirrors `PositionEntry`'s own split from `patch_count`
/// rather than inventing a `null`-padded entry per unmessaged patch, which would require
/// enumerating every patch in the block (RFC 146 rule 2's "no new computation").
pub(crate) fn print_positions_json(
    layout: &RepositoryLayout,
    history: &RefPositions,
    current_branch: Option<&str>,
    operations: Option<&[Option<Vec<LogOperation>>]>,
    recognized: &BTreeMap<ObjectId, Vec<RecognizingClaim>>,
) {
    let mut json = String::new();
    json.push_str("{\n");
    json.push_str("  \"schema_version\": \"log-report-v1\",\n");
    json.push_str(&format!(
        "  \"repository\": {},\n",
        escape_json_string(&layout.prikk_dir().display().to_string())
    ));
    json.push_str(&format!(
        "  \"ref\": {},\n",
        escape_json_string(&history.ref_name)
    ));
    push_current_branch_field(&mut json, current_branch);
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
        push_history_entry(&mut json, entry, block_operations, claims);
    }
    if !history.entries.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("],\n");
    // 0.60.0 J-2c, additive within `log-report-v1`: true exactly when the ref's history holds more blocks than were listed.
    json.push_str(&format!("  \"truncated\": {}\n", history.truncated));
    json.push('}');
    println!("{json}");
}

/// `["a", "b"]` on one line, `[]` when empty.
pub(super) fn push_json_string_array(json: &mut String, items: impl Iterator<Item = String>) {
    json.push('[');
    for (index, item) in items.enumerate() {
        if index > 0 {
            json.push_str(", ");
        }
        json.push_str(&escape_json_string(&item));
    }
    json.push(']');
}

fn push_history_entry(
    json: &mut String,
    entry: &PositionEntry,
    operations: Option<&[LogOperation]>,
    recognized_by: &[RecognizingClaim],
) {
    json.push_str("{\n");
    json.push_str(&format!(
        "      \"block_id\": {},\n",
        escape_json_string(&entry.block_id.to_string())
    ));
    json.push_str(&format!(
        "      \"ref_state_id\": {},\n",
        escape_json_string(&entry.ref_state_id.to_string())
    ));
    json.push_str(&format!("      \"update_seq\": {},\n", entry.update_seq));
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
    // 0.57.0 step 3 (S2), additive within `log-report-v1`: the Block's own parents as stored (sorted by
    // object id: no "first parent" can be read from the order), and the MAINTAINER key ids its seal
    // records -- as recorded, never as trusted.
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
    json.push_str(&format!(
        "      \"required_attestation_count\": {},\n",
        entry.required_attestation_count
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
    // 0.60.0 J-2d, additive within `log-report-v1`: always written, `[]` when no held claim recognizes the block.
    json.push_str("      \"recognized_by\": ");
    json.push_str(&super::recognized_by::json_array(recognized_by));
    json.push_str(",\n");
    match entry.previous_ref_state_id {
        Some(previous) => json.push_str(&format!(
            "      \"previous_ref_state_id\": {}",
            escape_json_string(&previous.to_string())
        )),
        None => json.push_str("      \"previous_ref_state_id\": null"),
    }
    if let Some(operations) = operations {
        super::log_operations::push_operations(json, operations);
    }
    json.push_str("\n    }");
}

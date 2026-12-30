// RFC 121 §2.1: shadows the prelude's `println!`/`print!` -- see `crate::stdout`'s module doc.
use crate::stdout::println;
use prikk_store::{
    ActiveWalMetadataStatus, AuthorSignatureVerification, BlockStateStatus, NotReplayedReachedBy,
    ObjectItemStatus, RefFileStatus, RefItemStatus, RepairTailsReport, RepositoryLayout,
    StageStatus, Verdict, write_refusal_reason,
};

/// The warning for one unreferenced remnant (RFC 164 Rule E, in the canonical form RFC 165 R6
/// gave the blocking message). The role already names what kind of object is missing, so no
/// owner or missing-object type repeats it.
pub(crate) fn remnant_warning(
    owner_id: &impl std::fmt::Display,
    missing_role: &str,
    missing_id: &impl std::fmt::Display,
) -> String {
    format!(
        "warning: object {owner_id} references missing {missing_role} {missing_id} -- re-run the \
         import if you still have the bundle; otherwise it is harmless"
    )
}

/// `prikk doctor --repair-tails` (RFC 164 Rule C): one line per covered file, always -- clean or
/// repaired, so a run's own report names every file it read, never only the ones it changed.
///
/// 0.50.0 P2b, F1: `plan_only` decides the verb's tense. The same `RepairTailsReport` is printed by
/// both `--plan-only` (a preview, nothing written yet) and a real run (already done) -- before this,
/// both said "truncated", so a plan read as a claim that the file had already been cut, with the
/// correction ("plan only -- nothing written") arriving only afterward.
pub(crate) fn print_repair_tails_report(report: &RepairTailsReport, plan_only: bool) {
    for file in &report.files {
        if file.truncated_bytes == 0 {
            println!("{}: nothing to repair", file.label);
        } else if plan_only {
            println!(
                "{}: would truncate {} trailing byte(s)",
                file.label, file.truncated_bytes
            );
        } else {
            println!(
                "{}: truncated {} trailing byte(s)",
                file.label, file.truncated_bytes
            );
            if let Some(recovery) = &file.recovery {
                println!("  removed bytes saved to: {recovery}");
            }
        }
        super::print_cut_log_of_work_taken_back_note(file.label, file.truncated_bytes);
    }
}

/// Render a count sourced from one verification stage. `None` means that stage did not evaluate to
/// completion -- printed as `unknown`, never as `0`, since zero is itself a claim ("checked, found
/// none") this repository's verification does not get to make about a stage that did not finish
/// (DC-95 Stage 2 ruling: a partial count is not "this many verified").
fn format_count(count: Option<usize>) -> String {
    match count {
        Some(value) => value.to_string(),
        None => "unknown (stage did not evaluate)".to_string(),
    }
}

/// Escape a string for embedding in a JSON string literal, per RFC 8259 §7 (RFC 118 stage 5).
/// `prikk-cli` has no third-party dependencies (RFC 118 §10 prerequisite 4), so there is no
/// `serde_json` to lean on here -- this is the repository's first hand-rolled JSON emitter, and
/// this function is the one place a mistake would actually corrupt output. Handles the two
/// structural escapes (`"`, `\`), the three conventional short escapes (`\n`, `\r`, `\t`), and
/// every other C0 control character (U+0000-U+001F) as `\u00XX` -- the minimum RFC 118 stage 5
/// requires. `StageStatus::Failed`'s message is arbitrary text reaching this from `PrikkError` and
/// from filesystem paths, so this is proven against hostile input, not a happy path (this module's
/// own tests).
pub(crate) fn escape_json_string(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len() + 2);
    escaped.push('"');
    for character in input.chars() {
        match character {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            other if (other as u32) < 0x20 => {
                escaped.push_str(&format!("\\u{:04x}", other as u32));
            }
            other => escaped.push(other),
        }
    }
    escaped.push('"');
    escaped
}

/// 0.52.0 step 1 Part A, item 5: the bound a prose line gives an otherwise-unbounded string an
/// archive's own manifest carries (`tool_version`) -- a crafted archive can set it to anything, so
/// prose must never print it whole. The first [`DISPLAY_TRUNCATE_CHARS`] characters, with every C0
/// control character escaped the same way [`escape_json_string`] escapes one (so a crafted newline
/// or ANSI-escape-laden value cannot corrupt the terminal), then `"... (N bytes)"` naming the real
/// total -- only when truncation actually happened; a short value with no control characters prints
/// unchanged. `--format json` keeps the full, escaped value: `escape_json_string` already bounds
/// nothing, by design, since a JSON string's own structural escaping is what makes an arbitrary
/// length and arbitrary bytes safe to carry there.
const DISPLAY_TRUNCATE_CHARS: usize = 200;

pub(crate) fn display_bounded(input: &str) -> String {
    let mut escaped_prefix = String::new();
    let mut truncated = false;
    for (shown_chars, character) in input.chars().enumerate() {
        if shown_chars == DISPLAY_TRUNCATE_CHARS {
            truncated = true;
            break;
        }
        match character {
            '\n' => escaped_prefix.push_str("\\n"),
            '\r' => escaped_prefix.push_str("\\r"),
            '\t' => escaped_prefix.push_str("\\t"),
            other if (other as u32) < 0x20 => {
                escaped_prefix.push_str(&format!("\\u{:04x}", other as u32));
            }
            other => escaped_prefix.push(other),
        }
    }
    if truncated {
        format!("{escaped_prefix}... ({} bytes)", input.len())
    } else {
        escaped_prefix
    }
}

/// `prikk verify --format json` (RFC 118 stage 5): `verify-report-v1` -- named for the tool
/// (`verify`), the shape (`report`), and versioned like this repository's other machine-readable
/// schemas (`release-policy-boundary-v1` and its siblings), so a future breaking change to this
/// shape has somewhere to go without silently reinterpreting what an old consumer already parsed.
/// Not `verify-full-v1` or similar: this is deliberately a subset of `RepositoryVerification` (the
/// schema version name must not imply completeness the document does not have).
///
/// Emits exactly the schema version, the verdict (every currently-true blocking condition from
/// `verify_verdict::VERDICT_CONDITIONS` -- the same declaration the exit code reads, so they cannot
/// disagree), and one entry per [`prikk_store::VerificationStage::ALL`], **in `ALL` order**, keyed
/// by `label()` (an external interface as of RFC 118 stage 4/5 -- do not rename any). Counts and
/// item-level findings are deliberately out of v1 scope (RFC 118 stage 5 handoff §1).
///
/// **RFC 108 §D3.4, increment 3b: one exception, named and argued rather than silently added.**
/// That handoff's own escape hatch for exactly this shape ("if you believe one specific count is
/// required... name it and argue it -- do not add the set") is what licenses `active_sessions`
/// below: `report.active_session_count`, plus a fixed `verified_count` (currently always `1`,
/// `default` -- not yet a computed value, since nothing today verifies more than one). **This is
/// additive, not a `verify-report-v1` schema break**: it is a new top-level key, every existing key
/// keeps its exact prior meaning, and a consumer that does not know the key ignores it, same as any
/// forward-compatible JSON consumer already must. The CI-gate use case this schema exists for reads
/// `verdict.ok`/`verdict.failed_conditions`, unaffected by an added sibling key. Not bumped to a
/// hypothetical `v2`: this repository's schema-versioning convention (`release-policy-boundary-v1`
/// and siblings) reserves that for a change that reinterprets or removes something a v1 consumer
/// already parsed, which this is not.
///
/// Review fix (stage 5 review v1, condition 1): this walks [`prikk_store::VerificationStage::ALL`]
/// and looks up each stage's outcome, rather than walking `report.stage_outcomes` directly.
/// `stage_outcomes` is documented to always carry exactly one entry per `ALL` member, but that
/// guarantee lives in `verify_repository`'s own test suite (stage 4), not in this function's type
/// signature -- walking it directly would let the document silently carry fewer than fourteen
/// entries, in whatever order the pipeline happened to run, if that guarantee were ever violated
/// upstream. Walking `ALL` instead makes the document **structurally incapable** of that: a missing
/// outcome is a hard failure (`expect`) before anything is printed -- since `json` is fully built
/// before the single `println!` below, a violated invariant here means no document is emitted at
/// all, never a malformed or incomplete one. `emit valid JSON or do not emit` (handoff §3) extends
/// to `emit a complete document or do not emit`.
/// RFC 121 §5: `RepositoryVerification` missing an outcome for a declared stage is a broken
/// invariant in `verify_repository`, not in this emitter -- a reason to refuse emitting an
/// incomplete `verify-report-v1` document, not to abort the whole process. Returns `Err` instead
/// of panicking, since this runs on a user-reachable path (`prikk verify --format json`) and
/// external input must never panic, even indirectly through a library invariant this crate does
/// not control.
pub(crate) fn print_verify_report_json(
    report: &prikk_store::RepositoryVerification,
) -> std::result::Result<(), String> {
    println!("{}", verify_report_json(report)?);
    Ok(())
}

/// The `verify-report-v1` document, as text (`doctor --format json` embeds it whole).
pub(crate) fn verify_report_json(
    report: &prikk_store::RepositoryVerification,
) -> std::result::Result<String, String> {
    let conditions = crate::verify_verdict::all_true_conditions(report);
    let mut json = String::new();
    json.push_str("{\n");
    json.push_str("  \"schema_version\": \"verify-report-v1\",\n");
    json.push_str("  \"verdict\": {\n");
    json.push_str(&format!("    \"ok\": {},\n", conditions.is_empty()));
    json.push_str("    \"failed_conditions\": [");
    for (index, condition) in conditions.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n      {\"id\": ");
        json.push_str(&escape_json_string(condition.id));
        json.push_str(", \"message\": ");
        json.push_str(&escape_json_string(condition.message));
        json.push('}');
    }
    if !conditions.is_empty() {
        json.push_str("\n    ");
    }
    json.push_str("]\n  },\n");
    json.push_str(&format!(
        "  \"active_sessions\": {{\"count\": {}, \"verified_count\": 1}},\n",
        report.active_session_count
    ));
    json.push_str("  \"stages\": [");
    for (index, stage) in prikk_store::VerificationStage::ALL.iter().enumerate() {
        let outcome = report
            .stage_outcomes
            .iter()
            .find(|outcome| outcome.stage == *stage)
            .ok_or_else(|| {
                format!(
                    "RepositoryVerification is missing an outcome for stage {:?} \
                     (VerificationStage::ALL); this is a bug in verify_repository, not in the \
                     JSON emitter -- refusing to emit an incomplete verify-report-v1 document",
                    stage.label()
                )
            })?;
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"stage\": ");
        json.push_str(&escape_json_string(outcome.stage.label()));
        match &outcome.status {
            StageStatus::Evaluated => json.push_str(", \"status\": \"evaluated\"}"),
            StageStatus::Failed { message } => {
                json.push_str(", \"status\": \"failed\", \"message\": ");
                json.push_str(&escape_json_string(message));
                json.push('}');
            }
            StageStatus::NotEvaluated { blocked_by } => {
                json.push_str(", \"status\": \"not_evaluated\", \"blocked_by\": ");
                json.push_str(&escape_json_string(blocked_by.label()));
                json.push('}');
            }
            StageStatus::Halted { after } => {
                json.push_str(", \"status\": \"halted\", \"after\": ");
                json.push_str(&escape_json_string(after.label()));
                json.push('}');
            }
        }
    }
    if !prikk_store::VerificationStage::ALL.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("],\n");
    // 0.54.0 B1: a new field only -- `unreferenced_remnants` has no JSON field today either, and
    // backfilling that pre-existing gap is out of this change's own scope.
    json.push_str("  \"unreached_objects\": [");
    for (index, unreached) in report.unreached_objects.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"object_id\": ");
        json.push_str(&escape_json_string(&unreached.object_id.to_string()));
        json.push_str(", \"object_type\": ");
        json.push_str(&escape_json_string(&unreached.object_type.to_string()));
        json.push('}');
    }
    if !report.unreached_objects.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("],\n");
    // 0.71.0 Series 3c: additive. A block that does not replay and that nothing local reaches, a received ref or nothing (a note, not a failure).
    json.push_str("  \"not_replayed_notes\": [");
    for (index, note) in report.not_replayed_notes.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"object_id\": ");
        json.push_str(&escape_json_string(&note.object_id.to_string()));
        json.push_str(", \"object_type\": ");
        json.push_str(&escape_json_string(&note.object_type.to_string()));
        json.push_str(", \"reached_by\": ");
        json.push_str(&escape_json_string(note.reached_by.as_str()));
        json.push_str(", \"reason\": ");
        json.push_str(&escape_json_string(&note.reason));
        json.push('}');
    }
    if !report.not_replayed_notes.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("],\n");
    // 0.57.0 U3: additive. A format-6 or format-7 repository's stored patches that name a non-ASCII path (a warning, not a failure).
    json.push_str("  \"non_ascii_paths_in_old_format\": [");
    for (index, finding) in report.non_ascii_paths_in_old_format.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"patch_id\": ");
        json.push_str(&escape_json_string(&finding.patch_id.to_string()));
        json.push_str(", \"path\": ");
        json.push_str(&escape_json_string(&finding.path));
        json.push_str(&format!(
            ", \"repository_format\": {}}}",
            finding.repository_format
        ));
    }
    if !report.non_ascii_paths_in_old_format.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("],\n");
    // 0.57.0 U3b: additive. Sealed blocks whose paths collide under this version's collision rule (a warning, not a failure).
    json.push_str("  \"sealed_path_collisions\": [");
    for (index, collision) in report.sealed_path_collisions.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"block_id\": ");
        json.push_str(&escape_json_string(&collision.block_id.to_string()));
        json.push_str(", \"first_path\": ");
        json.push_str(&escape_json_string(&collision.first_path));
        json.push_str(", \"second_path\": ");
        json.push_str(&escape_json_string(&collision.second_path));
        json.push_str(&format!(", \"blocks\": {}}}", collision.blocks));
    }
    if !report.sealed_path_collisions.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("],\n");
    push_item_level_fields(&mut json, report);
    super::verify_additions::push_j2a_fields(&mut json, report);
    super::verify_additions::push_j2b_fields(&mut json, report);
    super::verify_additions::push_set_aside_fields(&mut json, report);
    json.push_str("\n}");
    Ok(json)
}

/// 0.57.0 step 3 (S3), additive within `verify-report-v1`: the item-level facts `verify`'s text has always
/// printed and this document used to leave out (stikk 023 §1.2, answered in 029 §2), each from the very
/// struct the text line is printed from. `ways_out` is not here: it is the JSON tier round's (0.59.0).
fn push_item_level_fields(json: &mut String, report: &prikk_store::RepositoryVerification) {
    // `object items: N scanned, M failed` and one line per failed object.
    let failed: Vec<_> = report
        .object_outcomes
        .iter()
        .filter_map(|outcome| match &outcome.status {
            ObjectItemStatus::Failed {
                message,
                kind,
                object_id,
                ..
            } => Some((outcome, message, kind, object_id)),
            _ => None,
        })
        .collect();
    json.push_str(&format!(
        "  \"object_items\": {{\"scanned\": {}, \"failed\": {}}},\n",
        report.object_outcomes.len(),
        failed.len()
    ));
    json.push_str("  \"failed_objects\": [");
    for (index, (outcome, message, kind, object_id)) in failed.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"object_type\": ");
        json.push_str(&escape_json_string(&outcome.object_type.to_string()));
        json.push_str(", \"object_id\": ");
        match object_id {
            Some(id) => json.push_str(&escape_json_string(&id.to_string())),
            None => json.push_str("null"),
        }
        json.push_str(", \"locator\": ");
        json.push_str(&escape_json_string(&outcome.path.display().to_string()));
        json.push_str(", \"class\": ");
        json.push_str(&escape_json_string(match kind {
            prikk_error::DecodeFailureKind::Corrupt => "corrupt",
            prikk_error::DecodeFailureKind::OutsideVersionRule => "outside-version-rule",
            _ => "unclassified",
        }));
        json.push_str(", \"message\": ");
        json.push_str(&escape_json_string(message));
        json.push('}');
    }
    if !failed.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("],\n");

    // `unverifiable author signatures: K`.
    let unverifiable_author = report
        .object_outcomes
        .iter()
        .filter(|outcome| match &outcome.status {
            ObjectItemStatus::Evaluated(verification)
            | ObjectItemStatus::Unindexed(verification) => matches!(
                verification.author_verification,
                Some(AuthorSignatureVerification::Unverifiable { .. })
            ),
            ObjectItemStatus::Failed { .. } => false,
        })
        .count();
    json.push_str(&format!(
        "  \"unverifiable_author_signatures\": {unverifiable_author},\n"
    ));

    // Every reached Block's seal: the recorded sealers (the function `log`'s `sealed_by` is built from),
    // the one adopted key whose signature verified (`trusted_by`, which is what the text's `sealed
    // blocks:` counts), and each signature's own outcome beside -- never inside -- `sealed_by`.
    json.push_str("  \"block_seals\": [");
    for (index, sealers) in report.block_sealers.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"block_id\": ");
        json.push_str(&escape_json_string(&sealers.block_id.to_string()));
        json.push_str(", \"sealed_by\": [");
        for (key_index, key_id) in sealers.sealed_by.iter().enumerate() {
            if key_index > 0 {
                json.push_str(", ");
            }
            json.push_str(&escape_json_string(key_id));
        }
        json.push_str("], \"trusted_by\": ");
        // `block_seals` holds a Block once, its latest record (a superseding record replaces the earlier).
        match report
            .block_seals
            .iter()
            .find(|seal| seal.block_id == sealers.block_id)
        {
            Some(seal) => json.push_str(&escape_json_string(&seal.sealed_by_key_id)),
            None => json.push_str("null"),
        }
        json.push_str(", \"sealed_by_signatures\": [");
        for (signature_index, (key_id, outcome)) in sealers.signatures.iter().enumerate() {
            if signature_index > 0 {
                json.push_str(", ");
            }
            json.push_str("{\"key_id\": ");
            json.push_str(&escape_json_string(key_id));
            json.push_str(", \"outcome\": ");
            json.push_str(&escape_json_string(outcome.as_str()));
            json.push('}');
        }
        json.push_str("]}");
    }
    if !report.block_sealers.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("],\n");

    // `publication-trust [code]: message` lines, typed: one entry per signature that did not count (or
    // one `unsigned` entry for an object with none), `null` object fields for an issue about no object.
    json.push_str("  \"publication_trust_issues\": [");
    let mut first = true;
    for issue in &report.publication_trust_issues {
        let rows: Vec<(String, String, String, String)> = match &issue.subject {
            Some(subject) => subject
                .findings
                .iter()
                .map(|finding| {
                    (
                        escape_json_string(&subject.object_type.to_string()),
                        escape_json_string(&subject.object_id.to_string()),
                        finding
                            .key_id
                            .as_deref()
                            .map_or_else(|| "null".to_string(), escape_json_string),
                        escape_json_string(finding.outcome),
                    )
                })
                .collect(),
            None => vec![(
                "null".to_string(),
                "null".to_string(),
                "null".to_string(),
                "null".to_string(),
            )],
        };
        for (object_type, object_id, key_id, outcome) in rows {
            if !first {
                json.push(',');
            }
            first = false;
            // 0.60.0 J-2a: `message` (additive; the array keeps its meaning: every item blocks).
            json.push_str(&format!(
                "\n    {{\"code\": {}, \"object_type\": {object_type}, \"object_id\": {object_id}, \"key_id\": {key_id}, \"outcome\": {outcome}, \"message\": {}}}",
                escape_json_string(issue.code),
                escape_json_string(&issue.message)
            ));
        }
    }
    if !first {
        json.push_str("\n  ");
    }
    json.push(']');
}

/// Print verification results.
pub(crate) fn print_verify_report(
    layout: &RepositoryLayout,
    report: &prikk_store::RepositoryVerification,
) {
    println!("verified repository: {}", layout.prikk_dir().display());
    // RFC 108 §D3.4, increment 3b: named, not silent -- this report's own claims below are about
    // sealed history, and an active session's unsealed WAL is not sealed history by definition.
    // Printed before the stage list so a reader cannot reach "verification stages: N" and believe
    // that N already accounts for every active session on disk.
    println!(
        "active sessions: {} total, 1 covered by sealed-history verification (default only, by \
         construction -- see `prikk doctor` for the rest)",
        report.active_session_count
    );
    // DC-95 Stage 2 Level 1: the reader consults stage outcomes first, counts and findings second --
    // a `Failed`/`NotEvaluated` stage's own counts below read `unknown`, not `0`, for the same reason.
    println!("verification stages: {}", report.stage_outcomes.len());
    for outcome in &report.stage_outcomes {
        match &outcome.status {
            StageStatus::Evaluated => {
                // 0.59.0 RS2e: a stage that is `evaluated` but did not classify what it reads says why (text only; the status stays `evaluated`).
                match report
                    .stage_notes
                    .iter()
                    .find(|(stage, _)| *stage == outcome.stage)
                {
                    Some((_, note)) => println!("stage {}: evaluated ({note})", outcome.stage),
                    None => println!("stage {}: evaluated", outcome.stage),
                }
            }
            StageStatus::Failed { message } => {
                println!("stage {}: failed: {message}", outcome.stage);
            }
            StageStatus::NotEvaluated { blocked_by } => {
                println!(
                    "stage {}: not evaluated (blocked by stage {blocked_by})",
                    outcome.stage
                );
            }
            StageStatus::Halted { after } => {
                println!(
                    "stage {}: not evaluated (walk halted after stage {after} failed, --stop-on-first-error)",
                    outcome.stage
                );
            }
        }
    }
    // DC-95 Stage 2 Level 2: item outcomes are printed as a count plus only the non-clean entries --
    // unlike the twelve stages above, there can be thousands of objects, so every `Evaluated` entry
    // is not printed individually.
    let failed_objects: Vec<_> = report
        .object_outcomes
        .iter()
        .filter(|outcome| matches!(outcome.status, ObjectItemStatus::Failed { .. }))
        .collect();
    println!(
        "object items: {} scanned, {} failed",
        report.object_outcomes.len(),
        failed_objects.len()
    );
    for outcome in failed_objects {
        if let ObjectItemStatus::Failed { message, .. } = &outcome.status {
            println!(
                "object {} ({}): failed: {message}",
                outcome.path.display(),
                outcome.object_type
            );
        }
    }
    // DC-53 Stage 1: an unverifiable AUTHOR signature is not a failure (D3's second row) -- verify
    // still passes -- but must be visible, not silent, so it is counted here. Count only, no
    // per-object enumeration: unlike a failed object (rare, the reason the precedent above prints
    // one line each), an unrecorded key is the default state of every patch authored before this
    // increment -- on an existing repository that is the count of patches, not a short list of
    // outliers, and printing one identical line per patch would bury the informative count line
    // rather than surface it (DC-53 Stage 1 implementation review v2).
    let unverifiable_author_patch_count = report
        .object_outcomes
        .iter()
        .filter(|outcome| match &outcome.status {
            ObjectItemStatus::Evaluated(verification)
            | ObjectItemStatus::Unindexed(verification) => {
                matches!(
                    verification.author_verification,
                    Some(AuthorSignatureVerification::Unverifiable { .. })
                )
            }
            ObjectItemStatus::Failed { .. } => false,
        })
        .count();
    println!("unverifiable author signatures: {unverifiable_author_patch_count}");
    let incomplete_blocks: Vec<_> = report
        .block_state_outcomes
        .iter()
        .filter(|outcome| outcome.status.is_failure())
        .collect();
    println!(
        "block state items: {} checked, {} incomplete",
        report.block_state_outcomes.len(),
        incomplete_blocks.len()
    );
    // 0.57.0 U4: a block nothing reaches whose state this version cannot read is a warning, not an incomplete item.
    for outcome in &report.block_state_outcomes {
        if let BlockStateStatus::UnreachedOutsideVersionRule { message } = &outcome.status {
            println!(
                "warning: block {}: state root not verified: {message}; nothing reaches this block, so this is not a failure",
                outcome.block_id
            );
        }
    }
    for outcome in incomplete_blocks {
        match &outcome.status {
            BlockStateStatus::Verified
            | BlockStateStatus::UnreachedOutsideVersionRule { .. }
            | BlockStateStatus::NotReplayed { .. } => {}
            BlockStateStatus::Failed { message, .. } => {
                println!("block {}: state-root failed: {message}", outcome.block_id);
            }
            BlockStateStatus::NotEvaluated { blocked_by } => {
                println!(
                    "block {}: state root not evaluated (blocked by block {blocked_by})",
                    outcome.block_id
                );
            }
        }
    }
    let failed_ref_files: Vec<_> = report
        .pointer_outcomes
        .iter()
        .chain(&report.log_outcomes)
        .filter(|outcome| matches!(outcome.status, RefFileStatus::Failed { .. }))
        .collect();
    println!(
        "ref files: {} scanned, {} failed",
        report.pointer_outcomes.len() + report.log_outcomes.len(),
        failed_ref_files.len()
    );
    for outcome in failed_ref_files {
        if let RefFileStatus::Failed { message } = &outcome.status {
            println!("ref file {}: failed: {message}", outcome.path.display());
        }
    }
    let failed_refs: Vec<_> = report
        .ref_item_outcomes
        .iter()
        .filter(|outcome| matches!(outcome.status, RefItemStatus::Failed { .. }))
        .collect();
    println!(
        "ref items: {} scanned, {} failed",
        report.ref_item_outcomes.len(),
        failed_refs.len()
    );
    for outcome in failed_refs {
        if let RefItemStatus::Failed { message } = &outcome.status {
            println!("ref {}: failed: {message}", outcome.ref_name);
        }
    }
    println!("checked objects: {}", format_count(report.checked_objects));
    println!("checked blocks: {}", format_count(report.checked_blocks));
    println!(
        "checked rollback blocks: {}",
        format_count(report.checked_rollback_blocks)
    );
    println!(
        "checked sealed rollback patches: {}",
        format_count(report.checked_sealed_rollback_patches)
    );
    println!(
        "checked WAL records: {}",
        format_count(report.checked_wal_records)
    );
    println!(
        "persisted WAL patches: {}",
        format_count(report.persisted_wal_patches)
    );
    println!("checked refs: {}", format_count(report.checked_refs));
    println!(
        "checked ref-log records: {}",
        format_count(report.checked_ref_log_records)
    );
    // 0.58.0 R: an information finding (a publication still in flight) is printed below and is not an issue to count.
    println!(
        "ref publication issues: {}",
        report
            .ref_publication_issues
            .iter()
            .filter(|issue| !issue.is_information())
            .count()
    );
    for issue in &report.ref_publication_issues {
        println!("ref-publication [{}]: {}", issue.code, issue.message);
    }
    println!(
        "signature envelope warnings: {}",
        report.signature_envelope_issues.len()
    );
    for issue in &report.signature_envelope_issues {
        println!(
            "signature-envelope [{}] {}: {}",
            issue.code, issue.source, issue.message
        );
    }
    println!(
        "checked rollback draft WAL records: {}",
        format_count(report.checked_rollback_draft_records)
    );
    println!(
        "checked publication trust records: {}",
        format_count(report.checked_publication_trust_records)
    );
    println!(
        "publication trust issues: {}",
        report.publication_trust_issues.len()
    );
    for issue in &report.publication_trust_issues {
        println!("publication-trust [{}]: {}", issue.code, issue.message);
    }
    super::verify_additions::print_received_unadopted(report);
    super::verify_additions::print_set_aside(report);
    println!("sealed blocks: {}", report.block_seals.len());
    for seal in &report.block_seals {
        println!("sealed-block {}: {}", seal.block_id, seal.sealed_by_key_id);
    }
    // 0.61.0 Series 1 part 4: the temporary files of an atomic replace, one `warning:` line each and nothing at zero; the retired `object temp warnings: N` line
    // (a class nothing has written since format 3) is gone.
    super::print_stale_temp_warnings(&report.temp_files);
    // RFC 162 rule 2: an object a queued patch's own operations reference but cannot be read.
    println!("connectivity issues: {}", report.connectivity_issues.len());
    for issue in &report.connectivity_issues {
        println!(
            "connectivity: {} {} cannot be read ({}), referenced by {}",
            issue.object_type, issue.object_id, issue.problem, issue.referencing_work
        );
    }
    // RFC 160 F3 Addendum 1, superseded by RFC 162 rule 2 / Addendum 1 fix 2: an unparseable frame is
    // a warning, not a failure -- but while connectivity above reports a missing or unreadable object
    // of this same container's type, the frame is not called harmless: it may be holding exactly that
    // object.
    println!(
        "interrupted appends: {}",
        report.object_interrupted_appends.len()
    );
    // RFC 164 Addendum 1 (N7): one line per persisted object type, always -- a tail alone is a
    // warning, never failing `verify`; there is no automated repair for it (Rule B only, per the
    // review's ruling), so no repair command is named the way the other tail lines name one.
    for status in &report.object_container_tails {
        println!(
            "trailing partial {} container bytes: {}",
            status.object_type, status.trailing_partial_bytes
        );
        if status.trailing_partial_bytes != 0 {
            println!(
                "warning: {} container has an incomplete tail ({} byte(s)); no automated repair -- \
                 connectivity separately reports whether anything still needs the object it may hold",
                status.object_type, status.trailing_partial_bytes
            );
        }
    }
    // RFC 164 Rule E: a stored object's own dangling reference, when the object making it is not
    // itself reachable from committed state -- a harmless remnant, never failing `verify`.
    println!(
        "unreferenced remnants: {}",
        report.unreferenced_remnants.len()
    );
    for remnant in &report.unreferenced_remnants {
        println!(
            "{}",
            remnant_warning(
                &remnant.owner_object_id,
                &remnant.missing_role,
                &remnant.missing_object_id
            )
        );
    }
    // 0.54.0 B1 (RFC 164 Rule E, applied to the object itself): a stored Block or RefState that
    // nothing in committed state reaches never has its publication trust checked -- a harmless,
    // non-blocking warning, never failing `verify`. The bytes stay; no command removes them.
    // Part 1b: terse, like `unreferenced remnants` above -- the explanation lives on the
    // per-object warning line below, which already carries it.
    // 0.57.0 U3: one warning, never a failure, when a format-6 or format-7 repository holds a non-ASCII path (the 0.55.0 hole).
    if let Some(first) = report.non_ascii_paths_in_old_format.first() {
        println!(
            "warning: {}",
            first.warning(report.non_ascii_paths_in_old_format.len())
        );
    }
    // A block that does not replay and that nothing local reaches: a note (exit 0). The way out is named only where a received ref reaches it.
    for note in &report.not_replayed_notes {
        match note.reached_by {
            NotReplayedReachedBy::Received => println!(
                "note: received history {} {} does not replay: {}; it is not trusted, and no local ref, tag, queued work or retirement point reaches it, so this is not a failure. \
                 While its ref is held, `prikk cat --ref remotes/<ref> --path <file>` and `prikk extract --ref remotes/<ref> <dir>` still read it; `prikk received remove remotes/<ref>` forgets the ref \
                 (this note stays, as the objects do), and `prikk archive export` then leaves them out",
                note.object_type, note.object_id, note.reason
            ),
            _ => println!(
                "note: {} {} does not replay: {}; no ref, tag, queued work or retirement point reaches it, so this is not a failure. \
                 It stays in the store as every unreached object does, `prikk archive export` leaves it out, and the moment something local reaches it, `prikk verify` fails",
                note.object_type, note.object_id, note.reason
            ),
        }
    }
    // 0.57.0 U3b: a sealed block whose paths collide under this version's rule is valid history -- a warning (one per distinct
    // pair), never a failure.
    for collision in &report.sealed_path_collisions {
        println!("warning: {}", collision.warning());
    }
    // 0.59.0 RS2e: beside a writer that holds the active lock, a Block or a RefState that nothing reaches is that writer's, not a leftover: the count and
    // the per-object warnings are withheld, and the in-flight finding (printed with the other ref publication findings) says what is happening.
    if !report.unreached_withheld {
        println!("unreached objects: {}", report.unreached_objects.len());
    }
    // A Block or RefState is published under a seal, whose trust was therefore not checked: one warning each. A Patch or a Blob
    // never is (a blob `prikk uncommit` leaves behind is one), so those are one count line, not a warning (0.57.0 S5d).
    for unreached in report.unreached_objects.iter().filter(|object| {
        !report.unreached_withheld && !prikk_store::UnreachedContent::counts(object.object_type)
    }) {
        println!(
            "warning: {} {} is reached by nothing in this repository -- its publication trust was not checked; the bytes stay, and \
             no command removes them",
            unreached.object_type, unreached.object_id
        );
    }
    if let Some(content) = prikk_store::UnreachedContent::of(&report.unreached_objects) {
        println!("{}", content.sentence());
    }
    for append in &report.object_interrupted_appends {
        let possibly_missing: Vec<_> = report
            .connectivity_issues
            .iter()
            .filter(|issue| issue.object_type == append.object_type)
            .collect();
        if possibly_missing.is_empty() {
            println!(
                "warning: interrupted append in {:?} at {}: {}; connectivity finds nothing that \
                 still needs it, so it is a harmless remnant, not damage",
                append.object_type,
                append.path.display(),
                append.message
            );
        } else {
            let missing_ids: Vec<String> = possibly_missing
                .iter()
                .map(|issue| issue.object_id.to_string())
                .collect();
            println!(
                "warning: interrupted append in {:?} at {}: {}; connectivity reports {} missing \
                 {:?} object(s) ({}) that this frame may hold -- not a harmless remnant until repaired",
                append.object_type,
                append.path.display(),
                append.message,
                possibly_missing.len(),
                append.object_type,
                missing_ids.join(", ")
            );
        }
    }
    println!(
        "trailing partial WAL bytes: {}",
        format_count(report.trailing_partial_wal_bytes)
    );
    // 0.51.0 step 1 Part B item 1 (020's grade, superseding 0.50.0 step 1 A6 item 1): an acknowledged
    // damaged record is not a tail at all, so `trailing_partial_wal_bytes`/`has_trailing_partial_wal`
    // already exclude it (`verify.rs`) -- no separate suppression needed here. The finding below
    // names the command that actually resolves it, `--discard-damaged-commits`.
    if report.has_trailing_partial_wal() {
        println!("warning: active WAL contains an incomplete trailing record");
    }
    println!(
        "trailing partial object index bytes: {}",
        format_count(report.trailing_partial_object_index_bytes)
    );
    if report
        .trailing_partial_object_index_bytes
        .is_some_and(|n| n != 0)
    {
        println!("warning: object index contains an incomplete trailing record");
    }
    if report.object_index_interior_damage == Some(true) {
        println!("warning: object index has an interior record that failed to decode");
    }
    println!(
        "trailing partial pointer index bytes: {}",
        format_count(report.trailing_partial_pointer_index_bytes)
    );
    if report
        .trailing_partial_pointer_index_bytes
        .is_some_and(|n| n != 0)
    {
        println!("warning: ref pointer index contains an incomplete trailing record");
    }
    // RFC 164 Rule B: one line per Rule-A file, always -- a tail alone is a warning (never fails
    // `verify`); interior damage is a failure, naming its own offset (the message this file's own
    // decode already produced, e.g. "... checksum mismatch at byte offset N").
    for status in &report.appended_file_tails {
        // 0.61.0 Series 2 part 4: **`verify` prints nothing about the trust chain while it is whole** (RFC 172 §3A: a line that decides nothing is noise, and consumers
        // parse `verify`'s text): its row speaks only for a torn tail or damage, as the two findings do.
        // 0.63.0 Series 2b: and the chain's anchor (the list a row of the chain's family must be on; 2's first cut printed `trailing partial trust anchor bytes: 0` on every clean
        // format-10 repository, which the chain's and the witness's rows never do).
        if (status.label == "trust chain"
            || status.label == "trust witness"
            || status.label == "trust anchor"
            || status.label == "unaccepted log")
            && status.trailing_partial_bytes == 0
            && status.interior_damage.is_none()
        {
            continue;
        }
        println!(
            "trailing partial {} bytes: {}",
            status.label, status.trailing_partial_bytes
        );
        if status.trailing_partial_bytes != 0 {
            // Part 7: beside a stopped ref publication the repair of tails refuses, so it is not named: the publication's own line comes first, and finishing it
            // removes these bytes.
            if status.label == "ref log"
                && report
                    .ref_publication_issues
                    .iter()
                    .any(|issue| issue.blocking)
            {
                println!(
                    "warning: {} has an incomplete tail at byte offset {} ({} byte(s)); the ref \
                     publication issue above comes first, and finishing a publication removes these bytes",
                    status.label, status.tail_offset, status.trailing_partial_bytes
                );
            } else {
                println!(
                    "warning: {} has an incomplete tail at byte offset {} ({} byte(s)); run `prikk \
                     doctor --repair-tails`",
                    status.label, status.tail_offset, status.trailing_partial_bytes
                );
            }
        }
        if let Some(message) = &status.interior_damage {
            println!("{}: failed: {message}", status.label);
        }
    }
    // 0.50.0 step 1 Part E2: content deduced a compacting container's live slot because its
    // generation log named none -- a warning, never a failure, naming the way to end it.
    // Handoff 165 Q2: for the received index and the trust policy container, that compaction now
    // saves the other slot and the generation log first, so the line says so.
    for note in &report.generation_log_deductions {
        if note.compact_flag == "--pointer-index" {
            // Q2b (H1 ruling item 2): `compact --pointer-index` refuses in this state now.
            println!(
                "warning: {}'s generation log names no live slot; slot {} was deduced from the \
                 entries ({}); run `prikk doctor --rebuild-pointer-index --plan-only`, then \
                 `prikk doctor --rebuild-pointer-index` -- `prikk compact --pointer-index` \
                 refuses in this state",
                note.container_label, note.deduced_slot, note.reason
            );
        } else {
            println!(
                "warning: {}'s generation log names no live slot; slot {} was deduced from the \
                 entries ({}); run `prikk compact {}` to record it -- this run saves the other \
                 slot, and the generation log, first",
                note.container_label, note.deduced_slot, note.reason, note.compact_flag
            );
        }
    }
    // 0.51.0 step 1 Part B item 4 (021's grade): a compaction cut short left a torn tail on its own
    // retired slot -- not at risk (the live slot and the generation log are both sound), but
    // otherwise invisible until the next compaction silently overwrites it.
    for note in &report.retired_slot_tails {
        println!(
            "warning: {}'s retired slot has an incomplete tail at byte offset {} ({} byte(s)) \
             left by a compaction that was cut short; no action is required, the next `prikk \
             compact {}` overwrites this slot",
            note.container_label, note.tail_offset, note.trailing_partial_bytes, note.compact_flag
        );
    }
    match &report.active_wal_metadata_status {
        Some(status) => print_active_wal_metadata_status(status),
        None => println!("active WAL metadata: unknown (stage did not evaluate)"),
    }
    match &report.commit_witness_verdict {
        Some(verdict) => print_commit_witness_verdict(verdict),
        None => println!("acknowledged commits: unknown (stage did not evaluate)"),
    }
    // RFC 166 D4 (row 10): only printed when the check actually ran (the witness read `Healthy`).
    if let Some(agrees) = report.commit_witness_running_hash_agrees {
        if agrees {
            println!("acknowledged commits history: agrees");
        } else {
            println!("acknowledged commits history: disagrees");
            // 0.50.0 step 1, A6 item 2 (019 §5.6, row 10 J): the old text named no copy and said
            // nothing about the record this check itself already read as sound. Row 10 only ever
            // fires on top of a `Healthy` D3 verdict (`witness.rs::verify_running_hash`'s own doc):
            // the *last* acknowledged record's own frame hash still matches the witness, sequence
            // `last_seq` here -- it is some *earlier* record in the chain that was substituted after
            // the fact, which is why `last_seq`'s own soundness proves nothing about the sequence
            // leading up to it. No repair rewrites a history that may have been tampered with; the
            // way out is a copy of this repository's own `.prikk/` directory from a backup taken
            // before the substitution, never a repair of the copy on disk now.
            let last_seq = match &report.commit_witness_verdict {
                Some(Verdict::Healthy { last_seq }) => Some(*last_seq),
                _ => None,
            };
            let last_seq_clause = last_seq
                .map(|seq| format!(" (sequence {seq}, whose own bytes are still sound)"))
                .unwrap_or_default();
            println!(
                "error: a record before the last acknowledged one{last_seq_clause} does not \
                 match the queued commit you were told had succeeded; this is not a crash shape, \
                 and no repair rewrites history that may have been tampered with -- the way out \
                 is a copy of this repository's own `.prikk/` directory from a backup taken \
                 before the substitution, never a repair of the copy on disk now"
            );
        }
    }
    println!(
        "commit-index divergences: {} that `commit` would trust, {} it reads again",
        report.commit_index_divergences.len(),
        report.commit_index_stale_entries.len()
    );
    for divergence in &report.commit_index_divergences {
        println!(
            "commit-index [divergence] {}: recorded {} but worktree content hashes to {}",
            divergence.path, divergence.recorded_hash, divergence.actual_hash
        );
    }
    println!(
        "lifecycle-cache divergences: {}",
        report.lifecycle_cache_divergences.len()
    );
    for divergence in &report.lifecycle_cache_divergences {
        println!(
            "lifecycle-cache [divergence] block {}: {}",
            divergence.baseline_block_id, divergence.detail
        );
    }
    println!(
        "merge-baseline divergences: {}",
        report.merge_baseline_divergences.len()
    );
    for divergence in &report.merge_baseline_divergences {
        println!(
            "merge-baseline [divergence] block {}: recorded baseline {} is not a common ancestor \
             of mainline parent {} and secondary parent {}",
            divergence.block_id,
            divergence.recorded_baseline,
            divergence.mainline_parent_id,
            divergence.secondary_parent_id
        );
    }
    println!(
        "active WAL ordering issues: {}",
        report.active_wal_ordering_issues.len()
    );
    for issue in &report.active_wal_ordering_issues {
        println!(
            "active-wal-ordering [violation] record {} has sequence {} not greater than \
             preceding sequence {}",
            issue.index, issue.seq, issue.previous_seq
        );
    }
    // 0.57.0 step 1e: the way out of every kind of finding above that `verify` fails on, one line each,
    // in the words `doctor` recommends for the same finding (`prikk_store::WayOut::sentence`, the one
    // function both readers call). A finding with no command says so and names the sound-copy sequence.
    for (finding, way_out) in prikk_store::ways_out(report) {
        println!("way out [{finding}]: {}", way_out.sentence());
    }
    super::verify_additions::print_anchor_not_read_warning(report);
    super::verify_additions::print_commit_index_stale_entry_warnings(report);
    // RFC 151 §2.1, 0.50.0 step 1 A4: a warning, never a failure -- the same recommendation
    // `doctor`'s own `PRIKK-DOCTOR-CURRENT-BRANCH` issue gives, so the two reports never disagree
    // about what to do next. 0.50.0 P3c: "run branch switch" is wrong when the pointer index
    // itself is what is broken -- decided by the same direct, independent check
    // `container_interior_damage` already made, never by matching this issue's own text.
    if let Some(issue) = &report.current_branch_issue {
        if report.container_interior_damage.pointer_index.is_some()
            || report
                .container_generation_ambiguity
                .pointer_index
                .is_some()
        {
            println!("warning: current-branch pointer could not be resolved: {issue}");
        } else if let (Ok(Some(closed)), Some(way)) = (
            prikk_store::closed_current_branch(layout),
            prikk_store::current_branch_way_out(layout, prikk_store::WayOutReader::Report),
        ) {
            // 0.67.0 fix round 1 F1: a closed current branch resolves -- every command reads it -- so the line does not say it could not be resolved.
            println!("warning: the current branch {closed} is closed: {way}");
        } else {
            println!(
                "warning: current-branch pointer could not be resolved: {}",
                prikk_store::with_current_branch_way_out(
                    layout,
                    issue,
                    prikk_store::WayOutReader::Report
                )
            );
        }
    } else if report.current_branch_absent {
        // Part D1: true of every repository initialized before RFC 151 -- a normal, unaffected
        // state (the pointer resolves to `heads/main`, the unborn default, the same as a healthy
        // repository whose file correctly names it). Informational, not a warning: nothing here is
        // unusable or alarming, only unset.
        println!("current-branch: not set; commands without `--ref` use heads/main");
    }
}

fn print_active_wal_metadata_status(status: &ActiveWalMetadataStatus) {
    match status {
        ActiveWalMetadataStatus::MissingForEmptyWal => {
            println!("active WAL metadata: absent for empty WAL");
        }
        ActiveWalMetadataStatus::ValidForEmptyWal { ref_name } => {
            println!("active WAL metadata: stale local metadata for empty WAL ({ref_name})");
            println!(
                "note: active WAL ref metadata exists but the active WAL is empty; the next `prikk commit` replaces it"
            );
        }
        ActiveWalMetadataStatus::InvalidForEmptyWal { reason } => {
            println!("active WAL metadata: malformed local metadata for empty WAL ({reason})");
            println!(
                "note: active WAL ref metadata exists but the active WAL is empty; the next `prikk commit` replaces it"
            );
        }
        ActiveWalMetadataStatus::ValidForNonEmptyWal { ref_name } => {
            println!("active WAL metadata: valid for {ref_name}");
        }
        ActiveWalMetadataStatus::MissingForNonEmptyWal => {
            println!("active WAL metadata: missing for non-empty WAL");
            println!("error: active WAL contains records but has no ref metadata");
        }
        ActiveWalMetadataStatus::InvalidForNonEmptyWal { reason } => {
            println!("active WAL metadata: malformed for non-empty WAL ({reason})");
            println!("error: active WAL contains records but has malformed ref metadata");
        }
    }
}

/// RFC 166 §5's own ten rows, 1-9 here (row 10 is D4's, layered on separately). **Rows 4, 5, 6, 7
/// and 9's own `error:` line is [`prikk_store::write_refusal_reason`]'s own text, verbatim** -- the
/// one source `commit`/`rollback-draft`/`seal` also refuse with (round 2 §0), never a second,
/// independently worded copy that could drift from it.
fn print_commit_witness_verdict(verdict: &Verdict) {
    match verdict {
        Verdict::NoWitness { .. } => {
            // 0.50.0 step 1, A6 item 3 (019 §5.11): by design (RFC 166 §9), this line reads
            // identically whether no witness was ever written (a session from before 0.49.0) or one
            // was removed afterward -- the two are not told apart, on purpose, and never worse than
            // 0.48.0 either way (classification.rs's own C2). The parenthetical only names which
            // rule is in force, so a reader does not mistake silence for "nothing to check."
            // 0.67.0 Series 3 C7 (F-2d-5): the line says what is true of this session, whatever release wrote it.
            println!("acknowledged commits: none recorded (this session has no commit witness)");
        }
        Verdict::Healthy { last_seq } => {
            println!("acknowledged commits: confirmed through sequence {last_seq}");
        }
        Verdict::Pending {
            witnessed_seq,
            last_seq,
        } => {
            println!(
                "acknowledged commits: pending (confirmed through {}, WAL sound through \
                 {last_seq})",
                witnessed_seq.map_or_else(|| "nothing yet".to_string(), |seq| seq.to_string())
            );
            println!("note: the next commit updates this");
        }
        Verdict::CrashTail { .. } => {
            println!(
                "acknowledged commits: agree with the sound prefix; the trailing bytes are an \
                 unacknowledged crash tail"
            );
        }
        Verdict::AcknowledgedDamage { witnessed_seq } => {
            println!("acknowledged commits: sequence {witnessed_seq} is damaged");
        }
        Verdict::AcknowledgedLoss { witnessed_seq } => {
            println!(
                "acknowledged commits: sequence {witnessed_seq} is no longer present in the WAL"
            );
        }
        Verdict::SubstitutedRecord { witnessed_seq, .. } => {
            println!(
                "acknowledged commits: sequence {witnessed_seq} does not match the queued \
                 commit you were told had succeeded"
            );
        }
        Verdict::UnknownWithDamagedWitness => {
            println!(
                "acknowledged commits: unreadable, and the WAL has an unexplained tail that \
                 cannot be classified"
            );
        }
        Verdict::WitnessDamaged => {
            println!("acknowledged commits: unreadable");
            println!(
                "warning: this session's own acknowledgment history is unreadable; run `prikk \
                 doctor --repair-tails` to rebuild it"
            );
        }
        Verdict::OwnershipMissing => {
            println!("acknowledged commits: no durable owner can be confirmed for this session");
        }
    }
    if let Some(reason) = write_refusal_reason(verdict, None) {
        println!("error: {reason}");
    }
}

#[cfg(test)]
mod tests;

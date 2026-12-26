//! JSON output for `bundle import --format json` (0.56.0 step 3b, design review v2 ruling A4):
//! `bundle-import-report-v1` carries every field the plain-text form already printed (3a and
//! earlier), additively, plus `pointer_updated` (3a, not yet carried to JSON before this round).
//! The text form itself is unchanged by this round -- see `run_import` in `crate::bundle`.

use prikk_store::BundleImportReport;

use crate::stdout::println;

use super::verification::escape_json_string;

pub(crate) fn print_bundle_import_json(report: &BundleImportReport) {
    let mut json = String::new();
    json.push_str("{\n");
    json.push_str("  \"schema_version\": \"bundle-import-report-v1\",\n");
    json.push_str("  \"ref_name\": ");
    json.push_str(&escape_json_string(&report.ref_name));
    json.push_str(",\n  \"ref_state_id\": ");
    json.push_str(&escape_json_string(&report.ref_state_id.to_string()));
    json.push_str(",\n  \"object_count\": ");
    json.push_str(&report.object_count.to_string());
    json.push_str(",\n  \"ref_log_record_count\": ");
    json.push_str(&report.ref_log_record_count.to_string());
    json.push_str(",\n  \"written_object_count\": ");
    json.push_str(&report.written_object_count.to_string());
    json.push_str(",\n  \"merged_object_count\": ");
    json.push_str(&report.merged_object_count.to_string());

    // Same four-field shape `archive import`'s own `prepo-import-report-v1` already uses for the
    // identical `DroppedSignature` type (`print_import_report_json` in `crate::archive`) -- kept
    // consistent across the two sibling schemas rather than inventing a second shape.
    json.push_str(",\n  \"dropped_signatures\": [");
    for (index, dropped) in report.dropped_signatures.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"object_type\": ");
        json.push_str(&escape_json_string(&dropped.object_type.to_string()));
        json.push_str(", \"object_id\": ");
        json.push_str(&escape_json_string(&dropped.object_id.to_string()));
        json.push_str(", \"key_id\": ");
        json.push_str(&escape_json_string(&dropped.key_id));
        json.push_str(", \"reason\": ");
        json.push_str(&escape_json_string(dropped.reason.describe_for_json()));
        json.push('}');
    }
    if !report.dropped_signatures.is_empty() {
        json.push_str("\n  ");
    }
    json.push(']');

    json.push_str(",\n  \"recorded_author_key_count\": ");
    json.push_str(&report.recorded_author_key_count.to_string());

    // 0.56.0 step 3a's own fields, carried to JSON for the first time this round -- the same
    // "class"/"ref_state_chain" names `bundle-preview-v1` already shipped (A4: "the pending
    // membership" note doesn't apply here, but the naming carries over verbatim for consistency
    // between the two sibling schemas).
    json.push_str(",\n  \"class\": ");
    json.push_str(&escape_json_string(report.class.as_str()));
    json.push_str(",\n  \"ref_state_chain\": ");
    match report.ref_state_chain {
        Some(chain) => json.push_str(&escape_json_string(chain.as_str())),
        None => json.push_str("null"),
    }
    json.push_str(",\n  \"pointer_updated\": ");
    json.push_str(if report.pointer_updated {
        "true"
    } else {
        "false"
    });

    // 0.57.0 S1b: additive, the same names and meanings `archive import --adopt` carries per landing (`landed_as`, `adopted`,
    // `remote_reason`) and for the current-branch materialization (`materialized_*`).
    json.push_str(",\n  \"landed_as\": ");
    json.push_str(&escape_json_string(&report.landed_as));
    json.push_str(",\n  \"adopted\": ");
    json.push_str(if report.adopted { "true" } else { "false" });
    json.push_str(",\n  \"advanced_states\": ");
    json.push_str(&report.advanced_states.to_string());
    json.push_str(",\n  \"published_with\": ");
    match report.published_with {
        Some(how) => json.push_str(&escape_json_string(how.as_str())),
        None => json.push_str("null"),
    }
    for (name, value) in [
        ("removed_received_pointer", report.removed_received_pointer),
        ("kept_received_pointer", report.kept_received_pointer),
    ] {
        json.push_str(&format!(",\n  \"{name}\": "));
        match value {
            Some(id) => json.push_str(&escape_json_string(&id.to_string())),
            None => json.push_str("null"),
        }
    }
    // 0.71.0 Series 4c (rule J), added: the block the branch moved to, the block it held (which the first holds), and the sender's tip RefState; `null` when the branch did not move so.
    for (name, value) in [
        (
            "moved_to_block",
            report
                .meeting
                .as_ref()
                .map(|meeting| meeting.moved_to_block),
        ),
        (
            "held_block",
            report.meeting.as_ref().map(|meeting| meeting.held_block),
        ),
        (
            "sender_ref_state",
            report
                .meeting
                .as_ref()
                .map(|meeting| meeting.sender_ref_state),
        ),
    ] {
        json.push_str(&format!(",\n  \"{name}\": "));
        match value {
            Some(id) => json.push_str(&escape_json_string(&id.to_string())),
            None => json.push_str("null"),
        }
    }
    json.push_str(",\n  \"remote_reason\": ");
    match &report.adopt_reason {
        Some(reason) => json.push_str(&escape_json_string(reason)),
        None => json.push_str("null"),
    }
    if let Some(materialized) = &report.materialization {
        crate::warn_anchor_fallbacks(materialized.anchor_fallback.iter());
        crate::say_removed_temporaries(materialized.removed_temporaries);
    }
    json.push_str(",\n  \"materialized_into_worktree\": ");
    json.push_str(if report.materialization.is_some() {
        "true"
    } else {
        "false"
    });
    for (name, value) in [
        (
            "materialized_written_files",
            report.materialization.as_ref().map(|m| m.written_files),
        ),
        (
            "materialized_unchanged_files",
            report.materialization.as_ref().map(|m| m.unchanged_files),
        ),
        (
            "materialized_deleted_files",
            report.materialization.as_ref().map(|m| m.deleted_files),
        ),
    ] {
        json.push_str(&format!(",\n  \"{name}\": {}", value.unwrap_or(0)));
    }
    json.push_str("\n}");
    println!("{json}");
}

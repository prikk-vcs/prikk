//! `prikk doctor --format json` (0.60.0 J-3b; RFC 174 §4.3, Amendment 2 §1 and §3): `doctor-report-v1`.
//!
//! * `verify`: **a whole `verify-report-v1`** (N: `null` when `doctor` did not run verification);
//! * `issues[]`: `{code, severity, message, recommendation, repair}`: `severity` is closed (`info`, `warning`, `error`); `code` is **open with no exception**;
//!   `repair` is the typed repair decided where the recommendation is written ([`prikk_store::Advice`]), never read from `recommendation`'s words (N: `null` for
//!   advice that types no action);
//! * `summary`: `{errors, warnings, info, total}`, counts that add up.
//!
//! **Plain `doctor` only:** the output of `doctor --repair-…` itself stays text.
//!
//! This module also holds `doctor`'s text printers (`print_doctor_report`, `print_active_session_repairs`), moved here from `verification` in J-4 to keep that file under
//! the size limit.

use prikk_store::{
    ActiveSessionRepairOutcome, ActiveSessionRepairStatus, DoctorReport, DoctorSeverity,
    RepositoryLayout,
};

use super::verification::{escape_json_string, print_verify_report, verify_report_json};
use crate::stdout::println;

/// Print the document.
pub(crate) fn print_doctor_report_json(report: &DoctorReport) -> std::result::Result<(), String> {
    let mut json = String::new();
    json.push_str("{\n  \"schema_version\": \"doctor-report-v1\",\n");
    json.push_str("  \"healthy\": ");
    json.push_str(if report.is_healthy() { "true" } else { "false" });
    json.push_str(",\n  \"verify\": ");
    match &report.verification {
        Some(verification) => json.push_str(&verify_report_json(verification)?),
        None => json.push_str("null"),
    }
    json.push_str(",\n  \"issues\": [");
    for (index, issue) in report.issues.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"code\": ");
        json.push_str(&escape_json_string(issue.code));
        json.push_str(", \"severity\": ");
        json.push_str(&escape_json_string(issue.severity.as_str()));
        json.push_str(", \"message\": ");
        json.push_str(&escape_json_string(&issue.message));
        json.push_str(", \"recommendation\": ");
        json.push_str(&escape_json_string(&issue.recommendation));
        json.push_str(", \"repair\": ");
        match &issue.repair {
            Some(repair) => super::verify_additions::push_repair(&mut json, repair),
            None => json.push_str("null"),
        }
        json.push('}');
    }
    if !report.issues.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("],\n");
    json.push_str(&format!(
        "  \"summary\": {{\"errors\": {}, \"warnings\": {}, \"info\": {}, \"total\": {}}}\n}}",
        report.count_by_severity(DoctorSeverity::Error),
        report.count_by_severity(DoctorSeverity::Warning),
        report.count_by_severity(DoctorSeverity::Info),
        report.issues.len()
    ));
    println!("{json}");
    Ok(())
}

/// Print each active session's own repair outcome (RFC 108 increment 3d review v1 §1's condition):
/// `repair_repository`'s `active_repairs` used to reach only the returned struct, never the
/// operator -- a skipped active session's own reason (already a good, specific message; see each
/// `DoctorIssue`'s own text) was silently discarded, and a wholly-skipped repair still printed
/// `default`'s own scalar summary and exited `0`. Named per active session, in
/// `RepositoryLayout::active_session_names`'s own sorted order (unchanged from `active_repairs`
/// itself), so an operator sees exactly which active sessions were repaired and which were not,
/// and why, in one place.
pub(crate) fn print_active_session_repairs(active_repairs: &[ActiveSessionRepairOutcome]) {
    for outcome in active_repairs {
        match &outcome.status {
            ActiveSessionRepairStatus::Repaired(wal_repair) => {
                println!(
                    "active session {:?}: repaired (truncated {} byte(s), preserved {} \
                     record(s))",
                    outcome.active_session,
                    wal_repair.truncated_bytes,
                    wal_repair.preserved_records
                );
                // DC-66 criterion 5, extended per-active: "N records preserved" does not identify
                // them for N > 1, for any one active session either.
                for patch_id in &wal_repair.preserved_patch_ids {
                    println!("  preserved queued patch {patch_id}");
                }
                // RFC 160 F3 Addendum 1: every byte a repair removes is kept.
                if let Some(recovery) = &wal_repair.recovery {
                    println!(
                        "  the {} removed byte(s) are saved, exactly, in {recovery} (`prikk doctor --recovery-list` reads them back)",
                        wal_repair.truncated_bytes,
                    );
                }
                // RFC 163 §4 (N6): a removed acknowledged commit is never silent. A true crash-torn
                // append can never produce a complete record shape (its last frame is short by
                // construction), so this line appears only when what was removed includes one or
                // more records whose own claimed length was fully present -- a record the WAL's own
                // shape says was completely written, damaged afterward, not interrupted mid-write.
                if wal_repair.complete_records_removed > 0 {
                    println!(
                        "  the {} removed byte(s) include {} complete record(s) -- a write the WAL's own shape says finished, not one a crash interrupted; the bytes are kept in the recovery file above",
                        wal_repair.truncated_bytes, wal_repair.complete_records_removed
                    );
                }
            }
            ActiveSessionRepairStatus::Skipped { reason } => {
                println!(
                    "active session {:?}: skipped -- {reason}",
                    outcome.active_session
                );
            }
        }
    }
}

/// Print doctor results.
pub(crate) fn print_doctor_report(layout: &RepositoryLayout, report: &prikk_store::DoctorReport) {
    if let Some(verification) = &report.verification {
        print_verify_report(layout, verification);
    }
    for issue in &report.issues {
        println!(
            "{} [{}]: {}",
            issue.severity.as_str(),
            issue.code,
            issue.message
        );
        println!("  recommendation: {}", issue.recommendation);
    }
    println!(
        "issue summary: errors={}, warnings={}, info={}",
        report.count_by_severity(DoctorSeverity::Error),
        report.count_by_severity(DoctorSeverity::Warning),
        report.count_by_severity(DoctorSeverity::Info)
    );
}

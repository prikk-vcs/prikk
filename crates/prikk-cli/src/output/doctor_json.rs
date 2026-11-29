//! `prikk doctor --format json` (0.60.0 J-3b; RFC 174 §4.3, Amendment 2 §1 and §3): `doctor-report-v1`.
//!
//! * `verify`: **a whole `verify-report-v1`** (N: `null` when `doctor` did not run verification);
//! * `issues[]`: `{code, severity, message, recommendation, repair}`: `severity` is closed (`info`, `warning`, `error`); `code` is **open with no exception**;
//!   `repair` is the typed repair decided where the recommendation is written ([`prikk_store::Advice`]), never read from `recommendation`'s words (N: `null` for
//!   advice that types no action);
//! * `summary`: `{errors, warnings, info, total}`, counts that add up.
//!
//! **Plain `doctor` only:** the output of `doctor --repair-…` itself stays text.

use prikk_store::{DoctorReport, DoctorSeverity};

use super::verification::{escape_json_string, verify_report_json};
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

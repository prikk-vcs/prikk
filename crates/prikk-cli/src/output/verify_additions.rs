//! `verify --format json`'s J-2a additions (0.60.0; RFC 174 §4.1), written beside `verification.rs` (which is at its size limit).

use super::verification::escape_json_string;

/// 0.60.0 J-2a (RFC 174 §4.1), additive within `verify-report-v1`, every field always written: the ref publication findings (an in-flight publication
/// is `blocking: false` and does not fail the verdict), the way out of each finding with its typed repair, the warning counts, the containers that end in
/// a trailing partial record, and whether the text withholds the unreached list. **No severity: `blocking` and `verdict.ok` are `verify`'s decisions.**
pub(super) fn push_j2a_fields(json: &mut String, report: &prikk_store::RepositoryVerification) {
    json.push_str(",\n  \"ref_publication_issues\": [");
    for (index, issue) in report.ref_publication_issues.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"code\": ");
        json.push_str(&escape_json_string(issue.code));
        json.push_str(", \"ref_name\": ");
        match &issue.ref_name {
            Some(name) => json.push_str(&escape_json_string(name)),
            None => json.push_str("null"),
        }
        json.push_str(", \"message\": ");
        json.push_str(&escape_json_string(&issue.message));
        json.push_str(&format!(", \"blocking\": {}}}", issue.blocking));
    }
    if !report.ref_publication_issues.is_empty() {
        json.push_str("\n  ");
    }
    json.push(']');

    json.push_str(",\n  \"ways_out\": [");
    for (index, (_finding, way_out)) in prikk_store::ways_out(report).iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        let repair = way_out.repair();
        json.push_str("\n    {\"kind\": ");
        json.push_str(&escape_json_string(way_out.kind_id()));
        json.push_str(", \"message\": ");
        json.push_str(&escape_json_string(&way_out.sentence()));
        json.push_str(", \"repair\": {\"action\": ");
        json.push_str(&escape_json_string(repair.action.as_str()));
        json.push_str(", \"argv\": [");
        for (arg_index, arg) in repair.argv.iter().enumerate() {
            if arg_index > 0 {
                json.push_str(", ");
            }
            json.push_str(&escape_json_string(arg));
        }
        json.push_str(&format!("], \"plan_first\": {}}}}}", repair.plan_first));
    }
    if !prikk_store::ways_out(report).is_empty() {
        json.push_str("\n  ");
    }
    json.push(']');

    json.push_str(",\n  \"warning_counts\": {");
    for (index, (kind, count)) in report.warning_counts().iter().enumerate() {
        if index > 0 {
            json.push_str(", ");
        }
        json.push_str(&format!("{}: {count}", escape_json_string(kind)));
    }
    json.push('}');

    json.push_str(",\n  \"trailing_partial_bytes\": [");
    for (index, (container, bytes)) in report.trailing_partial_containers().iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str(&format!(
            "\n    {{\"container\": {}, \"bytes\": {bytes}}}",
            escape_json_string(container)
        ));
    }
    if !report.trailing_partial_containers().is_empty() {
        json.push_str("\n  ");
    }
    json.push(']');

    json.push_str(&format!(
        ",\n  \"unreached_withheld\": {}",
        report.unreached_withheld
    ));
}

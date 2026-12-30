//! `verify --format json`'s J-2a additions (0.60.0; RFC 174 §4.1), written beside `verification.rs` (which is at its size limit).

use super::verification::escape_json_string;
use crate::stdout::println;

/// 0.64.0: the text lines of `commit_index_stale_entries`, one per entry (`warning_counts.commit_index_stale_entries`).
pub(super) fn print_commit_index_stale_entry_warnings(
    report: &prikk_store::RepositoryVerification,
) {
    for entry in &report.commit_index_stale_entries {
        println!(
            "warning: commit-index entry for {} records content hash {}, but the file's content hashes to {}; `commit` does not rely on it and reads the file again: {}",
            entry.path,
            entry.recorded_hash,
            entry.actual_hash,
            prikk_store::COMMIT_INDEX_DIVERGENCE_ADVICE
        );
    }
}

/// 0.63.0: the text line of `anchor_not_read` (`warning_counts.anchor_not_read`).
pub(super) fn print_anchor_not_read_warning(report: &prikk_store::RepositoryVerification) {
    if report.anchor_not_read {
        println!(
            "warning: this format-9 repository holds the trust chain's anchor (.prikk/anchor/trust.container), which format 9 holds the chain to and never adds to: run \
             `prikk format upgrade`, which moves the repository to format 10, whose writers keep the anchor"
        );
    }
}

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
        json.push_str("\n    {\"kind\": ");
        json.push_str(&escape_json_string(way_out.kind_id()));
        json.push_str(", \"message\": ");
        json.push_str(&escape_json_string(&way_out.sentence()));
        json.push_str(", \"repair\": ");
        push_repair(json, &way_out.repair());
        json.push('}');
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

    // 0.61.0 Series 1 part 4: the temporary files of an atomic replace, always written. `stale` are the ones whose writer is judged gone; `unjudgeable` carry the reason.
    json.push_str(",\n  \"temp_files\": {\"stale\": [");
    for (index, file) in report.temp_files.stale.iter().enumerate() {
        if index > 0 {
            json.push_str(", ");
        }
        json.push_str(&format!(
            "{{\"path\": {}, \"pid\": {}}}",
            escape_json_string(&format!(".prikk/{}", file.relative)),
            file.pid
        ));
    }
    json.push_str("], \"unjudgeable\": [");
    for (index, file) in report.temp_files.unjudgeable.iter().enumerate() {
        if index > 0 {
            json.push_str(", ");
        }
        json.push_str(&format!(
            "{{\"path\": {}, \"pid\": {}, \"reason\": {}}}",
            escape_json_string(&format!(".prikk/{}", file.relative)),
            file.pid,
            file.unjudgeable
                .map_or_else(|| "null".to_string(), |why| escape_json_string(why.id()))
        ));
    }
    json.push_str("]}");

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

/// 0.60.0 J-2b (RFC 172 §3D), additive within `verify-report-v1`, always written: received history signed by a key this repository has not adopted --
/// information, never in `publication_trust_issues`, never a failure. One row per object and signing key; no repair, no argv (adopting a key is the
/// owner's act, never an argv).
pub(super) fn push_j2b_fields(json: &mut String, report: &prikk_store::RepositoryVerification) {
    json.push_str(",\n  \"received_unadopted\": [");
    for (index, item) in report.received_unadopted.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"code\": ");
        json.push_str(&escape_json_string(item.code));
        json.push_str(", \"object_type\": ");
        json.push_str(&escape_json_string(&item.object_type.to_string()));
        json.push_str(", \"object_id\": ");
        json.push_str(&escape_json_string(&item.object_id.to_string()));
        json.push_str(", \"key_id\": ");
        json.push_str(&escape_json_string(&item.key_id));
        json.push_str(", \"message\": ");
        json.push_str(&escape_json_string(&item.message));
        json.push('}');
    }
    if !report.received_unadopted.is_empty() {
        json.push_str("\n  ");
    }
    json.push(']');
}

/// The text form of what [`push_j2b_fields`] writes (0.60.0 J-2b; RFC 172 §3D): received history this repository has not adopted a key for -- information, not an
/// issue. **Printed only when there is some**: a repository with none reads the text it always read (a count line that is always there would be one more line, and
/// one more write, for every `verify` and every `doctor`).
pub(super) fn print_received_unadopted(report: &prikk_store::RepositoryVerification) {
    if report.received_unadopted.is_empty() {
        return;
    }
    println!(
        "received history signed by unadopted keys: {}",
        report.received_unadopted.len()
    );
    for item in &report.received_unadopted {
        println!("received-unadopted [{}]: {}", item.code, item.message);
    }
}

/// 0.66.0, additive within `verify-report-v1`, always written: records only closed branches reach, signed by a key that does not count --
/// a note, never in `publication_trust_issues`, never a failure. One row per record and signing key.
pub(super) fn push_set_aside_fields(
    json: &mut String,
    report: &prikk_store::RepositoryVerification,
) {
    json.push_str(",\n  \"closed_branch_set_aside\": [");
    for (index, item) in report.closed_branch_set_aside.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"code\": ");
        json.push_str(&escape_json_string(item.code));
        json.push_str(", \"object_type\": ");
        json.push_str(&escape_json_string(&item.object_type.to_string()));
        json.push_str(", \"object_id\": ");
        json.push_str(&escape_json_string(&item.object_id.to_string()));
        json.push_str(", \"key_id\": ");
        json.push_str(&escape_json_string(&item.key_id));
        json.push_str(", \"ref_name\": ");
        json.push_str(&escape_json_string(&item.ref_name));
        json.push_str(", \"message\": ");
        json.push_str(&escape_json_string(&item.message));
        json.push('}');
    }
    if !report.closed_branch_set_aside.is_empty() {
        json.push_str("\n  ");
    }
    json.push(']');
}

/// The text form, printed only when there is some, as [`print_received_unadopted`] is.
pub(super) fn print_set_aside(report: &prikk_store::RepositoryVerification) {
    if report.closed_branch_set_aside.is_empty() {
        return;
    }
    println!(
        "records set aside on closed branches: {}",
        report.closed_branch_set_aside.len()
    );
    for item in &report.closed_branch_set_aside {
        println!("set-aside [{}]: {}", item.code, item.message);
    }
}

/// A typed repair as a JSON object: `{"action", "argv", "plan_first"}` (`ways_out[].repair` and `doctor`'s `issues[].repair` are this one shape).
pub(super) fn push_repair(json: &mut String, repair: &prikk_store::WayOutRepair) {
    json.push_str("{\"action\": ");
    json.push_str(&escape_json_string(repair.action.as_str()));
    json.push_str(", \"argv\": [");
    for (arg_index, arg) in repair.argv.iter().enumerate() {
        if arg_index > 0 {
            json.push_str(", ");
        }
        json.push_str(&escape_json_string(arg));
    }
    json.push_str(&format!("], \"plan_first\": {}}}", repair.plan_first));
}

/// 0.73.0: the warning of an incomplete tail in an object container. Where connectivity reports no missing object of the type, it is the end of a stopped command's write and there is nothing to
/// repair: the way on is to run that command again. Where it does, the tail may hold the missing object, and the connectivity finding is what is read.
pub(super) fn print_object_container_tail_warning(
    report: &prikk_store::RepositoryVerification,
    status: &prikk_store::ObjectContainerTailStatus,
) {
    if status.trailing_partial_bytes == 0 {
        return;
    }
    let nothing_missing = !report
        .connectivity_issues
        .iter()
        .any(|issue| issue.object_type == status.object_type);
    println!(
        "warning: {} container has an incomplete tail ({} byte(s)); {}",
        status.object_type,
        status.trailing_partial_bytes,
        if nothing_missing {
            "nothing to repair: it is the end of a command that was stopped while it wrote, and nothing needed is missing; run the stopped command again"
        } else {
            "no automated repair -- connectivity reports an object of this kind that is missing, which this tail may hold"
        }
    );
}

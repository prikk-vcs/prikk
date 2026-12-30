//! JSON output for `bundle preview --format json` (RFC 144 §4m): what a bundle would do to a
//! repository, machine-branchable per §4m.4 -- *applies cleanly*, *applies with conflicts*, *does
//! not connect* are a field here, never prose to parse or an exit code to infer from.

use prikk_store::{BundlePreviewConflict, BundlePreviewReport};

use crate::stdout::println;

use super::verification::escape_json_string;

/// §4m.4's own honesty limit, stated in the output itself, not only in the docs: the effects compare
/// files, so a move the delivery records (`prikk mv` authors one) previews as a delete plus a create,
/// and this says so rather than let a reader take the pair for two unrelated changes, or the absence
/// of a move for proof there was none. (0.67.0 Series 3 D: it said "until rename authoring lands".)
const RENAME_HONESTY_NOTE: &str = "the effects compare files, so a moved path shows here as a delete \
     plus a create; a delete+create pair may be a move the delivery records";

pub(crate) fn print_bundle_preview_json(report: &BundlePreviewReport) {
    let mut json = String::new();
    json.push_str("{\n");
    json.push_str("  \"schema_version\": \"bundle-preview-v1\",\n");
    json.push_str("  \"bundle_ref\": ");
    json.push_str(&escape_json_string(&report.bundle_ref_name));
    json.push_str(",\n  \"local_ref\": ");
    json.push_str(&escape_json_string(&report.local_ref_name));
    json.push_str(",\n  \"connectivity\": ");
    json.push_str(&escape_json_string(report.connectivity.as_str()));
    // 0.56.0 step 3a (A2): additive -- "connectivity" above keeps its existing five values
    // unchanged (planeter already reads it); "class" carries the finer six-value split.
    json.push_str(",\n  \"class\": ");
    json.push_str(&escape_json_string(report.class.as_str()));
    json.push_str(",\n  \"ref_state_chain\": ");
    match report.ref_state_chain {
        Some(chain) => json.push_str(&escape_json_string(chain.as_str())),
        None => json.push_str("null"),
    }
    // 0.56.0 step 3c2 (R3): additive, and named so it cannot be confused with "class"/
    // "ref_state_chain" above -- those answer the `--ref` comparison asked for inspection;
    // these answer what `bundle import` of this exact delivery would actually do, against the
    // received pointer at `remotes/<bundle_ref>`, which may be a different name entirely.
    json.push_str(",\n  \"import_class\": ");
    json.push_str(&escape_json_string(report.import_class.as_str()));
    json.push_str(",\n  \"import_ref_state_chain\": ");
    match report.import_ref_state_chain {
        Some(chain) => json.push_str(&escape_json_string(chain.as_str())),
        None => json.push_str("null"),
    }

    // 0.57.0 step 1b2: additive. Every refusal `bundle import` of this exact delivery would raise
    // without flags, in the import's own order (the class refusal, then the signature refusal);
    // `[]` when it would admit the delivery. Each entry comes from the import's own function.
    json.push_str(",\n  \"import_refusals\": [");
    for (index, refusal) in report.import_refusals.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"id\": ");
        json.push_str(&escape_json_string(refusal.id));
        json.push_str(", \"message\": ");
        json.push_str(&escape_json_string(&refusal.message));
        json.push_str(", \"object_type\": ");
        match &refusal.object_type {
            Some(object_type) => json.push_str(&escape_json_string(&object_type.to_string())),
            None => json.push_str("null"),
        }
        json.push_str(", \"object_id\": ");
        match &refusal.object_id {
            Some(object_id) => json.push_str(&escape_json_string(&object_id.to_string())),
            None => json.push_str("null"),
        }
        json.push('}');
    }
    if !report.import_refusals.is_empty() {
        json.push_str("\n  ");
    }
    json.push(']');
    // 0.58.0 B′b: additive. Where `bundle import --adopt` of this exact delivery would land it; `null` without `--adopt`, and when a
    // refusal above stops the adoption.
    json.push_str(",\n  \"import_adoption\": ");
    match &report.import_adoption {
        Some(adoption) => {
            json.push_str("{\"adopted\": ");
            json.push_str(if adoption.adopted { "true" } else { "false" });
            json.push_str(", \"landed_as\": ");
            json.push_str(&escape_json_string(&adoption.landed_as));
            json.push_str(", \"reason\": ");
            match &adoption.reason {
                Some(reason) => json.push_str(&escape_json_string(reason)),
                None => json.push_str("null"),
            }
            json.push_str(", \"advanced_states\": ");
            json.push_str(&adoption.advanced_states.to_string());
            json.push_str(", \"published_with\": ");
            match adoption.published_with {
                Some(how) => json.push_str(&escape_json_string(how.as_str())),
                None => json.push_str("null"),
            }
            // 0.71.0 Series 4c (rule J), added: where the import would move the branch by one state of its own; `null` otherwise.
            for (name, value) in [
                (
                    "moved_to_block",
                    adoption
                        .meeting
                        .as_ref()
                        .map(|meeting| meeting.moved_to_block),
                ),
                (
                    "held_block",
                    adoption.meeting.as_ref().map(|meeting| meeting.held_block),
                ),
                (
                    "sender_ref_state",
                    adoption
                        .meeting
                        .as_ref()
                        .map(|meeting| meeting.sender_ref_state),
                ),
            ] {
                json.push_str(&format!(", \"{name}\": "));
                match value {
                    Some(id) => json.push_str(&escape_json_string(&id.to_string())),
                    None => json.push_str("null"),
                }
            }
            // 0.73.0, added: the patches the import would bring that are under an AUTHOR key this repository retired, per key id; `[]` where none.
            json.push_str(", \"retired_author_work\": [");
            for (index, (key_id, count)) in adoption.retired_author_work.iter().enumerate() {
                if index > 0 {
                    json.push_str(", ");
                }
                json.push_str(&format!(
                    "{{\"key_id\": {}, \"patches\": {count}}}",
                    escape_json_string(key_id)
                ));
            }
            json.push(']');
            json.push('}');
        }
        None => json.push_str("null"),
    }

    json.push_str(",\n  \"conflict\": ");
    match &report.conflict {
        Some(conflict) => json.push_str(&escape_json_string(conflict.as_str())),
        None => json.push_str("null"),
    }
    json.push_str(",\n  \"conflict_detail\": ");
    match &report.conflict {
        Some(BundlePreviewConflict::Conflict { detail }) => {
            json.push_str(&escape_json_string(detail));
        }
        Some(BundlePreviewConflict::Undetermined { reason }) => {
            json.push_str(&escape_json_string(reason));
        }
        _ => json.push_str("null"),
    }

    json.push_str(",\n  \"sealed_by\": [");
    for (index, key_id) in report.sealed_by.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str(&escape_json_string(key_id));
    }
    json.push_str("],\n  \"sealed_by_note\": ");
    json.push_str(&escape_json_string(
        "recorded signer identity, continuity only -- not a trust decision",
    ));

    // 0.56.0 step F: additive, beside `sealed_by` above (unchanged) -- each signature's own
    // publication-trust outcome against this repository's adopted policy.
    json.push_str(",\n  \"sealed_by_signatures\": [");
    for (index, signature) in report.sealed_by_signatures.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"key_id\": ");
        json.push_str(&escape_json_string(&signature.key_id));
        json.push_str(", \"outcome\": ");
        json.push_str(&escape_json_string(signature.outcome.as_str()));
        json.push('}');
    }
    if !report.sealed_by_signatures.is_empty() {
        json.push_str("\n  ");
    }
    json.push(']');

    json.push_str(",\n  \"effects\": [");
    for (index, effect) in report.effects.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"path\": ");
        json.push_str(&escape_json_string(&effect.path));
        json.push_str(", \"kind\": ");
        json.push_str(&escape_json_string(effect.kind.as_str()));
        json.push_str(", \"current_bytes\": ");
        push_optional_u64(&mut json, effect.current_bytes);
        json.push_str(", \"after_bytes\": ");
        push_optional_u64(&mut json, effect.after_bytes);
        json.push('}');
    }
    if !report.effects.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("],\n  \"rename_note\": ");
    json.push_str(&escape_json_string(RENAME_HONESTY_NOTE));

    json.push_str(",\n  \"manifest\": ");
    match &report.manifest {
        Some(manifest) => {
            json.push_str("{\"repository_format\": ");
            json.push_str(&manifest.repository_format.to_string());
            json.push_str(", \"tool_version\": ");
            json.push_str(&escape_json_string(&manifest.tool_version));
            json.push_str(", \"scope\": ");
            json.push_str(&escape_json_string(manifest.scope.name()));
            json.push('}');
        }
        None => json.push_str("null"),
    }
    json.push_str(",\n  \"ref_log_record_count\": ");
    json.push_str(&report.ref_log_record_count.to_string());
    json.push_str(",\n  \"ref_state_count\": ");
    json.push_str(&report.ref_state_count.to_string());

    json.push_str("\n}");
    println!("{json}");
}

fn push_optional_u64(json: &mut String, value: Option<u64>) {
    match value {
        Some(value) => json.push_str(&value.to_string()),
        None => json.push_str("null"),
    }
}

/// Plain-text `bundle preview` output -- the default, human-facing rendering. `--format json` is
/// the machine-branchable surface (§4m.4); this exists for the same reason `bundle export`/
/// `import`/`verify` all have their own plain form.
pub(crate) fn print_bundle_preview_plain(report: &BundlePreviewReport) {
    println!("bundle: {}", report.bundle_ref_name);
    println!("previewed against: {}", report.local_ref_name);
    println!("connectivity: {}", report.connectivity.as_str());
    println!("class: {}", report.class.as_str());
    if let Some(chain) = report.ref_state_chain {
        println!("ref state chain: {}", chain.as_str());
    }
    println!(
        "{}",
        crate::bundle::ref_log_records_line(report.ref_log_record_count, report.ref_state_count)
    );
    // 0.56.0 step 3c2 (R3): what `bundle import` of this exact delivery would actually do --
    // against the received pointer at `remotes/<bundle_ref>`, independent of what "class" above
    // just answered against the `--ref` comparison.
    // 0.70.0 (RFC 154 H1): with `--adopt` the preview says one thing about where the delivery lands. When it would become a local branch
    // the received-pointer class (what a plain import would say) is not what happens, so it is not printed; when it lands as received the
    // line stays, since that is what happens.
    let lands_as_branch = report
        .import_adoption
        .as_ref()
        .is_some_and(|adoption| adoption.adopted);
    // 0.70.0 fix round: where the branch already holds the delivery, `--adopt` adopts nothing and **writes no received pointer**, so the class a plain import
    // would give against one is not printed either (it was a second answer, *no-local-history*, beside the first).
    let nothing_to_adopt = report
        .import_adoption
        .as_ref()
        .is_some_and(|adoption| !adoption.adopted && adoption.landed_as == report.bundle_ref_name);
    if !lands_as_branch && !nothing_to_adopt {
        println!(
            "bundle import of this delivery would classify as: {}",
            report.import_class.as_str()
        );
        if let Some(chain) = report.import_ref_state_chain {
            println!("  ref state chain: {}", chain.as_str());
        }
    }
    // 0.57.0 step 1b2: one labelled line per refusal `bundle import` would raise without flags, in
    // the import's order, with the import's own sentence indented. Nothing when it would admit it.
    for refusal in &report.import_refusals {
        println!(
            "bundle import of this delivery would refuse: {}",
            refusal.id
        );
        println!("  {}", refusal.message);
    }
    // 0.58.0 B′b: with `--adopt`, where the import would land the delivery.
    if let Some(adoption) = &report.import_adoption {
        if adoption.adopted {
            let how = match (adoption.advanced_states, adoption.published_with) {
                (0, _) if adoption.meeting.is_some() => adoption.meeting.as_ref().map_or_else(String::new, |meeting| {
                    format!(
                        "a local branch, moved to block {} (it holds yours: {}), published with your own key as one new state",
                        meeting.moved_to_block, meeting.held_block
                    )
                }),
                (0, _) => "a local branch that already holds it".to_string(),
                (states, Some(published)) => format!(
                    "a local branch, advanced by {states} state{}, published with {}",
                    if states == 1 { "" } else { "s" },
                    match published {
                        prikk_store::PublishedWith::CarriedRecords => "the sender's own records",
                        prikk_store::PublishedWith::OwnKey => "your own key",
                    }
                ),
                (_, None) => "a local branch".to_string(),
            };
            println!(
                "bundle import --adopt of this delivery would land: {} ({how})",
                adoption.landed_as
            );
        } else if nothing_to_adopt {
            println!(
                "bundle import --adopt of this delivery: {}: nothing to adopt",
                adoption.landed_as
            );
        } else {
            println!(
                "bundle import --adopt of this delivery would land: {} (not adopted)",
                adoption.landed_as
            );
        }
        if let Some(reason) = &adoption.reason {
            println!("  {reason}");
        }
        // 0.73.0: where a person can still decide, before the work is here.
        for (key_id, count) in &adoption.retired_author_work {
            println!(
                "  {}",
                crate::trust_author::retired_work_sentence(
                    *count,
                    &adoption.landed_as,
                    key_id,
                    "this import would land on"
                )
            );
        }
    }
    match &report.conflict {
        Some(BundlePreviewConflict::AppliesCleanly) => println!("conflict: none, applies cleanly"),
        Some(BundlePreviewConflict::Conflict { detail }) => {
            println!("conflict: yes -- {detail}");
        }
        Some(BundlePreviewConflict::Undetermined { reason }) => {
            println!("conflict: undetermined -- {reason}");
        }
        None => {}
    }
    if report.sealed_by.is_empty() {
        println!("sealed by: (no MAINTAINER signature found on the bundle's own RefState)");
    } else {
        println!(
            "sealed by: {} (continuity only, not a trust decision)",
            report.sealed_by.join(", ")
        );
        // 0.56.0 step F: each signature's own publication-trust outcome, additive beside the
        // plain list just printed above.
        for signature in &report.sealed_by_signatures {
            println!(
                "  {}: {} (reported, not trusted)",
                signature.key_id,
                signature.outcome.as_str()
            );
        }
    }
    println!("effects: {}", report.effects.len());
    for effect in &report.effects {
        println!("  {} {}", effect.kind.as_str(), effect.path);
    }
    println!("note: {RENAME_HONESTY_NOTE}");
}

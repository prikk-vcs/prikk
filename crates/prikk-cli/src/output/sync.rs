//! `prikk sync pending --format json` (0.56.0 step 1 part 1a; planeter letter 2026-10-21 §2):
//! `sync-pending-v1`, the one JSON document this module prints.

use prikk_store::{PendingClaimSignatureOutcome, PendingPatchEntry};

// RFC 121 §2.1: shadows the prelude's `println!`/`print!` -- see `crate::stdout`'s module doc.
use crate::stdout::println;

use super::verification::escape_json_string;

/// Print `prikk sync pending --format json`: `sync-pending-v1`. `entries` is already ordered by
/// patch id (`pending_patches_with_claims`'s own order, unchanged from `accepted_but_unsealed_patch_ids`);
/// each entry's own `claims` is already ordered by claim id -- neither is re-sorted here.
pub(crate) fn print_sync_pending_json(
    entries: &[PendingPatchEntry],
    taken_back: &[prikk_object::ObjectId],
    incomplete_end_bytes: usize,
) {
    let mut json = String::new();
    json.push_str("{\n");
    json.push_str("  \"schema_version\": \"sync-pending-v1\",\n");
    json.push_str("  \"patches\": [");
    for (index, entry) in entries.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str("\n    {\"patch_id\": ");
        json.push_str(&escape_json_string(&entry.patch_id.to_string()));
        // 0.60.0 J-3d, additive within `sync-pending-v1`: the author key the patch names (always written, N).
        json.push_str(", \"author\": ");
        json.push_str(&super::patch_author::json(entry.author.as_ref()));
        json.push_str(", \"claims\": [");
        for (claim_index, claim) in entry.claims.iter().enumerate() {
            if claim_index > 0 {
                json.push(',');
            }
            json.push_str("\n      {\"claim_id\": ");
            json.push_str(&escape_json_string(&claim.claim_id.to_string()));
            json.push_str(", \"target_block_id\": ");
            json.push_str(&escape_json_string(&claim.target_block_id.to_string()));
            json.push_str(", \"parent_block_ids\": [");
            for (parent_index, parent_block_id) in claim.parent_block_ids.iter().enumerate() {
                if parent_index > 0 {
                    json.push_str(", ");
                }
                json.push_str(&escape_json_string(&parent_block_id.to_string()));
            }
            json.push_str("], \"signature\": ");
            push_signature(&mut json, &claim.signature);
            json.push('}');
        }
        if !entry.claims.is_empty() {
            json.push_str("\n    ");
        }
        json.push_str("]}");
    }
    if !entries.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("],\n");
    // 0.72.0 (format 12), additive within `sync-pending-v1`: the patches `sync unaccept` took back (held, no longer accepted), ascending; `[]` when none.
    json.push_str("  \"taken_back_patches\": [");
    json.push_str(
        &taken_back
            .iter()
            .map(|id| escape_json_string(&id.to_string()))
            .collect::<Vec<_>>()
            .join(", "),
    );
    json.push_str("],\n");
    // 0.73.0, additive within `sync-pending-v1`: the bytes of an incomplete record that end the log of work taken back (the last `sync unaccept` or `sync accept` may not have been done); `0` where none.
    json.push_str(&format!(
        "  \"unaccepted_log_incomplete_end_bytes\": {incomplete_end_bytes}\n"
    ));
    json.push('}');
    println!("{json}");
}

fn push_signature(json: &mut String, signature: &PendingClaimSignatureOutcome) {
    json.push_str("{\"outcome\": ");
    match signature {
        PendingClaimSignatureOutcome::Sound { key_id } => {
            json.push_str(&escape_json_string("sound"));
            json.push_str(", \"key_id\": ");
            json.push_str(&escape_json_string(key_id));
        }
        PendingClaimSignatureOutcome::Unverifiable { key_id } => {
            json.push_str(&escape_json_string("unverifiable"));
            json.push_str(", \"key_id\": ");
            json.push_str(&escape_json_string(key_id));
        }
        PendingClaimSignatureOutcome::Invalid { key_id, reason } => {
            json.push_str(&escape_json_string("invalid"));
            json.push_str(", \"key_id\": ");
            match key_id {
                Some(key_id) => json.push_str(&escape_json_string(key_id)),
                None => json.push_str("null"),
            }
            json.push_str(", \"reason\": ");
            json.push_str(&escape_json_string(reason));
        }
        // An outcome a later version adds: never reported as sound.
        _ => {
            json.push_str(&escape_json_string("unverifiable"));
            json.push_str(", \"key_id\": null");
        }
    }
    json.push('}');
}

/// A `{"outcome", "key_id"}` signature object, `sync-pending-v1`'s shape.
fn signature_object(outcome: &str, key_id: &str) -> String {
    format!(
        "{{\"outcome\": {}, \"key_id\": {}}}",
        escape_json_string(outcome),
        escape_json_string(key_id)
    )
}

/// `sync accept`'s `author_signatures[].signature`: [`signature_object`] and the recorded public key (0.70.0 K1).
fn author_signature_object(outcome: &str, key_id: &str, public_key: Option<&str>) -> String {
    format!(
        "{{\"outcome\": {}, \"key_id\": {}, \"public_key\": {}}}",
        escape_json_string(outcome),
        escape_json_string(key_id),
        super::patch_author::public_key_json(public_key)
    )
}

fn push_signature_list<T>(
    json: &mut String,
    key: &str,
    id_field: &str,
    items: impl Iterator<Item = (T, String)>,
    last: bool,
) where
    T: std::fmt::Display,
{
    json.push_str(&format!("  \"{key}\": ["));
    let mut any = false;
    for (index, (id, signature)) in items.enumerate() {
        if index > 0 {
            json.push(',');
        }
        any = true;
        json.push_str(&format!(
            "\n    {{\"{id_field}\": {}, \"signature\": {signature}}}",
            escape_json_string(&id.to_string())
        ));
    }
    if any {
        json.push_str("\n  ");
    }
    json.push_str(if last { "]\n" } else { "],\n" });
}

/// `prikk sync accept --format json` (0.60.0 J-3a; RFC 174 §4.2, Amendment 2 §2): `sync-accept-v1`, every fact the text prints. **`written_object_count`** is the objects
/// this run wrote that the repository did not hold before; **`merged_object_count`** is objects it already held, to which the artifact added a signature (no new object
/// was written for them). `claims_file` is the path `--claims-out` named, `null` without it. A refusal is `refusal-v1` and carries no count.
pub(crate) fn print_sync_accept_json(
    report: &prikk_store::AcceptReport,
    claims_file: Option<&std::path::Path>,
) {
    use prikk_store::{ClaimSignatureVerification, TagSignatureVerification};
    let mut json = String::new();
    json.push_str("{\n  \"schema_version\": \"sync-accept-v1\",\n");
    json.push_str(&format!("  \"patch_count\": {},\n", report.patch_count));
    json.push_str(&format!("  \"blob_count\": {},\n", report.blob_count));
    json.push_str(&format!("  \"claim_count\": {},\n", report.claim_count));
    json.push_str(&format!("  \"tag_count\": {},\n", report.tag_count));
    json.push_str(&format!(
        "  \"written_object_count\": {},\n",
        report.written_object_count
    ));
    json.push_str(&format!(
        "  \"merged_object_count\": {},\n",
        report.merged_object_count
    ));
    json.push_str(&format!(
        "  \"recorded_author_key_count\": {},\n",
        report.recorded_author_key_count
    ));
    // 0.72.0 (format 12), additive within `sync-accept-v1`: the claims taken back by `sync unaccept` that this accept brought back (always written; `[]` otherwise).
    json.push_str("  \"accepted_again_claims\": [");
    json.push_str(
        &report
            .brought_back_claims
            .iter()
            .map(|id| escape_json_string(&id.to_string()))
            .collect::<Vec<_>>()
            .join(", "),
    );
    json.push_str("],\n");
    json.push_str("  \"dropped_signatures\": [");
    for (index, dropped) in report.dropped_signatures.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        let role = match dropped.signer_role {
            prikk_object::SignerRole::Author => "author",
            prikk_object::SignerRole::Maintainer => "maintainer",
            prikk_object::SignerRole::Ci => "ci",
            prikk_object::SignerRole::Audit => "audit",
        };
        json.push_str(&format!(
            "\n    {{\"object_type\": {}, \"object_id\": {}, \"signer_role\": {}, \"key_id\": {}, \"reason\": {}}}",
            escape_json_string(&dropped.object_type.to_string()),
            escape_json_string(&dropped.object_id.to_string()),
            escape_json_string(role),
            escape_json_string(&dropped.key_id),
            escape_json_string(dropped.reason.describe_for_json())
        ));
    }
    if !report.dropped_signatures.is_empty() {
        json.push_str("\n  ");
    }
    json.push_str("],\n");
    push_signature_list(
        &mut json,
        "claim_signatures",
        "claim_id",
        report.claim_signature_outcomes.iter().map(|(id, outcome)| {
            (
                *id,
                match outcome {
                    ClaimSignatureVerification::Sound { key_id } => {
                        signature_object("sound", key_id)
                    }
                    ClaimSignatureVerification::Unverifiable { key_id } => {
                        signature_object("unverifiable", key_id)
                    }
                },
            )
        }),
        false,
    );
    push_signature_list(
        &mut json,
        "author_signatures",
        "patch_id",
        report
            .author_signature_outcomes
            .iter()
            .map(|(id, accepted)| {
                (
                    *id,
                    // 0.70.0 K1: the key the signature verified against (`null` for `unverifiable`: none is recorded for the id).
                    match &accepted.outcome {
                        prikk_store::AuthorSignatureVerification::Sound { key_id } => {
                            // 0.72.0: a key this repository retired reads `retired`, as `sync pending` says of the same patch.
                            let word = if accepted.retired { "retired" } else { "sound" };
                            author_signature_object(word, key_id, accepted.public_key.as_deref())
                        }
                        prikk_store::AuthorSignatureVerification::Unverifiable { key_id } => {
                            author_signature_object(
                                "unverifiable",
                                key_id,
                                accepted.public_key.as_deref(),
                            )
                        }
                    },
                )
            }),
        false,
    );
    push_signature_list(
        &mut json,
        "tag_signatures",
        "tag_id",
        report.tag_signature_outcomes.iter().map(|(id, outcome)| {
            (
                *id,
                match outcome {
                    TagSignatureVerification::Sound { key_id } => signature_object("sound", key_id),
                    TagSignatureVerification::Unverifiable { key_id } => {
                        signature_object("unverifiable", key_id)
                    }
                },
            )
        }),
        false,
    );
    json.push_str("  \"claims_file\": ");
    match claims_file {
        Some(path) => json.push_str(&escape_json_string(&path.display().to_string())),
        None => json.push_str("null"),
    }
    json.push_str("\n}");
    println!("{json}");
}

/// 0.73.0: what `prikk doctor --repair-tails` says after it cut an incomplete end off the log of work taken back: the end is a `sync unaccept` or `sync accept` that was stopped while it wrote, and
/// cutting it says it was not done.
pub(crate) fn print_cut_log_of_work_taken_back_note(label: &str, truncated_bytes: usize) {
    if label != "unaccepted log" || truncated_bytes == 0 {
        return;
    }
    println!(
        "  the last `prikk sync unaccept` or `prikk sync accept` may not have been done: `prikk sync pending` shows what is pending"
    );
}

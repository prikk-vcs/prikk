//! JSON output for `bundle verify --format json` (0.60.0 J-4b; RFC 174 §4.6, Amendment 1 §5): `bundle-verify-v1`.
//!
//! **It verifies structure and internal consistency only, never a signature** -- the text says so (its `note:` line) and the document says so in the same words
//! (`note`, prose, not promised in its wording), so a reader of the JSON alone does not mistake "verifies" for "trusted". `manifest` is `bundle-preview-v1`'s shape.

use prikk_store::BundleVerifyReport;

use crate::stdout::println;

use super::verification::escape_json_string;

/// The sentence the text's `note:` line carries after `note: `: one source for both forms.
pub(crate) const VERIFY_NOTE: &str = "this checks structural and internal consistency only -- no signature is \
     cryptographically verified (a standalone bundle carries no trust material to check one \
     against), and this bundle's own author-key section is recorded here, never \
     independently verified, the same as at import. A verified bundle is not yet a trusted \
     one -- import it and run `prikk verify` for that.";

pub(crate) fn print_bundle_verify_json(report: &BundleVerifyReport) {
    let mut json = String::new();
    json.push_str("{\n  \"schema_version\": \"bundle-verify-v1\",\n");
    json.push_str(&format!(
        "  \"ref_name\": {},\n  \"ref_state_id\": {},\n  \"tip_block_id\": {},\n",
        escape_json_string(&report.ref_name),
        escape_json_string(&report.ref_state_id.to_string()),
        escape_json_string(&report.tip_block_id.to_string())
    ));
    json.push_str(&format!(
        "  \"object_count\": {},\n  \"author_key_count\": {},\n  \"ref_log_record_count\": {},\n  \"ref_state_count\": {},\n",
        report.object_count,
        report.author_key_count,
        report.ref_log_record_count,
        report.ref_state_count
    ));
    json.push_str("  \"manifest\": ");
    match &report.manifest {
        Some(manifest) => json.push_str(&format!(
            "{{\"repository_format\": {}, \"tool_version\": {}, \"scope\": {}}}",
            manifest.repository_format,
            escape_json_string(&manifest.tool_version),
            escape_json_string(manifest.scope.name())
        )),
        None => json.push_str("null"),
    }
    json.push_str(&format!(
        ",\n  \"note\": {}\n}}",
        escape_json_string(VERIFY_NOTE)
    ));
    println!("{json}");
}

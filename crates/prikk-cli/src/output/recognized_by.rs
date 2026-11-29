//! `recognized by <key id> (<outcome>)` (0.60.0 J-2d; RFC 172 §3E): who first sealed a block, from the claim container that already holds it.
//!
//! The text is one line per claim that recognizes the block; the JSON is `recognized_by[]`, **a P array, empty when no claim recognizes the block**, of
//! `{"claim_id", "signature": {"outcome", "key_id"}}` -- the shape `extract`'s `chain[].other_candidates[]` ships. `outcome` is **open**.

use prikk_store::{ChainSignatureOutcomeKind, RecognizingClaim};

use super::verification::escape_json_string;

pub(super) fn outcome_word(outcome: ChainSignatureOutcomeKind) -> &'static str {
    match outcome {
        ChainSignatureOutcomeKind::Sound => "sound",
        ChainSignatureOutcomeKind::Unverifiable => "unverifiable",
        ChainSignatureOutcomeKind::Invalid => "invalid",
        // An outcome a later version adds: never reported as sound.
        _ => "unverifiable",
    }
}

/// The text line: `recognized by <key id> (<outcome>)`; a claim that names no key says so.
pub(super) fn text_line(claim: &RecognizingClaim) -> String {
    format!(
        "recognized by {} ({})",
        claim.key_id.as_deref().unwrap_or("<no key>"),
        outcome_word(claim.outcome)
    )
}

/// `[...]` for a block's claims: `[]` when none.
pub(super) fn json_array(claims: &[RecognizingClaim]) -> String {
    let mut json = String::from("[");
    for (index, claim) in claims.iter().enumerate() {
        if index > 0 {
            json.push_str(", ");
        }
        json.push_str("{\"claim_id\": ");
        json.push_str(&escape_json_string(&claim.claim_id.to_string()));
        json.push_str(", \"signature\": {\"outcome\": ");
        json.push_str(&escape_json_string(outcome_word(claim.outcome)));
        json.push_str(", \"key_id\": ");
        match &claim.key_id {
            Some(key_id) => json.push_str(&escape_json_string(key_id)),
            None => json.push_str("null"),
        }
        json.push_str("}}");
    }
    json.push(']');
    json
}

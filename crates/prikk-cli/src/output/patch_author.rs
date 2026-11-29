//! The author key a patch names (0.60.0 J-3d; RFC 172 §2 item 5): `show`, `status --format json` and `sync pending`, in text and JSON, additive.
//!
//! The text is `author <key id> (<outcome>)`; the JSON is `"author": {"outcome", "key_id"}` (`sync-pending-v1`'s signature object), **`null` for a patch with no AUTHOR
//! signature**. **It says the key id the signature names, which is not a verified author** unless `outcome` is `sound` (key material recorded for that id verifies
//! the signature); `unverifiable` is the ordinary state of a patch from a repository this one has not recorded the key of, and says nothing against it.

use prikk_store::PatchAuthor;

use super::recognized_by::outcome_word;
use super::verification::escape_json_string;

/// `{"outcome": …, "key_id": …}`, or `null`.
pub(super) fn json(author: Option<&PatchAuthor>) -> String {
    match author {
        Some(author) => format!(
            "{{\"outcome\": {}, \"key_id\": {}}}",
            escape_json_string(outcome_word(author.outcome)),
            escape_json_string(&author.key_id)
        ),
        None => "null".to_string(),
    }
}

/// `author <key id> (<outcome>)`.
pub(crate) fn text(author: &PatchAuthor) -> String {
    format!(
        "author {} ({})",
        author.key_id,
        outcome_word(author.outcome)
    )
}

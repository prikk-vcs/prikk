//! The author key a patch names (0.60.0 J-3d; RFC 172 §2 item 5; 0.70.0 K1 adds the public key): `show`, `status --format json` and `sync pending`, in text and JSON, additive.
//!
//! The text is `author <key id> (<outcome>), key <64 hex digits>` (`show`; the other two print JSON only); the JSON is `"author": {"outcome", "key_id", "public_key"}`
//! (`sync-pending-v1`'s signature object), **`null` for a patch with no AUTHOR signature**. **It says the key id the signature names, which is not a verified author**
//! unless `outcome` is `sound` (key material recorded for that id verifies the signature); `unverifiable` is the ordinary state of a patch from a repository this one has not
//! recorded the key of, and says nothing against it. **`public_key` is the key recorded for that id, to compare with `prikk key public --role author` on the author's machine**;
//! each `(outcome, public_key)` pair has one meaning (`PatchAuthor`'s table, and `json.md`'s).

use prikk_store::{PatchAuthor, PatchAuthorOutcome};

use super::verification::escape_json_string;

/// `{"outcome": …, "key_id": …, "public_key": …}`, or `null`.
pub(super) fn json(author: Option<&PatchAuthor>) -> String {
    match author {
        Some(author) => format!(
            "{{\"outcome\": {}, \"key_id\": {}, \"public_key\": {}}}",
            escape_json_string(author.outcome.word()),
            escape_json_string(&author.key_id),
            public_key_json(author.public_key.as_deref())
        ),
        None => "null".to_string(),
    }
}

/// A public key as a JSON string, or `null`.
pub(super) fn public_key_json(public_key: Option<&str>) -> String {
    match public_key {
        Some(key) => escape_json_string(key),
        None => "null".to_string(),
    }
}

/// `author <key id> (<outcome>), ` and then the key or, where there is none to print, what to do about it.
pub(crate) fn text(author: &PatchAuthor) -> String {
    let head = format!("author {} ({})", author.key_id, author.outcome.word());
    match (author.outcome, author.public_key.as_deref()) {
        (_, Some(key)) => format!("{head}, key {key}"),
        (PatchAuthorOutcome::Unverifiable, None) => format!("{head}, key not recorded here"),
        (PatchAuthorOutcome::Unreadable, None) => format!(
            "{head}, the author keys recorded here cannot be read (a damaged entry); restore this repository's `.prikk/` from a backup taken before the damage, or, in a new repository that trusts the same maintainers (`prikk trust maintainer add`, or `prikk trust import`), run `prikk archive import <archive> --adopt` on an earlier archive"
        ),
        // `invalid` with no key: two different keys are recorded for the id.
        (PatchAuthorOutcome::Invalid, None) => format!(
            "{head}, two different keys are recorded for this id: compare each with `prikk key public --role author` on the author's machine (`prikk trust author list` shows both)"
        ),
        // `sound` is judged only against a recorded key, so it always has one; and `PatchAuthorOutcome` is `non_exhaustive`, so an outcome added later lands here and **says nothing
        // about a key** until it is given its own arm and sentence: it must not inherit another outcome's (this arm used to be the two-keys sentence for every outcome without a key).
        (_, None) => head,
    }
}

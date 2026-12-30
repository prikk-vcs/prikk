//! The sentences `bundle import --adopt` gives for a delivery it does not adopt: which key signed what is not trusted, a plain message from an error, and the rewrite of `merge`'s
//! sentence for a repository that cannot sign. Moved out of `adopt.rs` (0.71.0 Series 4c) so that file stays under the size limit; nothing here changed.

use prikk_error::PrikkError;
use prikk_object::{ObjectEnvelope, ObjectId, SignerRole};

use super::carried_records::CarriedRecord;
use crate::trust::ADOPT_CAVEAT as CAVEAT;
use crate::trust::MaintainerTrustPolicy;

/// An error's own sentence, without the prefix its variant prints (`precondition not met:`), for a reason that is printed after
/// `not adopted:`.
/// `merge`'s dirty-worktree sentence, for a repository that cannot sign (Part 3 review, §5): *commit it* signs, so a keyless forge is told only
/// what it can do, *restore those files*; `prikk worktree-status` (already in the sentence) lists them.
pub(super) fn for_the_key_holder_or_not(message: String, has_own_key: bool) -> String {
    if has_own_key {
        message
    } else {
        // Two rewrites of `merge`'s own text, both pinned by tests: the first sentence's *commit it*, and the clause a stale worktree record
        // adds (*; or commit it where the worktree was last written, `prikk commit --ref X`, then `prikk seal …`*), which ends that part of the
        // message. Commit-and-seal sign, and so does the switch it names.
        let message = message.replacen(
            "commit it, or restore those files,",
            "restore those files",
            1,
        );
        // And the queue's *seal it (`prikk seal …`) before adopting …*: sealing signs, so a forge is told who runs it.
        let message = message
            .replacen(
                "seal it (`",
                "sealing it signs, which needs a maintainer key this repository does not have: whoever holds one runs `",
                1,
            )
            .replacen("`) before adopting", "` here before adopting", 1);
        let Some(at) = message.find("; or commit it where the worktree was last written") else {
            return message;
        };
        let (head, rest) = message.split_at(at);
        let tail = rest
            .find("; the history is kept as")
            .map_or("", |end| rest.get(end..).unwrap_or_default());
        format!("{head}{tail}")
    }
}

pub(super) fn plain_message(error: &PrikkError) -> String {
    match error {
        PrikkError::Precondition(message) | PrikkError::Refusal { message, .. } => message.clone(),
        other => other.to_string(),
    }
}

/// The typeable reason a carried record is not trusted: the record's own signer, and what to do.
pub(super) fn untrusted_record_reason(
    policy: &MaintainerTrustPolicy,
    issue: &crate::trust::PublicationTrustIssue,
    record: &CarriedRecord,
    received_ref_name: &str,
) -> String {
    let state = record.update.new_ref_state_id;
    // B4: a key that was retired, and a point that does not reach the object: no trust command makes that count.
    if let Some(retired) = policy.after_retirement(issue) {
        return format!(
            "the bundle's ref-log record for RefState {state}: {}. The history is kept as {received_ref_name}",
            retired.message
        );
    }
    let keys: Vec<&str> = record
        .envelope
        .signatures
        .iter()
        .filter(|signature| signature.signer_role == SignerRole::Maintainer)
        .map(|signature| signature.key_id.as_str())
        .collect();
    if issue.code == "PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE" {
        format!(
            "the bundle's ref-log record for RefState {state} carries a MAINTAINER signature by {} key that does not verify; \
             run `prikk verify` for the finding. The history is kept as {received_ref_name}",
            policy.invalid_key_kind_with_article(issue)
        )
    } else if keys.is_empty() {
        format!(
            "the bundle's ref-log record for RefState {state} carries no MAINTAINER signature, so no adopted key vouches for it; the \
             history is kept as {received_ref_name}"
        )
    } else {
        format!(
            "the bundle's ref-log record for RefState {state} is signed by {} and this repository has not adopted that key; adopt it \
             with `prikk trust maintainer add --key-id <id> --public-key <hex>` (the sender gives you the public key out of band; \
             {CAVEAT}), then run the import again with --adopt. The history is kept as {received_ref_name}",
            keys.join(", ")
        )
    }
}

/// The typeable reason a delivered RefState is not trusted: which key signed it, and what to do.
pub(super) fn untrusted_reason(
    policy: &MaintainerTrustPolicy,
    issue: &crate::trust::PublicationTrustIssue,
    envelope: &ObjectEnvelope,
    id: ObjectId,
    received_ref_name: &str,
) -> String {
    // B4: a key that was retired, and a point that does not reach the object: no trust command makes that count.
    if let Some(retired) = policy.after_retirement(issue) {
        return format!(
            "{}. The history is kept as {received_ref_name}",
            retired.message
        );
    }
    let keys: Vec<&str> = envelope
        .signatures
        .iter()
        .filter(|signature| signature.signer_role == SignerRole::Maintainer)
        .map(|signature| signature.key_id.as_str())
        .collect();
    if issue.code == "PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE" {
        format!(
            "RefState {id} carries a MAINTAINER signature by {} key that does not verify; run `prikk verify` for the finding. \
             The history is kept as {received_ref_name}",
            policy.invalid_key_kind_with_article(issue)
        )
    } else if keys.is_empty() {
        format!(
            "RefState {id} carries no MAINTAINER signature, so no adopted key vouches for it; it is kept as {received_ref_name}"
        )
    } else {
        format!(
            "RefState {id} is signed by {} and this repository has not adopted that key; adopt it with `prikk trust maintainer add \
             --key-id <id> --public-key <hex>` (the sender gives you the public key out of band; {CAVEAT}), then run the import again with \
             --adopt. The history is kept as {received_ref_name}",
            keys.join(", ")
        )
    }
}

/// C5: the sentence for a closed local branch, by whether this repository has a key that can sign (reopening signs).
pub(super) fn closed_sentence(
    has_own_key: bool,
    origin_ref_name: &str,
    received_ref_name: &str,
    local: ObjectId,
) -> String {
    if has_own_key {
        format!(
            "{origin_ref_name} is closed here (RefState {local}); `prikk branch reopen {origin_ref_name}` opens it, then run this import \
             again, which says how to join the two. The history is kept as {received_ref_name}"
        )
    } else {
        format!(
            "{origin_ref_name} is closed here (RefState {local}), and reopening it signs a state, which needs a maintainer key this \
             repository does not have; whoever holds one runs `prikk branch reopen {origin_ref_name}` here. The history is kept as \
             {received_ref_name}"
        )
    }
}

/// **Both sides moved on, and a state of the delivery after the one both hold is signed by a key that does not count here** (0.73.0, round 3): the reason that state gives, in place of `merge`, which refuses
/// the same history. `newest_first` is the delivery's chain down to the state the branch holds; the states judged are the ones after `common`. `None` where every one of them counts.
pub(super) fn first_state_that_does_not_count(
    newest_first: &[(ObjectId, ObjectEnvelope, prikk_object::RefStatePayload)],
    common: ObjectId,
    trusted: &dyn Fn(&ObjectEnvelope) -> Result<String, crate::trust::PublicationTrustIssue>,
    policy: &MaintainerTrustPolicy,
    received_ref_name: &str,
) -> Option<String> {
    newest_first
        .iter()
        .take_while(|(id, _, _)| *id != common)
        .find_map(|(id, envelope, _)| {
            trusted(envelope)
                .err()
                .map(|issue| untrusted_reason(policy, &issue, envelope, *id, received_ref_name))
        })
}

/// A reason or refusal of the adoption decision, said for `prikk received adopt <received>`: where it sends the reader back to *the import*, it names this command, which is one command and needs no file; where it says
/// *this bundle*, it says the received history; and *no pointer under X is written* (said of an import that landed nothing beside) is left out, since the pointer is the thing being adopted.
///
/// The decision's sentences are shared with `bundle import --adopt` and are not copied: this maps the few phrases that name the import. The first phrase is the longest; an unchanged text is returned as it is.
pub(super) fn as_said_for_received_adopt(message: &str, received_ref_name: &str) -> String {
    let again = format!("run `prikk received adopt {received_ref_name}`");
    message
        // A key that is not adopted: after `trust maintainer add` it is this one command.
        .replace("run the import again with --adopt", &again)
        .replace(
            "run this import again, which",
            &format!("{again} again, which"),
        )
        // A bundle with the sender's records is the only thing that can finish an interrupted publication here: that one stays an import.
        .replace(
            "run this import again with a bundle made by",
            "run `prikk bundle import --input <file> --adopt` with a bundle made by",
        )
        .replace("run the import again", &again)
        .replace("run the same import again", &again)
        // The files of history that fails `verify` are read from the received branch, which this is already: only the half that reads is left.
        .replace(
            "to read its files anyway, run the same import without `--adopt`, which keeps the history as a received branch (`prikk verify` notes it and does not fail), then",
            "its files are read from the received branch it already is (`prikk verify` notes it and does not fail):",
        )
        .replace(
            "this bundle's own objects are already written; run",
            "the received objects are already written; run",
        )
        // *The pointer under X is written* is said of an import that lands nothing beside; here the pointer is the delivery, and the command removes it.
        .replace(
            &format!(", so no pointer under {received_ref_name} is written"),
            "",
        )
        .replace(
            &format!("; nothing else is adopted, and no pointer under {received_ref_name} is written"),
            "; nothing else is adopted",
        )
        .replace(
            "then the import again",
            &format!("then `prikk received adopt {received_ref_name}`"),
        )
        .replace(
            &format!(
                "; there is nothing to adopt, and no pointer under {received_ref_name} is written"
            ),
            "; there is nothing to adopt",
        )
        // An object the received history names and the store does not hold: the history was received earlier, and it is damaged here.
        .replace("was not written by the import", "is not held here")
        .replace("bundle import --adopt: ", "received adopt: ")
        .replace("an earlier run of this import", "an earlier run of this command")
        .replace("this bundle (RefState", "the received branch (RefState")
        .replace("this bundle's history for", "the received history for")
        .replace("this bundle's tip", "the received tip")
        .replace("this bundle cannot", "the received history cannot")
}

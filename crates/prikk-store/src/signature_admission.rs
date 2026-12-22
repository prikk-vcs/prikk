//! Which of an incoming envelope's signatures may join an object this repository already stores
//! (RFC 156 §4, rules 1–3), decided at the door — `bundle import` and `sync accept` — before anything is
//! written.
//!
//! The store's own write decision (`foundation/index.rs`) merges whatever it is given: `foundation` sits
//! below `trust` and the author-key index, so it cannot judge a signature. Local writers only ever add a
//! signature they just made with a configured key. Untrusted signatures arrive through imports, so the
//! rules are enforced here, for every signature an import would add to a stored object:
//!
//! 1. **Every signature stored is verified first.** One that names a key this repository can check and
//!    does not verify refuses the whole import, naming the object and the key — nothing is written.
//! 2. **A MAINTAINER signature is stored only if an adopted key made it.** Any other is dropped and
//!    reported: trust comes only from adopted keys, so it adds nothing a reader can act on.
//! 3. **An AUTHOR signature is stored if it verifies against its key id's material** — recorded here, or
//!    carried by the import itself (trust on first use, the binding rules unchanged). With no material
//!    anywhere it cannot be verified, so under rule 1 it cannot be stored: it is dropped and reported.
//!
//! An object the repository does not hold yet is not a union, and imports keep storing it as carried,
//! exactly as before: import records, `verify` decides.
//!
//! **The bound (RFC 156 §7.4).** Every envelope an import or exchange would store — new or already held,
//! as it would be stored after the rules above — may carry at most [`MAX_COUNTED_SIGNATURES_PER_OBJECT`]
//! counted signatures, or the whole operation is refused with nothing written. Counting stops at the
//! first signature past the limit, so the refusal names the count reached, not a total. Every signature counts
//! except a MAINTAINER signature by an adopted key that verifies. Whether a signature arrived through an
//! import is not stored state, so a local writer's own signatures count too; local writers never check,
//! and are never refused.

use prikk_error::{PrikkError, Result};
use prikk_object::{ObjectEnvelope, ObjectId, ObjectType, SignerRole};

use crate::author::author_key_index::{AuthorKeyEntry, verify_one_author_signature};
use crate::trust::{MaintainerTrustPolicy, verify_trusted_signature};

/// **A received signature's `created_at` is written as 0** (0.68.0 Series 1a; 0.67.0 refused any other value, and so refused a repository's own
/// archive when the repository held one). The field is outside what a signature signs and outside every object id (DC-39), and every prikk
/// writes 0 there, so a value read from a delivery means nothing: it is dropped, and what is stored is what a local writer would have stored.
///
/// **Where it is called**, and why there: every received *object* of `bundle import`, `archive import` and `sync accept` passes through
/// [`crate::bundle::CarriedSignatureAdmitter::admit_one`] before its write (both passes of the two that read twice), so one call at the top of
/// it covers them all, and a new importer that admits through it cannot forget. The `RefUpdate` records of the ref log an archive carries
/// do not pass through it (`archive::import` decodes them with `decode_ref_log_records_from_bytes`): the importer calls this on each, once,
/// where it decodes them. The read-only checkers (`bundle verify`, `bundle preview`, `archive verify`) write nothing and say nothing of the field.
///
/// Zeroing keeps the signature list sorted: [`prikk_object::Signature::canonical_cmp`] does not read the field. An object a store already
/// holds with another value there is not rewritten: the union reads two signatures as one when everything but the field is equal.
///
/// Returns whether it changed anything. **The importers that hand the carried frame to the write as its own encoding (`bundle import`, `sync accept`:
/// the known-body hint) must not when it did**: the frame still holds the value, and a store would keep it (`AdmittedOne::times_zeroed`).
pub(crate) fn write_received_signature_times_as_zero(envelope: &mut ObjectEnvelope) -> bool {
    let mut changed = false;
    for signature in &mut envelope.signatures {
        changed |= signature.created_at != 0;
        signature.created_at = 0;
    }
    changed
}

/// The most counted signatures one object may carry when `bundle import` or `sync accept` would store it
/// (RFC 156 §7.4): every signature except a MAINTAINER signature by an adopted key that verifies.
pub const MAX_COUNTED_SIGNATURES_PER_OBJECT: usize = 4;

/// The signatures of `envelope` that count toward [`MAX_COUNTED_SIGNATURES_PER_OBJECT`], counted in
/// stored order and **stopping as soon as the count exceeds the limit**: deciding whether an adopted-key
/// MAINTAINER signature counts costs a verification, so an object carrying many forged ones pays at most
/// limit + 1 of them before it is refused. The result is the exact count when it is within the limit, and
/// `MAX_COUNTED_SIGNATURES_PER_OBJECT + 1` otherwise.
pub(crate) fn counted_signature_count_up_to_limit(
    envelope: &ObjectEnvelope,
    policy: &MaintainerTrustPolicy,
) -> usize {
    let object_id = envelope.object_id();
    let mut counted = 0_usize;
    for signature in &envelope.signatures {
        let uncounted = signature.signer_role == SignerRole::Maintainer
            && policy.find(&signature.key_id).is_some()
            && {
                #[cfg(test)]
                MAINTAINER_VERIFICATIONS.with(|count| count.set(count.get().saturating_add(1)));
                verify_trusted_signature(policy, envelope, signature, object_id).is_ok()
            };
        if !uncounted {
            counted = counted.saturating_add(1);
            if counted > MAX_COUNTED_SIGNATURES_PER_OBJECT {
                break;
            }
        }
    }
    counted
}

#[cfg(test)]
thread_local! {
    static MAINTAINER_VERIFICATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Test instrument, unreachable from production: how many adopted-key MAINTAINER verifications the bound
/// has run on this thread since the last call, which resets it. Gated like its only consumer, the
/// Linux-only `bundle` tests.
#[cfg(test)]
pub(crate) fn take_bound_maintainer_verifications_for_test() -> usize {
    MAINTAINER_VERIFICATIONS.with(|count| count.replace(0))
}

/// Refuse `envelope` if storing it would put more than [`MAX_COUNTED_SIGNATURES_PER_OBJECT`] counted
/// signatures on one object.
pub(crate) fn require_within_signature_bound(
    envelope: &ObjectEnvelope,
    policy: &MaintainerTrustPolicy,
) -> Result<()> {
    let counted = counted_signature_count_up_to_limit(envelope, policy);
    if counted > MAX_COUNTED_SIGNATURES_PER_OBJECT {
        return Err(PrikkError::Precondition(format!(
            "{} {} would carry at least {counted} counted signatures, above the limit of {} per object -- its \
             signer set is full (a MAINTAINER signature by an adopted key is not counted); refusing \
             the whole operation, nothing was written",
            envelope.object_type,
            envelope.object_id(),
            MAX_COUNTED_SIGNATURES_PER_OBJECT
        )));
    }
    Ok(())
}

/// Why a signature was not stored.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DroppedSignatureReason {
    /// A MAINTAINER signature by a key this repository has not adopted (RFC 156 §4 rule 2).
    MaintainerKeyNotAdopted,
    /// A MAINTAINER signature by a key this repository **retired**, on an object the retirement's point does not reach (0.70.0 Series 4c-fix, 3.4): not adopted would be false of it.
    /// **Text only**: the JSON `reason` is [`Self::describe_for_json`], which says the same for both.
    MaintainerKeyRetired,
    /// An AUTHOR signature whose key id has no recorded or carried material, so it cannot be verified
    /// (RFC 156 §4 rules 1 and 3).
    AuthorKeyUnrecorded,
    /// A CI or AUDIT signature: prikk records no key material and adopts no key for either role, so it
    /// can never be verified here (RFC 156 §4 rule 1).
    RoleNotVerifiable,
}

impl DroppedSignatureReason {
    /// The stable sentence a report prints.
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::MaintainerKeyNotAdopted => "its maintainer key is not adopted here",
            Self::MaintainerKeyRetired => "its maintainer key is retired here",
            Self::AuthorKeyUnrecorded => {
                "no key material for its author key id, so it cannot be verified"
            }
            Self::RoleNotVerifiable => "prikk verifies no signature of this role",
        }
    }
}

impl DroppedSignatureReason {
    /// The sentence the JSON `reason` carries: **unchanged since 0.51.0, one value for a key that is not adopted and for one that is retired** (a script that matched on it keeps matching;
    /// the text of 0.70.0 says *retired* for the second).
    #[must_use]
    pub const fn describe_for_json(self) -> &'static str {
        match self {
            Self::MaintainerKeyNotAdopted | Self::MaintainerKeyRetired => {
                "its maintainer key is not adopted here"
            }
            Self::AuthorKeyUnrecorded => {
                "no key material for its author key id, so it cannot be verified"
            }
            Self::RoleNotVerifiable => "prikk verifies no signature of this role",
        }
    }
}

/// One signature an import carried for an object already stored here, and did not store.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedSignature {
    /// The object the signature was for.
    pub object_type: ObjectType,
    /// Its id.
    pub object_id: ObjectId,
    /// The signature's role.
    pub signer_role: SignerRole,
    /// The key id it named.
    pub key_id: String,
    /// Why it was not stored.
    pub reason: DroppedSignatureReason,
}

/// What an import will write for one object it carries that this repository already stores.
pub(crate) struct Admission {
    /// The envelope to hand the store: the stored record plus every admitted signature. The store's own
    /// decision then writes the union, or nothing when no signature was admitted.
    pub(crate) envelope: ObjectEnvelope,
    /// Whether any signature was admitted.
    pub(crate) adds_signatures: bool,
    /// Signatures not stored, and why.
    pub(crate) dropped: Vec<DroppedSignature>,
}

/// Decide which of `incoming`'s signatures may join `stored` (same id).
///
/// `author_material` answers the entries this import may verify an AUTHOR key id against: this
/// repository's recorded entries plus the import's own carried ones. When the two envelopes differ in
/// more than signatures, nothing is admitted and `incoming` is returned unchanged, so the store's own
/// decision refuses it as the corruption it is.
///
/// `stored` is taken by value, not cloned here, since 0.55.0 step 3 Part 3b-ii's own caller
/// (`CarriedSignatureAdmitter::admit_one`) already owns it (freshly read from the object store) and
/// has no further use for it afterward -- the one place this function needed a working copy to add
/// signatures to (`union`) now reuses that ownership instead of cloning it first.
pub(crate) fn admit_signatures(
    stored: ObjectEnvelope,
    incoming: &ObjectEnvelope,
    policy: &MaintainerTrustPolicy,
    command: &'static str,
    mut author_material: impl FnMut(&str) -> Result<Vec<AuthorKeyEntry>>,
) -> Result<Admission> {
    if stored.object_type != incoming.object_type
        || stored.schema_version != incoming.schema_version
        || stored.canonical_payload != incoming.canonical_payload
    {
        return Ok(Admission {
            envelope: incoming.clone(),
            adds_signatures: false,
            dropped: Vec::new(),
        });
    }
    let object_id = incoming.object_id();
    // The fixed, pre-loop signature set, checked below instead of `union`'s own (growing) one --
    // a true duplicate tuple *within* `incoming` must still reach `union.add_signature`'s own
    // refusal (unchanged behavior), not be silently skipped as "already present" because an
    // earlier turn of this same loop just added it. Cloning the (small) signature list, not the
    // envelope's own (potentially large) `canonical_payload`, keeps 0.55.0 step 3 Part 3b-ii's own
    // point: `stored` itself still moves into `union` below, unduplicated.
    let stored_signatures = stored.signatures.clone();
    let mut union = stored;
    let mut adds_signatures = false;
    let mut dropped = Vec::new();
    for signature in &incoming.signatures {
        if stored_signatures
            .binary_search_by(|existing| existing.canonical_cmp(signature))
            .is_ok()
        {
            continue;
        }
        let drop_reason = match signature.signer_role {
            SignerRole::Maintainer => {
                if policy.find(&signature.key_id).is_none() {
                    Some(if policy.key_kind(&signature.key_id) == "retired" {
                        DroppedSignatureReason::MaintainerKeyRetired
                    } else {
                        DroppedSignatureReason::MaintainerKeyNotAdopted
                    })
                } else {
                    verify_trusted_signature(policy, incoming, signature, object_id).map_err(
                        |err| {
                            // 0.57.0 step 1b3: a failing adopted-MAINTAINER signature on a Block or
                            // RefState is the one condition `forged-publication-signature` names,
                            // whether the object arrived new or is already held -- one condition, one
                            // id, one sentence (with its route). The same function the new-object
                            // check calls raises it; any other object type keeps this sentence.
                            if matches!(
                                incoming.object_type,
                                ObjectType::Block | ObjectType::RefState
                            ) {
                                if let Err(forged) = crate::trust::refuse_forged_publication_signature(
                                    command, policy, incoming,
                                ) {
                                    return forged;
                                }
                            }
                            PrikkError::InvalidSignature(format!(
                                "{} {object_id} carries a MAINTAINER signature by adopted key {} \
                                 that does not verify ({err}) -- refusing the whole import, nothing \
                                 was written",
                                incoming.object_type, signature.key_id
                            ))
                        },
                    )?;
                    None
                }
            }
            SignerRole::Author => {
                let entries = author_material(&signature.key_id)?;
                if entries.is_empty() {
                    Some(DroppedSignatureReason::AuthorKeyUnrecorded)
                } else {
                    verify_one_author_signature(incoming, signature, &entries)?;
                    None
                }
            }
            SignerRole::Ci | SignerRole::Audit => Some(DroppedSignatureReason::RoleNotVerifiable),
        };
        match drop_reason {
            Some(reason) => dropped.push(DroppedSignature {
                object_type: incoming.object_type,
                object_id,
                signer_role: signature.signer_role,
                key_id: signature.key_id.clone(),
                reason,
            }),
            None => {
                union.add_signature(signature.clone())?;
                adds_signatures = true;
            }
        }
    }
    Ok(Admission {
        envelope: union,
        adds_signatures,
        dropped,
    })
}

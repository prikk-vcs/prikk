//! RFC 115 Stage 3 (design-v1.md D1/D2/D5, §7/§8) — the patch-exchange artifact and accept path.
//!
//! **Representational, not frozen** (RFC 114 §3): this format carries objects whose identity is
//! already frozen, and carries no identity of its own. It may change in a later version with a
//! documented read path — the same asymmetry every repository-format and bundle-format transition
//! in this project already has (read what the past wrote, write only the present). That licence is
//! not permission to be careless: every byte still has a stated reason.
//!
//! **`PEXCH002` is emitted on export and accepted on import** (RFC 117 stage 3 bumped `PEXCH001` ->
//! `PEXCH002` to add a Tag section; `PEXCH001` is refused, not read -- see `artifact.rs`'s own doc).
//!
//! **Scope, stated plainly (handoff §1): this stage does not deliver a seal-from-accepted path.**
//! `seal` builds a block from the active WAL; an accepted patch is a written object that was never
//! in the WAL, and closing that gap is real design work this stage does not otherwise touch. What
//! lands here: receive patches, verify them, store them, and see exactly what you hold that is not
//! yet sealed. You cannot yet seal them.

use std::collections::{BTreeMap, BTreeSet};

use prikk_error::Result;
use prikk_object::{ObjectId, ObjectType, RecognitionClaimPayload, SignerRole};

use crate::foundation::container::decode_container_records;
use crate::foundation::fsutil::read_file_if_exists;
use crate::foundation::layout::{ContainerSlot, RepositoryLayout, persisted_object_types};
use crate::patch_set_digest::patch_ids_pending;
use crate::recognition_claim::verify_claim_signature;
use crate::trust::load_maintainer_trust_policy_or_empty;

mod accept;
mod artifact;
mod unaccept;

pub use accept::{
    AcceptOptions, AcceptReport, AcceptedAuthorSignature, ClaimSignatureVerification,
    accept_exchange_artifact, accept_exchange_artifact_streaming,
};
pub use artifact::{
    DEFAULT_EXCHANGE_ARTIFACT_MAX_OBJECT_BYTES, DEFAULT_EXCHANGE_ARTIFACT_MAX_OBJECT_COUNT,
    DEFAULT_EXCHANGE_ARTIFACT_MAX_TOTAL_BYTES, ExchangeExportReport, export_exchange_artifact,
};
pub use unaccept::{
    MissingPatch, SealedPatch, UnacceptDone, UnacceptOutcome, UnacceptRefusal, WhyNeeded,
    unaccept_patches,
};
// 0.56.0 step 1b (boundary-check, `exchange-subsystem`): `accepted_but_unsealed_patch_ids` and
// its sibling (renamed `patch_ids_pending` by 0.56.0 step 3g; `patch_ids_pending_excluding_
// received` at the time of this move) moved to `patch_set_digest` (not part of the exchange
// subsystem, so `show` may call them directly), re-exported here unchanged so every pre-existing
// caller inside this subsystem keeps resolving the same two names. Their own doc comments stayed
// at the new location, not duplicated here. (0.58.0 S2b: `seal_from_accepted` no longer calls it -- its batch plan selects against the
// ref's own history -- so only this subsystem's tests read it through this path.)
#[cfg(test)]
pub use crate::patch_set_digest::accepted_but_unsealed_patch_ids;

/// One recognition claim naming a pending patch (planeter letter 2026-10-21 §2; 0.56.0 step 1
/// part 1a; field names corrected in step 1b2's R1): the claim's own id (content-addressed, not a
/// payload field), the block it recognizes, the block(s) it declares as that block's own parents,
/// and that claim's own MAINTAINER signature outcome.
///
/// **`target_block_id` and `parent_block_ids` name the same two blocks `extract-report-v1`
/// (shipped 0.54.0) already names, under the same two names.** `target_block_id` is the claim's
/// own `RecognitionClaimPayload::block_id` -- the block it *recognizes*, the same meaning and the
/// same field name `extract-report-v1`'s own `target_block_id` carries. `parent_block_ids` is the
/// claim's own `RecognitionClaimPayload::parent_block_ids` -- the block(s) its patches are sealed
/// *onto*, the same meaning `extract-report-v1`'s own `claim_parent_block_id` carries, but as a
/// **list**, not a single id: `extract --claim` refuses a claim naming more than one parent
/// (there is no `mainline_parent_id` field to pick a mainline from), but a listing has no such
/// need to pick one -- it reports a merge-shaped claim rather than refusing one, so `[]` for a
/// root claim, one entry for an ordinary claim, two for a claim about a merge. (Step 1a named this
/// second field `parent_block_id`, singular, for the *first* block above -- the wrong block,
/// confusingly reusing a name `extract-report-v1` already used for the other one. Corrected here,
/// before any release; `order_claims_for_sealing`'s own batch ordering is unaffected, since it
/// reads `RecognitionClaimPayload::parent_block_ids` directly, never this summarized type.)
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PendingPatchClaim {
    /// The claim's own content-addressed id.
    pub claim_id: ObjectId,
    /// The block this claim recognizes (`RecognitionClaimPayload::block_id`) -- the same field
    /// and meaning as `extract-report-v1`'s own `target_block_id`.
    pub target_block_id: ObjectId,
    /// The block(s) this claim declares as `target_block_id`'s own parents
    /// (`RecognitionClaimPayload::parent_block_ids`) -- the same meaning as `extract-report-v1`'s
    /// own `claim_parent_block_id`, but as a list: `[]` for a root claim, one entry ordinarily,
    /// two for a claim about a merge. A listing reports a merge-shaped claim; it does not refuse
    /// one the way `extract --claim` does.
    pub parent_block_ids: Vec<ObjectId>,
    /// This claim's own MAINTAINER signature outcome -- reported, never gating. See
    /// [`PendingClaimSignatureOutcome`]'s own doc for why this is not plain
    /// [`ClaimSignatureVerification`].
    pub signature: PendingClaimSignatureOutcome,
}

/// `sync pending`'s own reporting of a claim's MAINTAINER signature outcome (0.56.0 step 1a2,
/// owner ruling "a reader reports a failed signature; it does not refuse the listing"). Carries
/// [`ClaimSignatureVerification`]'s own two outcomes unchanged, plus a third this reader alone
/// adds for the one case that type deliberately does not carry -- a signature that fails to
/// verify against a key this repository has *adopted*, i.e. a detected forgery.
/// [`ClaimSignatureVerification`] itself keeps exactly its own two variants: every gate
/// (`accept_exchange_artifact`, `seal_from_accepted_claim`) still refuses on that case via
/// `verify_claim_signature`'s `Err`, unchanged. This mapping exists only here, in the reader,
/// because a listing must show the operator *which* claim failed, not hide the whole listing
/// behind one forged claim's refusal.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PendingClaimSignatureOutcome {
    /// Mirrors [`ClaimSignatureVerification::Sound`].
    Sound {
        /// The MAINTAINER key id the signature named and verified against.
        key_id: String,
    },
    /// Mirrors [`ClaimSignatureVerification::Unverifiable`].
    Unverifiable {
        /// The MAINTAINER key id named, which this repository has not adopted.
        key_id: String,
    },
    /// `verify_claim_signature` returned `Err`: a signature naming an *adopted* key that failed
    /// to verify (a detected forgery), a MAINTAINER signature whose algorithm is not Ed25519, or
    /// no MAINTAINER-role signature present at all. `key_id` is the first MAINTAINER-role
    /// signature's own key id, when the claim's envelope carries one at all -- `None` only for
    /// the last case, where there is no signature to name a key from. `reason` is the refusal's
    /// own display text. **The one value a tool consuming this listing must treat as an alarm.**
    Invalid {
        /// The first MAINTAINER-role signature's key id, or `None` if the claim carries no
        /// MAINTAINER-role signature at all.
        key_id: Option<String>,
        /// `verify_claim_signature`'s own refusal text.
        reason: String,
    },
}

impl From<ClaimSignatureVerification> for PendingClaimSignatureOutcome {
    fn from(value: ClaimSignatureVerification) -> Self {
        match value {
            ClaimSignatureVerification::Sound { key_id } => Self::Sound { key_id },
            ClaimSignatureVerification::Unverifiable { key_id } => Self::Unverifiable { key_id },
        }
    }
}

/// The first MAINTAINER-role signature's own key id in `envelope`, if any -- used only to name a
/// `key_id` for [`PendingClaimSignatureOutcome::Invalid`] when `verify_claim_signature` itself
/// returns `Err` without a structured key id to reuse. Mirrors the same filter
/// `verify_claim_signature`'s own first pass over `envelope.signatures` applies.
fn first_maintainer_key_id(envelope: &prikk_object::ObjectEnvelope) -> Option<String> {
    envelope
        .signatures
        .iter()
        .find(|signature| signature.signer_role == SignerRole::Maintainer)
        .map(|signature| signature.key_id.clone())
}

/// One pending patch, with every recognition claim (held locally) that names it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PendingPatchEntry {
    /// The pending patch's own id.
    pub patch_id: ObjectId,
    /// Every held claim naming `patch_id`, sorted by claim id. **Never empty** (0.56.0 step 3g,
    /// A1 ruling): [`pending_patches_with_claims`]'s own base membership, `patch_ids_pending`, is
    /// itself defined as "named by a held claim," so every entry this function returns already
    /// has at least one. A patch no held claim names is `unclaimed`, not listed here at all --
    /// see `show::PatchState::Unclaimed`.
    pub claims: Vec<PendingPatchClaim>,
    /// The AUTHOR key id the patch names, and what this repository can say about it (0.60.0 J-3d; route 1's review surface): `None` for a patch with no AUTHOR
    /// signature or one this listing cannot read.
    pub author: Option<crate::PatchAuthor>,
}

/// `sync pending`'s own join (0.56.0 step 1 part 1a; planeter letter 2026-10-21 §2; membership
/// redefined 0.56.0 step 3g, A1 ruling): every patch `patch_ids_pending` reports, each with the
/// recognition claim(s) naming it.
///
/// **One pass over each container, never a pass over claims per pending patch.** Reuses
/// `patch_ids_pending`'s own three scans (held patches, held-Block-named, held-claim-named) for
/// the pending set, then makes exactly one further scan of the `RecognitionClaim` container --
/// the same container-walk shape [`crate::order_claims_for_sealing`]'s own sibling listing
/// (`seal_from_accepted.rs`'s private `enumerate_stored_claims`) uses, inlined here rather than
/// reused because this caller also needs each claim's own `ObjectEnvelope` (for
/// `verify_claim_signature`), which that function drops once it has computed a claim's id. Builds
/// the patch -> claims map in that single pass (for each claim, for each of its own `patch_ids`
/// that is in the pending set, append to that patch's own list) -- never re-scanned per patch.
///
/// **A patch no held claim names does not appear here at all, since 0.56.0 step 3g** (A1 ruling):
/// `patch_ids_pending`'s own membership already requires a held claim, so `sync-pending-v1`'s own
/// `"claims": []` can no longer occur -- every listed patch has at least one claim. Before this
/// round, such a patch appeared with `claims: []` (an exchange artifact's patch and
/// recognition-claim sections are independent, so a patch accepted without ever naming a claim
/// was ordinary, not an error); now it is `unclaimed`, reported only by `show`, not by this
/// listing.
///
/// **A claim's signature outcome is reported, never gated on -- see [`PendingClaimSignatureOutcome`]'s
/// own doc.** `verify_claim_signature`'s `Err` (a genuine forged signature under an adopted key, a
/// non-Ed25519 MAINTAINER signature, or none at all) is mapped to
/// [`PendingClaimSignatureOutcome::Invalid`] for that one claim, not propagated -- an unrelated
/// forged claim must not blind the whole listing to every other pending patch.
pub fn pending_patches_with_claims(layout: &RepositoryLayout) -> Result<Vec<PendingPatchEntry>> {
    debug_assert!(
        persisted_object_types().contains(&ObjectType::RecognitionClaim),
        "RecognitionClaim must remain a persisted, containerized object type"
    );

    let pending_ids = patch_ids_pending(layout)?;
    let pending_set: BTreeSet<ObjectId> = pending_ids.iter().copied().collect();
    // 0.72.0: a claim taken back (`prikk sync unaccept`) is no claim of a pending patch, even where another claim names the same patch.
    let taken_back = crate::unaccepted_log::taken_back_claims(layout)?;

    #[cfg(test)]
    let _whole_read_scope =
        crate::foundation::fsutil::whole_read_guard::declare("type-enumeration");
    let container_path = layout.container_slot_path(ObjectType::RecognitionClaim, ContainerSlot::A);
    let relative = layout.repository_relative(&container_path)?;
    let trust_policy = load_maintainer_trust_policy_or_empty(layout)?;
    let mut claims_by_patch: BTreeMap<ObjectId, Vec<PendingPatchClaim>> = BTreeMap::new();
    let mut seen: BTreeSet<ObjectId> = BTreeSet::new();
    if let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative)? {
        let replay = decode_container_records(ObjectType::RecognitionClaim, &bytes)?;
        for record in replay.records {
            let claim_id = record.envelope.object_id();
            if !seen.insert(claim_id) || taken_back.contains(&claim_id) {
                continue;
            }
            let payload =
                RecognitionClaimPayload::decode_canonical(&record.envelope.canonical_payload)?;
            let names_pending: Vec<ObjectId> = payload
                .patch_ids
                .iter()
                .copied()
                .filter(|patch_id| pending_set.contains(patch_id))
                .collect();
            if names_pending.is_empty() {
                continue;
            }
            // Only a claim naming at least one pending patch needs its signature checked here --
            // a claim naming no pending patch is irrelevant to this listing. A signature failure
            // is reported for this one claim (`Invalid`), never propagated: a forged claim must
            // not blind the listing to every other pending patch (0.56.0 step 1a2, R1).
            let signature = match verify_claim_signature(&record.envelope, &trust_policy) {
                Ok(outcome) => PendingClaimSignatureOutcome::from(outcome),
                Err(err) => PendingClaimSignatureOutcome::Invalid {
                    key_id: first_maintainer_key_id(&record.envelope),
                    reason: err.to_string(),
                },
            };
            for patch_id in names_pending {
                claims_by_patch
                    .entry(patch_id)
                    .or_default()
                    .push(PendingPatchClaim {
                        claim_id,
                        target_block_id: payload.block_id,
                        parent_block_ids: payload.parent_block_ids.clone(),
                        signature: signature.clone(),
                    });
            }
        }
    }
    for claims in claims_by_patch.values_mut() {
        claims.sort_by_key(|claim| claim.claim_id);
    }

    let mut authors = patch_authors(layout, &pending_ids)?;
    Ok(pending_ids
        .into_iter()
        .map(|patch_id| PendingPatchEntry {
            claims: claims_by_patch.remove(&patch_id).unwrap_or_default(),
            author: authors.remove(&patch_id),
            patch_id,
        })
        .collect())
}

/// The author key each of `patch_ids` names, and what this repository can say about it ([`crate::patch_author`]); **`patch_ids` are patches no held block names (the pending ones)**, which is
/// what lets a patch under a retired key read `retired` without asking where its point was (0.72.0); a patch this repository does not hold, or with no
/// AUTHOR signature, has no entry (0.60.0 J-3d: `sync pending`, text and JSON).
///
/// # Errors
/// Returns an error when the object store or the recorded author key material cannot be read.
pub fn patch_authors(
    layout: &RepositoryLayout,
    patch_ids: &[ObjectId],
) -> Result<std::collections::BTreeMap<ObjectId, crate::PatchAuthor>> {
    let reader = crate::object_store::ObjectReadSnapshot::open(layout)?;
    let judge = crate::author::author_retirement::RetirementJudge::open(layout)?;
    let mut authors = std::collections::BTreeMap::new();
    for patch_id in patch_ids {
        let Some(envelope) = crate::object_store::ObjectReader::read_typed(
            &reader,
            *patch_id,
            prikk_object::ObjectType::Patch,
        )?
        else {
            continue;
        };
        // `patch_ids` are the pending patches (no held block names them): no walk to read `retired` (0.72.0).
        if let Some(author) = crate::author::author_key_index::patch_author_judged(
            layout,
            &envelope,
            &judge,
            crate::author::author_retirement::Standing::NamedByNoBlock,
        )? {
            authors.insert(*patch_id, author);
        }
    }
    Ok(authors)
}

#[cfg(test)]
mod exchange_test_support;
#[cfg(test)]
mod tests;

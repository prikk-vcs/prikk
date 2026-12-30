//! RFC 117 stage 3 §3/§4 (`stage-3-tag-travel-and-adoption-handoff-v1.md`) -- what a repository does
//! with a Tag object once it has arrived via `accept_exchange_artifact`, short of adopting it.
//!
//! **T4: sync does not mint tags.** A received Tag object is stored and reportable (`accept.rs`
//! writes it and verifies its own MAINTAINER signature, never gating on the outcome -- the same
//! treatment a recognition claim already gets); this module is the separate, explicit act that turns
//! one into a local tag under the receiver's own key. **The sender's tag and the receiver's tag are
//! different objects with the same global identity** -- the same relationship their blocks already
//! have (RFC 115 design D2's block-identity argument, one object over): a locally re-signed Tag
//! carries a different `author_key_id` and therefore a different signature, so it is a different
//! `ObjectId`, even though its `patch_set_digest`/`patch_count` name the identical patch set.
//!
//! **"Received" has no new container.** Mirrors `patch_exchange.rs`'s own
//! `accepted_but_unsealed_patch_ids` precedent exactly, narrowed to a different object type: a
//! received tag is simply a `Tag` object present in this repository's store that no local `tags/*`
//! ref currently targets. A locally-created tag is always the target of its own `tags/*` `RefState`
//! by construction (`create_local_tag` writes both together, under one signer) -- so this is computed
//! fresh on every call, never persisted as its own pending-state container.

use std::collections::BTreeSet;

use prikk_error::{PrikkError, Result};
use prikk_object::{
    CanonicalEncode, ObjectEnvelope, ObjectId, ObjectType, RefKind, RefStatePayload,
    RefUpdatePayload, Signature, SignatureAlgorithm, SignerRole, TagPayload,
};

use crate::foundation::container::decode_container_records;
use crate::foundation::fsutil::read_file_if_exists;
use crate::foundation::layout::{ContainerSlot, RepositoryLayout, persisted_object_types};
use crate::maintainer_signing::{MaintainerSigner, maintainer_signature};
use crate::object_store::{ObjectReadSnapshot, ObjectReader, ObjectWriteSession, ObjectWriter};
use crate::patch_set_digest::{PatchSetDigest, PatchSetResolution, resolve_patch_set_digest};
use crate::refs::{RefPublication, RefStore, validate_local_tag_ref};
use crate::trust::{GatedOperation, MaintainerTrustPolicy, verify_signer_trusted};

/// 0.73.0 part 3: what is the matter with a received tag whose patch set no branch here holds, and what helps. **One pair of sentences** for `sync adopt-tag`'s refusal and for the line `sync tags`
/// prints, so that they say the same. It is no integrity error: the index is sound and nothing is damaged; the history the tag names has not been brought here.
pub const TAG_HISTORY_NOT_HERE: &str = "no branch here holds the history the tag names";
/// What helps, for [`TAG_HISTORY_NOT_HERE`]: the branch that holds the tag's history must be here first.
pub const TAG_HISTORY_WAY: &str = "bring the branch that holds that history here first (`prikk bundle import --input <file> --adopt` of a bundle of it, or `prikk sync seal` for work taken in with `prikk sync accept`), then adopt the tag";

/// The outcome of checking one received `Tag` object's own MAINTAINER signature. Shaped identically
/// to `ClaimSignatureVerification` and for the same reason (design T6 point 3, T3): **never gating**.
/// A tag naming a `key_id` this repository has not adopted still accepts -- it reads `Unverifiable`,
/// never `Sound`, and does not by itself refuse. Only a signature that fails to verify against a
/// `key_id` this repository *has* adopted refuses (a forged tag under a locally-trusted identity is
/// an integrity failure, not a trust question).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagSignatureVerification {
    /// The signature verifies against a `key_id` this repository has adopted as a trusted
    /// maintainer.
    Sound {
        /// The MAINTAINER key id the signature named and verified against.
        key_id: String,
    },
    /// This repository has not adopted `key_id`, so the signature cannot be checked. Not a failure
    /// and not by itself a refusal -- see the type doc.
    Unverifiable {
        /// The MAINTAINER key id named, which this repository has not adopted.
        key_id: String,
    },
}

/// Verify `envelope`'s own MAINTAINER signature against `trust_policy`. The Tag-object counterpart of
/// `recognition_claim::verify_claim_signature` -- same shape, same reasoning, restated here because
/// the two object types carry no common signed-envelope verification helper (each is its own module
/// for its own reasons throughout this crate; see `AuthorSignatureVerification`'s own precedent for
/// why a third near-identical copy is not shared token-for-token). Refuses (`Err`) if `envelope`
/// carries no MAINTAINER signature at all, if the signature's algorithm is not Ed25519, or if it
/// fails to verify against an *adopted* key; reads `Unverifiable` rather than refusing when `key_id`
/// is simply not adopted.
pub(crate) fn verify_tag_signature(
    envelope: &ObjectEnvelope,
    trust_policy: &MaintainerTrustPolicy,
) -> Result<TagSignatureVerification> {
    let tag_id = envelope.object_id();
    // RFC 156 Stage 1: every MAINTAINER signature, not only the first. Any that is not Ed25519, or
    // that names an adopted key and does not verify against it, refuses; the answer names the first
    // adopted signer that verified, or — when none is adopted — the first signer.
    let mut first_key_id: Option<String> = None;
    let mut first_sound: Option<String> = None;
    for signature in envelope
        .signatures
        .iter()
        .filter(|signature| signature.signer_role == SignerRole::Maintainer)
    {
        if first_key_id.is_none() {
            first_key_id = Some(signature.key_id.clone());
        }
        if signature.algorithm != SignatureAlgorithm::Ed25519 {
            return Err(PrikkError::InvalidSignature(format!(
                "tag {tag_id} MAINTAINER signature is not Ed25519"
            )));
        }
        let Some(adopted) = trust_policy
            .keys
            .iter()
            .find(|adopted| adopted.key_id == signature.key_id)
        else {
            continue;
        };
        let preimage = Signature::signed_bytes(
            SignatureAlgorithm::Ed25519,
            envelope.object_type,
            tag_id,
            SignerRole::Maintainer,
            &signature.key_id,
        )?;
        if prikk_crypto::verify_ed25519(&adopted.public_key, &preimage, &signature.signature_bytes)
            .is_err()
        {
            return Err(PrikkError::InvalidSignature(format!(
                "tag {tag_id} MAINTAINER signature does not verify against \
                 adopted key {}",
                signature.key_id
            )));
        }
        if first_sound.is_none() {
            first_sound = Some(signature.key_id.clone());
        }
    }
    let Some(first_key_id) = first_key_id else {
        return Err(PrikkError::Integrity(format!(
            "tag {tag_id} carries no MAINTAINER signature -- a tag is, by definition, signed by \
             its author's maintainer key"
        )));
    };
    Ok(match first_sound {
        Some(key_id) => TagSignatureVerification::Sound { key_id },
        None => TagSignatureVerification::Unverifiable {
            key_id: first_key_id,
        },
    })
}

/// Every `Tag` object present in this repository that no local `tags/*` ref currently targets --
/// "received but not (yet) adopted," computed fresh on every call. See the module doc for why this
/// carries no new persisted state.
pub fn received_tag_ids(layout: &RepositoryLayout) -> Result<Vec<ObjectId>> {
    debug_assert!(
        persisted_object_types().contains(&ObjectType::Tag),
        "Tag must remain a persisted, containerized object type"
    );

    #[cfg(test)]
    let _whole_read_scope =
        crate::foundation::fsutil::whole_read_guard::declare("type-enumeration");
    let container_path = layout.container_slot_path(ObjectType::Tag, ContainerSlot::A);
    let relative = layout.repository_relative(&container_path)?;
    let mut all_tag_ids: BTreeSet<ObjectId> = BTreeSet::new();
    // The Tag each container record holds, as the scan read it: a Tag whose record is written and whose index entry is not yet is in this scan and
    // not in the snapshot opened below (a write makes the record durable, then the index entry), and the candidate check below reads its name here.
    let mut scanned: std::collections::BTreeMap<ObjectId, prikk_object::ObjectEnvelope> =
        std::collections::BTreeMap::new();
    if let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative)? {
        let replay = decode_container_records(ObjectType::Tag, &bytes)?;
        for record in replay.records {
            let id = record.envelope.object_id();
            all_tag_ids.insert(id);
            scanned.insert(id, record.envelope);
        }
    }

    // 0.59.0 RS2b: the pointers are read before the snapshot opens (the Tag container scan above stays first: "held and no ref targets it" reads
    // the later-written store, the pointers, last).
    let pointers = RefStore::new(layout.clone()).list_ref_pointers()?;
    let object_store = ObjectReadSnapshot::open(layout)?;
    let mut locally_targeted: BTreeSet<ObjectId> = BTreeSet::new();
    for pointer in pointers {
        let ref_state_envelope = object_store
            .read_typed(pointer.ref_state_id, ObjectType::RefState)?
            .ok_or_else(|| {
                crate::refs::missing_ref_state(
                    layout,
                    Some(&pointer.ref_name),
                    pointer.ref_state_id,
                )
            })?;
        let ref_state_payload = RefStatePayload::decode_canonical(
            &ref_state_envelope.canonical_payload,
            ref_state_envelope.schema_version,
        )?;
        if ref_state_payload.kind == RefKind::Tag {
            locally_targeted.insert(ref_state_payload.target_object_id);
        }
    }

    // 0.59.0 RS2c: "held and no ref targets it" is also a tag **being created here**: its Tag object is written before its pointer. The candidate ref
    // is the tag's own name (`create_local_tag` and `adopt_tag` publish `tags/<name>`). The pattern is F2's: the answer so far (no ref targets it), then
    // the candidate's lock (a holder that is another running process: a local tag in flight), then the pointers **again** -- a publication that finished
    // between the first read and the lock check has released its lock and written its pointer, and is a local tag, not a received one.
    let mut candidates = Vec::new();
    for tag_id in all_tag_ids.difference(&locally_targeted).copied() {
        let in_flight = match scanned.get(&tag_id) {
            Some(envelope) => TagPayload::decode_canonical(&envelope.canonical_payload)
                .ok()
                .and_then(|payload| validate_local_tag_ref(&payload.name).ok())
                .map(|candidate| crate::refs::in_flight::ref_publisher_running(layout, &candidate))
                .transpose()?
                .unwrap_or(false),
            None => false,
        };
        if !in_flight {
            candidates.push(tag_id);
        }
    }
    if candidates.is_empty() {
        return Ok(candidates);
    }
    let live = crate::object_store::FileObjectStore::new(layout.clone());
    let mut targeted_now: BTreeSet<ObjectId> = BTreeSet::new();
    for pointer in RefStore::new(layout.clone()).list_ref_pointers()? {
        let Some(envelope) = live.read_typed(pointer.ref_state_id, ObjectType::RefState)? else {
            continue;
        };
        let payload = RefStatePayload::decode_canonical(
            &envelope.canonical_payload,
            envelope.schema_version,
        )?;
        if payload.kind == RefKind::Tag {
            targeted_now.insert(payload.target_object_id);
        }
    }
    candidates.retain(|tag_id| !targeted_now.contains(tag_id));
    Ok(candidates)
}

/// One received tag's own name, signature outcome, and resolution state (`prikk sync tags`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedTagSummary {
    /// The received `Tag` object's own id.
    pub tag_id: ObjectId,
    /// The tag's own claimed name (`TagPayload.name`) -- untrusted, attacker-controlled data; never
    /// used to address a local ref without going through `validate_local_tag_ref` first (`adopt_tag`
    /// does exactly that).
    pub name: String,
    /// The tag's own MAINTAINER signature outcome, checked against this repository's *current*
    /// trust policy (live, not frozen at accept time -- policy can change between accept and query).
    pub signature_outcome: TagSignatureVerification,
    /// Whether the local repository currently holds a block with this tag's exact patch set.
    pub resolution: ReceivedTagResolution,
}

/// The resolution half of [`ReceivedTagSummary`] -- the same three states RFC 117 T2 already
/// distinguishes, restated here because [`resolve_patch_set_digest`] reports ambiguity as an `Err`
/// (a refusal to pick, appropriate for a caller about to act on it) where a listing command instead
/// wants it as a value to display alongside every other row, not a reason to abort the whole list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReceivedTagResolution {
    /// Resolves to exactly this local block.
    Resolved(ObjectId),
    /// Not held locally yet -- ordinary, not a failure (T2).
    NotHeld,
    /// Two or more local blocks share this patch set; `detail` names them (`resolve_patch_set_digest`'s
    /// own refusal message, carried through unchanged).
    Ambiguous {
        /// The refusal detail, naming every candidate.
        detail: String,
    },
}

/// List every received tag (`received_tag_ids`) with its name, live signature outcome, and current
/// resolution state -- the read side of `prikk sync tags`.
pub fn list_received_tags(layout: &RepositoryLayout) -> Result<Vec<ReceivedTagSummary>> {
    // 0.59.0 RS2b: the Tag ids are enumerated first and the snapshot opened after, so it holds every Tag that was listed.
    let tag_ids = received_tag_ids(layout)?;
    let object_store = ObjectReadSnapshot::open(layout)?;
    let trust_policy = crate::trust::load_maintainer_trust_policy_or_empty(layout)?;
    let mut summaries = Vec::new();
    for tag_id in tag_ids {
        let envelope = object_store
            .read_typed(tag_id, ObjectType::Tag)?
            .ok_or_else(|| PrikkError::Integrity(format!("missing Tag object: {tag_id}")))?;
        let payload = TagPayload::decode_canonical(&envelope.canonical_payload)?;
        let signature_outcome = verify_tag_signature(&envelope, &trust_policy)?;
        let resolution =
            match resolve_patch_set_digest(layout, payload.patch_set_digest, payload.patch_count) {
                Ok(PatchSetResolution::Resolved(block_id)) => {
                    ReceivedTagResolution::Resolved(block_id)
                }
                Ok(PatchSetResolution::NotHeld) => ReceivedTagResolution::NotHeld,
                Err(err) => ReceivedTagResolution::Ambiguous {
                    detail: err.to_string(),
                },
            };
        summaries.push(ReceivedTagSummary {
            tag_id,
            name: payload.name,
            signature_outcome,
            resolution,
        });
    }
    Ok(summaries)
}

/// A local tag freshly created by [`create_local_tag`] or [`adopt_tag`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTagCreation {
    /// The newly written `Tag` object's id.
    pub tag_object_id: ObjectId,
    /// The published `RefState` id.
    pub ref_state_id: ObjectId,
}

/// Create and publish a local, receiver-signed (or locally-signed) `Tag` at `requested_ref_name`,
/// naming `target_block_id` with the given `patch_set_digest`/`patch_count` -- the one place a
/// `Tag` object and its `tags/*` ref are ever written, so both `prikk tag create` (`prikk-cli`) and
/// [`adopt_tag`] go through this rather than each carrying its own copy of the write+publish shape.
/// Validates `requested_ref_name` itself (`validate_local_tag_ref`) rather than trusting a caller to
/// have already done so -- one caller's `requested_ref_name` is untrusted, attacker-controlled data
/// (a received tag's own claimed name), so this is the trust boundary, not a redundant re-check.
/// Refuses if a ref of that name already exists, the same "create-once" rule `prikk tag create`
/// already enforces. **The target is judged as a block** (a received tag's, or a block named by id); [`create_local_tag_from`] is for a
/// target named as a local branch.
#[allow(clippy::too_many_arguments)]
pub fn create_local_tag(
    layout: &RepositoryLayout,
    object_store: &mut ObjectWriteSession,
    requested_ref_name: &str,
    target_block_id: ObjectId,
    message: Option<String>,
    patch_set_digest: PatchSetDigest,
    patch_count: u64,
    signer: &impl MaintainerSigner,
) -> Result<LocalTagCreation> {
    create_local_tag_from(
        layout,
        object_store,
        requested_ref_name,
        target_block_id,
        (
            crate::history_gate::Behind::Block(target_block_id),
            crate::history_gate::Building::Block(target_block_id),
        ),
        message,
        patch_set_digest,
        patch_count,
        signer,
    )
}

/// [`create_local_tag`], with what the tag is built on, and the words for it, said by the caller (0.67.0 T1): **a name is judged by the states that put it there; a
/// block id by the block.** `prikk tag create --target heads/<name>` passes the branch's `RefState` (`Behind::Branch`), as `branch create
/// --from heads/<name>` judges it, named `Building::Branch`; a block id, and a received tag (`sync adopt-tag`), pass `Behind::Block(target_block_id)`
/// and `Building::Block(target_block_id)`.
///
/// # Errors
/// As [`create_local_tag`]'s.
#[allow(clippy::too_many_arguments)]
pub fn create_local_tag_from(
    layout: &RepositoryLayout,
    object_store: &mut ObjectWriteSession,
    requested_ref_name: &str,
    target_block_id: ObjectId,
    built_on: (
        crate::history_gate::Behind,
        crate::history_gate::Building<'_>,
    ),
    message: Option<String>,
    patch_set_digest: PatchSetDigest,
    patch_count: u64,
    signer: &impl MaintainerSigner,
) -> Result<LocalTagCreation> {
    layout.require_current_format()?;
    let canonical = validate_local_tag_ref(requested_ref_name)?;
    // RFC 165 R3 (C3): refuse while another ref's publication is incomplete, before any write --
    // `canonical` excluded, since this call is the thing that would resolve its own state (covers
    // both `tag create` and `sync adopt-tag`, which reaches this function too).
    crate::refs::ensure_may_publish(layout, &canonical).map_err(|error| {
        // 019 §5.2: name `ref complete` only when *another* ref's own refusal is a genuine N3 lead.
        if matches!(&error, PrikkError::IncompletePublication(_)) {
            crate::ref_completion::incomplete_publication_refusal_naming_any_lead(
                layout,
                Some(&canonical),
            )
            .unwrap_or(error)
        } else {
            error
        }
    })?;
    let ref_store = RefStore::new(layout.clone());
    if ref_store.read_current_ref_state_id(&canonical)?.is_some() {
        // RFC 165 R4 item 5: `ensure_may_publish` above excludes `canonical`, so a crashed
        // publication for this exact ref (via `tag create` or `sync adopt-tag`, both of which reach
        // this function) reads as a pointer already present here, not as the precondition refusing
        // -- name the way out instead of the permanent "already exists".
        match crate::ref_completion::plan_ref_completion(layout, &canonical)? {
            Ok(_) => {
                return Err(PrikkError::Precondition(format!(
                    "tag {canonical} has an interrupted publication; {}",
                    crate::ref_completion::complete_publication_step(&canonical, None)
                )));
            }
            // 0.58.0 F2: the publisher is running; this is neither "already exists" nor an interrupted publication.
            Err(
                refusal @ (crate::ref_completion::CompletionRefusal::PublicationInFlight(_)
                | crate::ref_completion::CompletionRefusal::PublicationChanging),
            ) => {
                return Err(PrikkError::Precondition(format!("{canonical} {refusal}")));
            }
            Err(_) => {}
        }
        return Err(PrikkError::Integrity(format!(
            "tag {canonical} already exists"
        )));
    }
    // RFC 164 Rule D: the pointer index's own tail check, before the Tag object write just below --
    // previously this ref's own pointer-index tail was not checked until `publish_with_object_store`
    // (`publish_locked`'s own `Ready`-branch-only call), by which point the Tag object (and, for
    // `sync adopt-tag`, everything its own caller already wrote) was already durably written, for
    // nothing (a refused publication left it unreferenced, not undone). The `read_current_ref_state_id`
    // call just above already reads the pointer index too (and so already refuses on damage via
    // `has_item_failure()`); this call adds the tail half.
    ref_store.ensure_pointer_index_has_no_tail(&canonical)?;
    // 0.66.0: nothing is built on history the repository no longer trusts. Asked before the first write (the Tag object below).
    let judged = crate::history_gate::ensure_may_build_on(
        layout,
        &crate::FileObjectStore::new(layout.clone()),
        &format!("create {canonical}"),
        &[built_on],
    )?;

    // 0.59.0 RS2d: **the ref's lock is taken before the Tag object is written** and the publication runs under it. The Tag is visible to a reader
    // (`received_tag_ids`: "held, and no ref targets it") from the moment its container record is written; with the lock held from before that
    // write, a reader that finds such a Tag can ask the ref's lock whether it is being published here -- it used to be held only from `publish`,
    // after the write. The order is the one `publish_locked` already has: the ref's lock, then the object store and the containers. The checks above
    // read the ref's own lock (`plan_ref_completion`), so they run before this one.
    let ref_lock = crate::lock::RefLock::acquire(layout, &canonical)?;
    let tag_payload = TagPayload {
        name: canonical.clone(),
        target_block_id,
        message,
        created_at: 0,
        author_key_id: signer.key_id().to_string(),
        patch_set_digest,
        patch_count,
    };
    let tag_envelope = signed_envelope(
        ObjectType::Tag,
        1,
        tag_payload.to_canonical_bytes()?,
        signer,
    )?;
    let tag_object_id = object_store.write_object(&tag_envelope)?;
    #[cfg(test)]
    crate::refs::view_hooks::run("tag-written");

    let ref_state_payload = RefStatePayload {
        ref_name: canonical.clone(),
        kind: RefKind::Tag,
        target_object_id: tag_object_id,
        update_seq: 1,
        previous_ref_state_id: None,
        required_attestation_ids: Vec::new(),
        closed: false,
    };
    let ref_state_envelope = signed_envelope(
        ObjectType::RefState,
        1,
        ref_state_payload.to_canonical_bytes()?,
        signer,
    )?;
    let ref_state_id = ref_state_envelope.object_id();
    let ref_update_payload = RefUpdatePayload {
        ref_name: canonical.clone(),
        old_ref_state_id: None,
        new_ref_state_id: ref_state_id,
        new_target_object_id: tag_object_id,
        update_seq: 1,
        created_at: 0,
        author_key_id: signer.key_id().to_string(),
    };
    let ref_update_envelope = signed_envelope(
        ObjectType::RefUpdate,
        1,
        ref_update_payload.to_canonical_bytes()?,
        signer,
    )?;
    let publication = RefPublication {
        ref_name: canonical,
        expected_previous_ref_state_id: None,
        ref_state: ref_state_envelope,
        ref_update: ref_update_envelope,
    };
    let published_ref_state_id = ref_store.publish_with_object_store_under_held_ref_lock(
        object_store,
        &publication,
        ref_lock,
    )?;
    // The ref's lock is gone with the publication, so the active lock can be taken (a tag holds none).
    judged.published_unlocked(layout, &[]);

    Ok(LocalTagCreation {
        tag_object_id,
        ref_state_id: published_ref_state_id,
    })
}

fn signed_envelope(
    object_type: ObjectType,
    schema_version: u32,
    canonical_payload: Vec<u8>,
    signer: &impl MaintainerSigner,
) -> Result<ObjectEnvelope> {
    let mut envelope = ObjectEnvelope::unsigned(object_type, schema_version, canonical_payload);
    let object_id = envelope.object_id();
    envelope.add_signature(maintainer_signature(signer, object_type, object_id)?)?;
    Ok(envelope)
}

/// RFC 117 T4, the ruling this whole module exists to implement correctly: **adoption is the
/// receiver's own signed act, never conjured from someone else's assertion.** Resolves the one
/// received tag named `requested_name` (`validate_local_tag_ref`-canonicalized first, since a
/// received tag's own claimed name is untrusted) to a local block via stage 2's
/// `resolve_patch_set_digest`, then creates a **local** `Tag` naming that block, the identical
/// `patch_set_digest`/`patch_count`, signed under `signer`'s own key via [`create_local_tag`] -- the
/// ordinary tag-creation path, not a parallel one.
///
/// **Refuses, never picks:** no received tag by that name (0 candidates); more than one received tag
/// claims that name (ambiguous by name -- an implementation choice this module makes, distinct from
/// and in addition to T2's own patch-set ambiguity refusal, in the same "never picked, never
/// defaulted" spirit the rest of this arc keeps); the patch set is `NotHeld` locally; or the patch set
/// resolves to more than one local block (T2's own ambiguity refusal, propagated unchanged, already
/// naming every candidate).
///
/// **Does not gate on the received tag's own signature outcome.** `verify_tag_signature`'s result is
/// reported by `sync tags`/`accept`, never checked here -- the receiver's local tag is the receiver's
/// own assertion, verified against the receiver's own object store (the local block genuinely holds
/// this exact patch set); whether the *sender's* signature was `Sound` or `Unverifiable` says nothing
/// about that. `verify_signer_trusted` still gates, the same as `prikk tag create` -- that check is
/// about the *receiver's own* signer, not the received tag's.
pub fn adopt_tag(
    layout: &RepositoryLayout,
    requested_name: &str,
    signer: &impl MaintainerSigner,
) -> Result<LocalTagCreation> {
    let canonical = validate_local_tag_ref(requested_name)?;
    let tag_ids = received_tag_ids(layout)?;
    let object_store = ObjectReadSnapshot::open(layout)?;

    let mut matching: Vec<(ObjectId, TagPayload)> = Vec::new();
    for tag_id in tag_ids {
        let envelope = object_store
            .read_typed(tag_id, ObjectType::Tag)?
            .ok_or_else(|| PrikkError::Integrity(format!("missing Tag object: {tag_id}")))?;
        let payload = TagPayload::decode_canonical(&envelope.canonical_payload)?;
        if payload.name == canonical {
            matching.push((tag_id, payload));
        }
    }

    let (source_tag_id, source_payload) = match matching.len() {
        0 => {
            return Err(PrikkError::Integrity(format!(
                "no received tag named {canonical} -- nothing to adopt"
            )));
        }
        1 => matching.pop().ok_or_else(|| {
            PrikkError::Integrity(
                "adopt_tag: exactly one match reported but none present -- internal inconsistency"
                    .to_string(),
            )
        })?,
        _ => {
            let ids = matching
                .iter()
                .map(|(id, _)| id.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(PrikkError::Integrity(format!(
                "{} received tags are named {canonical}, refusing to pick: {ids}",
                matching.len()
            )));
        }
    };

    let local_block_id = match resolve_patch_set_digest(
        layout,
        source_payload.patch_set_digest,
        source_payload.patch_count,
    )? {
        PatchSetResolution::NotHeld => {
            // 0.73.0 part 3: nothing is damaged and no integrity check failed, so this is a precondition, and the sentence says what helps.
            return Err(PrikkError::Precondition(format!(
                "received tag {canonical} ({source_tag_id})'s patch set is not held locally yet -- {TAG_HISTORY_NOT_HERE}. Nothing is damaged: {TAG_HISTORY_WAY}"
            )));
        }
        PatchSetResolution::Resolved(block_id) => block_id,
    };

    verify_signer_trusted(layout, signer, GatedOperation::SyncAdoptTag)?;

    let mut write_session = ObjectWriteSession::open(layout)?;
    create_local_tag(
        layout,
        &mut write_session,
        &canonical,
        local_block_id,
        source_payload.message,
        source_payload.patch_set_digest,
        source_payload.patch_count,
        signer,
    )
}

#[cfg(test)]
mod tests;

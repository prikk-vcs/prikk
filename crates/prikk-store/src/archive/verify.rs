//! RFC 155 implementation handoff, Part V: a streaming, read-only verifier for `PREPO001` archives
//! (§9.4). Checks structure (the trailing manifest, found by seeking to the fixed end trailer, never
//! scanning), reference closure (two passes over the object sections, with an id set -- memory
//! bounded by object *count*, never by archive bytes, §9.2), and every signature against the
//! archive's own carried author/maintainer material, held in memory (small key material, not
//! content, §9.4). Reports *"internally consistent"*, never *"trusted"* -- trust is the receiver's
//! own adopted set, checked only after import, never against this archive's carried record.
//!
//! **Writes nothing, on any exit path.** This module never opens a file for writing and never
//! creates a scratch directory; every check is a read against the caller's own `source`.
//!
//! **A section's kind is never a path.** [`ArchiveSectionKind::from_wire_code`] maps a numeric code
//! to one of a fixed, closed set of variants; nothing here ever turns a carried byte into a
//! `Path`/`PathBuf`. An unknown, duplicated, or missing section kind is refused by name, before a
//! single body byte is read -- `validate_manifest_shape` runs immediately after the manifest itself
//! decodes, strictly before any section body is touched.
//!
//! **Why this reuses, rather than re-derives, three existing checks**: `verify_trusted_publication_
//! envelope` (`trust.rs`) and `verify_author_signatures_with` (`author_key_index.rs`) are the exact
//! functions a *local repository's own* `verify_repository` already calls -- the only thing that
//! changes here is which `MaintainerTrustPolicy`/author-material lookup backs them (the archive's own
//! carried sections, decoded in memory, never the local repository's). Reusing them unchanged is what
//! makes this "not a new cryptographic mechanism" (§9.4's own framing), and is also why Part I-A's own
//! stage 0 can reuse this module's own `verify_archive` directly, not a copy.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

use prikk_error::{PrikkError, Result};
use prikk_hash::IncrementalSha256;
use prikk_object::{BlockPayload, ObjectEnvelope, ObjectId, ObjectType, SignerRole};

use crate::author::author_key_index::{
    AuthorKeyEntry, decode_author_key_records, verify_one_author_signature,
};
use crate::bundle::DEFAULT_BUNDLE_MAX_OBJECT_BYTES;
use crate::foundation::byte_cursor::ByteCursor;
use crate::foundation::container::{ContainerRecordStatus, decode_frames_with};
use crate::foundation::frame_source::{FrameSource, SectionFrameSource};
use crate::foundation::layout::persisted_object_types;
use crate::object_store::ObjectReader;
use crate::received::received_index::{
    ReceivedIndexEntry, decode_received_index_entries_for_resolver, reduce_received_index_entries,
};
use crate::refs::verify::{PointerState, classify_ref_items, read_logs, read_one_pointer_entry};
use crate::refs::{
    DecodedRefLog, PointerIndexEntry, decode_pointer_index_entries_for_resolver,
    decode_ref_container_records, reduce_pointer_index_entries,
};
use crate::trust::{
    AdoptedMaintainerKey, MaintainerTrustPolicy, PublicationSignatureOutcome,
    verify_trusted_publication_envelope_with_outcomes,
};
use crate::trust_index::{decode_trust_key_records, decode_trust_policy_records};
use crate::verify::reachability::expand_frontier_classified;
use crate::verify::verify_received_ref_state;

use super::{
    ARCHIVE_MAGIC, ArchiveSectionKind, END_TRAILER_MAGIC, MANIFEST_MAGIC, ManifestEntry,
    SECTION_MAGIC,
};

/// Sanity bound on the manifest's own declared section count, checked before a `Vec` of that
/// capacity is ever requested (DC-86 discipline) -- real archives always declare exactly 13; this
/// guards an adversarial or corrupt manifest from forcing a large allocation on the strength of one
/// `u64` nobody has checked yet.
const MAX_MANIFEST_ENTRIES: u64 = 10_000;
/// Sanity bound on the manifest body's own declared byte length, checked before it is read into
/// memory -- the manifest is bounded by section *count*, never by archive bytes (§9.2), so a real
/// manifest is a few hundred bytes; this is generous headroom, not a working estimate.
const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;
/// Sanity bound on the three small, carried key-material sections (maintainer keys, the trust
/// policy, author keys), checked before any of them is decoded wholly into memory -- they are
/// bounded by key/policy count, never by repository content size, so a real one is at most a few
/// hundred KiB even for a repository with thousands of distinct keys.
const MAX_SMALL_SECTION_BYTES: u64 = 64 * 1024 * 1024;
/// Magic(8) + manifest_offset(8) + manifest_length(8) + manifest_checksum(32). V2's own fix: the
/// checksum field, so the manifest itself is checked before any of its fields are trusted.
const END_TRAILER_LEN_USIZE: usize = 56;
const SECTION_HEADER_LEN: usize = 18;

/// One maintainer key this archive carries -- listed, never adopted (§9.1/§9.4/§9.8): *"carried, not
/// adopted"*.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CarriedMaintainerKeySummary {
    /// The adopted maintainer key id, as carried.
    pub key_id: String,
    /// The key's own public key, lowercase hex.
    pub public_key_hex: String,
}

/// One `Block`'s own missing, reachability-exempt reference (0.52.0 step 0, Part C1 round 2, finding
/// C1-4): structured, not a pre-formatted string, so a caller can print it with the store's own
/// `crate::verify` warning shape instead of inventing a second wording. Harmless by construction --
/// see [`ArchiveVerifyReport::unreferenced_remnants`]'s own doc for why.
/// Field names match the store's own [`UnreferencedRemnant`](crate::UnreferencedRemnant) (same
/// RFC 164 Rule E concept, carried by the archive instead of the live repository) so a caller already familiar
/// with one reads the other without translation. Named distinctly (0.55.0 step 1 item 4,
/// release-0.54.0 prep P1 review R5) because the two are not the same type -- this one has no
/// `owner_object_type`/`missing_object_type` fields, the live repository's own `Block`/`RefState`
/// distinction the archive's own flat object model has no counterpart for -- and both are now
/// re-exported from this crate's own root, where two identically-named public types could not
/// coexist.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ArchiveUnreferencedRemnant {
    /// The `Block` that holds the missing reference.
    pub owner_object_id: ObjectId,
    /// Which of the `Block`'s own three reachability-gated reference kinds is missing: `"parent
    /// block"`, `"block patch"`, or `"snapshot blob"`.
    pub missing_role: String,
    /// The id this `Block` names, that this archive does not carry.
    pub missing_object_id: ObjectId,
}

/// A content the history needs and this archive does not carry (0.72.0 Series 1b): a `Blob` that a reachable `Patch` names as the content it creates or replaces, or that a
/// reachable checkpoint's snapshot manifest names. **Not damage of the archive** -- the store never checked these references on a sealed patch, and the archive may be somebody's only
/// backup -- so it is never part of [`ArchiveVerifyReport::is_internally_consistent`], and an import of it still succeeds. The old content a file delete records is *not* listed: it is
/// named, not needed (0.71.0).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ArchiveMissingContent {
    /// The `Blob` the history needs and the archive does not carry.
    pub object_id: ObjectId,
    /// The first (by id) object that needs it: a `Patch`, or the snapshot `Blob` of a checkpoint.
    pub needed_by: ObjectId,
    /// `"patch"` or `"snapshot manifest"`.
    pub needed_by_kind: &'static str,
    /// For a snapshot manifest: the reachable `Block` whose snapshot it is.
    pub block_id: Option<ObjectId>,
    /// How many carried objects (reachable ones) name it.
    pub needed_by_count: usize,
}

/// Summary of an archive verify (§9.4). Never claims trust: see [`Self::note`] and
/// [`Self::is_internally_consistent`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ArchiveVerifyReport {
    /// The on-disk repository format the archive's own manifest declares.
    pub repository_format: u32,
    /// The exporting build's own version, as carried in the manifest.
    pub tool_version: String,
    /// Every section decoded, every checksum matched, and the fixed set of thirteen section kinds
    /// was present exactly once each.
    pub structurally_sound: bool,
    /// Every reference the store itself would also require resolves to an id this archive carries
    /// (0.52.0 step 0, Part C1, correcting a post-0.51.0 finding: the archive used to require
    /// *every* reference of every object, stricter than the store's own standing design). A `Tag`'s
    /// own target, a `RefState`'s own target and required attestations (and, only for a received
    /// ref's own current tip, its previous state), and an `Attestation`'s own target when some
    /// `RefState` actually requires it: required unconditionally, damage if missing. A `Block`'s own
    /// `parent_block_ids`/`patch_ids`/`snapshot_blob_ref`: required only when the `Block` is itself
    /// reachable from the archive's own carried roots (RFC 164 Rule E) -- otherwise named in [`Self::
    /// unreferenced_remnants`] instead, never here. A `Block`'s own `merge_baseline_block_id`, a
    /// sealed `Patch`'s own blob references, and a `RecognitionClaim`'s own references: never
    /// existence-checked, by the store's own standing design, so never classified here either way.
    pub reference_closure_sound: bool,
    /// Count of **signatures** (0.68.0; before, of verdicts) that verified against the archive's own carried material (author or
    /// maintainer). With [`Self::not_checked_signatures`] and [`Self::unresolvable_signatures`] it adds up to every signature the archive carries,
    /// on its objects and on the `RefUpdate`s of its ref log: each has exactly one outcome.
    pub signatures_checked: usize,
    /// Every signature by a key this archive **does carry**, that nonetheless fails to verify --
    /// damage, named, and part of [`Self::is_internally_consistent`]'s own formula (§9.4, amended
    /// 2026-10-12, review `rfc155-impl-IC-review-v1`, finding N1). Before this fix, a signature by a
    /// key the archive simply does not carry (R2: trust is the receiver's, never the archive's own)
    /// was folded into this same list and refused on -- making such an archive permanently
    /// unimportable, by anyone, even into a destination that already trusts the key. That case now
    /// lives in [`Self::not_checked_signatures`] instead.
    pub unresolvable_signatures: Vec<String>,
    /// One line per signature this archive does not judge, named *"not checked"* -- never silently skipped (§9.4), but never refused on either:
    /// a MAINTAINER signature by a key this archive does **not** carry (trust is the receiver's own adopted set, checked only after import, R2; a
    /// received pointer the source repository itself never trusted is exactly this case), an AUTHOR signature whose key material it does not
    /// carry, and a CI or AUDIT signature (a role `archive verify` does not judge).
    pub not_checked_signatures: Vec<String>,
    /// Every structural or reference defect found, named -- a flipped byte, a dangling reference, a
    /// complete container record that fails its own checksum. Damage in an object container travels
    /// verbatim (§9.1); this is where it surfaces. Part of [`Self::is_internally_consistent`]'s own
    /// formula.
    pub damaged: Vec<String>,
    /// A container record this archive's own section declares but never finishes -- a crash tail
    /// (or bytes added since), carried verbatim because the source repository's own `prikk verify`
    /// only ever warns about it (§9.1, amended 2026-10-12). Named, but never part of [`Self::
    /// is_internally_consistent`]'s own formula: an honest backup of a repository whose own `verify`
    /// exits 0 must still restore.
    pub interrupted_appends: Vec<String>,
    /// A `Block`'s own missing `parent_block_ids`/`patch_ids`/`snapshot_blob_ref` reference, when
    /// the `Block` itself is **not** reachable from the archive's own carried roots (0.52.0 step 0,
    /// Part C1; RFC 164 Rule E) -- named, carried verbatim, imported as the store itself would hold
    /// it. Never part of [`Self::is_internally_consistent`]'s own formula: nothing reachable from a
    /// carried ref still needs it, so it is harmless, not damage. A killed `bundle import` is the
    /// standing example (§5): no command removes the remnant it leaves, and an honest export of
    /// that repository carries it forward, same as the store's own `verify` already does.
    pub unreferenced_remnants: Vec<ArchiveUnreferencedRemnant>,
    /// 0.57.0 U4b: each carried `Patch` whose operations this version's path rule cannot read **and that no ref this
    /// archive carries reaches**. An archive written by 0.70.0 or earlier carries every stored object (RFC 155 R1; since 0.71.0 the export leaves out what nothing reaches), so the backup of a repository that
    /// held such a patch (a received ref was removed, say) carries it too; the source's own `verify` holds it as an
    /// unreached object with a warning, and so does this. Never part of [`Self::is_internally_consistent`]: nothing
    /// reachable needs it, so it is not damage. One that **is** reached is not listed here -- it refuses the archive
    /// (`verify_archive` returns the path-rule error), exactly as `bundle import` refuses it. The decision is
    /// `block_state::outside_version_rule_is_excused`, the function `verify` asks.
    pub unreached_outside_version_rule: Vec<ObjectId>,
    /// 0.72.0 Series 1b: every `Blob` the history this archive carries needs and the archive does not (sorted by id). The repository it was made from had lost it. Not damage and not
    /// part of [`Self::is_internally_consistent`]: see [`ArchiveMissingContent`].
    pub missing_content: Vec<ArchiveMissingContent>,
    /// Every maintainer key this archive carries, listed for inspection -- never adopted by this
    /// call.
    pub maintainer_keys: Vec<CarriedMaintainerKeySummary>,
    /// *"internally consistent"*, never *"trusted"* -- `Some` only when [`Self::
    /// is_internally_consistent`] is true (V2's own fix, finding V3): a damaged or unresolvable
    /// archive gets the damage lines and the error, never a note that contradicts them.
    pub note: Option<&'static str>,
}

impl ArchiveVerifyReport {
    /// The single top-level verdict: every structural, closure, and signature check passed. Reading
    /// this as *"trusted"* would be the exact mistake R2 exists to prevent -- it means only that the
    /// archive agrees with itself and with the key material it itself carries.
    #[must_use]
    pub fn is_internally_consistent(&self) -> bool {
        self.structurally_sound
            && self.reference_closure_sound
            && self.unresolvable_signatures.is_empty()
            && self.damaged.is_empty()
    }

    /// **The first thing that makes the archive not internally consistent, as one sentence that stands alone** (0.73.0): the first damaged record, else the first signature that does not resolve, else
    /// the check that failed, with how many findings there are in all. Words that come from the file (a path, a name, a message) have their control characters made visible, so a file cannot
    /// act on the terminal that prints the sentence. `None` where the archive is consistent.
    #[must_use]
    pub fn first_finding(&self) -> Option<String> {
        if self.is_internally_consistent() {
            return None;
        }
        let total = self.damaged.len() + self.unresolvable_signatures.len();
        let first = if let Some(line) = self.damaged.first() {
            format!(
                "a record is damaged: {}",
                prikk_error::visible_controls(line)
            )
        } else if let Some(line) = self.unresolvable_signatures.first() {
            format!(
                "a signature does not resolve: {}",
                prikk_error::visible_controls(line)
            )
        } else if !self.structurally_sound {
            "the archive's structure is not sound".to_string()
        } else {
            "an object the archive carries needs one it does not (the reference closure is not sound)"
                .to_string()
        };
        let more = if total > 1 {
            format!(
                " ({} findings in all; `prikk archive verify` lists them)",
                total
            )
        } else {
            String::new()
        };
        Some(format!("{first}{more}"))
    }
    // Deliberately not consulted above: `not_checked_signatures` (R2: trust is the receiver's, not
    // this archive's own carried record), `interrupted_appends` (§9.1: the source's own `verify`
    // only warns about one of these, so a backup of that repository must still restore), and
    // `unreferenced_remnants` (0.52.0 step 0: RFC 164 Rule E's own harmless case, named, never a
    // reason to refuse -- the store's own `verify` does not fail over one either).
}

/// `pub(super)`, not private: RFC 155 Part I-A's own `archive::import` re-reads the same manifest
/// (over the same already-internally-consistent archive, confirmed by its own call to
/// [`verify_archive`] first) to locate the sections it writes from -- not a second decoder, the
/// same one, shared with its sibling module through their common parent.
pub(super) struct ManifestView {
    pub(super) repository_format: u32,
    pub(super) tool_version: String,
    pub(super) entries: Vec<ManifestEntry>,
}

/// Verify a `PREPO001` archive read from `source`, streamed on both ends (§9.4). Never writes
/// anything, on any exit path. Returns `Err` only for a defect that leaves nothing coherent to
/// report (an unknown/duplicated/missing section kind, a torn trailer, a manifest that does not
/// match its own declared layout); a *content* defect reachable only once the manifest is trusted (a
/// flipped byte, a dangling reference, an unresolvable signature) is named in the returned report
/// instead, with [`ArchiveVerifyReport::is_internally_consistent`] turning `false` -- consistent with
/// §9.1: "damage ... travels verbatim. The archive's verify names it."
pub fn verify_archive<R: Read + Seek>(source: &mut R) -> Result<ArchiveVerifyReport> {
    verify_archive_for_receiver(source, None)
}

/// [`verify_archive`] for an importer that **has a receiving repository** (0.57.0 U2): the same checks, plus the content
/// rule -- an archive whose patches carry a non-ASCII path is refused when `receiver` cannot hold one
/// (`artifact_format::require_receiver_can_hold_paths`), at stage 0, before the journal. `None` is the receiver-less
/// `archive verify`, which applies no receiver rule.
pub(super) fn verify_archive_for_receiver<R: Read + Seek>(
    source: &mut R,
    receiver: Option<crate::foundation::layout::RepositoryFormat>,
) -> Result<ArchiveVerifyReport> {
    Ok(verify_archive_checked(source, receiver)?.0)
}

/// [`verify_archive_for_receiver`], handing back **what it checked**: the manifest it decoded and the manifest checksum it matched to the
/// trailer (0.68.0 Series 1b). `archive import` takes both from here instead of reading the trailer and the manifest a second time, and
/// ties every later read of a section to the manifest's digest for it ([`TiedSectionSource`], [`read_section_body_tied`]).
pub(super) fn verify_archive_checked<R: Read + Seek>(
    source: &mut R,
    receiver: Option<crate::foundation::layout::RepositoryFormat>,
) -> Result<(ArchiveVerifyReport, ManifestView, [u8; 32])> {
    let (total_len, manifest_offset, manifest_length, manifest_checksum) =
        read_end_trailer(source)?;
    let manifest = read_manifest(source, manifest_offset, manifest_length, manifest_checksum)?;
    validate_manifest_shape(&manifest, manifest_offset, manifest_length, total_len)?;

    let mut damaged = Vec::new();
    let mut interrupted_appends = Vec::new();
    let mut structurally_sound = true;

    // Pass 1: every section's own outer checksum, and -- for the seven object-container sections,
    // in the same single read -- the pass-1 id set (§9.2's "two passes with an id set": this is the
    // first). Each individual object record is decoded only for the duration of this one loop
    // iteration; nothing holds more than one record's own bytes at a time, and the id set holds only
    // 32-byte ids, never an envelope.
    let mut ids: HashSet<ObjectId> = HashSet::new();
    for entry in &manifest.entries {
        if let ArchiveSectionKind::ObjectContainer(object_type) = entry.kind {
            let outcome = for_each_object_record(source, entry, object_type, |envelope| {
                // 0.56.0 step 3c (A5): the identical operation-level decode `bundle import`'s own
                // admission runs, so `archive verify` refuses exactly what `bundle verify`
                // refuses for a `Patch` whose operations do not decode -- see
                // `decode_patch_operations_for_admission`'s own doc comment.
                // 0.57.0 U4b: a path outside this version's rule is judged after reachability is known (pass 2 collects
                // it, below); any other decode failure refuses here, as before.
                if object_type == ObjectType::Patch {
                    admission_decode_outside_rule(envelope, receiver)?;
                }
                ids.insert(envelope.object_id());
                Ok(())
            })?;
            if !outcome.checksum_ok {
                structurally_sound = false;
                damaged.push(format!(
                    "{} failed its own checksum or is truncated",
                    entry.kind.label()
                ));
            }
            // §9.1, amended 2026-10-12 (review `rfc155-impl-IC-review-v1`): the archive classifies a
            // container's frames exactly as the store does (RFC 162 rule 2). A complete frame that
            // fails is damage; an incomplete one (a crash tail, or bytes added since) is named, never
            // refused on -- the source repository's own `prikk verify` only warns about it.
            for message in &outcome.record_damage {
                structurally_sound = false;
                damaged.push(format!("{}: {message}", entry.kind.label()));
            }
            for message in &outcome.interrupted_appends {
                interrupted_appends.push(format!("{}: {message}", entry.kind.label()));
            }
            if outcome.tail_len > 0 {
                interrupted_appends.push(format!(
                    "{} has {} trailing byte(s) after its last complete record -- an interrupted \
                     append",
                    entry.kind.label(),
                    outcome.tail_len
                ));
            }
        } else if !stream_opaque_section(source, entry)? {
            structurally_sound = false;
            damaged.push(format!(
                "{} failed its own checksum or is truncated",
                entry.kind.label()
            ));
        }
    }

    // The three small, carried trust/author sections, decoded wholly into memory -- bounded by key
    // count, never by repository size (§9.4's own "small key material, not content").
    let maintainer_policy = read_maintainer_policy(source, &manifest)?;
    let author_material = read_author_material(source, &manifest)?;

    // 0.52.0 step 0, Part C1: the archive's own reachability roots, read once before pass 2 -- every
    // local ref's current tip (the carried, resolved pointer index) and every received ref's current
    // tip (the carried, resolved received index), reduced to one entry per ref name exactly the way
    // `archive::import`'s own `compute_landing_plan` already does (`reduce_pointer_index_entries`/
    // `reduce_received_index_entries`, reused, not re-derived). No queued-patch root exists here:
    // export already refuses while any session holds queued, unsealed work (§9.1), and the active
    // WAL itself is never carried at all -- so that root class is always empty in a real archive,
    // confirmed from the spec's own carried-content table, not assumed.
    let pointer_entry = find_entry(&manifest, ArchiveSectionKind::RefPointerIndex)?;
    let pointer_bytes = read_section_body_fully(source, pointer_entry)?;
    let decoded_pointers = decode_pointer_index_entries_for_resolver(&pointer_bytes)?;
    let received_entry = find_entry(&manifest, ArchiveSectionKind::ReceivedIndex)?;
    let received_bytes = read_section_body_fully(source, received_entry)?;
    let decoded_received = decode_received_index_entries_for_resolver(&received_bytes)?;
    let mut reachability_roots: Vec<ObjectId> = Vec::new();
    let mut local_pointer_entries: Vec<PointerIndexEntry> = Vec::new();
    let mut received_pointer_entries: Vec<ReceivedIndexEntry> = Vec::new();
    if !decoded_pointers.damaged {
        local_pointer_entries = reduce_pointer_index_entries(decoded_pointers.entries);
        for entry in &local_pointer_entries {
            reachability_roots.push(entry.ref_state_id);
        }
    }
    if !decoded_received.damaged {
        received_pointer_entries = reduce_received_index_entries(decoded_received.entries);
        for entry in &received_pointer_entries {
            reachability_roots.push(entry.ref_state_id);
        }
    }
    // A damaged resolved index is already named by pass 1's own opaque-section checksum check above
    // (`stream_opaque_section`); its own interior-decode damage is not re-reported here a second
    // time -- reachability simply has no roots from that side, the safe direction (fewer roots never
    // hides damage, it can only turn a reachable object into a remnant it is not).

    // Pass 2: reference closure and every signature, re-streaming each object-container section
    // against the now-complete id set (§9.2's second pass). Also builds `id_to_expansion` (0.52.0
    // step 0, Part C1): one entry per carried object, its own frontier-expansion step (the exact
    // function the store's own `compute_reachable_object_ids` uses, shared, not copied) -- so a
    // Block's own possibly-missing `parent_block_ids`/`patch_ids`/`snapshot_blob_ref` reference can
    // be classified against the archive's own reachability, computed after this pass completes, the
    // same way the store defers `ensure_object_exists`'s own classification to after its own walk.
    let mut reference_closure_sound = true;
    let mut signatures_checked = 0usize;
    let mut unresolvable_signatures = Vec::new();
    let mut not_checked_signatures = Vec::new();
    let mut id_to_expansion: HashMap<ObjectId, Vec<ObjectId>> = HashMap::new();
    // 0.52.0 step 0, Part C1 round 3 (finding C1-8): restricted to the four types the shared ref
    // checks actually read (`reader_holds_type`'s own doc) -- round 2 held every non-`Blob` envelope,
    // including `Patch`, whose own body is not small (an `EditText` carries its own before/after span
    // text, DC-65), so a text-heavy history's `archive verify` memory used to scale with the
    // archive's own total patch volume, not the largest single object (§9.2).
    let mut id_to_envelope: HashMap<ObjectId, ObjectEnvelope> = HashMap::new();
    let mut block_candidates: Vec<(ObjectId, &'static str, ObjectId)> = Vec::new();
    // 0.72.0 Series 1b: `(owner, owner's type, missing id)` -- only references a carried Patch or snapshot Blob makes to an id the archive does not carry (none, in a sound archive).
    let mut missing_references: Vec<(ObjectId, ObjectType, ObjectId)> = Vec::new();
    // 0.57.0 U4b: every carried `Patch` this version's path rule cannot read, with the refusal it would raise.
    let mut outside_rule_patches: Vec<(ObjectId, PrikkError)> = Vec::new();
    for entry in &manifest.entries {
        let ArchiveSectionKind::ObjectContainer(object_type) = entry.kind else {
            continue;
        };
        for_each_object_record(source, entry, object_type, |envelope| {
            // 0.56.0 step 3c (A5): same admission decode as pass 1's own call above, run again
            // here since this pass re-streams the section independently -- see
            // `decode_patch_operations_for_admission`'s own doc comment.
            if object_type == ObjectType::Patch {
                if let Some(error) = admission_decode_outside_rule(envelope, receiver)? {
                    outside_rule_patches.push((envelope.object_id(), error));
                }
            }
            let (expansion, named_only) = expand_frontier_classified(envelope);
            // 0.72.0 Series 1b: what a Patch or a snapshot manifest *needs* and this archive does not carry. A Block's own references are classified by the closure below, a
            // RefState's and a Tag's by the ref checks; the old content a file delete only names is not needed (0.71.0).
            if matches!(envelope.object_type, ObjectType::Patch | ObjectType::Blob) {
                for id in &expansion {
                    if !ids.contains(id) && !named_only.contains(id) {
                        missing_references.push((envelope.object_id(), envelope.object_type, *id));
                    }
                }
            }
            id_to_expansion.insert(envelope.object_id(), expansion);
            classify_references(envelope, &ids, &mut block_candidates)?;
            if reader_holds_type(envelope.object_type) {
                id_to_envelope.insert(envelope.object_id(), envelope.clone());
            }
            check_signatures(
                envelope,
                &maintainer_policy,
                &author_material,
                &mut signatures_checked,
                &mut unresolvable_signatures,
                &mut not_checked_signatures,
            );
            Ok(())
        })?;
    }

    // Reachability, computed once, after pass 2's own id-to-expansion map is complete (0.52.0 step
    // 0, Part C1) -- in-memory only, no further archive bytes read, O(objects) memory, the same
    // order as the id set §9.2 already bounds.
    let reachable = compute_archive_reachability(&reachability_roots, &id_to_expansion);
    // 0.57.0 U4b: a carried patch outside this version's path rule is held when no carried ref reaches it, and refuses the
    // archive when one does -- by the one function `verify` asks (`outside_version_rule_is_excused`).
    let mut unreached_outside_version_rule: Vec<ObjectId> = Vec::new();
    for (patch_id, error) in outside_rule_patches {
        if crate::block_state::outside_version_rule_is_excused(
            error.decode_failure_kind(),
            reachable.contains(&patch_id),
        ) {
            unreached_outside_version_rule.push(patch_id);
        } else {
            return Err(error);
        }
    }
    let missing_content = missing_content_of(&missing_references, &reachable, &id_to_envelope);
    let mut unreferenced_remnants = Vec::new();
    for (owner_object_id, missing_role, missing_object_id) in block_candidates {
        if reachable.contains(&owner_object_id) {
            reference_closure_sound = false;
            damaged.push(format!(
                "block {owner_object_id} references {missing_object_id}, which this archive does \
                 not carry"
            ));
        } else {
            unreferenced_remnants.push(ArchiveUnreferencedRemnant {
                owner_object_id,
                missing_role: missing_role.to_string(),
                missing_object_id,
            });
        }
    }

    // 0.52.0 step 0, Part C1 round 3: the store's own pointer-entry check, the real ref-log decode
    // and replay (`refs::verify::read_logs`, over a `DecodedRefLog` built from the archive's own
    // carried `RefLog` section bytes -- the identical decoder a live container read already uses,
    // confirmed from source: `ArchiveSectionKind::RefLog` is that container's own slot `a` bytes,
    // verbatim), and the pointer<->log tie (`refs::verify::classify_ref_items`) -- run against the
    // archive's own carried content through `ArchiveObjectReader`, shared, not re-derived. Round 2's
    // own reimplemented ref-log walk (sorted by `update_seq`, grouped by the decoded name rather than
    // the frame's own header key, and silent about trailing partial bytes) is gone: it was a second
    // copy of exactly the security-bearing logic this round shares instead (finding C1-7).
    let object_reader = ArchiveObjectReader {
        envelopes: &id_to_envelope,
    };
    let mut pointers: BTreeMap<String, PointerState> = BTreeMap::new();
    for entry in &local_pointer_entries {
        match read_one_pointer_entry(&object_reader, entry) {
            Ok((ref_name, state)) => {
                pointers.insert(ref_name, state);
            }
            Err(error) => {
                reference_closure_sound = false;
                damaged.push(format!("local ref {}: {error}", entry.ref_name));
            }
        }
    }
    for entry in &received_pointer_entries {
        if let Err(error) =
            verify_received_ref_state(&object_reader, &entry.ref_name, entry.ref_state_id)
        {
            reference_closure_sound = false;
            damaged.push(format!("received ref {}: {error}", entry.ref_name));
        }
    }
    let ref_log_entry = find_entry(&manifest, ArchiveSectionKind::RefLog)?;
    let ref_log_bytes = read_section_body_fully(source, ref_log_entry)?;
    let ref_log_decoded: Result<Option<DecodedRefLog>> =
        decode_ref_container_records(&ref_log_bytes).map(|replay| {
            Some(DecodedRefLog {
                bytes: ref_log_bytes,
                replay,
            })
        });
    // 0.67.0 Series 3 fix 1 (S3-1, S3-2): the ref log is the second place an archive carries signed envelopes (section kind 7; the other sections
    // hold keys, entries and ids, no signature). Each `RefUpdate` it decodes is judged as the object sections' are: a signature by a key this
    // archive carries must verify. `archive verify` used to drop them (`not checked: 0` over a forged one).
    if let Ok(Some(decoded)) = &ref_log_decoded {
        for envelope in decoded.replay.envelopes() {
            check_signatures(
                envelope,
                &maintainer_policy,
                &author_material,
                &mut signatures_checked,
                &mut unresolvable_signatures,
                &mut not_checked_signatures,
            );
        }
    }
    let (logs, _log_record_count, _ref_log_envelopes, log_failures_by_key, _log_outcomes) =
        read_logs(
            &|offset| PathBuf::from(format!("archive:RefLog#{offset}")),
            &object_reader,
            &pointers,
            &ref_log_decoded,
        )?;
    // Every damaged ref-log record (a frame whose checksum fails, whose payload does not decode, or
    // whose own header `ref_name_key` disagrees with its decoded `ref_name`) is damage, regardless of
    // whether the ref it belongs to is also named by a carried pointer -- `read_logs` only inserts a
    // ref's own `LogState` once its full subsequence validates cleanly, so a damaged key is otherwise
    // silent here.
    for message in log_failures_by_key.values() {
        reference_closure_sound = false;
        damaged.push(format!("ref log: {message}"));
    }
    // The pointer<->log tie: the exact classification `verify_refs_with` runs over a live
    // repository's own `pointers`/`logs` maps, shared through `classify_ref_items`. A local pointer
    // naming an uncarried previous RefState, with no log record at all for that ref, falls through
    // every named arm to `classify_ref_state`'s own catch-all `Err` -- the same source shape this
    // archive used to pass before this round (finding C1-6/C1-1).
    // 0.52.0 step 0, Part C2, N1 (review v3): no read-failure skip here -- any read failure this
    // pass already hit (a damaged pointer entry, a damaged ref-log record) was already folded into
    // `damaged` above, before `pointers`/`logs` were even built, so every name in the union is
    // classified, same as before this closure parameter existed.
    let (ref_items, publication_issues) = classify_ref_items(&pointers, &logs, |_| None);
    for (ref_name, result) in ref_items {
        if let Err(error) = result {
            reference_closure_sound = false;
            damaged.push(format!("ref {ref_name}: {error}"));
        }
    }
    // `classify_ref_state` returns `Ok` for `POINTER-LEADS-LOG`/`DIVERGENCE` (named, non-fatal
    // conditions to a live repository's own ref-log scan), but a live repository's own overall
    // `verify` still fails over either one (`VerificationReport::has_blocking_ref_publication_
    // issues`) -- `archive export` never refuses on either state (neither is a queued-unsealed-work
    // nor a slotted-container-ambiguity condition, confirmed from `archive.rs`'s own `refuse_on_
    // queued_unsealed_work`/`resolve_pointer_index_source`), so an honest archive can carry this
    // state verbatim, and this closure pass must classify it exactly as the source's own `verify`
    // would, not silently pass it because `classify_ref_state` itself did not `Err`.
    for issue in publication_issues {
        if issue.blocking {
            reference_closure_sound = false;
            let ref_name = issue.ref_name.as_deref().unwrap_or("(repository-wide)");
            damaged.push(format!(
                "ref {ref_name}: {} ({})",
                issue.message, issue.code
            ));
        }
    }
    let maintainer_keys = maintainer_policy
        .keys
        .iter()
        .map(|key| CarriedMaintainerKeySummary {
            key_id: key.key_id.clone(),
            public_key_hex: prikk_hash::to_hex(&key.public_key),
        })
        .collect();

    let mut report = ArchiveVerifyReport {
        repository_format: manifest.repository_format,
        tool_version: manifest.tool_version.clone(),
        structurally_sound,
        reference_closure_sound,
        signatures_checked,
        unresolvable_signatures,
        not_checked_signatures,
        damaged,
        interrupted_appends,
        unreferenced_remnants,
        unreached_outside_version_rule,
        missing_content,
        maintainer_keys,
        note: None,
    };
    // V3's own fix (review `rfc155-impl-V-review-v1` finding V3): the note claimed "internally
    // consistent" even beside damage and an error exit -- printed only when it is actually true,
    // computed from the report already built so this can never drift from
    // `is_internally_consistent`'s own formula.
    if report.is_internally_consistent() {
        report.note = Some(
            "internally consistent -- not trusted; trust comes only from a receiver's own adopted \
             set, checked after import, never from this archive's own carried record",
        );
    }
    Ok((report, manifest, manifest_checksum))
}

/// §9.4's amended rule (N1), with **a signature as the unit of every count** (0.68.0 Series 1c): each signature on `envelope` has exactly one outcome and is
/// counted once, so `signatures_checked + not_checked.len() + unresolvable.len()` over every envelope an archive carries is the number of signatures it carries.
///
/// - **checked**: its key is carried and it verifies;
/// - **unresolvable** (damage, as before): its key is carried and it does not verify;
/// - **not checked**, one line each, naming the object, the role, the key id and why: a MAINTAINER key this archive does not carry (trust is the receiver's
///   own, R2), an AUTHOR key whose material it does not carry, or a role (CI, AUDIT) `archive verify` does not judge.
///
/// What is damage is exactly what it was: a signature by a carried key that does not verify. Counting each signature separately cannot make an envelope that
/// was consistent inconsistent: the two judges below already failed the whole envelope on any one such signature (`first_invalid`; an `Err` from the author
/// check), and still do. The per-signature judges are the ones the repository's own `verify` uses: the MAINTAINER outcomes are
/// [`verify_trusted_publication_envelope_with_outcomes`]'s second value (the one `prikk verify` prints), the AUTHOR ones [`verify_one_author_signature`], which
/// `verify_author_signatures_with` calls once per signature.
fn check_signatures(
    envelope: &ObjectEnvelope,
    maintainer_policy: &MaintainerTrustPolicy,
    author_material: &HashMap<String, Vec<AuthorKeyEntry>>,
    signatures_checked: &mut usize,
    unresolvable: &mut Vec<String>,
    not_checked: &mut Vec<String>,
) {
    let object_type = envelope.object_type;
    let object_id = envelope.object_id();
    // MAINTAINER: one outcome per signature, in the envelope's order, from the one pass that also gives the verdict.
    let (verdict, outcomes) =
        verify_trusted_publication_envelope_with_outcomes(maintainer_policy, envelope);
    // The verdict's own message names the first invalid signature (with the reason it failed); a later one gets a line of its own.
    let mut first_invalid_message = match verdict {
        Err(issue) if issue.code == "PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE" => {
            Some(issue.message)
        }
        _ => None,
    };
    for (key_id, outcome) in outcomes {
        match outcome {
            PublicationSignatureOutcome::Sound => *signatures_checked += 1,
            // A key `maintainer_policy` does not carry: not checked, not damage (R2).
            PublicationSignatureOutcome::Unverifiable => not_checked.push(format!(
                "{object_type} {object_id}: not checked: MAINTAINER key {key_id} is not carried by this archive"
            )),
            // A key the policy *does* carry, whose signature does not verify: damage.
            PublicationSignatureOutcome::Invalid => unresolvable.push(
                first_invalid_message.take().unwrap_or_else(|| {
                    format!(
                        "{object_type} {object_id} carries a MAINTAINER signature by {} key {key_id} that does not verify",
                        maintainer_policy.key_kind(&key_id)
                    )
                }),
            ),
        }
    }
    // AUTHOR (and every other role, below): one outcome per signature.
    for signature in &envelope.signatures {
        match signature.signer_role {
            SignerRole::Maintainer => {}
            SignerRole::Author => {
                let entries = author_material
                    .get(&signature.key_id)
                    .cloned()
                    .unwrap_or_default();
                match verify_one_author_signature(envelope, signature, &entries) {
                    Ok((_, true)) => *signatures_checked += 1,
                    // No recorded material at all for this key id in the archive -- not carried, not checked, not damage (the same N1 rule).
                    Ok((key_id, false)) => not_checked.push(format!(
                        "{object_type} {object_id}: not checked: AUTHOR key {key_id} is not carried by this archive"
                    )),
                    // Material *is* recorded for this key id, but the signature does not verify against it (or the key id's own recorded material
                    // disagrees with itself, DC-53 Stage 2 D8) -- damage.
                    Err(err) => unresolvable.push(format!(
                        "{object_type} {object_id}: AUTHOR signature does not verify: {err}"
                    )),
                }
            }
            // `archive verify` judges MAINTAINER and AUTHOR signatures; a CI or AUDIT one is named, never silently skipped.
            role @ (SignerRole::Ci | SignerRole::Audit) => {
                let label = if role == SignerRole::Ci {
                    "CI"
                } else {
                    "AUDIT"
                };
                not_checked.push(format!(
                    "{object_type} {object_id}: not checked: {label} signature by {}: `archive verify` does not judge this role",
                    signature.key_id
                ));
            }
        }
    }
}

/// 0.52.0 step 0, Part C1 round 3 (finding C1-8): the one predicate deciding whether
/// [`ArchiveObjectReader`]'s own `id_to_envelope` map holds an envelope -- factored out so a test can
/// call the exact production predicate, not a restated copy of it, to prove a `Patch` id reads as
/// absent. `RefState`, `Tag`, `Attestation` and `Block` are the only types the shared checks below
/// ever read (`verified_ref_state_payload`, `ensure_ref_target_valid`,
/// `ensure_required_attestations_present`, `verify_received_ref_state`'s own previous-link read) --
/// never `Patch` (DC-65: an `EditText`'s own before/after span text can be large) and never `Blob`
/// (the one thing ever large, up to the per-object bound).
const fn reader_holds_type(object_type: ObjectType) -> bool {
    matches!(
        object_type,
        ObjectType::RefState | ObjectType::Tag | ObjectType::Attestation | ObjectType::Block
    )
}

/// 0.52.0 step 0, Part C1 round 2 (restricted further in round 3, see [`reader_holds_type`]): a
/// random-access [`ObjectReader`] over pass 2's own `id_to_envelope` map, so the store's own
/// ref-checking functions (`refs::verify::{read_one_pointer_entry, read_logs}`, `crate::verify::
/// verify_received_ref_state`) can run against the archive's own carried content directly, unmodified
/// -- the ruling's own item 1 ("an object reader over the archive"). The ruling's own wording
/// describes an id -> (type, section, offset) map with a seeking, per-read decode; this holds the
/// already-decoded envelope instead (built once, during pass 2, which was already decoding every one
/// of them to compute `id_to_expansion`). Still O(objects) memory, never O(archive bytes) -- the one
/// thing ever large, a `Blob`'s own body, is never held (see `reader_holds_type`'s own doc note above)
/// -- and avoids a second `R: Read + Seek` borrow living across this struct's own lifetime, which the
/// seeking design would require threading through every one of pass 2's own closures. Declared here,
/// not guessed past: if this simplification is wrong for this use, say so in review.
struct ArchiveObjectReader<'a> {
    envelopes: &'a HashMap<ObjectId, ObjectEnvelope>,
}

impl ObjectReader for ArchiveObjectReader<'_> {
    fn read_object(&self, id: ObjectId) -> Result<Option<ObjectEnvelope>> {
        Ok(self.envelopes.get(&id).cloned())
    }
}

/// 0.57.0 U4b: the admission decode of one carried `Patch` -- `decode_patch_operations_for_admission`, the one name every
/// admission site shares -- with a path outside this version's rule told apart from every other failure. `Ok(None)`: the
/// operations decode. `Ok(Some(error))`: they fail **only** because a path is outside this version's rule; the caller
/// judges that by reachability (`block_state::outside_version_rule_is_excused`), which is known only once the whole
/// archive has been read. `Err`: any other failure (real damage), which refuses at once. `pub(super)`: `archive::import`'s
/// write loop decodes the same way.
pub(super) fn admission_decode_outside_rule(
    envelope: &ObjectEnvelope,
    receiver: Option<crate::foundation::layout::RepositoryFormat>,
) -> Result<Option<PrikkError>> {
    match crate::patch_replay::decode::decode_patch_operations_for_admission(
        &envelope.canonical_payload,
        envelope.schema_version,
    ) {
        Ok(operations) => {
            // 0.57.0 U2 (the content half): a receiver that cannot hold a non-ASCII path refuses a patch that carries one.
            if let Some(receiver) = receiver {
                crate::artifact_format::require_receiver_can_hold_paths(
                    crate::artifact_format::ArtifactKind::Archive,
                    &operations,
                    receiver,
                )?;
            }
            Ok(None)
        }
        Err(error)
            if error.decode_failure_kind()
                == prikk_error::DecodeFailureKind::OutsideVersionRule =>
        {
            Ok(Some(error))
        }
        Err(error) => Err(error),
    }
}

/// 0.52.0 step 0, Part C1 round 2: the archive's own closure rule now classifies only `Block`'s own
/// three reachability-gated references (RFC 164 Rule E) -- deferred into `block_candidates` for
/// classification once the archive's own reachability is computed, after this pass completes.
/// `merge_baseline_block_id` is never existence-checked at all (only used in a content/divergence
/// comparison, `verify.rs`'s own `MergeBaselineDivergence`), so it is not classified here either way.
///
/// Every other reference this module used to classify here -- `Tag.target_block_id`,
/// `RefState.target_object_id`/`required_attestation_ids`/`previous_ref_state_id`,
/// `Attestation.target_block_id` -- is no longer classified in this pass at all. Those are exactly
/// the references the store's own shared functions (`read_one_pointer_entry`, `read_logs`'s own
/// `validate_log_replay`/`classify_ref_state` tie, `verify_received_ref_state`, called below through
/// [`ArchiveObjectReader`]) already check, at the
/// places the store itself checks them: a pointer entry's own tip, a ref-log record, a received ref's
/// own tip. Checking them here too, by this pass's own re-derived approximation, was exactly the
/// post-0.51.0 and round-1 defect class this part exists to fix (the archive required *every*
/// reference unconditionally, and round 1's re-derivation disagreed with the store on three more
/// rows) -- so this pass now checks only what no shared function already covers.
/// `RecognitionClaim`'s own references, and a sealed `Patch`'s own blob references: never
/// existence-checked, by standing design (R2-adjacent: a claim is "never trust-conferring and never
/// existence-checked"; a sealed patch's blobs are not re-derived, DC-65) -- not classified at all.
fn classify_references(
    envelope: &ObjectEnvelope,
    ids: &HashSet<ObjectId>,
    block_candidates: &mut Vec<(ObjectId, &'static str, ObjectId)>,
) -> Result<()> {
    if envelope.object_type == ObjectType::Block {
        let payload = BlockPayload::decode_canonical(&envelope.canonical_payload)?;
        let block_id = envelope.object_id();
        for parent in payload.parent_block_ids {
            if !ids.contains(&parent) {
                block_candidates.push((block_id, "parent block", parent));
            }
        }
        for patch in payload.patch_ids {
            if !ids.contains(&patch) {
                block_candidates.push((block_id, "block patch", patch));
            }
        }
        if let Some(blob) = payload.snapshot_blob_ref {
            if !ids.contains(&blob) {
                block_candidates.push((block_id, "snapshot blob", blob));
            }
        }
    }
    Ok(())
}

/// 0.72.0 Series 1b: what a **reachable** Patch or snapshot manifest needs and the archive does not carry, one entry for each missing `Blob`, sorted by id; the first needer
/// is the smallest id. A reference made by an object nothing reaches is not listed (a remnant is harmless, RFC 164 Rule E). `id_to_envelope` holds the Blocks, from which a
/// snapshot manifest is traced back to the Block it belongs to.
fn missing_content_of(
    missing_references: &[(ObjectId, ObjectType, ObjectId)],
    reachable: &HashSet<ObjectId>,
    id_to_envelope: &HashMap<ObjectId, ObjectEnvelope>,
) -> Vec<ArchiveMissingContent> {
    let mut by_missing: BTreeMap<ObjectId, Vec<(ObjectId, ObjectType)>> = BTreeMap::new();
    for (owner, owner_type, missing) in missing_references {
        if reachable.contains(owner) {
            by_missing
                .entry(*missing)
                .or_default()
                .push((*owner, *owner_type));
        }
    }
    let mut block_of_snapshot: HashMap<ObjectId, ObjectId> = HashMap::new();
    if !by_missing.is_empty() {
        for (id, envelope) in id_to_envelope {
            if envelope.object_type != ObjectType::Block || !reachable.contains(id) {
                continue;
            }
            if let Ok(block) = BlockPayload::decode_canonical(&envelope.canonical_payload) {
                if let Some(snapshot) = block.snapshot_blob_ref {
                    block_of_snapshot.insert(snapshot, *id);
                }
            }
        }
    }
    by_missing
        .into_iter()
        .filter_map(|(object_id, mut needers)| {
            needers.sort();
            let (needed_by, owner_type) = *needers.first()?;
            let is_patch = owner_type == ObjectType::Patch;
            Some(ArchiveMissingContent {
                object_id,
                needed_by,
                needed_by_kind: if is_patch {
                    "patch"
                } else {
                    "snapshot manifest"
                },
                block_id: if is_patch {
                    None
                } else {
                    block_of_snapshot.get(&needed_by).copied()
                },
                needed_by_count: needers.len(),
            })
        })
        .collect()
}

/// The archive's own reachability walk (0.52.0 step 0, Part C1): in-memory only, over
/// `id_to_expansion` (one entry per carried object, built during pass 2), using the exact same
/// frontier-expansion step the store's own `compute_reachable_object_ids` uses
/// (`crate::verify::reachability::expand_frontier`, shared, not copied). `roots` are the archive's
/// own carried pointer-index and received-index tips -- an honest export carries every ref, so the
/// archive's own roots equal the source repository's own roots, and the classification that follows
/// is the source's own classification.
fn compute_archive_reachability(
    roots: &[ObjectId],
    id_to_expansion: &HashMap<ObjectId, Vec<ObjectId>>,
) -> HashSet<ObjectId> {
    let mut reached: HashSet<ObjectId> = HashSet::new();
    let mut frontier: Vec<ObjectId> = roots.to_vec();
    while let Some(id) = frontier.pop() {
        if reached.contains(&id) {
            continue;
        }
        let Some(expansion) = id_to_expansion.get(&id) else {
            // Not carried, or never decoded: not reachable, nothing to expand past it -- the same
            // "missing or unreadable" outcome the store's own live walk gives.
            continue;
        };
        reached.insert(id);
        frontier.extend(expansion.iter().copied());
    }
    reached
}

/// [`for_each_object_record`]'s own outcome: the outer checksum's own pass/fail; every **complete**
/// frame that failed (RFC 162 rule 2's own `complete: true` -- a full header and a full claimed
/// body were actually present, but the record failed its own checksum, or decoded to the wrong
/// envelope type, or the resync scan itself exhausted its budget), named by byte offset -- damage,
/// in [`SectionReadOutcome::record_damage`]; and every **incomplete** frame (rule 2's `complete:
/// false`) -- a crash tail, or bytes added since, including one later overrun by a sound frame --
/// named in [`SectionReadOutcome::interrupted_appends`], never damage on its own. **0.52.0 step 2
/// (RFC 155 §9.4):** the archive now classifies a section's frames by calling the identical shared
/// primitive the store's own `foundation::container::decode_container_records` calls
/// (`foundation::container::decode_frames_with`), over a [`SectionFrameSource`] scoped to this one
/// section's window rather than a whole-container in-memory slice -- one function decides every
/// frame's own classification for both readers, not two hand-maintained copies of the identical
/// rule held equal only by a differential test. `decode_frames_with`'s own per-record callback is
/// what keeps memory bounded by one record's own body at a time: it is called inline, per sound
/// frame, and never collects a `Vec` of them the way the store's own `Vec`-returning
/// `decode_container_records` does for its own, already-whole-container-resident callers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SectionReadOutcome {
    pub(super) checksum_ok: bool,
    /// One message per complete frame that failed -- a checksum mismatch over a fully-present
    /// claimed body that no later sound frame overran, a body that decodes to the wrong envelope
    /// type, or a resync scan that exhausted its own budget. Damage, named by byte offset within
    /// the section.
    pub(super) record_damage: Vec<String>,
    /// One message per incomplete frame -- a crash tail (or bytes added since) that no later write
    /// overran, or a torn frame a later, genuine write did overrun (the store's own overrun rule:
    /// `checksum_mismatch_is_complete`). Named, but never damage on its own: the same bytes a live
    /// repository's own crash tail would leave, which that repository's own `prikk verify` only
    /// ever warns about.
    pub(super) interrupted_appends: Vec<String>,
    /// The genuinely final tail -- a short or long read that reaches the section's own declared
    /// end with no sound frame anywhere in the remainder. Confirmed from source,
    /// `foundation::container::decode_container_records`'s own `TrailingPartial` arm's
    /// `BoundedScan::NoSoundFrame` case pushes **no** `record_outcomes` entry at all for this one
    /// case -- only this separate `trailing_partial_bytes`-shaped field -- unlike every other
    /// non-sound case (`Sound(next)`, `Undetermined`, `Invalid`, `ChecksumMismatch`), which all do
    /// push one. Tracked separately so [`Self::record_damage`]/[`Self::interrupted_appends`] can be
    /// held equal to `record_outcomes` exactly, offset for offset, by the differential test.
    pub(super) tail_len: u64,
}

/// One archive-specific framing for every [`SectionReadOutcome::interrupted_appends`] line,
/// regardless of which of the several call sites inside [`for_each_object_record`] produces it.
/// External review 024's own finding: one of those sites used to push
/// `foundation::frame_resync::partial_before_sound_frame_message`'s own text unchanged, whose
/// prose literally says *"damage, not a torn tail"* -- correct for the several *live-repository*
/// readers that helper serves (several of which do treat this shape as damage in their own
/// context), but wrong for the archive, where this exact shape is an interrupted append the
/// source repository's own `prikk verify` only ever warns about (§9.1). This helper is the one
/// place that wording is written, so no call site can silently reintroduce "damage" by calling a
/// store-side message function directly.
fn interrupted_append_message(detail: impl std::fmt::Display) -> String {
    format!("interrupted append: {detail}; not imported")
}

/// Read and validate one object-container section: its own outer header and checksum against
/// `entry` (read in one streamed, chunked pass -- [`section_header_and_checksum`]), then every
/// inner container record in turn, feeding `on_record` only the records whose own checksum matches
/// ([`classify_section_records`]). §9.1 (amended 2026-10-12): the archive classifies a section's
/// frames exactly as a live repository's own container read would classify the identical bytes --
/// including the resync-and-continue behavior after any unsound frame, and the overrun rule for a
/// torn frame a later write genuinely finished past. Memory is bounded by one record's own body at a
/// time, plus a small, fixed scan window the resync itself uses -- never the whole section.
///
/// `on_record` takes `&ObjectEnvelope`, not raw bytes (0.52.0 step 2): the shared primitive
/// (`foundation::container::decode_frames_with`) already decodes the envelope once, to classify the
/// frame at all, so every caller re-decoding the same raw bytes a second time was pure waste -- all
/// three call sites already did exactly that as their own first step, confirmed from source before
/// this change.
///
/// `pub(super)`: RFC 155 Part I-A's own `archive::import` needs the identical decode -- not a
/// second copy of it -- for its own stage 1, over an archive its own stage 0 already confirmed
/// internally consistent via [`verify_archive`] (see [`ManifestView`]'s own doc note).
pub(super) fn for_each_object_record<R: Read + Seek>(
    source: &mut R,
    entry: &ManifestEntry,
    object_type: ObjectType,
    on_record: impl FnMut(&ObjectEnvelope) -> Result<()>,
) -> Result<SectionReadOutcome> {
    let Some(checksum_ok) = section_header_and_checksum(source, entry)? else {
        // The section's own outer header (magic, wire code, declared length) does not match --
        // nothing about its own record area can be trusted enough to classify; matches the
        // pre-resync behavior exactly.
        return Ok(SectionReadOutcome {
            checksum_ok: false,
            record_damage: Vec::new(),
            interrupted_appends: Vec::new(),
            tail_len: 0,
        });
    };
    // The outer checksum is a separate, independent signal from record-level classification (it
    // covers every raw byte in the section, verbatim) -- classification always runs, checksum_ok
    // or not, the same as before this part.
    let (record_damage, interrupted_appends, tail_len) =
        classify_section_records(source, entry, object_type, on_record)?;
    Ok(SectionReadOutcome {
        checksum_ok,
        record_damage,
        interrupted_appends,
        tail_len,
    })
}

/// The section's own outer header and checksum, read in one streamed, chunked pass -- `None` when
/// the header itself (magic, wire code, declared length) does not match `entry`; `Some(matches)`
/// once it does, where `matches` is whether the trailing 32-byte checksum, computed over the header
/// plus every byte of the record area, agrees with what is stored **and** with the manifest's own
/// recorded entry for this section (RFC 155 §9.4's own amendment, I-E's own aside: the exporter
/// always writes the identical checksum to both places, `archive.rs`'s own `write_section`
/// confirms it, so a section's own on-disk trailing checksum disagreeing with what the
/// checksummed, tamper-evident manifest recorded for it -- e.g. two sections swapped, each still
/// internally self-consistent -- is damage, the same way a torn or flipped section already is).
fn section_header_and_checksum<R: Read + Seek>(
    source: &mut R,
    entry: &ManifestEntry,
) -> Result<Option<bool>> {
    source.seek(SeekFrom::Start(entry.offset))?;
    let mut header = [0u8; SECTION_HEADER_LEN];
    source.read_exact(&mut header)?;
    let header_ok = &header[0..8] == SECTION_MAGIC
        && u16::from_be_bytes([header[8], header[9]]) == entry.kind.wire_code()
        && u64::from_be_bytes(header[10..18].try_into().unwrap_or([0u8; 8])) == entry.length;
    if !header_ok {
        return Ok(None);
    }
    let mut hasher = IncrementalSha256::new();
    hasher.update(&header);
    let mut remaining = entry.length;
    let mut buffer = vec![0u8; super::STREAM_CHUNK_BYTES];
    while remaining > 0 {
        let take = remaining.min(super::STREAM_CHUNK_BYTES as u64) as usize;
        let Some(slice) = buffer.get_mut(..take) else {
            return Err(PrikkError::Integrity(
                "archive section checksum buffer slice out of bounds".to_string(),
            ));
        };
        source.read_exact(slice)?;
        hasher.update(slice);
        remaining -= take as u64;
    }
    let mut section_checksum = [0u8; 32];
    source.read_exact(&mut section_checksum)?;
    let computed_matches_stored = hasher.finalize() == section_checksum;
    let stored_matches_manifest_entry = section_checksum == entry.checksum;
    Ok(Some(
        computed_matches_stored && stored_matches_manifest_entry,
    ))
}

/// Classify every record in one section's own record area, calling `on_record` for each sound one.
/// 0.52.0 step 2 (RFC 155 §9.4): this is now a thin translation over the shared primitive
/// (`foundation::container::decode_frames_with`), over a [`SectionFrameSource`] scoped to this
/// section's own window -- the same decode loop the store's `decode_container_records` calls, not a
/// second, hand-maintained copy of its classification rule. `max_body_len` is
/// `Some(DEFAULT_BUNDLE_MAX_OBJECT_BYTES)` (DC-86): the archive is untrusted input and must never
/// allocate past its own per-object bound, a parameter the store's own commit-path reader always
/// passes `None` for instead (`parse_frame_at_reporting`'s own doc, `foundation/container.rs`).
///
/// **The wording is now one wording** (0.52.0 step 2 item 2, corrected 2B-2): every `Failed`
/// outcome's own `message` comes from the primitive **unchanged, with no archive-added prefix** --
/// the primitive now names its own byte offset in every message it ever produces (confirmed by
/// `assert_held_equal_to_the_store`'s own per-message assertion, `archive/verify/tests.rs`, run on
/// every one of the six §A shapes and every differential proptest case), so the archive no longer
/// needs to add one itself. 2B's own first pass prefixed every line with `byte offset {}: `
/// unconditionally, which was needed then (several of the primitive's own messages genuinely lacked
/// an offset) but produced a doubled offset for the one case that already carried its own (a
/// checksum mismatch, complete or interrupted) -- see 2B-2's own finding. The archive's own added
/// context, for an incomplete frame, is only [`interrupted_append_message`]'s own wrapper.
fn classify_section_records<R: Read + Seek>(
    source: &mut R,
    entry: &ManifestEntry,
    object_type: ObjectType,
    on_record: impl FnMut(&ObjectEnvelope) -> Result<()>,
) -> Result<(Vec<String>, Vec<String>, u64)> {
    let record_area_start = entry.offset + SECTION_HEADER_LEN as u64;
    let section_len = usize::try_from(entry.length)
        .map_err(|_| PrikkError::Integrity("archive section length overflow".to_string()))?;
    let mut frame_source = SectionFrameSource::new(source, record_area_start, section_len);
    classify_frames(&mut frame_source, object_type, on_record)
}

/// [`classify_section_records`] over any [`FrameSource`] scoped to one section's record area: the one loop `archive verify`, `archive import`'s
/// plain reads and its tied reads ([`for_each_object_record_tied`]) all run.
fn classify_frames<S: FrameSource>(
    frame_source: &mut S,
    object_type: ObjectType,
    mut on_record: impl FnMut(&ObjectEnvelope) -> Result<()>,
) -> Result<(Vec<String>, Vec<String>, u64)> {
    let summary = decode_frames_with(
        object_type,
        frame_source,
        Some(DEFAULT_BUNDLE_MAX_OBJECT_BYTES as u64),
        |record| on_record(&record.envelope),
    )?;
    let mut record_damage = Vec::new();
    let mut interrupted_appends = Vec::new();
    for outcome in &summary.record_outcomes {
        if let ContainerRecordStatus::Failed { message, .. } = &outcome.status {
            if outcome
                .status
                .is_damage(crate::foundation::container::Promise::CannotSay)
            {
                record_damage.push(message.clone());
            } else {
                interrupted_appends.push(interrupted_append_message(message));
            }
        }
    }
    let tail_len = summary.trailing_partial_bytes as u64;
    Ok((record_damage, interrupted_appends, tail_len))
}

/// As [`for_each_object_record`], for a non-object section: stream the body in fixed chunks (never
/// buffered whole), confirming only the outer checksum -- these five families (the ref log, the
/// resolved ref pointer index/received index/trust policy, and whichever of the two key-material
/// sections is not read via [`read_section_body_fully`] here) carry no per-record reference closure
/// of their own.
fn stream_opaque_section<R: Read + Seek>(source: &mut R, entry: &ManifestEntry) -> Result<bool> {
    const CHUNK: usize = 64 * 1024;
    source.seek(SeekFrom::Start(entry.offset))?;
    let mut header = [0u8; SECTION_HEADER_LEN];
    source.read_exact(&mut header)?;
    let header_ok = &header[0..8] == SECTION_MAGIC
        && u16::from_be_bytes([header[8], header[9]]) == entry.kind.wire_code()
        && u64::from_be_bytes(header[10..18].try_into().unwrap_or([0u8; 8])) == entry.length;
    if !header_ok {
        return Ok(false);
    }
    let mut hasher = IncrementalSha256::new();
    hasher.update(&header);
    let mut remaining = entry.length;
    let mut buffer = vec![0u8; CHUNK];
    while remaining > 0 {
        let take = remaining.min(CHUNK as u64) as usize;
        let Some(slice) = buffer.get_mut(..take) else {
            return Err(PrikkError::Integrity(
                "archive verify: chunk exceeds buffer".to_string(),
            ));
        };
        source.read_exact(slice)?;
        hasher.update(slice);
        remaining -= take as u64;
    }
    let mut checksum = [0u8; 32];
    source.read_exact(&mut checksum)?;
    // I-E's own aside (RFC 155 §9.4): the section's own on-disk trailing checksum must also equal
    // what the manifest itself recorded for this entry -- see `section_header_and_checksum`'s own
    // doc comment for why (the exporter always writes the identical value to both places).
    Ok(hasher.finalize() == checksum && checksum == entry.checksum)
}

// ---- 0.68.0 Series 1b: every read of the archive after stage 0 is tied to what stage 0 checked ------------------------------------------
//
// `archive import` checks the whole file at stage 0 (`verify_archive_checked`), then reads sections again to write from them. Nothing tied the
// second read to the first: a file changed in between was written as the file that had been checked (external 084 §3.2). The tie is the digest
// the manifest records for each section (the SHA-256 of its header and its record area, which stage 0 matched to the bytes it read): every read
// after stage 0 hashes the bytes it consumes and compares the result with that digest, and a mismatch is a refusal naming the section. The tie
// reads each byte once and keeps no copy of the file: [`TiedSectionSource`] retains a bounded window behind the read position only, so a parser
// that looks back a little (the scan for the next magic) is served from bytes it has already hashed, never from the file a second time.

/// How far behind its newest read a [`TiedSectionSource`] keeps what it has hashed. The scan for a magic number windows by 1 MiB
/// (`DEFAULT_SCAN_WINDOW_BYTES`) and a frame's own claim is bounded by `DEFAULT_BUNDLE_MAX_OBJECT_BYTES`, which the read itself carries.
const TIE_RETAIN_BEHIND: u64 = 4 * 1024 * 1024;

/// The refusal for a tied read that did not match.
fn archive_changed_error(entry: &ManifestEntry, what: &str) -> PrikkError {
    PrikkError::Integrity(format!(
        "the archive changed while it was being imported: its {} is not what the check read ({what}); nothing was kept of this import",
        entry.kind.label()
    ))
}

/// A [`FrameSource`] over one section that hashes every byte it hands out, in file order, and compares the SHA-256 of the section's header and
/// record area with the digest the manifest records ([`Self::finish`]). A read that starts beyond what is hashed hashes the bytes between
/// first; a read that starts behind what is hashed is served from the retained window, never from the file.
pub(super) struct TiedSectionSource<'a, R: Read + Seek> {
    source: &'a mut R,
    entry: &'a ManifestEntry,
    hasher: Option<IncrementalSha256>,
    /// Bytes of the section (header included) hashed so far: `[0, hashed_upto)`.
    hashed_upto: u64,
    /// The hashed bytes `[retained_start, hashed_upto)`.
    retained: Vec<u8>,
    retained_start: u64,
}

impl<'a, R: Read + Seek> TiedSectionSource<'a, R> {
    /// Start tying `entry`: its header is read and hashed now.
    pub(super) fn begin(source: &'a mut R, entry: &'a ManifestEntry) -> Result<Self> {
        let mut tied = Self {
            source,
            entry,
            hasher: Some(IncrementalSha256::new()),
            hashed_upto: 0,
            retained: Vec::new(),
            retained_start: 0,
        };
        tied.fill_to(SECTION_HEADER_LEN as u64)?;
        Ok(tied)
    }

    /// Hash and retain the section's bytes up to `end` (relative to the section's start, header included).
    fn fill_to(&mut self, end: u64) -> Result<()> {
        if end <= self.hashed_upto {
            return Ok(());
        }
        let total = SECTION_HEADER_LEN as u64 + self.entry.length;
        if end > total {
            return Err(archive_changed_error(self.entry, "a read beyond its end"));
        }
        self.source
            .seek(SeekFrom::Start(self.entry.offset + self.hashed_upto))
            .map_err(|_| archive_changed_error(self.entry, "it can no longer be read"))?;
        let mut buffer = vec![0u8; super::STREAM_CHUNK_BYTES];
        while self.hashed_upto < end {
            let take = (end - self.hashed_upto).min(buffer.len() as u64) as usize;
            let Some(slice) = buffer.get_mut(..take) else {
                return Err(PrikkError::Integrity(
                    "archive import: tie chunk exceeds buffer".to_string(),
                ));
            };
            self.source
                .read_exact(slice)
                .map_err(|_| archive_changed_error(self.entry, "it is shorter than it was"))?;
            if let Some(hasher) = self.hasher.as_mut() {
                hasher.update(slice);
            }
            self.retained.extend_from_slice(slice);
            self.hashed_upto += take as u64;
        }
        Ok(())
    }

    /// Hash whatever of the section the parser did not consume, and compare the digest with the manifest's.
    pub(super) fn finish(&mut self) -> Result<()> {
        self.fill_to(SECTION_HEADER_LEN as u64 + self.entry.length)?;
        let Some(hasher) = self.hasher.take() else {
            return Ok(());
        };
        if hasher.finalize() != self.entry.checksum {
            return Err(archive_changed_error(
                self.entry,
                "its digest differs from the one the check matched",
            ));
        }
        Ok(())
    }
}

impl<R: Read + Seek> FrameSource for TiedSectionSource<'_, R> {
    fn total_len(&self) -> usize {
        usize::try_from(self.entry.length).unwrap_or(usize::MAX)
    }

    fn read_at(&mut self, offset: usize, read_len: usize) -> Result<Option<&[u8]>> {
        let Some(end) = offset.checked_add(read_len) else {
            return Ok(None);
        };
        if end as u64 > self.entry.length {
            return Ok(None);
        }
        let start = SECTION_HEADER_LEN as u64 + offset as u64;
        let end = SECTION_HEADER_LEN as u64 + end as u64;
        // Drop what is far enough behind this read, then take in what is not yet hashed.
        let keep_from = start
            .saturating_sub(TIE_RETAIN_BEHIND)
            .min(self.hashed_upto);
        // (Trimmed once the window holds twice what it keeps, so the move is paid once per byte, not once per read.)
        if keep_from > self.retained_start && self.retained.len() as u64 > 2 * TIE_RETAIN_BEHIND {
            let drop_len = usize::try_from(keep_from - self.retained_start).unwrap_or(usize::MAX);
            self.retained.drain(..drop_len.min(self.retained.len()));
            self.retained_start = keep_from;
        }
        // Take in a chunk beyond the read, so a run of small sequential reads is one read of the file, not one each.
        let total = SECTION_HEADER_LEN as u64 + self.entry.length;
        self.fill_to((end + super::STREAM_CHUNK_BYTES as u64).min(total).max(end))?;
        if start < self.retained_start {
            return Err(archive_changed_error(
                self.entry,
                "a read looked further back than the tie keeps",
            ));
        }
        let from = usize::try_from(start - self.retained_start).unwrap_or(usize::MAX);
        let to = usize::try_from(end - self.retained_start).unwrap_or(usize::MAX);
        Ok(self.retained.get(from..to))
    }
}

/// [`for_each_object_record`] for `archive import`'s writing passes: the same record loop, over a [`TiedSectionSource`], so the records handed to
/// `on_record` are the bytes the manifest's digest covers. The section's digest is compared when the loop ends, **or when `on_record` or the decode
/// fails** (a failure caused by changed bytes then says so, not what the changed bytes happened to be).
pub(super) fn for_each_object_record_tied<R: Read + Seek>(
    source: &mut R,
    entry: &ManifestEntry,
    object_type: ObjectType,
    on_record: impl FnMut(&ObjectEnvelope) -> Result<()>,
) -> Result<()> {
    let mut frames = TiedSectionSource::begin(source, entry)?;
    let classified = classify_frames(&mut frames, object_type, on_record);
    match classified {
        Ok(_) => frames.finish(),
        Err(error) => {
            frames.finish()?;
            Err(error)
        }
    }
}

/// One record of an object section as [`index_object_offsets_tied`] indexes it: its id, its absolute offset in the file, its frame length and its own
/// checksum.
pub(super) type IndexedRecord = (ObjectId, u64, usize, [u8; 32]);

/// 0.56.0 step W3c-5b (defect 1, shape (i)): an id -> (absolute byte offset, frame length) index
/// for one archive section's own sound records -- the seeking design
/// [`ArchiveObjectReader`]'s own doc comment names as the alternative rejected there (that
/// rejection was specific to `verify`, which never needs `Patch`/`Blob` content at all; `archive
/// import --adopt`'s own early in-the-way check does). Built the same way
/// [`crate::bundle::BundleAndLocalReader`]'s own `index_by_id` is: one streaming pass that records
/// a seek target per id, never a decoded object past the one callback call `decode_frames_with`
/// makes for it -- memory proportional to object *count*, never to a `Patch`'s own operations or
/// a `Blob`'s own bytes.
///
/// Correct only when the whole archive has already been confirmed internally consistent by
/// [`verify_archive`] (every production caller does exactly that, at stage 0, before this ever
/// runs): unlike [`for_each_object_record`], this never classifies or tolerates a damaged frame --
/// a `Failed` outcome here means the archive changed underfoot between that check and this one,
/// refused rather than silently producing an index with gaps.
///
/// 0.68.0 Series 1b: the pass runs over a [`TiedSectionSource`], and each record's own checksum is kept with its offset: [`decode_object_record_at_tied`] later
/// compares the checksum of the record it re-reads with this one, so a record read by seeking is the record the tied pass hashed.
pub(super) fn index_object_offsets_tied<R: Read + Seek>(
    source: &mut R,
    entry: &ManifestEntry,
    object_type: ObjectType,
) -> Result<Vec<IndexedRecord>> {
    let record_area_start = entry.offset + SECTION_HEADER_LEN as u64;
    let mut frames = TiedSectionSource::begin(source, entry)?;
    let mut ids = Vec::new();
    let decoded = decode_frames_with(
        object_type,
        &mut frames,
        Some(DEFAULT_BUNDLE_MAX_OBJECT_BYTES as u64),
        |record| {
            ids.push(record.envelope.object_id());
            Ok(())
        },
    );
    let summary = match decoded {
        Ok(summary) => summary,
        Err(error) => {
            frames.finish()?;
            return Err(error);
        }
    };
    frames.finish()?;
    let mut records = Vec::with_capacity(ids.len());
    for outcome in &summary.record_outcomes {
        if let ContainerRecordStatus::Evaluated {
            frame_len,
            checksum,
        } = outcome.status
        {
            records.push((
                record_area_start + outcome.offset as u64,
                frame_len,
                checksum,
            ));
        }
    }
    if records.len() != ids.len() {
        return Err(archive_changed_error(
            entry,
            "its records no longer decode as they did",
        ));
    }
    Ok(ids
        .into_iter()
        .zip(records)
        .map(|(id, (offset, frame_len, checksum))| (id, offset, frame_len, checksum))
        .collect())
}

/// Re-decode exactly one record at an offset and frame length [`index_object_offsets_tied`] indexed: the record read again must carry the checksum the tied pass saw.
pub(super) fn decode_object_record_at_tied<R: Read + Seek>(
    source: &mut R,
    entry: &ManifestEntry,
    object_type: ObjectType,
    offset: u64,
    frame_len: usize,
    expected_checksum: &[u8; 32],
) -> Result<ObjectEnvelope> {
    let mut frame_source = SectionFrameSource::new(source, offset, frame_len);
    let mut found: Option<ObjectEnvelope> = None;
    let summary = decode_frames_with(
        object_type,
        &mut frame_source,
        Some(DEFAULT_BUNDLE_MAX_OBJECT_BYTES as u64),
        |record| {
            found = Some(record.envelope.clone());
            Ok(())
        },
    )
    .map_err(|_| archive_changed_error(entry, "a record it indexed no longer decodes"))?;
    let same = matches!(
        summary.record_outcomes.first().map(|outcome| &outcome.status),
        Some(ContainerRecordStatus::Evaluated { checksum, .. }) if checksum == expected_checksum
    );
    match (same, found) {
        (true, Some(envelope)) => Ok(envelope),
        _ => Err(archive_changed_error(
            entry,
            "a record it indexed is not the one the check read",
        )),
    }
}

/// [`read_section_body_fully`] for `archive import`: the section's header and body are hashed as they are read and compared with the manifest's
/// digest for it, so the body returned is the body the check matched.
pub(super) fn read_section_body_tied<R: Read + Seek>(
    source: &mut R,
    entry: &ManifestEntry,
) -> Result<Vec<u8>> {
    if entry.length > MAX_SMALL_SECTION_BYTES {
        return Err(PrikkError::ObjectOverBound {
            declared_bytes: entry.length,
            bound_bytes: MAX_SMALL_SECTION_BYTES,
        });
    }
    let len = usize::try_from(entry.length)
        .map_err(|_| PrikkError::Integrity("archive section length overflow".to_string()))?;
    let mut frames = TiedSectionSource::begin(source, entry)?;
    frames.fill_to(SECTION_HEADER_LEN as u64 + entry.length)?;
    frames.finish()?;
    let body = frames
        .retained
        .get(SECTION_HEADER_LEN..)
        .map(<[u8]>::to_vec);
    match body {
        Some(body) if body.len() == len => Ok(body),
        _ => Err(archive_changed_error(entry, "it is not the length it was")),
    }
}

/// [`read_author_material`] for `archive import`, read through [`read_section_body_tied`].
pub(super) fn read_author_material_tied<R: Read + Seek>(
    source: &mut R,
    manifest: &ManifestView,
) -> Result<HashMap<String, Vec<AuthorKeyEntry>>> {
    let bytes = read_section_body_tied(
        source,
        find_entry(manifest, ArchiveSectionKind::AuthorKeys)?,
    )?;
    let replay = decode_author_key_records(&bytes)?;
    let mut map: HashMap<String, Vec<AuthorKeyEntry>> = HashMap::new();
    for entry in replay.entries {
        map.entry(entry.key_id.clone()).or_default().push(entry);
    }
    Ok(map)
}

/// Read one section's full body into memory -- only ever called for the three small, carried
/// key-material sections, bounded by [`MAX_SMALL_SECTION_BYTES`], never for an object container.
///
/// `pub(super)`: RFC 155 Part I-A's own `archive::import` needs this for the two resolved-ref-index
/// sections (to compute its landing plan, §9.5) as well, which this module never decodes past their
/// own outer checksum (`verify_archive` only cares that each resolved family's checksum matches --
/// it never needs the ref names inside, so [`stream_opaque_section`] is all it ever runs against
/// them). See [`ManifestView`]'s own doc note.
pub(super) fn read_section_body_fully<R: Read + Seek>(
    source: &mut R,
    entry: &ManifestEntry,
) -> Result<Vec<u8>> {
    if entry.length > MAX_SMALL_SECTION_BYTES {
        return Err(PrikkError::ObjectOverBound {
            declared_bytes: entry.length,
            bound_bytes: MAX_SMALL_SECTION_BYTES,
        });
    }
    source.seek(SeekFrom::Start(entry.offset + SECTION_HEADER_LEN as u64))?;
    let len = usize::try_from(entry.length)
        .map_err(|_| PrikkError::Integrity("archive section length overflow".to_string()))?;
    let mut body = vec![0u8; len];
    source.read_exact(&mut body)?;
    Ok(body)
}

/// `pub(super)`: `archive::import`'s own reuse, see [`ManifestView`]'s own doc note.
pub(super) fn find_entry(
    manifest: &ManifestView,
    kind: ArchiveSectionKind,
) -> Result<&ManifestEntry> {
    manifest
        .entries
        .iter()
        .find(|entry| entry.kind.wire_code() == kind.wire_code())
        .ok_or_else(|| {
            PrikkError::Integrity(format!(
                "archive manifest's own {} section vanished after validation",
                kind.label()
            ))
        })
}

fn read_maintainer_policy<R: Read + Seek>(
    source: &mut R,
    manifest: &ManifestView,
) -> Result<MaintainerTrustPolicy> {
    let keys_bytes = read_section_body_fully(
        source,
        find_entry(manifest, ArchiveSectionKind::MaintainerKeys)?,
    )?;
    let policy_bytes = read_section_body_fully(
        source,
        find_entry(manifest, ArchiveSectionKind::TrustPolicy)?,
    )?;
    let key_replay = decode_trust_key_records(&keys_bytes)?;
    let mut key_map: HashMap<String, [u8; 32]> = HashMap::new();
    for entry in key_replay.entries {
        key_map.insert(entry.key_id, entry.public_key);
    }
    let policy_replay = decode_trust_policy_records(&policy_bytes)?;
    let current_ids = policy_replay
        .entries
        .last()
        .map(|entry| entry.key_ids.clone())
        .unwrap_or_default();
    let keys = current_ids
        .into_iter()
        .filter_map(|key_id| {
            key_map.get(&key_id).map(|public_key| AdoptedMaintainerKey {
                key_id,
                public_key: *public_key,
            })
        })
        .collect();
    Ok(MaintainerTrustPolicy {
        keys,
        retired: Vec::new(),
    })
}

/// `pub(super)`: RFC 155 Part I-A's own stage 2 needs the identical carried author-key material
/// this module's own signature checks already decode -- see [`ManifestView`]'s own doc note.
pub(super) fn read_author_material<R: Read + Seek>(
    source: &mut R,
    manifest: &ManifestView,
) -> Result<HashMap<String, Vec<AuthorKeyEntry>>> {
    let bytes = read_section_body_fully(
        source,
        find_entry(manifest, ArchiveSectionKind::AuthorKeys)?,
    )?;
    let replay = decode_author_key_records(&bytes)?;
    let mut map: HashMap<String, Vec<AuthorKeyEntry>> = HashMap::new();
    for entry in replay.entries {
        map.entry(entry.key_id.clone()).or_default().push(entry);
    }
    Ok(map)
}

/// `pub(super)`: RFC 155 Part I-A's own `archive::import` re-locates the manifest the same way
/// [`verify_archive`] already did, over the same reader -- see [`ManifestView`]'s own doc note.
pub(super) fn read_end_trailer<R: Read + Seek>(
    source: &mut R,
) -> Result<(u64, u64, u64, [u8; 32])> {
    let total_len = source.seek(SeekFrom::End(0))?;
    if total_len < END_TRAILER_LEN_USIZE as u64 + 8 {
        return Err(PrikkError::MalformedData(
            "archive is too short to contain an end trailer".to_string(),
        ));
    }
    source.seek(SeekFrom::Start(0))?;
    let mut archive_magic = [0u8; 8];
    source.read_exact(&mut archive_magic)?;
    if &archive_magic != ARCHIVE_MAGIC {
        return Err(PrikkError::MalformedData(
            "not a PREPO001 archive: wrong magic".to_string(),
        ));
    }
    source.seek(SeekFrom::End(-(END_TRAILER_LEN_USIZE as i64)))?;
    let mut trailer = [0u8; END_TRAILER_LEN_USIZE];
    source.read_exact(&mut trailer)?;
    if &trailer[0..8] != END_TRAILER_MAGIC {
        return Err(PrikkError::MalformedData(
            "archive end trailer has the wrong magic -- truncated, or not an archive".to_string(),
        ));
    }
    let manifest_offset = u64::from_be_bytes(trailer[8..16].try_into().unwrap_or([0u8; 8]));
    let manifest_length = u64::from_be_bytes(trailer[16..24].try_into().unwrap_or([0u8; 8]));
    let manifest_checksum: [u8; 32] = trailer[24..56].try_into().unwrap_or([0u8; 32]);
    Ok((
        total_len,
        manifest_offset,
        manifest_length,
        manifest_checksum,
    ))
}

/// V2's own fix (review `rfc155-impl-V-review-v1` finding V1a): `manifest_checksum` (from the end
/// trailer) is checked against the manifest's own real bytes **before** `decode_manifest_bytes`
/// turns any of them into a field this call trusts -- a mismatch refuses by name, never silently
/// decoding a manifest that does not match what the trailer says it should be.
/// `pub(super)`: RFC 155 Part I-A's own reuse -- see [`ManifestView`]'s own doc note.
pub(super) fn read_manifest<R: Read + Seek>(
    source: &mut R,
    manifest_offset: u64,
    manifest_length: u64,
    manifest_checksum: [u8; 32],
) -> Result<ManifestView> {
    if manifest_length > MAX_MANIFEST_BYTES {
        return Err(PrikkError::ObjectOverBound {
            declared_bytes: manifest_length,
            bound_bytes: MAX_MANIFEST_BYTES,
        });
    }
    source.seek(SeekFrom::Start(manifest_offset))?;
    let len = usize::try_from(manifest_length)
        .map_err(|_| PrikkError::Integrity("archive manifest length overflow".to_string()))?;
    let mut body = vec![0u8; len];
    source.read_exact(&mut body)?;
    let actual_checksum = prikk_hash::sha256(&body);
    if actual_checksum != manifest_checksum {
        return Err(PrikkError::MalformedData(
            "archive manifest failed its own checksum -- refusing the whole archive".to_string(),
        ));
    }
    decode_manifest_bytes(&body)
}

fn decode_manifest_bytes(body: &[u8]) -> Result<ManifestView> {
    let mut cursor = ByteCursor::new(body);
    let magic = cursor.read_array::<8>()?;
    if &magic != MANIFEST_MAGIC {
        return Err(PrikkError::MalformedData(
            "archive manifest has the wrong magic".to_string(),
        ));
    }
    let repository_format = cursor.read_u32()?;
    let tool_version = cursor.read_string_u16()?;
    let count = cursor.read_u64()?;
    if count > MAX_MANIFEST_ENTRIES {
        // External review 023: this bounds a *count* of entries, not a byte length --
        // `CountOverBound`, not `ObjectOverBound`, so the refusal names what is actually bounded.
        return Err(PrikkError::CountOverBound {
            declared_what: "the archive manifest",
            unit: "sections",
            declared_count: count,
            bound_count: MAX_MANIFEST_ENTRIES,
        });
    }
    let mut entries = Vec::with_capacity(usize::try_from(count).unwrap_or(0));
    for _ in 0..count {
        let code = cursor.read_u16()?;
        let offset = cursor.read_u64()?;
        let length = cursor.read_u64()?;
        let checksum = cursor.read_array::<32>()?;
        let kind = ArchiveSectionKind::from_wire_code(code).ok_or_else(|| {
            PrikkError::MalformedData(format!(
                "archive manifest names unknown section kind {code} -- refusing the whole archive"
            ))
        })?;
        entries.push(ManifestEntry {
            kind,
            offset,
            length,
            checksum,
        });
    }
    if !cursor.is_finished() {
        return Err(PrikkError::MalformedData(
            "trailing bytes in archive manifest".to_string(),
        ));
    }
    Ok(ManifestView {
        repository_format,
        tool_version,
        entries,
    })
}

/// The handoff's own security section: *"An unknown, duplicated or missing section is a refusal
/// naming it."* Checked in full before any section body is read.
/// `total_len` (the real file length, from a plain `seek(End(0))` -- no allocation) must equal the
/// manifest's own declared end plus the fixed trailer. This is what makes every entry's own
/// `length` a bounded quantity rather than an arbitrary `u64` from the wire: entries are checked
/// below to be contiguous from byte 8 up to `manifest_offset`, so no entry's `length` can exceed
/// `total_len` once this holds -- the bound every `vec![0u8; n]` allocation sized by a section's own
/// `length` elsewhere in this module relies on (DC-86 discipline, checked once, here, rather than
/// re-derived at each allocation site).
fn validate_manifest_shape(
    manifest: &ManifestView,
    manifest_offset: u64,
    manifest_length: u64,
    total_len: u64,
) -> Result<()> {
    // V2's own fix (review `rfc155-impl-V-review-v1` finding V1b): the manifest checksum (checked
    // just before this call, in `read_manifest`) only proves the bytes are the ones a real export
    // wrote -- not that *this build* knows how to read the format number carried inside them. A
    // future build may legitimately write a format this one predates.
    crate::artifact_format::require_known_declared_format(
        crate::artifact_format::ArtifactKind::Archive,
        manifest.repository_format,
    )?;
    let claimed_end = manifest_offset
        .checked_add(manifest_length)
        .and_then(|sum| sum.checked_add(END_TRAILER_LEN_USIZE as u64))
        .ok_or_else(|| PrikkError::Integrity("archive manifest end overflow".to_string()))?;
    if claimed_end != total_len {
        return Err(PrikkError::MalformedData(format!(
            "archive manifest's own declared end ({claimed_end} bytes) does not match the \
             archive's real length ({total_len} bytes) -- refusing the whole archive"
        )));
    }
    let required: Vec<ArchiveSectionKind> = persisted_object_types()
        .into_iter()
        .map(ArchiveSectionKind::ObjectContainer)
        .chain([
            ArchiveSectionKind::RefLog,
            ArchiveSectionKind::RefPointerIndex,
            ArchiveSectionKind::ReceivedIndex,
            ArchiveSectionKind::TrustPolicy,
            ArchiveSectionKind::MaintainerKeys,
            ArchiveSectionKind::AuthorKeys,
        ])
        .collect();

    let mut seen: HashSet<u16> = HashSet::new();
    for entry in &manifest.entries {
        let code = entry.kind.wire_code();
        if !seen.insert(code) {
            return Err(PrikkError::MalformedData(format!(
                "archive manifest carries its {} section twice -- refusing the whole archive",
                entry.kind.label()
            )));
        }
    }
    for kind in &required {
        if !seen.contains(&kind.wire_code()) {
            return Err(PrikkError::MalformedData(format!(
                "archive manifest is missing its {} section -- refusing the whole archive",
                kind.label()
            )));
        }
    }
    if seen.len() != required.len() {
        return Err(PrikkError::MalformedData(
            "archive manifest carries a section kind outside the fixed allow-list -- refusing the \
             whole archive"
                .to_string(),
        ));
    }

    let mut expected_offset = 8u64; // the archive magic's own length
    for entry in &manifest.entries {
        if entry.offset != expected_offset {
            return Err(PrikkError::MalformedData(format!(
                "archive manifest's section layout disagrees with itself at byte offset \
                 {expected_offset} -- refusing the whole archive"
            )));
        }
        expected_offset = expected_offset
            .checked_add(super::section_total_len(entry.length)?)
            .ok_or_else(|| PrikkError::Integrity("archive section layout overflow".to_string()))?;
    }
    if expected_offset != manifest_offset {
        return Err(PrikkError::MalformedData(
            "archive manifest's own section layout does not reach the manifest's own declared \
             offset -- refusing the whole archive"
                .to_string(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;

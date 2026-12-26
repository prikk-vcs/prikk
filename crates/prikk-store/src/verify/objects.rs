//! Container-based object verification (RFC 102 Stage 3) and dormant loose-file temp-debris
//! classification (design-v1.md §12.3 item 3: kept, cannot fire under format-3, not removed as a
//! side effect of this stage).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use prikk_error::{PrikkError, Result};
use prikk_object::{BlockPayload, ObjectEnvelope, ObjectId, ObjectType};

use super::{
    AuthorSignatureVerification, BlockSealVerification, ObjectVerification,
    PublicationTrustVerifier, verify_block_payload,
};
use crate::block_state::{BlockStateOutcome, LineageStateMemo, verify_blocks_topological};
use crate::foundation::container::{self, ContainerRecordOutcome, ContainerRecordStatus};
use crate::foundation::fsutil::{EntryKind, inspect_entry, list_directory, read_file_if_exists};
use crate::foundation::index::replay_index;
use crate::foundation::layout::{ContainerSlot, RepositoryLayout, persisted_object_types};
use crate::merge::evidence::AncestryMemo;
use crate::not_replayed::NotReplayedNote;
use crate::object_store::ObjectReader;
use crate::signature_diagnostics::{
    SignatureEnvelopeIssue, SignatureEnvelopeSource, classify_signature_envelope,
};
use crate::wal::WalReplay;

/// **The way out of a damaged small container**, each walked to `verify` exit 0 **and to the user's branch and files back** (0.70.0 1a-fix, 1a-fix-2; `.git-exclude/logs/0.70.0-series-1a-fix/`).
/// `doctor` runs this same stage and prints this same sentence, so the sentence cannot send the reader to `doctor` (0.48.0 to 0.69.0 it said *run doctor for diagnosis*, and `doctor`
/// said it back). No command repairs a damaged entry in place: the container is history that is neither compacted nor pruned.
///
/// **A plain `archive import` puts the history beside the branch (`remotes/heads/main`), not on it: `verify` exits 0 and `heads/main` is empty.** The way out names `archive import
/// <archive> --adopt`, which lands the branch and its files; and **the order is trust first, then `--adopt`** (`--adopt` into a repository that trusts no maintainer ends at `verify` 1).
///
/// The author key container: the copy of this repository's own `.prikk/`, or a new repository that trusts the same maintainer keys (`trust maintainer add` of each, or `trust import` of an
/// export) given an earlier archive (the archive carries the author keys, and `archive import` records them).
const AUTHOR_KEY_CONTAINER_WAY_OUT: &str = "a copy of this repository's own `.prikk/` directory from a backup taken before the damage, or a new repository that trusts the same maintainer keys (`prikk trust maintainer add` of each key, or `prikk trust import` of a `prikk trust export` file) given an earlier archive by `prikk archive import <archive> --adopt`";

/// The two trust containers: the copy of `.prikk/`, or a new repository (`prikk init`) given the trust record by `prikk trust import` of a `prikk trust export` file taken before the
/// damage, and then the history by `prikk archive import <archive> --adopt` of an earlier archive (**an archive carries no trust record, so it cannot bring the trust back alone**).
/// Either way, every trust change made since that backup is re-applied.
const TRUST_CONTAINER_WAY_OUT: &str = "a copy of this repository's own `.prikk/` directory from a backup taken before the damage, or a new repository (`prikk init`) given the trust record by `prikk trust import` of a `prikk trust export` file taken before the damage and then the history by `prikk archive import <archive> --adopt` of an earlier archive (an archive carries no trust record); either way, re-apply every trust change made since that backup";

/// Outcome of attempting to verify one persisted object record (DC-95 Stage 2 Level 2, Phase A). No
/// `NotEvaluated` variant: Phase A's per-object checks (decode, schema, signature, trust, reference
/// existence) have no real dependency on any *other* object's own outcome (Step 0 §1.1) -- every
/// object is independently attempted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectItemStatus {
    /// The object's own checks all passed, and it has a matching index entry.
    Evaluated(ObjectVerification),
    /// The object's own checks all passed, but no index entry names it (design-v1.md §12/§10.2's
    /// ruling): rebuildable, so **not** a failure -- explicitly excluded from `has_item_failure()`,
    /// the same way `Evaluated` is. Carries the same data `Evaluated` does; only the classification
    /// differs.
    Unindexed(ObjectVerification),
    /// Some check for this specific object failed -- either the container record's own framing
    /// (bad checksum, malformed envelope) or a downstream check (schema, signature, trust,
    /// reference existence). Its signature-envelope findings and (for a `Block`) merge-baseline
    /// divergence and `pending_v3_blocks` contribution are *not* recorded -- this object's own
    /// verification did not run to completion, so nothing derived partway through it is reported.
    #[non_exhaustive]
    Failed {
        /// The error the check raised.
        message: String,
        /// 0.56.0 step 3d (A6): whether this is genuine corruption or specifically a path this
        /// version's own path rule refuses (a newer `prikk` version may have written it). Carried
        /// here, alongside `message`, because by this point the original `PrikkError` is gone --
        /// a reader downstream (`doctor`'s advice) needs the classification, not just the text.
        kind: prikk_error::DecodeFailureKind,
        /// 0.57.0 step 3 (S3): the object's id, when the record decoded far enough to have one (a
        /// downstream check failed). `None` when the container frame itself is unreadable: it has no
        /// id to give.
        object_id: Option<ObjectId>,
    },
}

/// One object record's resolved outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectItemOutcome {
    /// The object-type container this record was scanned under.
    pub object_type: ObjectType,
    /// A display-only locator for this record -- `container_slot_path`'s own path with the record's
    /// byte offset appended (`#1234`). Not a real filesystem path (a container holds many records
    /// per file); kept as `PathBuf` because every consumer of this field only ever calls `.display()`
    /// on it.
    pub path: PathBuf,
    /// How this object's own verification resolved.
    pub status: ObjectItemStatus,
}

/// A frame in an object container that does not parse and is not *complete* -- a torn frame, which is one whose claimed body
/// is not fully present, or whose checksum fails with a later sound frame starting inside its claimed range (0.49.0 step 5,
/// round 2 U2; see `foundation::container::checksum_mismatch_is_complete`): an **interrupted append** (RFC 162 rule 2,
/// superseding RFC 160 F3 Addendum 1's index-membership rule -- "the index is never evidence of anything"). It is reported
/// here as a warning, unconditionally
/// -- not damage by default. Separately, `verify.rs`'s own connectivity pass checks whether anything that still matters (a sealed
/// block's state, a queued patch, a ref tip) references an object this scan could not read; if so, *that* check fails and names the
/// referencing work directly, regardless of whether the corresponding frame is reported here as a remnant.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct InterruptedAppend {
    /// The object-type container the frame is in.
    pub object_type: ObjectType,
    /// A display-only locator, as [`ObjectItemOutcome::path`]'s.
    pub path: PathBuf,
    /// The frame's byte offset in its container.
    pub offset: usize,
    /// Why the frame does not parse.
    pub message: String,
}

pub(super) struct ObjectSummary {
    /// Phase A: one outcome per object record scanned, in scan order (container order, per type, in
    /// `persisted_object_types()` order).
    pub(super) item_outcomes: Vec<ObjectItemOutcome>,
    /// Phase B: one outcome per `CurrentV6` Block whose Phase A check succeeded, in the
    /// state-dependency order `verify_blocks_topological` resolved them (DC-92 §4.2) -- not scan
    /// order.
    pub(super) topological_outcomes: Vec<BlockStateOutcome>,
    pub(super) signature_issues: Vec<SignatureEnvelopeIssue>,
    pub(super) merge_baseline_divergences: Vec<super::MergeBaselineDivergence>,
    pub(super) block_seals: Vec<BlockSealVerification>,
    /// Per stored Block record (a Block id can have several, RFC 156): the adopted key whose signature
    /// verified, if any. Folded to the latest record per Block into `block_seals` once the scan is whole.
    pub(super) block_seal_records: Vec<(ObjectId, Option<String>)>,
    /// 0.57.0 step 3 (S3): every reached Block's recorded sealers and outcomes, scan order.
    pub(super) block_sealers: Vec<super::BlockSealers>,
    /// Unparseable frames nothing names (see [`InterruptedAppend`]).
    pub(super) interrupted_appends: Vec<InterruptedAppend>,
    /// RFC 162 Addendum 1 fix 3: the object index's own trailing-partial byte count, set once from
    /// the same `index_replay` rule 1 already scans -- never merged by [`Self::add`], since it is a
    /// whole-index fact, not a per-container-type one.
    pub(super) trailing_partial_index_bytes: usize,
    /// RFC 162 Addendum 1 fix 3: whether the object index has an interior record that failed to
    /// decode. Same non-merge rule as `trailing_partial_index_bytes`.
    pub(super) index_interior_damage: bool,
    /// RFC 164 Addendum 1 (N7): one entry per persisted object type, in `persisted_object_types()`
    /// order, naming its own container's trailing partial byte count -- the WAL/pointer-index-style
    /// tail-by-position `decode_container_records` already computes (`sound_frame_after_partial`),
    /// simply never surfaced past this module before now. A genuinely torn frame with nothing sound
    /// after it stays out of `interrupted_appends` (that path is for a frame whose own shape is not
    /// tail-shaped, i.e. `TrailingPartial` never reaches it) -- this is the aggregate count `verify`
    /// reports as a short warning, mirroring the seven Rule-A files' own line exactly.
    pub(super) object_container_tails: Vec<(ObjectType, usize)>,
    /// RFC 164 Rule E: a stored object's own dangling reference, when the object making it is not
    /// itself reachable from committed state.
    pub(super) unreferenced_remnants: Vec<super::UnreferencedRemnant>,
    /// 0.54.0 B1: a stored `Block` or `RefState` that nothing in committed state reaches -- the
    /// identical reachability test above, applied to the object itself rather than one of its
    /// references.
    pub(super) unreached_objects: Vec<super::UnreachedObject>,
    /// 0.71.0 Series 3c: received history that does not replay and that nothing local reaches.
    pub(super) not_replayed_notes: Vec<crate::not_replayed::NotReplayedNote>,
    /// 0.57.0 U3: a patch naming a non-ASCII path in a repository whose format does not admit one.
    pub(super) non_ascii_paths_in_old_format: Vec<super::NonAsciiPathInOldFormat>,
    /// 0.57.0 U3b: sealed blocks whose paths collide under this version's rule (a warning).
    pub(super) sealed_path_collisions: Vec<super::SealedPathCollision>,
}

impl ObjectSummary {
    fn empty() -> Self {
        Self {
            item_outcomes: Vec::new(),
            topological_outcomes: Vec::new(),
            signature_issues: Vec::new(),
            merge_baseline_divergences: Vec::new(),
            block_seals: Vec::new(),
            block_seal_records: Vec::new(),
            block_sealers: Vec::new(),
            interrupted_appends: Vec::new(),
            trailing_partial_index_bytes: 0,
            index_interior_damage: false,
            object_container_tails: Vec::new(),
            unreferenced_remnants: Vec::new(),
            unreached_objects: Vec::new(),
            not_replayed_notes: Vec::new(),
            non_ascii_paths_in_old_format: Vec::new(),
            sealed_path_collisions: Vec::new(),
        }
    }

    /// A Block stored twice (a superseding record carrying the union of two signature sets, RFC 156) is one
    /// Block, and its **latest** record is the current one -- the one every reader (`log` included) sees.
    /// So the sealed-Block list the text prints (`sealed blocks:`) and the JSON's `block_seals` hold it
    /// once, and a later record with no trusted sealer removes an earlier record's trusted one. O(records).
    fn collapse_to_latest_record(&mut self) {
        let records = std::mem::take(&mut self.block_seal_records);
        self.block_seals = latest_per_block(records, |record| record.0)
            .into_iter()
            .filter_map(|(block_id, key)| {
                key.map(|sealed_by_key_id| BlockSealVerification {
                    block_id,
                    sealed_by_key_id,
                })
            })
            .collect();
        let sealers = std::mem::take(&mut self.block_sealers);
        self.block_sealers = latest_per_block(sealers, |sealers| sealers.block_id);
    }

    fn add(&mut self, other: Self) {
        self.item_outcomes.extend(other.item_outcomes);
        self.topological_outcomes.extend(other.topological_outcomes);
        self.signature_issues.extend(other.signature_issues);
        self.merge_baseline_divergences
            .extend(other.merge_baseline_divergences);
        self.block_seals.extend(other.block_seals);
        self.block_seal_records.extend(other.block_seal_records);
        self.block_sealers.extend(other.block_sealers);
        self.interrupted_appends.extend(other.interrupted_appends);
        self.object_container_tails
            .extend(other.object_container_tails);
        self.unreached_objects.extend(other.unreached_objects);
        self.not_replayed_notes.extend(other.not_replayed_notes);
        self.non_ascii_paths_in_old_format
            .extend(other.non_ascii_paths_in_old_format);
        self.sealed_path_collisions
            .extend(other.sealed_path_collisions);
        self.unreferenced_remnants
            .extend(other.unreferenced_remnants);
    }
}

pub(super) fn verify_objects(
    layout: &RepositoryLayout,
    object_store: &impl ObjectReader,
    trust_verifier: &mut PublicationTrustVerifier<'_>,
    default_wal_replay: Option<&WalReplay>,
    pointers_read: &Result<crate::refs::PointerIndexReplay>,
    closed: &std::collections::BTreeMap<String, ObjectId>,
) -> Result<ObjectSummary> {
    // DC-92 §4.2: Phase A (below) collects every CurrentV6 Block's already-decoded payload instead
    // of verifying its state inline, in whatever order the generic scan visits objects. Phase B
    // (`verify_blocks_topological`, after the loop) verifies them in state-dependency order instead,
    // against one shared memo constructed here and evicted from as it goes.
    //
    // DC-95 Stage 2 Level 2: Phase A and Phase B are independently item-contained (Step 0 §1). A
    // single object's own Phase A failure does not prevent scanning every other object. Phase B's
    // own item containment lives in `verify_blocks_topological` itself.
    let mut lineage_memo = LineageStateMemo::new();
    let mut blocks = BlockWork::default();
    let mut summary = ObjectSummary::empty();

    // RFC 162 rule 1: the object index is a pure cache, and a reader never refuses while the
    // containers are sound. This used to abort the whole `Objects` stage on any index item failure
    // (RFC 102 Stage 2's own reasoning, since superseded); now, when the index itself is damaged, its
    // membership is derived from a fresh in-memory container scan instead -- the same fallback
    // `object_store.rs::resolve_object_location_entries` uses for every other reader, chosen here for the same
    // reason: `verify` is documented read-only end to end (RFC 111 §6.1), so it must not persist a
    // repair the way `doctor --repair-index` does.
    let index_replay = replay_index(layout)?;
    // Addendum 1 fix 3: "accepted" (rule 1's own scan-fallback below) must not mean "unreported" --
    // captured once here, from the same replay rule 1 already pays for, before it is either kept or
    // discarded in favor of a fresh container scan.
    summary.trailing_partial_index_bytes = index_replay.trailing_partial_bytes;
    summary.index_interior_damage = index_replay.has_item_failure();
    // Series 3a: what the index promises is read from the replay **as it is** (not from the in-memory rebuild below, which names no failed frame): a frame that does not parse and that a
    // whole index does not name is the leftover of a stopped write.
    let naming = crate::foundation::index::IndexNaming::from_replay(&index_replay);
    let index_entries: Vec<crate::foundation::index::IndexEntry> =
        if index_replay.has_item_failure() {
            crate::foundation::index::rebuild_index_from_containers(layout)?
        } else {
            index_replay.entries.clone()
        };
    // RFC 160 F3: **the small record containers `verify` would otherwise read only by chance.** The author key index is consulted only
    // when a patch sits in a container, the trust policy only when a block or ref state needs its signer checked, and an unsealed
    // repository needs neither -- so a damaged entry in either (a header whose length no record could have, a snapshot whose body will
    // not decode) was reported by nobody unless some other check happened to read it. Each is reported here, on the same footing as
    // the object index above: a stage failure naming the container, before anything is classified against it.
    for (name, damaged, way_out) in [
        (
            "author key container",
            crate::author::author_key_index::replay_author_keys(layout)?.has_item_failure(),
            AUTHOR_KEY_CONTAINER_WAY_OUT,
        ),
        (
            "trust key container",
            crate::trust_index::replay_trust_keys(layout)?.has_item_failure(),
            TRUST_CONTAINER_WAY_OUT,
        ),
        (
            "trust policy container",
            crate::trust_index::replay_trust_policy(layout)?.has_item_failure(),
            TRUST_CONTAINER_WAY_OUT,
        ),
    ] {
        if damaged {
            return Err(PrikkError::Integrity(format!(
                "{name} has a damaged entry; no repair exists -- preserve the repository; the way out is {way_out}"
            )));
        }
    }
    let indexed_ids: HashSet<ObjectId> =
        index_entries.iter().map(|entry| entry.object_id).collect();

    // design-v1.md §12/§10.2's ruling: "the bytes found are validated by recomputing the content
    // hash... a mismatch is a reported defect." Ordinary reads (`FileObjectStore::read_object`) check
    // this lazily, one id at a time. `verify`'s own job is the full, proactive scan (the same ruling:
    // "`verify` does the full scan") -- so every index entry is cross-checked here against what its
    // own claimed location actually decodes to, not left to be discovered only if and when something
    // happens to read that exact id later.
    //
    // A *decode* failure at the entry's own location (checksum mismatch, malformed envelope) is
    // deliberately **not** escalated here -- it is already reported as its own item-level
    // `ObjectItemStatus::Failed` by the per-record container scan below (RFC 102 Stage 2's
    // isolate-and-continue containment), and re-erroring on it here would turn an already-contained
    // item defect into a whole-stage abort. Only a location that decodes *successfully but to the
    // wrong id* is a genuine index-integrity defect, not merely a damaged record the index happens to
    // point at.
    //
    // **But an indexed entry whose record cannot be read at all is reported by nobody unless it is reported here** (RFC 160 §7). The
    // container scan tolerates a frame whose header claims more bytes than remain as a *torn tail* -- the harmless remnant of an
    // interrupted append -- and a genuine torn tail can never have an index entry, because the index is appended only after the
    // record is durable. So an entry that names a record no read can produce is damage the scan calls a torn tail; it is collected
    // here and reported as its own `Failed` item after the scan, unless the scan already reported a failure at that same offset.
    let mut unreadable: Vec<(&crate::foundation::index::IndexEntry, String)> = Vec::new();
    for entry in &index_entries {
        let envelope = match crate::foundation::index::read_object_envelope_at(layout, entry) {
            Ok(envelope) => envelope,
            Err(err) => {
                unreadable.push((entry, err.to_string()));
                continue;
            }
        };
        let computed = envelope.object_id();
        if computed != entry.object_id {
            return Err(PrikkError::Integrity(format!(
                "index entry for {} resolves to an envelope with computed id {computed}",
                entry.object_id
            )));
        }
    }

    // RFC 164 Rule E: computed once per run, from committed state only, and reused for every
    // object type's own missing-reference classification below.
    let reachability = super::reachability::compute_reachability(
        layout,
        object_store,
        default_wal_replay,
        pointers_read,
        closed,
    )?;
    for object_type in persisted_object_types() {
        summary.add(verify_object_type_container(
            layout,
            object_store,
            object_type,
            trust_verifier,
            &mut blocks,
            IndexView {
                ids: &indexed_ids,
                naming: &naming,
            },
            &reachability,
        )?);
    }
    summary.collapse_to_latest_record();
    for (entry, message) in unreadable {
        let locator = layout
            .container_slot_path(entry.object_type, entry.slot)
            .join(format!("#{}", entry.offset));
        let already_reported = summary.item_outcomes.iter().any(|outcome| {
            outcome.object_type == entry.object_type
                && outcome.path == locator
                && matches!(outcome.status, ObjectItemStatus::Failed { .. })
        });
        // RFC 162 rule 2: the container scan no longer knows about index membership, so it always
        // classifies this same frame as an unreferenced remnant first (`interrupted_appends`) -- an
        // entry that still names it, promoted to `Failed` here, is damage, not an unreferenced one, so
        // drop the now-contradictory warning for the same offset before adding the failed item.
        let entry_offset = usize::try_from(entry.offset).ok();
        summary.interrupted_appends.retain(|remnant| {
            !(remnant.object_type == entry.object_type && Some(remnant.offset) == entry_offset)
        });
        if already_reported {
            continue;
        }
        summary.item_outcomes.push(ObjectItemOutcome {
            object_type: entry.object_type,
            path: locator,
            status: ObjectItemStatus::Failed {
                message: format!(
                    "index entry for {} names a record at offset {} that cannot be read: {message}",
                    entry.object_id, entry.offset
                ),
                // Container framing, never a path-rule refusal: this is a record this scan could not
                // even read as a frame, well below any patch-operation decode.
                kind: prikk_error::DecodeFailureKind::Corrupt,
                // The index entry names the record: its id is the entry's.
                object_id: Some(entry.object_id),
            },
        });
    }
    scan_loose_file_temp_debris(layout)?;

    let mut topological =
        verify_blocks_topological(object_store, &blocks.pending_v3_blocks, &mut lineage_memo)?;
    // 0.57.0 U4: a block this version's path rule cannot read, that nothing reaches, is a warning like every other
    // unreached object (it is already in `unreached_objects`), not a failure with no way out.
    let unreached_blocks: std::collections::BTreeSet<ObjectId> = summary
        .unreached_objects
        .iter()
        .filter(|unreached| unreached.object_type == ObjectType::Block)
        .map(|unreached| unreached.object_id)
        .collect();
    crate::block_state::excuse_unreached_outside_version_rule(
        &mut topological.outcomes,
        &unreached_blocks,
    );
    // A block that does not replay and that no local ref, tag, queued work or retirement's point reaches is a note, not a failure -- whether a received ref reaches it or nothing does -- **when the
    // reachability walk finished** (if it did not, what it could not read may reach the block, and nothing is excused).
    // A wrong shape is not a state that does not replay: it stays a failure wherever the block is (the record is not what a writer of this version makes).
    let wrong_shape: std::collections::BTreeSet<ObjectId> = blocks
        .pending_v3_blocks
        .iter()
        .filter(|(_, payload)| crate::block_state::validate_block_v2_shape(payload).is_err())
        .map(|(id, _)| *id)
        .collect();
    for (block_id, reason, reached_by) in
        crate::not_replayed::excuse_not_replayed(&mut topological.outcomes, |id| {
            if wrong_shape.contains(id) {
                None
            } else {
                crate::not_replayed::what_reaches(
                    id,
                    [
                        &reachability.all,
                        &reachability.local,
                        &reachability.trust_reached,
                    ],
                    reachability.incomplete.is_none(),
                )
            }
        })
    {
        summary.not_replayed_notes.push(NotReplayedNote {
            object_id: block_id,
            object_type: ObjectType::Block,
            reached_by,
            reason,
        });
    }
    // 0.57.0 U3b: one finding per distinct colliding pair, counting the **tip** blocks whose state holds it. Only a reached block
    // that no other block derives its state from is a tip: that is the state `extract`, a checkout and `branch switch` would
    // write, and the one a rename-and-reseal changes. An earlier block of a branch that has since renamed one of the two paths is
    // immutable history, its collision is no longer anyone's to fix, and it is not reported.
    let derived_from: std::collections::BTreeSet<ObjectId> = blocks
        .pending_v3_blocks
        .iter()
        .filter_map(|(_, payload)| crate::block_state::state_derivation_parent(payload))
        .collect();
    for outcome in &topological.outcomes {
        let Some((first, second)) = &outcome.path_collision else {
            continue;
        };
        if derived_from.contains(&outcome.block_id) || unreached_blocks.contains(&outcome.block_id)
        {
            continue;
        }
        match summary
            .sealed_path_collisions
            .iter_mut()
            .find(|found| &found.first_path == first && &found.second_path == second)
        {
            Some(found) => found.blocks += 1,
            None => summary
                .sealed_path_collisions
                .push(super::SealedPathCollision {
                    block_id: outcome.block_id,
                    first_path: first.clone(),
                    second_path: second.clone(),
                    blocks: 1,
                }),
        }
    }
    summary.topological_outcomes = topological.outcomes;
    Ok(summary)
}

/// What the object index says, read once per run: the ids it lists and which frames it names (Series 3a: a frame that does not parse is damage when an entry names it).
#[derive(Clone, Copy)]
struct IndexView<'a> {
    ids: &'a HashSet<ObjectId>,
    naming: &'a crate::foundation::index::IndexNaming,
}

fn verify_object_type_container(
    layout: &RepositoryLayout,
    object_store: &impl ObjectReader,
    object_type: ObjectType,
    trust_verifier: &mut PublicationTrustVerifier<'_>,
    blocks: &mut BlockWork,
    index: IndexView<'_>,
    reachability: &super::reachability::Reachability,
) -> Result<ObjectSummary> {
    let IndexView {
        ids: indexed_ids,
        naming,
    } = index;
    let mut summary = ObjectSummary::empty();
    #[cfg(test)]
    let _whole_read_scope = crate::foundation::fsutil::whole_read_guard::declare("verify-scan");
    let container_path = layout.container_slot_path(object_type, ContainerSlot::A);
    let relative = layout.repository_relative(&container_path)?;
    let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative)? else {
        // Every container name is allocated at `init` (handoff criterion 1); a missing file here is
        // the same "nothing to scan" case an empty container already reads as, not a structural
        // error -- mirrors `Wal::replay()`'s own missing-file tolerance.
        return Ok(summary);
    };
    let replay = container::decode_container_records(object_type, &bytes)?;
    // RFC 164 Addendum 1 (N7): a reporting-only aggregate, deliberately not a reclassification.
    // `replay.trailing_partial_bytes` is only ever set by the narrow case where fewer bytes remain
    // than one header (`TrailingPartial`) -- object containers' own `Invalid` branch, unlike the
    // seven Rule-A files' decode loops, never checks whether a sound frame follows a longer garbage
    // run before marking it `Failed`, so a longer positional tail still reaches `interrupted_appends`
    // as a per-record warning instead. When the **last** outcome in this container is exactly that
    // shape (`Failed { complete: false, .. }`, meaning nothing sound was found after it -- otherwise
    // a later `Evaluated` outcome would exist), the bytes from its own offset to end of file are, in
    // fact, positionally a tail: summed here for the same aggregate line the other files get, without
    // touching the underlying resync/classification logic at all.
    let tail_bytes = if replay.trailing_partial_bytes != 0 {
        replay.trailing_partial_bytes
    } else {
        match replay.record_outcomes.last() {
            Some(ContainerRecordOutcome {
                offset,
                status:
                    ContainerRecordStatus::Failed {
                        complete: false, ..
                    },
            }) => bytes.len().saturating_sub(*offset),
            _ => 0,
        }
    };
    summary
        .object_container_tails
        .push((object_type, tail_bytes));

    // RFC 102 Stage 2: `records` holds only sound frames, in the same order `record_outcomes`
    // visits its `Evaluated` entries -- both built in lockstep by `decode_container_records`.
    // 0.70.0 fix 5 (review 100 §2.2): a Block or RefState stored again (a record that carries the union of two signature sets, RFC 156) is judged **once, at its
    // latest record** -- the one every reader sees. The positions of the records a later record of the same id has replaced.
    let superseded = superseded_record_positions(object_type, &replay.records);
    let mut position = 0usize;
    let mut records = replay.records.into_iter();
    for outcome in &replay.record_outcomes {
        let locator = container_path.join(format!("#{}", outcome.offset));
        let ContainerRecordStatus::Evaluated { .. } = &outcome.status else {
            let ContainerRecordStatus::Failed { message, .. } = &outcome.status else {
                return Err(PrikkError::Integrity(
                    "container record outcome is neither Evaluated nor Failed".to_string(),
                ));
            };
            // RFC 162 rule 2: **index membership is no longer the witness.** A frame that does not parse is an unreferenced remnant,
            // reported as a warning, unless it is *complete* -- see `ContainerRecordStatus::Failed`'s own doc for exactly what that
            // means (0.49.0 step 5, D11/U5 and round 2 U2: a checksum failure is a torn frame only when a later sound frame starts
            // inside its own claimed range). Connectivity -- whether anything still
            // referencing work (a sealed block's state, a queued patch, a ref tip) names an object this scan cannot read -- is checked
            // separately, in `verify.rs`'s own connectivity pass, and names the referencing work directly rather than reclassifying the
            // frame itself (RFC 160 F3 Addendum 1's index-membership rule is what this replaces).
            if outcome
                .status
                .is_damage(naming.promise(object_type, outcome.offset))
            {
                summary.item_outcomes.push(ObjectItemOutcome {
                    object_type,
                    path: locator,
                    status: ObjectItemStatus::Failed {
                        message: message.clone(),
                        // Container-record framing (bad checksum, torn frame): never a path-rule
                        // refusal, which can only surface decoding a Patch's own operations.
                        kind: prikk_error::DecodeFailureKind::Corrupt,
                        // An unreadable frame has no id.
                        object_id: None,
                    },
                });
            } else {
                summary.interrupted_appends.push(InterruptedAppend {
                    object_type,
                    path: locator,
                    offset: outcome.offset,
                    message: message.clone(),
                });
            }
            continue;
        };
        let Some(record) = records.next() else {
            return Err(PrikkError::Integrity(
                "container replay outcome/record count mismatch".to_string(),
            ));
        };
        let replaced = superseded.contains(&position);
        position += 1;
        // DC-95 Stage 2 Level 2: this object's own failure is caught here, at the item boundary,
        // rather than propagated -- every *other* record in this and every other container is
        // still attempted.
        let mut ctx = ObjectRecordContext {
            non_ascii_in_old_format: &mut summary.non_ascii_paths_in_old_format,
            blocks: &mut *blocks,
            replaced_by_a_later_record: replaced,
            classifier: super::ReachabilityClassifier {
                reachable: &reachability.all,
                locally_reached: &reachability.local,
                closed_only: &reachability.closed_only,
                remnants: &mut summary.unreferenced_remnants,
                unreached: &mut summary.unreached_objects,
                trust_reached: &reachability.trust_reached,
                walk_finished: reachability.incomplete.is_none(),
                received_notes: Some(&mut summary.not_replayed_notes),
            },
        };
        match verify_object_record(
            layout,
            object_store,
            object_type,
            &locator,
            &record.envelope,
            trust_verifier,
            &mut ctx,
        ) {
            Ok((object, signature_issues, merge_baseline_divergence)) => {
                summary.signature_issues.extend(signature_issues);
                summary
                    .merge_baseline_divergences
                    .extend(merge_baseline_divergence);
                if let Some(sealers) = object.block_sealers.clone() {
                    summary.block_sealers.push(sealers);
                }
                if object.object_type == ObjectType::Block {
                    // One entry per stored RECORD here; `collapse_to_latest_record` below folds a Block
                    // stored twice (a superseding record) to its current record, in O(records).
                    summary
                        .block_seal_records
                        .push((object.object_id, object.sealed_by_key_id.clone()));
                }
                let status = if indexed_ids.contains(&object.object_id) {
                    ObjectItemStatus::Evaluated(object)
                } else {
                    ObjectItemStatus::Unindexed(object)
                };
                summary.item_outcomes.push(ObjectItemOutcome {
                    object_type,
                    path: locator,
                    status,
                });
            }
            Err(err) => {
                // 0.56.0 step 3d (A6): classify before `err` is folded into `message` below, so a
                // path this version's own rule refuses (a newer `prikk` version may have written it)
                // is never reported as a failed object needing repair.
                let kind = err.decode_failure_kind();
                summary.item_outcomes.push(ObjectItemOutcome {
                    object_type,
                    path: locator,
                    status: ObjectItemStatus::Failed {
                        message: err.to_string(),
                        kind,
                        // The record decoded (a downstream check failed): its id is known.
                        object_id: Some(record.envelope.object_id()),
                    },
                });
            }
        }
    }
    Ok(summary)
}

/// The positions (among a container's sound records, in order) of the Block or RefState records that a **later record of the same id** replaces. Empty for every other
/// type: a Patch or a Blob is judged by no publication trust, and its payload is not hashed here.
fn superseded_record_positions(
    object_type: ObjectType,
    records: &[crate::foundation::container::ContainerRecord],
) -> HashSet<usize> {
    if !matches!(object_type, ObjectType::Block | ObjectType::RefState) {
        return HashSet::new();
    }
    let ids: Vec<ObjectId> = records
        .iter()
        .map(|record| record.envelope.object_id())
        .collect();
    super::reachability::superseded_positions(&ids)
        .into_iter()
        .collect()
}

/// `items` with each Block id kept once, at its **last** occurrence's position, in the order of those last
/// occurrences. O(n).
fn latest_per_block<T>(items: Vec<T>, id_of: impl Fn(&T) -> ObjectId) -> Vec<T> {
    let mut seen = HashSet::new();
    let mut kept: Vec<T> = items
        .into_iter()
        .rev()
        .filter(|item| seen.insert(id_of(item)))
        .collect();
    kept.reverse();
    kept
}

/// What the object scan keeps across every record of every container: the Blocks Phase B verifies, and the parent graph the merge
/// checks have read so far.
#[derive(Default)]
struct BlockWork {
    pending_v3_blocks: Vec<(ObjectId, BlockPayload)>,
    ancestry: AncestryMemo,
}

/// [`BlockWork`] and the RFC 164 Rule E classifier, bundled purely to keep
/// `verify_object_record`'s own argument count low (`clippy::too_many_arguments`).
struct ObjectRecordContext<'a> {
    non_ascii_in_old_format: &'a mut Vec<super::NonAsciiPathInOldFormat>,
    blocks: &'a mut BlockWork,
    /// A later record of this id follows in the same container: its publication trust is judged there, not here (0.70.0 fix 5).
    replaced_by_a_later_record: bool,
    classifier: super::ReachabilityClassifier<'a>,
}

fn verify_object_record(
    layout: &RepositoryLayout,
    object_store: &impl ObjectReader,
    object_type: ObjectType,
    locator: &Path,
    envelope: &ObjectEnvelope,
    trust_verifier: &mut PublicationTrustVerifier<'_>,
    ctx: &mut ObjectRecordContext<'_>,
) -> Result<(
    ObjectVerification,
    Vec<SignatureEnvelopeIssue>,
    Option<super::MergeBaselineDivergence>,
)> {
    // `object_type` mismatch is impossible to reach here: `container::parse_frame_at` checks
    // `envelope.object_type != object_type` itself, right after decoding, so a frame whose body
    // claims a different type than the container it lives in already surfaced as
    // `ContainerRecordStatus::Failed` and never reaches this function at all.
    crate::format::validate_read_schema(layout.format(), envelope)?;
    let object_id = envelope.object_id();
    let signature_issues = classify_signature_envelope(
        envelope,
        SignatureEnvelopeSource::Object {
            object_type,
            object_id,
        },
    )?;
    let mut block_sealers = None;
    let sealed_by_key_id = match object_type {
        ObjectType::Block | ObjectType::RefState => {
            // 0.54.0 B1 (RFC 164 Rule E, a second consumption site of the same `reachable` set
            // `verify_block_payload` already reads below): an object nothing in committed state
            // reaches never had its publication trust checked by anyone before this object itself
            // was reached, so a crafted or abandoned signature on it is not this repository's
            // problem to flag -- it is recorded as an unreached object (a warning) instead of a
            // trust issue. An object that *is* reached is checked exactly as before this change;
            // nothing here weakens that.
            if ctx.classifier.reachable.contains(&object_id) {
                // 0.60.0 J-2b (RFC 172 §3D): reached from `remotes/` refs only, signed by an unadopted key: information. Reached from any local root
                // (a ref that is not under `remotes/`, tags included): checked exactly as before.
                // 0.66.0: reached only by closed branches, signed by a key that does not count: set aside, a note.
                let sealed_by_key_id = if ctx.replaced_by_a_later_record {
                    None
                } else if let Some(branch) = ctx.classifier.closed_only.get(&object_id) {
                    trust_verifier.verify_set_aside(envelope, branch)?
                } else if ctx.classifier.locally_reached.contains(&object_id) {
                    trust_verifier.verify(envelope)?
                } else {
                    trust_verifier.verify_received_only(envelope)?
                };
                // 0.57.0 step 3 (S3): a reached Block's recorded sealers, beside the trust verdict.
                if object_type == ObjectType::Block && !ctx.replaced_by_a_later_record {
                    block_sealers = Some(super::BlockSealers {
                        block_id: object_id,
                        sealed_by: crate::trust::recorded_maintainer_key_ids(envelope),
                        signatures: std::mem::take(&mut trust_verifier.last_outcomes),
                    });
                }
                sealed_by_key_id
            } else {
                ctx.classifier.unreached.push(super::UnreachedObject {
                    object_id,
                    object_type,
                });
                None
            }
        }
        // 0.56.0 step 3h (#9): `Patch` and `Blob` join the same `unreached_objects` list when
        // nothing in committed state reaches them, but never through `trust_verifier.verify` --
        // `PublicationTrustVerifier` is specifically a `Block`/`RefState` concern (DC-78 §D2,
        // `trust.rs`'s own doc), and neither type ever had a publication-trust check to skip in
        // the first place. Only the recording side widens; the trust-check side stays exactly as
        // narrow as before this round.
        // 0.71.0: a Tag too -- reached when a held, reached RefState names it (`expand_frontier`), unreached when its pointer was removed (a received tag).
        ObjectType::Patch | ObjectType::Blob | ObjectType::Tag => {
            if !ctx.classifier.reachable.contains(&object_id) {
                ctx.classifier.unreached.push(super::UnreachedObject {
                    object_id,
                    object_type,
                });
            }
            None
        }
        _ => None,
    };
    // DC-53 Stage 1: a Patch's AUTHOR signature is checked against recorded key material here. A
    // signature that fails to verify against *recorded* material propagates as an `Err` via `?`
    // below -- it never reaches `author_verification` -- because that outcome is a genuine
    // authorship-integrity defect (forgery or corruption), not a trust opinion (D3).
    if object_type == ObjectType::Patch && !layout.format().admits_non_ascii_paths() {
        // 0.57.0 U3: a path format 6 or 7 does not admit (the 0.55.0 hole). A patch that does not decode names nothing here --
        // its block's state check reports that; this only looks for the warning.
        if let Some(path) = crate::patch_replay::decode::decode_patch_operations(
            &envelope.canonical_payload,
            envelope.schema_version,
        )
        .ok()
        .and_then(|operations| {
            operations.iter().find_map(|operation| {
                operation
                    .kind
                    .paths()
                    .into_iter()
                    .find(|path| !path.is_ascii())
                    .map(str::to_string)
            })
        }) {
            ctx.non_ascii_in_old_format
                .push(super::NonAsciiPathInOldFormat {
                    patch_id: object_id,
                    path,
                    repository_format: layout.format().number(),
                });
        }
    }
    let author_verification = if object_type == ObjectType::Patch {
        crate::author::author_key_index::verify_author_signature(layout, envelope)?.map(
            |(key_id, sound)| {
                if sound {
                    AuthorSignatureVerification::Sound { key_id }
                } else {
                    AuthorSignatureVerification::Unverifiable { key_id }
                }
            },
        )
    } else {
        None
    };
    let (rollback_patch_count, merge_baseline_divergence) = if object_type == ObjectType::Block {
        verify_block_payload(
            object_store,
            object_id,
            layout.format(),
            &envelope.canonical_payload,
            &mut ctx.blocks.pending_v3_blocks,
            &mut ctx.classifier,
            &mut ctx.blocks.ancestry,
        )?
    } else {
        (0, None)
    };
    Ok((
        ObjectVerification {
            object_id,
            object_type,
            path: locator.to_path_buf(),
            rollback_patch_count,
            sealed_by_key_id,
            block_sealers,
            author_verification,
        },
        signature_issues,
        merge_baseline_divergence,
    ))
}

/// The structural check of every persisted object type's **loose-file** directory tree. **The `.pobj.tmp.` temporaries it used to count are retired** (0.61.0 Series 1
/// part 4: nothing has written one since format 3, and the counter's recommendation was unactionable): one is skipped here, silently, as it always was for the
/// count. A real (non-temp) `.pobj` file found here is unconditionally unexpected under format-3 -- nothing writes one -- and fails closed exactly like the
/// pre-existing structural checks below do for a non-directory/non-file in the wrong place.
fn scan_loose_file_temp_debris(layout: &RepositoryLayout) -> Result<()> {
    for object_type in persisted_object_types() {
        let dir = layout.object_type_dir(object_type);
        let relative_dir = layout.repository_relative(&dir)?;
        match inspect_entry(layout.repository_mutation_root(), &relative_dir)? {
            None => continue,
            Some(EntryKind::Directory) => {}
            Some(_) => {
                return Err(PrikkError::Integrity(format!(
                    "unexpected non-directory in object type directory: {}",
                    dir.display()
                )));
            }
        }
        let mut prefix_entries = list_directory(layout.repository_mutation_root(), &relative_dir)?;
        prefix_entries.sort_by(|left, right| {
            left.name
                .as_encoded_bytes()
                .cmp(right.name.as_encoded_bytes())
        });
        for prefix_entry in prefix_entries {
            let prefix_path = dir.join(&prefix_entry.name);
            if prefix_entry.kind != EntryKind::Directory {
                return Err(PrikkError::Integrity(format!(
                    "unexpected non-directory in object type directory: {}",
                    prefix_path.display()
                )));
            }
            let relative_prefix = layout.repository_relative(&prefix_path)?;
            let mut entries = list_directory(layout.repository_mutation_root(), &relative_prefix)?;
            entries.sort_by(|left, right| {
                left.name
                    .as_encoded_bytes()
                    .cmp(right.name.as_encoded_bytes())
            });
            for entry in entries {
                let path = prefix_path.join(&entry.name);
                if entry.kind != EntryKind::Regular {
                    return Err(PrikkError::Integrity(format!(
                        "unexpected non-file in object prefix directory: {}",
                        path.display()
                    )));
                }
                if is_object_temp_path(&path) {
                    continue;
                }
                return Err(PrikkError::Integrity(format!(
                    "unexpected loose object file under format-3 (containers own object storage \
                     now): {}",
                    path.display()
                )));
            }
        }
    }
    Ok(())
}

fn is_object_temp_path(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
        return false;
    };
    let Some((object_name, suffix)) = name.split_once(".pobj.tmp.") else {
        return false;
    };
    let Some((pid, random)) = suffix.split_once('.') else {
        return false;
    };
    object_name.len() == 64
        && object_name.bytes().all(|byte| byte.is_ascii_hexdigit())
        && !pid.is_empty()
        && pid.bytes().all(|byte| byte.is_ascii_digit())
        && random.len() == 32
        && random.bytes().all(|byte| byte.is_ascii_hexdigit())
}

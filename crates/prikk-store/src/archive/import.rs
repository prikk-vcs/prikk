//! RFC 155 implementation handoff: `archive import`'s stages 0-3, the import journal, the
//! writer-refusal interlock, and RFC 156's identity merge (§9.5/§9.6/§9.7) -- Parts I-A, I-A2, and
//! I-B, in that order. The public CLI surface this module backs is `prikk archive import <file>
//! [--adopt]` (`prikk-cli::archive::run_import`, Part I-B's own deliverable) and `prikk doctor
//! --cancel-import <id> [--plan-only]` (Part I-A's own).
//!
//! **The journal is the first write** (§9.5): before it exists, stage 0's checks (the archive's own
//! verify, the author-key conflict check, the landing plan) have all already run, read-only, and a
//! refusal there writes nothing. Once it exists, every container lock it names is held until the
//! commit point, which empties it (keeping its name, RFC 168 §6's conservative choice). While it
//! exists, every ordinary repository writer refuses -- enforced structurally inside
//! [`crate::lock::ActiveLock::acquire`] itself (see that function's own doc comment), not by
//! per-call-site discipline, so a future writer this part's own author never anticipated is
//! covered automatically rather than silently missed.
//!
//! **Stage 0 reuses [`super::verify_archive`] directly, not a copy** (the handoff's own words, and
//! `verify.rs`'s own doc comment on why that is what makes Part I-A possible at all): a refused
//! import here is a refused `archive verify`, named identically. This module's own second pass
//! over the same archive (to decode and write what verify only checksums) reuses the same
//! low-level section decoders verify already uses ([`ManifestView`](super::verify), made visible to
//! this sibling module through their shared parent) rather than re-deriving the frame format a
//! second time -- see each reused function's own doc note in `verify.rs`.
//!
//! **Stage 1 never holds more than one decoded object's own bytes in memory at a time** (RFC 155
//! Part P2b, review `release-0.51.0-prep-P2-review-v1`: the handoff's own prohibited-shortcut,
//! "holding the whole archive or every object in memory," held only *across* types at first --
//! within one type, every one of its objects was still collected into a `Vec` before any of them
//! was admitted or written, which measured at 2.254x the archive's own size for a 1 GiB fixture
//! concentrated in one type. Fixed by streaming: each record `for_each_object_record` decodes is
//! admitted through [`crate::bundle::CarriedSignatureAdmitter`] and written immediately, one at a
//! time, before the next is even decoded.) Processed in [`crate::bundle::
//! object_type_dependency_rank`]'s own cross-type order -- the same ranking `bundle import` and
//! `patch_exchange::accept` already use. **No same-kind re-sort is needed within a type**: an
//! archive's own `ObjectContainer` section is a verbatim stream of the live container file's own
//! bytes (`archive.rs`'s own `write_section`), so decode order here is exactly the container's own
//! on-disk append order, and this codebase's write-once, content-addressed object stores can only
//! ever append a same-kind dependency (a `Block`'s own parents, a `RefState`'s own
//! `previous_ref_state_id`) *before* whatever will later reference it -- container order is
//! already a valid topological order for these, unlike a *bundle*'s own carried order, which
//! `bundle import`'s own `dependency_order_indices` orders for (a bundle's carried order can list a child before
//! its parent; this module needs no such re-sort). **An id already present locally may gain a
//! carried signature** (§9.7, RFC 156 §4's merge), through [`crate::bundle::
//! CarriedSignatureAdmitter::admit_one`] -- the same rule `bundle import`/`patch_exchange::accept`
//! apply through `admit_one` too, so all three share one admission
//! decision rather than this module re-deriving it. A signature that does not qualify (an unadopted
//! MAINTAINER key, an unrecorded AUTHOR key, an unverifiable role) is dropped and named, never
//! silently discarded.
//!
//! **Stage 2 records carried author keys through the unchanged DC-78 path**
//! (`check_author_key_conflict` at stage 0, `record_author_key_material` here) -- both already
//! idempotent, so a resume safely re-runs stage 2 from its start without double-recording anything.
//!
//! **RFC 155 Part I-A2 (review `rfc155-impl-IA-review-v1`, finding IA2): the author-key container
//! is journaled and cut back on cancel.** Part I-A's own first cut read §9.5's journaled-container
//! list literally and left it out, reasoning that `record_author_key_material`'s own idempotency
//! made a leftover record harmless. That reasoning had a real hole: a cancel that leaves a
//! recorded author key behind binds that `key_id` **for good** -- one `key_id` binds to one public
//! key (DC-53), so a later, genuine key for the same id would then be refused as a conflict rather
//! than recorded. §9.5 is corrected (2026-10-11) to list this container; this module now journals
//! its starting length the same way as every other appendable container, and `cancel_import` cuts
//! it back, with the same recovery-log save first, as part of the same loop.
//!
//! **RFC 155 Part I-A2 (finding IA1): the `ObjectStore` container lock is held structurally,
//! through stage 1, not just by inspection.** Part I-A's own first cut did not hold it (reasoning:
//! `write_object` already takes it per append, so holding it continuously would be import
//! conflicting with its own per-append acquisition), leaning instead on "every other object
//! appender already goes through the default session's `ActiveLock`" -- true, but an argument,
//! not the structural guarantee §9.5 actually promises. Stage 1 now holds `ObjectStore` together
//! with the other three container locks, from the journal to the commit point, and appends
//! through [`crate::object_store::ObjectWriteSession::write_object_under_held_lock`] instead of
//! the ordinary per-append path -- so a concurrent object append from *any* handle, default
//! session or not, genuinely refuses with `LockConflict` for the whole of stage 1, not merely "in
//! every case this module's own author could think of."
//!
//! **RFC 155 Part I-B2 (review `rfc155-impl-IB-review-v1`, finding IB1): the other three container
//! locks are now held structurally too, closing a real gap, not a gap on paper.** Part I-B's own
//! first cut, when stage 3 (ref landing) first existed, chose not to hold `RefPointerIndex`/
//! `RefLog`/`ReceivedIndex` continuously, arguing that every other repository writer already
//! refuses while this import's own journal is present, so nothing else could touch them in between
//! -- true for `ActiveLock`-based writers, but `compact --pointer-index`/`--received-index`/
//! `--trust-policy`, `doctor --rebuild-pointer-index`, and `doctor --repair-index`/
//! `--repair-pointer-index-tail` each take only a container lock, with no `ActiveLock` at all, so
//! none of them were actually blocked. All four container locks are now held from the journal to
//! the commit point, literally as §9.5 states, through
//! [`crate::refs::RefStore::publish_with_object_store_under_held_lock`] and
//! [`crate::received::write_received_pointer_under_held_lock`] in stage 3, and
//! [`crate::lock::acquire_container_locks`] itself now refuses while a journal is present (see its
//! own doc comment) -- so every one of those lock-only writers, present and future, is covered too.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Read, Seek};
use std::path::Path;

use prikk_error::{PrikkError, Result};
use prikk_object::{
    BlockPayload, ObjectEnvelope, ObjectId, ObjectType, RefKind, RefStatePayload, RefUpdatePayload,
    SignerRole, TagPayload,
};

use crate::author::author_key_index::{
    check_author_key_conflict_judged, lookup_author_key_entries, record_author_key_material,
};
use crate::bundle::adopt_local_ref::{
    AdoptionInputs, AdoptionStart, Importer, begin_adoption, capture_for_current_branch,
    refuse_current_branch_obstacles,
};
use crate::bundle::{
    BundleConnectivityClass, CarriedSignatureAdmitter, RefStateChainRelation,
    classify_connectivity_from_sets, classify_landing_connectivity, object_type_dependency_rank,
    ref_state_chain_contains,
};
use crate::foundation::fsutil::{
    append_file_required, read_file_if_exists, read_file_range_if_exists,
    remove_file_if_present_required, truncate_existing_file_required,
};
use crate::foundation::import_journal_marker::JOURNAL_MAGIC;
use crate::foundation::layout::persisted_object_types;
use crate::foundation::layout::{ContainerSlot, LockableContainer, RepositoryLayout};
use crate::lock::{
    ActiveLock, ContainerLockGuard, acquire_container_locks_allowing_import_journal,
};
use crate::object_store::{ObjectReader, ObjectWriteSession};
use crate::patch_replay::SnapshotAnchorFallback;
use crate::received::received_index::{
    decode_received_index_entries_for_resolver, reduce_received_index_entries,
};
use crate::refs::{
    RefPublication, RefStore, decode_pointer_index_entries_for_resolver,
    decode_ref_log_records_from_bytes, reduce_pointer_index_entries,
};
use crate::signature_admission::DroppedSignature;
use crate::trust::{load_maintainer_trust_policy_or_empty, verify_trusted_publication_envelope};
use crate::wal::Wal;
use crate::worktree_materialize::{
    CurrentBranchMaterializeReport, materialize_after_publish, require_worktree_clean_and_capture,
};

mod worktree_cut;
pub use worktree_cut::CancelWorktreeReport;

/// The archive importer's name, for the shared adoption sentences.
const ARCHIVE_IMPORTER: Importer = Importer {
    command: "archive-import",
    verb: "archive import",
};

use super::ArchiveSectionKind;
use super::verify::{
    decode_object_record_at_tied, find_entry, for_each_object_record_tied,
    index_object_offsets_tied, read_section_body_tied,
};

/// 0.69.0 Series 2: bumped from `2` to `3` -- after the landings, the paths the worktree already held ([`ImportJournal::present_before`]). The
/// decoder still reads versions 1 and 2. 0.56.0 step W3c-5c: bumped from `1` to `2` -- each landing record grew a 5th field
/// (`PlannedRefLanding::plan_time_local_ref_state`). `encode_journal` only ever writes this,
/// the current, version-2 shape; `decode_journal` reads both this and the old, version-1 shape
/// (see its own doc comment), so a resumed, in-progress import written by an older binary still
/// decodes, rather than refusing outright across an upgrade.
const JOURNAL_VERSION: u16 = 3;
/// The version-2 shape (0.56.0 step W3c-5c to 0.68.0): no list of the files already in the worktree. Still read, as [`JOURNAL_VERSION_1_WITHOUT_PLAN_TIME_REF_STATE`] is.
const JOURNAL_VERSION_2_WITHOUT_PRESENT_BEFORE: u16 = 2;
/// The one older journal shape `decode_journal` still reads, for exactly the reason
/// [`JOURNAL_VERSION`]'s own doc comment gives.
const JOURNAL_VERSION_1_WITHOUT_PLAN_TIME_REF_STATE: u16 = 1;
/// DC-86 discipline: every length decoded from the journal is checked against one of these before
/// an allocation or a copy -- the journal is this repository's own write, never adversarial input
/// the way an archive file is, but a torn write from a real crash (the one case this bounds
/// against) must still refuse cleanly rather than read whatever garbage follows as a length.
const MAX_JOURNAL_STRING_BYTES: usize = 4096;
const MAX_JOURNAL_CONTAINER_COUNT: usize = 64;
const MAX_JOURNAL_LANDING_COUNT: usize = 10_000_000;

/// One container the journal names: its own stable label (for messages), its path (relative to the
/// repository root, `/`-separated, matching `recovery_log`'s own convention), and the length it
/// had before this import's own first write.
#[derive(Debug, Clone, PartialEq, Eq)]
struct JournaledContainer {
    label: String,
    relative_path: String,
    starting_length: u64,
    /// Which `LockableContainer` this file lives under -- `cancel_import`'s own cut needs this to
    /// take the object-store lock briefly, per cut, rather than for its whole run (see this
    /// module's own doc note on why the object-store lock is never held for a whole import run).
    kind: JournaledContainerKind,
}

/// Which `LockableContainer` a journaled file belongs to -- `AuthorKey` has none (RFC 155 Part
/// I-A2's own fix, review finding IA2: §9.5 is corrected to journal this container too, but it is
/// protected solely by the default session's `ActiveLock`, the same way `record_author_key_
/// material` always was, not by a `LockableContainer` of its own).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JournaledContainerKind {
    ObjectStore,
    RefLog,
    RefPointerIndex,
    ReceivedIndex,
    AuthorKey,
}

impl JournaledContainerKind {
    fn to_wire(self) -> u8 {
        match self {
            Self::ObjectStore => 0,
            Self::RefLog => 1,
            Self::RefPointerIndex => 2,
            Self::ReceivedIndex => 3,
            Self::AuthorKey => 4,
        }
    }

    fn from_wire(code: u8) -> Result<Self> {
        match code {
            0 => Ok(Self::ObjectStore),
            1 => Ok(Self::RefLog),
            2 => Ok(Self::RefPointerIndex),
            3 => Ok(Self::ReceivedIndex),
            4 => Ok(Self::AuthorKey),
            other => Err(PrikkError::Integrity(format!(
                "import journal names an unknown container kind {other}"
            ))),
        }
    }
}

/// Which of the archive's own two resolved ref families a planned landing came from -- RFC 155
/// Part I-B's own fix (review `rfc155-impl-IA-review-v1`, finding A3): the two are **not** landed
/// the same way. §9.6: "the archive's received pointers stay received under their own names; its
/// local refs land under `remotes/<ref>`, or locally with `--adopt`."
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum LandingOrigin {
    /// From the archive's own resolved ref-pointer-index (its own local branches/tags). Lands
    /// under `remotes/<ref_name>` by default, or as a real local ref under `--adopt`.
    Local,
    /// From the archive's own resolved received-index (refs the *source* repository itself had
    /// only received, never advanced locally). `ref_name` is already `remotes/`-shaped (that
    /// index's own stored convention -- see `received.rs`'s own doc on `ReceivedPointer`), so it
    /// lands verbatim, never re-wrapped a second time.
    Received,
}

impl LandingOrigin {
    fn to_wire(self) -> u8 {
        match self {
            Self::Local => 0,
            Self::Received => 1,
        }
    }

    fn from_wire(code: u8) -> Result<Self> {
        match code {
            0 => Ok(Self::Local),
            1 => Ok(Self::Received),
            other => Err(PrikkError::Integrity(format!(
                "import journal names an unknown landing origin {other}"
            ))),
        }
    }
}

/// `landing.ref_name`'s own local `RefState`, read once at **plan time** -- before stage 1 ever
/// writes a single object, the same point `compute_landing_plan` already runs at (0.56.0 step
/// W3c-5c; review `.git-exclude/reviewed/0.56.0-step-3w3c-5b-review-v1.md`, "W3c-5c"). This is
/// what lets `try_adopt_local_ref`'s own resume-honesty check (W3c-5b) tell *this* import's own
/// completed landing apart from a local ref that already held the identical `RefState` before
/// this import's own first attempt ever started -- `resumed && existing_ref_state_id ==
/// Some(landing.ref_state_id)` alone cannot do that, since two independent repositories can reach
/// the same `RefState` id for a trivial state (an empty genesis ref has no timestamp, no
/// randomness, nothing to make it distinct).
///
/// Three states, kept explicit here rather than folded into `Option<Option<ObjectId>>` (a nested
/// `Option` reads ambiguously about which layer means "unknown" and which means "absent"):
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PlanTimeRefState {
    /// This journal predates the field entirely: a version-1 journal, written by an older binary
    /// before this round, decoded through this module's own version-1 compatibility path. Never
    /// treated as proof of anything -- the ordinary fall-through applies even when the ref's
    /// current state happens to match `landing.ref_state_id` exactly.
    Unknown,
    /// A positive assertion, written only by a current encoder: the ref did not exist locally at
    /// plan time. This is the one state that can ever let the exact-match branch fire.
    Absent,
    /// The ref existed at plan time, already holding this `RefState` id -- so whatever this
    /// import later does with `landing.ref_name`, it did not create this ref from nothing, and a
    /// later exact match against it on resume proves nothing about *this* import's own
    /// provenance.
    Present(ObjectId),
}

/// One ref the archive carries, and where it would land if stage 3 ran today (§9.6's default --
/// `--adopt` may change this at stage 3 for a [`LandingOrigin::Local`] entry). Recorded in the
/// journal so a resumed stage 3 has a plan to act on without re-deriving it from the archive a
/// second time.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PlannedRefLanding {
    /// Which resolved family this came from, and therefore how it is landed.
    pub origin: LandingOrigin,
    /// The ref name as the archive's own resolved pointer/received index carries it (bare for
    /// [`LandingOrigin::Local`], e.g. `heads/main`; already `remotes/`-shaped for
    /// [`LandingOrigin::Received`]).
    pub ref_name: String,
    /// This ref's own resolved tip `RefState` id, from the archive's own resolved index -- stage 1
    /// already wrote the object this names (`RefState` is one of the seven persisted object
    /// types), so stage 3 reads it back rather than re-deriving it.
    pub ref_state_id: ObjectId,
    /// Where this ref lands absent `--adopt` (or always, for [`LandingOrigin::Received]`): the
    /// archive's own received-index entries land under this name verbatim; the archive's own
    /// local refs land under `remotes/<ref_name>`.
    pub destination: String,
    /// 0.56.0 step W3c-5c: see [`PlanTimeRefState`]'s own doc comment for why this exists and
    /// what each of its three states means. Always [`PlanTimeRefState::Unknown`] for a
    /// [`LandingOrigin::Received`] entry -- not applicable: `try_adopt_local_ref`, the only
    /// reader of this field, is never called for one.
    pub plan_time_local_ref_state: PlanTimeRefState,
}

struct ImportJournal {
    archive_identity: [u8; 32],
    containers: Vec<JournaledContainer>,
    landing: Vec<PlannedRefLanding>,
    /// 0.69.0 Series 2 (journal version 3): the paths of the adopted tip's files that were **already in the worktree, with the tip's bytes, when this
    /// journal was created**: files the import did not write, which a cancel keeps. `None` for a journal an older prikk wrote (version 1 or 2): it
    /// cannot say, and a cancel then names every file it removes as one that may have been there before.
    present_before: Option<Vec<String>>,
}

/// The id `prikk doctor --cancel-import <id>` takes, and the one `doctor`'s own issue names.
/// Delegates to `foundation::import_journal_marker`'s own algorithm so the two can never disagree
/// (that module's own doc note explains why it exists as a separate, lower layer than this one).
fn journal_short_id(archive_identity: &[u8; 32]) -> String {
    crate::foundation::import_journal_marker::short_id(archive_identity)
}

/// `prikk archive import <file> [--adopt] [--allow-non-fast-forward]` (§9.8; the second flag,
/// 0.56.0 step 3c, design review v2 ruling A3, extending 3a's own `bundle import` flag of the
/// same name to this importer).
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct ArchiveImportOptions {
    /// §9.6's narrowed `--adopt`: land a [`LandingOrigin::Local`] ref as a real local ref when it
    /// is absent locally, signed by an adopted key, verified, and its CAS against absent holds --
    /// every other ref (and every [`LandingOrigin::Received`] one, always) still lands under
    /// `remotes/`, with the reason named.
    pub adopt: bool,
    /// 0.56.0 step 3c (A3): accept a landing that is a `rollback`, `diverged`, or
    /// `does-not-connect` against the pointer it would replace -- a received landing's own
    /// current received pointer of the same name, or (under `--adopt`) the received pointer
    /// already held at the destination this entry would otherwise land at. `false` by default,
    /// matching `bundle import`'s own flag of the same name (0.56.0 step 3a).
    pub allow_non_fast_forward: bool,
    /// Reads the repository's current branch (`--adopt` onto it also writes the worktree). RFC 151 §2.1: this crate never reads the
    /// current-branch pointer itself, so the caller supplies the reader, and the import calls it **after it holds the active lock**
    /// (0.64.0 Series 2d C1): a value read before the lock could name a branch a `branch switch` had left. A field rather than a
    /// parameter, so `ArchiveImportOptions::default()` keeps working; `None` when the caller has no current branch to name.
    pub current_branch: Option<crate::bundle::CurrentBranchReader>,
}

/// How one planned landing actually resolved at stage 3.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct LandingOutcome {
    /// The ref name as planned (see [`PlannedRefLanding::ref_name`]).
    pub ref_name: String,
    /// Where it actually landed: a received pointer's own full name (`remotes/...` already, or
    /// the default `remotes/<ref_name>` wrap), or the bare local name when `--adopt` applied.
    pub landed_as: String,
    /// `true` only when a [`LandingOrigin::Local`] ref landed as a real local ref under
    /// `--adopt`; `false` for every received-pointer landing (whether by default or because
    /// `--adopt` could not apply).
    pub adopted: bool,
    /// Why this landed as a received pointer instead of a real local ref, when `--adopt` was
    /// requested but one of §9.6's four conditions did not hold. `None` when `--adopt` was not
    /// requested, when this is a [`LandingOrigin::Received`] entry (adoption never applies), or
    /// when adoption actually succeeded with nothing worth naming.
    ///
    /// 0.56.0 step 3c (A3): also carries the connectivity class (`"rollback"`, `"diverged"`, or
    /// `"does-not-connect"`) when adoption proceeded *despite* that class, against a received
    /// pointer already held at this entry's own destination, because `--allow-non-fast-forward`
    /// was given -- a genuinely new fact about the repository worth naming even though nothing
    /// refused and adoption succeeded. Never set for `already-at-tip`/`fast-forward` (nothing to
    /// name: see this field's own doc note above, "when adoption actually succeeded" is still the
    /// default for the ordinary, safe case).
    pub remote_reason: Option<String>,
    /// `false` only when this entry was not landed at all, because it collided with another ref's
    /// own, already-landed destination (RFC 155 §9.6, amended 2026-10-12, external review 023: the
    /// exporter's own local ref wins the name; the colliding carried received pointer is not
    /// written). `true` for every ordinary outcome -- this can only ever be `false` when an
    /// exporter's own local ref and one of its own carried received pointers resolve to the same
    /// `remotes/<ref>` name.
    pub landed: bool,
    /// Set only when `landed` is `false`: the `RefState` id this entry would have landed, had it
    /// not collided -- named so nothing is silently dropped from the report even though nothing
    /// was written here. Its own object was still imported by stage 1, which this never touches.
    pub collision_target: Option<ObjectId>,
    /// Which resolved family this landing came from (I-E item 4): the CLI's own default-import
    /// trust note must give the `--adopt` hint only for a [`LandingOrigin::Local`] entry -- a
    /// received pointer can never be adopted (`--adopt` only ever applies to the exporter's own
    /// ref), so the hint must never be offered for one. `false`/irrelevant-shaped default when
    /// `landed` is `false`, since nothing is checked for a landing that never happened.
    pub origin: LandingOrigin,
    /// `true` when this landing's own tip carries a maintainer signature **this destination
    /// repository already trusts** (checked through `verify_trusted_publication_envelope` against
    /// the destination's own adopted policy, independent of whether `--adopt` applied) -- I-E item
    /// 4's own re-scoping of the review's finding: the review's own three rows showed the prior
    /// note fired for every landed-but-not-adopted ref regardless of whether the signer was
    /// actually trusted, printing "verify fails" beside a tip that in fact verifies fine. `false`
    /// when `landed` is `false` (nothing was written to check).
    pub publication_trusted: bool,
    /// Every distinct MAINTAINER signer key id on this landing's own tip (I-F item 1), sorted and
    /// deduplicated -- so the CLI's own trust note can name a concrete key for `trust maintainer
    /// add` to act on, since `verify`'s own lines name only object ids, never a key id. Empty when
    /// the tip's own object could not be read (should not happen in practice; stage 1 already
    /// wrote it before stage 3 ever runs) or when nothing was checked.
    pub signing_key_ids: Vec<String>,
    /// 0.56.0 step 3c2 (R2): this landing's own connectivity class against the pointer it would
    /// replace (or did replace, for a collided entry) -- `NoLocalHistory` when no such pointer
    /// existed. The same six values `bundle import`'s own `BundleImportReport::class` and
    /// `bundle preview`'s own `"class"` field already carry, additive here too so
    /// `prepo-import-report-v1` can report every landing's own classification, not only a
    /// refused one.
    pub class: BundleConnectivityClass,
    /// 0.56.0 step 3c2 (R2): the `RefState`-chain relation to the pointer `class` was computed
    /// against -- `None` exactly when `class` is `NoLocalHistory` (there was no prior `RefState`
    /// to chain against).
    pub ref_state_chain: Option<RefStateChainRelation>,
    /// 0.56.0 step W3c-5b (defect 2): `true` only when `adopted` is `true` because this exact
    /// landing (its chain's own final `RefState`, matched by id) was already published by an
    /// **earlier, interrupted run of this same import**, discovered on resume -- not adopted by
    /// *this* call at all. Distinct from `remote_reason` (which is about a received-pointer
    /// fallback, a different situation): conflating the two here would read as misleading, since
    /// this landing genuinely is adopted, just not by this invocation. `false` for every ordinary
    /// outcome, including a fresh adoption that happens to resume a *different* landing's own
    /// crash.
    pub completed_by_interrupted_run: bool,
    /// 0.70.0 Series 4c, 4.3 and 4c-fix 3.1: `true` only when `--adopt` was given and **a local ref of this name already holds what the archive's ref names**: a tag at the same block, a branch at
    /// the same tip or ahead of it (its RefState chain contains the archive's tip). Nothing was adopted and **nothing was written** (no `remotes/<name>`); `class` is `already-at-tip`, or `rollback` for a branch that is ahead. `adopted` is `false`, `landed_as` is the **local ref** (the tag or the branch, `heads/…` or `tags/…`, and never `remotes/…`), `remote_reason` is `None`. `false` for every other
    /// landing, a tag at **another** block and a branch that is behind, diverged or unrelated included (those are kept as received, with their reason, as before).
    pub already_here: bool,
}

/// Every distinct MAINTAINER signer key id on `envelope`, sorted and deduplicated (I-F item 1) --
/// used only to name a concrete key in the CLI's own trust note, never to decide trust itself
/// (that is [`verify_trusted_publication_envelope`]'s own job).
fn maintainer_signer_key_ids(envelope: &ObjectEnvelope) -> Vec<String> {
    let mut ids: Vec<String> = envelope
        .signatures
        .iter()
        .filter(|signature| signature.signer_role == SignerRole::Maintainer)
        .map(|signature| signature.key_id.clone())
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// Summary of an RFC 155 `archive import` run: stages 0-3, the journal, and the commit point.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ArchiveImportReport {
    /// Whether this run started a fresh journal (`false`) or resumed one an earlier, interrupted
    /// run left behind (`true`).
    pub resumed: bool,
    /// Objects actually, newly written in this run, per type -- an object already present
    /// locally, and left as it was (no signature to merge, or format 6), is not counted here.
    pub written_object_counts: Vec<(ObjectType, usize)>,
    /// Objects already present locally that gained at least one carried signature this run, per
    /// type (§9.7, RFC 156 §4's merge through `admit_one`) -- format 7 only; always
    /// zero on a format-6 repository, which keeps one record per id and merges nothing.
    pub merged_object_counts: Vec<(ObjectType, usize)>,
    /// Every carried signature this run could not admit to a stored object, named (§9.7: "a
    /// dropped signature named").
    pub dropped_signatures: Vec<DroppedSignature>,
    /// Author keys recorded in this run (idempotent; a key already on file is not counted again).
    pub recorded_author_key_count: usize,
    /// Every ref the archive carries, and how it actually landed (stage 3).
    pub landing_outcomes: Vec<LandingOutcome>,
    /// §9.7: "re-importing the same archive reports 'already imported'" -- `true` when this run
    /// (resumed or fresh) found every object already present, merged nothing, recorded no new
    /// author key, and every landing already matched what this run would have done -- a
    /// zero-delta run, computed from this same report's own other fields rather than tracked
    /// separately, so it can never disagree with them. See this module's own doc note on why no
    /// new persistent "already imported" ledger exists.
    pub already_imported: bool,
    /// 0.56.0 step W3c-5 (R3): `true` only when a `Local` landing adopted under `--adopt` was
    /// also `current_branch`, which this import therefore materialized into the worktree -- the
    /// same flattened shape [`crate::MergeExecutionReport`]'s own five materialization fields
    /// already use (`CurrentBranchMaterializeReport` itself carries no `Eq`, so its fields are
    /// copied out rather than embedded).
    pub materialized_into_worktree: bool,
    /// Files created or replaced in the worktree. `0` when `materialized_into_worktree` is `false`.
    pub materialized_written_files: usize,
    /// Worktree files already present with identical bytes, found while materializing.
    pub materialized_unchanged_files: usize,
    /// Files the pre-publish worktree held that the newly adopted tip lacks, deleted while
    /// materializing.
    pub materialized_deleted_files: usize,
    /// Temporaries a stopped run left beside the files materialized, removed by this one.
    pub materialized_removed_temporaries: usize,
    /// 0.69.0 Series 3 Part 0: the stale temporary files in `.prikk` (a cache file's copy, written whole beside it before a rename) that the run this one
    /// resumed was killed in the middle of writing, and whose writer is judged gone, removed by this resume. `0` for a fresh run.
    pub removed_stale_temporaries: usize,
    /// The replay-verified snapshot the materialization could not anchor at, if any (RFC 136
    /// increment 2b).
    pub materialization_anchor_fallback: Option<SnapshotAnchorFallback>,
    /// 0.58.0 R2: one note per adopted branch whose history did not replay cleanly (the import still succeeded; the Blocks before the
    /// failing one are recorded as verified, it and the rest are not). Empty when nothing was adopted or all replayed cleanly.
    pub adopted_history_notes: Vec<crate::AdoptedHistoryNote>,
    /// 0.72.0 Series 1b: the `Blob`s the imported history needs and the archive did not carry ([`super::ArchiveVerifyReport::missing_content`]). The import still succeeded: an archive of a
    /// repository that lost a content may be somebody's only backup. The repository now misses them, and `prikk verify` fails until a sound copy of the history is imported over it.
    pub missing_content: Vec<super::ArchiveMissingContent>,
}

/// `doctor`'s own `PRIKK-DOCTOR-INTERRUPTED-IMPORT` issue reads this: `Some(id)` when a journal is
/// present (an import started and did not reach its commit point), `None` otherwise. Never writes
/// anything, never acquires a lock -- a plain read, safe to call from `doctor`'s own read-only
/// pass.
pub fn interrupted_import_short_id(layout: &RepositoryLayout) -> Result<Option<String>> {
    crate::foundation::import_journal_marker::short_id_if_present(layout)
}

/// What `doctor` says about an import that did not finish (0.69.0 Series 2): not only that a journal is present, but what the import has put in the
/// repository and the worktree, read-only. The sentence *landed no ref* was false whenever a ref was published.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct InterruptedImport {
    /// The id `doctor --cancel-import` takes.
    pub id: String,
    /// The local refs the import has published (absent when it began, there now).
    pub refs_published: Vec<String>,
    /// How many files of the adopted tip the worktree holds that the import wrote (unchanged or changed since; not those that were there before).
    pub files_written: usize,
}

/// The unfinished import, if any, with what it has published and written. `Ok(None)` when no journal is present.
///
/// # Errors
///
/// The journal or the objects it needs cannot be read; the id alone is [`interrupted_import_short_id`]'s.
pub fn interrupted_import(layout: &RepositoryLayout) -> Result<Option<InterruptedImport>> {
    let Some(journal) = read_journal(layout)? else {
        return Ok(None);
    };
    let plan = worktree_cut::plan(layout, &journal)?;
    let report = plan.report();
    Ok(Some(InterruptedImport {
        id: journal_short_id(&journal.archive_identity),
        refs_published: report.refs_cut.clone(),
        files_written: report.files_removed.len() + report.files_kept_changed.len(),
    }))
}

/// Run every stage over `source`: stage 0's checks, the journal, stage 1's objects in dependency
/// order (merging a carried signature into an id already held, through RFC 156 §4), stage 2's
/// author keys, and stage 3's ref landing (§9.6/§9.7). A refusal at stage 0 writes nothing; past
/// the journal, only I/O or a concurrent lock holder can stop this, never a content decision
/// (mirrors `import_bundle`'s own documented shape) -- except stage 3's own per-ref `--adopt`
/// decision, which is not a refusal at all: a ref that cannot be adopted still lands, under
/// `remotes/`, with the reason named (§9.6).
///
/// **A refusal after the journal exists cuts the import back by itself** (0.68.0 Series 1b): the cut `prikk doctor --cancel-import` makes
/// (the bytes past the journal's starting lengths are saved to the recovery log, the containers truncated, the journal emptied), run before this
/// returns, so the repository is as it was found and no writer is left refusing until someone types a command. Not cut: an I/O error or a held
/// lock (the same import run again finishes it, as before), a kill (nothing runs), and a refusal after a worktree was written (a cut would leave
/// those files behind a branch that is gone; the same import run again finishes it). A cut that fails says so and names the command.
pub fn import_archive<R: Read + Seek>(
    layout: &RepositoryLayout,
    source: &mut R,
    options: &ArchiveImportOptions,
) -> Result<ArchiveImportReport> {
    let mut progress = ImportProgress::default();
    match import_archive_stages(layout, source, options, &mut progress) {
        Ok(report) => Ok(report),
        Err(error) => Err(cut_back_after_refusal(layout, &progress, error)),
    }
}

/// What `import_archive_stages` tells its caller about how far it got, for [`cut_back_after_refusal`].
#[derive(Default)]
struct ImportProgress {
    /// The journal this run created or resumed: its archive identity.
    journal: Option<[u8; 32]>,
}

/// Whether `error` is a refusal (a decision about the archive or the repository) rather than a stop the same import run again recovers from.
fn is_refusal_not_a_stop(error: &PrikkError) -> bool {
    #[cfg(test)]
    if matches!(error, PrikkError::Integrity(message) if message.starts_with("import stopped for test"))
    {
        return false;
    }
    !matches!(
        error,
        PrikkError::Io { .. } | PrikkError::LockConflict { .. }
    )
}

/// `rewrite` applied to the words of `error`, for the variants that carry words; the other variants are returned as they were.
fn map_words(error: PrikkError, rewrite: impl FnOnce(String) -> String) -> PrikkError {
    match error {
        PrikkError::Integrity(message) => PrikkError::Integrity(rewrite(message)),
        PrikkError::Precondition(message) => PrikkError::Precondition(rewrite(message)),
        PrikkError::MalformedData(message) => PrikkError::MalformedData(rewrite(message)),
        PrikkError::InvalidSignature(message) => PrikkError::InvalidSignature(rewrite(message)),
        PrikkError::Refusal { kind, message } => PrikkError::Refusal {
            kind,
            message: rewrite(message),
        },
        other => other,
    }
}

/// `note` appended to the words of `error`, for the variants that carry words; the other variants are returned as they were.
fn with_note(error: PrikkError, note: &str) -> PrikkError {
    map_words(error, |message| format!("{message}{note}"))
}

/// What a cut removed besides the containers' bytes, in words: the refs it unpublished and the files it took from the worktree.
fn removed_words(report: &CancelWorktreeReport) -> Option<String> {
    let mut parts = Vec::new();
    if !report.refs_cut.is_empty() {
        parts.push(format!("{} was unpublished", report.refs_cut.join(", ")));
    }
    if !report.files_removed.is_empty() {
        parts.push(format!(
            "the {} file(s) it had written were removed from the worktree: {}",
            report.files_removed.len(),
            report.files_removed.join(", ")
        ));
    }
    if !report.files_kept_before.is_empty() {
        parts.push(format!(
            "kept, because they were there before the import: {}",
            report.files_kept_before.join(", ")
        ));
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

fn cut_back_after_refusal(
    layout: &RepositoryLayout,
    progress: &ImportProgress,
    error: PrikkError,
) -> PrikkError {
    let Some(identity) = progress.journal else {
        return error;
    };
    if !is_refusal_not_a_stop(&error) {
        return error;
    }
    let id = journal_short_id(&identity);
    // Test seam, unreachable from production: the process dies before the cut runs (the journal stays, as after a kill).
    #[cfg(test)]
    if STOP_BEFORE_SELF_CUT_FOR_TEST.with(std::cell::Cell::take) {
        return error;
    }
    // 0.68.0 Series 1b, a command run as a binary (`test-support`): the window in which a real kill lands before the cut runs.
    #[cfg(feature = "test-support")]
    crate::foundation::test_hooks::pause_for_test("PRIKK_TEST_PAUSE_BEFORE_ARCHIVE_SELF_CUT");
    // 0.69.0 Series 2: whose worktree this is is read from the repository, not from what this run did (a resumed run that refuses before stage 3
    // wrote nothing itself, and the run before it may have written the files). A cut takes the import's unchanged files with it; **it does not cut
    // where a file is changed**, which it cannot take and must not decide for the user.
    let cannot_cut = |why: String, error: PrikkError| {
        map_words(error, |message| {
            let message = message.replace("; nothing was kept of this import", "");
            // 0.70.0 Series 5a: **each way is named once.** The not-clean refusal of an unfinished import (`worktree_materialize::not_clean_refusal`) already names the three
            // ways on (put each file back and run the same import again, `doctor --cancel-import`, move aside and run it twice); the tail then says only why the cut was not made. A
            // refusal that names none (a landing that would be refused) gets the two ways that apply here.
            if message.contains("prikk doctor --cancel-import") {
                format!("{message}; the import was not cut back, and it is still unfinished: {why}")
            } else {
                format!(
                    "{message}; the import was not cut back, and it is still unfinished: {why}; `prikk doctor --cancel-import {id}` removes what the import wrote and keeps what you changed; or put each changed file back as the import wrote it, and run the same import again (it resumes)"
                )
            }
        })
    };
    let planned = match read_journal(layout) {
        Ok(Some(journal)) => worktree_cut::plan(layout, &journal),
        Ok(None) => return error,
        Err(read_error) => {
            return cannot_cut(
                format!("its journal could not be read ({read_error})"),
                error,
            );
        }
    };
    match planned {
        Err(plan_error) => {
            return cannot_cut(
                format!("what it wrote into the worktree could not be read ({plan_error})"),
                error,
            );
        }
        Ok(cut) if cut.blocks_a_self_cut() => {
            let report = cut.report();
            let why = match &report.files_not_read {
                Some(reason) => {
                    format!("what it wrote into the worktree could not be read ({reason})")
                }
                None => format!(
                    "{} was changed since the import wrote it, and cutting the import back would leave it behind a branch that is gone",
                    report.files_kept_changed.join(", ")
                ),
            };
            return cannot_cut(why, error);
        }
        Ok(_) => {}
    }
    match cancel_import(layout, &id, false) {
        Ok(cancelled) => {
            let removed = removed_words(&cancelled.worktree);
            // The words already say so when the refusal is the tie's; any other refusal gets them here.
            if error.to_string().contains("nothing was kept") {
                match removed {
                    Some(removed) => with_note(
                        error,
                        &format!(
                            "; the import had published and written before, and the cut removed it: {removed}"
                        ),
                    ),
                    None => error,
                }
            } else {
                let detail = removed.map_or_else(String::new, |removed| format!(" ({removed})"));
                with_note(
                    error,
                    &format!(
                        "; the import was then cut back: nothing of it was kept{detail}, and there is nothing to resume"
                    ),
                )
            }
        }
        Err(cut_error) => with_note(
            error,
            &format!(
                "; cutting the import back failed ({cut_error}): run `prikk doctor --cancel-import {id}`"
            ),
        ),
    }
}

fn import_archive_stages<R: Read + Seek>(
    layout: &RepositoryLayout,
    source: &mut R,
    options: &ArchiveImportOptions,
    progress: &mut ImportProgress,
) -> Result<ArchiveImportReport> {
    // Stage 0, part 1: the archive's own verify, Part V's code, not a copy.
    // 0.68.0 Series 1b: stage 0 hands back the manifest and the manifest checksum it checked. Everything this import reads from the file after
    // this point is tied to them (`archive::verify::TiedSectionSource`, `read_section_body_tied`): a file that changes between the check and a
    // write is refused, naming the section, and the refusal cuts the import back (`import_archive`).
    let (verify_report, manifest, manifest_checksum) =
        super::verify::verify_archive_checked(source, Some(layout.format()))?;
    if !verify_report.is_internally_consistent() {
        // 0.71.0 Series 3d: the id of this raise site (the archive is not what `archive verify` accepts: a signature that does not resolve, or a damaged record), not `refused`.
        return Err(PrikkError::Refusal {
            kind: prikk_error::RefusalKind::Named {
                id: "archive-not-consistent",
            },
            message: format!(
                "integrity error: archive is not internally consistent, so nothing was imported: {}. `prikk archive verify <file>` lists every finding ({} unresolvable signature(s), {} damage line(s))",
                verify_report.first_finding().unwrap_or_default(),
                verify_report.unresolvable_signatures.len(),
                verify_report.damaged.len()
            ),
        });
    }

    // 0.57.0 U4: an archive from a repository that can hold non-ASCII paths (format 8 and later) is refused by one
    // that cannot, before the journal, a lock or any object write, naming `prikk format upgrade`.
    crate::artifact_format::require_receiver_can_hold(
        crate::artifact_format::ArtifactKind::Archive,
        manifest.repository_format,
        layout.format(),
    )?;
    let archive_identity = manifest_checksum;
    let author_material = super::verify::read_author_material_tied(source, &manifest)?;

    // RFC 155 §9.1: a conflict refuses the whole import before any write -- read-only, checked for
    // every carried (key_id, public_key) pair before stage 1 ever runs. One key_id binds to one
    // public key (DC-53), so checking every entry under a key_id (not just the first) catches a
    // conflict *within* the archive's own carried material too, not only against this repository.
    // RFC 155 Part I-B: also the cheapest place to learn whether *any* carried author key is new to
    // this repository -- needed only for `already_imported`'s own zero-delta computation, below;
    // `record_author_key_material` itself returns nothing a caller can use for that (it is a thin,
    // idempotent check-then-append wrapper around this same check).
    let mut any_new_author_key = false;
    for entries in author_material.values() {
        for entry in entries {
            // Only the verdict (*this key id has another key*) is `author-key-conflict`; a failure to read this repository's own author keys keeps its class (review 3).
            if check_author_key_conflict_judged(layout, &entry.key_id, entry.public_key)?.map_err(
                |error| crate::bundle::adopt_local_ref::refused_as("author-key-conflict", error),
            )? == crate::author::author_key_index::AuthorKeyCheck::New
            {
                any_new_author_key = true;
            }
        }
    }

    let existing_journal = read_journal(layout)?;
    if let Some(other) = &existing_journal {
        if other.archive_identity != archive_identity {
            let id = journal_short_id(&other.archive_identity);
            return Err(PrikkError::lock_conflict(format!(
                "a different archive import is already in progress (id {id}); run the same \
                 import again, or `prikk doctor --cancel-import {id}`"
            )));
        }
    }

    // 0.69.0 Series 2 B2, a command run as a binary (`test-support`): the window between the journal's first read and the locks, in which a
    // `doctor --cancel-import` can run to its end.
    #[cfg(feature = "test-support")]
    crate::foundation::test_hooks::pause_for_test("PRIKK_TEST_PAUSE_AFTER_ARCHIVE_JOURNAL_READ");

    // All four container locks, held from here to the commit point, literally as §9.5 requires
    // (RFC 155 Part I-B2, review `rfc155-impl-IB-review-v1` finding IB1(a), closing the named
    // deviation Part I-B's own report flagged: the three ref-side locks used to be acquired later,
    // per call, by `publish`/`write_received_pointer` themselves).
    //
    // 0.56.0 step 3c2 (R1): acquired *before* a fresh start's own journal is ever created, not
    // after (3c's own, now-corrected shape) -- the fresh branch below classifies every planned
    // landing against the local store before writing anything at all, and that read needs the
    // identical race-free guarantee against a concurrent writer that every later read/write in
    // this function already has under this same guard. Unconditionally the "allowing" variant: a
    // fresh start has no journal yet (trivially passes either way); a resume's own journal is
    // already present, from this same import, and must not refuse itself.
    let _container_locks = acquire_container_locks_allowing_import_journal(
        layout,
        &[
            LockableContainer::ObjectStore,
            LockableContainer::RefPointerIndex,
            LockableContainer::RefLog,
            LockableContainer::ReceivedIndex,
        ],
    )?;
    let active_lock = ActiveLock::acquire_for_write_allowing_import_journal(
        layout,
        crate::foundation::layout::DEFAULT_ACTIVE_NAME,
    )?;
    // 0.69.0 Series 2 B2: the journal was read **before** these locks, and a cancel holds them while it cuts: one that ran to its end between the
    // read and here has emptied the journal and cut the containers this run's journal says to resume over. Read it again, under the locks, and
    // go on only with the journal it read the first time. Nothing has been written by this run yet.
    if read_journal(layout)?.map(|journal| journal.archive_identity)
        != existing_journal
            .as_ref()
            .map(|journal| journal.archive_identity)
    {
        return Err(PrikkError::lock_conflict(
            "the import journal changed while this import was starting (a `prikk doctor --cancel-import`, or another import, ran beside it); this run \
             wrote nothing: run the same import again"
                .to_string(),
        ));
    }
    // 0.64.0 Series 2d C1: the current branch, read under that lock and used for every decision below.
    let current_branch = options.current_branch.and_then(|read| read(layout));
    let current_branch = current_branch.as_deref();
    // Moved up from immediately before stage 1 (0.56.0 step 3c2): the fresh branch below also
    // uses this as the local-side reader for its own early classification, under the same locks
    // just acquired -- one open, reused for both purposes, not two.
    let mut object_store = ObjectWriteSession::open(layout)?;
    // Moved up from immediately before stage 3 (0.56.0 step F): the fresh branch below also
    // needs this repository's adopted policy for its own early forged-publication-signature
    // check, under the same locks just acquired -- loaded once, reused for both purposes, not
    // twice. A resume reloads nothing new here: this is the identical call `load_maintainer_
    // trust_policy_or_empty`'s own cheap, idempotent read already was at the old call site.
    let adopted_policy = load_maintainer_trust_policy_or_empty(layout)?;

    // 0.71.0 Series 3c: the Blocks the pre-write judgement of a first adoption confirmed by replay, recorded once something is adopted (the lineage is walked once, not again after the landing).
    let mut confirmed_before_admission: Vec<ObjectId> = Vec::new();
    let (journal, resumed) = match existing_journal {
        Some(journal) => {
            progress.journal = Some(journal.archive_identity);
            (journal, true)
        }
        None => {
            let landing = compute_landing_plan(layout, source, &manifest)?;
            // 0.56.0 step 3c2 (R1): classify every planned landing against the local store
            // *before* the journal is ever created and before stage 1 writes a single object --
            // a refusal here leaves the repository exactly as it was found: no object, no
            // journal. See `classify_every_planned_landing_or_refuse`'s own doc comment for why
            // the delivered side must be read from the archive itself (stage 1 has not admitted
            // any of its objects yet) rather than through `classify_landing_connectivity`'s own
            // reader, which the unchanged, later stage-3 check below still uses (for the narrower
            // case of a pointer that moves between an interrupted run and its resume).
            classify_every_planned_landing_or_refuse(
                layout,
                source,
                &manifest,
                &landing,
                options,
                &object_store,
            )?;
            // 0.56.0 step F (stikk 023 part 6): refuse a forged MAINTAINER signature on any
            // planned landing's own delivered tip before stage 1 ever writes a single object --
            // same "no object, no journal" window as the check just above. Every planned landing,
            // `Local` and `Received` alike (see this function's own doc comment for why).
            refuse_forged_publication_signatures_before_admission(
                source,
                &manifest,
                &landing,
                &adopted_policy,
                &object_store,
            )?;
            // 0.68.0 Series 1a S4 (external 084 §3.4): the same bound the object sections meet in `admit_one` holds on the `RefUpdate`s
            // `--adopt` republishes from the ref log, which do not pass through it -- refused here, before any write, with its sentence.
            refuse_ref_log_above_signature_bound_before_admission(
                source,
                &manifest,
                &landing,
                options,
                &adopted_policy,
            )?;
            // 0.71.0 Series 3c: `--adopt` of a ref new here brings its whole history, and it passes what `verify` checks **before the first write** (the journal included): an import that
            // succeeded and left `verify` failing is what this refuses. The plain import lands the same history as a received branch, which `verify` notes and does not fail.
            if options.adopt {
                confirmed_before_admission =
                    refuse_adopted_history_that_fails_verify_before_admission(
                        layout,
                        source,
                        &manifest,
                        &landing,
                        &author_material,
                    )?;
            }
            // 0.56.0 step W3c-5 (R3, the fail-fast gate): when this plan has a `Local` landing
            // destined for `current_branch`, and `--adopt` was requested, refuse here for an
            // unclean worktree -- a pure courtesy refusal, before stage 1 ever writes a single
            // object, the journal included. Whether adoption will actually *succeed* is not
            // decided until stage 3 (the four §9.6 conditions, chain trust, CAS) -- this runs on
            // the optimistic/possible case regardless, the same way `execute_merge`'s own clean
            // check runs whenever `current_branch == Some(into_ref)`, independent of whether the
            // merge later proves confluent.
            //
            // Captures nothing durable: `require_worktree_clean_and_capture`'s own returned
            // `PendingCurrentBranchMaterialization` is dropped immediately below, never carried
            // into the journal -- a resume is a brand-new process invocation with no access to an
            // earlier run's in-memory capture, and the journal records only the landing *plan*,
            // never a worktree-baseline capture. The authoritative capture/check/marker/
            // materialize sequence runs again, from scratch, inside `try_adopt_local_ref` at
            // stage 3, on both a fresh run and a resumed one alike -- see that function's own doc
            // comment.
            //
            // 0.56.0 step W3c-5b (defect 1, shape (i)): the in-the-way check itself, now also
            // run here, before the journal and before stage 1 ever admits a single object --
            // `.git-exclude/reviewed/0.56.0-step-3w3c-5-review-v1.md`'s own ruling, measured
            // first (`.git-exclude/review-request/0.56.0-step-3w3c-5b-measurement.md`): on a
            // 10,001-object archive, release build, the added cost (12ms building the reader +
            // 29ms for the replay+check, ~41ms) was about 8.5% of the whole import's own wall
            // time (~478ms), well inside the same order -- not a new, dominant cost. Reading it
            // instead from the archive itself, before anything local exists to read, still
            // needs full Patch/Blob content (a Patch's own operations, a Blob's own bytes),
            // never held by `ArchiveObjectReader` (verify.rs's own `reader_holds_type`, whose
            // own doc comment names the seeking design this reuses) or by `ArchiveRefGraph` just
            // above (connectivity fields only, no decode of either type). `ArchiveEarlyCheckReader`
            // (below) is that seeking reader, mirroring `crate::bundle::BundleAndLocalReader`'s
            // own pattern -- an eager, small map for `Block` (structural payloads only, the same
            // bound `ArchiveObjectReader` already keeps), and a seeking `verify::
            // index_object_offsets_tied`/`decode_object_record_at_tied` index for `Patch`/`Blob`, the one
            // thing ever large. No locally-trusted anchor snapshot exists yet for a chain this
            // repository has never admitted, so this always pays a full-genesis replay -- exactly
            // the cost the measurement above confirmed is affordable.
            //
            // The stage-3 check below is kept, unchanged in placement, as the backstop for the
            // one window this earlier check cannot see into (a file created by a process outside
            // prikk, between the two checks, under the same lock) -- the same shape
            // `worktree_materialize.rs`'s own module doc already describes for `branch create
            // --from`/`merge --into`. Its own message is corrected separately (see
            // `try_adopt_local_ref`'s own call site) since, for this one producer, that backstop
            // always runs after stage 1's unconditional writes and the journal -- not only in the
            // rare race it now mostly exists to catch.
            let mut present_before: Vec<String> = Vec::new();
            if options.adopt {
                if let Some(branch) = current_branch {
                    if let Some(current_branch_landing) = landing.iter().find(|entry| {
                        entry.origin == LandingOrigin::Local && entry.ref_name == branch
                    }) {
                        // 0.57.0 S1b: shared half 2a -- the clean-worktree and nothing-in-the-way refusals are one function both
                        // importers call (`adopt_local_ref::refuse_current_branch_obstacles`).
                        //
                        // 0.56.0 step W3c-5b's own red control: the one seam reachable from a real, separately compiled `prikk`
                        // process (`feature = "test-support"`, the same reason `PRIKK_ARCHIVE_IMPORT_BLOCK_AFTER_N_FOR_TEST` above is
                        // gated this way rather than `#[cfg(test)]`), so an integration test can disable only the in-the-way check --
                        // confirming the stage-3 backstop alone would let stage 1 and the journal write first, the regression the
                        // early check exists to prevent. The clean check still runs.
                        #[cfg(feature = "test-support")]
                        let skip_early_in_the_way_check = std::env::var(
                            "PRIKK_ARCHIVE_IMPORT_DISABLE_EARLY_IN_THE_WAY_CHECK_FOR_TEST",
                        )
                        .is_ok();
                        #[cfg(not(feature = "test-support"))]
                        let skip_early_in_the_way_check = false;
                        if skip_early_in_the_way_check {
                            let active_replay = Wal::for_layout(
                                layout,
                                crate::foundation::layout::DEFAULT_ACTIVE_NAME,
                            )
                            .replay()?;
                            drop(require_worktree_clean_and_capture(
                                layout,
                                branch,
                                &active_replay,
                                &format!("adopting {branch}"),
                            )?);
                        } else {
                            let graph = build_archive_ref_graph(source, &manifest)?;
                            let target_block_id = archive_resolve_tip_block(
                                &graph,
                                current_branch_landing.ref_state_id,
                            )?;
                            let archive_reader = ArchiveEarlyCheckReader::build(source, &manifest)?;
                            // 0.69.0 Series 2: the tip's files already in the worktree, with its bytes, go into the journal: a cancel never
                            // removes a file that was there before the import.
                            present_before = refuse_current_branch_obstacles(
                                layout,
                                Some(branch),
                                branch,
                                &archive_reader,
                                target_block_id,
                            )?;
                        }
                    }
                }
            }
            // Part 7: before the journal, so that a refusal writes nothing. The received index must end at its last sound record, and an adopting
            // import must be able to extend the ref log for each branch it will land.
            crate::received::received_index::require_received_index_clean_tail(layout)?;
            if options.adopt {
                for entry in landing
                    .iter()
                    .filter(|entry| entry.origin == LandingOrigin::Local)
                {
                    crate::ref_completion::ensure_ref_may_move_naming_its_way_out(
                        layout,
                        &entry.ref_name,
                    )?;
                }
            }
            let containers = compute_container_starting_lengths(layout)?;
            let journal = ImportJournal {
                archive_identity,
                containers,
                landing,
                present_before: Some(present_before),
            };
            write_journal(layout, &journal)?;
            progress.journal = Some(journal.archive_identity);
            // Test seam, unreachable from production: a kill right after the journal's own first
            // write, before any stage-1/2 byte -- the case table's own "kill right after the
            // journal" row.
            #[cfg(test)]
            if STOP_AFTER_JOURNAL_FOR_TEST.with(std::cell::Cell::take) {
                return Err(PrikkError::Integrity(
                    "import stopped for test: simulated kill right after the journal".to_string(),
                ));
            }
            (journal, false)
        }
    };

    // Stage 1: one object type at a time, in container (= dependency) order, one decoded object
    // at a time within a type -- never the whole archive's, or even a whole type's, objects in
    // memory together (RFC 155 Part P2b; see this module's own doc comment for why container
    // order needs no re-sort). RFC 155 Part I-B (§9.7, review finding IA1's own restriction
    // lifted): an id already present locally may now gain a carried signature through RFC 156 §4's
    // merge, the same way `import_bundle` and `patch_exchange::accept` already admit one -- via
    // `CarriedSignatureAdmitter::admit_one`, not a second copy of that rule.
    let mut object_types: Vec<ObjectType> = persisted_object_types().to_vec();
    object_types.sort_by_key(|object_type| object_type_dependency_rank(*object_type));
    let mut written_object_counts = Vec::with_capacity(object_types.len());
    let mut merged_object_counts = Vec::with_capacity(object_types.len());
    let mut dropped_signatures = Vec::new();
    // Test seams, unreachable from production: taken once, at the top, so a resumed call (which
    // starts this function fresh) does not re-trigger them -- the case table's own "kill
    // mid-objects" and "full disk" rows, which (unlike the two seams above) must fire *between*
    // two object writes, not only before or after the whole of stage 1.
    #[cfg(test)]
    let kill_mid_objects_after_n: Option<usize> =
        KILL_MID_OBJECTS_AFTER_N_FOR_TEST.with(std::cell::Cell::take);
    #[cfg(test)]
    let fail_mid_objects_after_n: Option<usize> =
        FAIL_MID_OBJECTS_AFTER_N_FOR_TEST.with(std::cell::Cell::take);
    #[cfg(test)]
    let mut total_objects_written_so_far = 0usize;
    // RFC 155 Part I-B2, review finding IB2: every kill in this module's own unit tests is a
    // seam that returns an `Err`, so `Drop` still runs and releases every lock normally -- a real
    // `SIGKILL` does not. This is the one seam that can actually be reached by a real, separately
    // compiled `prikk` process (gated by the `test-support` feature, not `#[cfg(test)]`, which
    // only ever compiles into `prikk-store`'s own unit-test binary and could never be reached from
    // a child process spawned by an integration test): with
    // `PRIKK_ARCHIVE_IMPORT_BLOCK_AFTER_N_FOR_TEST=<n>` set, it writes a marker file (named by
    // `PRIKK_ARCHIVE_IMPORT_BLOCKED_MARKER_FOR_TEST`) after the `n`th object write and then blocks
    // forever, so the test harness can wait for the marker, send a genuine `SIGKILL`, and inspect
    // exactly what a real interrupted process leaves behind -- stale lock files included, which no
    // `#[cfg(test)]` seam (whose `Err` always runs every `Drop`) could ever exercise.
    #[cfg(feature = "test-support")]
    let mut test_support_objects_written_so_far = 0usize;
    #[cfg(feature = "test-support")]
    let mut test_support_objects_written_for_pause = 0usize;
    // RFC 155 Part P2b (review `release-0.51.0-prep-P2-review-v1`): stream within a type instead
    // of collecting its whole batch of envelopes first. `export_archive` writes each
    // `ObjectContainer` section as a verbatim stream of the live container file's own bytes
    // (`archive.rs`'s own `write_section`/`stream_copy`, never a re-encode), so the records
    // `for_each_object_record` decodes here arrive in exactly the container's own on-disk append
    // order. Because every object store in this codebase is write-once and content-addressed, a
    // same-kind dependency (a `Block`'s own parents, a `RefState`'s own `previous_ref_state_id` --
    // `same_kind_dependencies`' own two cases) can only ever be *appended* after the record that
    // will later reference it already exists on disk -- so container order is already a valid
    // topological order for same-kind references, and `objects_in_dependency_order`'s own re-sort
    // (which needed the whole type's envelopes collected first, precisely to sort them) is
    // unnecessary here. (This does **not** generalize to a *bundle*'s own carried order, which
    // `objects_in_dependency_order`'s own doc comment notes can list a child before its parent --
    // a bundle's envelope list is assembled by a different, non-append-order process; this
    // reasoning is specific to an archive's own verbatim container sections.) Each decoded record
    // is admitted through RFC 156 §4 and written immediately, one at a time, never collecting more
    // than one envelope's own memory at once; `admit_one`'s own repeated, incremental reads against
    // `object_store` (which this same loop is concurrently writing to) see a consistent answer
    // because every id within one archive's own single container is distinct from every other --
    // this run's own earlier writes for this type never change a later admission decision for a
    // different id. `object_store.check_write` is not called separately before the write any more
    // either: `write_object_under_held_lock` already re-validates via its own `decide_write` call,
    // so a second, separate pre-pass over the whole type was redundant work, not an extra
    // guarantee -- and a `check_write` failure partway through a type is exactly as resumable as
    // any other mid-type kill this module's own journal/cancel mechanism already handles.
    for object_type in object_types {
        let entry = find_entry(&manifest, ArchiveSectionKind::ObjectContainer(object_type))?;
        let admitter = CarriedSignatureAdmitter::new(layout, "archive-import")?;
        let mut written = 0usize;
        let mut type_merged_count = 0usize;
        let walked = for_each_object_record_tied(source, entry, object_type, |envelope| {
            // RFC 156 §4 rules 1-3: for every carried object of this type this repository already
            // holds, which of its signatures may join the stored record -- verified here, before
            // this one object is written, the same rule `import_bundle` already follows, over one
            // envelope at a time instead of a whole pre-built batch (`CarriedSignatureAdmitter`'s
            // own doc comment). A format-6 repository's own store refuses a second envelope for an
            // id it holds instead of merging (`admit_one`'s own `!several_records` branch); nothing
            // here duplicates that rule.
            // 0.55.0 step 3 Part 3b-ii: `admit_one` now takes ownership (so its own two "nothing to
            // merge" branches can move rather than clone); this callback only ever holds a borrow
            // from `for_each_object_record`'s own record decode, so it clones here instead -- a
            // scoped cost for this caller, not `admit_one`'s.
            let admitted = admitter
                .admit_one_judged(&object_store, envelope.clone(), |key_id| {
                    let mut entries = lookup_author_key_entries(layout, key_id)?;
                    if let Some(carried) = author_material.get(key_id) {
                        entries.extend(carried.iter().cloned());
                    }
                    Ok(entries)
                })
                .map_err(|failure| match failure {
                    // A verdict on what the archive carries has the id; a failure to read this repository's own objects or keys keeps its class (review 3).
                    crate::bundle::AdmitFailure::Delivery(error) => {
                        crate::bundle::adopt_local_ref::refused_as("admission-refused", error)
                    }
                    crate::bundle::AdmitFailure::Receiver(error) => error,
                })?;
            if admitted.merged {
                type_merged_count = type_merged_count.checked_add(1).ok_or_else(|| {
                    PrikkError::Integrity("merged-object count overflow".to_string())
                })?;
            }
            dropped_signatures.extend(admitted.dropped);
            // 0.56.0 step 3c (A5): the identical operation-level decode `bundle import`'s own
            // admission already runs, before this (or any) object write -- see
            // `decode_patch_operations_for_admission`'s own doc comment for why this must be the
            // same function `archive verify` calls too, not a second copy that happens to call
            // the same lower-level decoder.
            // 0.57.0 U4b: a patch outside this version's rule that stage 0 judged unreached (`verify_report`) is written
            // and held, as the source held it; one stage 0 did not list refuses, as before.
            if object_type == ObjectType::Patch {
                if let Some(error) = super::verify::admission_decode_outside_rule(
                    &admitted.envelope,
                    Some(layout.format()),
                )? {
                    if !crate::block_state::outside_version_rule_is_excused(
                        error.decode_failure_kind(),
                        !verify_report
                            .unreached_outside_version_rule
                            .contains(&admitted.envelope.object_id()),
                    ) {
                        return Err(error);
                    }
                }
            }
            let id = admitted.envelope.object_id();
            let already_present = object_store.contains_object(object_type, id)?;
            object_store.write_object_batched(&admitted.envelope, &_container_locks, None)?;
            if !already_present {
                written = written.checked_add(1).ok_or_else(|| {
                    PrikkError::Integrity(
                        "archive import written-object count overflow".to_string(),
                    )
                })?;
            }
            // 0.68.0 Series 1b, a command run as a binary (`test-support`): the window after the import's first object write, in which a file
            // can change while the journal exists.
            #[cfg(feature = "test-support")]
            if !already_present {
                test_support_objects_written_for_pause =
                    test_support_objects_written_for_pause.saturating_add(1);
                if test_support_objects_written_for_pause == 1 {
                    crate::foundation::test_hooks::pause_for_test(
                        "PRIKK_TEST_PAUSE_AFTER_FIRST_ARCHIVE_OBJECT_WRITE",
                    );
                }
            }
            #[cfg(test)]
            if !already_present {
                total_objects_written_so_far = total_objects_written_so_far.saturating_add(1);
                if let Some(callback) = RUN_AFTER_FIRST_OBJECT_WRITE_FOR_TEST.with(|cell| {
                    if total_objects_written_so_far == 1 {
                        cell.borrow_mut().take()
                    } else {
                        None
                    }
                }) {
                    callback();
                }
                if kill_mid_objects_after_n == Some(total_objects_written_so_far) {
                    return Err(PrikkError::Integrity(
                        "import stopped for test: simulated kill mid-objects".to_string(),
                    ));
                }
                if fail_mid_objects_after_n == Some(total_objects_written_so_far) {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::StorageFull,
                        "simulated full disk for test",
                    )
                    .into());
                }
            }
            #[cfg(feature = "test-support")]
            if !already_present {
                test_support_objects_written_so_far =
                    test_support_objects_written_so_far.saturating_add(1);
                block_after_n_objects_for_real_kill_test(test_support_objects_written_so_far);
            }
            Ok(())
        });
        // 0.71.0 Series 3b: the type's last chunk is made durable and named before the next type's objects are admitted, and before anything the import does after them. A walk that stopped on an
        // error is flushed too (best effort: its error is the one reported), so what it placed is named and a rerun finds it present.
        let flushed = object_store.flush_batch(&_container_locks);
        walked?;
        flushed?;
        written_object_counts.push((object_type, written));
        merged_object_counts.push((object_type, type_merged_count));
    }

    // Test seam, unreachable from production: a kill right after stage 1's own last write, before
    // stage 2 or the commit point -- the case table's own "kill after the objects" row.
    #[cfg(test)]
    if STOP_AFTER_STAGE_1_FOR_TEST.with(std::cell::Cell::take) {
        return Err(PrikkError::Integrity(
            "import stopped for test: simulated kill after stage 1's objects".to_string(),
        ));
    }

    // Stage 2: carried author keys, through the unchanged DC-78 path -- idempotent (matches
    // `import_bundle`'s own counting: every carried entry attempted, whether or not it was already
    // on file), so a resume simply re-confirms what an earlier attempt may have already recorded.
    let mut recorded_author_key_count = 0usize;
    for entries in author_material.values() {
        for entry in entries {
            record_author_key_material(layout, &entry.key_id, entry.public_key, &active_lock)?;
            recorded_author_key_count =
                recorded_author_key_count.checked_add(1).ok_or_else(|| {
                    PrikkError::Integrity(
                        "archive import recorded-author-key count overflow".to_string(),
                    )
                })?;
        }
    }

    // Test seam, unreachable from production: a kill right after stage 2's own last write, before
    // the commit point -- needed to test IA2 (the author-key container is journaled and cut back
    // on cancel): a kill before this point never calls `record_author_key_material` at all, so it
    // cannot exercise the cut-back the review's own finding is about.
    // Test seam, unreachable from production: a refusal (not a kill) right after stage 2 -- the self-cut's "stage 2" row.
    #[cfg(test)]
    if REFUSE_AFTER_STAGE_2_FOR_TEST.with(std::cell::Cell::take) {
        return Err(PrikkError::Precondition(
            "import refused for test after stage 2's author keys".to_string(),
        ));
    }
    #[cfg(test)]
    if STOP_AFTER_STAGE_2_FOR_TEST.with(std::cell::Cell::take) {
        return Err(PrikkError::Integrity(
            "import stopped for test: simulated kill after stage 2's author keys".to_string(),
        ));
    }

    // Stage 3: land every ref the archive carries (§9.6/§9.7), under the same four container
    // locks held continuously since the journal (see this function's own doc note above) --
    // through `publish_with_object_store_under_held_lock`/`write_received_pointer_under_held_lock`,
    // never the ordinary per-call paths `branch create`/`seal`/`bundle import` use, which would
    // conflict with this function's own continuous hold.
    //
    // `--adopt`'s own chain replay needs the archive's carried ref log, decoded once (not per ref)
    // and only when there is a `LandingOrigin::Local` entry to even consider adopting -- a
    // received-only archive, or a run without `--adopt`, never touches it.
    let needs_ref_log = options.adopt
        && journal
            .landing
            .iter()
            .any(|landing| matches!(landing.origin, LandingOrigin::Local));
    // 0.68.0 Series 1b, a command run as a binary (`test-support`): the window before any read of stage 3, in which a file can change.
    #[cfg(feature = "test-support")]
    crate::foundation::test_hooks::pause_for_test("PRIKK_TEST_PAUSE_BEFORE_ARCHIVE_STAGE_3");
    let ref_log_records: Vec<crate::refs::RefLogRecord> = if needs_ref_log {
        let ref_log_entry = find_entry(&manifest, ArchiveSectionKind::RefLog)?;
        let ref_log_bytes = read_section_body_tied(source, ref_log_entry)?;
        let (mut records, damaged) = decode_ref_log_records_from_bytes(&ref_log_bytes)?;
        // 0.68.0 Series 1a: the `RefUpdate`s the archive carries do not pass `admit_one`; each is published below as it is written here, with
        // the unsigned `created_at` of its signatures as 0.
        for record in &mut records {
            let _ = crate::signature_admission::write_received_signature_times_as_zero(
                &mut record.envelope,
            );
        }
        if damaged {
            return Err(PrikkError::Integrity(
                "archive's carried ref log decodes with interior damage -- refusing to adopt \
                 any ref from it; retry without --adopt to land every ref under remotes/ instead"
                    .to_string(),
            ));
        }
        records
    } else {
        Vec::new()
    };
    let ref_store = RefStore::new(layout.clone());
    // 0.70.0 Series 4b (4.2): **stage 3 judges with a policy made after stage 1**. The policy loaded early (above) serves the two refusals that run before any write
    // (`refuse_forged_publication_signatures_before_admission`, `refuse_ref_log_above_signature_bound_before_admission`), and it keeps, for the whole run, the one walk of a
    // retired key's point that the first signature of that key made: **made while the archive's blocks were not yet in the store**, it reached the point's tip block and
    // nothing below it. Stage 3 asked that policy whether the retired key's signature counts on the RefUpdates it adopts, and the answer was *no* for the whole run: the
    // first run landed `remotes/<ref>` (*has no trusted MAINTAINER signature*) and the second, with the blocks stored by the first, adopted. A policy loaded here holds no
    // walk yet, so each walk is made after stage 1 has stored every block (a resume loads it here too).
    let adopted_policy = load_maintainer_trust_policy_or_empty(layout)?;
    // Test seam, unreachable from production: run once, right before stage 3's own first landing,
    // while the four container locks above are genuinely held -- IB1(a)'s own test (a concurrent,
    // ordinary `publish` must refuse with `LockConflict`).
    #[cfg(test)]
    if let Some(callback) = RUN_BEFORE_STAGE_3_FOR_TEST.with(|cell| cell.borrow_mut().take()) {
        callback();
    }
    // External review 023: a received pointer can carry the exporter's own `remotes/<ref>` name
    // verbatim, if the source repository ever `bundle import`ed something for that same ref name.
    // Landing every entry in plan order, unconditionally, let whichever one ran last silently
    // overwrite the other -- the exporter's own real history could disappear behind a received
    // pointer. RFC 155 §9.6 (amended 2026-10-12) rules it: the exporter's own local ref wins the
    // name. Every `Local` landing runs first, so its own *actual* destination (the bare adopted
    // name, which never collides, or the `remotes/<ref>` fallback, which can) is known before any
    // `Received` landing is decided -- each outcome is written into its own planned index, so the
    // final order still matches `journal.landing`'s own order, regardless of which origin a given
    // index holds.
    #[cfg(test)]
    let collision_rule_disabled =
        DISABLE_LANDING_COLLISION_RULE_FOR_TEST.with(std::cell::Cell::take);
    #[cfg(not(test))]
    let collision_rule_disabled = false;

    let mut landing_outcomes: Vec<Option<LandingOutcome>> = vec![None; journal.landing.len()];
    let mut any_landing_changed = false;
    let mut local_destinations: std::collections::HashSet<String> =
        std::collections::HashSet::new();
    // 0.56.0 step W3c-5 (R3): at most one planned landing can ever be a `Local` entry adopted
    // onto `current_branch` in one import (a given ref name is the destination of at most one
    // `Local` landing at all -- the collision rule just below enforces that), so at most one of
    // these calls will ever return `Some` here.
    let mut current_branch_materialization: Option<CurrentBranchMaterializeReport> = None;
    for (index, landing) in journal.landing.iter().enumerate() {
        if landing.origin != LandingOrigin::Local {
            continue;
        }
        let (outcome, changed, materialization) = land_one_ref(
            layout,
            &ref_store,
            &adopted_policy,
            landing,
            options,
            current_branch,
            &mut object_store,
            &ref_log_records,
            &_container_locks,
            resumed,
        )?;
        any_landing_changed = any_landing_changed || changed;
        if materialization.is_some() {
            current_branch_materialization = materialization;
        }
        local_destinations.insert(outcome.landed_as.clone());
        if let Some(slot) = landing_outcomes.get_mut(index) {
            *slot = Some(outcome);
        }
    }
    for (index, landing) in journal.landing.iter().enumerate() {
        if landing.origin != LandingOrigin::Received {
            continue;
        }
        if !collision_rule_disabled && local_destinations.contains(&landing.ref_name) {
            // The exporter's own local ref already landed at this exact name -- its objects were
            // already imported by stage 1 (unaffected by any stage-3 landing decision); only the
            // pointer write itself is skipped, and named, not silently dropped.
            //
            // I-F item 1: a collided (not-landed) entry's own trust still matters -- stage 1 wrote
            // its object regardless of stage 3's landing decision, so the destination's own
            // `verify` checks it too, even though no visible ref names it. Computed the same way
            // `land_one_ref` does, against this object store and the destination's own adopted
            // policy, not left as a hardcoded `false` that would silently hide an untrusted
            // collided pointer from the CLI's own trust note.
            let ref_state_envelope = object_store.read_object(landing.ref_state_id)?;
            let publication_trusted = match &ref_state_envelope {
                Some(envelope) => {
                    verify_trusted_publication_envelope(&adopted_policy, envelope).is_ok()
                }
                None => false,
            };
            // 0.56.0 step F: the backstop for a resumed run -- see `refuse_forged_publication_
            // signatures_before_admission`'s own doc comment for why a fresh run can never reach
            // here with a forged tip at all (the fail-fast gate above already refused it, for
            // every planned landing, collided or not). Stage 1 already admitted this object
            // unconditionally by the time this runs (the comment just above), so this cannot give
            // "nothing written" the way the fail-fast gate does -- but it still refuses before any
            // ref is ever made to point at it. 0.56.0 F2 item 1: this backstop's own narrower
            // tip-only scope, and why it was not widened this round, is named once, in full, at
            // `land_one_ref`'s identical backstop call -- not repeated here.
            if let Some(envelope) = &ref_state_envelope {
                crate::trust::refuse_forged_publication_signature(
                    "archive-import",
                    &adopted_policy,
                    envelope,
                )?;
            }
            let signing_key_ids = ref_state_envelope
                .as_ref()
                .map(maintainer_signer_key_ids)
                .unwrap_or_default();
            // 0.56.0 step 3c2 (R2): a collided entry's own class/chain against the *local*
            // destination (the exporter's own ref, which won the name) -- the same comparison
            // the exporter's own `Local` landing, processed just above in this same loop, would
            // itself classify against had it been a `Received` entry instead.
            let (class, ref_state_chain) =
                match crate::received::read_received_pointer(layout, &landing.ref_name)? {
                    None => (BundleConnectivityClass::NoLocalHistory, None),
                    Some(pointer) => {
                        let (class, chain) = classify_landing_connectivity(
                            &object_store,
                            landing.ref_state_id,
                            pointer.ref_state_id,
                        )?;
                        (class, Some(chain))
                    }
                };
            if let Some(slot) = landing_outcomes.get_mut(index) {
                *slot = Some(LandingOutcome {
                    ref_name: landing.ref_name.clone(),
                    landed_as: landing.ref_name.clone(),
                    adopted: false,
                    remote_reason: Some(
                        "collides with the exporter's own ref at this name; the exporter's ref \
                         wins"
                            .to_string(),
                    ),
                    landed: false,
                    collision_target: Some(landing.ref_state_id),
                    origin: landing.origin,
                    publication_trusted,
                    signing_key_ids,
                    class,
                    ref_state_chain,
                    completed_by_interrupted_run: false,
                    already_here: false,
                });
            }
            continue;
        }
        let (outcome, changed, _materialization) = land_one_ref(
            layout,
            &ref_store,
            &adopted_policy,
            landing,
            options,
            current_branch,
            &mut object_store,
            &ref_log_records,
            &_container_locks,
            resumed,
        )?;
        any_landing_changed = any_landing_changed || changed;
        if let Some(slot) = landing_outcomes.get_mut(index) {
            *slot = Some(outcome);
        }
    }
    let landing_outcomes: Vec<LandingOutcome> = landing_outcomes
        .into_iter()
        .map(|outcome| {
            outcome.ok_or_else(|| {
                PrikkError::Integrity(
                    "archive import: a planned landing's own origin matched neither Local nor \
                     Received -- refusing"
                        .to_string(),
                )
            })
        })
        .collect::<Result<Vec<_>>>()?;

    // 0.69.0 Series 3 Part 0: a resume that ends with exit 0 leaves no warning of the run it finished: the temporary a killed cache write left (its
    // writer judged gone) is removed before the commit point, so a kill here leaves the journal and the same resume does it again.
    let removed_stale_temporaries = if resumed {
        remove_temporaries_of_gone_writers(layout)?
    } else {
        0
    };

    // The commit point: the journal is emptied, its name kept (RFC 168 §6's conservative choice on
    // Windows).
    empty_journal(layout)?;

    // 0.58.0 R2 (i), after the commit point so it can never be part of the import's crash semantics: record what each adopted branch's
    // history confirms, in `verify`'s record. Best effort; never a refusal.
    if landing_outcomes.iter().any(|outcome| outcome.adopted) {
        crate::confirmed_history::record_confirmed_advance(
            layout,
            std::mem::take(&mut confirmed_before_admission),
        );
    }
    let missing_content = verify_report.missing_content.clone();
    let adopted_history_notes: Vec<crate::AdoptedHistoryNote> = landing_outcomes
        .iter()
        .filter(|outcome| outcome.adopted)
        .filter_map(|outcome| {
            let tip = ref_store
                .read_current_ref_state_id(&outcome.landed_as)
                .ok()??;
            crate::confirmed_history::record_adopted_history(layout, &object_store, tip)
        })
        .collect();

    // §9.7: "re-importing the same archive reports 'already imported'" -- computed from this same
    // report's own other fields (see `ArchiveImportReport::already_imported`'s own doc note on why
    // no separate ledger exists), not before the fields themselves are final.
    let any_object_changed = written_object_counts.iter().any(|(_, count)| *count > 0)
        || merged_object_counts.iter().any(|(_, count)| *count > 0);
    let already_imported = !any_object_changed && !any_new_author_key && !any_landing_changed;

    let (
        materialized_into_worktree,
        materialized_written_files,
        materialized_unchanged_files,
        materialized_deleted_files,
        materialized_removed_temporaries,
        materialization_anchor_fallback,
    ) = match current_branch_materialization {
        Some(CurrentBranchMaterializeReport {
            written_files,
            unchanged_files,
            deleted_files,
            removed_temporaries,
            anchor_fallback,
        }) => (
            true,
            written_files,
            unchanged_files,
            deleted_files,
            removed_temporaries,
            anchor_fallback,
        ),
        None => (false, 0, 0, 0, 0, None),
    };

    Ok(ArchiveImportReport {
        resumed,
        written_object_counts,
        merged_object_counts,
        dropped_signatures,
        recorded_author_key_count,
        landing_outcomes,
        already_imported,
        materialized_into_worktree,
        materialized_written_files,
        materialized_unchanged_files,
        materialized_deleted_files,
        materialized_removed_temporaries,
        removed_stale_temporaries,
        materialization_anchor_fallback,
        adopted_history_notes,
        missing_content,
    })
}

/// 0.69.0 Series 3 Part 0: remove the temporaries under `.prikk` whose writer is **judged gone** (`doctor --remove-stale-temps`'s own scan and its own
/// judgement, made again immediately before each removal; one whose writer cannot be judged, or is running, is kept). Each is a copy of a file whose
/// destination holds the authoritative bytes, so removing it loses nothing and needs no recovery-log entry. The caller holds the active lock.
fn remove_temporaries_of_gone_writers(layout: &RepositoryLayout) -> Result<usize> {
    temporaries_of_gone_writers(layout, false)
}

/// [`remove_temporaries_of_gone_writers`], or with `count_only` the number it would remove (the cancel's `--plan-only`): the same scan and the same
/// judgement, nothing removed. 0.69.0 Series 3 Part B ruling 1: the cancel removes them too.
fn temporaries_of_gone_writers(layout: &RepositoryLayout, count_only: bool) -> Result<usize> {
    use crate::foundation::temp_files::{parse_temp_name, scan_temp_files};
    use crate::lock_holder::{TempWriter, judge_temp_writer_here};
    let root = layout.repository_mutation_root();
    let mut removed = 0;
    for file in scan_temp_files(layout)?.stale {
        let name = file.relative.rsplit('/').next().unwrap_or(&file.relative);
        let still_gone = parse_temp_name(name).is_some_and(|parsed| {
            judge_temp_writer_here(parsed.pid, parsed.token.as_deref()) == TempWriter::Gone
        });
        if !still_gone {
            continue;
        }
        if count_only || remove_file_if_present_required(root, Path::new(&file.relative))? {
            removed += 1;
        }
    }
    Ok(removed)
}

/// One planned landing's real outcome at stage 3, and whether it actually changed anything (the
/// caller's own tally for [`ArchiveImportReport::already_imported`]).
#[allow(clippy::too_many_arguments)]
fn land_one_ref(
    layout: &RepositoryLayout,
    ref_store: &RefStore,
    adopted_policy: &crate::trust::MaintainerTrustPolicy,
    landing: &PlannedRefLanding,
    options: &ArchiveImportOptions,
    current_branch: Option<&str>,
    object_store: &mut ObjectWriteSession,
    ref_log_records: &[crate::refs::RefLogRecord],
    container_locks: &ContainerLockGuard,
    resumed: bool,
) -> Result<(LandingOutcome, bool, Option<CurrentBranchMaterializeReport>)> {
    // I-E item 4: whether this landing's own tip carries a maintainer signature the *destination*
    // already trusts -- independent of whether `--adopt` applied, computed once and reused for
    // every branch below, through the exact same `verify_trusted_publication_envelope` check
    // `archive verify` and `try_adopt_local_ref`'s own conditions 2/3 already use, against the
    // destination's own `adopted_policy` rather than the archive's own carried one.
    let ref_state_envelope = object_store.read_object(landing.ref_state_id)?;
    let publication_trusted = match &ref_state_envelope {
        Some(envelope) => verify_trusted_publication_envelope(adopted_policy, envelope).is_ok(),
        None => false,
    };
    // 0.56.0 step F: the backstop for a resumed run -- see `refuse_forged_publication_signatures_
    // before_admission`'s own doc comment for why a fresh run can never reach here with a forged
    // tip at all; a resumed run skips that fresh-start-only gate entirely (it runs only in the
    // `None` branch above, before a journal exists), so this is its sole remaining check. **0.56.0
    // F2 measured, with a real `SIGKILL` mid-import, that this is not because the trust policy
    // could change in the gap between the original run's crash and this resume: `trust maintainer
    // add` and `trust maintainer remove` both refuse outright with a lock conflict while an
    // archive import's own journal is present, so the fresh run's own all-object check stays valid
    // across any later resume. The genuine, narrower residual is an out-of-band edit of the trust
    // store file, outside `prikk` entirely -- the same OS boundary external ack 043 already
    // names.** Stage 1 has already admitted this landing's own object unconditionally by the time
    // this runs, so this cannot give "nothing written" the way the fail-fast gate does -- but it
    // still refuses before this landing's own pointer write, for every origin alike.
    //
    // **0.56.0 F2 item 1, investigated and named rather than widened**: unlike the fail-fast gate
    // above (now every `Block`/`RefState` the archive carries), this backstop still checks only
    // this one landing's own tip -- a forged ancestor, never itself any landing's own tip, is not
    // caught here either. Widening it to "every Block/RefState" would mean a different, much
    // bigger operation: by the time a *resumed* run reaches this backstop, stage 1 has already
    // admitted every object **locally**, so "every Block/RefState this import touched" is no
    // longer a small, self-contained set the way the archive's own carried objects are for the
    // fail-fast gate -- it would mean scanning the entire local object store's own `Block`/
    // `RefState` containers (every object this repository has ever admitted, across every import
    // this repository has ever run), a different-shaped cost entirely.
    //
    // A cheaper, narrower idea exists but was not built this round: the journal's own
    // `JournaledContainer::starting_length`, recorded per object-type container before *this*
    // import's own stage 1 first wrote to it, could in principle be correlated against
    // `foundation::index::IndexEntry::offset` (via `index::replay_index`) to recover exactly the
    // set of index entries *this* import appended, filtered to `Block`/`RefState`, without
    // scanning objects this repository held before this import ever started. This was not
    // implemented: `starting_length` is captured per container **slot**
    // (`foundation::layout::ContainerSlot`) at journal-creation time, and nothing prevents a
    // `prikk compact` (slot rotation) from running in the gap between a crash and its resume --
    // across which `starting_length`'s own offset would no longer describe the *current* slot's
    // layout, silently invalidating the correlation. Making this safe needs either detecting (and
    // refusing) a rotation across that gap, or a correlation that does not depend on raw byte
    // offsets at all -- genuinely new machinery, not a small extension of what the fail-fast gate
    // already has ready-made in `ArchiveEarlyCheckReader`. Named here, not silently left unexamined.
    if let Some(envelope) = &ref_state_envelope {
        crate::trust::refuse_forged_publication_signature(
            "archive-import",
            adopted_policy,
            envelope,
        )?;
    }
    // I-F item 1: the CLI's own trust note names a concrete signing key, not just "untrusted" --
    // `verify`'s own lines name only object ids, never a key id.
    let signing_key_ids = ref_state_envelope
        .as_ref()
        .map(maintainer_signer_key_ids)
        .unwrap_or_default();
    match landing.origin {
        // §9.6: the archive's own received pointers stay received, under their own
        // already-`remotes/`-shaped name -- never re-wrapped a second time (review
        // `rfc155-impl-IA-review-v1`, finding A3).
        LandingOrigin::Received => {
            let (changed, class, ref_state_chain) = land_as_received_pointer(
                layout,
                &landing.ref_name,
                landing.ref_state_id,
                object_store,
                options,
                container_locks,
            )?;
            Ok((
                LandingOutcome {
                    ref_name: landing.ref_name.clone(),
                    landed_as: landing.ref_name.clone(),
                    adopted: false,
                    remote_reason: None,
                    landed: true,
                    collision_target: None,
                    origin: landing.origin,
                    publication_trusted,
                    signing_key_ids: signing_key_ids.clone(),
                    class,
                    ref_state_chain,
                    completed_by_interrupted_run: false,
                    already_here: false,
                },
                changed,
                None,
            ))
        }
        LandingOrigin::Local if options.adopt => {
            match try_adopt_local_ref(
                layout,
                ref_store,
                adopted_policy,
                landing,
                options,
                current_branch,
                object_store,
                ref_log_records,
                container_locks,
                resumed,
            )? {
                AdoptOutcome::Adopted {
                    remote_reason,
                    class,
                    chain,
                    materialization,
                } => Ok((
                    LandingOutcome {
                        ref_name: landing.ref_name.clone(),
                        landed_as: landing.ref_name.clone(),
                        adopted: true,
                        remote_reason,
                        landed: true,
                        collision_target: None,
                        origin: landing.origin,
                        publication_trusted,
                        signing_key_ids: signing_key_ids.clone(),
                        class,
                        ref_state_chain: chain,
                        completed_by_interrupted_run: false,
                        already_here: false,
                    },
                    true,
                    materialization,
                )),
                AdoptOutcome::FellThrough { reason } => {
                    let (changed, class, ref_state_chain) = land_as_received_pointer(
                        layout,
                        &landing.destination,
                        landing.ref_state_id,
                        object_store,
                        options,
                        container_locks,
                    )?;
                    Ok((
                        LandingOutcome {
                            ref_name: landing.ref_name.clone(),
                            landed_as: landing.destination.clone(),
                            adopted: false,
                            remote_reason: Some(reason),
                            landed: true,
                            collision_target: None,
                            origin: landing.origin,
                            publication_trusted,
                            signing_key_ids: signing_key_ids.clone(),
                            class,
                            ref_state_chain,
                            completed_by_interrupted_run: false,
                            already_here: false,
                        },
                        changed,
                        None,
                    ))
                }
                // 0.70.0 Series 4c, 4.3: the tag is here at the same block: nothing adopted, nothing written, and the landing says so.
                AdoptOutcome::AlreadyHere { class } => Ok((
                    LandingOutcome {
                        ref_name: landing.ref_name.clone(),
                        landed_as: landing.ref_name.clone(),
                        adopted: false,
                        remote_reason: None,
                        landed: true,
                        collision_target: None,
                        origin: landing.origin,
                        publication_trusted,
                        signing_key_ids: signing_key_ids.clone(),
                        class,
                        ref_state_chain: None,
                        completed_by_interrupted_run: false,
                        already_here: true,
                    },
                    false,
                    None,
                )),
                AdoptOutcome::AlreadyCompletedByInterruptedRun { materialization } => Ok((
                    LandingOutcome {
                        ref_name: landing.ref_name.clone(),
                        landed_as: landing.ref_name.clone(),
                        adopted: true,
                        remote_reason: None,
                        landed: true,
                        collision_target: None,
                        origin: landing.origin,
                        publication_trusted,
                        signing_key_ids: signing_key_ids.clone(),
                        // 0.56.0 step W3c-5b (defect 2): nothing here is a comparison against a
                        // *different* received pointer at all -- this landing's own exact content
                        // was already locally adopted by the earlier, interrupted run, so there
                        // is no connectivity relation to classify.
                        class: BundleConnectivityClass::NoLocalHistory,
                        ref_state_chain: None,
                        completed_by_interrupted_run: true,
                        already_here: false,
                    },
                    // Nothing new changed this run (the ref already held exactly this content
                    // before this call) -- the same "zero-delta" reasoning `already_imported`
                    // relies on for a landing that needed no action at all.
                    false,
                    materialization,
                )),
            }
        }
        LandingOrigin::Local => {
            let (changed, class, ref_state_chain) = land_as_received_pointer(
                layout,
                &landing.destination,
                landing.ref_state_id,
                object_store,
                options,
                container_locks,
            )?;
            Ok((
                LandingOutcome {
                    ref_name: landing.ref_name.clone(),
                    landed_as: landing.destination.clone(),
                    adopted: false,
                    remote_reason: None,
                    landed: true,
                    collision_target: None,
                    origin: landing.origin,
                    publication_trusted,
                    class,
                    ref_state_chain,
                    signing_key_ids,
                    completed_by_interrupted_run: false,
                    already_here: false,
                },
                changed,
                None,
            ))
        }
    }
}

/// Write (or idempotently re-write) a received pointer, returning whether the pointer's own
/// target actually changed -- `write_received_pointer` itself is unconditional (last-entry-wins,
/// no CAS: see its own doc note), so this reads the prior value first purely to report
/// [`ArchiveImportReport::already_imported`] accurately, and -- 0.56.0 step 3c (A2/A3) -- to
/// classify this landing against it before deciding whether to write at all.
///
/// **Refuses** a `rollback`, `diverged`, or `does-not-connect` landing against an existing
/// pointer of this name, unless `options.allow_non_fast_forward` is set, the identical rule 3a
/// built for `bundle import`. `object_store` resolves both sides: by the time stage 3 runs this
/// (after stage 1's own unconditional object writes), the delivered tip and the pointer it would
/// replace are both genuinely local (`classify_landing_connectivity`'s own doc comment) -- this
/// refusal is specifically about *this landing's own pointer write*, the one write it is still
/// possible to withhold at this point in the run; it is not a claim that nothing was written by
/// this import at all (stage 1's own object writes already happened, unconditionally, before any
/// landing is even planned to run -- see `import_archive`'s own doc comment on why that is this
/// module's own pre-existing, unchanged shape, not something this round restructures).
///
/// An `already-at-tip` landing with an `older` `RefState` chain writes nothing here either (A2):
/// the content is unchanged, and writing would move the pointer's own record backward.
///
/// `container_locks` must already hold `ReceivedIndex` -- checked, not assumed, by
/// [`crate::received::write_received_pointer_under_held_lock`].
/// Returns `(changed, class, chain)` -- 0.56.0 step 3c2 (R2): `class`/`chain` are returned, not
/// just acted on, so `land_one_ref` can carry them into [`LandingOutcome`] additively, the same
/// way `BundleImportReport` already carries `import_bundle`'s own classification.
fn land_as_received_pointer(
    layout: &RepositoryLayout,
    ref_name: &str,
    ref_state_id: ObjectId,
    object_store: &ObjectWriteSession,
    options: &ArchiveImportOptions,
    container_locks: &ContainerLockGuard,
) -> Result<(bool, BundleConnectivityClass, Option<RefStateChainRelation>)> {
    let before = crate::received::read_received_pointer(layout, ref_name)?;
    let (class, chain) = match &before {
        None => (BundleConnectivityClass::NoLocalHistory, None),
        Some(pointer) => {
            let (class, chain) =
                classify_landing_connectivity(object_store, ref_state_id, pointer.ref_state_id)?;
            (class, Some(chain))
        }
    };
    if before.is_some()
        && matches!(
            class,
            BundleConnectivityClass::Rollback
                | BundleConnectivityClass::Diverged
                | BundleConnectivityClass::DoesNotConnect
        )
        && !options.allow_non_fast_forward
    {
        return Err(PrikkError::BundleNonFastForward {
            command: "archive-import",
            class: class.as_str(),
            message: format!(
                "archive import: landing {ref_name} classifies as `{}` against its current \
                 received pointer -- refusing rather than silently rewriting received history; pass \
                 --allow-non-fast-forward to accept a landing that does not simply extend the \
                 pointer it would replace",
                class.as_str()
            ),
        });
    }
    let pointer_updated = !matches!(
        (class, chain),
        (
            BundleConnectivityClass::AlreadyAtTip,
            Some(RefStateChainRelation::Older)
        )
    );
    if pointer_updated {
        crate::received::write_received_pointer_under_held_lock(
            layout,
            ref_name,
            ref_state_id,
            container_locks,
        )?;
    }
    let changed = before.map(|pointer| pointer.ref_state_id) != Some(ref_state_id);
    Ok((changed, class, chain))
}

enum AdoptOutcome {
    /// 0.56.0 step 3c (A3): `remote_reason` is `Some` only when a received pointer already held
    /// at this entry's own destination classified as `rollback`/`diverged`/`does-not-connect`
    /// against the delivered tip, and `--allow-non-fast-forward` let adoption proceed despite it
    /// -- see [`LandingOutcome::remote_reason`]'s own doc comment for why the ordinary,
    /// fast-forward/already-at-tip case still carries `None` here.
    ///
    /// 0.56.0 step 3c2 (R2): `class`/`chain` are the classification against the received pointer
    /// already held at this entry's own destination, if one exists (`NoLocalHistory`/`None`
    /// otherwise) -- carried into [`LandingOutcome`] the same way `land_as_received_pointer`'s own
    /// return value is.
    Adopted {
        remote_reason: Option<String>,
        class: BundleConnectivityClass,
        chain: Option<RefStateChainRelation>,
        /// 0.56.0 step W3c-5 (R3): `Some` only when `landing.ref_name` was `options.current_branch`
        /// -- this adoption's own publish loop therefore moved the current branch, and this is
        /// what `materialize_after_publish` did immediately afterward. `None` for every other
        /// landing (the ordinary case).
        materialization: Option<CurrentBranchMaterializeReport>,
    },
    FellThrough {
        reason: String,
    },
    /// 0.70.0 Series 4c, 4.3 and 4c-fix 3.1: a local ref of this name already holds what the archive's ref names: a tag at the same block (`AlreadyAtTip`), a branch at the same tip
    /// (`AlreadyAtTip`) or ahead of it, its RefState chain containing the delivered tip (`Rollback`: the delivered tip is a strict ancestor of the local one). **Nothing is adopted and
    /// nothing is written** (no `remotes/<name>`).
    AlreadyHere {
        class: BundleConnectivityClass,
    },
    /// 0.56.0 step W3c-5b (defect 2): this exact landing (its chain's own final `RefState`,
    /// matched by id against `ref_store`'s own current state for this ref name) was already
    /// published by an earlier, interrupted run of this same import, discovered on resume --
    /// distinct from [`Self::Adopted`] (which this call itself just published) so `land_one_ref`
    /// can report the difference honestly rather than conflating the two.
    AlreadyCompletedByInterruptedRun {
        /// `Some` only when the earlier run also materialized nothing before it crashed, and
        /// this resume finished that materialization just now (route (a) of the ruling: the
        /// resume itself finishes the materialize, through the same marker-driven route `branch
        /// switch` uses, rather than merely naming it). `None` when the earlier run either
        /// completed its own materialize before crashing, or this landing was never
        /// `options.current_branch` in the first place.
        materialization: Option<CurrentBranchMaterializeReport>,
    },
}

/// §9.6's narrowed `--adopt`: land `landing` (a [`LandingOrigin::Local`] ref) as a real local ref
/// only when every one of the four conditions holds; otherwise names why it falls through to the
/// default `remotes/` landing instead, writing nothing here either way until every condition is
/// confirmed.
///
/// **The chain, not only the tip.** A ref's current state may be several updates past its own
/// genesis (more than one `seal` advanced it before this export) -- [`RefStore::publish`]'s own
/// CAS only accepts a `RefState` whose `previous_ref_state_id` matches what the caller expects,
/// so landing the tip alone into an absent ref would be refused by that same CAS (the tip's own
/// `previous_ref_state_id` is not `None`, but a ref genuinely absent locally has no current state
/// to match it). The whole chain, from genesis to tip, is replayed instead, each step through the
/// same already-signed `(RefState, RefUpdate)` pair the archive itself carries -- this never
/// re-signs or re-derives anything, only replays what the archive's own maintainer already
/// produced. Idempotent on retry: a step already landed reads as [`PublicationState::Complete`]
/// inside `publish` itself (unchanged, pre-existing behavior this function does not touch).
#[allow(clippy::too_many_arguments)]
fn try_adopt_local_ref(
    layout: &RepositoryLayout,
    ref_store: &RefStore,
    adopted_policy: &crate::trust::MaintainerTrustPolicy,
    landing: &PlannedRefLanding,
    options: &ArchiveImportOptions,
    current_branch: Option<&str>,
    object_store: &mut ObjectWriteSession,
    ref_log_records: &[crate::refs::RefLogRecord],
    container_locks: &ContainerLockGuard,
    resumed: bool,
) -> Result<AdoptOutcome> {
    // Condition 1, checked first and cheaply (a second, atomic check happens inside `publish`
    // itself, under the ref lock, for the chain's own first step -- this is the lock-free,
    // fail-fast read, not the enforcement). While this import's own journal is present, every
    // other session's writer refuses too (RFC 155 Part I-A2), so nothing else can create this ref
    // between this read and the first `publish` call below.
    let existing_ref_state_id = ref_store.read_current_ref_state_id(&landing.ref_name)?;

    // 0.56.0 step W3c-5b (defect 2): an *exact* match against this landing's own final RefState
    // (the same value `landing.ref_state_id` already names -- `PlannedRefLanding::ref_state_id`'s
    // own doc comment: "this ref's own resolved tip RefState id") is treated as *this import's
    // own* completed landing, published by an earlier, interrupted run, only when `resumed` is
    // true -- i.e., only when this call is genuinely resuming a journal an earlier run of *this
    // same import* already wrote, which is what correlates the match to this import at all. The
    // review's own ruling says exactly this: "**on a resume**, if the local ref already holds
    // exactly the RefState this landing would publish." Gating on `resumed` matters because a
    // content-addressed id match does not, by itself, prove common origin: two independently
    // created, genuinely unrelated repositories can reach the exact same RefState id for a
    // trivial state (an empty genesis ref has no timestamp, no randomness, nothing to make it
    // distinct) -- confirmed by `adopt_over_an_existing_local_ref_falls_through_to_remotes_
    // instead_of_overwriting_it`'s own fixture, which builds exactly that coincidence on a fresh
    // run and must still fall through to condition 1's ordinary refusal below, unchanged. Checked
    // before that refusal, which still applies unchanged to every other local state at this ref
    // name (a different tip, included, and to any match on a fresh, non-resumed run).
    //
    // 0.56.0 step W3c-5c: `resumed` alone still is not enough. A ref this import never touched at
    // all can already hold `landing.ref_state_id` on a resume too -- not because an earlier
    // attempt of *this* import published it, but because some *other*, earlier import already
    // adopted it, and this import's own archive happens to carry the same, unchanged tip for that
    // ref name (the same coincidence the paragraph above names, just reached through a different
    // route: a resumed run, not a fresh one). An uninterrupted run of this same import would
    // report the ordinary fall-through for that landing; a crashed-and-resumed run must report the
    // identical thing, not claim a provenance it does not have. `landing.plan_time_local_ref_state`
    // (`PlanTimeRefState`'s own doc comment) is what tells the two apart: only when this ref was
    // genuinely *absent* at plan time -- before this import's own first attempt ever wrote
    // anything -- does a later exact match prove *this* import created it.
    // 0.69.0 Series 2 B2 (F-A): **the ref's own chain.** An import publishes a ref as a chain of RefUpdates, one `publish` each, so a kill leaves the ref at
    // a prefix of it (or at the tip with the log one record behind the pointer). The resume takes the ref as its own, and publishes the rest, when ALL
    // hold: the journal's plan-time state of the ref is *absent* (so nothing here existed before this import); the ref's current state is one of this
    // chain's own states, by id (content-addressed: only this chain makes it); and, for a prefix of the current branch, the switch marker is this
    // import's own (a prefix is published only after the marker is set). Any other state at the name is a foreign ref and refuses as before.
    let mut chain: Vec<(RefUpdatePayload, ObjectEnvelope)> = Vec::new();
    for record in ref_log_records {
        let update = RefUpdatePayload::decode_canonical(&record.envelope.canonical_payload)?;
        if update.ref_name == landing.ref_name {
            chain.push((update, record.envelope.clone()));
        }
    }
    chain.sort_by_key(|(update, _)| update.update_seq);
    let own_position = if resumed && landing.plan_time_local_ref_state == PlanTimeRefState::Absent {
        existing_ref_state_id.and_then(|existing| {
            chain
                .iter()
                .position(|(update, _)| update.new_ref_state_id == existing)
        })
    } else {
        None
    };
    let marker_is_ours = || -> Result<bool> {
        Ok(current_branch != Some(landing.ref_name.as_str())
            || matches!(
                crate::worktree_marker::interrupted_target(layout)?,
                Some(crate::worktree_marker::MarkedTarget::Switch(ref name)) if name == &landing.ref_name
            ))
    };
    let continue_from = match own_position {
        Some(position) if position + 1 == chain.len() => {
            // The tip is published. The pointer is written before the log, so the log may be one record behind: finish it from the chain's own record
            // (the publication reads that state itself: pointer leading, or complete), then finish the materialization, as before.
            republish_own_step(
                ref_store,
                object_store,
                container_locks,
                &landing.ref_name,
                &chain,
                position,
            )?;
            return already_completed_by_interrupted_run(layout, landing, current_branch);
        }
        Some(position) if marker_is_ours()? => Some(position),
        _ => None,
    };
    // 0.57.0 S1b: the halves both importers share -- the ref is absent locally, the active queue does not own the name, and
    // the received pointer's class decides (refusing a non-fast-forward without `--allow-non-fast-forward`) -- are one
    // function (`adopt_local_ref::begin_adoption`); this importer supplies only its classifier.
    let (adopt_remote_reason, adopt_class, adopt_chain) = match begin_adoption(
        &AdoptionInputs {
            layout,
            ref_store,
            importer: ARCHIVE_IMPORTER,
            ref_name: &landing.ref_name,
            destination: &landing.destination,
            allow_non_fast_forward: options.allow_non_fast_forward,
            may_hold: continue_from.and_then(|position| {
                chain
                    .get(position)
                    .map(|(update, _)| update.new_ref_state_id)
            }),
        },
        || {
            let pointer = crate::received::read_received_pointer(layout, &landing.destination)?
                .ok_or_else(|| {
                    PrikkError::Integrity(format!(
                        "the received pointer at {} vanished while its class was read",
                        landing.destination
                    ))
                })?;
            classify_landing_connectivity(
                &*object_store,
                landing.ref_state_id,
                pointer.ref_state_id,
            )
        },
    )? {
        AdoptionStart::FellThrough { reason } => {
            // A delivered tag over a local tag of its name is named as a tag, with commands that work (0.69.0 fix 3); a branch keeps `begin_adoption`'s sentence.
            let tag_here = match existing_ref_state_id {
                Some(existing) if landing.ref_name.starts_with("tags/") => {
                    crate::bundle::adopt_local_ref::tag_already_here(
                        &*object_store,
                        existing,
                        landing.ref_state_id,
                        &landing.ref_name,
                        &landing.destination,
                    )?
                }
                _ => None,
            };
            // 0.70.0 Series 4c-fix, 3.1: a branch that is at the archive's tip, or ahead of it, has nothing to adopt, as `bundle import --adopt` says: no pointer is written.
            // Not on a resume (`continue_from`): that ref is this import's own, and the paths above finish it.
            let branch_here = match existing_ref_state_id {
                Some(existing)
                    if !landing.ref_name.starts_with("tags/") && continue_from.is_none() =>
                {
                    crate::bundle::adopt_local_ref::branch_already_here(
                        &*object_store,
                        existing,
                        landing.ref_state_id,
                    )?
                }
                _ => None,
            };
            return Ok(match (tag_here, branch_here) {
                // 0.70.0 Series 4c, 4.3: the tag is here at the same block, so there is nothing to adopt and nothing to keep.
                (Some(crate::bundle::adopt_local_ref::TagHere::SameBlock), _) => {
                    AdoptOutcome::AlreadyHere {
                        class: BundleConnectivityClass::AlreadyAtTip,
                    }
                }
                (Some(crate::bundle::adopt_local_ref::TagHere::AnotherBlock { reason }), _) => {
                    AdoptOutcome::FellThrough { reason }
                }
                (None, Some(crate::bundle::adopt_local_ref::BranchHere::AtTip)) => {
                    AdoptOutcome::AlreadyHere {
                        class: BundleConnectivityClass::AlreadyAtTip,
                    }
                }
                (None, Some(crate::bundle::adopt_local_ref::BranchHere::Contains)) => {
                    AdoptOutcome::AlreadyHere {
                        class: BundleConnectivityClass::Rollback,
                    }
                }
                (None, None) => AdoptOutcome::FellThrough { reason },
            });
        }
        AdoptionStart::Ready {
            remote_reason,
            class,
            chain,
        } => (remote_reason, class, chain),
    };

    // This ref's own subsequence, in order (built above, from the archive's whole, interleaved carried ref log, decoded once by the caller).
    if chain.is_empty() {
        return Err(PrikkError::Integrity(format!(
            "archive's carried ref log has no record for {}, but its resolved ref-pointer-index \
             names it as a live local ref -- refusing to adopt it",
            landing.ref_name
        )));
    }

    // Conditions 2 and 3, together: every step's `RefUpdate` must carry a MAINTAINER signature by
    // a key this repository has adopted, and that signature must verify (`verify_trusted_
    // publication_envelope` is exactly this combined check -- see its own doc comment). Checked
    // for the *whole* chain before any step is published, so a mid-chain trust failure never
    // leaves a partially-adopted ref behind.
    for (_, ref_update_envelope) in &chain {
        if let Err(issue) = verify_trusted_publication_envelope(adopted_policy, ref_update_envelope)
        {
            // 0.70.0 Series 4b (B4, as `bundle import --adopt` says it): a signature by a key this repository retired, on an object its point does not reach, is named
            // as that and with the way on in place, not as a key that was never adopted: no trust command makes it count.
            let reason = adopted_policy
                .after_retirement(&issue)
                .map_or(issue.message, |retired| retired.message);
            return Ok(AdoptOutcome::FellThrough { reason });
        }
    }

    // 0.66.0: nothing is adopted onto history this repository does not trust: not the RefUpdates alone, every RefState and Block
    // behind them too. Asked before this ref's first publication.
    //
    // 0.69.0 Series 5b, D2: **a tag is judged as a tag**, not refused as a branch that is not one. A branch is judged by its RefState chain and every block they reach; a tag by
    // the same judgement of the block it names (the way `tag create --target <block id>` and `sync adopt-tag` judge it: `Behind::Block`), and its own RefState and Tag object must carry
    // a signature of an adopted key as the RefUpdates above do. A tag that does not pass lands as a received pointer, with the reason, like a branch that does not.
    let behind = match tag_target_to_judge(&*object_store, adopted_policy, landing.ref_state_id)? {
        Ok(None) => crate::history_gate::Behind::Branch(landing.ref_state_id),
        Ok(Some(target_block)) => crate::history_gate::Behind::Block(target_block),
        Err(reason) => return Ok(AdoptOutcome::FellThrough { reason }),
    };
    let judged = match crate::history_gate::judge_delivered(layout, &*object_store, &[behind])? {
        Ok(judged) => judged,
        Err((_, finding)) => {
            return Ok(AdoptOutcome::FellThrough {
                reason: crate::history_gate::not_adopted_reason(&finding, &landing.destination),
            });
        }
    };

    // 0.56.0 step W3c-5 (stage 3, R3): when this landing's own bare name is `current_branch`, the
    // publish loop just below is the one write that moves it. This runs identically whether this
    // call is a fresh import's only pass through stage 3 or a resumed import's only pass through
    // it -- from here on a resume reads nothing of `resumed` but where the publish loop starts (0.69.0 Series 2 B2: the step after the ref's own
    // prefix, `continue_from`), so there is nothing else to special-case for a resume; the fail-fast gate above (fresh runs only, before the
    // journal) cannot carry its own capture across a crash-and-resume at all -- a resume is a new
    // process invocation -- which is exactly why the real guarantee lives here instead.
    // 0.57.0 S1b: shared half 2 -- the current-branch capture, in-the-way check and switch marker are one function both importers
    // call. The chain's own last entry (sorted by `update_seq` above) names the exact, final tip this adoption will publish.
    let (last_update, _) = chain.last().ok_or_else(|| {
        PrikkError::Integrity(
            "archive import --adopt: empty ref-update chain after its own non-empty check just above".to_string(),
        )
    })?;
    // This backstop runs after stage 1's unconditional writes and the journal, so the shared "(nothing was written)" wording
    // would be false here (0.56.0 step W3c-5b, defect 1): it names what is true instead.
    let pending_materialization = capture_for_current_branch(
        layout,
        current_branch,
        &landing.ref_name,
        &*object_store,
        last_update.new_ref_state_id,
        Some(
            "this archive's own objects are already admitted, and its import journal is already written -- run the same \
             import again to resume, picking up from here",
        ),
    )?;

    // Condition 4 (CAS against absent) for the first step, and the chain's own internal CAS for
    // every step after it -- both enforced by `publish_with_object_store_under_held_lock` itself,
    // never re-implemented here.
    let first_step = continue_from.unwrap_or(0);
    let mut expected_previous: Option<ObjectId> = first_step
        .checked_sub(1)
        .and_then(|previous| chain.get(previous))
        .map(|(update, _)| update.new_ref_state_id);
    for (update, ref_update_envelope) in chain.iter().skip(first_step) {
        let ref_state_envelope = object_store
            .read_object(update.new_ref_state_id)?
            .ok_or_else(|| {
                PrikkError::Integrity(format!(
                    "archive's carried ref log names RefState {} for {}, but stage 1 never wrote \
                     it -- refusing to adopt",
                    update.new_ref_state_id, landing.ref_name
                ))
            })?;
        ref_store.publish_with_object_store_under_held_lock(
            object_store,
            &RefPublication {
                ref_name: landing.ref_name.clone(),
                expected_previous_ref_state_id: expected_previous,
                ref_state: ref_state_envelope,
                ref_update: ref_update_envelope.clone(),
            },
            container_locks,
        )?;
        expected_previous = Some(update.new_ref_state_id);
    }
    judged.published_by_an_import(layout, container_locks);

    // Test seam, unreachable from production: a kill right here, after this landing's own publish
    // loop and before `materialize_after_publish` -- the case table's own new row for this round.
    // Only consumed when this landing actually set a marker (`pending_materialization.is_some()`),
    // so a call that never matches `options.current_branch` cannot trip it by accident.
    #[cfg(test)]
    if pending_materialization.is_some()
        && STOP_AFTER_CURRENT_BRANCH_PUBLISH_FOR_TEST.with(std::cell::Cell::take)
    {
        return Err(PrikkError::Integrity(
            "import stopped for test: simulated kill right after the current-branch adoption's \
             own publish, before it materialized"
                .to_string(),
        ));
    }

    // Test seam, unreachable from production: 0.56.0 step W3c-5b (defect 2)'s own new row -- a
    // kill right here, after a `--adopt` landing's own publish loop, for a landing that is *not*
    // `options.current_branch` (so the seam above, gated on `pending_materialization.is_some()`,
    // can never fire for it). Needed to prove the exact-match fix in `try_adopt_local_ref`'s own
    // condition 1 is general, not current-branch-specific: without `current_branch` in the
    // picture at all, there is no marker and nothing to materialize either way, so this seam
    // fires unconditionally rather than gating on a marker that was never set.
    #[cfg(test)]
    if STOP_AFTER_NON_CURRENT_BRANCH_ADOPT_PUBLISH_FOR_TEST.with(std::cell::Cell::take) {
        return Err(PrikkError::Integrity(
            "import stopped for test: simulated kill right after a non-current-branch adoption's \
             own publish"
                .to_string(),
        ));
    }

    // Step 4: materialize the tip just published, through the ordinary verified path -- a crash
    // between the publish above and this call leaves the marker set and the record stale, both
    // recoverable by `prikk branch switch <current branch>` (the marker's own named route, from
    // `require_worktree_clean_and_capture`'s own refusal text and `mark_current_branch_switch_
    // pending`'s own marker).
    let materialization = pending_materialization
        .map(|pending| materialize_after_publish(layout, pending))
        .transpose()?;

    Ok(AdoptOutcome::Adopted {
        remote_reason: adopt_remote_reason,
        materialization,
        class: adopt_class,
        chain: adopt_chain,
    })
}

/// What an adoption judges for the RefState `ref_state_id` it is about to publish (0.69.0 Series 5b, D2). `Ok(None)`: it is a branch's, judged by its chain. `Ok(Some(block))`: it is a
/// **tag's**, and `block` is the block the tag names, whose history is judged on its own; the tag's RefState and its `Tag` object must each carry a signature by a key this repository has
/// adopted, or `Err(reason)`: the tag is received instead, and the reason says why. A damaged object is not a reason but an error: it refuses as every damaged object does.
fn tag_target_to_judge(
    object_store: &impl ObjectReader,
    adopted_policy: &crate::trust::MaintainerTrustPolicy,
    ref_state_id: ObjectId,
) -> Result<std::result::Result<Option<ObjectId>, String>> {
    let envelope = object_store
        .read_typed(ref_state_id, ObjectType::RefState)?
        .ok_or_else(|| PrikkError::Integrity(format!("missing RefState {ref_state_id}")))?;
    let payload =
        RefStatePayload::decode_canonical(&envelope.canonical_payload, envelope.schema_version)?;
    if payload.kind != RefKind::Tag {
        return Ok(Ok(None));
    }
    if let Err(issue) = verify_trusted_publication_envelope(adopted_policy, &envelope) {
        return Ok(Err(format!(
            "the tag's RefState {ref_state_id}: {}",
            issue.message
        )));
    }
    let (target_block, tag_envelope) = crate::refs::resolve_ref_tip_block(object_store, &payload)?;
    if let Some(tag_envelope) = tag_envelope {
        if let Err(issue) = verify_trusted_publication_envelope(adopted_policy, &tag_envelope) {
            return Ok(Err(format!(
                "the Tag object {}: {}",
                tag_envelope.object_id(),
                issue.message
            )));
        }
    }
    Ok(Ok(Some(target_block)))
}

/// 0.69.0 Series 2 B2: publish step `position` of this ref's own chain again, **as the publication itself reads it**: the pointer already holds that
/// step's state and the log does not (the publication finishes the log), or both do (it writes nothing). The step before it is the one it expects.
fn republish_own_step(
    ref_store: &RefStore,
    object_store: &mut ObjectWriteSession,
    container_locks: &ContainerLockGuard,
    ref_name: &str,
    chain: &[(RefUpdatePayload, ObjectEnvelope)],
    position: usize,
) -> Result<()> {
    let Some((update, ref_update_envelope)) = chain.get(position) else {
        return Ok(());
    };
    let ref_state_envelope = object_store
        .read_object(update.new_ref_state_id)?
        .ok_or_else(|| {
            PrikkError::Integrity(format!(
                "archive's carried ref log names RefState {} for {ref_name}, but stage 1 never wrote it -- refusing to adopt",
                update.new_ref_state_id
            ))
        })?;
    ref_store.publish_with_object_store_under_held_lock(
        object_store,
        &RefPublication {
            ref_name: ref_name.to_string(),
            expected_previous_ref_state_id: position
                .checked_sub(1)
                .and_then(|previous| chain.get(previous))
                .map(|(earlier, _)| earlier.new_ref_state_id),
            ref_state: ref_state_envelope,
            ref_update: ref_update_envelope.clone(),
        },
        container_locks,
    )?;
    Ok(())
}

/// 0.56.0 step W3c-5b (defect 2): `landing` is already published, exactly, by an earlier,
/// interrupted run of this same import (confirmed by [`try_adopt_local_ref`]'s own exact-match
/// check before calling this). When `landing.ref_name` is also `options.current_branch` *and* the
/// worktree-dirty marker still names it (`crate::worktree_marker::MarkedTarget::Switch`), the
/// earlier run crashed between its own publish and its own materialize -- route (a) of the
/// ruling: this resume finishes that materialize itself, through the identical
/// `require_worktree_clean_and_capture`/`materialize_after_publish` pair the ordinary, first-time
/// adoption path (just above, in `try_adopt_local_ref`) already uses, rather than only naming
/// `branch switch <current branch>` in the report and leaving a manual step behind. This is the
/// simpler of the two choices the ruling allows: `try_adopt_local_ref` already has every value
/// `materialize_after_publish` needs in scope at this exact point (the same `layout`, the same
/// `branch`), so calling it directly costs nothing a fresh `PendingCurrentBranchMaterialization`
/// capture wouldn't anyway -- the worktree, untouched since the earlier crash (RFC 155 §9.5: every
/// other writer refuses while this import's own journal is present), is still clean against its
/// own pre-adoption record, so the capture below cannot itself refuse. Marker-absent, or
/// marker-present-for-a-different-ref, both leave `materialization: None`: the first means the
/// earlier run's own materialize already succeeded before it crashed (nothing to finish); the
/// second means this landing was never `current_branch` at all.
fn already_completed_by_interrupted_run(
    layout: &RepositoryLayout,
    landing: &PlannedRefLanding,
    current_branch: Option<&str>,
) -> Result<AdoptOutcome> {
    let marker_names_this_branch = current_branch == Some(landing.ref_name.as_str())
        && matches!(
            crate::worktree_marker::interrupted_target(layout)?,
            Some(crate::worktree_marker::MarkedTarget::Switch(ref name)) if name == &landing.ref_name
        );
    let materialization = if marker_names_this_branch {
        let active_replay =
            Wal::for_layout(layout, crate::foundation::layout::DEFAULT_ACTIVE_NAME).replay()?;
        let pending = require_worktree_clean_and_capture(
            layout,
            &landing.ref_name,
            &active_replay,
            &format!("adopting {}", landing.ref_name),
        )?;
        Some(materialize_after_publish(layout, pending)?)
    } else {
        None
    };
    Ok(AdoptOutcome::AlreadyCompletedByInterruptedRun { materialization })
}

/// 0.56.0 step 3c2 (R1): the archive's own carried `Block`/`RefState`/`Tag` ancestry and chain
/// data, scanned once directly from the archive -- stage 1 has not admitted any of the archive's
/// own objects into the local store yet at the point this is built, so this is the archive-side
/// counterpart of `bundle::import_bundle`'s own pass-1 `closure_by_id` metadata map, built the
/// same way (one streamed decode of each record, only the few fields each type needs for
/// connectivity, nothing held past that).
struct ArchiveRefGraph {
    parent_block_ids: BTreeMap<ObjectId, Vec<ObjectId>>,
    ref_state_previous: BTreeMap<ObjectId, Option<ObjectId>>,
    ref_state_target: BTreeMap<ObjectId, (RefKind, ObjectId)>,
    tag_target_block: BTreeMap<ObjectId, ObjectId>,
}

fn build_archive_ref_graph<R: Read + Seek>(
    source: &mut R,
    manifest: &super::verify::ManifestView,
) -> Result<ArchiveRefGraph> {
    let mut graph = ArchiveRefGraph {
        parent_block_ids: BTreeMap::new(),
        ref_state_previous: BTreeMap::new(),
        ref_state_target: BTreeMap::new(),
        tag_target_block: BTreeMap::new(),
    };
    let block_entry = find_entry(
        manifest,
        ArchiveSectionKind::ObjectContainer(ObjectType::Block),
    )?;
    for_each_object_record_tied(source, block_entry, ObjectType::Block, |envelope| {
        let payload = BlockPayload::decode_canonical(&envelope.canonical_payload)?;
        graph
            .parent_block_ids
            .insert(envelope.object_id(), payload.parent_block_ids);
        Ok(())
    })?;
    let ref_state_entry = find_entry(
        manifest,
        ArchiveSectionKind::ObjectContainer(ObjectType::RefState),
    )?;
    for_each_object_record_tied(source, ref_state_entry, ObjectType::RefState, |envelope| {
        let payload = RefStatePayload::decode_canonical(
            &envelope.canonical_payload,
            envelope.schema_version,
        )?;
        let id = envelope.object_id();
        graph
            .ref_state_previous
            .insert(id, payload.previous_ref_state_id);
        graph
            .ref_state_target
            .insert(id, (payload.kind, payload.target_object_id));
        Ok(())
    })?;
    let tag_entry = find_entry(
        manifest,
        ArchiveSectionKind::ObjectContainer(ObjectType::Tag),
    )?;
    for_each_object_record_tied(source, tag_entry, ObjectType::Tag, |envelope| {
        let payload = TagPayload::decode_canonical(&envelope.canonical_payload)?;
        graph
            .tag_target_block
            .insert(envelope.object_id(), payload.target_block_id);
        Ok(())
    })?;
    Ok(graph)
}

/// Resolve `ref_state_id`'s own target block, through the archive's own carried `Tag` if its kind
/// is `RefKind::Tag` -- the archive-side counterpart of `crate::refs::resolve_ref_tip_block`, read
/// from `graph` instead of an `ObjectReader` (nothing here is locally admitted yet).
fn archive_resolve_tip_block(graph: &ArchiveRefGraph, ref_state_id: ObjectId) -> Result<ObjectId> {
    let (kind, target) = graph
        .ref_state_target
        .get(&ref_state_id)
        .copied()
        .ok_or_else(|| {
            PrikkError::Integrity(format!(
                "archive import: RefState {ref_state_id} is not among this archive's own carried \
             objects"
            ))
        })?;
    match kind {
        RefKind::Branch => Ok(target),
        RefKind::Tag => graph.tag_target_block.get(&target).copied().ok_or_else(|| {
            PrikkError::Integrity(format!(
                "archive import: Tag {target} is not among this archive's own carried objects"
            ))
        }),
    }
}

/// 0.56.0 step W3c-5b (defect 1, shape (i)): a seeking, archive-native [`ObjectReader`] for the
/// one early in-the-way check (the fresh-run branch of [`import_archive`], above) -- the only
/// reader this module needs that can serve full `Patch`/`Blob` content before stage 1 has
/// admitted anything locally. `replay_for_verified_worktree_write_by_block_id`'s own replay never
/// reads anything but `Block`/`Patch`/`Blob` (confirmed from `patch_replay/read.rs`'s own three
/// `read_typed` call sites), so those were the only three types this reader needed to serve.
///
/// 0.56.0 step F: also extended to hold `RefState`, eagerly, the same way as `blocks` below --
/// the fresh-run branch's own new forged-publication-signature check (`refuse_forged_publication_
/// signatures_before_admission`, below) needs a delivered `RefState`'s own full envelope (its
/// signatures), and this is the one reader already built at that exact call site that can serve
/// `Block` before stage 1 ever admits anything locally. Reused rather than building
/// `ArchiveObjectReader` (`verify.rs`) a second time for this: that reader's own `id_to_envelope`
/// map is a side effect of `verify_archive`'s own pass 2, already finished and discarded by the
/// time `import_archive` runs -- rebuilding it here would be a second, redundant full scan this
/// reader's own existing `build` call already pays for Block, and a third reader type, which the
/// ruling's own live note says not to add.
///
/// `blocks`/`ref_states` are eager -- a `Block`'s or a `RefState`'s own payload is small and
/// structural (ids and signatures, never a blob's own bytes), the identical bound
/// `ArchiveObjectReader` (verify.rs) already keeps for both types. `patch`/`blob` are seeking
/// indices instead, each built once by [`index_object_offsets_tied`] (id -> absolute offset, frame
/// length) and read on demand by [`decode_object_record_at_tied`] -- mirroring
/// [`crate::bundle::BundleAndLocalReader`]'s own pattern, sourced from the archive's own container
/// format instead of a bundle's. `source` is a [`RefCell`] for the same reason
/// `BundleAndLocalReader`'s own field is: [`ObjectReader::read_object`] takes `&self`, but a
/// seek-and-decode needs `&mut`.
struct ArchiveEarlyCheckReader<'a, R: Read + Seek> {
    source: RefCell<&'a mut R>,
    blocks: HashMap<ObjectId, ObjectEnvelope>,
    ref_states: HashMap<ObjectId, ObjectEnvelope>,
    /// id -> (offset, frame length, the record's own checksum as the tied indexing pass saw it) (0.68.0 Series 1b).
    patch_index: BTreeMap<ObjectId, (u64, usize, [u8; 32])>,
    blob_index: BTreeMap<ObjectId, (u64, usize, [u8; 32])>,
    patch_entry: super::ManifestEntry,
    blob_entry: super::ManifestEntry,
}

impl<'a, R: Read + Seek> ArchiveEarlyCheckReader<'a, R> {
    fn build(source: &'a mut R, manifest: &super::verify::ManifestView) -> Result<Self> {
        let block_entry = find_entry(
            manifest,
            ArchiveSectionKind::ObjectContainer(ObjectType::Block),
        )?;
        let mut blocks = HashMap::new();
        for_each_object_record_tied(source, block_entry, ObjectType::Block, |envelope| {
            blocks.insert(envelope.object_id(), envelope.clone());
            Ok(())
        })?;
        // 0.56.0 step F: eager, same reasoning as `blocks` just above.
        let ref_state_entry = find_entry(
            manifest,
            ArchiveSectionKind::ObjectContainer(ObjectType::RefState),
        )?;
        let mut ref_states = HashMap::new();
        for_each_object_record_tied(source, ref_state_entry, ObjectType::RefState, |envelope| {
            ref_states.insert(envelope.object_id(), envelope.clone());
            Ok(())
        })?;
        let patch_entry = find_entry(
            manifest,
            ArchiveSectionKind::ObjectContainer(ObjectType::Patch),
        )?;
        let patch_index = index_object_offsets_tied(source, patch_entry, ObjectType::Patch)?
            .into_iter()
            .map(|(id, offset, frame_len, checksum)| (id, (offset, frame_len, checksum)))
            .collect();
        let blob_entry = find_entry(
            manifest,
            ArchiveSectionKind::ObjectContainer(ObjectType::Blob),
        )?;
        let blob_index = index_object_offsets_tied(source, blob_entry, ObjectType::Blob)?
            .into_iter()
            .map(|(id, offset, frame_len, checksum)| (id, (offset, frame_len, checksum)))
            .collect();
        Ok(Self {
            source: RefCell::new(source),
            blocks,
            ref_states,
            patch_index,
            blob_index,
            patch_entry: patch_entry.clone(),
            blob_entry: blob_entry.clone(),
        })
    }
}

impl<R: Read + Seek> ObjectReader for ArchiveEarlyCheckReader<'_, R> {
    fn read_object(&self, id: ObjectId) -> Result<Option<ObjectEnvelope>> {
        if let Some(envelope) = self.blocks.get(&id) {
            return Ok(Some(envelope.clone()));
        }
        if let Some(envelope) = self.ref_states.get(&id) {
            return Ok(Some(envelope.clone()));
        }
        if let Some(&(offset, frame_len, checksum)) = self.patch_index.get(&id) {
            let mut source = self.source.borrow_mut();
            return Ok(Some(decode_object_record_at_tied(
                &mut **source,
                &self.patch_entry,
                ObjectType::Patch,
                offset,
                frame_len,
                &checksum,
            )?));
        }
        if let Some(&(offset, frame_len, checksum)) = self.blob_index.get(&id) {
            let mut source = self.source.borrow_mut();
            return Ok(Some(decode_object_record_at_tied(
                &mut **source,
                &self.blob_entry,
                ObjectType::Blob,
                offset,
                frame_len,
                &checksum,
            )?));
        }
        Ok(None)
    }
}

/// Every ancestor block id reachable from `target` (`target` included), walked purely through
/// `graph` -- the archive-side counterpart of `crate::merge::evidence::ancestors_inclusive`, over
/// the archive's own carried `Block` records rather than ones already in the local store. Sound
/// only because stage 0's own `verify_archive` has already confirmed this archive's reference
/// closure is sound before this is ever called.
fn archive_block_ancestor_ids(
    graph: &ArchiveRefGraph,
    target: ObjectId,
) -> Result<BTreeSet<ObjectId>> {
    let mut seen: BTreeSet<ObjectId> = BTreeSet::new();
    let mut stack = vec![target];
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let parents = graph.parent_block_ids.get(&id).ok_or_else(|| {
            PrikkError::Integrity(format!(
                "archive import: block {id} is not among this archive's own carried objects"
            ))
        })?;
        stack.extend(parents.iter().copied());
    }
    Ok(seen)
}

/// Does `start`'s own `previous_ref_state_id` chain, walked purely through `graph`, contain
/// `target`? `target` is only ever compared by id, never dereferenced, so it need not itself be
/// one of the archive's own carried `RefState`s (it is ordinarily the *local* prior pointer's own
/// id) -- the archive-side counterpart of `bundle::ref_state_chain_contains`.
fn archive_ref_state_chain_contains(
    graph: &ArchiveRefGraph,
    start: ObjectId,
    target: ObjectId,
) -> Result<bool> {
    let mut current = Some(start);
    let mut seen: BTreeSet<ObjectId> = BTreeSet::new();
    while let Some(id) = current {
        if id == target {
            return Ok(true);
        }
        if !seen.insert(id) {
            return Err(PrikkError::Integrity(format!(
                "archive import: RefState chain contains a cycle at {id}"
            )));
        }
        current = *graph.ref_state_previous.get(&id).ok_or_else(|| {
            PrikkError::Integrity(format!(
                "archive import: RefState {id} is not among this archive's own carried objects"
            ))
        })?;
    }
    Ok(false)
}

/// Classify one planned landing's delivered tip (read from `graph`, the archive itself) against
/// a local `RefState` id (read from `local_reader`, the local store) -- the one classification
/// `classify_every_planned_landing_or_refuse` calls, before stage 1 ever runs.
fn classify_archive_landing_against_local(
    graph: &ArchiveRefGraph,
    local_reader: &impl ObjectReader,
    delivered_ref_state_id: ObjectId,
    prior_ref_state_id: ObjectId,
) -> Result<(BundleConnectivityClass, RefStateChainRelation)> {
    let delivered_target = archive_resolve_tip_block(graph, delivered_ref_state_id)?;
    let delivered_ancestors = archive_block_ancestor_ids(graph, delivered_target)?;

    let prior_envelope = local_reader
        .read_object(prior_ref_state_id)?
        .ok_or_else(|| crate::refs::missing_ref_state_in(local_reader, None, prior_ref_state_id))?;
    let prior_payload = RefStatePayload::decode_canonical(
        &prior_envelope.canonical_payload,
        prior_envelope.schema_version,
    )?;
    let (prior_target, _tag_envelope) =
        crate::refs::resolve_ref_tip_block(local_reader, &prior_payload)?;
    let local_ancestors: BTreeSet<ObjectId> =
        crate::merge::evidence::ancestors_inclusive(local_reader, prior_target)?
            .keys()
            .copied()
            .collect();

    let delivered_chain_contains_local =
        archive_ref_state_chain_contains(graph, delivered_ref_state_id, prior_ref_state_id)?;
    let local_chain_contains_delivered =
        ref_state_chain_contains(local_reader, prior_ref_state_id, delivered_ref_state_id)?;

    Ok(classify_connectivity_from_sets(
        &local_ancestors,
        &delivered_ancestors,
        prior_target,
        delivered_target,
        delivered_chain_contains_local,
        local_chain_contains_delivered,
    ))
}

/// 0.56.0 F2 item 1 (stikk's part-6 finding, one block back): refuse a forged MAINTAINER
/// signature -- a signature naming an adopted key id that does not verify against it, a forgery
/// or another maintainer using the same key id -- on **every** `Block` and `RefState` this
/// archive carries, each checked exactly once, before stage 1 ever writes a single object and
/// before the journal is ever created. Runs regardless of `landings` (every planned landing,
/// `Local` and `Received` alike, draws only from this same carried set): the vulnerability is
/// independent of `--adopt` (today, even a plain, un-adopted `bundle import`-equivalent received
/// pointer lands with no trust check at all -- this closes that for `archive import` too, not
/// only the `--adopt` path W3c-5's own narrower, current-branch-only scope covered).
///
/// **Widened from the 0.56.0 step F round's own tip-only scope** (review
/// `.git-exclude/reviewed/0.56.0-step-3-f-review-v1.md`, "F2 item 1"): that round checked only
/// each landing's own final delivered tip -- its `RefState` and the `Block` it targets -- not any
/// historical `RefState`/`Block` along its own ancestry. The architect measured the resulting gap
/// directly: a bundle whose tip was honestly signed but whose *parent* block carried a forged
/// signature imported cleanly, and only a later `verify` caught it -- stikk's own part-6 finding,
/// one block back. `verify`'s own `PublicationTrustVerifier` checks every *persisted* object, so a
/// gate that checks only the tip classifies a narrower set than the reader it is meant to guard.
/// This function now classifies the identical set: every `Block` and `RefState` this archive
/// carries, via [`ArchiveEarlyCheckReader`]'s own `blocks`/`ref_states` maps (already eager,
/// already deduplicated by construction -- a `HashMap`'s own keys), covering every landing's own
/// tip for free, so there is no separate per-landing tip resolution left to run (the ruling's own
/// text: "it isn't 'every ancestor, for every landing': each Block and RefState object in the
/// delivery is checked once, deduplicated").
///
/// This is a different question from `try_adopt_local_ref`'s own stage-3 chain check (below, R2
/// pre-dating this round): that one verifies every `RefUpdate` envelope in a `--adopt` landing's
/// own signed ref-log chain (a distinct object type) to decide whether the chain's own signed
/// history justifies *adopting* it as a local branch at all -- a judgment this function's own
/// refusal does not touch, and is not touched by.
///
/// Reuses [`ArchiveEarlyCheckReader`] (W3c-5b), extended by the 0.56.0 step F round to also hold
/// `RefState` eagerly -- the ruling's own live note: "reuse what fits, don't add a third reader."
/// Built fresh here (a second build within the same fresh-start branch, alongside the one
/// `require_nothing_in_the_way_for_block`'s own call builds further below for `current_branch`
/// only) rather than threaded through from this function's own caller, since not every import
/// has a `--adopt`-eligible landing to trigger that other build at all, while this function's own
/// check always runs.
fn refuse_forged_publication_signatures_before_admission<R: Read + Seek>(
    source: &mut R,
    manifest: &super::verify::ManifestView,
    landings: &[PlannedRefLanding],
    adopted_policy: &crate::trust::MaintainerTrustPolicy,
    store: &dyn ObjectReader,
) -> Result<()> {
    if landings.is_empty() {
        return Ok(());
    }
    // 0.56.0 F2 item 1's own red-control seam (test-support only, gated the same way
    // `PRIKK_ARCHIVE_IMPORT_DISABLE_EARLY_IN_THE_WAY_CHECK_FOR_TEST` above is): disables only
    // this fail-fast gate, leaving `land_one_ref`'s own backstop (further below) as the sole
    // remaining check -- confirms the backstop alone cannot give "nothing written" for a forged
    // ancestor, the same regression-demonstration shape W3c-5b's own control already uses.
    #[cfg(feature = "test-support")]
    let skip_full_delivery_check =
        std::env::var("PRIKK_ARCHIVE_IMPORT_DISABLE_FORGED_SIGNATURE_FAIL_FAST_GATE_FOR_TEST")
            .is_ok();
    #[cfg(not(feature = "test-support"))]
    let skip_full_delivery_check = false;
    if skip_full_delivery_check {
        return Ok(());
    }
    let reader = ArchiveEarlyCheckReader::build(source, manifest)?;
    // A retired key's signature counts where its point reaches the object, and the walk of the point must see **the archive's blocks as well as the repository's**: nothing of
    // the archive is stored yet, so a walk over the repository alone ends at the point's own tips and a retired key's signature would count on nothing, forged or not
    // (0.70.0 Series 4b-fix). The walk is made once per policy, the first time an object a retired key signed is judged.
    let walked_over = crate::trust_chain::point_reach::DeliveredAndStore {
        delivered: &reader,
        store,
    };
    for envelope in reader.blocks.values().chain(reader.ref_states.values()) {
        adopted_policy.walk_retired_over(envelope, &walked_over);
        crate::trust::refuse_forged_publication_signature(
            "archive-import",
            adopted_policy,
            envelope,
        )?;
    }
    Ok(())
}

/// 0.68.0 Series 1a S4 (external 084 §3.4): `archive import --adopt` republishes the `RefUpdate`s of the ref log the archive carries, and a
/// `RefUpdate` there is not admitted by [`CarriedSignatureAdmitter::admit_one`], which holds the four-counted-signatures bound for every
/// object an importer writes. So the bound is applied to each of them here, by the same function and with the same sentence, in the window
/// before stage 1's first write and the journal. Only a run that will read the ref log (`--adopt` with a `Local` landing) reads it here. A ref log
/// that decodes with interior damage is left to stage 3's own refusal, which names it.
fn refuse_ref_log_above_signature_bound_before_admission<R: Read + Seek>(
    source: &mut R,
    manifest: &super::verify::ManifestView,
    landings: &[PlannedRefLanding],
    options: &ArchiveImportOptions,
    adopted_policy: &crate::trust::MaintainerTrustPolicy,
) -> Result<()> {
    if !options.adopt
        || !landings
            .iter()
            .any(|landing| matches!(landing.origin, LandingOrigin::Local))
    {
        return Ok(());
    }
    let ref_log_entry = find_entry(manifest, ArchiveSectionKind::RefLog)?;
    let ref_log_bytes = read_section_body_tied(source, ref_log_entry)?;
    let (records, _damaged) = decode_ref_log_records_from_bytes(&ref_log_bytes)?;
    for record in &records {
        crate::signature_admission::require_within_signature_bound(
            &record.envelope,
            adopted_policy,
        )?;
    }
    Ok(())
}

/// 0.71.0 Series 3c: every `Local` landing `--adopt` would make a ref that is **new here** (a branch or a tag) is judged by what `verify` checks over everything its tip reaches (`advance_check`, with no base),
/// over the archive alone (a complete archive's reference closure is what stage 0 already confirmed), before stage 1 writes an object or the journal exists. A landing that does not pass refuses the import,
/// with `delivered-history-fails-verify` and the way that still reads the files. A ref that exists here is judged where it was: it lands as received, or advances under the rules of an advance.
fn refuse_adopted_history_that_fails_verify_before_admission<R: Read + Seek>(
    layout: &RepositoryLayout,
    source: &mut R,
    manifest: &super::verify::ManifestView,
    landings: &[PlannedRefLanding],
    author_material: &HashMap<String, Vec<crate::author::author_key_index::AuthorKeyEntry>>,
) -> Result<Vec<ObjectId>> {
    let new_here: Vec<&PlannedRefLanding> = landings
        .iter()
        .filter(|landing| {
            landing.origin == LandingOrigin::Local
                && landing.plan_time_local_ref_state == PlanTimeRefState::Absent
        })
        .collect();
    if new_here.is_empty() {
        return Ok(Vec::new());
    }
    let graph = build_archive_ref_graph(source, manifest)?;
    let mut tips: BTreeSet<ObjectId> = BTreeSet::new();
    for landing in &new_here {
        tips.insert(archive_resolve_tip_block(&graph, landing.ref_state_id)?);
    }
    let keys: Vec<crate::author::author_key_index::AuthorKeyEntry> =
        author_material.values().flatten().cloned().collect();
    let reader = ArchiveEarlyCheckReader::build(source, manifest)?;
    let mut confirmed_all: Vec<ObjectId> = Vec::new();
    for tip in tips {
        match crate::bundle::advance_check::verify_advance(layout, &reader, &keys, None, tip)? {
            crate::bundle::advance_check::AdvanceVerdict::Sound { confirmed } => {
                confirmed_all.extend(confirmed);
            }
            crate::bundle::advance_check::AdvanceVerdict::Fails(failure) => {
                return Err(PrikkError::Refusal {
                    kind: prikk_error::RefusalKind::Named {
                        id: crate::bundle::adopt::DELIVERED_HISTORY_FAILS_VERIFY,
                    },
                    message: format!(
                        "archive import --adopt: {} {} of the archive's history fails `prikk verify`: {}; nothing was written and no file was changed. \
                     The sender runs `prikk verify` there; {}",
                        failure.object_type,
                        failure.object_id,
                        failure.reason,
                        crate::bundle::advance_check::THE_ROUTE_THAT_STILL_READS_FILES
                    ),
                });
            }
        }
    }
    Ok(confirmed_all)
}

/// 0.56.0 step 3c2 (R1): classify every planned landing against the local store, before stage 1
/// ever writes an object and before the journal that would let a resume start partway through
/// this import is ever created -- a refusal here writes nothing at all: no object, no journal,
/// no half-landed pointer. For each landing, the *prior* pointer this landing would replace is
/// read under the exact same name `land_as_received_pointer`/`try_adopt_local_ref` compare against
/// at stage 3 (a `LandingOrigin::Received` entry's own `ref_name`, already `remotes/`-shaped; a
/// `LandingOrigin::Local` entry's own `destination`, `remotes/<ref_name>` -- the same name whether
/// or not `--adopt` ultimately applies, since `try_adopt_local_ref`'s own fall-through lands at
/// that identical destination too). The stage-3 check inside `land_as_received_pointer` and
/// `try_adopt_local_ref` is kept, unchanged, for the one case this early check cannot cover: a
/// resumed import, whose journal (and therefore whose landing plan) was fixed by an earlier,
/// interrupted run, where the local pointer may have moved again in the gap before the resume.
fn classify_every_planned_landing_or_refuse<R: Read + Seek>(
    layout: &RepositoryLayout,
    source: &mut R,
    manifest: &super::verify::ManifestView,
    landings: &[PlannedRefLanding],
    options: &ArchiveImportOptions,
    local_reader: &impl ObjectReader,
) -> Result<()> {
    if landings.is_empty() {
        return Ok(());
    }
    let graph = build_archive_ref_graph(source, manifest)?;
    for landing in landings {
        let prior_name: &str = match landing.origin {
            LandingOrigin::Received => &landing.ref_name,
            LandingOrigin::Local => &landing.destination,
        };
        let Some(prior_pointer) = crate::received::read_received_pointer(layout, prior_name)?
        else {
            continue;
        };
        let (class, _chain) = classify_archive_landing_against_local(
            &graph,
            local_reader,
            landing.ref_state_id,
            prior_pointer.ref_state_id,
        )?;
        if matches!(
            class,
            BundleConnectivityClass::Rollback
                | BundleConnectivityClass::Diverged
                | BundleConnectivityClass::DoesNotConnect
        ) && !options.allow_non_fast_forward
        {
            return Err(PrikkError::BundleNonFastForward {
                command: "archive-import",
                class: class.as_str(),
                message: format!(
                    "archive import: landing {} classifies as `{}` against its current received \
                     pointer -- refusing before writing anything for this import at all; pass \
                     --allow-non-fast-forward to accept a landing that does not simply extend \
                     the pointer it would replace",
                    landing.ref_name,
                    class.as_str()
                ),
            });
        }
    }
    Ok(())
}

fn compute_landing_plan(
    layout: &RepositoryLayout,
    source: &mut (impl Read + Seek),
    manifest: &super::verify::ManifestView,
) -> Result<Vec<PlannedRefLanding>> {
    let mut landings = Vec::new();
    // 0.56.0 step W3c-5c: the same local `RefStore` `try_adopt_local_ref` itself reads from, at
    // stage 3, under the identical container locks already held by the time this (the fresh-
    // start branch's own call) runs -- see `import_archive`'s own call site. Read once, per
    // `LandingOrigin::Local` entry, before stage 1 ever writes a single object: this is the
    // "plan time" `PlanTimeRefState`'s own doc comment refers to.
    let local_ref_store = RefStore::new(layout.clone());
    let pointer_entry = find_entry(manifest, ArchiveSectionKind::RefPointerIndex)?;
    let pointer_bytes = read_section_body_tied(source, pointer_entry)?;
    let decoded_pointers = decode_pointer_index_entries_for_resolver(&pointer_bytes)?;
    if decoded_pointers.damaged {
        return Err(PrikkError::Integrity(
            "archive's resolved ref-pointer-index section decodes with interior damage -- \
             refusing the import"
                .to_string(),
        ));
    }
    // External review 023: the exporter's own live container is append-only, so a ref that was
    // advanced more than once carries one entry per advance here, not one per ref -- the same
    // superseded-entry shape `reduce_pointer_index_entries` already exists to fold away for the
    // real compactor (last entry per `ref_name_key` survives). Reused verbatim, not re-derived,
    // so a ref is planned once, from its own latest entry (RFC 155 §9.6, amended 2026-10-12).
    for entry in reduce_pointer_index_entries(decoded_pointers.entries) {
        let plan_time_local_ref_state =
            match local_ref_store.read_current_ref_state_id(&entry.ref_name)? {
                Some(id) => PlanTimeRefState::Present(id),
                None => PlanTimeRefState::Absent,
            };
        landings.push(PlannedRefLanding {
            origin: LandingOrigin::Local,
            destination: format!("remotes/{}", entry.ref_name),
            ref_state_id: entry.ref_state_id,
            ref_name: entry.ref_name,
            plan_time_local_ref_state,
        });
    }

    let received_entry = find_entry(manifest, ArchiveSectionKind::ReceivedIndex)?;
    let received_bytes = read_section_body_tied(source, received_entry)?;
    let decoded_received = decode_received_index_entries_for_resolver(&received_bytes)?;
    if decoded_received.damaged {
        return Err(PrikkError::Integrity(
            "archive's resolved received-index section decodes with interior damage -- refusing \
             the import"
                .to_string(),
        ));
    }
    // Same reasoning as the pointer index, just above: one entry per ref, from its own latest.
    for entry in reduce_received_index_entries(decoded_received.entries) {
        // RFC 155 Part I-B (review `rfc155-impl-IA-review-v1`, finding A3): a received-index
        // entry's own `ref_name` is already `remotes/`-shaped (`received.rs`'s own
        // `ReceivedPointer` doc: "Local logical name, always `remotes/<origin ref name>`") --
        // landed verbatim, under its own name, never wrapped in a second `remotes/` prefix the
        // way Part I-A's own first cut did.
        landings.push(PlannedRefLanding {
            origin: LandingOrigin::Received,
            destination: entry.ref_name.clone(),
            ref_state_id: entry.ref_state_id,
            ref_name: entry.ref_name,
            // 0.56.0 step W3c-5c: not applicable to a received landing (see
            // `PlannedRefLanding::plan_time_local_ref_state`'s own doc comment) -- never read
            // for one, so left `Unknown` rather than paying for a lookup nothing will ever use.
            plan_time_local_ref_state: PlanTimeRefState::Unknown,
        });
    }
    Ok(landings)
}

fn relative_string(layout: &RepositoryLayout, path: &Path) -> Result<String> {
    Ok(layout
        .repository_relative(path)?
        .to_string_lossy()
        .replace('\\', "/"))
}

fn compute_container_starting_lengths(
    layout: &RepositoryLayout,
) -> Result<Vec<JournaledContainer>> {
    let mut containers = Vec::new();
    for object_type in persisted_object_types() {
        let path = layout.container_slot_path(object_type, ContainerSlot::A);
        containers.push(JournaledContainer {
            label: format!("{object_type} container"),
            relative_path: relative_string(layout, &path)?,
            starting_length: super::stat_len(&path)?,
            kind: JournaledContainerKind::ObjectStore,
        });
    }
    // `LockableContainer::ObjectStore` is every object container *and* the single shared
    // `index.container` beside them, taken together as one resource (`layout.rs`'s own doc note).
    // A write through the ordinary path appends to both; cancel must cut both back, or the index
    // keeps naming an object whose own container bytes were just truncated away.
    let index_path = layout.container_index_path();
    containers.push(JournaledContainer {
        label: "object index".to_string(),
        relative_path: relative_string(layout, &index_path)?,
        starting_length: super::stat_len(&index_path)?,
        kind: JournaledContainerKind::ObjectStore,
    });
    let ref_log_path = layout.ref_log_container_slot_path(ContainerSlot::A);
    containers.push(JournaledContainer {
        label: "ref log".to_string(),
        relative_path: relative_string(layout, &ref_log_path)?,
        starting_length: super::stat_len(&ref_log_path)?,
        kind: JournaledContainerKind::RefLog,
    });
    let (pointer_path, _) = super::resolve_pointer_index_source(layout)?;
    containers.push(JournaledContainer {
        label: "ref pointer index".to_string(),
        relative_path: relative_string(layout, &pointer_path)?,
        starting_length: super::stat_len(&pointer_path)?,
        kind: JournaledContainerKind::RefPointerIndex,
    });
    let (received_path, _) = super::resolve_received_index_source(layout)?;
    containers.push(JournaledContainer {
        label: "received index".to_string(),
        relative_path: relative_string(layout, &received_path)?,
        starting_length: super::stat_len(&received_path)?,
        kind: JournaledContainerKind::ReceivedIndex,
    });
    // RFC 155 Part I-A2 (review finding IA2): journaled too, now that §9.5 is corrected to list
    // it. The file may not exist yet on a repository that has never authored anything --
    // `stat_len` already reads that as length 0, matching `ensure_author_key_container_exists`'s
    // own lazy-create-on-first-write behavior, so a cancel's truncate-back-to-0 is exactly right
    // either way.
    // RFC 155 Part I-A2 (review finding IA2): journaled too, now that §9.5 is corrected to list
    // it. The file may not exist yet on a repository that has never authored anything --
    // `stat_len` already reads that as length 0, matching `ensure_author_key_container_exists`'s
    // own lazy-create-on-first-write behavior, so a cancel's truncate-back-to-0 is exactly right
    // either way.
    let author_key_path = layout.author_key_container_path();
    containers.push(JournaledContainer {
        label: "author key container".to_string(),
        relative_path: relative_string(layout, &author_key_path)?,
        starting_length: super::stat_len(&author_key_path)?,
        kind: JournaledContainerKind::AuthorKey,
    });
    Ok(containers)
}

fn encode_journal(journal: &ImportJournal) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    body.extend_from_slice(JOURNAL_MAGIC);
    body.extend_from_slice(&JOURNAL_VERSION.to_be_bytes());
    body.extend_from_slice(&journal.archive_identity);
    let container_count = u16::try_from(journal.containers.len()).map_err(|_| {
        PrikkError::Integrity("import journal container count overflow".to_string())
    })?;
    body.extend_from_slice(&container_count.to_be_bytes());
    for container in &journal.containers {
        push_string(&mut body, &container.label)?;
        push_string(&mut body, &container.relative_path)?;
        body.extend_from_slice(&container.starting_length.to_be_bytes());
        body.push(container.kind.to_wire());
    }
    let landing_count = u32::try_from(journal.landing.len())
        .map_err(|_| PrikkError::Integrity("import journal landing count overflow".to_string()))?;
    body.extend_from_slice(&landing_count.to_be_bytes());
    for landing in &journal.landing {
        body.push(landing.origin.to_wire());
        push_string(&mut body, &landing.ref_name)?;
        body.extend_from_slice(landing.ref_state_id.as_bytes());
        push_string(&mut body, &landing.destination)?;
        // 0.56.0 step W3c-5c: the version-2 shape's own 5th field -- a presence byte, then the
        // id's own 32 bytes only when present. `PlanTimeRefState::Unknown` (a received entry;
        // see its own doc comment: never read back) writes the same as `Absent` -- harmless,
        // since nothing ever reads this field for one.
        match landing.plan_time_local_ref_state {
            PlanTimeRefState::Present(id) => {
                body.push(1);
                body.extend_from_slice(id.as_bytes());
            }
            PlanTimeRefState::Absent | PlanTimeRefState::Unknown => {
                body.push(0);
            }
        }
    }
    // Version 3: the paths already in the worktree. An absent list (a journal an older prikk wrote, re-encoded) is written as none.
    let present = journal.present_before.as_deref().unwrap_or(&[]);
    let present_count = u32::try_from(present.len())
        .map_err(|_| PrikkError::Integrity("import journal path count overflow".to_string()))?;
    body.extend_from_slice(&present_count.to_be_bytes());
    for path in present {
        push_string(&mut body, path)?;
    }
    let checksum = prikk_hash::sha256(&body);
    body.extend_from_slice(&checksum);
    Ok(body)
}

fn push_string(body: &mut Vec<u8>, value: &str) -> Result<()> {
    let bytes = value.as_bytes();
    let len = u16::try_from(bytes.len())
        .map_err(|_| PrikkError::Integrity("import journal string too long".to_string()))?;
    body.extend_from_slice(&len.to_be_bytes());
    body.extend_from_slice(bytes);
    Ok(())
}

struct ByteReader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> ByteReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self
            .offset
            .checked_add(len)
            .ok_or_else(|| PrikkError::Integrity("import journal offset overflow".to_string()))?;
        let slice = self
            .bytes
            .get(self.offset..end)
            .ok_or_else(|| PrikkError::Integrity("import journal is truncated".to_string()))?;
        self.offset = end;
        Ok(slice)
    }

    fn take_u8(&mut self) -> Result<u8> {
        self.take(1)?
            .first()
            .copied()
            .ok_or_else(|| PrikkError::Integrity("import journal is truncated".to_string()))
    }

    fn take_u16(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes(
            self.take(2)?.try_into().unwrap_or([0u8; 2]),
        ))
    }

    fn take_u32(&mut self) -> Result<u32> {
        Ok(u32::from_be_bytes(
            self.take(4)?.try_into().unwrap_or([0u8; 4]),
        ))
    }

    fn take_u64(&mut self) -> Result<u64> {
        Ok(u64::from_be_bytes(
            self.take(8)?.try_into().unwrap_or([0u8; 8]),
        ))
    }

    fn take_string(&mut self) -> Result<String> {
        let len = usize::from(self.take_u16()?);
        if len > MAX_JOURNAL_STRING_BYTES {
            return Err(PrikkError::ObjectOverBound {
                declared_bytes: len as u64,
                bound_bytes: MAX_JOURNAL_STRING_BYTES as u64,
            });
        }
        let bytes = self.take(len)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| {
            PrikkError::Integrity("import journal string is not valid UTF-8".to_string())
        })
    }
}

fn decode_journal(bytes: &[u8]) -> Result<ImportJournal> {
    if bytes.len() < 8 + 2 + 32 + 2 + 32 {
        return Err(PrikkError::Integrity(
            "import journal is too short to contain its own header and checksum".to_string(),
        ));
    }
    let checksum_offset = bytes.len() - 32;
    let (Some(body), Some(declared_checksum)) =
        (bytes.get(..checksum_offset), bytes.get(checksum_offset..))
    else {
        return Err(PrikkError::Integrity(
            "import journal checksum offset overflow".to_string(),
        ));
    };
    let actual_checksum = prikk_hash::sha256(body);
    if actual_checksum != declared_checksum {
        return Err(PrikkError::Integrity(
            "import journal failed its own checksum -- refusing to trust it; preserve the \
             repository and inspect it"
                .to_string(),
        ));
    }

    let mut reader = ByteReader::new(body);
    let magic = reader.take(8)?;
    if magic != JOURNAL_MAGIC {
        return Err(PrikkError::Integrity(
            "import journal has the wrong magic".to_string(),
        ));
    }
    let version = reader.take_u16()?;
    // 0.56.0 step W3c-5c: version 1 (no `plan_time_local_ref_state` field) and version 2 (this
    // build's own, current shape) both decode -- an in-progress import's journal, written by an
    // older binary before this round, must still resume across the upgrade (`JOURNAL_VERSION`'s
    // own doc comment), not refuse outright. Anything else still refuses, unchanged.
    if version > JOURNAL_VERSION {
        return Err(PrikkError::Integrity(format!(
            "import journal version {version} was written by a newer prikk; finish or cancel it with that prikk, or upgrade"
        )));
    }
    if version != JOURNAL_VERSION_1_WITHOUT_PLAN_TIME_REF_STATE
        && version != JOURNAL_VERSION_2_WITHOUT_PRESENT_BEFORE
        && version != JOURNAL_VERSION
    {
        return Err(PrikkError::Integrity(format!(
            "import journal version {version} is not one this build knows how to read"
        )));
    }
    let archive_identity: [u8; 32] = reader.take(32)?.try_into().unwrap_or([0u8; 32]);
    let container_count = usize::from(reader.take_u16()?);
    if container_count > MAX_JOURNAL_CONTAINER_COUNT {
        return Err(PrikkError::ObjectOverBound {
            declared_bytes: container_count as u64,
            bound_bytes: MAX_JOURNAL_CONTAINER_COUNT as u64,
        });
    }
    let mut containers = Vec::with_capacity(container_count);
    for _ in 0..container_count {
        let label = reader.take_string()?;
        let relative_path = reader.take_string()?;
        let starting_length = reader.take_u64()?;
        let kind = JournaledContainerKind::from_wire(reader.take_u8()?)?;
        containers.push(JournaledContainer {
            label,
            relative_path,
            starting_length,
            kind,
        });
    }
    let landing_count = reader.take_u32()? as usize;
    if landing_count > MAX_JOURNAL_LANDING_COUNT {
        return Err(PrikkError::ObjectOverBound {
            declared_bytes: landing_count as u64,
            bound_bytes: MAX_JOURNAL_LANDING_COUNT as u64,
        });
    }
    let mut landing = Vec::with_capacity(landing_count);
    for _ in 0..landing_count {
        let origin = LandingOrigin::from_wire(reader.take_u8()?)?;
        let ref_name = reader.take_string()?;
        let ref_state_id_bytes: [u8; 32] = reader.take(32)?.try_into().unwrap_or([0u8; 32]);
        let destination = reader.take_string()?;
        // 0.56.0 step W3c-5c: a version-1 journal has no 5th field at all -- "Unknown is never
        // treated as proof" (the review's own ruling) is what that absence means, not "absent at
        // plan time" (`PlanTimeRefState::Absent`, a positive assertion only a current encoder
        // ever writes). A version-2 journal's own presence byte decides between the other two
        // states.
        let plan_time_local_ref_state = if version == JOURNAL_VERSION_1_WITHOUT_PLAN_TIME_REF_STATE
        {
            PlanTimeRefState::Unknown
        } else {
            match reader.take_u8()? {
                0 => PlanTimeRefState::Absent,
                1 => {
                    let id_bytes: [u8; 32] = reader.take(32)?.try_into().unwrap_or([0u8; 32]);
                    PlanTimeRefState::Present(ObjectId::from_bytes(id_bytes))
                }
                other => {
                    return Err(PrikkError::Integrity(format!(
                        "import journal names an unknown plan-time ref state tag {other}"
                    )));
                }
            }
        };
        landing.push(PlannedRefLanding {
            origin,
            ref_name,
            ref_state_id: ObjectId::from_bytes(ref_state_id_bytes),
            destination,
            plan_time_local_ref_state,
        });
    }
    let present_before = if version == JOURNAL_VERSION {
        let count = reader.take_u32()? as usize;
        if count > MAX_JOURNAL_LANDING_COUNT {
            return Err(PrikkError::ObjectOverBound {
                declared_bytes: count as u64,
                bound_bytes: MAX_JOURNAL_LANDING_COUNT as u64,
            });
        }
        let mut paths = Vec::new();
        for _ in 0..count {
            paths.push(reader.take_string()?);
        }
        Some(paths)
    } else {
        None
    };
    Ok(ImportJournal {
        archive_identity,
        containers,
        landing,
        present_before,
    })
}

/// What the journal file holds (0.70.0 Series 4d-fix §4).
enum JournalState {
    /// Absent or empty: no import in progress.
    None,
    /// A journal that decodes.
    Readable(ImportJournal),
    /// Not empty, and it does not read (too short, its checksum, its magic): the bytes and what is wrong. **Not** a journal of a newer version, which decodes as far as its version
    /// and is refused by name (`decode_journal`).
    Unreadable {
        bytes: Vec<u8>,
        why: crate::foundation::import_journal_marker::Unreadable,
    },
}

fn read_journal_state(layout: &RepositoryLayout) -> Result<JournalState> {
    let root = layout.repository_mutation_root();
    let relative = layout.repository_relative(&layout.import_journal_path())?;
    let Some(bytes) = read_file_if_exists(root, &relative)? else {
        return Ok(JournalState::None);
    };
    if bytes.is_empty() {
        // The commit point and cancel both empty the journal, keeping its name (RFC 168 §6) --
        // an empty file reads identically to "no import in progress".
        return Ok(JournalState::None);
    }
    if let Some(why) = crate::foundation::import_journal_marker::unreadable(&bytes) {
        return Ok(JournalState::Unreadable { bytes, why });
    }
    Ok(JournalState::Readable(decode_journal(&bytes)?))
}

/// The journal, or `None` where there is none. **A journal that does not read is refused in the one sentence every place that speaks of it says** (the writers' refusal, `doctor`, the
/// cancel): what it is, and `prikk doctor --cancel-import <id>`, which saves its bytes and empties it (0.70.0 Series 4d-fix §4).
fn read_journal(layout: &RepositoryLayout) -> Result<Option<ImportJournal>> {
    match read_journal_state(layout)? {
        JournalState::None => Ok(None),
        JournalState::Readable(journal) => Ok(Some(journal)),
        JournalState::Unreadable { bytes, why } => Err(PrikkError::lock_conflict(
            crate::foundation::import_journal_marker::unreadable_sentence(
                &crate::foundation::import_journal_marker::unreadable_id(&bytes),
                why,
            ),
        )),
    }
}

/// **The journal is written into the file `init` made** (0.70.0 Series 4d), never into a new name: Windows cannot make a new name durable, and the remove-and-create this was
/// (every import removed the empty file the last one left, then created another) made **every** import depend on one, not only the first.
///
/// - **Append, not overwrite** (both are *Held* on Windows, `platform-support.md`): the file is empty here (checked below, under the locks), so the two write the same bytes. A file that
///   were not empty would, under an overwrite, have a prefix replaced and a tail left, **a journal of two imports mixed**; under an append it gets bytes after a journal that
///   still fails its own checksum, and the begun import's own bytes are never written over.
/// - **A second import starting at the same time is refused by the locks**, held from before the journal is read again to the commit point (`import_archive`), and this check
///   keeps what `create_new` refused: a journal that is not empty here is another import's (or one that crashed), said as it was.
/// - **A repository an older prikk made without the file** has it created empty by the first write command (`ensure_write_state`, run when the import took the active lock);
///   called again here, which does nothing where it exists, so an absent file never reaches the append.
fn write_journal(layout: &RepositoryLayout, journal: &ImportJournal) -> Result<()> {
    let root = layout.repository_mutation_root();
    layout.ensure_write_state()?;
    let relative = layout.repository_relative(&layout.import_journal_path())?;
    let bytes = encode_journal(journal)?;
    if read_file_range_if_exists(root, &relative, 0, 1)?.is_some_and(|held| !held.is_empty()) {
        return Err(PrikkError::lock_conflict(
            "an import journal already exists -- a concurrent import is starting, or one \
             crashed between creating it and this check; run `prikk doctor` to see which"
                .to_string(),
        ));
    }
    // **A write that fails puts the file back** (0.70.0 Series 4d-fix 4.1): the file was empty here and nothing else of the import is written yet, with the locks held, so emptying it is
    // exact. A full disk or a quota that cut the append short leaves *no import began*, and the same import works once there is room. If emptying fails too, the first error is the one
    // returned: the file then holds a prefix, and `doctor --cancel-import` is the way out (`cancel_import`, an unreadable journal).
    append_file_required(root, &relative, &bytes).inspect_err(|_| {
        let _ = truncate_existing_file_required(root, &relative, 0);
    })
}

fn empty_journal(layout: &RepositoryLayout) -> Result<()> {
    let root = layout.repository_mutation_root();
    let relative = layout.repository_relative(&layout.import_journal_path())?;
    truncate_existing_file_required(root, &relative, 0)
}

/// `prikk doctor --cancel-import <id> [--plan-only]` (§9.5): for every container the journal
/// names, save the bytes past its journaled starting length (one RFC 168 recovery run, before any
/// truncate), truncate back, then empty the journal. Refuses if no journal is present, or if `id`
/// does not match the one present (naming the real id) -- the same "named, not guessed" discipline
/// `--recovery-restore <id>` already uses.
pub fn cancel_import(
    layout: &RepositoryLayout,
    id: &str,
    plan_only: bool,
) -> Result<CancelImportReport> {
    let journal = match read_journal_state(layout)? {
        JournalState::None => {
            return Err(PrikkError::Integrity(
                "no archive import journal is present -- nothing to cancel".to_string(),
            ));
        }
        // 0.70.0 Series 4d-fix 4.2: a journal that does not read is cancelled by its own id, which saves its bytes and empties it.
        JournalState::Unreadable { .. } => return cancel_unreadable_journal(layout, id, plan_only),
        JournalState::Readable(journal) => journal,
    };
    let real_id = journal_short_id(&journal.archive_identity);
    if id != real_id {
        return Err(PrikkError::Integrity(format!(
            "no import with id {id} is present; the one present has id {real_id}"
        )));
    }

    // The ref-side container locks, held for the whole cancel run -- **not** `ObjectStore`, taken
    // instead per object-type container just below (see `import_archive`'s own doc note on why
    // holding it continuously would conflict with `write_object`'s own per-append acquisition;
    // cancel does not call `write_object`, but holding it here for the whole run is still
    // needlessly wide when a scoped acquisition per cut is just as correct and cheap).
    let _container_locks = acquire_container_locks_allowing_import_journal(
        layout,
        &[
            LockableContainer::RefPointerIndex,
            LockableContainer::RefLog,
            LockableContainer::ReceivedIndex,
        ],
    )?;
    let _active_lock = ActiveLock::acquire_for_write_allowing_import_journal(
        layout,
        crate::foundation::layout::DEFAULT_ACTIVE_NAME,
    )?;

    // 0.69.0 Series 2: what is the import's in the worktree, read before anything is cut (the objects it needs are still there).
    let worktree_plan = worktree_cut::plan(layout, &journal)?;
    let mut worktree = worktree_plan.report().clone();
    let run = if plan_only {
        None
    } else {
        Some(crate::recovery_log::begin_run())
    };
    if !plan_only {
        // The files first, while the objects are there; then the worktree's record put back and the marker cleared, so nothing after this reads an
        // object (a rerun after a kill finds the worktree settled, and the store may be half cut). Every writer refuses while the journal is present,
        // so no `commit` runs in between.
        worktree.temporaries_removed = worktree_plan.remove_files(layout)?;
        worktree.marker_cleared = worktree_plan.finish(layout)?;
    }
    let root = layout.repository_mutation_root();
    let mut steps = Vec::with_capacity(journal.containers.len());
    for container in &journal.containers {
        // Only `ObjectStore` needs its own lock acquired here: the other three
        // `LockableContainer` kinds are already held continuously, above, for this whole cancel
        // run, and re-acquiring an already-held lock would conflict with itself. `AuthorKey` has
        // no `LockableContainer` at all (see `JournaledContainerKind`'s own doc note) -- it is
        // protected solely by the `_active_lock` already held above, the same way
        // `record_author_key_material` always was.
        let _object_store_lock = if container.kind == JournaledContainerKind::ObjectStore {
            Some(acquire_container_locks_allowing_import_journal(
                layout,
                &[LockableContainer::ObjectStore],
            )?)
        } else {
            None
        };
        let relative = Path::new(&container.relative_path);
        // RFC 160 §3.1's whole-read guard: an object container or the ref log container is
        // store-growing, and this cancel's own save-before-truncate genuinely needs the whole
        // file (the saved copy is the way back) -- see `whole_read_guard::SCOPES`'s own
        // `archive-import-cancel-save` row, the same reasoning `pointer-index-rebuild-recovery-
        // save` already has for the pointer index.
        #[cfg(test)]
        let _whole_read_scope =
            crate::foundation::fsutil::whole_read_guard::declare("archive-import-cancel-save");
        let Some(bytes) = read_file_if_exists(root, relative)? else {
            steps.push(CancelImportStep {
                label: container.label.clone(),
                cut_bytes: 0,
                recovery: None,
            });
            continue;
        };
        let current_len = bytes.len() as u64;
        if current_len <= container.starting_length {
            steps.push(CancelImportStep {
                label: container.label.clone(),
                cut_bytes: 0,
                recovery: None,
            });
            continue;
        }
        let cut_bytes = current_len - container.starting_length;
        if plan_only {
            steps.push(CancelImportStep {
                label: container.label.clone(),
                cut_bytes,
                recovery: None,
            });
            continue;
        }
        let entry = crate::recovery_log::entry_for(
            layout,
            &container.relative_path,
            &bytes,
            container.starting_length,
            "cancel-import",
        )?;
        let recovery = crate::recovery_log::append(root, &entry)?;
        truncate_existing_file_required(root, relative, container.starting_length)?;
        steps.push(CancelImportStep {
            label: container.label.clone(),
            cut_bytes,
            recovery: Some(recovery),
        });
    }
    drop(run);

    let stale_temporaries_removed;
    if !plan_only {
        // The derived lifecycle cache removed, and the journal emptied last: a kill before it leaves the journal, and the same cancel finishes.
        worktree_cut::remove_lifecycle_cache(layout)?;
        // 0.69.0 Series 3 Part B ruling 1: the temporaries of a killed cache write under `.prikk`, whose writer is judged gone, go with the cut (a resume removes
        // them too); one whose writer cannot be judged, or is running, is kept. Before the journal is emptied, so a kill leaves the same cancel to finish.
        stale_temporaries_removed = temporaries_of_gone_writers(layout, false)?;
        empty_journal(layout)?;
    } else {
        stale_temporaries_removed = temporaries_of_gone_writers(layout, true)?;
    }

    Ok(CancelImportReport {
        id: real_id,
        plan_only,
        steps,
        worktree,
        stale_temporaries_removed,
        unreadable_journal: None,
    })
}

/// **`--cancel-import <id>` of a journal that does not read** (0.70.0 Series 4d-fix 4.2): too short, its checksum, its magic. Its id is the first 16 hex characters of the SHA-256 of its
/// bytes ([`crate::foundation::import_journal_marker::unreadable_id`]), the one every sentence names. Under the locks a cancel takes (the journal is read again under them), it saves the journal's
/// bytes to the recovery log (one run) and empties it, and **touches nothing else**: no container is cut, no ref unpublished, no file removed, because nothing says what the import wrote.
/// `--plan-only` reports the same and writes nothing. A journal of a **newer version** is not this (`read_journal_state` refuses it by name).
fn cancel_unreadable_journal(
    layout: &RepositoryLayout,
    id: &str,
    plan_only: bool,
) -> Result<CancelImportReport> {
    use crate::foundation::import_journal_marker::{unreadable, unreadable_id};
    let root = layout.repository_mutation_root();
    let relative = layout.repository_relative(&layout.import_journal_path())?;
    let read = || -> Result<Option<(Vec<u8>, crate::foundation::import_journal_marker::Unreadable)>> {
        match read_file_if_exists(root, &relative)? {
            Some(bytes) if !bytes.is_empty() => Ok(unreadable(&bytes).map(|why| (bytes, why))),
            _ => Ok(None),
        }
    };
    let changed = || {
        PrikkError::lock_conflict(
            "the import journal changed while this cancel was starting (another `prikk doctor --cancel-import`, or an import, ran beside it); this run wrote nothing: look at \
             `prikk doctor` and run it again"
                .to_string(),
        )
    };
    let Some((bytes, _)) = read()? else {
        return Err(changed());
    };
    let real_id = unreadable_id(&bytes);
    if id != real_id {
        return Err(PrikkError::Integrity(format!(
            "no import with id {id} is present; the one present has id {real_id}"
        )));
    }
    let _container_locks = acquire_container_locks_allowing_import_journal(
        layout,
        &[
            LockableContainer::RefPointerIndex,
            LockableContainer::RefLog,
            LockableContainer::ReceivedIndex,
        ],
    )?;
    let _active_lock = ActiveLock::acquire_for_write_allowing_import_journal(
        layout,
        crate::foundation::layout::DEFAULT_ACTIVE_NAME,
    )?;
    // Under the locks, the journal is the one the id named, or this run stops.
    let Some((bytes, why)) = read()? else {
        return Err(changed());
    };
    if unreadable_id(&bytes) != real_id {
        return Err(changed());
    }
    let recovery = if plan_only {
        None
    } else {
        let run = crate::recovery_log::begin_run();
        let entry = crate::recovery_log::entry_for(
            layout,
            &relative_string(layout, &layout.import_journal_path())?,
            &bytes,
            0,
            "cancel-import",
        )?;
        let saved = crate::recovery_log::append(root, &entry)?;
        drop(run);
        // Emptied last: a kill before it leaves the journal, and the same cancel saves it again and finishes.
        empty_journal(layout)?;
        Some(saved)
    };
    Ok(CancelImportReport {
        id: real_id,
        plan_only,
        steps: vec![CancelImportStep {
            label: "import journal (unreadable)".to_string(),
            cut_bytes: bytes.len() as u64,
            recovery,
        }],
        worktree: CancelWorktreeReport::default(),
        stale_temporaries_removed: 0,
        unreadable_journal: Some(why.describe().to_string()),
    })
}

/// One container's own cancel outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CancelImportStep {
    /// The container's own stable label (matches `ArchiveImportReport`'s own labeling, and the
    /// journal's own).
    pub label: String,
    /// Bytes this step cut (or would cut, under `--plan-only`). `0` when the container was never
    /// appended to.
    pub cut_bytes: u64,
    /// The recovery-log entry this step wrote, before truncating -- `None` under `--plan-only`, or
    /// when there was nothing to cut.
    pub recovery: Option<crate::recovery_log::RecoveryRef>,
}

/// `prikk doctor --cancel-import`'s own report.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CancelImportReport {
    /// The import's own id, as confirmed against the journal.
    pub id: String,
    /// Whether this was a preview (`--plan-only`): every step above describes what cancel would
    /// do, but wrote nothing.
    pub plan_only: bool,
    /// One outcome per journaled container, in the journal's own order.
    pub steps: Vec<CancelImportStep>,
    /// 0.69.0 Series 2: the refs the cut unpublished and what it did to the worktree (files removed and kept, the marker).
    pub worktree: CancelWorktreeReport,
    /// 0.69.0 Series 3 Part B: the temporaries under `.prikk` a killed cache write left, whose writer is judged gone, removed (or, under `--plan-only`, that would be).
    pub stale_temporaries_removed: usize,
    /// 0.70.0 Series 4d-fix 4.2: `Some(why)` when the journal did not read (too short, its checksum, its magic) and this cancel saved its bytes to the recovery log and emptied it,
    /// removing nothing else: `steps` then holds the one step, the journal's own bytes. `None` for a journal that read.
    pub unreadable_journal: Option<String>,
}

#[cfg(test)]
thread_local! {
    static STOP_AFTER_JOURNAL_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static STOP_BEFORE_SELF_CUT_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static REFUSE_AFTER_STAGE_2_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static STOP_AFTER_STAGE_1_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static STOP_AFTER_STAGE_2_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static KILL_MID_OBJECTS_AFTER_N_FOR_TEST: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    static FAIL_MID_OBJECTS_AFTER_N_FOR_TEST: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    static RUN_AFTER_FIRST_OBJECT_WRITE_FOR_TEST: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
    static RUN_BEFORE_STAGE_3_FOR_TEST: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
    static DISABLE_LANDING_COLLISION_RULE_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    // 0.56.0 step W3c-5: the case table's own new row -- a kill between the current-branch
    // adoption's own publish and its materialize call.
    static STOP_AFTER_CURRENT_BRANCH_PUBLISH_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    // 0.56.0 step W3c-5b (defect 2): the case table's own new row -- a kill right after a
    // non-current-branch `--adopt` landing's own publish loop.
    static STOP_AFTER_NON_CURRENT_BRANCH_ADOPT_PUBLISH_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test seam, unreachable from production: the next call to [`import_archive`] on this thread
/// lands every planned ref unconditionally, in plan order, with no collision check -- reproducing
/// the exact external-review-023 bug (RFC 155 §9.6, amended 2026-10-12) for the control this
/// part's own test requires. Consumed (reset to `false`) by that one call.
#[cfg(test)]
pub(crate) fn disable_landing_collision_rule_for_test() {
    DISABLE_LANDING_COLLISION_RULE_FOR_TEST.with(|cell| cell.set(true));
}

/// Test seam, unreachable from production: the next call to [`import_archive`] on this thread refuses (a `Precondition`, not a kill) right after
/// stage 2's last write, so the self-cut has stage 1's objects and stage 2's author keys to cut back.
#[cfg(test)]
pub(crate) fn refuse_after_stage_2_for_test() {
    REFUSE_AFTER_STAGE_2_FOR_TEST.with(|cell| cell.set(true));
}

/// Test seam, unreachable from production: the next refusal [`import_archive`] raises on this thread after its journal exists is not cut back, as if
/// the process had died before the cut ran (0.68.0 Series 1b's "a kill during the self-cut" row).
#[cfg(test)]
pub(crate) fn stop_before_self_cut_for_test() {
    STOP_BEFORE_SELF_CUT_FOR_TEST.with(|cell| cell.set(true));
}

/// Test seam, unreachable from production: the next call to [`import_archive`] on this thread
/// stops right after the journal's own first write (the case table's own "kill right after the
/// journal" row), leaving the journal present and every stage after it un-run.
#[cfg(test)]
pub(crate) fn stop_after_journal_for_test() {
    STOP_AFTER_JOURNAL_FOR_TEST.with(|cell| cell.set(true));
}

/// Test seam, unreachable from production: the next call to [`import_archive`] on this thread
/// stops right after stage 1's own last object write (the case table's own "kill after the
/// objects" row), leaving the journal present and stage 2/the commit point un-run.
#[cfg(test)]
pub(crate) fn stop_after_stage_1_for_test() {
    STOP_AFTER_STAGE_1_FOR_TEST.with(|cell| cell.set(true));
}

/// Test seam, unreachable from production: the next call to [`import_archive`] on this thread
/// stops right after stage 2's own last write (every carried author key recorded), before the
/// commit point -- needed to exercise IA2's own fix (the author-key container is journaled and
/// cut back on cancel), which a kill before stage 2 runs cannot reach.
#[cfg(test)]
pub(crate) fn stop_after_stage_2_for_test() {
    STOP_AFTER_STAGE_2_FOR_TEST.with(|cell| cell.set(true));
}

/// Test seam, unreachable from production: the next call to [`import_archive`] on this thread
/// stops with a clean, named error right after its `n`th object write overall (counting across
/// every object type, in the order stage 1 processes them) -- the case table's own "kill
/// mid-objects" row, which (unlike [`stop_after_stage_1_for_test`]) fires strictly *before* stage
/// 1 finishes, not after.
#[cfg(test)]
pub(crate) fn kill_mid_objects_after_n_for_test(n: usize) {
    KILL_MID_OBJECTS_AFTER_N_FOR_TEST.with(|cell| cell.set(Some(n)));
}

/// As [`kill_mid_objects_after_n_for_test`], but the error is a real `std::io::Error` of kind
/// [`std::io::ErrorKind::StorageFull`] rather than a clean "simulated kill" -- the case table's
/// own "full disk" row, distinguishing "the process was killed" (a clean stop, nothing more to
/// learn from it) from "the write itself failed" (import must behave the same way either way, and
/// this is what proves it rather than assumes it).
#[cfg(test)]
pub(crate) fn fail_mid_objects_after_n_for_test(n: usize) {
    FAIL_MID_OBJECTS_AFTER_N_FOR_TEST.with(|cell| cell.set(Some(n)));
}

/// Test seam, unreachable from production: run `callback` once, right after stage 1's own first
/// object write -- while this import's own `ObjectStore` container lock is genuinely held, so a
/// callback that attempts a *second*, concurrent object append (through an ordinary, unrelated
/// `ObjectWriteSession`/`FileObjectStore` handle, never through this import's own) can observe
/// whether that append refuses. This is finding IA1(a)'s own test: `ObjectStore` held through
/// stage 1 is a structural guarantee only if a real concurrent append genuinely cannot land while
/// it holds.
#[cfg(test)]
pub(crate) fn run_after_first_object_write_for_test(callback: impl FnOnce() + 'static) {
    RUN_AFTER_FIRST_OBJECT_WRITE_FOR_TEST
        .with(|cell| *cell.borrow_mut() = Some(Box::new(callback)));
}

/// Test seam, unreachable from production: run `callback` once, right before stage 3's own first
/// landing -- while all four container locks are genuinely held, so a callback that attempts a
/// concurrent, ordinary `publish` (through an unrelated `RefStore` handle, never through this
/// import's own) can observe whether that publish refuses. This is finding IB1(a)'s own test.
#[cfg(test)]
pub(crate) fn run_before_stage_3_for_test(callback: impl FnOnce() + 'static) {
    RUN_BEFORE_STAGE_3_FOR_TEST.with(|cell| *cell.borrow_mut() = Some(Box::new(callback)));
}

/// Test seam, unreachable from production: the next call to [`import_archive`] on this thread
/// stops right after a `--adopt` landing onto `options.current_branch` finishes its own publish
/// loop, before [`materialize_after_publish`] ever runs -- the case table's own new row for 0.56.0
/// step W3c-5: a crash in the one window between this landing's own ref-pointer write and its
/// worktree materialization. Fires at most once (consumed on the one landing that matches
/// `options.current_branch`, if any); every other landing is unaffected.
#[cfg(test)]
pub(crate) fn stop_after_current_branch_publish_for_test() {
    STOP_AFTER_CURRENT_BRANCH_PUBLISH_FOR_TEST.with(|cell| cell.set(true));
}

/// Test seam, unreachable from production: the next call to [`import_archive`] on this thread
/// stops right after a `--adopt` landing's own publish loop finishes, for a landing that is
/// *not* `options.current_branch` -- 0.56.0 step W3c-5b (defect 2)'s own case-table row,
/// confirming the exact-match fix in `try_adopt_local_ref`'s own condition 1 is general, not
/// current-branch-specific. Fires at most once (consumed on the first landing whose own publish
/// loop reaches this point); every other landing is unaffected.
#[cfg(test)]
pub(crate) fn stop_after_non_current_branch_adopt_publish_for_test() {
    STOP_AFTER_NON_CURRENT_BRANCH_ADOPT_PUBLISH_FOR_TEST.with(|cell| cell.set(true));
}

/// RFC 155 Part I-B2, review finding IB2: the one seam reachable from a real, separately
/// compiled `prikk` process, gated by the `test-support` feature (never the shipped binary --
/// see this crate's own `Cargo.toml` doc note on `test-support`, and `prikk-cli`'s identical one)
/// rather than `#[cfg(test)]` (which only ever compiles into this crate's own unit-test binary).
///
/// A no-op unless `PRIKK_ARCHIVE_IMPORT_BLOCK_AFTER_N_FOR_TEST` is set to `total_objects_written`'s
/// own value -- read fresh on every call rather than cached once, since this is cheap (one env
/// lookup) and avoids any state this function would otherwise need to keep across calls. When it
/// matches: writes a marker file at the path named by `PRIKK_ARCHIVE_IMPORT_BLOCKED_MARKER_FOR_TEST`
/// (so the harness that spawned this process knows it is now genuinely blocked, not merely slow),
/// then blocks forever -- there is no unblock path, by design: the harness's own next step is a
/// real `SIGKILL`, and the whole point is to leave real lock files on disk the way an actual crash
/// would, which no `Err`-returning, `Drop`-respecting seam ever could.
#[cfg(feature = "test-support")]
fn block_after_n_objects_for_real_kill_test(total_objects_written: usize) {
    let Ok(block_after) = std::env::var("PRIKK_ARCHIVE_IMPORT_BLOCK_AFTER_N_FOR_TEST") else {
        return;
    };
    let Ok(block_after) = block_after.parse::<usize>() else {
        return;
    };
    if block_after != total_objects_written {
        return;
    }
    if let Ok(marker_path) = std::env::var("PRIKK_ARCHIVE_IMPORT_BLOCKED_MARKER_FOR_TEST") {
        let _ = std::fs::write(marker_path, b"blocked\n");
    }
    loop {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

/// Test-only: a SHA-256 of each container the journal would name (or does name, if one is
/// present), labeled, in `compute_container_starting_lengths`'s own order -- for asserting that a
/// cancel restores every journaled container to a state byte-identical to before the import ever
/// started (the case table's own "kill mid-objects"/"full disk" rows: a hash of every journaled
/// file before the import and after the cancel must match). Reads whatever bytes are on disk
/// *now*; a missing file hashes the same as an empty one, matching `stat_len`'s own "absent reads
/// as 0" convention used throughout this module.
///
/// Reads through plain `std::fs::read`, not the anchored, mutation-root-relative primitive --
/// deliberately outside RFC 160 §3.1's whole-read guard, which polices *production* whole reads
/// of a store-growing file (`whole_read_guard::SCOPES` is a ledger of production cost decisions,
/// each with its own RFC/ROADMAP reference). This function is `#[cfg(test)]`-only scaffolding, not
/// a production path, so it has no cost decision to declare there.
#[cfg(test)]
pub(crate) fn hash_journaled_containers_for_test(
    layout: &RepositoryLayout,
) -> Result<Vec<(String, [u8; 32])>> {
    let containers = compute_container_starting_lengths(layout)?;
    let mut hashes = Vec::with_capacity(containers.len());
    for container in &containers {
        let absolute = layout.prikk_dir().join(&container.relative_path);
        let bytes = std::fs::read(&absolute).unwrap_or_default();
        hashes.push((container.label.clone(), prikk_hash::sha256(&bytes)));
    }
    Ok(hashes)
}

#[cfg(test)]
mod tests;

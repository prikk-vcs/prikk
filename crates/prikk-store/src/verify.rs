//! Repository verification routines.
//!
//! Verification is read-only. It checks object identity, object-type placement, envelope decoding,
//! sealed block references, joint ref publication state, active WAL replay checksums, and retained
//! active-publication cleanup state. Mutation belongs to narrow doctor or signer-backed seal paths.
//!
//! **A check's own code being present does not establish that a defect actually reaches it.** Earlier
//! gates in this module's pipeline can intercept a malformed input before a specific, later check ever
//! sees it -- so a check existing, and even a fixture that constructs the shape that check is meant to
//! reject, are not proof the check is exercised. Two independent instances (DC-95 Stage 1 rounds 10 and
//! 11): `ref_publication::require_retained_evidence` reclassifies several `refs/verify.rs` codes before
//! they're returned, so a raw pointer/log-shape fixture can silently land on a different code than the
//! one under test; `crate::format::validate_read_schema`, called from `Wal::replay()` itself, already
//! rejects a malformed-shape signature under `RepositoryFormat::CurrentV6` before
//! `rollback_verify::verify_rollback_draft_wal_records` is ever reached, so the same defect is reachable
//! only under `RepositoryFormat::LegacyV1`. Building a fixture for a specific check in this module means
//! tracing its actual call path from `verify_repository`, not just constructing input shaped to match
//! the check's own condition.
//!
//! **Do not report a result derived from a step that may not have run.** The general form of a rule
//! found three times, from three directions, across DC-95 Stage 1 and Stage 2 (`stage-2-level-1-sweep-
//! ruling-v1.md` §4): a check's presence in the source is not proof a defect reaches it (above); an
//! empty accumulator is not "none found" if its producer did not run to completion; a partial count is
//! not "this many verified" if the stage computing it stopped partway through. All three are the same
//! error seen from different angles -- inferring a result from the absence of evidence when the
//! evidence-gathering step itself may not have happened. `require_retained_evidence`'s own `trust_is_
//! valid` (see [`VerificationStage::PublicationReclassification`] below) is the concrete instance the
//! second form was caught in: `trust_verifier.issues.is_empty()` alone reads `true` when the `Objects`
//! stage failed before checking a single Block or RefState, which is not the same fact as "every
//! relevant object was checked and found trustworthy." It is `issues.is_empty() && objects_evaluated`
//! for exactly this reason. The third form is why `RepositoryVerification`'s per-stage counts
//! (`checked_objects` and its siblings) are `Option<usize>`, `None` rather than a partial number, when
//! their producing stage did not evaluate to completion -- a partial count is a completeness claim in
//! miniature, and `verify_objects`'s own topological pass over the whole object store means a partial
//! per-type count says nothing about whether the objects it did see are individually sound.
//!
//! # DC-95 Stage 2, Level 1: scope containment
//!
//! `verify_repository`'s pipeline is organized into the stages named by [`VerificationStage::ALL`],
//! each a `?`-propagating call in the pre-Stage-2 source. Stage 1 (above) proved which checks
//! inside those stages are load-
//! bearing; Stage 2 Level 1 changed what happens when one fails. **Before:** the first hard error
//! anywhere aborted `verify_repository` entirely -- every later stage silently never ran, and
//! `print_verify_report` never printed anything but the one error string. **After:** each stage's own
//! `?` is caught at the boundary and recorded as a [`StageOutcome`] rather than propagated; the
//! pipeline continues to the remaining stages regardless. A `Failed` stage's own error becomes its
//! `StageOutcome`'s message; a stage that could not run because a real dependency ([`StageStatus::
//! NotEvaluated`], naming that dependency) is blocking on the same footing -- an incomplete
//! verification is not a passing one, so `RepositoryVerification::has_stage_failure` covers both, plus
//! a third state, [`StageStatus::Halted`], for `--stop-on-first-error`: a stage that was never attempted
//! because an *unrelated* earlier stage's failure already stopped the walk. `Halted` is kept distinct
//! from `NotEvaluated` because `blocked_by` is a dependency-graph claim -- reporting `NotEvaluated {
//! blocked_by: Objects }` for `LifecycleCache`, which does not depend on `Objects` at all, would assert
//! an edge that does not exist (implementation review v1 §4). The distinction only matters under
//! `--stop-on-first-error`; in the default full-accumulation walk, every `NotEvaluated` names a real
//! dependency and `Halted` never appears.
//!
//! **The Stage 1 classification table below is unchanged by this**: which checks are load-bearing,
//! downstream-redundant, excluded, or unreachable is a fact about the checks themselves, not about how
//! their failures propagate out of `verify_repository`. What changed is the shape a reader (or
//! `doctor_repository`, or `prikk verify`'s own exit-code chain) sees a failing check through: a
//! `StageOutcome` against the owning stage, not a bare `Result::Err` from the whole function. Checks
//! were not rewritten, moved, or deleted to get here -- only the top-level boundaries around them
//! ([`VerificationStage::ALL`]).
//!
//! # RFC 103: format-1 retirement, and its effect on the table below
//!
//! `RepositoryFormat::LegacyV1` is deleted; a format-1 repository is now rejected at
//! `RepositoryLayout::open`, before `verify_repository` (or anything else) can run against it. Three
//! rows in the table below changed status as a direct consequence, all still classified, none left to
//! drift: `LEGACY-LOG-LEADS` and `LEGACY-TIMESTAMP` (both format-1-gated branches that can now never
//! execute, since the format they branched on no longer exists) are deleted outright rather than kept
//! as unreachable, since deleting the dead branch was possible and cheaper than documenting it;
//! rollback AUTHOR signature wrong-length moves from load-bearing to unreachable, since round 11 had
//! already established format-1 as its only reachable path (`rollback_verify.rs` carries the argument
//! at the check site, per round 6's ruling on unreachable checks). `legacy_state_roots_unverifiable`
//! (a precondition fact, not a table row) is deleted with it. The three-row figure matches RFC 103's
//! own accounting, corrected once during that RFC's own prerequisite investigation:
//! `LEGACY-TIMESTAMP`'s status change was found only by re-reading this table, not carried in the
//! RFC's original draft.
//!
//! # RFC 102 Stage 2: isolate-and-continue reading, and its effect on the table below
//!
//! A mid-stream checksum mismatch in the active WAL or a ref log no longer aborts the whole read: the
//! frame at that offset is recorded as a failed item (`wal::WalRecordOutcome` /
//! `refs::log::RefLogRecordOutcome`) and a byte-wise resync finds the next candidate frame, so every
//! sound record after the damaged one is still read (RFC 102 §3, `wal.rs`'s `decode_records` and
//! `refs/log.rs`'s `decode_log_records`). **The two rows this changes stay Load-bearing** -- disabling
//! either check still lets a defective repository pass with no trace, exactly the property this table
//! tracks -- but the failure they produce is now item-level (`RepositoryVerification::has_item_failure`,
//! via the new `wal_record_outcomes` field), not a `WalReplay` stage failure, the same shift DC-95 Stage
//! 2 Level 2 already made for `verify_objects` and `verify_refs`. `Wal::replay()`'s own post-decode
//! `validate_read_schema` call is deliberately untouched -- a schema-shape defect is a different concern
//! from physical corruption and stays a hard stage failure, out of this stage's scope (`stage-2-
//! implementation-handoff-v1.md` §2's own boundary). Ref-log record corruption is exposed at file
//! granularity (`refs::RefFileStatus::Failed` in `log_outcomes`, unchanged shape), not per-record like
//! the WAL's `wal_record_outcomes` -- a deliberate, narrower scope decision for this round, recorded in
//! the implementation's own review submission. **Every mutation-authorizing caller of `Wal::replay`/
//! `RefStore::replay_log` that read `records`/`trailing_partial_bytes` without also checking the new
//! `has_item_failure()` was audited and fixed in the same increment** -- the same discipline DC-95 Stage
//! 2's ref-item-containment round established for `ensure_no_incomplete_publication`, applied here to a
//! substantially larger caller set (`wal.rs`, `active.rs`, `rollback_draft.rs`,
//! `worktree_patch/node_authoring.rs`, `seal.rs`, `branch.rs`, `refs/evidence.rs`, `rollback_verify.rs`,
//! `refs/publication.rs`, `refs.rs`, `patch_replay.rs`, `seal/support.rs`,
//! `verify/ref_publication.rs`).
//!
//! # RFC 102 Stage 3: container/index storage, and its effect on the table below
//!
//! Persisted-object storage moved from one loose file per object to per-type append-only containers
//! plus one append-only index (design-v1.md §2/§4/§5); `verify_objects` (`verify/objects.rs`) now
//! scans containers instead of listing directories. **Every check inside `verify_object_record` itself
//! is untouched** -- schema validation, signature-envelope classification, publication trust, and
//! `verify_block_payload` all still run on the same decoded `ObjectEnvelope`, just fed from a container
//! record instead of a loose-file read. Rows whose check reads an object only through
//! `FileObjectStore`'s public API (`ObjectReader`/`ObjectWriter`) are unaffected: that API's behavior
//! toward callers is unchanged (task 129 of this stage confirmed this directly, not assumed from the
//! type signature alone) -- only its internal storage moved. Three rows are not covered by that blanket
//! statement, because their own mechanism is specifically about object *storage structure*, not about
//! what a decoded envelope contains:
//!
//! - **Envelope type mismatch** (half of the row above) moved, and in moving exposed a real gap: a
//!   container's magic constrains which container a frame's bytes live in, but nothing already
//!   enforced that the frame's own decoded `envelope.object_type` agreed with it -- a well-formed,
//!   correctly checksummed Blob-container frame could hold a validly encoded Patch envelope
//!   undetected. Found and fixed during this stage's own test migration (not assumed correct from the
//!   design alone), at the one place every container reader passes through:
//!   `container::parse_frame_at`. **Stays Load-bearing** -- proven at the container level
//!   (`container::tests::envelope_type_disagreeing_with_its_own_containers_type_is_rejected`) and end
//!   to end (`verify_repository_rejects_envelope_type_mismatch`, `assert_object_item_failed(&report,
//!   "is under type")`).
//! - **Object id mismatch** (the other half) is now enforced in two places instead of one: ordinary
//!   reads (`FileObjectStore::read_object`, unchanged in shape -- still a lazy, per-id check) and,
//!   newly, `verify_objects`'s own proactive full-scan cross-validation of every index entry against
//!   what its own claimed location actually decodes to (design §12/§10.2's "the bytes found are
//!   validated by recomputing the content hash... `verify` does the full scan" ruling, read as
//!   including index-to-container consistency, not just container enumeration in isolation). A decode
//!   *failure* at an entry's location is deliberately not escalated by this new check -- it is already
//!   an item-level `Failed` outcome from the per-record container scan (Stage 2's own containment) --
//!   only "decodes fine but to the wrong id" is, and that is treated as a genuine index-integrity
//!   defect, propagated as a stage-level `Err`, not an isolable item defect (an index that lies about
//!   content is corruption at a different scale than one damaged record). **This is a new row, not
//!   merely this stage's proof of the old one: Load-bearing**, proven end to end by
//!   `verify_repository_detects_index_entry_resolving_to_a_different_object`.
//! - **Directory/file shape structural errors** keeps its exact code, unmoved and unchanged
//!   (`scan_loose_file_temp_debris`, design-v1.md §12.3 item 3's ruling: the loose-file tree's
//!   temp-debris scan is kept, dormant, since retiring diagnostic surface is an RFC-level act, not a
//!   stage side effect) -- but that tree is no longer written by anything under format-3, so the row's
//!   own downstream-redundant partners (`list_directory`'s own directory-vs-file rejection;
//!   `object_id_from_path`'s own extension check) are reachable today only by a fixture that plants the
//!   stray entry directly, never as a byproduct of an ordinary write. **Classification unchanged**
//!   (still Downstream-redundant, both sub-arms -- the redundant partners are generic filesystem-safety
//!   checks, not specific to which tree is live), re-confirmed passing unmodified:
//!   `verify_repository_detects_every_directory_shape_violation` already used `FileObjectStore::
//!   write_object` only to produce a real object elsewhere in the fixture, and planted its two stray
//!   entries directly at the loose-file paths either way, so this row needed no test change at all.
//!
//! # DC-95 Stage 1: end-to-end coverage, by cluster
//!
//! Every check `verify_repository` performs, classified by whether disabling it lets a defective
//! repository pass through `verify_repository` as `Ok` with no trace -- **Load-bearing** (the check is
//! the last line of defence; some are load-bearing only via a non-blocking-sibling mechanism, named
//! where that applies); **Downstream-redundant** (something else independently catches the same defect,
//! blocking, under a different code); **Excluded** (non-blocking finding, out of mandatory scope);
//! **Unreachable** (provably impossible to construct -- kept, untested, ruled on explicitly, not merely
//! unattempted). Full reasoning for each row lives in the test file cited, not duplicated here; this
//! table is the current-state index, not the round-by-round record (that's
//! `DC-95-VERIFY-COVERAGE-AND-FINDING-ACCUMULATION.md`'s own handoff trail).
//!
//! **Scope limit**: this enumerates checks `verify` *has*, not checks it *should have* -- a gap of a
//! different kind this method cannot surface.
//!
//! ## `verify/objects.rs` + `block_state.rs` (`verify/tests.rs`)
//!
//! | Check | Classification |
//! |---|---|
//! | Block parent-block existence | Downstream-redundant (`validate_v2_lineage`) |
//! | Block patch existence | Downstream-redundant (lifecycle-replay layer's own read) |
//! | Block snapshot-blob existence | Load-bearing |
//! | Block format-2 shape validation (8 arms) | Load-bearing, all 8 |
//! | Topological cycle detection | Unreachable (needs a SHA-256 fixed point; unit-level substitute in `block_state/tests.rs`) |
//! | Envelope type mismatch / object id mismatch | Load-bearing, both -- RFC 102 Stage 3 moved the type-mismatch half into `container::parse_frame_at`; see the section above |
//! | Index entry resolves to the wrong object (RFC 102 Stage 3) | Load-bearing -- new this stage; see the section above |
//! | `validate_read_schema` strict-signature-shape | Load-bearing, via non-blocking-sibling mechanism |
//! | Publication-trust failure (Block/RefState) | Demonstrated via trusted/untrusted contrast |
//! | Directory/file shape structural errors | Downstream-redundant, both sub-arms -- RFC 102 Stage 3 made the tree it scans dormant; see the section above |
//!
//! ## `refs/verify.rs` + `refs/verify/scan.rs` (`verify/tests/ref_cluster.rs`)
//!
//! **RFC 102 Stage 4 (design-v1.md §13.12-§13.15) moved ref publication state from one loose file
//! per pointer/log to two shared containers** (a ref-pointer index, a ref-log container), the shape
//! Stage 3 established for objects. Two of this cluster's sixteen original checks had no per-file
//! path left to be non-canonical or wrong-shaped, and are genuinely retired -- not merely renamed --
//! confirmed by grepping the rewritten `scan.rs`/`container.rs` for their own diagnostic strings and
//! finding neither. A third pair (duplicate identity) describes a scenario the new "last entry wins"
//! model makes structurally impossible to even attempt, not merely astronomically unlikely. All three
//! retirements are marked below rather than silently dropped -- **the sixteen are still all sixteen,
//! four now retired with a named reason and, where one exists, a named replacement**, not twelve.
//!
//! - **Non-canonical ref pointer path** and **`ensure_ref_path_shape`** (`by-id/`, `logs/`, both
//!   sub-arms) retired: there is no per-ref file and no per-entry path under the shared-container
//!   model to be non-canonical or wrong-shaped -- entries are located by offset within one shared
//!   file, discovered by replaying it, never by listing a directory and checking a filename.
//!   **Replaced, not merely removed**: `read_one_pointer_entry`'s `ref_name_key_bytes(&entry.ref_name)
//!   != entry.ref_name_key` check and `validate_log_replay`'s identical check on the log-container
//!   side are the direct successors -- header/key-vs-content coherence replacing filename-vs-content
//!   coherence, the same underlying property ("this record's own claimed identity disagrees with what
//!   it actually contains") through the new storage shape. Both new rows below.
//! - **Duplicate pointer identity / duplicate ref-log identity** retired: under "last entry wins,"
//!   multiple entries sharing a `ref_name_key` are the ordinary republish mechanism, not a collision
//!   to detect -- there is no "second insert into a name-keyed map" operation left to collide, so the
//!   scenario these two rows described cannot be attempted at all under the current design, not merely
//!   requiring a SHA-256 collision to reach as before.
//!
//! | Check | Classification |
//! |---|---|
//! | Incomplete log tail without pointer lead | Load-bearing (unchanged mechanism, container-based replay) |
//! | Catch-all "unexplained pointer/log divergence" | Load-bearing (unchanged mechanism) |
//! | `created_at == 0` | Load-bearing -- **now enforced at write time too** (`container::append_ref_container_record`, design-v1.md §13.15), not only at read time; a real production gap in the Stage 4 rewrite, found and closed |
//! | `CANDIDATE-DEBRIS` | Non-blocking -- **now reachable only via a directly-planted fixture, never a real crash** (the candidate-write mechanism it detected is gone entirely); a dormant mutation wedge (design-v1.md §13.14), not fixed here |
//! | Duplicate pointer identity / duplicate ref-log identity | **Retired** (design-v1.md §13.12-13.13) -- see prose above |
//! | Non-canonical ref pointer path | **Retired**, replaced by "Pointer-index entry key mismatch" below |
//! | RefState name mismatches pointer | Downstream-redundant (`classify_ref_state`'s own coherence arm), unchanged |
//! | Pointer-index entry key mismatch (new, RFC 102 Stage 4) | Load-bearing (`refs/pointer_index.rs::read_one_pointer_entry`), design-v1.md §13.13 -- was untested before this stage's own checkpoint review found it, not merely newly added |
//! | Log-container record key mismatch (new, RFC 102 Stage 4) | Load-bearing (`refs/verify/scan.rs::validate_log_replay`) |
//! | Pointer index fails closed on any damaged entry (new, RFC 102 Stage 4) | Load-bearing -- deliberately asymmetric with the log container's own item-contained isolation: "last entry wins" makes silently skipping a damaged *latest* entry dangerous (an older entry for the same ref could resolve as current instead), so `read_pointers` refuses the whole read rather than isolating the damage. Design-v1.md §13.14 accepts this for Stage 4 but registers the wider blast radius (one bad entry now blocks every ref, not just its own) as a known regression against amended constraint 5, not a design choice -- not to be changed inside this stage |
//! | `ensure_ref_target_valid` (dangling Branch/Tag target) | Load-bearing, unchanged |
//! | Ref-log chain/sequence divergence | Load-bearing -- `expected_seq` now computed from a record's position within its own ref's *filtered subsequence* of the shared container (design-v1.md §13.1), not the container's raw physical position; re-proven directly against a physically reordered, individually-valid pair of records (Stage 4 acceptance criterion 3), not assumed carried over |
//! | Ref-log checksum mismatch | Load-bearing -- mechanism moved from the retired `refs/log.rs::read_one_log` to `refs/container.rs`'s own frame decode (`parse_frame_at`) plus `refs/verify/scan.rs::read_logs`; same classification, new code |
//! | `verify_update` RefState/RefUpdate coherence | Load-bearing, unchanged |
//! | RefState unsigned | Downstream-redundant (`PublicationTrustVerifier`), unchanged |
//! | `ensure_ref_path_shape` (`by-id/`, `logs/`) | **Retired**, both sub-arms -- see prose above; the log-container half's coverage is subsumed by `container/tests.rs`'s own corruption-isolation tests, the pointer-index half's by the fail-closed row above and `pointer_index/tests.rs`'s new corruption-isolation tests (a genuine coverage gap this stage's checkpoint review found and closed, design-v1.md §13.13, not merely a redundancy claim carried over) |
//! | Signature-envelope issues, `RefLog` source | Excluded (see `signature_envelope_issues` caveat below), unchanged |
//!
//! ## `verify/ref_publication.rs`
//!
//! `mark_unproved` reclassification and `ACTIVE-CLEANUP-PENDING` were both already end-to-end covered
//! before DC-95 started; not part of Stage 1's gap-closing scope.
//!
//! ## `wal.rs` / `verify_wal_persistence` / `rollback_verify.rs` (`verify/tests/wal_cluster.rs`)
//!
//! | Check | Classification |
//! |---|---|
//! | `Wal::replay()` checksum mismatch | Load-bearing; RFC 102 Stage 2 made the failure item-level (`wal_record_outcomes`) rather than a whole-`WalReplay`-stage abort -- see the RFC 102 Stage 2 section above |
//! | `verify_wal_persistence` type mismatch | Load-bearing |
//! | Rollback WAL envelope type | Unreachable (`is_rollback_draft_envelope` already guarantees Patch type before this check runs) |
//! | Rollback WAL decode (op_seq contiguity) | Load-bearing |
//! | Rollback WAL apply-support (`DeleteNode(symlink)`) | Load-bearing |
//! | Rollback WAL empty-ops | Unreachable (`decode_patch_operations` already errors before returning empty) |
//! | Rollback AUTHOR signature: missing | Load-bearing |
//! | Rollback AUTHOR signature: wrong algorithm | Unreachable (`SignatureAlgorithm` has exactly one variant) |
//! | Rollback AUTHOR signature: legacy marker key id | Load-bearing |
//! | Rollback AUTHOR signature: wrong length | Unreachable (RFC 103: was reachable only under format-1, now retired; kept, untested, argument recorded in `rollback_verify.rs`) |
//! | Signature-envelope issues, `ActiveWal` source | Excluded (see caveat below) |
//!
//! ## Active-WAL metadata status + WAL ordering (DC-66, `verify/tests.rs`)
//!
//! | Check | Classification |
//! |---|---|
//! | `MissingForEmptyWal` / `ValidForEmptyWal` | Excluded, non-blocking, both |
//! | `InvalidForNonEmptyWal` | Load-bearing |
//! | Active-WAL ordering violations | Load-bearing |
//!
//! ## `verify/trust.rs` / `trust.rs` (`verify/tests/trust.rs`)
//!
//! | Check | Classification |
//! |---|---|
//! | `PRIKK-TRUST-POLICY-INVALID` (missing/malformed policy) | Load-bearing |
//! | `PRIKK-TRUST-PUBLICATION-UNTRUSTED` | Load-bearing |
//! | `PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE` (RFC 156 Stage 1) | Load-bearing |
//!
//! ## `commit_index.rs` (DC-56) / `lifecycle_cache/incremental.rs` (DC-64) (`crates/prikk-cli/tests/dc64_baseline_cache.rs`)
//!
//! | Check | Classification |
//! |---|---|
//! | Commit-index content divergence | Load-bearing |
//! | Lifecycle-cache content-disagrees divergence | Load-bearing |
//! | Lifecycle-cache "could not be independently verified" | Load-bearing (horizon-anchored replay vs. `block_state.rs`'s non-horizon-anchored one -- the one genuine asymmetry between two otherwise-equivalent replay paths) |
//!
//! ## Standing caveat: `signature_envelope_issues`
//!
//! `signature_envelope_issues` (one `Vec` on [`RepositoryVerification`], populated from every
//! `SignatureEnvelopeSource`) backs no `has_*` blocking predicate, for any source -- an open question,
//! not a settled design: should the `MALFORMED` variant be wired into a blocking predicate? Every
//! "Excluded" row above that names this caveat, plus every "Load-bearing, via non-blocking-sibling
//! mechanism" row, depends on this staying `false`. If it's ever answered the other way, those rows
//! reopen.
//!
//! **RFC 103 note, not a status change:** `signature_diagnostics.rs::classify_signature_envelope`'s
//! own doc records that its non-empty-result path is now provably unreachable through
//! `verify_repository` at all (every call site runs it immediately after a `validate_read_schema`
//! call that already hard-errors on the same three conditions, once format-1's lenient read branch is
//! gone). This does not reopen anything above: every row this caveat covers was already "Excluded" --
//! never blocking, for any source -- so a diagnostic layer becoming unreachable removes no coverage
//! `verify` depended on.

use std::path::PathBuf;

mod objects;
// 0.52.0 step 0, Part C1: `pub(crate)`, not private -- `archive::verify`'s own closure pass shares
// this module's own `expand_frontier` step (the frontier-expansion rule), rather than re-deriving a
// second copy of it.
pub(crate) mod reachability;
mod ref_publication;
mod unreached_content;

// 0.52.0 step 1 Part A round 3 (A-5): `archive::export_archive`'s own narrow blocking-ref-publication
// refusal shares this one post-processing function, not a copy of its rule -- `mod ref_publication`
// itself stays private, this is the one seam through it.
pub(crate) use ref_publication::require_retained_evidence;

use prikk_error::{PrikkError, Result};
use prikk_object::{
    BlockPayload, ObjectId, ObjectType, RefKind, RefStatePayload, RefUpdatePayload,
};

use crate::author::author_key_index::{AuthorKeyRecordStatus, replay_author_keys};
use crate::block_state::NotReplayedReachedBy;
use crate::block_state::{BlockStateOutcome, BlockStateStatus};
use crate::commit_boundary::active::ActiveRefMetadata;
use crate::commit_index::{CommitIndexDivergence, verify_divergence};
use crate::foundation::generation::{
    GenerationRecordStatus, replay_generation_log, resolve_or_deduce,
};
use crate::foundation::layout::{
    ContainerSlot, DEFAULT_ACTIVE_NAME, RepositoryFormat, RepositoryLayout,
};
pub use crate::history_gate::{ClosedBranchSetAside, ReceivedUnadopted};
use crate::lifecycle_cache::incremental::{
    LifecycleCacheDivergence, verify_divergence as verify_lifecycle_cache_divergence,
};
use crate::merge::evidence::AncestryMemo;
use crate::not_replayed::NotReplayedNote;
use crate::object_store::{ObjectReadSnapshot, ObjectReader};
use crate::received::list_received_pointers;
use crate::received::received_index::{
    ReceivedIndexRecordStatus, decode_received_index_entries_for_resolver,
    fold_one_received_index_entry, replay_received_index,
};
use crate::refs::{
    DecodedRefLog, RefItemOutcome, RefItemStatus, decode_pointer_index_entries_for_resolver,
    ensure_ref_target_valid, ensure_required_attestations_present, fold_one_pointer_index_entry,
    read_and_decode_ref_log, ref_log_tail_status_of, verify_refs_with_pointers,
};
use crate::rollback::verify::{verify_rollback_draft_wal_records, verify_rollback_patch_envelope};
use crate::signature_diagnostics::{
    SignatureEnvelopeIssue, SignatureEnvelopeSource, classify_signature_envelope,
};
use crate::trust::PublicationTrustIssue;
use crate::trust_index::{
    TrustKeyRecordStatus, TrustPolicyRecordStatus, decode_trust_policy_entries_for_resolver,
    fold_one_trust_policy_entry, replay_trust_keys, replay_trust_policy,
};
use crate::wal::{Wal, WalReplay};

use crate::history_gate::PublicationTrustVerifier;
#[cfg(test)]
use crate::history_gate::verifier as trust;
use objects::verify_objects;
pub use objects::{InterruptedAppend, ObjectItemOutcome, ObjectItemStatus};
pub use unreached_content::UnreachedContent;

/// Verification summary for a single persisted object.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ObjectVerification {
    /// The object ID parsed from the object filename.
    pub object_id: ObjectId,
    /// The object type implied by the directory being scanned.
    pub object_type: ObjectType,
    /// The object file path that was checked.
    pub path: PathBuf,
    /// Rollback-marked Patch references verified for this object when it is a Block.
    pub rollback_patch_count: usize,
    /// For a Block or RefState, the adopted MAINTAINER key id whose signature was trusted (DC-78
    /// §D3). `None` for other object types, or when publication trust could not be established.
    pub sealed_by_key_id: Option<String>,
    /// For a Block whose publication trust was checked (reached from committed state): every
    /// MAINTAINER key id it records and each signature's outcome (0.57.0 step 3, S3). `None` for any
    /// other object.
    pub block_sealers: Option<BlockSealers>,
    /// For a Patch, the outcome of checking its AUTHOR signature against recorded key material
    /// (DC-53 Stage 1). `None` for other object types, or when the Patch carries no AUTHOR-role
    /// signature at all (out of this increment's scope). A signature that does not verify against
    /// *recorded* material never reaches this field -- it fails this object's own item check
    /// instead, the same as any other authorship-integrity defect.
    pub author_verification: Option<AuthorSignatureVerification>,
}

/// The result of checking one Patch's AUTHOR signature (DC-53 Stage 1, D3's first two rows --
/// there is no `Fails` variant here because that outcome is a genuine item-level failure,
/// propagated as an `Err` the same way every other authorship-integrity defect in this pipeline is,
/// not a value this type carries).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthorSignatureVerification {
    /// The signature verifies against key material recorded for this `key_id`.
    Sound {
        /// The AUTHOR key id the signature named and verified against.
        key_id: String,
    },
    /// No key material has ever been recorded for this `key_id` -- authored before this
    /// increment, or by a signer whose material this repository never observed. **Not a
    /// failure**: `verify` still passes, but this must be visible, not silent (DC-53 Stage 1 D3's
    /// second row).
    Unverifiable {
        /// The AUTHOR key id named, for which no key material is on file.
        key_id: String,
    },
}

/// Every MAINTAINER key id a reached Block's seal **records**, and each signature's own outcome against
/// this repository's adopted keys (0.57.0 step 3, S3). Unlike [`BlockSealVerification`] -- which lists a
/// Block only when some adopted key's signature verified, and names only that one key -- this lists every
/// Block whose publication trust was checked, including one nothing adopted signs for, so "how many of
/// these blocks did key K seal" has an answer before and after `trust maintainer remove`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct BlockSealers {
    /// The Block's object id.
    pub block_id: ObjectId,
    /// The MAINTAINER key ids the Block records, as recorded and in stored order: the same function
    /// (`trust::recorded_maintainer_key_ids`) `log --format json`'s `sealed_by` is built from, so the two
    /// cannot differ. Never filtered by trust.
    pub sealed_by: Vec<String>,
    /// Each MAINTAINER signature's own outcome against the adopted policy, in the same order as
    /// `sealed_by`: kept beside it, never inside it.
    pub signatures: Vec<(String, crate::trust::PublicationSignatureOutcome)>,
}

/// Which adopted MAINTAINER key sealed a given Block (DC-78 §D3). Reporting only: the sealer's key
/// id already lives, non-strippably, inside the block's own signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockSealVerification {
    /// The sealed Block's object id.
    pub block_id: ObjectId,
    /// The MAINTAINER key id whose trusted signature matched this Block.
    pub sealed_by_key_id: String,
}

// RFC 118 stage 4: `VerificationStage`, `VerificationStage::ALL`, and `VerificationStage::label()`
// are generated together from the single variant list below, by this macro, rather than hand-
// written as three separately-maintained lists that a hand-added variant could silently omit from
// one or two of. This is not a checked invariant -- it is a structural one: `ALL` and `label()`'s
// match are built from literally the same token list the enum's own variants come from, in the
// same macro expansion, so a variant absent from `ALL` or from `label()` is impossible to write,
// not merely absent from something that verifies it was included. Adding a fifteenth stage means
// adding one arm to this one invocation; there is nowhere else to add it, and nothing else to keep
// in sync.
macro_rules! verification_stages {
    (
        $(
            $(#[$doc:meta])*
            $variant:ident => $label:literal,
        )+
    ) => {
        /// One of the top-level scopes `verify_repository`'s pipeline is organized into (DC-95
        /// Stage 2 Level 1: scope containment). Named in pipeline order; the order itself is
        /// load-bearing for `NotEvaluated` naming (`StageStatus::NotEvaluated`'s `blocked_by` is
        /// always an earlier stage). **The exact count is [`VerificationStage::ALL`]'s length,
        /// never spelled as a number** (RFC 118 stage 4) -- see this enum's own defining macro,
        /// immediately above.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum VerificationStage {
            $(
                $(#[$doc])*
                $variant,
            )+
        }

        impl VerificationStage {
            /// Every stage, in pipeline order. **Generated by this enum's own defining macro
            /// invocation, not a second, independently maintained list** -- a variant cannot be
            /// added to the enum without appearing here, because both come from the same macro
            /// expansion of the same token list (RFC 118 stage 4; see `crates/prikk-store/src/
            /// verify.rs`'s own `verification_stages!` definition for why this cannot drift, and
            /// this module's `all_covers_every_variant` test, control 2, for a demonstration).
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// Stable, lowercase-hyphenated scope name for diagnostics and CLI output. **This is
            /// an external interface** (RFC 118 stage 4): `prikk verify --format json` (stage 2)
            /// uses these strings verbatim as JSON keys. Renaming, removing, or reusing one is a
            /// breaking change to any tool that parses that output, not a cosmetic rename -- treat
            /// it with the same care as a public API, even though nothing enforces that today.
            #[must_use]
            pub const fn label(self) -> &'static str {
                match self {
                    $(Self::$variant => $label,)+
                }
            }
        }
    };
}

verification_stages! {
    /// Persisted-object scan: identity, placement, envelope decoding, sealed block references,
    /// publication trust for Block/RefState (shares `PublicationTrustVerifier` with
    /// `RefUpdateSchemaTrust`).
    Objects => "objects",
    /// Joint ref pointer/log verification: structural shape, publication-state classification.
    Refs => "refs",
    /// Per-`RefUpdate`-envelope format-read-schema validation and publication trust (shares
    /// `PublicationTrustVerifier` with `Objects`).
    RefUpdateSchemaTrust => "ref-update-schema-trust",
    /// Active-WAL replay: framing, checksums, envelope decoding.
    WalReplay => "wal-replay",
    /// Active-WAL patch persistence cross-check against the object store.
    WalPersistence => "wal-persistence",
    /// Active-WAL rollback-draft classification and structural validation.
    RollbackDrafts => "rollback-drafts",
    /// Per-active-WAL-record format-read-schema validation and signature-envelope classification.
    WalRecordSchema => "wal-record-schema",
    /// Active-WAL ref-ownership metadata classification.
    ActiveWalMetadata => "active-wal-metadata",
    /// RFC 166 D3/D6: the active session's commit-witness classification (rows 1-9 of RFC 166 §5;
    /// row 10, the running-hash check, is `verify`'s own separate, additional O(WAL) pass). Depends
    /// on `WalReplay` and `ActiveWalMetadata` -- reuses the `ActiveRefMetadata` the latter already
    /// read rather than reading the ownership file a second time.
    CommitWitness => "commit-witness",
    /// Retained-evidence reclassification of interrupted-publication ref issues.
    PublicationReclassification => "publication-reclassification",
    /// DC-56 commit-index cache divergence check.
    CommitIndex => "commit-index",
    /// DC-64 incremental lifecycle-state cache divergence check.
    LifecycleCache => "lifecycle-cache",
    /// DC-66 active-WAL queue-ordering check.
    WalOrdering => "wal-ordering",
    /// RFC 115 Stage 3 §6: received (`remotes/*`) ref target validation -- the same kind-aware
    /// two-hop check local refs already get, applied to the received namespace, which nothing
    /// scanned before this stage existed.
    ReceivedRefs => "received-refs",
    /// DC-78 verify-local-tag-publication-trust (v2 amendment): a locally-published Tag's own
    /// MAINTAINER signature, checked against the repository-local trust policy (shares
    /// `PublicationTrustVerifier` with `Objects` and `RefUpdateSchemaTrust`). Enumerates local tag
    /// refs independently via `RefStore::list_ref_pointers` rather than reading `Refs`' own output --
    /// deliberately not threaded through `verify_refs`, which `ensure_no_incomplete_publication`
    /// (a pre-mutation guard, not `prikk verify`) also calls. A received, not-yet-adopted tag is
    /// never reached here: `list_ref_pointers` never enumerates the received namespace.
    LocalTagTrust => "local-tag-trust",
    /// RFC 162 rule 2: connectivity from every active session's queued patches to the blobs their
    /// own operations reference (`CreateFile`, `ReplaceBinary`, a file-kind `DeleteNode`) --
    /// independently of any Block's `snapshot_blob_ref`, since a queued patch is not yet part of any
    /// sealed Block. No upstream stage dependency: enumerates every active session directly, the same
    /// way `doctor.rs`'s own non-default-session scan does, rather than reading `WalReplay`'s
    /// `DEFAULT_ACTIVE_NAME`-only replay.
    ObjectConnectivity => "object-connectivity",
    /// RFC 164 Rule B: reads every Rule-A file (trust keys, trust policy, author keys, the received
    /// index, and the three generation logs) directly and reports its own tail or interior-damage
    /// status, unconditionally -- not only when some other check happens to touch it. No upstream
    /// stage dependency: each of the seven files is read on its own, the same way `ObjectConnectivity`
    /// above enumerates active sessions directly rather than reading another stage's output.
    AppendedFileTails => "appended-file-tails",
}

impl std::fmt::Display for VerificationStage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// Outcome of attempting to evaluate one verification stage (DC-95 Stage 2 Level 1). **No stage may be
/// silently absent from a report.** A stage's own check raising an error is recorded as a blocking
/// finding against its scope rather than aborting the rest of verification (`Failed`); a stage that
/// could not run because a real dependency did not evaluate is itself blocking, not silently skipped
/// (`NotEvaluated`); a stage that could have run on its own terms but was preempted by an operator-
/// requested early stop is also blocking, but for a different reason it must not be confused with
/// (`Halted`) — a repository whose verification is incomplete is not verified, regardless of which of
/// the three non-`Evaluated` states explains the gap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StageStatus {
    /// The stage ran to completion; its findings and counts are authoritative.
    Evaluated,
    /// The stage's own check raised an error.
    Failed {
        /// The error the stage raised.
        message: String,
    },
    /// The stage could not run because a *real* dependency did not evaluate — `blocked_by` names a
    /// stage this one's own logic actually reads output from. This is a dependency-graph claim, and
    /// must remain true of the graph even when `--stop-on-first-error` is in effect; see `Halted` for
    /// the case where a stage merely followed an unrelated earlier stop.
    NotEvaluated {
        /// The earlier stage whose own non-evaluation is why this one could not run.
        blocked_by: VerificationStage,
    },
    /// The stage was never attempted because an earlier, *unrelated* stage's failure already stopped
    /// the walk under `--stop-on-first-error` (DC-95 Stage 2 Level 1 implementation review v1 §4) —
    /// `after` names the stage whose failure triggered the stop, not a dependency of this stage. Kept
    /// distinct from `NotEvaluated` because `blocked_by` is a dependency-graph claim: reporting
    /// `NotEvaluated { blocked_by: Objects }` for a stage that does not actually depend on `Objects`
    /// (e.g. `LifecycleCache`) would assert an edge that does not exist.
    Halted {
        /// The stage whose failure caused the walk to stop before this stage was reached.
        after: VerificationStage,
    },
}

impl StageStatus {
    /// Return true for any status other than a clean, completed evaluation. `NotEvaluated` and
    /// `Halted` are both blocking on the same footing as `Failed` — an incomplete verification is not
    /// a passing one, whichever of the three explains the gap.
    #[must_use]
    pub const fn is_blocking(&self) -> bool {
        !matches!(self, Self::Evaluated)
    }
}

/// One stage's resolved outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageOutcome {
    /// Which of [`VerificationStage::ALL`] this outcome is for.
    pub stage: VerificationStage,
    /// How that stage resolved.
    pub status: StageStatus,
}

/// Repository verification summary.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RepositoryVerification {
    /// Outcome of each stage in [`VerificationStage::ALL`] (DC-95 Stage 2 Level 1), in pipeline
    /// order. Always exactly one entry per [`VerificationStage::ALL`] member — no stage may be
    /// silently absent, including under `--stop-on-first-error`
    /// (`verify_repository_reports_exactly_one_outcome_per_all_entry` and its
    /// `stop_on_first_error` sibling, `verify/tests/stage_containment.rs`, gate this against a real
    /// repository, not a hand-built value).
    pub stage_outcomes: Vec<StageOutcome>,
    /// Phase A: one outcome per persisted object file scanned, in scan order (DC-95 Stage 2 Level 2).
    /// Empty when the `Objects` stage itself did not evaluate (a structural directory-shape error) —
    /// nothing was attempted, distinct from a non-empty set where every entry happens to be `Failed`.
    pub object_outcomes: Vec<ObjectItemOutcome>,
    /// Phase B: one outcome per `CurrentV6` Block whose Phase A check succeeded, in the
    /// state-dependency order `verify_blocks_topological` resolved them — not scan order (DC-92
    /// §4.2). Empty when the `Objects` stage did not evaluate, or when no `CurrentV6` Block passed
    /// Phase A at all.
    pub block_state_outcomes: Vec<BlockStateOutcome>,
    /// Number of persisted object files whose own Phase A checks ran to completion (DC-95 Stage 2
    /// Level 2). `None` only when the `Objects` stage itself did not evaluate (a structural
    /// directory-shape error) — under item containment this is no longer the same claim as "every
    /// object in the store is individually sound": some entries in `object_outcomes` may themselves
    /// be `Failed` while this count still reflects how many succeeded. Never a partial claim about
    /// state-root soundness, which `block_state_outcomes` is the only source of truth for (Level 2
    /// handoff §7 Q3 — `checked_blocks` below keeps its pre-Level-2 meaning unchanged).
    pub checked_objects: Option<usize>,
    /// Number of active WAL records replayed successfully. `None` when the WAL-replay stage did not
    /// evaluate to completion.
    pub checked_wal_records: Option<usize>,
    /// One outcome per attempted WAL record frame, in scan order (RFC 102 Stage 2: isolate-and-
    /// continue reading). Empty when the `WalReplay` stage itself did not evaluate.
    pub wal_record_outcomes: Vec<crate::wal::WalRecordOutcome>,
    /// Number of persisted Block objects whose references (parent, patch, snapshot existence, merge
    /// baseline) were checked successfully — a Phase A claim only, never a claim about state-root
    /// soundness (see `block_state_outcomes`). `None` only when the `Objects` stage itself did not
    /// evaluate. This field's meaning is unchanged by Level 2 (handoff §7 Q3) — only *when* it is
    /// `None` changed, from "the whole stage failed" to "the whole stage did not evaluate at all."
    pub checked_blocks: Option<usize>,
    /// Number of persisted Block objects classified as rollback blocks, among those whose Phase A
    /// check succeeded. `None` only when the `Objects` stage itself did not evaluate.
    pub checked_rollback_blocks: Option<usize>,
    /// Number of sealed rollback-marked Patch objects referenced by Blocks whose Phase A check
    /// succeeded. `None` only when the `Objects` stage itself did not evaluate.
    pub checked_sealed_rollback_patches: Option<usize>,
    /// Number of active WAL patch records that already exist as persisted patch objects. `None` when
    /// the WAL-persistence stage did not evaluate to completion.
    pub persisted_wal_patches: Option<usize>,
    /// Number of ref pointer files whose own Phase-A-equivalent read succeeded (DC-95 Stage 2
    /// Level 2). `None` only when the `Refs` stage itself did not evaluate.
    pub checked_refs: Option<usize>,
    /// Number of inline ref-log records read successfully. `None` only when the `Refs` stage
    /// itself did not evaluate.
    pub checked_ref_log_records: Option<usize>,
    /// Interrupted ref-publication and candidate-debris conditions found by joint verification. Stays
    /// a plain `Vec` under stage containment: entries already pushed by a stage that later failed
    /// remain real findings; only the count/emptiness-as-proof reasoning needed a stage-aware guard
    /// (see `require_retained_evidence`'s own `trust_is_valid` computation).
    pub ref_publication_issues: Vec<crate::refs::RefPublicationIssue>,
    /// One outcome per ref pointer file scanned, in scan order (DC-95 Stage 2 Level 2). Empty when
    /// the `Refs` stage itself did not evaluate.
    pub pointer_outcomes: Vec<crate::refs::RefFileOutcome>,
    /// One outcome per ref log file scanned, in scan order. Empty when the `Refs` stage itself did
    /// not evaluate.
    pub log_outcomes: Vec<crate::refs::RefFileOutcome>,
    /// One outcome per ref name reached via a successfully-read pointer or log. Empty when the
    /// `Refs` stage itself did not evaluate.
    pub ref_item_outcomes: Vec<crate::refs::RefItemOutcome>,
    /// Warning-level format-1 signature-envelope compatibility findings in deterministic order.
    pub signature_envelope_issues: Vec<SignatureEnvelopeIssue>,
    /// Number of active WAL records classified and decoded as rollback drafts. `None` when the
    /// rollback-drafts stage did not evaluate to completion.
    pub checked_rollback_draft_records: Option<usize>,
    /// Number of publication envelopes checked against repository-local trust. `None` unless *both*
    /// the objects stage and the ref-update schema/trust stage evaluated to completion — this count is
    /// contributed to by both, sharing one `PublicationTrustVerifier` instance across them.
    pub checked_publication_trust_records: Option<usize>,
    /// Publication-trust issues found while structural verification succeeded. Stays a plain `Vec` —
    /// entries genuinely found before an interrupting failure remain real findings.
    pub publication_trust_issues: Vec<PublicationTrustIssue>,
    /// 0.60.0 J-2b (RFC 172 §3D): received history signed by an unadopted key, as information. Always present, empty when there is none.
    pub received_unadopted: Vec<ReceivedUnadopted>,
    /// 0.66.0: records only closed branches reach, signed by a key that does not count: set aside, still readable, a note and never a failure.
    pub closed_branch_set_aside: Vec<ClosedBranchSetAside>,
    /// 0.61.0 Series 1 part 4: the temporary files an atomic replace left behind (`foundation::temp_files`): **`stale`** are the ones whose writer is judged gone (made on this
    /// machine, its pid not running), which `prikk doctor --remove-stale-temps` removes; **`unjudgeable`** are the ones a name cannot clear (an old-style name, another
    /// machine or pid namespace) and only `--force` removes. **A live writer's temporary is in neither.** This replaces `object_temp_paths`, a class nothing has
    /// written since format 3.
    pub temp_files: crate::foundation::temp_files::TempFindings,
    /// Frames in object containers that do not parse **and that no index entry names**: interrupted appends, reported as warnings and
    /// never as damage (RFC 160 F3 Addendum 1). Empty when the objects stage did not evaluate.
    pub object_interrupted_appends: Vec<InterruptedAppend>,
    /// RFC 164 Addendum 1 (N7): one entry per persisted object type, naming its own container's
    /// trailing partial byte count (0 for a clean container). A tail alone is a warning, the same as
    /// the seven Rule-A files' own line; interior damage on an object container is reported through
    /// `object_interrupted_appends`/`object_item_outcomes` instead, unchanged. Empty when the objects
    /// stage did not evaluate.
    pub object_container_tails: Vec<ObjectContainerTailStatus>,
    /// RFC 164 Rule E: a stored object's own dangling reference, when the object making it is not
    /// itself reachable from committed state -- a harmless remnant, not damage. Empty when the
    /// objects stage did not evaluate.
    pub unreferenced_remnants: Vec<UnreferencedRemnant>,
    /// 0.54.0 B1 (RFC 164 Rule E, applied to the object itself rather than one of its references): a
    /// stored `Block` or `RefState` that nothing in committed state reaches. Its publication trust
    /// is not checked, so it cannot contribute to `publication_trust_issues`; reported here as a
    /// counted, non-blocking warning instead. Empty when the objects stage did not evaluate.
    pub unreached_objects: Vec<UnreachedObject>,
    /// A Block that does not replay (its state root or its checkpoint) and that nothing local reaches, whether a received ref reaches it or nothing does: a note each, exit `0`. Empty when the objects stage did not evaluate.
    pub not_replayed_notes: Vec<NotReplayedNote>,
    /// 0.59.0 RS2e: `true` when a writer held the active lock while the objects stage ran **and** it found a stored `Block` or `RefState` that nothing
    /// reaches: the text forms of `verify` and `doctor` print the existing `PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT` finding instead of the per-object
    /// "reached by nothing" warnings and the count. `unreached_objects` itself keeps listing what the read found (a true fact at the read).
    pub unreached_withheld: bool,
    /// 0.59.0 step G2c: a ref's newest pointer names a RefState the object index does not hold. No command repairs that in place (the rebuild and
    /// `doctor --repair-index` do not restore an object that is in no container), so the way out `verify` prints says so instead of the rebuild's.
    pub ref_state_missing: bool,
    /// 0.71.0 Series 3f: the same finding where a **container holds the RefState** and the object index does not list it (the index file is gone, or cut at an entry): nothing is lost, and
    /// `prikk doctor --repair-index` restores it. Never both causes for one pointer; `true` when any pointer's RefState is this case.
    pub ref_state_index_lost: bool,
    /// 0.59.0 step G2e: a non-file entry (a directory, a symbolic link) in `.prikk/refs/tmp`, read directly (never from the failed `refs` stage's
    /// message). The stage still fails, as it always did; this is what lets `verify` and `doctor` name the way out, which depends on the entry.
    pub ref_tmp_non_file: Option<RefTmpNonFile>,
    /// 0.73.0 (round 2, item 3.1): where an archive import's journal is present, the one sentence that says what comes first (the import again, or its cancel). Every writer refuses while the journal is, so
    /// [`crate::ways_out`] says it before any way out whose command takes the active lock. `None` where no journal is present.
    pub import_way_on: Option<String>,
    /// 0.64.0: a queued record was substituted and nothing is published here (no ref pointer, and the unborn default has no history), which changes that finding's way out.
    pub(crate) substituted_with_nothing_published: bool,
    /// 0.59.0 RS2e: a note for a stage reported `Evaluated` that did not classify what it reads (the active queue changed on every bounded read while
    /// another command held the active lock). Text only; the stage's status stays `evaluated`.
    pub stage_notes: Vec<(VerificationStage, String)>,
    /// 0.57.0 U3: a stored `Patch` that names a non-ASCII path **in a repository whose format does not admit one** (format 6
    /// or 7: the 0.55.0 hole let such a path in from an archive). One entry per patch, naming its first such path. Never a
    /// failure -- the history reads clean, and the repository works -- but format 7's own rule is that it holds none, and
    /// an older prikk opening it sees what it cannot read; `prikk format upgrade` is the fix, because the format then makes an
    /// older prikk refuse the repository cleanly. Empty in a format-8 repository and when the objects stage did not evaluate.
    pub non_ascii_paths_in_old_format: Vec<NonAsciiPathInOldFormat>,
    /// 0.57.0 U3b: sealed blocks whose live paths **collide under this version's collision rule** (two different paths that are
    /// one name under Unicode case folding and normalization). One entry per distinct pair. Valid history, never damage and never a
    /// failure: `verify` re-derives a block's state root without the collision rule, so a later Unicode version cannot make sealed
    /// history read as damaged; the sites that write the disk (`extract`, every checkout, `branch switch`) refuse the paths. Empty
    /// when the objects stage did not evaluate.
    pub sealed_path_collisions: Vec<SealedPathCollision>,
    /// Number of trailing bytes in the active WAL that look like an incomplete final record. `None`
    /// when the WAL-replay stage did not evaluate to completion.
    pub trailing_partial_wal_bytes: Option<usize>,
    /// Active-WAL ref metadata status relative to the replayed WAL. `None` when the active-WAL-metadata
    /// stage did not evaluate to completion.
    pub active_wal_metadata_status: Option<ActiveWalMetadataStatus>,
    /// RFC 166 D3/D6: the active session's commit-witness classification (rows 1-9 of RFC 166 §5).
    /// `None` when the `CommitWitness` stage did not evaluate to completion.
    pub commit_witness_verdict: Option<crate::commit_boundary::classification::Verdict>,
    /// RFC 166 D4 (row 10): whether the witness's own running hash (W3), recomputed from scratch over
    /// every record it claims to cover, agrees. `None` unless `commit_witness_verdict` is `Healthy` --
    /// the one shape W2 cannot already distinguish from a substituted *earlier* record, so this is the
    /// only case worth the O(WAL) recomputation. `Some(false)` is row 10: some record strictly before
    /// the witness's own last acknowledged sequence was substituted for a different one after the fact.
    pub commit_witness_running_hash_agrees: Option<bool>,
    /// DC-56 commit-index entries whose recorded content hash disagrees with the worktree's actual
    /// current content despite a matching stat — a stale-but-trusted cache entry, reported per the
    /// cache-validity specification §6 rather than silently trusted by a future commit. **Since 0.64.0 only the entries `commit` would trust** (every stat field matches and the
    /// recorded hash is the current branch's): their edits would be left out of a commit. These fail verification.
    pub commit_index_divergences: Vec<CommitIndexDivergence>,
    /// 0.64.0: commit-index entries that disagree with their files and that `commit` does not rely on (it reads the file again). A **warning**, never a failure.
    pub commit_index_stale_entries: Vec<CommitIndexDivergence>,
    /// DC-64 incremental lifecycle-state cache entries whose contents disagree with an independent
    /// full replay of the block they claim to represent — reported per the design document §6
    /// rather than silently trusted by a future commit.
    pub lifecycle_cache_divergences: Vec<LifecycleCacheDivergence>,
    /// DC-66: active WAL queue-ordering violations — a record whose sequence does not strictly
    /// increase over its predecessor. Adversarial-only under normal operation (`Wal::append_patch`
    /// always assigns the next sequence), but a queue of N gives ordering a meaning ("patches seal in
    /// append order") worth verifying explicitly rather than assuming from decode success alone.
    pub active_wal_ordering_issues: Vec<ActiveWalOrderingIssue>,
    /// DC-75: `Merge` blocks whose recorded `merge_baseline_block_id` is not, in fact, a common
    /// ancestor of both parents — independently re-derived, not trusted, per
    /// `baseline-recording-answer-v1.md` §3 ("record it, then check it, unconditionally"). A recorded
    /// baseline that legitimate merge execution ever produced always passes this; a false claim (data
    /// corruption or tampering) does not.
    pub merge_baseline_divergences: Vec<MergeBaselineDivergence>,
    /// Which adopted MAINTAINER key sealed each checked Block (DC-78 §D3), in on-disk scan order.
    /// Reporting only — surfaces provenance that was already intrinsic to each block's own
    /// signature, so an auditor can ask "which parts of this history did I seal" and get an answer.
    pub block_seals: Vec<BlockSealVerification>,
    /// 0.57.0 step 3 (S3): every reached Block's recorded sealers and per-signature outcomes, in
    /// on-disk scan order -- see [`BlockSealers`]. A Block nothing in committed state reaches is not
    /// here (its publication trust is not checked; it is in `unreached_objects`).
    pub block_sealers: Vec<BlockSealers>,
    /// RFC 115 Stage 3 §6: one outcome per received (`remotes/*`) pointer, in
    /// `list_received_pointers`' sorted-by-name order — the same kind-aware two-hop target check
    /// local refs already get, applied here for the first time. Empty when the `ReceivedRefs` stage
    /// itself did not evaluate. A repository with a genuinely dangling received ref (its target
    /// object was never shipped) now reports an item failure here where nothing reported anything
    /// before this stage existed — see the stage's own module note for what that means for a
    /// repository that already holds one.
    pub received_ref_item_outcomes: Vec<RefItemOutcome>,
    /// Number of active sessions present on disk when this verification ran (RFC 108 §D3.4,
    /// increment 3b). **Not itself a verification result** -- every other field on this report
    /// describes exactly `DEFAULT_ACTIVE_NAME`'s sealed-history state, unconditionally, regardless
    /// of this count. `verify`'s claim is about sealed history; an active session's own unsealed WAL
    /// is not sealed history by definition (§D3.4's own ruling: *"`verify` reports Workspaces as out
    /// of scope, explicitly... Silence would be the wrong answer"*). This field exists so that scope
    /// boundary is stated, not silent -- the project's rule that absence must be explicit, applied
    /// here to a *coverage* absence rather than a missing-directory one. Sourced from
    /// `RepositoryLayout::active_session_names`, never a second, independently derived count.
    pub active_session_count: usize,
    /// RFC 162 rule 2: objects a queued patch (in any active session) references but that cannot be
    /// read. Empty when the `ObjectConnectivity` stage itself did not evaluate.
    pub connectivity_issues: Vec<ConnectivityIssue>,
    /// RFC 162 rule 1, Addendum 1 fix 3: number of trailing bytes in the object index that look like
    /// an incomplete final record. The index is a pure cache (rule 1), so this is never itself a
    /// failure -- but "accepted" must not mean "unreported," the same reasoning
    /// `trailing_partial_wal_bytes` already carries for the WAL. `None` when the `Objects` stage
    /// itself did not evaluate.
    pub trailing_partial_object_index_bytes: Option<usize>,
    /// RFC 162 rule 1, Addendum 1 fix 3: whether the object index has an interior record that failed
    /// to decode (not merely a trailing partial). Rule 1 already recovers from this by rescanning the
    /// containers in memory rather than trusting the damaged index; this flag is what keeps that
    /// recovery from being silent. `None` when the `Objects` stage itself did not evaluate.
    pub object_index_interior_damage: Option<bool>,
    /// RFC 162 rule 3, Addendum 1 fix 3: number of trailing bytes in the ref pointer index that look
    /// like an incomplete final record. Interior damage in the pointer index is not a separate field
    /// here: unlike the object index, it already fails the `Refs` stage outright (`read_pointers`
    /// refuses on any damaged entry, by design -- see the module doc's "fails closed" row), so it is
    /// already reported through `stage_outcomes`, never silently. `None` when the `Refs` stage itself
    /// did not evaluate.
    pub trailing_partial_pointer_index_bytes: Option<usize>,
    /// RFC 164 Rule B: one row per Rule-A file (trust keys, trust policy, author keys, the received
    /// index, and the three generation logs) this repository currently holds. Empty when the
    /// `AppendedFileTails` stage itself did not evaluate.
    pub appended_file_tails: Vec<AppendedFileTailStatus>,
    /// RFC 151 §2.1, 0.50.0 step 1 A4: the error `refs::current_branch` raised reading
    /// `.prikk/current-branch`, when it could not resolve -- malformed, missing, or naming a branch
    /// that does not exist or is closed. A **warning**, never a failure (019 §5.8's condition for
    /// accepting this at all): the repository is intact, and every command still works with `--ref`
    /// given explicitly; only the default is unusable. `doctor`'s own
    /// `PRIKK-DOCTOR-CURRENT-BRANCH` issue already reports this; this field lets `verify` say the
    /// same thing, independently of whether a stage it depends on evaluated.
    pub current_branch_issue: Option<String>,
    /// 0.50.0 step 1, Part D1: whether `.prikk/current-branch` exists on disk at all. `true` for
    /// every repository initialized before RFC 151 -- a normal, unaffected state, never a warning
    /// (the external architect's condition kept from Part C: *"today its removal is silent," and it
    /// stays silent, now as an explicit, informational line rather than true silence). Independent
    /// of `current_branch_issue`: the two can never both describe the same pointer, since an absent
    /// file always resolves (`current_branch`'s own unborn-default rule), never errors.
    pub current_branch_absent: bool,
    /// 0.63.0: this format-9 repository holds a sound anchor of the trust chain (`anchor/trust.container`), held as a prefix since 0.64.0 and never added to at 9. A **warning**, never a failure:
    /// `prikk format upgrade` holds the anchor to the chain and moves the repository to format 10.
    pub anchor_not_read: bool,
    /// 0.50.0 step 1 Part E2: one entry per compacting container whose generation log names no live
    /// slot right now, with content deducing it instead of a refusal -- every ordinary reader and
    /// writer already resolve this silently, so `verify`/`doctor` are what keep it visible. Empty in
    /// the overwhelmingly common case (the log names a slot, or slot B is genuinely empty).
    pub generation_log_deductions: Vec<GenerationLogDeductionNote>,
    /// 0.50.0 P3c: each compacting container's own interior damage, read directly alongside
    /// `generation_log_deductions` above -- lets a caller name the real way out (the pointer-index
    /// rebuild, or "no repair, restore from a backup") instead of whichever stage happened to fail
    /// first over the same damage.
    pub container_interior_damage: ContainerInteriorDamage,
    /// Handoff 165 Q1b: each compacting container's own generation-log ambiguity, read directly
    /// alongside `container_interior_damage` above -- typed separately from it (the Q1 review's
    /// H1/H2 proof: this is not damage, and no rule reading only the slots can be right either).
    pub container_generation_ambiguity: ContainerGenerationAmbiguity,
    /// 0.51.0 step 1 Part B item 4 (021's grade): a torn tail a compaction cut short left on its own
    /// *retired* (non-live) slot. The live slot and the generation log are both untouched and sound
    /// -- nothing is at risk and no reader uses this slot until a later crash also loses the log --
    /// but nothing else reports it, so it is otherwise invisible until the next compaction silently
    /// overwrites it. Empty in the overwhelmingly common case (no compaction was cut short).
    pub retired_slot_tails: Vec<RetiredSlotTailNote>,
}

/// 0.59.0 step G2e: the non-file entry of `.prikk/refs/tmp` a way out is named for (see [`RepositoryVerification::ref_tmp_non_file`]).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RefTmpNonFile {
    /// The entry's name in `refs/tmp`: the first one no prikk command removes, else the first empty directory.
    pub name: String,
    /// `true` for an empty directory, which `prikk doctor --remove-ref-candidates` removes; `false` for a directory that holds something, a symbolic
    /// link or anything else, which prikk never wrote and no prikk command removes.
    pub removable: bool,
}

/// 0.51.0 step 1 Part B item 4: one compacting container's own retired-slot tail warning (see
/// [`RepositoryVerification::retired_slot_tails`]).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RetiredSlotTailNote {
    /// A stable, human-readable label naming the container -- matches
    /// [`AppendedFileTailStatus::label`] and [`GenerationLogDeductionNote::container_label`].
    pub container_label: &'static str,
    /// How many trailing bytes do not form a complete record.
    pub trailing_partial_bytes: usize,
    /// The byte offset where `trailing_partial_bytes` begins.
    pub tail_offset: usize,
    /// `prikk compact`'s own flag for this container -- the command whose *next* ordinary run
    /// overwrites the retired slot, truncating the torn bytes away as a side effect of writing the
    /// new compacted content.
    pub compact_flag: &'static str,
}

/// One compacting container's own Part E2 warning: its generation log named no live slot, but its
/// two slots' own entries decided it anyway.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct GenerationLogDeductionNote {
    /// A stable, human-readable label naming the container -- matches [`AppendedFileTailStatus::label`].
    pub container_label: &'static str,
    /// The deduced slot's own code (`"a"` or `"b"`), via [`ContainerSlot::as_str`].
    pub deduced_slot: &'static str,
    /// Which of Part E2's two rules decided it, in the warning's own words.
    pub reason: &'static str,
    /// 0.50.0 P2b, F2: `prikk compact`'s own flag for this container (`--pointer-index`,
    /// `--received-index`, or `--trust-policy`) -- `prikk compact` alone is not a command, it
    /// requires one of these, and the warning's own words are the one place a reader is told which.
    pub compact_flag: &'static str,
}

/// 0.50.0 P3c: a compacting container's own interior damage (a complete, corrupted record -- never
/// a tail, which `--repair-tails` already covers), read directly so a caller does not have to infer
/// it from which stage happened to fail first, or match the damage text itself. `None` means this
/// container's generation log and both slots read cleanly, or were already explained by a
/// [`GenerationLogDeductionNote`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ContainerInteriorDamage {
    /// Set when the ref pointer index itself cannot be read past damage. `prikk doctor
    /// --rebuild-pointer-index` re-derives it from the ref log, which this damage does not touch.
    pub pointer_index: Option<String>,
    /// Set when the received index cannot be read past damage. No repair exists for it: it is an
    /// append-only record of what was received, not re-derivable from anything else this
    /// repository holds.
    pub received_index: Option<String>,
    /// Set when the trust policy container cannot be read past damage. No repair exists for it,
    /// for the same reason as the received index.
    pub trust_policy: Option<String>,
}

/// Handoff 165 Q1b: a compacting container's generation log is lost, and its two slots fit two
/// genuinely different, equally honest histories -- the Q1 review's own H1/H2 proof that no rule
/// reading only the slots can be right in both. Distinct from [`ContainerInteriorDamage`]: nothing
/// here is corrupt, and no repair makes this go away short of a backup (or, for the pointer index,
/// the rebuild, which never reads either slot). `None` means this container's generation log and
/// both slots either read cleanly, or the ambiguity was a damage case instead
/// ([`ContainerInteriorDamage`]), or there was no ambiguity to report.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ContainerGenerationAmbiguity {
    /// Set when the ref pointer index's generation log is lost and its two slots fit two
    /// different histories. `prikk doctor --rebuild-pointer-index` sidesteps the ambiguity
    /// entirely, re-deriving the index from the ref log rather than choosing between the slots.
    pub pointer_index: Option<String>,
    /// Set when the received index's generation log is lost and its two slots fit two different
    /// histories. No way out short of a backup: there is no ref log to re-derive this container
    /// from.
    pub received_index: Option<String>,
    /// Set when the trust policy container's generation log is lost and its two slots fit two
    /// different histories that disagree on which keys are trusted. No way out short of a backup,
    /// for the same reason as the received index.
    pub trust_policy: Option<String>,
}

/// Part E2: checks all three compacting containers for the "log names no slot, content decides it"
/// state, read directly (never through whichever reader happens to touch each one first) so `verify`
/// reports it even when nothing else this run touches the affected container. 0.50.0 P3c: the same
/// three reads also catch each container's own interior damage directly, in
/// [`ContainerInteriorDamage`] -- the one case `resolve_or_deduce` cannot deduce past, which it
/// reports as `Err`. Handoff 165 Q1b: a third outcome, [`ContainerGenerationAmbiguity`] -- the
/// deduction's own `Err` is typed (`PrikkError::AmbiguousGenerationLog`, distinct from `Integrity`)
/// precisely so this can tell the two refusals apart without matching text. 0.51.0 step 1 Part B
/// item 4: on `Ok`, also checks the resolved live slot's own retired twin for a tail a cut-short
/// compaction left there ([`RetiredSlotTailNote`]) -- the one piece `resolve_or_deduce` alone would
/// not surface, since it only reads the retired slot at all in the rare ambiguous/deduced case.
pub(crate) fn check_generation_log_deductions(
    layout: &RepositoryLayout,
) -> (
    Vec<GenerationLogDeductionNote>,
    ContainerInteriorDamage,
    ContainerGenerationAmbiguity,
    Vec<RetiredSlotTailNote>,
) {
    let mut notes = Vec::new();
    let mut damage = ContainerInteriorDamage::default();
    let mut ambiguity = ContainerGenerationAmbiguity::default();
    let mut retired_slot_tails = Vec::new();
    // 0.50.0 P3c: checked first, directly, the same two-part way `refs::pointer_index_interior_
    // damage` does -- the live slot's own content failing to decode is the common shape (no
    // compaction has ever run, so the generation log names no ambiguity for the deduction below to
    // even attempt); the deduction's own `Err` arm only catches the rarer, post-compaction shape
    // where deduction itself cannot be made.
    if crate::refs::replay_pointer_index(layout).is_ok_and(|replay| replay.has_item_failure()) {
        damage.pointer_index = Some(
            "ref pointer index has a damaged entry; run `prikk doctor --rebuild-pointer-index \
             --plan-only`, then `prikk doctor --rebuild-pointer-index`"
                .to_string(),
        );
    }
    if replay_received_index(layout).is_ok_and(|replay| replay.has_item_failure()) {
        damage.received_index = Some(
            "received-ref index has a damaged entry; no repair exists -- preserve the repository; \
             the way out is a copy of this repository's own `.prikk/` directory from a backup \
             taken before the damage"
                .to_string(),
        );
    }
    if replay_trust_policy(layout).is_ok_and(|replay| replay.has_item_failure()) {
        damage.trust_policy = Some(
            "trust policy container has a damaged snapshot; no repair exists -- preserve the \
             repository; the way out is a copy of this repository's own `.prikk/` directory from \
             a backup taken before the damage, then re-apply every trust change made since that \
             backup"
                .to_string(),
        );
    }
    match resolve_or_deduce(
        layout,
        &layout.ref_pointer_index_generation_log_path(),
        &layout.ref_pointer_index_slot_path(ContainerSlot::A),
        &layout.ref_pointer_index_slot_path(ContainerSlot::B),
        "ref pointer index has a damaged entry; run `prikk doctor --rebuild-pointer-index \
         --plan-only`, then `prikk doctor --rebuild-pointer-index`",
        "ref pointer index's generation log is lost, and its two slots fit two different \
         histories; run `prikk doctor --rebuild-pointer-index --plan-only`, then `prikk doctor \
         --rebuild-pointer-index` -- the ref log decides, not either slot",
        &decode_pointer_index_entries_for_resolver,
        &fold_one_pointer_index_entry,
    ) {
        Ok((slot, _, _, deduced)) => {
            if let Some(deduced) = &deduced {
                notes.push(deduction_note(
                    "the ref pointer index",
                    "--pointer-index",
                    deduced,
                ));
            }
            if let Some(note) = retired_slot_tail(
                layout,
                &layout.ref_pointer_index_slot_path(slot.other()),
                "the ref pointer index",
                "--pointer-index",
                |bytes| {
                    let replay = crate::refs::decode_pointer_index_records(bytes)?;
                    Ok((replay.trailing_partial_bytes, replay.tail_offset))
                },
            ) {
                retired_slot_tails.push(note);
            }
        }
        Err(PrikkError::AmbiguousGenerationLog(message)) => {
            ambiguity.pointer_index.get_or_insert(message);
        }
        Err(err) => {
            damage.pointer_index.get_or_insert(err.to_string());
        }
    };
    match resolve_or_deduce(
        layout,
        &layout.received_index_generation_log_path(),
        &layout.received_index_slot_path(ContainerSlot::A),
        &layout.received_index_slot_path(ContainerSlot::B),
        "received-ref index has a damaged entry; no repair exists -- preserve the repository; the \
         way out is a copy of this repository's own `.prikk/` directory from a backup taken \
         before the damage",
        "the received index's generation log is lost, and its two slots fit two different \
         histories; run `prikk compact --received-index --keep-slot a|b --plan-only` to see \
         both slots and choose, or restore the repository's whole `.prikk/` from a backup \
         taken before the log was lost",
        &decode_received_index_entries_for_resolver,
        &fold_one_received_index_entry,
    ) {
        Ok((slot, _, _, deduced)) => {
            if let Some(deduced) = &deduced {
                notes.push(deduction_note(
                    "the received index",
                    "--received-index",
                    deduced,
                ));
            }
            if let Some(note) = retired_slot_tail(
                layout,
                &layout.received_index_slot_path(slot.other()),
                "the received index",
                "--received-index",
                |bytes| {
                    let replay =
                        crate::received::received_index::decode_received_index_records(bytes)?;
                    Ok((replay.trailing_partial_bytes, replay.tail_offset))
                },
            ) {
                retired_slot_tails.push(note);
            }
        }
        Err(PrikkError::AmbiguousGenerationLog(message)) => {
            ambiguity.received_index.get_or_insert(message);
        }
        Err(err) => {
            damage.received_index.get_or_insert(err.to_string());
        }
    };
    match resolve_or_deduce(
        layout,
        &layout.trust_policy_generation_log_path(),
        &layout.trust_policy_container_slot_path(ContainerSlot::A),
        &layout.trust_policy_container_slot_path(ContainerSlot::B),
        "trust policy container has a damaged snapshot; no repair exists -- preserve the \
         repository; the way out is a copy of this repository's own `.prikk/` directory from a \
         backup taken before the damage, then re-apply every trust change made since that backup",
        "the trust policy's generation log is lost, and its two slots fit two different \
         histories (one trusts a key the other has revoked); run `prikk compact --trust-policy \
         --keep-slot a|b --plan-only` to see both slots and choose, or restore the repository's \
         whole `.prikk/` from a backup taken before the log was lost, then re-apply every trust \
         change made since that backup",
        &decode_trust_policy_entries_for_resolver,
        &fold_one_trust_policy_entry,
    ) {
        Ok((slot, _, _, deduced)) => {
            if let Some(deduced) = &deduced {
                notes.push(deduction_note(
                    "the trust policy container",
                    "--trust-policy",
                    deduced,
                ));
            }
            if let Some(note) = retired_slot_tail(
                layout,
                &layout.trust_policy_container_slot_path(slot.other()),
                "the trust policy container",
                "--trust-policy",
                |bytes| {
                    let replay = crate::trust_index::decode_trust_policy_records(bytes)?;
                    Ok((replay.trailing_partial_bytes, replay.tail_offset))
                },
            ) {
                retired_slot_tails.push(note);
            }
        }
        Err(PrikkError::AmbiguousGenerationLog(message)) => {
            ambiguity.trust_policy.get_or_insert(message);
        }
        Err(err) => {
            damage.trust_policy.get_or_insert(err.to_string());
        }
    };
    (notes, damage, ambiguity, retired_slot_tails)
}

/// 0.51.0 step 1 Part B item 4: a compacting container's own retired (non-live) slot, read whole
/// (`retired-slot-tail-check`, declared), to report a tail a cut-short compaction left there --
/// `None` when the retired slot has no tail (the overwhelmingly common case: no compaction was cut
/// short, or none has ever run and the slot is simply empty).
fn retired_slot_tail(
    layout: &RepositoryLayout,
    retired_slot_path: &std::path::Path,
    container_label: &'static str,
    compact_flag: &'static str,
    decode_raw: impl Fn(&[u8]) -> Result<(usize, usize)>,
) -> Option<RetiredSlotTailNote> {
    #[cfg(test)]
    let _whole_read_scope =
        crate::foundation::fsutil::whole_read_guard::declare("retired-slot-tail-check");
    let relative = layout.repository_relative(retired_slot_path).ok()?;
    let bytes = crate::foundation::fsutil::read_file_if_exists(
        layout.repository_mutation_root(),
        &relative,
    )
    .ok()?
    .unwrap_or_default();
    let (trailing_partial_bytes, tail_offset) = decode_raw(&bytes).ok()?;
    if trailing_partial_bytes == 0 {
        return None;
    }
    Some(RetiredSlotTailNote {
        container_label,
        trailing_partial_bytes,
        tail_offset,
        compact_flag,
    })
}

fn deduction_note(
    container_label: &'static str,
    compact_flag: &'static str,
    deduced: &crate::foundation::generation::DeducedFromContent,
) -> GenerationLogDeductionNote {
    GenerationLogDeductionNote {
        container_label,
        deduced_slot: deduced.slot.as_str(),
        reason: deduced.reason.explain(),
        compact_flag,
    }
}

/// RFC 164 Rule B: one Rule-A-covered file's own tail/damage status, from a direct, standalone read
/// (never gated behind whatever else happens to touch the file first). A tail alone never fails
/// `verify` -- "a repository whose only findings are tails still exits 0" (Rule B) -- `interior_
/// damage`, unlike a tail, does.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AppendedFileTailStatus {
    /// A stable, human-readable label naming the file -- also its `--format json` key.
    pub label: &'static str,
    /// Trailing bytes after the last sound record, when the file ends at one (RFC 162 rule 3,
    /// extended to this file by RFC 164 Rule A). `0` for a file with no tail.
    pub trailing_partial_bytes: usize,
    /// The byte offset where `trailing_partial_bytes` begins. Only meaningful when
    /// `trailing_partial_bytes != 0`.
    pub tail_offset: usize,
    /// Set when this file's own decode found a `Failed` record outcome that is not the trailing
    /// tail above -- a sound record follows the damage, so RFC 164 Rule A keeps it interior damage,
    /// not a tail. The message is the first such outcome's own, naming its offset.
    pub interior_damage: Option<String>,
}

/// RFC 164 Addendum 1 (N7): one persisted object type's own container's trailing partial byte count
/// (its "short tail"). A tail alone never fails `verify` -- interior damage on an object container is
/// reported through `object_interrupted_appends`/the object's own item outcome instead, unchanged;
/// this struct exists only to give the tail count itself a reported line, where before N7 nothing did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ObjectContainerTailStatus {
    /// Which persisted object type this container holds.
    pub object_type: ObjectType,
    /// Trailing bytes after the last sound record. `0` for a container with no tail.
    pub trailing_partial_bytes: usize,
}

/// RFC 164 Rule E: a stored object's own reference to something missing, when the object making the
/// reference is not itself reachable from committed state (a ref, a received pointer, a queued
/// patch, or a sealed block reached from them -- see `verify/reachability.rs`) -- a harmless
/// remnant, not damage. `verify` does not fail over this, and no command removes it in 0.49.0
/// (RFC 164 §5). Reachability is recomputed fresh on every run, so an object that becomes reachable
/// later (a new branch created over it, say) is reclassified as damage on the very next run.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UnreferencedRemnant {
    /// The object making the dangling reference.
    pub owner_object_id: ObjectId,
    /// The owning object's own type.
    pub owner_object_type: ObjectType,
    /// What role the missing object plays for the owner (e.g. "parent block", "block patch",
    /// "snapshot blob").
    pub missing_role: String,
    /// The missing object's expected type.
    pub missing_object_type: ObjectType,
    /// The missing object's id.
    pub missing_object_id: ObjectId,
}

/// 0.54.0 B1 (RFC 164 Rule E, a second consumption site of the same `reachable` computation): a
/// stored object that nothing in committed state reaches -- the identical "nothing reaches it"
/// test `UnreferencedRemnant` already uses for a *reference*, now applied to the object itself.
/// Originally `Block`/`RefState` only; **0.56.0 step 3h (#9) widens it to `Patch` and `Blob`
/// too** -- a rolled-back or `received remove`d patch (its Block still held), a claimless
/// accepted patch, or a refused or crashed import's leftover objects are counted here, where
/// before this round they were invisible to both `verify` and `doctor`. For `Block`/`RefState`,
/// recording here also means this object's own publication-trust check is skipped (nothing is
/// pushed into `PublicationTrustVerifier::issues`), so it no longer fails `verify` on that count.
/// `Patch` and `Blob` have no publication-trust concept to skip in the first place (DC-78 §D2,
/// `trust.rs`'s own doc) -- for them, this is purely a presence record, with no trust-check side
/// effect either way; its bytes stay, and no command removes them.
///
/// The security property this preserves, in one sentence: trust never becomes "unreachable, so
/// ignored" through a crafted pointer (`reachable` is built forward from this repository's own
/// committed roots only -- `verify/reachability.rs`'s own module doc), and never becomes
/// "reachable" through an object's own claims (expansion only ever follows a field read out of an
/// object already in `reached`). An object recorded here is reclassified as reachable (and, for
/// `Block`/`RefState`, its trust checked again) on the very next run if something starts naming
/// it, the same as `UnreferencedRemnant`'s own reachability is recomputed fresh every time.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UnreachedObject {
    /// The unreached object's own id.
    pub object_id: ObjectId,
    /// The unreached object's own type -- `Block`, `RefState`, `Patch` or `Blob` (0.56.0 step 3h
    /// widened this from `Block`/`RefState` only).
    pub object_type: ObjectType,
}

impl UnreachedObject {
    /// Whether this kind of object has a publication trust to check at all. A Block or a RefState is published under a seal; a
    /// Patch or a Blob is not, so for those the warning must not say a trust "was not checked" (0.57.0 step 3, S5b: a blob a
    /// `prikk uncommit` leaves behind is one).
    #[must_use]
    pub fn has_publication_trust(&self) -> bool {
        matches!(self.object_type, ObjectType::Block | ObjectType::RefState)
    }
}

/// Two paths of a sealed block's state that collide under this version's collision rule (0.57.0 U3b); see
/// [`RepositoryVerification::sealed_path_collisions`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SealedPathCollision {
    /// The first tip block whose state holds both paths.
    pub block_id: ObjectId,
    /// The path met first.
    pub first_path: String,
    /// The path met second.
    pub second_path: String,
    /// How many tip blocks (reached, with no block deriving its state from them: one per branch that still holds the pair) hold it.
    pub blocks: usize,
}

impl SealedPathCollision {
    /// The one warning sentence `verify` and `doctor` share: both paths (escaped), what is and is not affected, and the way out.
    #[must_use]
    pub fn warning(&self) -> String {
        let first = prikk_error::escape_non_ascii(&self.first_path);
        let second = prikk_error::escape_non_ascii(&self.second_path);
        format!(
            "the sealed tip block {block} (and {more} other tip(s) like it) holds two paths that are one name under this version's Unicode \
             case folding and normalization: {first} and {second}. The history is valid and `verify` is not failing it, but \
             `extract`, `checkout` and `branch switch` will refuse to write both, because a case-insensitive or normalizing \
             file system would make them one file. Rename one: `prikk mv {second} <new name>`, then `commit` and `seal`",
            block = self.block_id,
            more = self.blocks.saturating_sub(1),
        )
    }
}

/// A stored patch naming a non-ASCII path in a format-6 or format-7 repository (0.57.0 U3); see
/// [`RepositoryVerification::non_ascii_paths_in_old_format`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct NonAsciiPathInOldFormat {
    /// The patch whose operations name the path.
    pub patch_id: ObjectId,
    /// The first non-ASCII path it names.
    pub path: String,
    /// The repository's format number (6 or 7).
    pub repository_format: u32,
}

impl NonAsciiPathInOldFormat {
    /// The one warning sentence `verify` and `doctor` both give for the repository's findings (`count` of them, this one
    /// first): the path, the format, the fix, and why it is a warning and not a failure.
    #[must_use]
    pub fn warning(&self, count: usize) -> String {
        let others = match count {
            0 | 1 => String::new(),
            more => format!(" (and {} more patch(es) like it)", more - 1),
        };
        format!(
            "this format-{format} repository holds the non-ASCII path {path} in patch {patch}{others}, which format {format} does \
             not admit; it reads fine here, but a prikk older than this one would meet history it cannot read. Run `prikk \
             format upgrade` to move it to format 10, after which an older prikk refuses the repository cleanly instead (and \
             cannot open it at all)",
            format = self.repository_format,
            path = prikk_error::escape_non_ascii(&self.path),
            patch = self.patch_id,
        )
    }
}

/// RFC 164 Rule E: `reachable`, `remnants` and `unreached` threaded together purely to keep the
/// surrounding functions' own argument counts low (`clippy::too_many_arguments`). `reachable` is
/// shared, read-only state computed once per `verify` run; `remnants` and `unreached` each
/// accumulate this run's own findings, at their own, separate consumption sites (a dangling
/// *reference*, and the object itself).
pub(crate) struct ReachabilityClassifier<'a> {
    pub(crate) reachable: &'a std::collections::BTreeSet<ObjectId>,
    /// The subset of `reachable` a **local** root reaches (0.60.0 J-2b): an object in `reachable` and not here is reached only from `remotes/` refs.
    pub(crate) locally_reached: &'a std::collections::BTreeSet<ObjectId>,
    /// What only closed branches reach (0.66.0), with the branch's name.
    pub(crate) closed_only: &'a std::collections::BTreeMap<ObjectId, String>,
    pub(crate) remnants: &'a mut Vec<UnreferencedRemnant>,
    pub(crate) unreached: &'a mut Vec<UnreachedObject>,
    /// 0.71.0 Series 3c: what a record of the trust chain names, and what that reaches (a retirement's point). With `locally_reached`, the objects something local stands behind.
    pub(crate) trust_reached: &'a std::collections::BTreeSet<ObjectId>,
    /// Whether the reachability walk finished (`Reachability::incomplete` is `None`): if it did not, nothing is excused (an object it could not read may be what reaches the block).
    pub(crate) walk_finished: bool,
    /// 0.71.0 Series 3c: `Some` only for `verify`'s own scan: a Block nothing local reaches whose checkpoint does not describe it is a note there (pushed here), and a failure everywhere else
    /// (`None`: the advance check judges a delivery by what `verify` will say once something local reaches it).
    pub(crate) received_notes: Option<&'a mut Vec<NotReplayedNote>>,
}

impl ReachabilityClassifier<'_> {
    /// What reaches `id` when **nothing local does** (and so it may be a note, not a failure, when it does not replay): a received ref, or nothing. `None` where something local reaches it, the walk did not finish, or this is not `verify`'s own scan.
    pub(crate) fn nothing_local_reaches(&self, id: &ObjectId) -> Option<NotReplayedReachedBy> {
        self.received_notes.as_ref()?;
        crate::not_replayed::what_reaches(
            id,
            [self.reachable, self.locally_reached, self.trust_reached],
            self.walk_finished,
        )
    }
}

/// A `Merge` block (DC-75) whose recorded `merge_baseline_block_id` is not a common ancestor of its
/// two parents. Precision note: this checks *validity* (is the claim even a common ancestor), not
/// *nearest-ness* (is it the single nearest one) — a merge legitimately sealed against an older-than-
/// necessary common ancestor is unusual but not what this finding is for; a baseline that is not a
/// common ancestor at all can only arise from a forged or corrupted field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeBaselineDivergence {
    /// The `Merge` block whose recorded baseline failed re-derivation.
    pub block_id: ObjectId,
    /// The recorded (claimed) baseline.
    pub recorded_baseline: ObjectId,
    /// The block's mainline parent.
    pub mainline_parent_id: ObjectId,
    /// The block's secondary parent.
    pub secondary_parent_id: ObjectId,
}

/// RFC 162 rule 2: an object a queued patch's own operations reference, that cannot be read. What
/// used to be classified by index membership (RFC 160 F3 Addendum 1, since replaced) is now
/// classified by connectivity: this is the finding that names the referencing work directly, rather
/// than reclassifying the referenced object's own (possibly unparseable) container frame.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ConnectivityIssue {
    /// The object that could not be read.
    pub object_id: ObjectId,
    /// Its expected type.
    pub object_type: ObjectType,
    /// The work that references it (e.g. `"queued patch <id> in active session <name>"`).
    pub referencing_work: String,
    /// Why it could not be read: `"missing"`, or the read error's own message.
    pub problem: String,
    /// The active session the referencing queued patch belongs to -- Addendum 1 fix 1: `doctor`
    /// scopes its own `DoctorIssue` for this finding to this active session
    /// (`DoctorIssue::for_active_session`), the same way every other per-active-session finding is
    /// scoped, rather than refusing every active session's repair over one session's own damage.
    pub active_session: std::ffi::OsString,
}

/// One active-WAL record whose sequence did not strictly increase over the previous record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveWalOrderingIssue {
    /// Zero-based position of the offending record within the replayed WAL.
    pub index: usize,
    /// Sequence of the previous record.
    pub previous_seq: u64,
    /// Sequence of the offending record (not greater than `previous_seq`).
    pub seq: u64,
}

impl RepositoryVerification {
    /// Return true when any stage in [`VerificationStage::ALL`] did not evaluate cleanly — either its
    /// own check raised an error (`Failed`) or a dependency's non-evaluation prevented it from running
    /// at all (`NotEvaluated`). A repository whose verification did not run to completion is not
    /// verified, regardless of what the stages that did run found. Checked first, ahead of every
    /// finding-specific predicate below: those predicates' own backing data can itself be incomplete
    /// precisely because a stage failed, so this is the more fundamental question.
    ///
    /// **Does not, by itself, cover item-level defects (DC-95 Stage 2 Level 2)** — the `Objects`
    /// stage evaluates cleanly (`Evaluated`) even when one of its items individually failed, since
    /// item containment means a bad object no longer aborts the whole stage. See
    /// [`Self::has_item_failure`] for that question. **Neither this predicate, nor
    /// `has_item_failure`, nor any other single predicate on this type answers "would `prikk
    /// verify` refuse this repository"** — that question has nine conditions, not two, declared
    /// once in `prikk-cli`'s own `VERDICT_CONDITIONS` (RFC 118 stage 5) and read by both the exit
    /// code and `--format json`. A `has_blocking_defect()` combining only these two used to exist
    /// here and was removed (RFC 118 stage 5): it had no caller, and its doc claimed to be "the
    /// yes/no answer" while silently excluding publication-trust, commit-index, lifecycle-cache,
    /// active-WAL-ordering, merge-baseline, and ref-publication issues — exactly the shape of claim
    /// this project has spent a month removing.
    #[must_use]
    pub fn has_stage_failure(&self) -> bool {
        self.stage_outcomes
            .iter()
            .any(|outcome| outcome.status.is_blocking())
    }

    /// Return true when any individual item did not evaluate cleanly (DC-95 Stage 2 Level 2) — a
    /// Phase A object whose own check failed, a Phase B `CurrentV6` Block whose state-root check
    /// failed or could not be attempted because its own state-derivation parent did not evaluate,
    /// or a ref (its pointer file, log file, or classification) that failed. Item containment means
    /// these no longer make [`Self::has_stage_failure`] true: the owning stage itself completed, so
    /// this is a genuinely separate question, not a more detailed view of the same one. The backing
    /// `Vec`s are empty (not merely all-`Evaluated`) when their owning stage itself did not
    /// evaluate — this method reads that case as `false`, same as every other item-backed predicate
    /// in this type; `has_stage_failure` is what is already true for it.
    #[must_use]
    pub fn has_item_failure(&self) -> bool {
        self.object_outcomes
            .iter()
            .any(|outcome| matches!(outcome.status, ObjectItemStatus::Failed { .. }))
            || self
                .block_state_outcomes
                .iter()
                .any(|outcome| outcome.status.is_failure())
            || self
                .pointer_outcomes
                .iter()
                .any(|outcome| matches!(outcome.status, crate::refs::RefFileStatus::Failed { .. }))
            || self
                .log_outcomes
                .iter()
                .any(|outcome| matches!(outcome.status, crate::refs::RefFileStatus::Failed { .. }))
            || self
                .ref_item_outcomes
                .iter()
                .any(|outcome| matches!(outcome.status, crate::refs::RefItemStatus::Failed { .. }))
            || self
                .wal_record_outcomes
                .iter()
                .any(|outcome| matches!(outcome.status, crate::wal::WalRecordStatus::Failed { .. }))
            || self
                .received_ref_item_outcomes
                .iter()
                .any(|outcome| matches!(outcome.status, RefItemStatus::Failed { .. }))
            || !self.connectivity_issues.is_empty()
            || self
                .appended_file_tails
                .iter()
                .any(|status| status.interior_damage.is_some())
    }

    /// Return true if the active WAL contained an incomplete trailing record. `None` (the WAL-replay
    /// stage did not evaluate) reads as false here — that condition is already surfaced, more
    /// precisely, by `has_stage_failure`.
    #[must_use]
    pub fn has_trailing_partial_wal(&self) -> bool {
        self.trailing_partial_wal_bytes.is_some_and(|n| n != 0)
    }

    /// Return true when all structurally verified publication objects also passed trust checks.
    #[must_use]
    pub fn has_publication_trust_issues(&self) -> bool {
        !self.publication_trust_issues.is_empty()
    }

    /// Return true when pointer/log state requires signer-backed recovery or manual intervention.
    #[must_use]
    pub fn has_blocking_ref_publication_issues(&self) -> bool {
        self.ref_publication_issues
            .iter()
            .any(|issue| issue.blocking)
    }

    /// Return true when a non-empty active WAL lacks valid ownership metadata. `None` (the
    /// active-WAL-metadata stage did not evaluate) reads as false here — see `has_trailing_partial_wal`.
    #[must_use]
    pub fn has_active_wal_metadata_integrity_issue(&self) -> bool {
        self.active_wal_metadata_status
            .as_ref()
            .is_some_and(ActiveWalMetadataStatus::has_integrity_issue)
    }

    /// Return true when an empty active WAL has stale local metadata debris. `None` reads as false —
    /// see `has_trailing_partial_wal`.
    #[must_use]
    pub fn has_active_wal_metadata_warning(&self) -> bool {
        self.active_wal_metadata_status
            .as_ref()
            .is_some_and(ActiveWalMetadataStatus::has_local_debris_warning)
    }

    /// Return true when the commit-witness classification found acknowledged damage, acknowledged
    /// loss, a substituted record, an unreadable witness over an unexplained tail, or ownership
    /// missing (RFC 166 §5 rows 4, 5, 6, 7, 9). `None` (the stage did not evaluate, or found no
    /// witness at all -- row NoWitness is 0.48.0's own unchanged rule 3, never worse) reads as false
    /// — see `has_trailing_partial_wal`. A sound WAL with no witness, a healthy witness, a pending
    /// witness, and a genuine crash tail (rows NoWitness, 1, 2, 3) are none of these.
    #[must_use]
    pub fn has_commit_witness_integrity_issue(&self) -> bool {
        use crate::commit_boundary::classification::Verdict;
        matches!(
            self.commit_witness_verdict,
            Some(
                Verdict::AcknowledgedDamage { .. }
                    | Verdict::AcknowledgedLoss { .. }
                    | Verdict::SubstitutedRecord { .. }
                    | Verdict::UnknownWithDamagedWitness
                    | Verdict::OwnershipMissing
            )
        )
    }

    /// Return true when the commit witness is damaged but the WAL it covers is wholly sound (RFC 166
    /// §5 row 8) -- nothing is at risk (the witness only ever decides tails), so this is a warning,
    /// not a refusal; `doctor --repair-tails` rebuilds it. `None` reads as false — see
    /// `has_trailing_partial_wal`.
    #[must_use]
    pub fn has_commit_witness_warning(&self) -> bool {
        matches!(
            self.commit_witness_verdict,
            Some(crate::commit_boundary::classification::Verdict::WitnessDamaged)
        )
    }

    /// Return true when the witness's own running hash (W3) disagrees (RFC 166 D4, row 10) -- a
    /// record strictly before the witness's own last acknowledged sequence was substituted for a
    /// different one after the fact, which W2 alone (row 6) cannot see. `None` (the check did not run
    /// -- not evaluated, or `commit_witness_verdict` was not `Healthy`) reads as false — see
    /// `has_trailing_partial_wal`.
    #[must_use]
    pub fn has_commit_witness_substituted_earlier_record(&self) -> bool {
        self.commit_witness_running_hash_agrees
            .is_some_and(|agrees| !agrees)
    }

    /// Return true when `.prikk/current-branch` could not be resolved (RFC 151 §2.1, A4). A
    /// warning, never a failure — see `has_trailing_partial_wal`.
    #[must_use]
    pub fn has_current_branch_warning(&self) -> bool {
        self.current_branch_issue.is_some()
    }

    /// Return true when the commit-index cache disagrees with the worktree for at least one path.
    #[must_use]
    pub fn has_commit_index_divergence(&self) -> bool {
        !self.commit_index_divergences.is_empty()
    }

    /// Return true when the incremental lifecycle-state cache disagrees with an independent replay.
    #[must_use]
    pub fn has_lifecycle_cache_divergence(&self) -> bool {
        !self.lifecycle_cache_divergences.is_empty()
    }

    /// Return true when the active WAL contains an out-of-order or duplicate sequence.
    #[must_use]
    pub fn has_active_wal_ordering_issue(&self) -> bool {
        !self.active_wal_ordering_issues.is_empty()
    }

    /// Return true when a `Merge` block's recorded baseline is not a common ancestor of its parents
    /// (DC-75) — a false claim, from data corruption or tampering.
    #[must_use]
    pub fn has_merge_baseline_divergence(&self) -> bool {
        !self.merge_baseline_divergences.is_empty()
    }
}

/// Active-WAL ref metadata status derived during repository verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveWalMetadataStatus {
    /// Empty active WAL and no metadata.
    MissingForEmptyWal,
    /// Empty active WAL with stale but valid local metadata.
    ValidForEmptyWal {
        /// Ref recorded in the stale metadata.
        ref_name: String,
    },
    /// Empty active WAL with malformed local metadata.
    InvalidForEmptyWal {
        /// Parse or validation failure.
        reason: String,
    },
    /// Non-empty active WAL with valid ownership metadata.
    ValidForNonEmptyWal {
        /// Ref recorded in the active metadata.
        ref_name: String,
    },
    /// Non-empty active WAL missing required ownership metadata.
    MissingForNonEmptyWal,
    /// Non-empty active WAL with malformed ownership metadata.
    InvalidForNonEmptyWal {
        /// Parse or validation failure.
        reason: String,
    },
}

impl ActiveWalMetadataStatus {
    /// Return true when the status represents a repository-integrity issue.
    #[must_use]
    pub const fn has_integrity_issue(&self) -> bool {
        matches!(
            self,
            Self::MissingForNonEmptyWal | Self::InvalidForNonEmptyWal { .. }
        )
    }

    /// Return true when the status represents local debris on an otherwise empty active WAL.
    #[must_use]
    pub const fn has_local_debris_warning(&self) -> bool {
        matches!(
            self,
            Self::ValidForEmptyWal { .. } | Self::InvalidForEmptyWal { .. }
        )
    }
}

/// Threads stage outcomes, and (optionally) an early-halt decision, through `verify_repository`'s
/// pipeline (DC-95 Stage 2 Level 1's `--stop-on-first-error`, design §7 and §12.3).
struct StagePipeline {
    outcomes: Vec<StageOutcome>,
    stop_on_first_error: bool,
    halted_by: Option<VerificationStage>,
}

impl StagePipeline {
    fn new(stop_on_first_error: bool) -> Self {
        Self {
            outcomes: Vec::with_capacity(12),
            stop_on_first_error,
            halted_by: None,
        }
    }

    /// Attempt a stage with no real dependency beyond a possible earlier halt. Returns the value on
    /// success; `None` on failure, or if an earlier stage already halted the walk. A stage reached
    /// through `run` never has a real declared dependency (a stage that does is gated behind an
    /// `if`/`else` at its call site and reaches `not_evaluated` instead when ungated) -- so an
    /// already-halted walk is always reported as `Halted`, never a fabricated `NotEvaluated`.
    fn run<T>(&mut self, stage: VerificationStage, result: Result<T>) -> Option<T> {
        if let Some(halted_by) = self.halted_by {
            self.outcomes.push(StageOutcome {
                stage,
                status: StageStatus::Halted { after: halted_by },
            });
            return None;
        }
        match result {
            Ok(value) => {
                self.outcomes.push(StageOutcome {
                    stage,
                    status: StageStatus::Evaluated,
                });
                Some(value)
            }
            Err(err) => {
                self.outcomes.push(StageOutcome {
                    stage,
                    status: StageStatus::Failed {
                        message: err.to_string(),
                    },
                });
                if self.stop_on_first_error {
                    self.halted_by = Some(stage);
                }
                None
            }
        }
    }

    /// Record a stage that cannot run because `blocked_by` -- a real dependency -- did not evaluate.
    /// Always reports `blocked_by` as given, never substituted: a caller only reaches this method when
    /// `blocked_by`'s own stage failed to produce a usable value (DC-95 Stage 2 Level 1 implementation
    /// review v1 §4), so the claim is true of the dependency graph regardless of *why* `blocked_by`
    /// itself did not evaluate -- including when `blocked_by` was itself `Halted`, in which case this
    /// stage is transitively halted too, discoverable by following the chain rather than by this call
    /// reaching past its own real dependency to name an unrelated stage. `--stop-on-first-error` never
    /// originates a fresh halt here: every halt traces back to a `Failed` outcome from `run`, which
    /// already recorded it.
    fn not_evaluated(&mut self, stage: VerificationStage, blocked_by: VerificationStage) {
        self.outcomes.push(StageOutcome {
            stage,
            status: StageStatus::NotEvaluated { blocked_by },
        });
    }

    /// Record a stage whose own check cannot fail (a pure function, or one that already converts
    /// errors into findings) -- still subject to an earlier halt. Returns whether the stage should
    /// actually run its own work. Never a real dependency (see `run`), so an already-halted walk is
    /// `Halted`, not `NotEvaluated`.
    fn run_infallible(&mut self, stage: VerificationStage) -> bool {
        if let Some(halted_by) = self.halted_by {
            self.outcomes.push(StageOutcome {
                stage,
                status: StageStatus::Halted { after: halted_by },
            });
            false
        } else {
            self.outcomes.push(StageOutcome {
                stage,
                status: StageStatus::Evaluated,
            });
            true
        }
    }
}

/// Options controlling how `verify_repository` walks [`VerificationStage::ALL`] (DC-95 Stage 2
/// Level 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VerifyOptions {
    /// When true, stop at the first stage that fails or cannot evaluate, leaving every later stage
    /// `NotEvaluated` (naming the first halting stage) rather than continuing to accumulate.
    /// Preserves the pre-Stage-2 bounded-walk behavior for a large, badly-damaged repository where a
    /// full accumulating scan would be costly (design §7) -- unbounded growth is concentrated in the
    /// `Objects` stage's whole-store scan. Default `false` (full accumulation).
    pub stop_on_first_error: bool,
}

/// Verify a repository layout without modifying it, with the default options (full accumulation
/// across every stage in [`VerificationStage::ALL`]). See [`verify_repository_with_options`] for
/// `--stop-on-first-error`.
pub fn verify_repository(layout: &RepositoryLayout) -> Result<RepositoryVerification> {
    verify_repository_with_options(layout, VerifyOptions::default())
}

/// RFC 164 Rule B (RFC 165 R5 extends it to the ref log, an eighth row): every covered file's own
/// tail/damage status, read directly rather than through whichever writer or reader happens to touch
/// it first -- reads it, unconditionally, every time `verify` runs. Each read is independent; one
/// failing to open does not stop the others (an `Err` here becomes one row's own `interior_damage`,
/// naming what happened, the same "isolate and continue" discipline every other framed reader in this
/// codebase already has). The ref log's own tail and damage are mutually exclusive by construction
/// (`refs::ref_log_tail_status`'s own doc) -- unlike the seven Rule-A files, which report both
/// independently.
pub(crate) fn check_appended_file_tails(
    layout: &RepositoryLayout,
    ref_log: &Result<Option<DecodedRefLog>>,
) -> Result<Vec<AppendedFileTailStatus>> {
    let mut rows = Vec::with_capacity(10);

    match replay_trust_keys(layout) {
        Ok(replay) => rows.push(AppendedFileTailStatus {
            label: "trust keys",
            trailing_partial_bytes: replay.trailing_partial_bytes,
            tail_offset: replay.tail_offset,
            interior_damage: replay.record_outcomes.iter().find_map(|outcome| {
                match &outcome.status {
                    TrustKeyRecordStatus::Failed { message } => Some(message.clone()),
                    TrustKeyRecordStatus::Evaluated => None,
                }
            }),
        }),
        Err(error) => rows.push(AppendedFileTailStatus {
            label: "trust keys",
            trailing_partial_bytes: 0,
            tail_offset: 0,
            interior_damage: Some(error.to_string()),
        }),
    }

    match replay_trust_policy(layout) {
        Ok(replay) => rows.push(AppendedFileTailStatus {
            label: "trust policy",
            trailing_partial_bytes: replay.trailing_partial_bytes,
            tail_offset: replay.tail_offset,
            interior_damage: replay.record_outcomes.iter().find_map(|outcome| {
                match &outcome.status {
                    TrustPolicyRecordStatus::Failed { message } => Some(message.clone()),
                    TrustPolicyRecordStatus::Evaluated => None,
                }
            }),
        }),
        // 0.51.0 step 1 Part B item 5 (021's grade): an ambiguous generation log is not interior
        // damage -- nothing here failed to decode, the log simply names no slot and content cannot
        // decide between them either. `container_generation_ambiguity`/`PRIKK-DOCTOR-GENERATION-
        // LOG-AMBIGUOUS` already reports it; this row defers, decided by the typed variant, never
        // by matching the message text.
        Err(PrikkError::AmbiguousGenerationLog(_)) => rows.push(AppendedFileTailStatus {
            label: "trust policy",
            trailing_partial_bytes: 0,
            tail_offset: 0,
            interior_damage: None,
        }),
        Err(error) => rows.push(AppendedFileTailStatus {
            label: "trust policy",
            trailing_partial_bytes: 0,
            tail_offset: 0,
            interior_damage: Some(error.to_string()),
        }),
    }

    match replay_author_keys(layout) {
        Ok(replay) => rows.push(AppendedFileTailStatus {
            label: "author keys",
            trailing_partial_bytes: replay.trailing_partial_bytes,
            tail_offset: replay.tail_offset,
            interior_damage: replay.record_outcomes.iter().find_map(|outcome| {
                match &outcome.status {
                    AuthorKeyRecordStatus::Failed { message } => Some(message.clone()),
                    AuthorKeyRecordStatus::Evaluated => None,
                }
            }),
        }),
        Err(error) => rows.push(AppendedFileTailStatus {
            label: "author keys",
            trailing_partial_bytes: 0,
            tail_offset: 0,
            interior_damage: Some(error.to_string()),
        }),
    }

    match replay_received_index(layout) {
        Ok(replay) => rows.push(AppendedFileTailStatus {
            label: "received index",
            trailing_partial_bytes: replay.trailing_partial_bytes,
            tail_offset: replay.tail_offset,
            interior_damage: replay.record_outcomes.iter().find_map(|outcome| {
                match &outcome.status {
                    ReceivedIndexRecordStatus::Failed { message } => Some(message.clone()),
                    ReceivedIndexRecordStatus::Evaluated => None,
                }
            }),
        }),
        // 0.51.0 step 1 Part B item 5: the same deferral as the trust policy row above -- an
        // ambiguous generation log is not interior damage.
        Err(PrikkError::AmbiguousGenerationLog(_)) => rows.push(AppendedFileTailStatus {
            label: "received index",
            trailing_partial_bytes: 0,
            tail_offset: 0,
            interior_damage: None,
        }),
        Err(error) => rows.push(AppendedFileTailStatus {
            label: "received index",
            trailing_partial_bytes: 0,
            tail_offset: 0,
            interior_damage: Some(error.to_string()),
        }),
    }

    for (label, path) in [
        (
            "pointer index generation log",
            layout.ref_pointer_index_generation_log_path(),
        ),
        (
            "received index generation log",
            layout.received_index_generation_log_path(),
        ),
        (
            "trust policy generation log",
            layout.trust_policy_generation_log_path(),
        ),
    ] {
        match replay_generation_log(layout, &path) {
            Ok(replay) => rows.push(AppendedFileTailStatus {
                label,
                trailing_partial_bytes: replay.trailing_partial_bytes,
                tail_offset: replay.tail_offset,
                interior_damage: replay.record_outcomes.iter().find_map(|outcome| {
                    match &outcome.status {
                        GenerationRecordStatus::Failed { message } => Some(message.clone()),
                        GenerationRecordStatus::Evaluated => None,
                    }
                }),
            }),
            Err(error) => rows.push(AppendedFileTailStatus {
                label,
                trailing_partial_bytes: 0,
                tail_offset: 0,
                interior_damage: Some(error.to_string()),
            }),
        }
    }

    let ref_log_status = match ref_log {
        Ok(decoded) => ref_log_tail_status_of(decoded.as_ref()),
        Err(error) => Err(error.clone()),
    };
    match ref_log_status {
        Ok((trailing_partial_bytes, tail_offset, interior_damage)) => {
            rows.push(AppendedFileTailStatus {
                label: "ref log",
                trailing_partial_bytes,
                tail_offset,
                interior_damage,
            });
        }
        Err(error) => rows.push(AppendedFileTailStatus {
            label: "ref log",
            trailing_partial_bytes: 0,
            tail_offset: 0,
            interior_damage: Some(error.to_string()),
        }),
    }

    // 0.61.0 Series 2 part 5: the trust chain, the ninth row (always present, empty outside format 9).
    let (trailing_partial_bytes, tail_offset, interior_damage) =
        crate::trust_chain::container::tail_status(layout);
    rows.push(AppendedFileTailStatus {
        label: "trust chain",
        trailing_partial_bytes,
        tail_offset,
        interior_damage,
    });

    // 0.61.0 release prep P6: the chain's witness, the tenth row (always present, empty outside format 9).
    let (trailing_partial_bytes, tail_offset, interior_damage) =
        crate::trust_chain::witness::tail_status(layout);
    rows.push(AppendedFileTailStatus {
        label: "trust witness",
        trailing_partial_bytes,
        tail_offset,
        interior_damage,
    });

    // 0.63.0 Series 2 A3: the chain's anchor, the eleventh row (always present, empty outside format 10).
    let (trailing_partial_bytes, tail_offset, interior_damage) =
        crate::trust_chain::anchor::tail_status(layout);
    rows.push(AppendedFileTailStatus {
        label: "trust anchor",
        trailing_partial_bytes,
        tail_offset,
        interior_damage,
    });

    // 0.72.0 Series 3: the log of work taken back, the twelfth row (always present, empty outside format 12; a log that is missing at 12 is damage).
    let (trailing_partial_bytes, tail_offset, interior_damage) =
        crate::unaccepted_log::tail_status(layout);
    rows.push(AppendedFileTailStatus {
        label: "unaccepted log",
        trailing_partial_bytes,
        tail_offset,
        interior_damage,
    });

    Ok(rows)
}

/// Verify a repository layout without modifying it.
pub fn verify_repository_with_options(
    layout: &RepositoryLayout,
    options: VerifyOptions,
) -> Result<RepositoryVerification> {
    // RFC 111 §6.1: `verify` is read-only end to end (never calls `write_object` anywhere in its own
    // call graph, confirmed by RFC 111 Q1's inventory), so it takes one decoded index snapshot here,
    // once, instead of the O(N) per-object-read decode `FileObjectStore` used to pay.
    //
    // 0.59.0 RS2a -- **one ref view, taken first: the ref log, then the pointer index, then the object snapshots** (the reverse of the order
    // a publication writes them: RefState object, pointer, log record). Every stage below judges that one moment: a pointer this run reads
    // names a RefState that was durable when the pointer was written, so an object snapshot opened **after** the pointer read holds it, and
    // a publication that lands during the run shows as a pointer ahead of the log -- a lead, which F2 judges (in flight, finished,
    // interrupted) -- never as a pointer naming an object the run cannot see. Before this the snapshot was opened first and the pointer index
    // was read again by three stages, up to the whole run later.
    // 0.59.0 RS2c: **the active session's three stores come first, as one moment** (`active_view`), then the ref view below: a `commit` and a `seal`'s
    // drain write the WAL, the ref-name metadata and the witness in different orders, and these stages used to read them at three moments, the whole
    // object scan apart. The ref log, the pointer index and the snapshot that follow are at least as new as the queue they are compared with (a drain
    // follows its publish; a queued patch's object is durable before its WAL record).
    // 0.59.0 RS2e: the active lock, looked at first and again when the Objects stage ends. An object written after the ref view was read and not yet published
    // is "reached by nothing" to this run; if a writer held the active lock at either look, or the lock file changed between them, it is that writer's and
    // not a leftover, and the text form says so instead of "no command removes them" (`unreached_withheld` below).
    let lock_at_start = crate::commit_boundary::active_view::LockWatch::take(layout);
    let active_view = crate::commit_boundary::active_view::read_active_view(layout);
    let ref_log = read_and_decode_ref_log(layout, "verify-scan");
    let pointers_read = crate::refs::replay_pointer_index(layout);
    let object_store = ObjectReadSnapshot::open(layout)?;
    #[cfg(test)]
    crate::refs::view_hooks::run("verify-after-snapshot");
    // 0.59.0 RS2c: the stages that compare the snapshot with a store read **after** it (the Block containers the object scan reads live, the queue's
    // patches, the lifecycle cache a commit derives, another session's queue) look an id up through the fresh-on-miss reader: an id named by newer state
    // that the snapshot lacks is looked up once in the live index before it is called missing. A hit costs nothing.
    let fresh_store = crate::refs::PointerFreshReader::over(layout, &object_store);
    // RFC 108 §D3.4, increment 3b: propagated with `?`, unconditionally, the same footing as
    // `ObjectReadSnapshot::open` immediately above -- a repository whose `active/` root is not
    // enumerable at all is not a case any downstream stage could meaningfully evaluate either, and
    // `active_session_names` itself already tolerates the one case that must not hard-fail (`active/`
    // absent entirely, `Ok(vec![])`). Sourced from `RepositoryLayout::active_session_names`, the same
    // enumeration `unlock`/`doctor` already use -- never a second, independently derived count.
    let active_session_count = layout.active_session_names()?.len();
    let mut trust_verifier = PublicationTrustVerifier::new(layout);
    // 0.61.0 Series 2 part 4: a defective trust chain is found here, once, before any object is checked against the set it would derive.
    trust_verifier.check_chain();
    let mut pipeline = StagePipeline::new(options.stop_on_first_error);

    // RFC 167 D5: decoded once, here, ahead of both the stages below that each used to decode it
    // independently -- `Objects` (via `reachability::compute_reachable_object_ids`, added by RFC 164
    // Rule E, `03d3be22`) and `WalReplay` itself. That second decode of a possibly-hostile WAL was
    // the real cost behind the ~2x `verify` regression RFC 167's own design round measured: the
    // per-reader work budget (below, `wal::decode_records`) bounds *each* decode, but a second whole
    // decode still paid the bound twice. `WalReplay`'s own stage position, dependency bookkeeping and
    // reported outcome are unchanged -- only *when* the bytes are read moved, not what either stage
    // reports.
    // (0.59.0 RS2c: read at the top of this function, with the active session's other two stores, as one moment: `active_view`.)
    let default_wal_replay = active_view.replay;
    // 0.59.0 RS2d: the active view's exhausted case -- the queue was still changing on the last bounded read and another running process holds the
    // active lock. The queue stages then classify nothing (they would classify a mixture), and the run reports the publication in flight.
    let queue_in_flight = active_view.unsettled;
    let queue_owner = match &active_view.metadata {
        Ok(ActiveRefMetadata::Valid(owner)) => Some(owner.clone()),
        _ => None,
    };
    // 0.49.0 step 5, D11/U3: a test-only, env-gated control for the command-level row
    // (`verify_hashes_a_hostile_wal_within_k_times_its_size`'s own control, kept as code this round
    // rather than only verified by hand): setting this variable re-decodes the default WAL a second
    // time, reproducing the exact RFC 167 D5 regression, so the row's own test can assert it goes
    // red without editing this function. Inert unless both `cfg(test)` and the variable are set;
    // compiled into no shipped binary.
    #[cfg(test)]
    if std::env::var_os("PRIKK_VERIFY_TEST_FORCE_SECOND_WAL_DECODE").is_some() {
        let _ = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME).replay();
    }

    // Stage: Objects. No upstream stage dependency. `trust_verifier` is mutated by reference and its
    // state survives a `Failed` outcome here, since it lives in this function's own frame rather than
    // inside `verify_objects` -- reused safely by RefUpdateSchemaTrust and PublicationReclassification
    // below (DC-95 Stage 2 Step 0 §3: `PublicationTrustVerifier` cannot manufacture a false "trusted"
    // result from partial evaluation).
    // 0.66.0: the branches whose records may be set aside, asked once, before any record is judged. A pointer index that cannot be read
    // closes nothing, and the stages below say what is wrong with it.
    let closed = reachability::closed_branches(&fresh_store, &pointers_read, |envelope| {
        trust_verifier.counts(envelope)
    })
    .unwrap_or_default();
    let object_summary = pipeline.run(
        VerificationStage::Objects,
        verify_objects(
            layout,
            &fresh_store,
            &mut trust_verifier,
            default_wal_replay.as_ref().ok(),
            &pointers_read,
            &closed,
        ),
    );
    let objects_evaluated = object_summary.is_some();
    let writer_during_objects = lock_at_start.writer_until(
        &crate::commit_boundary::active_view::LockWatch::take(layout),
    );
    let object_interrupted_appends = object_summary
        .as_ref()
        .map(|summary| summary.interrupted_appends.clone())
        .unwrap_or_default();
    let object_container_tails = object_summary
        .as_ref()
        .map(|summary| {
            summary
                .object_container_tails
                .iter()
                .map(
                    |&(object_type, trailing_partial_bytes)| ObjectContainerTailStatus {
                        object_type,
                        trailing_partial_bytes,
                    },
                )
                .collect()
        })
        .unwrap_or_default();
    let unreferenced_remnants = object_summary
        .as_ref()
        .map(|summary| summary.unreferenced_remnants.clone())
        .unwrap_or_default();
    let unreached_objects = object_summary
        .as_ref()
        .map(|summary| summary.unreached_objects.clone())
        .unwrap_or_default();
    let not_replayed_notes = object_summary
        .as_ref()
        .map(|summary| summary.not_replayed_notes.clone())
        .unwrap_or_default();
    // A Block or a RefState (not a Patch or a Blob) that nothing reaches, seen while another process held the active lock: a publication in flight.
    #[cfg(test)]
    crate::refs::view_hooks::run("verify-after-objects");
    let has_unreached_publishable = unreached_objects
        .iter()
        .any(|object| !UnreachedContent::counts(object.object_type));
    // The F2 pattern for what the two looks cannot see (a writer that started after the first look and was done before the second leaves a lock file
    // at neither): the unreached Block or RefState is read **again** against the pointers as they are now. One that something now reaches was
    // published while this run read it -- a writer's, not a leftover. Only runs that found such an object pay for it.
    let published_since = has_unreached_publishable
        && writer_during_objects.is_none()
        && crate::refs::replay_pointer_index(layout).is_ok_and(|pointers| {
            reachability::compute_reachable_object_ids(
                layout,
                &fresh_store,
                default_wal_replay.as_ref().ok(),
                &Ok(pointers),
            )
            .is_ok_and(|reached| {
                unreached_objects
                    .iter()
                    .filter(|object| !UnreachedContent::counts(object.object_type))
                    .any(|object| reached.contains(&object.object_id))
            })
        });
    // A pointer's RefState that the object index does not hold has two causes (0.71.0 Series 3f): no container holds a record of it (no command restores it: the sound copy), or a container
    // holds it and the index lost the entry (`doctor --repair-index` restores it). Asked only for the pointers that are missing.
    let missing_ref_states: Vec<ObjectId> = pointers_read
        .as_ref()
        .map(|replay| {
            replay
                .entries
                .iter()
                .filter(|entry| {
                    !object_store.contains_object(ObjectType::RefState, entry.ref_state_id)
                })
                .map(|entry| entry.ref_state_id)
                .collect()
        })
        .unwrap_or_default();
    let ref_state_index_lost = missing_ref_states
        .iter()
        .any(|id| crate::object_store::object_index_lost_it(layout, *id));
    let ref_state_missing = missing_ref_states
        .iter()
        .any(|id| !crate::object_store::object_index_lost_it(layout, *id));
    let ref_tmp_non_file = crate::refs::ref_tmp_finding(layout).map(|(name, kind)| RefTmpNonFile {
        name,
        removable: kind == crate::refs::RefTmpEntryKind::EmptyDirectory,
    });
    let unreached_withheld =
        has_unreached_publishable && (writer_during_objects.is_some() || published_since);
    let non_ascii_paths_in_old_format = object_summary
        .as_ref()
        .map(|summary| summary.non_ascii_paths_in_old_format.clone())
        .unwrap_or_default();
    let sealed_path_collisions = object_summary
        .as_ref()
        .map(|summary| summary.sealed_path_collisions.clone())
        .unwrap_or_default();
    let trailing_partial_object_index_bytes = object_summary
        .as_ref()
        .map(|summary| summary.trailing_partial_index_bytes);
    let object_index_interior_damage = object_summary
        .as_ref()
        .map(|summary| summary.index_interior_damage);
    let (
        object_outcomes,
        block_state_outcomes,
        checked_objects,
        checked_blocks,
        checked_rollback_blocks,
        checked_sealed_rollback_patches,
        merge_baseline_divergences,
        block_seals,
        block_sealers,
        mut signature_envelope_issues,
    ) = match object_summary {
        Some(summary) => {
            let counts = phase_a_counts(&summary.item_outcomes)?;
            (
                summary.item_outcomes,
                summary.topological_outcomes,
                Some(counts.objects),
                Some(counts.blocks),
                Some(counts.rollback_blocks),
                Some(counts.rollback_patches),
                summary.merge_baseline_divergences,
                summary.block_seals,
                summary.block_sealers,
                summary.signature_issues,
            )
        }
        None => (
            Vec::new(),
            Vec::new(),
            None,
            None,
            None,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        ),
    };
    // 0.61.0 Series 1 part 4: read the names once, here; a listing that cannot be made reports nothing (the stages above are what fail on a damaged directory).
    let temp_files = crate::foundation::temp_files::scan_temp_files(layout).unwrap_or_default();

    // Stage: Refs. No upstream stage dependency.
    #[cfg(test)]
    crate::test_gates::existence_report::record(layout);
    let ref_verification = pipeline.run(
        VerificationStage::Refs,
        verify_refs_with_pointers(layout, &ref_log, &pointers_read),
    );

    // Stage: ReceivedRefs (RFC 115 Stage 3 §6). No upstream stage dependency -- reads the received
    // index and the object store directly, the same footing `Refs` has.
    let received_ref_item_outcomes = pipeline
        .run(
            VerificationStage::ReceivedRefs,
            verify_received_refs(layout, &object_store),
        )
        .unwrap_or_default();

    // Stage: LocalTagTrust (DC-78 verify-local-tag-publication-trust v2 amendment). No upstream stage
    // dependency -- same footing as ReceivedRefs above: enumerates local tag refs directly via
    // `RefStore::list_ref_pointers` instead of reading `Refs`' own output, so `verify_refs` never sees
    // `trust_verifier` (the escalation this stage exists to resolve found a caller of `verify_refs`,
    // `ensure_no_incomplete_publication`, that is not `prikk verify` and must not pay for this).
    // Shares `trust_verifier` with `Objects`/`RefUpdateSchemaTrust`, so an untrusted local Tag surfaces
    // through the identical `publication_trust_issues` path those two already report through.
    let local_tag_trust_evaluated = pipeline
        .run(
            VerificationStage::LocalTagTrust,
            verify_local_tag_publication_trust(&pointers_read, &object_store, &mut trust_verifier),
        )
        .is_some();

    // Stage: RefUpdateSchemaTrust. Depends on Refs for the envelope list.
    let ref_update_schema_trust_evaluated = if let Some(rv) = &ref_verification {
        pipeline
            .run(
                VerificationStage::RefUpdateSchemaTrust,
                (|| -> Result<()> {
                    for envelope in &rv.ref_update_envelopes {
                        crate::format::validate_read_schema(layout.format(), envelope)?;
                        // 0.66.0: a closed branch's own log record is reached by that branch alone.
                        let name = RefUpdatePayload::decode_canonical(&envelope.canonical_payload)
                            .ok()
                            .map(|update| update.ref_name)
                            .filter(|name| closed.contains_key(name));
                        match name {
                            Some(name) => trust_verifier.verify_set_aside(envelope, &name)?,
                            None => trust_verifier.verify(envelope)?,
                        };
                    }
                    Ok(())
                })(),
            )
            .is_some()
    } else {
        pipeline.not_evaluated(
            VerificationStage::RefUpdateSchemaTrust,
            VerificationStage::Refs,
        );
        false
    };

    let refs_evaluated = ref_verification.is_some();
    let queue_in_flight_issue = queue_in_flight.map(|pid| {
        ref_publication::in_flight_issue(queue_owner.as_deref().unwrap_or("the active queue"), pid)
    });
    let (
        checked_refs,
        checked_ref_log_records,
        mut ref_publication_issues,
        refs_signature_envelope_issues,
        pointer_outcomes,
        log_outcomes,
        ref_item_outcomes,
        trailing_partial_pointer_index_bytes,
    ) = match ref_verification {
        Some(rv) => (
            Some(rv.pointer_count),
            Some(rv.log_record_count),
            rv.publication_issues,
            rv.signature_envelope_issues,
            rv.pointer_outcomes,
            rv.log_outcomes,
            rv.ref_item_outcomes,
            Some(rv.trailing_partial_pointer_index_bytes),
        ),
        None => (
            None,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            None,
        ),
    };

    let unreached_issue = (unreached_withheld && queue_in_flight_issue.is_none()).then(|| {
        ref_publication::in_flight_issue_for(
            queue_owner.as_deref().unwrap_or("the active queue"),
            writer_during_objects.flatten(),
        )
    });
    ref_publication_issues.extend(queue_in_flight_issue);
    ref_publication_issues.extend(unreached_issue);

    // Stage: WalReplay. No upstream stage dependency. The decode itself already happened, above
    // (RFC 167 D5) -- this only hands the already-computed result to the pipeline at this stage's
    // original position, so every downstream `Depends on WalReplay` comment below still reads true.
    let replay = pipeline.run(VerificationStage::WalReplay, default_wal_replay);

    // Stage: WalPersistence. Depends on WalReplay.
    let persisted_wal_patches = if let Some(replay) = &replay {
        pipeline.run(
            VerificationStage::WalPersistence,
            verify_wal_persistence(&fresh_store, &replay.records),
        )
    } else {
        pipeline.not_evaluated(
            VerificationStage::WalPersistence,
            VerificationStage::WalReplay,
        );
        None
    };

    // Stage: RollbackDrafts. Depends on WalReplay.
    let checked_rollback_draft_records = if let Some(replay) = &replay {
        pipeline.run(
            VerificationStage::RollbackDrafts,
            verify_rollback_draft_wal_records(&replay.records),
        )
    } else {
        pipeline.not_evaluated(
            VerificationStage::RollbackDrafts,
            VerificationStage::WalReplay,
        );
        None
    };

    // Stage: WalRecordSchema. Depends on WalReplay.
    if let Some(replay) = &replay {
        pipeline.run(
            VerificationStage::WalRecordSchema,
            (|| -> Result<()> {
                for record in &replay.records {
                    crate::format::validate_read_schema(layout.format(), &record.envelope)?;
                    signature_envelope_issues.extend(classify_signature_envelope(
                        &record.envelope,
                        SignatureEnvelopeSource::ActiveWal {
                            sequence: record.seq,
                            object_id: record.envelope.object_id(),
                        },
                    )?);
                }
                Ok(())
            })(),
        );
        // Matches the pre-Level-1 merge order (Objects, then WAL, then Refs) -- deferred until here,
        // after the WAL per-record loop's own contributions, rather than appended immediately after
        // the Refs stage above, purely to preserve that existing, asserted-on order.
        signature_envelope_issues.extend(refs_signature_envelope_issues);
    } else {
        pipeline.not_evaluated(
            VerificationStage::WalRecordSchema,
            VerificationStage::WalReplay,
        );
        signature_envelope_issues.extend(refs_signature_envelope_issues);
    }

    // Stage: ActiveWalMetadata. Depends on WalReplay.
    let active_wal_metadata_status = if let Some(replay) = &replay {
        pipeline.run(
            VerificationStage::ActiveWalMetadata,
            if queue_in_flight.is_some() {
                Ok(ActiveWalMetadataStatus::MissingForEmptyWal)
            } else {
                active_view.metadata.map(|metadata| {
                    active_wal_metadata_status_of(metadata, replay.records.is_empty())
                })
            },
        )
    } else {
        pipeline.not_evaluated(
            VerificationStage::ActiveWalMetadata,
            VerificationStage::WalReplay,
        );
        None
    };

    // Stage: CommitWitness (RFC 166 D3/D6). Depends on WalReplay and ActiveWalMetadata -- reuses the
    // exact `ActiveRefMetadata` the latter already read (`active_ref_metadata_from_wal_metadata_status`
    // converts its own `ActiveWalMetadataStatus` back losslessly) rather than reading the ownership
    // file a second time, the same "one read, shared" reasoning `trust_is_valid` uses just below.
    let commit_witness_stage_result =
        if let (Some(replay), Some(wal_metadata_status)) = (&replay, &active_wal_metadata_status) {
            pipeline.run(
            VerificationStage::CommitWitness,
            (|| -> Result<(
                crate::commit_boundary::classification::Verdict,
                Option<bool>,
            )> {
                if queue_in_flight.is_some() {
                    return Ok((
                        crate::commit_boundary::classification::Verdict::NoWitness {
                            wal_otherwise_sound: true,
                            stale: false,
                        },
                        None,
                    ));
                }
                let owning_ref = active_ref_metadata_from_wal_metadata_status(wal_metadata_status);
                let witness = active_view.witness?;
                let verdict = crate::commit_boundary::classification::classify(
                    layout,
                    replay,
                    &owning_ref,
                    &witness,
                )?;
                // RFC 166 D4 (row 10): only meaningful on top of a `Healthy` D3 verdict -- W2 (the
                // last record's own frame hash, which D3 already checked) cannot see a *substituted
                // earlier* record; the running hash is the one check that chains every record
                // together, and only `verify` pays its O(WAL) cost.
                let running_hash_agrees = match (&verdict, &witness) {
                    (
                        crate::commit_boundary::classification::Verdict::Healthy { .. },
                        crate::commit_boundary::witness::WitnessState::Valid(record),
                    ) => Some(crate::commit_boundary::witness::verify_running_hash(
                        record, replay,
                    )?),
                    _ => None,
                };
                Ok((verdict, running_hash_agrees))
            })(),
        )
        } else {
            pipeline.not_evaluated(
                VerificationStage::CommitWitness,
                if replay.is_none() {
                    VerificationStage::WalReplay
                } else {
                    VerificationStage::ActiveWalMetadata
                },
            );
            None
        };
    let commit_witness_verdict = commit_witness_stage_result
        .as_ref()
        .map(|(verdict, _)| verdict.clone());
    let commit_witness_running_hash_agrees =
        commit_witness_stage_result.and_then(|(_, agrees)| agrees);
    // The classification answered "is anything published" for its own finding; the running hash's alone is asked here, only where it disagrees.
    let substituted_with_nothing_published = match commit_witness_verdict {
        Some(crate::commit_boundary::classification::Verdict::SubstitutedRecord {
            nothing_published,
            ..
        }) => nothing_published,
        _ => {
            commit_witness_running_hash_agrees == Some(false)
                && !crate::refs::ref_log_summary::something_is_published(layout).unwrap_or(true)
        }
    };

    // Stage: PublicationReclassification. Cannot run at all without Refs (needs `issues` to mutate),
    // WalReplay (needs `records`), or ActiveWalMetadata (needs `metadata`) -- `NotEvaluated`, naming
    // whichever of those three failed first, if any. Objects failing does *not* block this stage from
    // running: it only degrades `trust_is_valid` to a safe `false` (DC-95 Stage 2 Step 0 ruling §2-§3
    // -- an accumulator's emptiness means "none found" only if its producer ran to completion; reading
    // `trust_verifier.issues.is_empty()` alone would silently claim "proved" from an unrun check).
    match (&replay, refs_evaluated, &active_wal_metadata_status) {
        (Some(replay), true, Some(metadata)) => {
            let trust_is_valid = objects_evaluated && trust_verifier.issues.is_empty();
            pipeline.run(
                VerificationStage::PublicationReclassification,
                ref_publication::require_retained_evidence(
                    layout,
                    &replay.records,
                    metadata,
                    trust_is_valid,
                    &mut ref_publication_issues,
                ),
            );
        }
        _ => {
            let blocked_by = if replay.is_none() {
                VerificationStage::WalReplay
            } else if !refs_evaluated {
                VerificationStage::Refs
            } else {
                VerificationStage::ActiveWalMetadata
            };
            pipeline.not_evaluated(VerificationStage::PublicationReclassification, blocked_by);
        }
    }

    // Stage: CommitIndex. No upstream stage dependency; contained like any other fallible stage --
    // `commit_index::verify_divergence` does return `Result`, unlike `LifecycleCache`'s. An empty
    // `Vec` on `Failed`/`NotEvaluated` is safe here (unlike a count): the stage's own outcome above
    // already says whether "no divergences" was actually established.
    let commit_index = pipeline
        .run(
            VerificationStage::CommitIndex,
            verify_divergence(layout, || {
                let branch = crate::refs::current_branch(layout).ok()?;
                crate::commit_boundary::worktree_patch::commit_baseline_blobs(layout, &branch).ok()
            }),
        )
        .unwrap_or_default();

    // Stage: LifecycleCache. No upstream stage dependency; cannot fail by construction -- a replay
    // error is itself converted into a divergence entry rather than propagated (DC-95 Stage 1 round
    // 12). Still subject to an earlier halt under `--stop-on-first-error`.
    let lifecycle_cache_divergences = if pipeline.run_infallible(VerificationStage::LifecycleCache)
    {
        verify_lifecycle_cache_divergence(&fresh_store, layout)
    } else {
        Vec::new()
    };

    // Stage: WalOrdering. Depends on WalReplay; the check itself cannot fail (a pure function).
    let active_wal_ordering_issues = if let Some(replay) = &replay {
        if pipeline.run_infallible(VerificationStage::WalOrdering) {
            check_active_wal_ordering(&replay.records)
        } else {
            Vec::new()
        }
    } else {
        pipeline.not_evaluated(VerificationStage::WalOrdering, VerificationStage::WalReplay);
        Vec::new()
    };

    // Stage: ObjectConnectivity (RFC 162 rule 2). No upstream stage dependency -- enumerates every
    // active session itself, independently of `WalReplay`'s `DEFAULT_ACTIVE_NAME`-only replay.
    // Addendum 1 fix 4: `default`'s own replay is passed in rather than redone -- a second full
    // decode of the same (possibly hostile) WAL bytes was the real cost behind M5's regression, not
    // rule 3's own scan (measured: `wal::decode_records` hashes the identical byte count for shape B
    // on this commit and on `bb81b0fb` -- see the round's report).
    let connectivity_issues = pipeline
        .run(
            VerificationStage::ObjectConnectivity,
            verify_queued_patch_connectivity(layout, &fresh_store, replay.as_ref()),
        )
        .unwrap_or_default();

    // Stage: AppendedFileTails (RFC 164 Rule B). No upstream stage dependency -- reads all seven
    // Rule-A files directly, unconditionally.
    let appended_file_tails = pipeline
        .run(
            VerificationStage::AppendedFileTails,
            check_appended_file_tails(layout, &ref_log),
        )
        .unwrap_or_default();

    let checked_publication_trust_records =
        (objects_evaluated && ref_update_schema_trust_evaluated && local_tag_trust_evaluated)
            .then_some(trust_verifier.checked_records);

    // RFC 151 §2.1, A4: no upstream stage dependency, the same footing as `doctor`'s own
    // `push_current_branch_issue` -- reads `.prikk/current-branch` directly, unconditionally, and
    // never fails `verify` over an unusable default while `--ref` given explicitly still works.
    let current_branch_issue = crate::refs::current_branch(layout)
        .err()
        .map(|err| err.to_string());
    // Part D1: an absent pointer is never a warning (A4's own `current_branch_issue` above is
    // already `None` for it, since `current_branch` resolves rather than errors) -- this is the
    // separate, informational fact `print_verify_report` needs to tell it apart from a pointer that
    // exists and correctly names the unborn default, both of which resolve identically otherwise.
    let current_branch_absent = !crate::refs::current_branch_pointer_exists(layout)?;
    // 0.63.0: no stage dependency either -- one file's presence beside the marker's number.
    let anchor_not_read = crate::trust_chain::anchor::held_but_not_read(layout);
    // Part E2: no upstream stage dependency -- reads all three compacting containers' own generation
    // logs directly, unconditionally, the same footing as `AppendedFileTails` above. 0.50.0 P3c: the
    // same reads also catch each container's own interior damage directly (`container_interior_
    // damage`), independent of which stage a caller happens to find failing over it.
    let (
        generation_log_deductions,
        container_interior_damage,
        container_generation_ambiguity,
        retired_slot_tails,
    ) = check_generation_log_deductions(layout);

    // RFC 136 increment 2b: every Block this run confirmed by replay joins the record, whatever else
    // the run found -- each such outcome is individually sound. Best-effort; never fails verify.
    crate::verified_blocks::record_verified_blocks(
        layout,
        block_state_outcomes
            .iter()
            .filter(|outcome| matches!(outcome.status, BlockStateStatus::Verified))
            .map(|outcome| outcome.block_id),
    );
    Ok(RepositoryVerification {
        stage_outcomes: pipeline.outcomes,
        object_outcomes,
        block_state_outcomes,
        checked_objects,
        checked_wal_records: replay.as_ref().map(|replay| replay.records.len()),
        wal_record_outcomes: replay
            .as_ref()
            .map(|replay| replay.record_outcomes.clone())
            .unwrap_or_default(),
        checked_blocks,
        checked_rollback_blocks,
        checked_sealed_rollback_patches,
        persisted_wal_patches,
        checked_refs,
        checked_ref_log_records,
        ref_publication_issues,
        pointer_outcomes,
        log_outcomes,
        ref_item_outcomes,
        signature_envelope_issues,
        checked_rollback_draft_records,
        checked_publication_trust_records,
        publication_trust_issues: trust_verifier.issues,
        received_unadopted: trust_verifier.received_unadopted,
        closed_branch_set_aside: trust_verifier.set_aside,
        temp_files,
        object_interrupted_appends,
        object_container_tails,
        unreferenced_remnants,
        unreached_objects,
        not_replayed_notes,
        unreached_withheld,
        ref_state_missing,
        ref_state_index_lost,
        ref_tmp_non_file,
        import_way_on: crate::foundation::import_journal_marker::present(layout)
            .ok()
            .flatten()
            .map(|present| crate::foundation::import_journal_marker::way_on(&present)),
        substituted_with_nothing_published,
        stage_notes: queue_in_flight
            .map(|pid| {
                [
                    VerificationStage::ActiveWalMetadata,
                    VerificationStage::CommitWitness,
                ]
                .into_iter()
                .map(|stage| {
                    (
                        stage,
                        format!(
                            "not classified: the active queue changed on every read while another command (pid {pid}) held the active lock"
                        ),
                    )
                })
                .collect()
            })
            .unwrap_or_default(),
        non_ascii_paths_in_old_format,
        sealed_path_collisions,
        // 0.51.0 step 1 Part B item 1 (020's grade): a record the commit witness explains as
        // acknowledged damage is not a tail -- it is complete, written, and already named by the
        // witness, not an unresolved crash shape -- so it is not counted as trailing partial bytes.
        // `AcknowledgedLoss` never reaches here with a nonzero count (`classify`'s own row 5
        // requires no unexplained tail in the first place), so only `AcknowledgedDamage` needs the
        // zero.
        trailing_partial_wal_bytes: replay.as_ref().map(|replay| {
            if matches!(
                commit_witness_verdict,
                Some(crate::commit_boundary::classification::Verdict::AcknowledgedDamage { .. })
            ) {
                0
            } else {
                replay.trailing_partial_bytes
            }
        }),
        active_wal_metadata_status,
        commit_witness_verdict,
        commit_witness_running_hash_agrees,
        commit_index_divergences: commit_index.trusted,
        commit_index_stale_entries: commit_index.reread,
        lifecycle_cache_divergences,
        active_wal_ordering_issues,
        merge_baseline_divergences,
        block_seals,
        block_sealers,
        received_ref_item_outcomes,
        active_session_count,
        connectivity_issues,
        trailing_partial_object_index_bytes,
        object_index_interior_damage,
        trailing_partial_pointer_index_bytes,
        appended_file_tails,
        current_branch_issue,
        current_branch_absent,
        anchor_not_read,
        generation_log_deductions,
        container_interior_damage,
        container_generation_ambiguity,
        retired_slot_tails,
    })
}

/// Aggregate counts derived from Phase A's per-item outcomes (DC-95 Stage 2 Level 2). Each field
/// counts only `Evaluated` entries -- a `Failed` object contributes to none of them, same as it never
/// contributed to the pre-Level-2 running totals a whole-stage failure would have zeroed out entirely.
struct PhaseACounts {
    objects: usize,
    blocks: usize,
    rollback_blocks: usize,
    rollback_patches: usize,
}

fn phase_a_counts(object_outcomes: &[ObjectItemOutcome]) -> Result<PhaseACounts> {
    let mut objects = 0_usize;
    let mut blocks = 0_usize;
    let mut rollback_blocks = 0_usize;
    let mut rollback_patches = 0_usize;
    for outcome in object_outcomes {
        // RFC 102 Stage 3: an `Unindexed` object is just as real and sound as an `Evaluated` one --
        // design-v1.md §12/§10.2's ruling that it is not a failure means it belongs in every count a
        // healthy object contributes to, not only in `has_item_failure()`'s exclusion.
        let verification = match &outcome.status {
            ObjectItemStatus::Evaluated(verification)
            | ObjectItemStatus::Unindexed(verification) => verification,
            ObjectItemStatus::Failed { .. } => continue,
        };
        objects = objects.checked_add(1).ok_or_else(|| {
            PrikkError::Integrity("object verification count overflow".to_string())
        })?;
        if verification.object_type == ObjectType::Block {
            blocks = blocks.checked_add(1).ok_or_else(|| {
                PrikkError::Integrity("block verification count overflow".to_string())
            })?;
            if verification.rollback_patch_count != 0 {
                rollback_blocks = rollback_blocks.checked_add(1).ok_or_else(|| {
                    PrikkError::Integrity("rollback block count overflow".to_string())
                })?;
                rollback_patches = rollback_patches
                    .checked_add(verification.rollback_patch_count)
                    .ok_or_else(|| {
                        PrikkError::Integrity("rollback patch count overflow".to_string())
                    })?;
            }
        }
    }
    Ok(PhaseACounts {
        objects,
        blocks,
        rollback_blocks,
        rollback_patches,
    })
}

/// Check that active WAL record sequences strictly increase in replay (append) order. Reachable only
/// under direct file tampering — `Wal::append_patch` always assigns `previous.seq + 1` — but a queue
/// of N gives "ordering" its own meaning worth verifying explicitly (RFC criterion 6), not merely
/// assumed from successful structural decode.
fn check_active_wal_ordering(records: &[crate::wal::WalRecord]) -> Vec<ActiveWalOrderingIssue> {
    records
        .iter()
        .zip(records.iter().skip(1))
        .enumerate()
        .filter(|(_, (previous, current))| current.seq <= previous.seq)
        .map(|(index, (previous, current))| ActiveWalOrderingIssue {
            index: index + 1,
            previous_seq: previous.seq,
            seq: current.seq,
        })
        .collect()
}

/// RFC 115 Stage 3 §6: the received-namespace verification gap, closed. `verify_repository` never
/// scanned `remotes/*` before this stage — `ReceivedIndex` appeared nowhere in this file or in
/// `refs/verify/scan.rs`, so a received ref whose target object was never shipped dangled
/// invisibly, on both the sender's and receiver's side, discovered while reviewing the DC-78
/// bundle-export tag-ref gap (`DC-78-bundle-tag-gap-implementation-review-v1.md` §5).
///
/// Reuses `ensure_ref_target_valid` as-is — the exact kind-aware, two-hop-for-tags check local refs
/// already get (`refs/verify/scan.rs`) — applied here for the first time to the received namespace.
/// This is wiring, not new logic: no new validation rule is introduced, only a new place the
/// existing one now runs.
fn verify_received_refs(
    layout: &RepositoryLayout,
    object_store: &impl ObjectReader,
) -> Result<Vec<RefItemOutcome>> {
    let pointers = list_received_pointers(layout)?;
    let mut outcomes = Vec::with_capacity(pointers.len());
    for pointer in pointers {
        let outcome =
            verify_received_ref_state(object_store, &pointer.ref_name, pointer.ref_state_id);
        outcomes.push(RefItemOutcome {
            ref_name: pointer.ref_name,
            status: match outcome {
                Ok(()) => RefItemStatus::Evaluated,
                Err(error) => RefItemStatus::Failed {
                    message: error.to_string(),
                },
            },
        });
    }
    Ok(outcomes)
}

/// One received pointer's own check, factored out (0.52.0 step 0, Part C1 round 2) so the archive's
/// own closure pass can share it, not re-derive it -- the same discipline `expand_frontier` already
/// established for the Block/reachability half. Checks the pointer's own tip RefState: existence,
/// target validity, required attestations, and (0.49.0 step 5, round 2 item 1) one read of the tip's
/// own previous state, since no received ref has a RefUpdate log to check it otherwise.
pub(crate) fn verify_received_ref_state(
    object_store: &impl ObjectReader,
    ref_name: &str,
    ref_state_id: ObjectId,
) -> Result<()> {
    let envelope = object_store
        .read_typed(ref_state_id, ObjectType::RefState)?
        .ok_or_else(|| {
            crate::refs::missing_received_ref_state_in(object_store, ref_name, ref_state_id)
        })?;
    let payload =
        RefStatePayload::decode_canonical(&envelope.canonical_payload, envelope.schema_version)?;
    ensure_ref_target_valid(
        object_store,
        payload.kind,
        payload.target_object_id,
        ref_state_id,
    )?;
    ensure_required_attestations_present(object_store, &payload, ref_state_id)?;
    if let Some(previous) = payload.previous_ref_state_id {
        if object_store
            .read_typed(previous, ObjectType::RefState)?
            .is_none()
        {
            return Err(PrikkError::Integrity(format!(
                "received RefState {ref_state_id} names missing previous RefState {previous}"
            )));
        }
    }
    Ok(())
}

/// DC-78 verify-local-tag-publication-trust (v2 amendment, ruling on
/// `verify-local-tag-publication-trust-escalation-v1.md`): a locally-published Tag's own MAINTAINER
/// signature gets the same publication-trust expectation `Block`/`RefState`/`RefUpdate` already carry
/// -- `053e442` gates both `prikk tag create` and `sync adopt-tag` on this same trust policy, so a
/// local tag's trust is re-derivable offline, exactly what `verify` exists to do.
///
/// Deliberately **not** wired through `verify_refs`: the escalation this amends found `verify_refs` has
/// a caller `ensure_ref_target_valid`'s own four-caller sweep never named --
/// `ensure_no_incomplete_publication`, a pre-mutation structural guard reached from eight sites
/// (`add_trusted_maintainer`, `seal_from_accepted`, `ActiveLock::acquire`, rollback draft, worktree
/// commit authoring, `doctor`), none of them `prikk verify`. Threading a trust verifier through
/// `verify_refs` would have put a trust-policy read and an Ed25519 verification per local tag on all
/// eight. This function enumerates independently instead, exactly like `verify_received_refs` above
/// sits alongside `Refs` rather than reading its output.
///
/// `RefPointerSummary` does not itself carry `RefKind` -- each pointer's `RefState` is read and decoded
/// here to find out, a second, independent read of the same envelope `ensure_ref_target_valid` already
/// reads (and discards) inside the ordinary ref scan. The ruling accepted this as the cost of not
/// contaminating a shared function: "`verify` is an audit, tags are few."
///
/// A received (not-yet-adopted) tag is never reached here: `list_ref_pointers` enumerates only the
/// local pointer index (`refs/by-id`), never the received namespace (`remotes/*`) -- the provenance
/// principle (a Tag's trust expectation follows *how it arrived*, not its type) holds structurally,
/// not by a flag threaded through a shared check.
fn verify_local_tag_publication_trust(
    pointers_read: &Result<crate::refs::PointerIndexReplay>,
    object_store: &impl ObjectReader,
    trust_verifier: &mut PublicationTrustVerifier<'_>,
) -> Result<()> {
    for summary in crate::refs::pointer_summaries_of(pointers_read.as_ref().map_err(Clone::clone))?
    {
        let ref_state_envelope = object_store
            .read_typed(summary.ref_state_id, ObjectType::RefState)?
            .ok_or_else(|| {
                crate::refs::missing_ref_state_in(
                    object_store,
                    Some(&summary.ref_name),
                    summary.ref_state_id,
                )
            })?;
        let ref_state_payload = RefStatePayload::decode_canonical(
            &ref_state_envelope.canonical_payload,
            ref_state_envelope.schema_version,
        )?;
        if ref_state_payload.kind != RefKind::Tag {
            continue;
        }
        let tag_envelope = object_store
            .read_typed(ref_state_payload.target_object_id, ObjectType::Tag)?
            .ok_or_else(|| {
                PrikkError::Integrity(format!(
                    "ref {} targets missing tag {}",
                    summary.ref_name, ref_state_payload.target_object_id
                ))
            })?;
        trust_verifier.verify(&tag_envelope)?;
    }
    Ok(())
}

/// RFC 108 increment 3c: widened from `default`-only to `name: impl AsRef<Path>`, matching every
/// other `active_*` accessor's own generalization, so `doctor.rs`'s per-active reporting can reuse
/// this exact classification for a non-default active rather than re-deriving the same six-arm match
/// a second time. `pub(crate)` (was private) for that one new caller; the sole existing call site
/// below still passes `DEFAULT_ACTIVE_NAME`, so `default`'s own classification is byte-for-byte
/// unchanged.
/// RFC 166 D3/D6: recover the exact `ActiveRefMetadata` an already-computed `ActiveWalMetadataStatus`
/// was itself classified from, losslessly -- the `CommitWitness` stage's own `owning_ref` input, so it
/// does not read the ownership file a second time. Each `ActiveWalMetadataStatus` arm already carries
/// the original `ActiveRefMetadata` value unchanged (`classify_active_wal_metadata`, just below, is
/// the only place that ever constructs one); this is its exact inverse. `pub(crate)`, the same
/// footing `classify_active_wal_metadata` itself is on, for `doctor.rs`'s own per-active-session
/// commit-witness classification to reuse rather than re-derive.
pub(crate) fn active_ref_metadata_from_wal_metadata_status(
    status: &ActiveWalMetadataStatus,
) -> ActiveRefMetadata {
    match status {
        ActiveWalMetadataStatus::MissingForEmptyWal
        | ActiveWalMetadataStatus::MissingForNonEmptyWal => ActiveRefMetadata::Missing,
        ActiveWalMetadataStatus::ValidForEmptyWal { ref_name }
        | ActiveWalMetadataStatus::ValidForNonEmptyWal { ref_name } => {
            ActiveRefMetadata::Valid(ref_name.clone())
        }
        ActiveWalMetadataStatus::InvalidForEmptyWal { reason }
        | ActiveWalMetadataStatus::InvalidForNonEmptyWal { reason } => {
            ActiveRefMetadata::Invalid(reason.clone())
        }
    }
}

pub(crate) fn classify_active_wal_metadata(
    layout: &RepositoryLayout,
    name: impl AsRef<std::path::Path>,
    wal_is_empty: bool,
) -> Result<ActiveWalMetadataStatus> {
    Ok(active_wal_metadata_status_of(
        crate::commit_boundary::active::read_active_ref_metadata_for(layout, name)?,
        wal_is_empty,
    ))
}

/// [`classify_active_wal_metadata`] over a metadata read the caller already made (`verify`'s one view of the active session, 0.59.0 RS2c).
pub(crate) fn active_wal_metadata_status_of(
    metadata: ActiveRefMetadata,
    wal_is_empty: bool,
) -> ActiveWalMetadataStatus {
    match (wal_is_empty, metadata) {
        (true, ActiveRefMetadata::Missing) => ActiveWalMetadataStatus::MissingForEmptyWal,
        (true, ActiveRefMetadata::Valid(ref_name)) => {
            ActiveWalMetadataStatus::ValidForEmptyWal { ref_name }
        }
        (true, ActiveRefMetadata::Invalid(reason)) => {
            ActiveWalMetadataStatus::InvalidForEmptyWal { reason }
        }
        (false, ActiveRefMetadata::Missing) => ActiveWalMetadataStatus::MissingForNonEmptyWal,
        (false, ActiveRefMetadata::Valid(ref_name)) => {
            ActiveWalMetadataStatus::ValidForNonEmptyWal { ref_name }
        }
        (false, ActiveRefMetadata::Invalid(reason)) => {
            ActiveWalMetadataStatus::InvalidForNonEmptyWal { reason }
        }
    }
}

/// Phase A (DC-92 §4.2): every check that does not depend on lineage-state derivation order —
/// existence of referenced objects, rollback-patch counting, and (independent of the shared memo)
/// the merge-baseline re-derivation. A `CurrentV6` block's own state-root verification is
/// deliberately **not** done here; it is deferred to a batch, dependency-ordered pass
/// (`crate::block_state::verify_blocks_topological`) run once after every object type has been
/// scanned, so `pending_v3_blocks` collects this block's already-decoded payload rather than
/// discarding it. See that function's own doc for why deferring is what bounds
/// `LineageStateMemo`'s memory instead of merely avoiding redundant re-derivation.
pub(crate) fn verify_block_payload(
    object_store: &impl ObjectReader,
    block_id: ObjectId,
    format: RepositoryFormat,
    canonical_payload: &[u8],
    pending_v3_blocks: &mut Vec<(ObjectId, BlockPayload)>,
    classifier: &mut ReachabilityClassifier<'_>,
    ancestry: &mut AncestryMemo,
) -> Result<(usize, Option<MergeBaselineDivergence>)> {
    let payload = BlockPayload::decode_canonical(canonical_payload)?;
    // RFC 164 Rule E: Phase B (`verify_blocks_topological`, below) replays this block's own claimed
    // state from its parents and patches -- unconditionally, regardless of reachability, if this
    // block is handed to it. A remnant's own missing reference makes that replay impossible to even
    // attempt soundly, and attempting it anyway would surface the *same* missing object as a Phase B
    // failure (a different message, e.g. "lifecycle replay: patch ... is malformed"), defeating the
    // whole point of classifying it as a harmless remnant at Phase A. So: if this block's own checks
    // below record it as a remnant for ANY reference, it is excluded from Phase B's own replay too --
    // `remnants_before` lets this function tell "a remnant from this block" apart from "a remnant
    // from some earlier block already in `classifier.remnants`", without needing a bespoke "did I
    // push anything" flag threaded through every arm below.
    let remnants_before = classifier.remnants.len();
    for parent in &payload.parent_block_ids {
        ensure_object_exists(
            object_store,
            ObjectType::Block,
            *parent,
            "parent block",
            block_id,
            ObjectType::Block,
            classifier,
        )?;
    }
    let mut rollback_patch_count = 0_usize;
    for patch in &payload.patch_ids {
        match object_store.read_typed(*patch, ObjectType::Patch)? {
            Some(envelope) => {
                let context = format!("sealed Block {block_id} Patch {patch}");
                if verify_rollback_patch_envelope(&envelope, &context)? {
                    rollback_patch_count =
                        rollback_patch_count.checked_add(1).ok_or_else(|| {
                            PrikkError::Integrity(
                                "sealed rollback patch count overflow".to_string(),
                            )
                        })?;
                }
            }
            None if classifier.reachable.contains(&block_id) => {
                return Err(PrikkError::Integrity(format!(
                    "object {block_id} references missing block patch {patch}"
                )));
            }
            None => classifier.remnants.push(UnreferencedRemnant {
                owner_object_id: block_id,
                owner_object_type: ObjectType::Block,
                missing_role: "block patch".to_string(),
                missing_object_type: ObjectType::Patch,
                missing_object_id: *patch,
            }),
        }
    }
    let snapshot_exists = if let Some(snapshot) = payload.snapshot_blob_ref {
        ensure_object_exists(
            object_store,
            ObjectType::Blob,
            snapshot,
            "snapshot blob",
            block_id,
            ObjectType::Block,
            classifier,
        )?;
        object_store.has_object(snapshot, ObjectType::Blob)?
    } else {
        false
    };
    if snapshot_exists {
        // RFC 136 increment 1b: the snapshot describes this block (decodes, recomputes to its root,
        // names only present content Blobs). `verify` never reads a snapshot in place of replay.
        if let Err(error) =
            crate::snapshot::validate_snapshot_manifest(object_store, block_id, &payload)
        {
            // A checkpoint that does not describe a block nothing local reaches is a note.
            let Some(reached_by) = classifier.nothing_local_reaches(&block_id) else {
                return Err(error);
            };
            if let Some(notes) = classifier.received_notes.as_mut() {
                notes.push(NotReplayedNote {
                    object_id: block_id,
                    object_type: ObjectType::Block,
                    reached_by,
                    reason: error.to_string(),
                });
            }
        }
    }
    let is_remnant = classifier.remnants.len() > remnants_before;
    let merge_baseline_divergence = if matches!(
        format,
        RepositoryFormat::CurrentV6
            | RepositoryFormat::V7
            | RepositoryFormat::V8
            | RepositoryFormat::V9
            | RepositoryFormat::V10
            | RepositoryFormat::V11
            | RepositoryFormat::V12
    ) && !is_remnant
    {
        verify_merge_baseline(object_store, block_id, &payload, ancestry)?
    } else {
        None
    };
    if matches!(
        format,
        RepositoryFormat::CurrentV6
            | RepositoryFormat::V7
            | RepositoryFormat::V8
            | RepositoryFormat::V9
            | RepositoryFormat::V10
            | RepositoryFormat::V11
            | RepositoryFormat::V12
    ) && !is_remnant
    {
        pending_v3_blocks.push((block_id, payload));
    }
    Ok((rollback_patch_count, merge_baseline_divergence))
}

/// DC-75: for a `Merge` block, independently re-derive whether the recorded
/// `merge_baseline_block_id` is a common ancestor of both parents — a claim, not trusted. Shape
/// (kind, parent count, mainline/baseline presence) is already guaranteed by
/// `verify_block_v2_state`'s `validate_block_v2_shape` call above, so this only checks the claim's
/// content. Unconditional, not a gated "deep verify" mode. `ancestry` is the run's one: each Block of the history is read once for all the
/// merges (0.66.0 Series 4a; before, both parents' whole ancestries were read for every merge Block).
fn verify_merge_baseline(
    object_store: &impl ObjectReader,
    block_id: ObjectId,
    payload: &BlockPayload,
    ancestry: &mut AncestryMemo,
) -> Result<Option<MergeBaselineDivergence>> {
    if payload.kind != prikk_object::BlockKind::Merge {
        return Ok(None);
    }
    let (Some(mainline_parent_id), Some(recorded_baseline)) =
        (payload.mainline_parent_id, payload.merge_baseline_block_id)
    else {
        // Malformed shape already failed closed above via `validate_block_v2_shape`.
        return Ok(None);
    };
    let Some(&secondary_parent_id) = payload
        .parent_block_ids
        .iter()
        .find(|&&id| id != mainline_parent_id)
    else {
        return Ok(None);
    };
    ancestry.read_ancestry_of(object_store, mainline_parent_id)?;
    ancestry.read_ancestry_of(object_store, secondary_parent_id)?;
    let is_common_ancestor = ancestry.reaches(mainline_parent_id, recorded_baseline)
        && ancestry.reaches(secondary_parent_id, recorded_baseline);
    if is_common_ancestor {
        Ok(None)
    } else {
        Ok(Some(MergeBaselineDivergence {
            block_id,
            recorded_baseline,
            mainline_parent_id,
            secondary_parent_id,
        }))
    }
}

/// RFC 162 rule 2: every active session's queued patches, checked against the blobs their own
/// operations reference. Independent of `WalReplay` (which only ever replays `DEFAULT_ACTIVE_NAME`):
/// enumerates every active session itself, matching `doctor.rs`'s own non-default-session scan
/// (`push_non_default_active_session_wal_issues`) rather than reading that stage's output.
fn verify_queued_patch_connectivity(
    layout: &RepositoryLayout,
    object_store: &impl ObjectReader,
    default_replay: Option<&WalReplay>,
) -> Result<Vec<ConnectivityIssue>> {
    let mut issues = Vec::new();
    let mut unheld_named: Vec<(ObjectId, String, std::ffi::OsString)> = Vec::new();
    for name in layout.active_session_names()? {
        // Addendum 1 fix 4: `default`'s own bytes were already decoded by the `WalReplay` stage --
        // reusing that result here (rather than calling `Wal::replay()` a second time) is what keeps
        // a hostile WAL's decode cost from being paid twice. Every other active session has no such
        // shared result, so it is still replayed fresh.
        let replay_owned;
        let replay = if name == DEFAULT_ACTIVE_NAME {
            match default_replay {
                Some(replay) => replay,
                // `WalReplay` did not evaluate at all (e.g. `default`'s WAL is missing outright) --
                // nothing to check connectivity against for this name.
                None => continue,
            }
        } else {
            // An active session's WAL that cannot even be replayed (RFC 108 §D3.3's own example: an
            // inadmissible schema version) is reported by `doctor`'s own per-active-session scan
            // (`push_non_default_active_session_wal_issues`) -- not this check's job to interpret.
            // Skip it rather than aborting connectivity checking for every *other* active session,
            // preserving the per-active-session isolation RFC 108 established.
            let Ok(fresh) = Wal::for_layout(layout, &name).replay() else {
                continue;
            };
            replay_owned = fresh;
            &replay_owned
        };
        for record in &replay.records {
            let patch_id = record.envelope.object_id();
            let blob_ids = crate::patch_replay::decode::patch_blob_ids(
                &record.envelope.canonical_payload,
                record.envelope.schema_version,
            )?;
            let referencing_work = format!("queued patch {patch_id} in active session {name:?}");
            // What the patch needs must be held. What a file delete only names (F1) is judged when held, and is not damage when not held, unless a container holds a record of it.
            for (blob_id, needed) in blob_ids
                .needed
                .iter()
                .map(|id| (*id, true))
                .chain(blob_ids.named.iter().map(|id| (*id, false)))
            {
                match object_store.read_typed(blob_id, ObjectType::Blob) {
                    Ok(Some(_)) => {}
                    Ok(None) if !needed => {
                        unheld_named.push((blob_id, referencing_work.clone(), name.clone()));
                    }
                    Ok(None) => issues.push(ConnectivityIssue {
                        object_id: blob_id,
                        object_type: ObjectType::Blob,
                        referencing_work: referencing_work.clone(),
                        problem: format!(
                            "missing{}",
                            crate::object_store::index_lost_suffix(object_store, blob_id)
                        ),
                        active_session: name.clone(),
                    }),
                    Err(err) => issues.push(ConnectivityIssue {
                        object_id: blob_id,
                        object_type: ObjectType::Blob,
                        referencing_work: referencing_work.clone(),
                        problem: err.to_string(),
                        active_session: name.clone(),
                    }),
                }
            }
        }
    }
    // F1: the ids only a delete names and the index does not list: **one** search of the Blob container for all of them. One a container holds is the index's loss, and is said as it is for any blob.
    if !unheld_named.is_empty() {
        let wanted: std::collections::BTreeSet<ObjectId> =
            unheld_named.iter().map(|(id, _, _)| *id).collect();
        let found = crate::object_store::blob_container_holds_records_of(layout, &wanted)
            .unwrap_or_default();
        for (blob_id, referencing_work, active_session) in unheld_named {
            if found.contains(&blob_id) {
                issues.push(ConnectivityIssue {
                    object_id: blob_id,
                    object_type: ObjectType::Blob,
                    referencing_work,
                    problem: format!(
                        "missing; a container holds it and the object index does not list it: {}",
                        crate::object_store::INDEX_LOST_IT
                    ),
                    active_session,
                });
            }
        }
    }
    Ok(issues)
}

/// RFC 164 Rule E: on a missing reference, `owner` is damage if it is itself reachable from
/// committed state, or an unreferenced remnant (pushed to `remnants`, not an error) otherwise.
fn ensure_object_exists(
    object_store: &impl ObjectReader,
    object_type: ObjectType,
    object_id: ObjectId,
    role: &str,
    owner: ObjectId,
    owner_type: ObjectType,
    classifier: &mut ReachabilityClassifier<'_>,
) -> Result<()> {
    let exists = object_store.read_typed(object_id, object_type)?.is_some();
    if exists {
        return Ok(());
    }
    if classifier.reachable.contains(&owner) {
        return Err(PrikkError::Integrity(format!(
            "object {owner} references missing {role} {object_id}"
        )));
    }
    classifier.remnants.push(UnreferencedRemnant {
        owner_object_id: owner,
        owner_object_type: owner_type,
        missing_role: role.to_string(),
        missing_object_type: object_type,
        missing_object_id: object_id,
    });
    Ok(())
}

fn verify_wal_persistence(
    object_store: &impl ObjectReader,
    records: &[crate::WalRecord],
) -> Result<usize> {
    let mut persisted = 0_usize;
    for record in records {
        if record.envelope.object_type != ObjectType::Patch {
            return Err(PrikkError::Integrity(format!(
                "active WAL record {} contains {}, expected patch",
                record.seq, record.envelope.object_type
            )));
        }
        // `FileObjectStore::contains_object`'s exact existing semantics, reproduced generically:
        // "does this exist, as this type" -- and, matching its own silent-on-error tolerance, any
        // read error here means "not found," not a propagated failure. `contains_object` itself is
        // inherent, not on `ObjectReader`, so a generic reader uses `read_object` directly instead.
        if object_store
            .read_object(record.envelope.object_id())
            .ok()
            .flatten()
            .is_some_and(|envelope| envelope.object_type == ObjectType::Patch)
        {
            persisted = persisted.checked_add(1).ok_or_else(|| {
                PrikkError::Integrity("persisted WAL patch count overflow".to_string())
            })?;
        }
    }
    Ok(persisted)
}

#[cfg(test)]
mod tests;

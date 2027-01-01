//! Joint ref pointer and ref-log verification.

use std::collections::{BTreeMap, BTreeSet};

use prikk_error::{PrikkError, Result};

use crate::foundation::fsutil::{EntryKind, list_directory_tolerating_absence};
use crate::foundation::layout::RepositoryLayout;
use crate::object_store::ObjectReadSnapshot;
use crate::refs::pointer_index::{PointerIndexReplay, replay_pointer_index};
use crate::signature_diagnostics::{
    SignatureEnvelopeIssue, SignatureEnvelopeSource, classify_signature_envelope,
};

mod scan;

pub(crate) use scan::{
    LogState, PointerState, ensure_ref_target_valid, ensure_required_attestations_present,
    read_logs, read_one_pointer_entry,
};
pub use scan::{RefFileOutcome, RefFileStatus};

use scan::read_pointers;

/// One recognized interrupted-publication or local-debris condition.
///
/// `#[non_exhaustive]` since 0.59.0 (it gained crate-private fields in the same release, which already ended struct-literal construction outside
/// this crate): a later field will not break a caller again.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RefPublicationIssue {
    /// Stable diagnostic code.
    pub code: &'static str,
    /// Ref name when the condition belongs to one ref.
    pub ref_name: Option<String>,
    /// Human-readable diagnosis without host paths.
    pub message: String,
    /// Whether verification must return non-zero and unrelated mutation must remain blocked.
    pub blocking: bool,
    /// 0.59.0 step G2c: the ref log is **ahead** of the pointer index for this ref (the pointer is an earlier record of the log, or absent while the
    /// log has records): the one divergence `prikk doctor --rebuild-pointer-index` re-derives and accepts. Typed, so a way out never reads the message.
    pub(crate) log_leads: bool,
    /// 0.59.0 step G2d: the pointer leads the log by one transition, and the retained evidence (the active queue, the trust of the signer) does not prove
    /// it: `ref complete` refuses, and `doctor --rebuild-pointer-index` drops the lead (measured). Typed; never read from the message.
    pub(crate) unproved_lead: bool,
    /// 0.59.0 step G3: the pointer leads the log by one transition **and** the active queue is already sealed into that lead (a `seal` stopped between
    /// its pointer and its log record): `prikk seal --allow-no-audit` finishes both, and is named first. Typed; never read from the message.
    pub(crate) seal_due: bool,
    /// 0.73.0 step 1: the pointer leads the log **and** an archive import's journal is present: every writer refuses while it is, so `ref complete` would refuse too. The words
    /// that work there (the same import again, or the cancel), from [`crate::foundation::import_journal_marker::way_on`]. Typed; never read from the message.
    pub(crate) during_import: Option<String>,
}

impl RefPublicationIssue {
    /// Whether this is information, not a finding: a state that asks nothing of the user (0.58.0 R: `PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT`, a
    /// publication whose publisher is still running). The report prints it and does not count it among the issues.
    #[must_use]
    pub fn is_information(&self) -> bool {
        self.code == super::in_flight::IN_FLIGHT_CODE
    }
}

/// Outcome of attempting to classify one ref by name (DC-95 Stage 2 Level 2), after its pointer
/// and/or log file (whichever exist) were themselves read. No `NotEvaluated` distinct from
/// `Failed`: unlike Level 1's stages or Phase B's blocks, a ref has no *peer* ref it depends on --
/// its own pointer/log files are its own data, the same footing as an object's own file in
/// `verify_objects` Phase A -- so a failure attributable to this ref, whether from its own file
/// read or from `classify_ref_state` itself, is `Failed`, not a dependency-graph claim about
/// another item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefItemStatus {
    /// This ref's own classification (or its file reads, if either failed) resolved cleanly.
    Evaluated,
    /// This ref's pointer read, log read, or `classify_ref_state` call itself failed. Carries
    /// whichever failure applies -- a ref whose *own* pointer or log entry did not read is reported
    /// through that entry's real failure message, not reinterpreted as "pointer/log absent" (see
    /// `verify_refs`'s own cross-referencing by `ref_name_key_bytes`, RFC 102 Stage 4).
    Failed {
        /// The error that applies to this ref.
        message: String,
    },
}

/// One ref's resolved outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefItemOutcome {
    /// The ref's human-readable name.
    pub ref_name: String,
    /// How this ref's own verification resolved.
    pub status: RefItemStatus,
}

/// Ref verification counters and publication-state issues.
///
/// RFC 131 §3/§5: the type itself must stay `pub(crate)` -- `verify_refs` (a `pub(crate)` fn)
/// returns it, and Rust requires a function's return type to be at least as visible as the
/// function itself, regardless of whether callers ever name the type explicitly (found by trying
/// `pub(in crate::refs)` here first and letting the compiler reject it). `has_item_failure` below
/// narrows safely: `verify.rs`, the sole external reader, destructures every field directly and
/// never calls it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub(crate) struct RefVerification {
    /// Pointer files scanned under `refs/by-id/`.
    pub pointer_count: usize,
    /// Records read from the shared ref log container.
    pub log_record_count: usize,
    /// Every `RefUpdate` envelope the scan decoded, for the caller's own signature checking.
    pub ref_update_envelopes: Vec<prikk_object::ObjectEnvelope>,
    /// Publications that are incomplete or inconsistent.
    pub publication_issues: Vec<RefPublicationIssue>,
    /// Envelopes whose signature could not be checked, with why.
    pub signature_envelope_issues: Vec<SignatureEnvelopeIssue>,
    /// One outcome per pointer file scanned under `refs/by-id/`, in scan order (DC-95 Stage 2
    /// Level 2).
    pub pointer_outcomes: Vec<RefFileOutcome>,
    /// One outcome per log file scanned under `refs/logs/`, in scan order. A log file that is
    /// legitimately empty with no trailing bytes is not an item at all (nothing to report), same
    /// as the pre-Level-2 behavior of skipping it entirely.
    pub log_outcomes: Vec<RefFileOutcome>,
    /// One outcome per ref name reached via a successfully-read pointer or log (DC-95 Stage 2
    /// Level 2). A ref whose own pointer/log file failed to read is still included here -- see
    /// `RefItemStatus::Failed`'s own doc -- so no ref name known to exist is silently absent.
    pub ref_item_outcomes: Vec<RefItemOutcome>,
    /// RFC 162 rule 3, Addendum 1 fix 3: number of trailing bytes in the ref pointer index that look
    /// like an incomplete final record.
    pub trailing_partial_pointer_index_bytes: usize,
}

impl RefVerification {
    /// Return true when any pointer file, log file, or ref-name classification failed (DC-95
    /// Stage 2 Level 2). Item containment means `verify_refs` itself now returns `Ok` for these
    /// cases -- callers that need "is this repository's ref state fully sound," not just "did the
    /// scan run at all," must check this alongside any hard `Err`. No production caller today:
    /// `verify.rs` destructures the fields directly instead, and RFC 165 R2 removed this crate's
    /// one other caller (`ensure_no_incomplete_publication`, which no longer calls `verify_refs` at
    /// all). Its only remaining caller is the R2 test oracle,
    /// `ensure_no_incomplete_publication_via_verify_refs_for_test`, itself gated
    /// `#[cfg(all(test, target_os = "linux"))]` (RFC 165 Addendum 1 §2: that oracle's sole consumer
    /// is `refs::tests`, DC-71-gated the same way) -- matched here rather than the broader
    /// `#[cfg(test)]` this had before, which left this dead code on Windows and macOS.
    #[cfg(test)]
    pub(in crate::refs) fn has_item_failure(&self) -> bool {
        self.pointer_outcomes
            .iter()
            .any(|outcome| matches!(outcome.status, RefFileStatus::Failed { .. }))
            || self
                .log_outcomes
                .iter()
                .any(|outcome| matches!(outcome.status, RefFileStatus::Failed { .. }))
            || self
                .ref_item_outcomes
                .iter()
                .any(|outcome| matches!(outcome.status, RefItemStatus::Failed { .. }))
    }
}

/// Read every ref pointer and log record and report what they say, without repairing anything.
///
/// Read-only by construction (RFC 111 §6.1): it never writes an object, and it takes its own decoded
/// index snapshot rather than sharing the repository verifier's, so the two cannot disagree about
/// what they read.
/// Takes a ref log `verify` has already read and decoded once (0.49.0 step 5 round 1 addendum F2), so
/// the same container is not decoded again by this stage or by the tail check.
///
/// Takes the pointer index the caller has already read (0.59.0 RS2a): `verify` reads the ref log, then the pointer index, then opens its object
/// snapshots, once, so every stage judges one moment; this stage opens its own snapshot **after** that pointer read.
pub(crate) fn verify_refs_with_pointers(
    layout: &RepositoryLayout,
    ref_log: &Result<Option<super::container::DecodedRefLog>>,
    pointers_read: &Result<PointerIndexReplay>,
) -> Result<RefVerification> {
    // RFC 111 §6.1: `verify_refs` is read-only (never calls `write_object`), so it takes its own
    // decoded index snapshot here rather than sharing `verify_repository_with_options`'s -- they are
    // two separate top-level constructions today (this one predates this change), and unifying them
    // into one shared snapshot across the whole `verify` run is a further optimization this RFC does
    // not require: RFC 111's own gate measures decode *count*, not construction count, and each of
    // these two snapshots is still exactly one decode regardless of repository size.
    let objects = ObjectReadSnapshot::open(layout)?;
    let (pointers, pointer_failures_by_key, pointer_outcomes, trailing_partial_pointer_index_bytes) =
        read_pointers(layout, pointers_read, &objects)?;
    let (logs, log_record_count, ref_log_envelopes, log_failures_by_key, log_outcomes) = read_logs(
        &|offset| scan::log_locator(layout, offset),
        &objects,
        &pointers,
        ref_log,
    )?;
    // DC-95 Stage 2 Level 2 handoff §7 Q4, ruled: stays a whole-set precheck. RFC 103: with format-1
    // retired, this is no longer "a format-2 repository contaminated by format-1 records" -- it is
    // simply malformed data, and the check is unconditional rather than format-gated. Still a claim
    // about the whole repository's history, not a per-ref defect, so still deliberately not
    // contained to the one ref that happens to carry it.
    if logs.values().any(|state| state.has_legacy_timestamp) {
        return Err(PrikkError::Integrity(
            "format-2 RefUpdate requires created_at == 0".to_string(),
        ));
    }
    let mut ref_update_envelopes = Vec::with_capacity(ref_log_envelopes.len());
    let mut signature_envelope_issues = Vec::new();
    for record in ref_log_envelopes {
        signature_envelope_issues.extend(classify_signature_envelope(
            &record.envelope,
            SignatureEnvelopeSource::RefLog {
                ref_name: record.ref_name,
                sequence: record.sequence,
                object_id: record.envelope.object_id(),
            },
        )?);
        ref_update_envelopes.push(record.envelope);
    }
    let mut publication_issues = candidate_issues(layout)?;
    // 0.52.0 step 0, Part C2, N1 (review v3): the union-and-dispatch loop itself now lives in
    // `classify_ref_items`, shared with the archive's own closure pass -- not a second copy of it
    // here. DC-95 Stage 2 Level 2's own distinction still holds, now expressed as the
    // `read_failure` closure: a ref reached only through its log (or only through its pointer)
    // might have a pointer (or log) that genuinely does not exist -- legitimate business logic
    // `classify_ref_state`'s own match arms already handle -- or might have one that exists but
    // failed to *read*, which `read_pointers`/`read_logs` recorded as its own
    // `ref_name_key -> message` entry rather than silently omitting it; that must not be
    // reinterpreted as the first. RFC 102 Stage 4: cross-reference by `ref_name_key_bytes(ref_name)`,
    // not by a per-ref file path -- a shared container has no such path, and `RefFileOutcome::path`
    // is a display-only container locator now (see its own doc), not a stable key a failed entry
    // can be found by.
    let (ref_items, classify_issues) = classify_ref_items(&pointers, &logs, |ref_name| {
        let ref_name_key = crate::foundation::layout::ref_name_key_bytes(ref_name);
        let pointer_failure = (!pointers.contains_key(ref_name))
            .then(|| pointer_failures_by_key.get(&ref_name_key).cloned())
            .flatten();
        let log_failure = (!logs.contains_key(ref_name))
            .then(|| log_failures_by_key.get(&ref_name_key).cloned())
            .flatten();
        pointer_failure.or(log_failure)
    });
    publication_issues.extend(classify_issues);
    let mut ref_item_outcomes = Vec::with_capacity(ref_items.len());
    for (ref_name, result) in ref_items {
        match result {
            Ok(()) => ref_item_outcomes.push(RefItemOutcome {
                ref_name,
                status: RefItemStatus::Evaluated,
            }),
            Err(message) => ref_item_outcomes.push(RefItemOutcome {
                ref_name,
                status: RefItemStatus::Failed { message },
            }),
        }
    }
    Ok(RefVerification {
        pointer_count: pointers.len(),
        log_record_count,
        ref_update_envelopes,
        publication_issues,
        signature_envelope_issues,
        pointer_outcomes,
        log_outcomes,
        ref_item_outcomes,
        trailing_partial_pointer_index_bytes,
    })
}

/// A code this function pushes is not necessarily the code `verify_repository` reports:
/// `POINTER-LEADS-LOG` is piped through `ref_publication::require_retained_evidence` afterward,
/// which overwrites it in place -- code, message, and blocking flag -- to
/// `PRIKK-VERIFY-REF-DIVERGENCE` unless retained active-WAL evidence (matching ref, valid trust, and
/// a target `Block` whose `patch_ids` match the queued WAL records) proves the divergence is a
/// genuinely interrupted publication rather than an unexplained one. RFC 103: the two format-1-only
/// codes this function used to choose between here (`LEGACY-LOG-LEADS`, `POINTER-MISSING`) and their
/// format-2 `DIVERGENCE` counterparts are gone along with format-1 itself -- both conditions now
/// report `DIVERGENCE` unconditionally, which is what they always resolved to under format-2 and
/// what `LEGACY-LOG-LEADS` was already downstream-redundant with (DC-95 Stage 1 round 10).
fn classify_ref_state(
    ref_name: &str,
    pointer: Option<&PointerState>,
    log: Option<&LogState>,
    issues: &mut Vec<RefPublicationIssue>,
) -> Result<()> {
    match (pointer, log) {
        (Some(pointer), Some(log)) if Some(pointer.id) == log.tip => {
            if log.trailing_partial_bytes != 0 {
                return Err(PrikkError::Integrity(format!(
                    "ref {ref_name} has an incomplete log tail without a pointer lead"
                )));
            }
            Ok(())
        }
        (Some(pointer), log)
            if pointer.payload.previous_ref_state_id == log.and_then(|state| state.tip)
                && pointer.payload.update_seq == next_log_sequence(log)? =>
        {
            let partial = log.map_or(0, |state| state.trailing_partial_bytes);
            issues.push(blocking_issue(
                "PRIKK-VERIFY-REF-POINTER-LEADS-LOG",
                ref_name,
                if partial == 0 {
                    "authoritative pointer leads committed ref log by one transition".to_string()
                } else {
                    format!(
                        "authoritative pointer leads ref log by one transition with {partial} incomplete trailing byte(s)"
                    )
                },
            ));
            Ok(())
        }
        (Some(pointer), Some(log)) if log.previous_tip == Some(pointer.id) => {
            issues.push(blocking_issue(
                "PRIKK-VERIFY-REF-DIVERGENCE",
                ref_name,
                "format-2 ref log leads the authoritative pointer".to_string(),
            ));
            if let Some(issue) = issues.last_mut() {
                issue.log_leads = true;
            }
            Ok(())
        }
        (None, Some(log)) if log.record_count == 1 && log.previous_tip.is_none() => {
            issues.push(blocking_issue(
                "PRIKK-VERIFY-REF-DIVERGENCE",
                ref_name,
                "format-2 ref pointer is missing while committed log history exists".to_string(),
            ));
            if let Some(issue) = issues.last_mut() {
                issue.log_leads = true;
            }
            Ok(())
        }
        (None, None) => Ok(()),
        _ => Err(PrikkError::Integrity(format!(
            "unexplained pointer/log divergence for ref {ref_name}"
        ))),
    }
}

/// 0.52.0 step 0, Part C1 round 3: the archive's own closure pass shares this exact pointer<->log
/// tie, not a second copy of it -- `classify_ref_state` itself stays private to this file; this is
/// the one `pub(crate)` seam through it. Runs the identical per-ref dispatch `verify_refs_with_pointers` runs
/// over a live repository's own `pointers`/`logs` maps (the union of both maps' own keys, `classify_
/// ref_state` once per name), so the archive's own carried pointer and log state is classified by
/// exactly the rule a live repository's `verify` would apply to the same state -- never a looser or
/// stricter approximation of it.
///
/// Returns one `(ref_name, Result<(), String>)` per name in the union, **and** every blocking
/// `RefPublicationIssue` `classify_ref_state` itself pushed along the way
/// (`PRIKK-VERIFY-REF-POINTER-LEADS-LOG`/`-DIVERGENCE`) separately: a live repository's own
/// `VerificationReport::has_blocking_ref_publication_issues` folds these into its own overall
/// `verify` failure even though `classify_ref_state` returns `Ok` for them (they are named,
/// non-fatal conditions, not hard errors) -- the caller must fold every `blocking: true` issue into
/// its own damage, not drop it on the floor as "not an `Err`".
///
/// 0.52.0 step 0, Part C2, N1 (review v3): `verify_refs_with_pointers` now calls this too, so there is one
/// orchestration home, not two copies that happen to agree. Its own loop must skip classifying a
/// ref whose pointer or log already failed to *read* (reporting that read failure instead of
/// attempting `classify_ref_state` over an incomplete pair) -- `read_failure` supplies that per-ref
/// check; the archive's own call site has no such per-key read-failure bookkeeping of its own at
/// this point (it already folded any read failure into its own `damaged` list before building
/// `pointers`/`logs`), so it passes `|_| None`, classifying every name in the union, as round 3 did.
/// The error type is a plain `String`, not [`PrikkError`], so a read failure's own message (never
/// wrapped in a `PrikkError` in `verify_refs_with_pointers`'s own pre-existing behavior) and a
/// `classify_ref_state` failure's own `Display` text (captured via `.to_string()` once, here) reach
/// both callers identically to before this function existed -- preserving the store's own `verify`
/// output byte for byte (confirmed on the matrix after this change).
#[allow(clippy::type_complexity)]
pub(crate) fn classify_ref_items(
    pointers: &BTreeMap<String, PointerState>,
    logs: &BTreeMap<String, LogState>,
    read_failure: impl Fn(&str) -> Option<String>,
) -> (
    Vec<(String, std::result::Result<(), String>)>,
    Vec<RefPublicationIssue>,
) {
    let mut names = BTreeSet::new();
    names.extend(pointers.keys().cloned());
    names.extend(logs.keys().cloned());
    let mut issues = Vec::new();
    let mut outcomes = Vec::with_capacity(names.len());
    for ref_name in names {
        if let Some(message) = read_failure(&ref_name) {
            outcomes.push((ref_name, Err(message)));
            continue;
        }
        let pointer = pointers.get(&ref_name);
        let log = logs.get(&ref_name);
        let result = classify_ref_state(&ref_name, pointer, log, &mut issues)
            .map_err(|error| error.to_string());
        outcomes.push((ref_name, result));
    }
    (outcomes, issues)
}

/// The refs `verify` calls failed, each with the sentence `verify` prints for it (0.73.0 part 17 round 3).
pub(crate) type FailedRefs = Vec<(String, String)>;

/// 0.52.0 step 1 Part A round 3 (A-5): restores round 1's own function, removed by round 2 when
/// `archive::export_archive`'s own blocking-publication refusal switched to the full
/// `crate::verify::verify_repository` -- an O(store) regression (round 2's own review found it:
/// 12 MiB/0.8s to 2.18 GiB/5.1s at 1 GiB). This narrow path is O(refs), not O(store): the identical
/// `read_pointers`/`read_logs`/`classify_ref_items` construction `verify_refs_with_pointers` itself runs,
/// read-failure closure included, returning only the issues `classify_ref_items` itself pushes (the
/// pointer<->log tie) -- not `candidate_issues`' own ref-candidate-debris finding, which this part
/// does not ask export to refuse on, and **not yet** piped through
/// `ref_publication::require_retained_evidence` (`archive::export_archive`'s own caller does that
/// separately now, with inputs it computes just as narrowly -- see `refuse_on_blocking_ref_publication`).
///
/// 0.73.0 part 17 round 3: **also returns the refs `verify` calls failed** (`ref <name>: failed: …`: a pointer and a log that no rule explains, or a
/// pointer or log that could not be read), which this function threw away. The first element is the issues, as before; the second is each failed ref
/// and the sentence `verify` prints for it, in the order of the names.
pub(crate) fn classify_live_pointer_log_issues(
    layout: &RepositoryLayout,
    ref_log: &Result<Option<super::container::DecodedRefLog>>,
) -> Result<(Vec<RefPublicationIssue>, FailedRefs)> {
    // The pointer index is read before the object snapshot (0.59.0 RS2a), after the ref log the caller read.
    let pointers_read = replay_pointer_index(layout);
    let objects = ObjectReadSnapshot::open(layout)?;
    let (
        pointers,
        pointer_failures_by_key,
        _pointer_outcomes,
        _trailing_partial_pointer_index_bytes,
    ) = read_pointers(layout, &pointers_read, &objects)?;
    let (logs, _log_record_count, _ref_log_envelopes, log_failures_by_key, _log_outcomes) =
        read_logs(
            &|offset| scan::log_locator(layout, offset),
            &objects,
            &pointers,
            ref_log,
        )?;
    let (ref_items, issues) = classify_ref_items(&pointers, &logs, |ref_name| {
        let ref_name_key = crate::foundation::layout::ref_name_key_bytes(ref_name);
        let pointer_failure = (!pointers.contains_key(ref_name))
            .then(|| pointer_failures_by_key.get(&ref_name_key).cloned())
            .flatten();
        let log_failure = (!logs.contains_key(ref_name))
            .then(|| log_failures_by_key.get(&ref_name_key).cloned())
            .flatten();
        pointer_failure.or(log_failure)
    });
    let failed = ref_items
        .into_iter()
        .filter_map(|(ref_name, outcome)| outcome.err().map(|message| (ref_name, message)))
        .collect();
    Ok((issues, failed))
}

fn next_log_sequence(log: Option<&LogState>) -> Result<u64> {
    u64::try_from(log.map_or(0, |state| state.record_count))
        .ok()
        .and_then(|value| value.checked_add(1))
        .ok_or_else(|| PrikkError::Integrity("ref-log sequence overflow".to_string()))
}

/// **Tolerates a missing `refs/tmp` directory rather than erroring** (recovery-listing-tolerance
/// follow-up): a bare `list_directory` call here used to fail this whole scan -- and, through
/// `verify_refs`'s `Err` being caught into a `Failed` stage outcome, halt every downstream
/// verification stage under `--stop-on-first-error` -- over one missing debris-scan directory. The
/// absence itself is reported by `doctor`'s own sweep over `RepositoryLayout::required_directories`,
/// not here, so this stays a pure scan rather than growing a second way to say "something is
/// missing."
pub(in crate::refs) fn candidate_issues(
    layout: &RepositoryLayout,
) -> Result<Vec<RefPublicationIssue>> {
    let mut issues = Vec::new();
    let dir = layout.refs_dir().join("tmp");
    let relative = layout.repository_relative(&dir)?;
    let Some(entries) = list_directory_tolerating_absence(
        layout.repository_mutation_root(),
        &dir,
        &relative,
        "the ref candidate directory",
    )?
    else {
        return Ok(issues);
    };
    for entry in entries {
        if entry.kind == EntryKind::Regular {
            issues.push(RefPublicationIssue {
                code: "PRIKK-VERIFY-REF-CANDIDATE-DEBRIS",
                ref_name: None,
                message: "non-authoritative ref pointer candidate remains".to_string(),
                blocking: false,
                log_leads: false,
                unproved_lead: false,
                seal_due: false,
                during_import: None,
            });
        } else {
            return Err(PrikkError::Integrity(
                "unexpected non-file in ref candidate directory".to_string(),
            ));
        }
    }
    Ok(issues)
}

fn blocking_issue(code: &'static str, ref_name: &str, message: String) -> RefPublicationIssue {
    RefPublicationIssue {
        code,
        ref_name: Some(ref_name.to_string()),
        message,
        blocking: true,
        log_leads: false,
        unproved_lead: false,
        seal_due: false,
        during_import: None,
    }
}

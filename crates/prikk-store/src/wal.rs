//! Write-ahead log for active patch envelopes.

use std::fs;
use std::path::{Path, PathBuf};

use prikk_error::{PrikkError, Result};
use prikk_object::{ObjectEnvelope, ObjectId, ObjectType};

use crate::foundation::byte_cursor::ByteCursor;
use crate::foundation::file_codec::{
    decode_envelope_file, encode_envelope_file, push_u16, push_u64,
};
use crate::foundation::frame_resync::{
    BoundedScan, ScanBudget, partial_before_sound_frame_message, require_progress,
    scan_budget_exceeded_as_damage_message, sound_frame_after_partial_budgeted, tallied_sha256,
};
use crate::foundation::fsutil::{
    MutationRoot, append_file_required, len_to_u64, read_file_if_exists,
    truncate_existing_file_required, truncate_file_empty_required,
};
use crate::foundation::layout::RepositoryLayout;
use crate::recovery_log::{self, RecoveryRef};

const WAL_RECORD_MAGIC: &[u8; 8] = b"PWALR001";
const WAL_RECORD_VERSION: u16 = 1;
const WAL_HEADER_LEN: usize = 8 + 2 + 8 + 8 + 32;

/// One durable WAL record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalRecord {
    /// Monotonic WAL sequence.
    pub seq: u64,
    /// Exact signed object envelope stored at commit time.
    pub envelope: ObjectEnvelope,
}

/// Outcome of attempting to decode one WAL record frame (RFC 102 Stage 2: isolate-and-continue
/// reading). File identity here is the byte offset a frame attempt started at, not a stored id --
/// a frame that failed to validate has no other identity to report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WalRecordStatus {
    /// The frame at this offset was read and validated successfully.
    Evaluated,
    /// The frame at this offset failed to validate (bad magic/version, checksum mismatch, or a
    /// malformed envelope) -- resync moved past it byte-wise to find the next candidate frame.
    Failed {
        /// The error this frame's own validation raised.
        message: String,
    },
}

/// One attempted WAL record frame's resolved outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalRecordOutcome {
    /// The byte offset within the WAL this frame attempt started at.
    pub offset: usize,
    /// How this frame's own read/validation resolved.
    pub status: WalRecordStatus,
}

/// WAL replay result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalReplay {
    /// Valid records read from the WAL, in file order -- includes records found after a damaged
    /// one (RFC 102 Stage 2), not merely a prefix up to the first failure.
    pub records: Vec<WalRecord>,
    /// Number of trailing bytes ignored as an incomplete final record -- a legitimate torn tail
    /// from an interrupted append, unchanged in meaning from before Stage 2. Zero when the WAL's
    /// end was reached via resync after unrecoverable corruption (see `record_outcomes`) rather
    /// than a genuinely incomplete final frame.
    pub trailing_partial_bytes: usize,
    /// One outcome per attempted frame, in scan order -- both `Evaluated` and `Failed`. A frame
    /// that failed and was then found again via resync (a false-positive magic match inside
    /// corrupted bytes) gets its own entry too; this is deliberately not deduplicated into "one
    /// finding per corrupted region", since each is an independently true statement about what was
    /// attempted at that offset.
    pub record_outcomes: Vec<WalRecordOutcome>,
}

impl WalReplay {
    /// Return true when any attempted frame failed to validate.
    #[must_use]
    pub fn has_item_failure(&self) -> bool {
        self.record_outcomes
            .iter()
            .any(|outcome| matches!(outcome.status, WalRecordStatus::Failed { .. }))
    }

    /// **The reason the next `commit` or `seal` refuses over a damaged record of the queue** (0.73.0 part 15), `None` where none is damaged. The words `commit` prints (it asks this
    /// function), so that `status`, which warns beforehand, is never a second opinion.
    #[must_use]
    pub fn damaged_record_refusal(&self) -> Option<String> {
        self.has_item_failure().then(|| {
            format!(
                "active WAL has a damaged record ({}); run doctor for diagnosis before mutating this repository (a damaged record with \
                 sound ones behind it is not a torn tail, and no automatic repair applies to it)",
                self.damage_summary().unwrap_or_default()
            )
        })
    }

    /// **The reason the next `commit` refuses over an incomplete end of the queue** (0.73.0 part 15), `None` where there is none: the words `commit` prints, and the one repair that applies.
    #[must_use]
    pub fn incomplete_end_refusal(&self) -> Option<String> {
        (self.trailing_partial_bytes != 0).then(|| {
            format!(
                "active WAL has {} trailing partial bytes; run `prikk doctor --repair-wal-tail` before committing",
                self.trailing_partial_bytes
            )
        })
    }

    /// **Why the next `commit` or `seal` will refuse over the shape of the queue** (0.73.0 part 15): a damaged record first (as `commit` meets it first), then an incomplete end. `status` warns with
    /// it, and the JSON of `status` carries it; both ask the functions `commit` asks.
    #[must_use]
    pub fn write_refusal_reason(&self) -> Option<String> {
        self.damaged_record_refusal()
            .or_else(|| self.incomplete_end_refusal())
    }

    /// The refusal a command gives when the active WAL holds a damaged record: it names the damage and points to `doctor` for
    /// **diagnosis** (never to the truncating repair, which applies to a torn tail only).
    #[must_use]
    pub fn damaged_record_error(&self, before: &str) -> PrikkError {
        PrikkError::Integrity(format!(
            "active WAL has a damaged record ({}); run doctor for diagnosis before {before}",
            self.damage_summary().unwrap_or_default()
        ))
    }

    /// The first damaged frame's byte offset and how many **sound** records follow it, when there is one (RFC 160 F3: a repair must
    /// say what it refuses to touch -- a damaged record with intact records behind it is not a torn tail, and truncating "the tail"
    /// would delete them).
    #[must_use]
    pub fn damage_summary(&self) -> Option<String> {
        let first = self
            .record_outcomes
            .iter()
            .find(|outcome| matches!(outcome.status, WalRecordStatus::Failed { .. }))?;
        let sound_after = self
            .record_outcomes
            .iter()
            .filter(|outcome| {
                outcome.offset > first.offset
                    && matches!(outcome.status, WalRecordStatus::Evaluated)
            })
            .count();
        Some(format!(
            "damaged record at byte offset {}; {sound_after} sound record(s) follow it",
            first.offset
        ))
    }
}

/// Result of a safe WAL tail truncation.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct WalRepair {
    /// Number of valid records preserved after repair.
    pub preserved_records: usize,
    /// Number of trailing partial bytes truncated.
    pub truncated_bytes: usize,
    /// Patch object ids of the preserved records, in WAL order. DC-66 criterion 5: a repair against a
    /// queue of N must say *which* authors' work survived, not just how many records — "3 records
    /// preserved" does not answer that for N > 1 the way it unambiguously did for N = 1.
    pub preserved_patch_ids: Vec<ObjectId>,
    /// The recovery-log entry holding **exactly the bytes this repair removed**, appended durably before the truncation (RFC 160 F3
    /// Addendum 1, RFC 168 §3.1): a repair can be wrong about what it removed, torn tail or damage, without anything being lost.
    /// `None` when nothing was removed. Never authority: no classification reads it.
    pub recovery: Option<RecoveryRef>,
    /// RFC 163 §4 (N6): how many of the removed bytes are **complete** records -- their own claimed
    /// length fully present, whatever their checksum -- as opposed to a genuine short fragment. A
    /// crash-torn append can never produce one (its last frame is short by construction); a damaged
    /// *last* record that was otherwise fully written can. Always `0` for a true interrupted-append
    /// tail. Counted from the removed bytes alone, not from `preserved_records` or the file's sound
    /// prefix.
    pub complete_records_removed: usize,
}

/// What removing the newest queued record removes (0.57.0 step 3, S5b).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WalNewestRemoval {
    /// The removed record's Patch id.
    pub(crate) patch_id: ObjectId,
    /// Its WAL sequence number.
    pub(crate) sequence: u64,
    /// The bytes of its frame.
    pub(crate) removed_bytes: usize,
    /// The patch ids that stay queued, in WAL order.
    pub(crate) remaining_patch_ids: Vec<ObjectId>,
    /// The recovery-log entry holding exactly those bytes. `None` in a preview.
    pub(crate) recovery: Option<RecoveryRef>,
}

/// File-backed active-session WAL.
#[derive(Debug, Clone)]
pub struct Wal {
    path: PathBuf,
    mutation: Option<(MutationRoot, PathBuf)>,
    layout: Option<RepositoryLayout>,
}

impl Wal {
    /// Create a WAL handle for a path.
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            mutation: None,
            layout: None,
        }
    }

    /// Create a WAL handle authorized by a validated repository layout, for the active session
    /// named `name` (RFC 108 increment 1: previously hardcoded to `"default"`; the layout stays
    /// the authority on the absolute path, so this only accepts a name rather than building path
    /// segments of its own beyond the relative literal it already carried).
    ///
    /// RFC 108 increment 3a: `name` widened from `&str` to `impl AsRef<Path>`, matching
    /// `layout.rs`'s own `active_*` methods, so a name obtained from `active_session_names()` (an
    /// `OsString`, not necessarily valid UTF-8) reaches this constructor without a lossy `String`
    /// round-trip -- and the relative path is now `layout.active_queue_wal_relative_path(name)`,
    /// derived from the same components as the absolute path, not rebuilt through `format!` (which
    /// cannot even accept a non-UTF-8 name, `Display` requires valid text).
    #[must_use]
    pub fn for_layout(layout: &RepositoryLayout, name: impl AsRef<Path>) -> Self {
        let name = name.as_ref();
        let path = layout.active_queue_wal_path(name);
        let relative = layout.active_queue_wal_relative_path(name);
        Self {
            path,
            mutation: Some((layout.repository_mutation_root().clone(), relative)),
            layout: Some(layout.clone()),
        }
    }

    /// Return the WAL path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Append a signed patch envelope and fsync the WAL file.
    pub fn append_patch(&self, envelope: &ObjectEnvelope) -> Result<u64> {
        Ok(self.append_patch_reporting(envelope)?.0)
    }

    /// [`Wal::append_patch`], plus the sound records this call's own, single `replay()` already
    /// decoded (0.53.0 step 3B, M6): the queue exactly as it stands right after this call --
    /// `replay.records` with the new record appended for a genuine append, or exactly
    /// `replay.records` unchanged for an idempotent retry, where nothing new was appended. Exists
    /// so `append_patch_and_witness` (`commit_boundary/witness.rs`) can fold the witness's running
    /// hash over these same records without a second, redundant `replay()` of the whole queue --
    /// the records this function returns are byte-for-byte what a caller's own subsequent
    /// `self.replay()` would read, had one been made. `append_patch` itself is unchanged in
    /// signature and behaviour for every other caller; this is a strict addition.
    pub(crate) fn append_patch_reporting(
        &self,
        envelope: &ObjectEnvelope,
    ) -> Result<(u64, Vec<WalRecord>)> {
        self.require_current_format()?;
        if envelope.object_type != ObjectType::Patch {
            return Err(PrikkError::ObjectTypeMismatch {
                expected: ObjectType::Patch.to_string(),
                actual: envelope.object_type.to_string(),
            });
        }
        if envelope.signatures.is_empty() {
            return Err(PrikkError::InvalidSignature(
                "commit WAL entries must store signed patch envelopes".to_string(),
            ));
        }
        envelope.validate_strict()?;
        // Patch schema 2 handoff v2 amendment §2: read the authoritative admitted-schema table
        // `format.rs::validate_format2_schema` owns, rather than a second, hand-maintained `!= 1`
        // check -- the same reasoning `lifecycle_cache::replay::read_patch_operations` applies.
        let accepted = crate::format::admitted_schemas(ObjectType::Patch).unwrap_or(&[]);
        if !accepted.contains(&envelope.schema_version) {
            return Err(PrikkError::Integrity(format!(
                "format-2 Patch does not accept envelope schema {} (accepted: {accepted:?})",
                envelope.schema_version
            )));
        }
        // 0.58.0 P2b: the queue record is what makes a commit visible (`status` lists it); the directories its blobs were written
        // into are checked first.
        if let Some(layout) = &self.layout {
            layout.repository_mutation_root().check_held_directories()?;
        }
        let mut replay = self.replay()?;
        if replay.trailing_partial_bytes != 0 {
            return Err(PrikkError::Integrity(
                "cannot append after an incomplete WAL tail".to_string(),
            ));
        }
        // RFC 102 Stage 2: isolate-and-continue reading means a damaged record no longer makes
        // `replay()` itself return `Err` -- append must refuse explicitly, since `next_seq` and
        // "does the last record already match" below are both computed from `replay.records`,
        // which silently omits a damaged record rather than surfacing it as an error here.
        if replay.has_item_failure() {
            return Err(PrikkError::Integrity(
                "cannot append after a damaged WAL record; run doctor before appending".to_string(),
            ));
        }
        let (root, relative) = self.mutation()?;
        match replay.records.last() {
            Some(last) if last.envelope == *envelope => {
                append_file_required(root, relative, &[])?;
                let seq = last.seq;
                return Ok((seq, replay.records));
            }
            _ => {}
        }
        let next_seq = replay.records.last().map_or(Ok(1), |last| {
            last.seq
                .checked_add(1)
                .ok_or_else(|| PrikkError::MalformedData("WAL sequence overflow".to_string()))
        })?;
        let record = WalRecord {
            seq: next_seq,
            envelope: envelope.clone(),
        };
        let bytes = encode_record(&record)?;
        // No `ensure_directory_required` here -- same justification as `truncate_empty_authorized`
        // below (RFC 102 Stage 5, design-v1.md §14.8): `default_active_dir()` is in
        // `required_repository_directories()`, permanent from `init`, and since `d8f5240` made
        // `durable_append` strict, the WAL file must already exist for the append to succeed, so it
        // cannot exist without its directory -- this call could not help even if the directory were
        // somehow absent.
        if relative.parent().is_none() {
            return Err(PrikkError::Io {
                kind: None,
                context: "WAL path has no parent directory".to_string(),
            });
        }
        append_file_required(root, relative, &bytes)?;
        replay.records.push(record);
        Ok((next_seq, replay.records))
    }

    /// Replay valid WAL records from the beginning.
    pub fn replay(&self) -> Result<WalReplay> {
        let Some(bytes) = self.read_bytes()? else {
            return Ok(WalReplay {
                records: Vec::new(),
                trailing_partial_bytes: 0,
                record_outcomes: Vec::new(),
            });
        };
        let replay = decode_records(&bytes)?;
        if let Some(layout) = &self.layout {
            for record in &replay.records {
                crate::format::validate_read_schema(layout.format(), &record.envelope)?;
            }
        }
        Ok(replay)
    }

    /// Safely truncate an incomplete trailing WAL record, if one exists.
    ///
    /// This repairs only the case that FDD-02 defines as safe: valid records followed by an
    /// incomplete final record. **RFC 102 Stage 2**: a mid-stream checksum mismatch in a complete
    /// record no longer makes `decode_records` return `Err` -- it is now an item finding
    /// (`WalReplay::has_item_failure`), which this function refuses on explicitly below rather than
    /// silently truncating around. The only production caller (`doctor.rs`'s `repair_repository`)
    /// already refuses earlier via `doctor_repository`'s own item-outcome reporting; this check is
    /// defense in depth for this function's own contract, not the only thing enforcing it.
    pub fn truncate_trailing_partial(&self) -> Result<WalRepair> {
        // RFC 168 A1, item 2: a repair's entries share one run id; nested inside another repair, this joins its run.
        let _run = crate::recovery_log::begin_run();
        self.require_current_format()?;
        let Some(bytes) = self.read_bytes()? else {
            return Ok(WalRepair {
                preserved_records: 0,
                truncated_bytes: 0,
                preserved_patch_ids: Vec::new(),
                recovery: None,
                complete_records_removed: 0,
            });
        };
        let replay = decode_records(&bytes)?;
        if replay.has_item_failure() {
            // A damaged record is not a torn tail, and this repair truncates only a torn tail: it refuses, and the file is left byte for
            // byte as it was, saying what it will not touch (RFC 160 F3; on 0.47.0 a damaged length was taken for a tail and every
            // record behind it was truncated away).
            return Err(PrikkError::Integrity(format!(
                "WAL has a damaged record ({}); repair does not modify it",
                replay.damage_summary().unwrap_or_default()
            )));
        }
        let preserved_patch_ids: Vec<ObjectId> = replay
            .records
            .iter()
            .map(|record| record.envelope.object_id())
            .collect();
        if replay.trailing_partial_bytes == 0 {
            return Ok(WalRepair {
                preserved_records: replay.records.len(),
                truncated_bytes: 0,
                preserved_patch_ids,
                recovery: None,
                complete_records_removed: 0,
            });
        }
        let current_len = u64::try_from(bytes.len())
            .map_err(|_| PrikkError::MalformedData("WAL length does not fit u64".to_string()))?;
        let trailing = u64::try_from(replay.trailing_partial_bytes).map_err(|_| {
            PrikkError::MalformedData("trailing WAL byte count does not fit u64".to_string())
        })?;
        let repaired_len = current_len.checked_sub(trailing).ok_or_else(|| {
            PrikkError::MalformedData("trailing WAL byte count exceeds file length".to_string())
        })?;
        let (root, relative) = self.mutation()?;
        // **Keep every byte this repair removes** (RFC 160 F3 Addendum 1). A lone damaged record and a true torn tail look the same
        // to the reader, so the repair may be wrong about which it is removing; it must never be wrong *destructively*. The removed
        // bytes go to a recovery file first -- durably (the file synced, then renamed into place, then the directory synced), under
        // the same lock the caller holds -- and only then is the WAL truncated. If the truncation then fails, the WAL is untouched
        // and the recovery file is complete; if it succeeds, the file is the only copy of what was removed.
        let removed = bytes
            .get(usize::try_from(repaired_len).unwrap_or(usize::MAX)..)
            .unwrap_or_default();
        let complete_records_removed = count_complete_record_shapes(removed);
        let recovery = self.save_removed_bytes(root, relative, &bytes, repaired_len)?;
        truncate_existing_file_required(root, relative, repaired_len)?;
        Ok(WalRepair {
            preserved_records: replay.records.len(),
            truncated_bytes: replay.trailing_partial_bytes,
            preserved_patch_ids,
            recovery: Some(recovery),
            complete_records_removed,
        })
    }

    /// The newest queued record, removed whole (0.57.0 step 3, S5b: `prikk uncommit`). **Only a wholly sound WAL**: no damaged
    /// record, no torn tail (those are the repairs', not this). `expected` is the Patch id the caller named; a different newest
    /// record refuses and nothing is written. The bytes removed go to `recovery/log` first, durably, then the file is cut at the
    /// record's start -- the same order [`Self::truncate_trailing_partial`] keeps -- so the cut is undone by the recovery log's
    /// ordinary restore.
    pub(crate) fn remove_newest_record(&self, expected: ObjectId) -> Result<WalNewestRemoval> {
        let _run = recovery_log::begin_run();
        self.require_current_format()?;
        let (bytes, removal, cut_at) = self.newest_removal(expected)?;
        let (root, relative) = self.mutation()?;
        let recovery = self.save_removed_bytes(root, relative, &bytes, cut_at)?;
        truncate_existing_file_required(root, relative, cut_at)?;
        Ok(WalNewestRemoval {
            recovery: Some(recovery),
            ..removal
        })
    }

    /// What [`Self::remove_newest_record`] would remove, without writing anything (the same read, the same refusals).
    pub(crate) fn preview_remove_newest_record(
        &self,
        expected: ObjectId,
    ) -> Result<WalNewestRemoval> {
        self.require_current_format()?;
        self.newest_removal(expected).map(|(_, removal, _)| removal)
    }

    /// The one computation both of the above share: the file's bytes, what removing the newest record removes, and the cut offset.
    fn newest_removal(&self, expected: ObjectId) -> Result<(Vec<u8>, WalNewestRemoval, u64)> {
        let bytes = self.read_bytes()?.unwrap_or_default();
        let replay = decode_records(&bytes)?;
        if replay.has_item_failure() || replay.trailing_partial_bytes != 0 {
            return Err(PrikkError::Precondition(
                "the queue is not wholly sound, and removing a record from it is not this command's job".to_string(),
            ));
        }
        let (Some(newest), Some(start)) = (
            replay.records.last(),
            replay
                .record_outcomes
                .iter()
                .rev()
                .find(|outcome| outcome.status == WalRecordStatus::Evaluated)
                .map(|outcome| outcome.offset),
        ) else {
            return Err(PrikkError::Precondition(
                "the queue holds no commits".to_string(),
            ));
        };
        if newest.envelope.object_id() != expected {
            return Err(PrikkError::Precondition(format!(
                "the newest queued commit is {}, not {expected}; the queue changed",
                newest.envelope.object_id()
            )));
        }
        let cut_at = u64::try_from(start)
            .map_err(|_| PrikkError::MalformedData("WAL offset does not fit u64".to_string()))?;
        let removed_bytes = bytes.len().saturating_sub(start);
        let removal = WalNewestRemoval {
            patch_id: expected,
            sequence: newest.seq,
            removed_bytes,
            remaining_patch_ids: replay
                .records
                .iter()
                .take(replay.records.len().saturating_sub(1))
                .map(|record| record.envelope.object_id())
                .collect(),
            recovery: None,
        };
        Ok((bytes, removal, cut_at))
    }

    /// Append the bytes a repair is about to truncate to `recovery/log` (RFC 168 §3.1), before the truncate.
    fn save_removed_bytes(
        &self,
        root: &MutationRoot,
        relative: &Path,
        file_bytes: &[u8],
        repaired_len: u64,
    ) -> Result<RecoveryRef> {
        let layout = self.layout.as_ref().ok_or_else(|| PrikkError::Io {
            kind: None,
            context: "WAL repair requires a validated repository layout".to_string(),
        })?;
        let source = relative.to_string_lossy().replace('\\', "/");
        let entry = recovery_log::entry_for(layout, &source, file_bytes, repaired_len, "wal")?;
        recovery_log::append(root, &entry)
    }

    /// Report what [`Self::truncate_trailing_partial`] would do, without writing anything (RFC 166
    /// D5, K1): the same read, the same slice of bytes that would be removed, and the same entry
    /// [`recovery_log::entry_for`] builds for its own write -- so the id it names is the one a real
    /// repair appends, by construction, never a second computation that could drift.
    pub(crate) fn preview_truncate_trailing_partial(&self) -> Result<WalRepair> {
        self.require_current_format()?;
        let Some(bytes) = self.read_bytes()? else {
            return Ok(WalRepair {
                preserved_records: 0,
                truncated_bytes: 0,
                preserved_patch_ids: Vec::new(),
                recovery: None,
                complete_records_removed: 0,
            });
        };
        let replay = decode_records(&bytes)?;
        if replay.has_item_failure() {
            return Err(PrikkError::Integrity(format!(
                "WAL has a damaged record ({}); repair does not modify it",
                replay.damage_summary().unwrap_or_default()
            )));
        }
        let preserved_patch_ids: Vec<ObjectId> = replay
            .records
            .iter()
            .map(|record| record.envelope.object_id())
            .collect();
        if replay.trailing_partial_bytes == 0 {
            return Ok(WalRepair {
                preserved_records: replay.records.len(),
                truncated_bytes: 0,
                preserved_patch_ids,
                recovery: None,
                complete_records_removed: 0,
            });
        }
        let current_len = u64::try_from(bytes.len())
            .map_err(|_| PrikkError::MalformedData("WAL length does not fit u64".to_string()))?;
        let trailing = u64::try_from(replay.trailing_partial_bytes).map_err(|_| {
            PrikkError::MalformedData("trailing WAL byte count does not fit u64".to_string())
        })?;
        let repaired_len = current_len.checked_sub(trailing).ok_or_else(|| {
            PrikkError::MalformedData("trailing WAL byte count exceeds file length".to_string())
        })?;
        let (_root, relative) = self.mutation()?;
        let removed = bytes
            .get(usize::try_from(repaired_len).unwrap_or(usize::MAX)..)
            .unwrap_or_default();
        let complete_records_removed = count_complete_record_shapes(removed);
        let source = relative.to_string_lossy().replace('\\', "/");
        let recovery = RecoveryRef {
            id: String::new(),
            source,
            offset: repaired_len,
            len: removed.len() as u64,
        };
        Ok(WalRepair {
            preserved_records: replay.records.len(),
            truncated_bytes: replay.trailing_partial_bytes,
            preserved_patch_ids,
            recovery: Some(recovery),
            complete_records_removed,
        })
    }

    /// Truncate the WAL after a successful publication that made all entries durable elsewhere.
    pub fn truncate_empty(&self) -> Result<()> {
        self.require_current_format()?;
        self.truncate_empty_authorized()
    }

    fn truncate_empty_authorized(&self) -> Result<()> {
        let (root, relative) = self.mutation()?;
        // RFC 102 Stage 5, design-v1.md §14.8: no `ensure_directory_required` here -- unlike
        // `append_patch`'s own call (a separate, not-yet-ruled-on finding from this same round, left
        // untouched), this one is established dead rather than assumed: `default_active_dir()` is in
        // `required_repository_directories()` (`layout.rs:389`), permanent from `init`, and
        // `durable_truncate_to_empty` no longer creates a missing directory to paper over its absence.
        truncate_file_empty_required(root, relative)
    }

    /// Return the next sequence number for append.
    pub fn next_sequence(&self) -> Result<u64> {
        let replay = self.replay()?;
        let Some(last) = replay.records.last() else {
            return Ok(1);
        };
        last.seq
            .checked_add(1)
            .ok_or_else(|| PrikkError::MalformedData("WAL sequence overflow".to_string()))
    }

    fn mutation(&self) -> Result<(&MutationRoot, &Path)> {
        self.mutation
            .as_ref()
            .map(|(root, relative)| (root, relative.as_path()))
            .ok_or_else(|| PrikkError::Io {
                kind: None,
                context: "WAL mutation requires a validated repository layout capability"
                    .to_string(),
            })
    }

    fn require_current_format(&self) -> Result<()> {
        self.layout
            .as_ref()
            .ok_or_else(|| PrikkError::Io {
                kind: None,
                context: "WAL mutation requires a validated repository layout capability"
                    .to_string(),
            })?
            .require_current_format()
    }

    fn read_bytes(&self) -> Result<Option<Vec<u8>>> {
        if let Some((root, relative)) = &self.mutation {
            // 0.49.0 step 5, D11/P1: declared once, here, so every caller of `Wal::replay` is
            // covered without needing to know this guard exists.
            #[cfg(test)]
            let _whole_read_scope =
                crate::foundation::fsutil::whole_read_guard::declare("wal-replay");
            read_file_if_exists(root, relative)
        } else {
            match fs::read(&self.path) {
                Ok(bytes) => Ok(Some(bytes)),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(error.into()),
            }
        }
    }
}

fn encode_record(record: &WalRecord) -> Result<Vec<u8>> {
    let body = encode_envelope_file(&record.envelope)?;
    frame_record(record.seq, &body)
}

/// RFC 166 D2: the exact frame checksum this record's own header carries -- the commit witness's
/// own W2 field, naming *which* durable frame was acknowledged, not only its sequence number.
pub(crate) fn record_frame_checksum(record: &WalRecord) -> Result<[u8; 32]> {
    let body = encode_envelope_file(&record.envelope)?;
    let body_len = len_to_u64(body.len())?;
    Ok(record_checksum(record.seq, body_len, &body))
}

#[cfg(test)]
/// Encode one WAL record exactly as the writer would, for a test that needs the bytes without the
/// write.
pub(crate) fn encode_record_for_test(record: &WalRecord) -> Result<Vec<u8>> {
    let body = crate::foundation::file_codec::encode_envelope_file_structural(&record.envelope)?;
    frame_record(record.seq, &body)
}

fn frame_record(sequence: u64, body: &[u8]) -> Result<Vec<u8>> {
    let body_len = len_to_u64(body.len())?;
    let checksum = record_checksum(sequence, body_len, body);
    let mut out = Vec::with_capacity(WAL_HEADER_LEN + body.len());
    out.extend_from_slice(WAL_RECORD_MAGIC);
    push_u16(&mut out, WAL_RECORD_VERSION);
    push_u64(&mut out, sequence);
    push_u64(&mut out, body_len);
    out.extend_from_slice(&checksum);
    out.extend_from_slice(body);
    Ok(out)
}

/// Result of attempting to parse one frame at a given offset.
enum FrameAttempt {
    /// A complete, checksummed, decodable record.
    Record {
        record: WalRecord,
        next_offset: usize,
    },
    /// A structurally incomplete final frame -- too few bytes remain for a full header, or the
    /// header parsed but its claimed body does not fully fit the remaining bytes. Legitimate torn
    /// tail from an interrupted append; unchanged in meaning from before Stage 2. Only ever reached
    /// when `offset` is within one frame's length of the true end of `bytes` (see the module doc on
    /// `WalReplay::trailing_partial_bytes`), so there is nothing left to resync into either way.
    TrailingPartial { remaining: usize },
    /// The frame at this offset failed to validate for a reason that is not "ran out of bytes":
    /// bad magic/version, checksum mismatch, or a malformed envelope after the checksum passed.
    Invalid { message: String },
}

/// Attempt to parse one frame at `offset`. Never trusts a not-yet-checksum-validated header's own
/// `body_len` for anything beyond locating where its claimed body would end -- the checksum, not
/// the length field, is what makes a `Record` result trustworthy.
///
/// RFC 167 D1: charges `budget` with the claimed body's length right before hashing it, whether this
/// call is the reader's own ordinary per-offset attempt (the broad placement, in [`decode_records`])
/// or one candidate inside [`sound_frame_after_partial_budgeted`]'s own scan (the narrow placement) --
/// this one function is both placements' single choke point for the WAL, since both call it.
fn parse_frame_at(bytes: &[u8], offset: usize, budget: &mut ScanBudget) -> FrameAttempt {
    let remaining = bytes.len().saturating_sub(offset);
    if remaining < WAL_HEADER_LEN {
        return FrameAttempt::TrailingPartial { remaining };
    }
    let header_end = offset + WAL_HEADER_LEN;
    // In range by construction: `remaining >= WAL_HEADER_LEN` was just checked above -- `.get()`
    // used anyway to satisfy `clippy::indexing_slicing`, not because this can fail.
    let Some(header) = bytes.get(offset..header_end) else {
        return FrameAttempt::TrailingPartial { remaining };
    };
    let header_values = match parse_header(header) {
        Ok(values) => values,
        Err(err) => {
            return FrameAttempt::Invalid {
                message: err.to_string(),
            };
        }
    };
    let Ok(body_len) = usize::try_from(header_values.body_len) else {
        return FrameAttempt::Invalid {
            message: "WAL body length does not fit usize".to_string(),
        };
    };
    let Some(body_end) = header_end.checked_add(body_len) else {
        return FrameAttempt::Invalid {
            message: "WAL body end overflow".to_string(),
        };
    };
    let Some(body) = bytes.get(header_end..body_end) else {
        return FrameAttempt::TrailingPartial { remaining };
    };
    budget.charge((body.len() + WAL_HEADER_LEN) as u64);
    let expected = record_checksum(header_values.seq, header_values.body_len, body);
    if expected != header_values.checksum {
        return FrameAttempt::Invalid {
            message: format!("WAL checksum mismatch at byte offset {offset}"),
        };
    }
    match decode_envelope_file(body) {
        Ok(envelope) => FrameAttempt::Record {
            record: WalRecord {
                seq: header_values.seq,
                envelope,
            },
            next_offset: body_end,
        },
        Err(err) => FrameAttempt::Invalid {
            message: err.to_string(),
        },
    }
}

/// RFC 163 §4 (N6): whether a full-length record frame's *shape* is present at `bytes[0..]` -- magic,
/// version, and a claimed body that both fully fit -- whatever its checksum or envelope decode says.
/// Distinct from [`parse_frame_at`]'s own job (which also validates the checksum and decides
/// tail-vs-damage): this only answers "was every byte a complete record of this length would have
/// present," so a damaged-but-otherwise-whole record counts and a genuinely short fragment or
/// unparseable garbage (a bad magic, for instance) does not. Returns the shape's own length when one
/// is present.
fn full_length_record_shape_len(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < WAL_HEADER_LEN {
        return None;
    }
    let header = bytes.get(..WAL_HEADER_LEN)?;
    let header_values = parse_header(header).ok()?;
    let body_len = usize::try_from(header_values.body_len).ok()?;
    let header_end = WAL_HEADER_LEN;
    let body_end = header_end.checked_add(body_len)?;
    bytes.get(header_end..body_end)?;
    Some(body_end)
}

/// RFC 163 §4 (N6): how many complete record shapes (see [`full_length_record_shape_len`]) are
/// packed, back to back, at the start of `removed` -- the bytes a tail truncation is about to take
/// away. Stops at the first byte range that is not a complete shape (a genuine short fragment, or
/// bytes with no plausible header at all, such as zeros or random garbage): those are never counted,
/// matching M3's own zeros/garbage tail rows, which must never be reported as "records removed."
fn count_complete_record_shapes(removed: &[u8]) -> usize {
    let mut offset = 0;
    let mut count = 0;
    while let Some(shape_len) = full_length_record_shape_len(removed.get(offset..).unwrap_or(&[])) {
        count += 1;
        let Some(next) = offset.checked_add(shape_len).filter(|next| *next > offset) else {
            break;
        };
        offset = next;
    }
    count
}

/// RFC 102 Stage 2: isolate-and-continue reading. A frame that fails to validate no longer aborts
/// replay -- its offset and error are recorded as a `Failed` outcome, and
/// `frame_resync::resync_to_next_magic` (RFC 102 Stage 3: extracted here, reused by `refs/log.rs`
/// and by the container read path rather than a third copy) finds the next candidate frame so every
/// subsequent sound record is still read. Corruption is therefore confined to the records it
/// actually damaged, matching amended constraint 5's blast-radius requirement (RFC 102 §3, §6.3a).
/// This never returns `Err` for a decode-level problem -- only for conditions that are not about
/// this WAL's own content, which is why the return type stays `Result` at all: none exist below,
/// `decode_records` cannot fail, kept fallible for API stability and because `parse_header`'s errors
/// are folded into `FrameAttempt::Invalid` rather than raised.
pub(crate) fn decode_records(bytes: &[u8]) -> Result<WalReplay> {
    let mut records = Vec::new();
    let mut record_outcomes = Vec::new();
    let mut offset = 0_usize;
    // RFC 167 D1: one budget per decode call, shared by both placements below.
    let mut budget = ScanBudget::for_input(bytes.len());
    loop {
        // The broad placement: checked once per outer iteration, so cost this reader's own ordinary
        // per-offset attempt paid (via `parse_frame_at`, just below) on earlier iterations is caught
        // even when no `TrailingPartial`/`Invalid` arm's own scan ever runs.
        if budget.exceeded() {
            record_outcomes.push(WalRecordOutcome {
                offset,
                status: WalRecordStatus::Failed {
                    message: scan_budget_exceeded_as_damage_message(offset),
                },
            });
            return Ok(WalReplay {
                records,
                trailing_partial_bytes: 0,
                record_outcomes,
            });
        }
        match parse_frame_at(bytes, offset, &mut budget) {
            FrameAttempt::Record {
                record,
                next_offset,
            } => {
                record_outcomes.push(WalRecordOutcome {
                    offset,
                    status: WalRecordStatus::Evaluated,
                });
                records.push(record);
                offset = require_progress("wal", offset, next_offset)?;
            }
            FrameAttempt::TrailingPartial { remaining } => {
                // RFC 160 F3: a torn tail is a prefix of ONE frame. If a sound frame starts in the remainder, this is damage.
                let sound_after = sound_frame_after_partial_budgeted(
                    bytes,
                    offset,
                    WAL_RECORD_MAGIC.as_slice(),
                    &mut budget,
                    |c, budget| {
                        matches!(
                            parse_frame_at(bytes, c, budget),
                            FrameAttempt::Record { .. }
                        )
                    },
                );
                let next = match sound_after {
                    BoundedScan::NoSoundFrame => {
                        return Ok(WalReplay {
                            records,
                            trailing_partial_bytes: remaining,
                            record_outcomes,
                        });
                    }
                    BoundedScan::Undetermined => {
                        record_outcomes.push(WalRecordOutcome {
                            offset,
                            status: WalRecordStatus::Failed {
                                message: scan_budget_exceeded_as_damage_message(offset),
                            },
                        });
                        return Ok(WalReplay {
                            records,
                            trailing_partial_bytes: 0,
                            record_outcomes,
                        });
                    }
                    BoundedScan::Sound(next) => next,
                };
                let message = partial_before_sound_frame_message(offset, next);
                record_outcomes.push(WalRecordOutcome {
                    offset,
                    status: WalRecordStatus::Failed { message },
                });
                offset = require_progress("wal", offset, next)?;
            }
            FrameAttempt::Invalid { message } => {
                // RFC 162 rule 3: a log ends at its last sound record. An invalid frame (bad magic, checksum mismatch, a malformed
                // envelope) is damage **only if a sound frame follows it somewhere in the rest of the buffer** -- otherwise this
                // frame and everything after it is tail, whatever its shape (zeros, random bytes, a stray magic-like sequence),
                // exactly as `TrailingPartial`'s own arm above already treats a header that runs past the end of the buffer. Before
                // this fix, an invalid frame with nothing sound after it was pushed as a permanent `Failed` outcome and
                // `trailing_partial_bytes` was left at `0` -- the exact mechanism behind M3's "100 zero bytes" / "4,096 zero bytes" /
                // "100 random bytes" rows staying refused forever, since nothing ever reported them as a repairable tail.
                let sound_after = sound_frame_after_partial_budgeted(
                    bytes,
                    offset,
                    WAL_RECORD_MAGIC.as_slice(),
                    &mut budget,
                    |c, budget| {
                        matches!(
                            parse_frame_at(bytes, c, budget),
                            FrameAttempt::Record { .. }
                        )
                    },
                );
                let next = match sound_after {
                    BoundedScan::NoSoundFrame => {
                        return Ok(WalReplay {
                            records,
                            trailing_partial_bytes: bytes.len().saturating_sub(offset),
                            record_outcomes,
                        });
                    }
                    BoundedScan::Undetermined => {
                        record_outcomes.push(WalRecordOutcome {
                            offset,
                            status: WalRecordStatus::Failed {
                                message: format!(
                                    "{message}; {}",
                                    scan_budget_exceeded_as_damage_message(offset)
                                ),
                            },
                        });
                        return Ok(WalReplay {
                            records,
                            trailing_partial_bytes: 0,
                            record_outcomes,
                        });
                    }
                    BoundedScan::Sound(next) => next,
                };
                record_outcomes.push(WalRecordOutcome {
                    offset,
                    status: WalRecordStatus::Failed { message },
                });
                offset = require_progress("wal", offset, next)?;
            }
        }
    }
}

struct WalHeader {
    seq: u64,
    body_len: u64,
    checksum: [u8; 32],
}

fn parse_header(header: &[u8]) -> Result<WalHeader> {
    let mut cursor = ByteCursor::new(header);
    let magic = cursor.read_array::<8>()?;
    if &magic != WAL_RECORD_MAGIC {
        return Err(PrikkError::MalformedData(
            "invalid WAL record magic".to_string(),
        ));
    }
    let version = cursor.read_u16()?;
    if version != WAL_RECORD_VERSION {
        return Err(PrikkError::UnsupportedFormatVersion(u32::from(version)));
    }
    let seq = cursor.read_u64()?;
    let body_len = cursor.read_u64()?;
    let checksum = cursor.read_array::<32>()?;
    if !cursor.is_finished() {
        return Err(PrikkError::MalformedData(
            "trailing bytes in WAL header".to_string(),
        ));
    }
    Ok(WalHeader {
        seq,
        body_len,
        checksum,
    })
}

fn record_checksum(seq: u64, body_len: u64, body: &[u8]) -> [u8; 32] {
    let mut preimage = Vec::with_capacity(8 + 2 + 8 + 8 + body.len());
    preimage.extend_from_slice(WAL_RECORD_MAGIC);
    preimage.extend_from_slice(&WAL_RECORD_VERSION.to_be_bytes());
    preimage.extend_from_slice(&seq.to_be_bytes());
    preimage.extend_from_slice(&body_len.to_be_bytes());
    preimage.extend_from_slice(body);
    tallied_sha256(&preimage)
}

// Repository mutation is implemented on Linux, macOS and Windows (`platform-support.md`); the
// tests that need a Linux-only or Unix-only mechanism carry their own narrower gate.
#[cfg(test)]
mod tests;

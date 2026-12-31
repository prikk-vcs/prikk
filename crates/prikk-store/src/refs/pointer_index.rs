//! Ref-pointer index: append-only, rebuildable, off the durability path (RFC 102 Stage 4, Step 0
//! §13.4, ruled in design-v1.md §13.4). Same *pattern* as the object index (`index.rs`) -- append-only,
//! last-entry-wins lookup, rebuildable by scan -- but its own type and its own container: the ruling
//! is explicit that `index.rs`'s already-shipped object-index schema is never widened for this.
//!
//! One framed record per entry: `ref_name_key` (`sha256(ref_name)`, `layout::ref_name_key_bytes` --
//! the ruling's own point: this key already exists, naming every ref pointer/log file on disk today,
//! and did not need inventing), the human-readable `ref_name` itself, and the RefState id it names.
//! **`ref_name` is carried here even though `ref_name_key` alone would suffice for lookup** --
//! preserving `refs/pointer.rs`'s own existing coherence check (`read_one_pointer`'s `payload.
//! ref_name != pointer.ref_name`, `refs/verify/scan.rs`): the pointer's own claimed name must agree
//! with the RefState object's claimed name, an independent cross-check this entry would silently
//! lose if it carried only the hash. **No `update_seq` field** -- it would duplicate the RefState
//! object's own `RefStatePayload.update_seq`, which every consumer already cross-validates against
//! (`refs/verify.rs`'s `PointerState.payload`), so a second, independently-writable copy here would
//! only be a place for the two to silently disagree, not a fact anything reads.
//!
//! **This is the crash-safety-critical half of publication.** A single durable append here *is* the
//! publish (Step 0 §13.3: "an append-only record has no candidate value to stage -- the append is the
//! publish"), appended **before** the corresponding ref-log container record (`refs/container.rs`) --
//! unchanged from today's pointer-first ordering (Step 0's own "must not change" list), just backed by
//! a container append instead of a candidate-write-then-promote file dance. `refs/tmp/`'s candidate
//! mechanism has no equivalent here because there is nothing left for it to stage.

use prikk_error::{PrikkError, Result};
use prikk_object::ObjectId;

use crate::foundation::byte_cursor::ByteCursor;
use crate::foundation::file_codec::{push_bytes_u64, push_u16};
use crate::foundation::frame_resync::{
    BoundedScan, ScanBudget, complete_by_checksum, partial_before_sound_frame_message,
    require_progress, resync_to_next_magic, scan_budget_exceeded_as_damage_message,
    sound_frame_after_partial_budgeted, tallied_sha256,
};
use crate::foundation::fsutil::{
    append_file_required, len_to_u64, read_file_if_exists, truncate_existing_file_required,
};
use crate::foundation::generation::{self, resolve_live_slot};
use crate::foundation::layout::{ContainerSlot, RepositoryLayout};

/// The ref pointer index's own existing damage text, reused verbatim by Part E2's deduction (rule 3)
/// when the entries needed to deduce a live slot cannot themselves be read.
///
/// 0.50.0 P3c: names the rebuild directly, not `doctor` -- `doctor` itself reads the pointer index
/// to report on it, and reading it is exactly what fails here, so "run doctor" sent the user in a
/// circle. `--rebuild-pointer-index` re-derives the index from the ref log, which this damage does
/// not touch.
const POINTER_INDEX_DAMAGE_TEXT: &str = "ref pointer index has a damaged entry; run `prikk doctor --rebuild-pointer-index \
     --plan-only`, then `prikk doctor --rebuild-pointer-index`";

/// The error a read gives where the pointer index holds nothing of a ref (or of any) and the ref log holds a record of it (0.73.0 part 17): the
/// words of a damaged index, which name the way out, so that a lost index is never read as an empty history.
pub(crate) fn pointer_index_lost_error() -> PrikkError {
    PrikkError::Integrity(POINTER_INDEX_DAMAGE_TEXT.to_string())
}

/// Handoff 165 Q1b: the generation log is lost and the two slots fit two different histories --
/// not damage (both decode cleanly), and not a state either slot's content can decide. Unlike the
/// received index or the trust policy container, the pointer index has a real way out regardless:
/// the rebuild never reads either slot, so it is unaffected by which one the ambiguity would have
/// picked.
const POINTER_INDEX_AMBIGUOUS_TEXT: &str = "ref pointer index's generation log is lost, and its two slots fit two different \
     histories; run `prikk doctor --rebuild-pointer-index --plan-only`, then `prikk doctor \
     --rebuild-pointer-index` -- the ref log decides, not either slot";

/// The exact reduction `compact_ref_pointer_index` performs: last entry per `ref_name_key` survives,
/// in the order each key's own last occurrence appears in `entries`. Factored out so Part E3's
/// deduction (`C = compaction(A)`) uses the identical logic the real compactor uses, rather than a
/// second implementation that could drift from it.
pub(crate) fn reduce_pointer_index_entries(
    entries: Vec<PointerIndexEntry>,
) -> Vec<PointerIndexEntry> {
    let mut reduced: Vec<PointerIndexEntry> = Vec::new();
    for entry in entries {
        fold_one_pointer_index_entry(&mut reduced, entry);
    }
    reduced
}

/// One step of the same reduction, exposed so Part E4's deduction can maintain the running
/// `compaction(P)` for every prefix `P` of A's entries in one pass -- recomputing the whole
/// reduction from scratch for each candidate `P` would make the deduction quadratic in the number
/// of entries, not linear.
pub(crate) fn fold_one_pointer_index_entry(
    running: &mut Vec<PointerIndexEntry>,
    entry: PointerIndexEntry,
) {
    running.retain(|existing: &PointerIndexEntry| existing.ref_name_key != entry.ref_name_key);
    running.push(entry);
}

/// Part E2's decoder for content-based deduction: the entries themselves, compared by value, plus
/// whether the decode hit a damaged record.
pub(crate) fn decode_pointer_index_entries_for_resolver(
    bytes: &[u8],
) -> Result<generation::DecodedEntries<PointerIndexEntry>> {
    let replay = decode_pointer_index_records(bytes)?;
    Ok(generation::DecodedEntries {
        damaged: replay.has_item_failure(),
        entries: replay.entries,
    })
}

/// 0.50.0 P3c: whether the pointer index itself cannot be read past damage right now -- read
/// directly, the same two ways `lookup_ref_pointer` already combines (the live slot's own content
/// fails to decode, or -- the rarer case -- the generation log is ambiguous and deduction itself
/// cannot be made), so `doctor`'s own `PRIKK-DOCTOR-CURRENT-BRANCH` issue (pushed before the main
/// verification pass runs) can tell "the pointer names a bad branch" apart from "the index needed
/// to resolve any branch is broken" without matching either case's message text.
pub(crate) fn pointer_index_interior_damage(layout: &RepositoryLayout) -> Option<String> {
    match replay_pointer_index(layout) {
        Ok(replay) if replay.has_item_failure() => Some(POINTER_INDEX_DAMAGE_TEXT.to_string()),
        Ok(_) => None,
        Err(err) => Some(err.to_string()),
    }
}

const POINTER_INDEX_MAGIC: &[u8; 8] = b"PREFPTI1";
const POINTER_INDEX_VERSION: u16 = 1;
const POINTER_INDEX_HEADER_LEN: usize = 8 + 2 + 8 + 32;

/// One ref-pointer-index entry: the published RefState id for one `ref_name_key`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub(crate) struct PointerIndexEntry {
    pub(crate) ref_name_key: [u8; 32],
    pub(crate) ref_name: String,
    pub(crate) ref_state_id: ObjectId,
}

/// Outcome of attempting to decode one pointer-index record frame. Mirrors `index::IndexRecordStatus`.
///
/// RFC 131 §3/§5: `pub(in crate::refs)`, not `pub(crate)`, on this and the two structs below --
/// `pointer_index` is already a private submodule of `refs`, so this changes no real reach; it
/// makes that already-true fact explicit. `PointerIndexEntry` itself stays `pub(crate)`: `compact`
/// constructs and reads it directly, a real crate-wide need these three do not have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::refs) enum PointerIndexRecordStatus {
    Evaluated,
    Failed { message: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::refs) struct PointerIndexRecordOutcome {
    pub(in crate::refs) offset: usize,
    pub(in crate::refs) status: PointerIndexRecordStatus,
}

/// The type itself must stay `pub(crate)`: `replay_pointer_index` (a `pub(crate)` fn) returns it,
/// and Rust requires a function's return type to be at least as visible as the function -- a type
/// cannot be narrower than the least-restrictive signature that names it, regardless of whether
/// every caller ever writes the type name explicitly (found by trying the narrower form first and
/// letting the compiler reject it, not assumed). `record_outcomes` still narrows safely: nothing
/// outside `refs` reads it directly, only through `has_item_failure`. `trailing_partial_bytes`/
/// `tail_offset` widened to `pub(crate)` for RFC 164 round 2 Addendum 1: `compact::compact_ref_
/// pointer_index` now also refuses on the live slot's own tail, not only the generation log's (the
/// Addendum's own "quieter shape" -- a tail silently compacted away, with no recovery file and no
/// line saying so).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub(crate) struct PointerIndexReplay {
    pub(crate) entries: Vec<PointerIndexEntry>,
    pub(crate) trailing_partial_bytes: usize,
    /// The byte offset where the last sound record ends -- equivalently, where `trailing_partial_bytes`
    /// (if any) begins. RFC 163 §2's refusal names this directly, so it comes from the same decode loop
    /// that already stops here, rather than a second pass over `bytes.len() - trailing_partial_bytes`.
    pub(crate) tail_offset: usize,
    pub(in crate::refs) record_outcomes: Vec<PointerIndexRecordOutcome>,
}

impl PointerIndexReplay {
    #[must_use]
    pub(crate) fn has_item_failure(&self) -> bool {
        self.record_outcomes
            .iter()
            .any(|outcome| matches!(outcome.status, PointerIndexRecordStatus::Failed { .. }))
    }

    /// Whether the newest record of the slot failed to decode. A publication that stopped between the pointer and the ref log leaves its record **last**
    /// (it blocks every other publication), so a damaged last record may be one.
    #[must_use]
    pub(crate) fn newest_record_failed(&self) -> bool {
        self.record_outcomes.last().is_some_and(|outcome| {
            matches!(outcome.status, PointerIndexRecordStatus::Failed { .. })
        })
    }

    /// The byte offsets of the records that failed to decode, in file order: what a rebuild leaves out of the new index.
    #[must_use]
    pub(crate) fn failed_record_offsets(&self) -> Vec<usize> {
        self.record_outcomes
            .iter()
            .filter(|outcome| matches!(outcome.status, PointerIndexRecordStatus::Failed { .. }))
            .map(|outcome| outcome.offset)
            .collect()
    }

    /// `(records decoded, frames reported failed, trailing partial bytes)` -- the three counts RFC 160's cross-cutting suites (P4's
    /// hostile-length cases, R3's termination/outcome-count property) need, without leaking `PointerIndexRecordStatus` (`pub(in
    /// crate::refs)`) past this module's own boundary.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn counts(&self) -> (usize, usize, usize) {
        let failed = self
            .record_outcomes
            .iter()
            .filter(|outcome| matches!(outcome.status, PointerIndexRecordStatus::Failed { .. }))
            .count();
        (self.entries.len(), failed, self.trailing_partial_bytes)
    }
}

fn encode_entry_body(entry: &PointerIndexEntry) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    body.extend_from_slice(&entry.ref_name_key);
    push_bytes_u64(&mut body, entry.ref_name.as_bytes())?;
    body.extend_from_slice(entry.ref_state_id.as_bytes());
    Ok(body)
}

fn decode_entry_body(body: &[u8]) -> Result<PointerIndexEntry> {
    let mut cursor = ByteCursor::new(body);
    let ref_name_key = cursor.read_array::<32>()?;
    let ref_name_bytes = cursor.read_bytes_u64()?;
    let ref_name = String::from_utf8(ref_name_bytes)
        .map_err(|err| PrikkError::MalformedData(format!("invalid ref name utf-8: {err}")))?;
    let ref_state_id = ObjectId::from_bytes(cursor.read_array::<32>()?);
    if !cursor.is_finished() {
        return Err(PrikkError::MalformedData(
            "trailing bytes in pointer index entry body".to_string(),
        ));
    }
    Ok(PointerIndexEntry {
        ref_name_key,
        ref_name,
        ref_state_id,
    })
}

/// Encode one pointer-index record: length-prefixed body plus checksum, the exact bytes the shared
/// index container appends.
pub(crate) fn encode_pointer_index_record(entry: &PointerIndexEntry) -> Result<Vec<u8>> {
    let body = encode_entry_body(entry)?;
    let body_len = len_to_u64(body.len())?;
    let checksum = record_checksum(body_len, &body);
    let mut out = Vec::with_capacity(POINTER_INDEX_HEADER_LEN + body.len());
    out.extend_from_slice(POINTER_INDEX_MAGIC);
    push_u16(&mut out, POINTER_INDEX_VERSION);
    out.extend_from_slice(&body_len.to_be_bytes());
    out.extend_from_slice(&checksum);
    out.extend_from_slice(&body);
    Ok(out)
}

fn record_checksum(body_len: u64, body: &[u8]) -> [u8; 32] {
    let mut preimage = Vec::new();
    preimage.extend_from_slice(POINTER_INDEX_MAGIC);
    preimage.extend_from_slice(&POINTER_INDEX_VERSION.to_be_bytes());
    preimage.extend_from_slice(&body_len.to_be_bytes());
    preimage.extend_from_slice(body);
    tallied_sha256(&preimage)
}

struct PointerIndexHeader {
    body_len: u64,
    checksum: [u8; 32],
}

fn parse_header(header: &[u8]) -> Result<PointerIndexHeader> {
    let mut cursor = ByteCursor::new(header);
    let magic = cursor.read_array::<8>()?;
    if &magic != POINTER_INDEX_MAGIC {
        return Err(PrikkError::MalformedData(
            "invalid pointer index record magic".to_string(),
        ));
    }
    let version = cursor.read_u16()?;
    if version != POINTER_INDEX_VERSION {
        return Err(PrikkError::UnsupportedFormatVersion(u32::from(version)));
    }
    let body_len = cursor.read_u64()?;
    let checksum = cursor.read_array::<32>()?;
    if !cursor.is_finished() {
        return Err(PrikkError::MalformedData(
            "trailing bytes in pointer index header".to_string(),
        ));
    }
    Ok(PointerIndexHeader { body_len, checksum })
}

enum FrameAttempt {
    Record {
        entry: PointerIndexEntry,
        next_offset: usize,
    },
    TrailingPartial {
        remaining: usize,
    },
    Invalid {
        message: String,
        /// RFC 164 §9: a complete record (full header, full claimed body) whose checksum or
        /// envelope fails is never the harmless remnant of an interrupted append -- excluded from
        /// RFC 162 rule 3's "damage only if a sound record follows" check and stays a failed item
        /// unconditionally. `false` for a header that is not this format's own (bad magic/version)
        /// or a length claim the bytes cannot satisfy, which stay tail-eligible.
        never_a_tail: bool,
    },
}

fn parse_frame_at(bytes: &[u8], offset: usize, budget: &mut ScanBudget) -> FrameAttempt {
    let remaining = bytes.len().saturating_sub(offset);
    if remaining < POINTER_INDEX_HEADER_LEN {
        return FrameAttempt::TrailingPartial { remaining };
    }
    let header_end = offset + POINTER_INDEX_HEADER_LEN;
    let Some(header) = bytes.get(offset..header_end) else {
        return FrameAttempt::TrailingPartial { remaining };
    };
    let header_values = match parse_header(header) {
        Ok(values) => values,
        Err(err) => {
            // RFC 164 §9.2: a corrupted magic or version byte alone does not rule out a complete,
            // fully written record -- the checksum decides, computed with this format's own real
            // magic and version.
            if complete_by_checksum(
                bytes,
                offset,
                POINTER_INDEX_HEADER_LEN,
                budget,
                record_checksum,
            )
            .is_some()
            {
                return FrameAttempt::Invalid {
                    message: format!("{err}, but a complete record's own checksum verifies"),
                    never_a_tail: true,
                };
            }
            return FrameAttempt::Invalid {
                message: err.to_string(),
                never_a_tail: false,
            };
        }
    };
    let Ok(body_len) = usize::try_from(header_values.body_len) else {
        return FrameAttempt::Invalid {
            message: "pointer index body length does not fit usize".to_string(),
            never_a_tail: false,
        };
    };
    let Some(body_end) = header_end.checked_add(body_len) else {
        return FrameAttempt::Invalid {
            message: "pointer index body end overflow".to_string(),
            never_a_tail: false,
        };
    };
    let Some(body) = bytes.get(header_end..body_end) else {
        // RFC 164 §9.2: a corrupted length field can claim a body past the end of the file -- before
        // conceding this is a torn tail, check whether the checksum verifies against the length to the
        // end of the file instead.
        if complete_by_checksum(
            bytes,
            offset,
            POINTER_INDEX_HEADER_LEN,
            budget,
            record_checksum,
        )
        .is_some()
        {
            return FrameAttempt::Invalid {
                message:
                    "pointer index record length claims more bytes than remain, but a complete \
                          record's own checksum verifies against the length to the end of the file"
                        .to_string(),
                never_a_tail: true,
            };
        }
        return FrameAttempt::TrailingPartial { remaining };
    };
    budget.charge((body.len() + POINTER_INDEX_HEADER_LEN) as u64);
    let expected = record_checksum(header_values.body_len, body);
    if expected != header_values.checksum {
        // RFC 164 §9: a complete record (full header, full claimed body) whose checksum fails was
        // fully written -- corruption, not a crash mid-write.
        return FrameAttempt::Invalid {
            message: format!("pointer index checksum mismatch at byte offset {offset}"),
            never_a_tail: true,
        };
    }
    match decode_entry_body(body) {
        Ok(entry) => FrameAttempt::Record {
            entry,
            next_offset: body_end,
        },
        Err(err) => FrameAttempt::Invalid {
            message: err.to_string(),
            never_a_tail: true,
        },
    }
}

/// Isolate-and-continue reading, matching every other reader in the codebase (`frame_resync::
/// resync_to_next_magic`, not re-derived): a damaged pointer-index entry is named at its own offset
/// and the scan continues past it.
pub(crate) fn decode_pointer_index_records(bytes: &[u8]) -> Result<PointerIndexReplay> {
    let mut entries = Vec::new();
    let mut record_outcomes = Vec::new();
    let mut offset = 0_usize;
    let mut budget = ScanBudget::for_input(bytes.len());
    loop {
        if budget.exceeded() {
            record_outcomes.push(PointerIndexRecordOutcome {
                offset,
                status: PointerIndexRecordStatus::Failed {
                    message: scan_budget_exceeded_as_damage_message(offset),
                },
            });
            return Ok(PointerIndexReplay {
                entries,
                trailing_partial_bytes: 0,
                tail_offset: offset,
                record_outcomes,
            });
        }
        match parse_frame_at(bytes, offset, &mut budget) {
            FrameAttempt::Record { entry, next_offset } => {
                record_outcomes.push(PointerIndexRecordOutcome {
                    offset,
                    status: PointerIndexRecordStatus::Evaluated,
                });
                entries.push(entry);
                offset = require_progress("pointer index", offset, next_offset)?;
            }
            FrameAttempt::TrailingPartial { remaining } => {
                // RFC 160 F3: a torn tail is a prefix of ONE frame. If a sound frame starts in the remainder, this is damage.
                let sound_after = sound_frame_after_partial_budgeted(
                    bytes,
                    offset,
                    POINTER_INDEX_MAGIC.as_slice(),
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
                        return Ok(PointerIndexReplay {
                            entries,
                            trailing_partial_bytes: remaining,
                            tail_offset: offset,
                            record_outcomes,
                        });
                    }
                    BoundedScan::Undetermined => {
                        record_outcomes.push(PointerIndexRecordOutcome {
                            offset,
                            status: PointerIndexRecordStatus::Failed {
                                message: scan_budget_exceeded_as_damage_message(offset),
                            },
                        });
                        return Ok(PointerIndexReplay {
                            entries,
                            trailing_partial_bytes: 0,
                            tail_offset: offset,
                            record_outcomes,
                        });
                    }
                    BoundedScan::Sound(next) => next,
                };
                let message = partial_before_sound_frame_message(offset, next);
                record_outcomes.push(PointerIndexRecordOutcome {
                    offset,
                    status: PointerIndexRecordStatus::Failed { message },
                });
                offset = require_progress("pointer index", offset, next)?;
            }
            FrameAttempt::Invalid {
                message,
                never_a_tail,
            } => {
                // RFC 162 rule 3 / RFC 164 §9: a log ends at its last sound record. An invalid frame
                // is damage only if a sound frame follows it somewhere in the rest of the buffer --
                // otherwise this frame and everything after it is tail, whatever its shape (see
                // `wal.rs::decode_records`'s identical fix for the full reasoning and the M3
                // mechanism this replaces). Except a complete record whose checksum or envelope
                // fails (`never_a_tail`): that was fully written, so it stays damage unconditionally,
                // even when it is last -- RFC 164 §9 amends this rule for the pointer index too.
                let sound_after = if never_a_tail {
                    None
                } else {
                    Some(sound_frame_after_partial_budgeted(
                        bytes,
                        offset,
                        POINTER_INDEX_MAGIC.as_slice(),
                        &mut budget,
                        |c, budget| {
                            matches!(
                                parse_frame_at(bytes, c, budget),
                                FrameAttempt::Record { .. }
                            )
                        },
                    ))
                };
                if matches!(sound_after, Some(BoundedScan::NoSoundFrame)) {
                    return Ok(PointerIndexReplay {
                        entries,
                        trailing_partial_bytes: bytes.len().saturating_sub(offset),
                        tail_offset: offset,
                        record_outcomes,
                    });
                }
                if matches!(sound_after, Some(BoundedScan::Undetermined)) {
                    record_outcomes.push(PointerIndexRecordOutcome {
                        offset,
                        status: PointerIndexRecordStatus::Failed {
                            message: format!(
                                "{message}; {}",
                                scan_budget_exceeded_as_damage_message(offset)
                            ),
                        },
                    });
                    return Ok(PointerIndexReplay {
                        entries,
                        trailing_partial_bytes: 0,
                        tail_offset: offset,
                        record_outcomes,
                    });
                }
                record_outcomes.push(PointerIndexRecordOutcome {
                    offset,
                    status: PointerIndexRecordStatus::Failed { message },
                });
                let resumed = match sound_after {
                    Some(BoundedScan::Sound(next)) => Some(next),
                    _ => resync_to_next_magic(bytes, offset + 1, POINTER_INDEX_MAGIC.as_slice()),
                };
                match resumed {
                    Some(next) => offset = require_progress("pointer index", offset, next)?,
                    None => {
                        return Ok(PointerIndexReplay {
                            entries,
                            trailing_partial_bytes: 0,
                            tail_offset: bytes.len(),
                            record_outcomes,
                        });
                    }
                }
            }
        }
    }
}

/// An empty replay, as if the container held no records at all. 0.50.0 step 1 Part E:
/// `pointer_rebuild.rs`'s own way out of a lost generation log trusts neither slot as live, so it
/// needs this shape directly rather than `replay_pointer_index`'s own resolver, which now refuses in
/// that exact state. `record_outcomes` is `pub(in crate::refs)`, so a plain struct literal is not
/// reachable from outside this module tree -- this is the constructor that stands in for one.
pub(crate) fn empty_pointer_index_replay() -> PointerIndexReplay {
    PointerIndexReplay {
        entries: Vec::new(),
        trailing_partial_bytes: 0,
        tail_offset: 0,
        record_outcomes: Vec::new(),
    }
}

/// The pointer index's live slot as the generation log resolves it, and that slot's path relative to the repository. The one resolution
/// `replay_pointer_index` and the kept view (`kept_pointer_index.rs`) share, so neither can resolve a different slot than the other.
pub(in crate::refs) fn live_pointer_index_slot(
    layout: &RepositoryLayout,
) -> Result<(ContainerSlot, std::path::PathBuf)> {
    let slot = resolve_live_slot(
        layout,
        &layout.ref_pointer_index_generation_log_path(),
        &layout.ref_pointer_index_slot_path(ContainerSlot::A),
        &layout.ref_pointer_index_slot_path(ContainerSlot::B),
        POINTER_INDEX_DAMAGE_TEXT,
        POINTER_INDEX_AMBIGUOUS_TEXT,
        decode_pointer_index_entries_for_resolver,
        fold_one_pointer_index_entry,
    )?;
    let relative = layout.repository_relative(&layout.ref_pointer_index_slot_path(slot))?;
    Ok((slot, relative))
}

/// Read and replay the on-disk pointer index, off the durability path -- a missing file replays as
/// empty, the same reader-equivalence rule Stage 1 established for the WAL. Generation-aware (RFC 102
/// Stage 6 Step 1, design-v1.md §15.6): resolves to `A` today, since nothing has ever appended a
/// generation record -- Step 2's compactor is what will ever make this resolve to `B`.
///
/// Always a whole read. A command that holds a lock and asks again and again uses
/// [`super::kept_pointer_index::replay_pointer_index_shared`] (0.58.0 S5), which keeps this decode for the length of the hold.
pub(crate) fn replay_pointer_index(layout: &RepositoryLayout) -> Result<PointerIndexReplay> {
    #[cfg(test)]
    let _whole_read_scope =
        crate::foundation::fsutil::whole_read_guard::declare("pointer-index-replay");
    let (_slot, relative) = live_pointer_index_slot(layout)?;
    let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative)? else {
        return Ok(empty_pointer_index_replay());
    };
    decode_pointer_index_records(&bytes)
}

/// Result of a safe pointer-index tail truncation (RFC 162 rule 3). **Not derivable from the ref log**:
/// a single durable append here *is* the publish, made **before** the corresponding ref-log record
/// (see the module doc) -- so a crash between the two leaves the pointer index legitimately ahead of the
/// ref log (`"PRIKK-VERIFY-REF-POINTER-LEADS-LOG"`, `refs/verify.rs`), a state the pointer index alone
/// records. It therefore cannot be rebuilt from the ref log the way the object index is rebuilt from the
/// containers (rule 1); it gets the WAL's own positional tail repair instead, mirroring
/// [`crate::wal::WalRepair`] exactly in shape and contract.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PointerIndexRepair {
    /// Number of valid entries preserved after repair.
    pub preserved_entries: usize,
    /// Number of trailing partial bytes truncated.
    pub truncated_bytes: usize,
    /// The recovery file (relative to `.prikk/`) holding exactly the bytes this repair removed, written
    /// durably before the truncation -- mirrors the WAL repair's own contract
    /// (`wal.rs::save_removed_bytes`). `None` when nothing was removed. Never authority: `verify`
    /// ignores it.
    pub recovery: Option<crate::recovery_log::RecoveryRef>,
}

/// Safely truncate an incomplete trailing pointer-index record, if one exists (RFC 162 rule 3: a log
/// ends at its last sound record). Mirrors `Wal::truncate_trailing_partial` exactly in shape and
/// contract: refuses on genuine interior damage (a sound entry follows a damaged one, so the "tail" is
/// not positionally the end of the file), and otherwise truncates only the positionally-defined tail,
/// saving every removed byte first. The caller holds `LockableContainer::RefPointerIndex` for the whole
/// call, matching `compact_ref_pointer_index`'s own lock discipline (this module does not acquire it
/// itself -- see `index.rs::repair_index_from_containers`'s identical division of responsibility).
pub(crate) fn truncate_pointer_index_trailing_partial(
    layout: &RepositoryLayout,
) -> Result<PointerIndexRepair> {
    let _run = crate::recovery_log::begin_run();
    #[cfg(test)]
    let _whole_read_scope =
        crate::foundation::fsutil::whole_read_guard::declare("pointer-index-replay");
    let slot = resolve_live_slot(
        layout,
        &layout.ref_pointer_index_generation_log_path(),
        &layout.ref_pointer_index_slot_path(ContainerSlot::A),
        &layout.ref_pointer_index_slot_path(ContainerSlot::B),
        POINTER_INDEX_DAMAGE_TEXT,
        POINTER_INDEX_AMBIGUOUS_TEXT,
        decode_pointer_index_entries_for_resolver,
        fold_one_pointer_index_entry,
    )?;
    let relative = layout.repository_relative(&layout.ref_pointer_index_slot_path(slot))?;
    let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative)? else {
        return Ok(PointerIndexRepair {
            preserved_entries: 0,
            truncated_bytes: 0,
            recovery: None,
        });
    };
    let replay = decode_pointer_index_records(&bytes)?;
    if replay.has_item_failure() {
        // A damaged entry is not a torn tail, and this repair truncates only a torn tail: it refuses,
        // and the file is left byte for byte as it was. 019 §5.3 (A3): name the way out that re-
        // derives the whole container, since this one cannot modify it.
        return Err(PrikkError::Integrity(
            "pointer index has a damaged entry; this repair does not modify it -- run `prikk \
             doctor --rebuild-pointer-index` instead"
                .to_string(),
        ));
    }
    if replay.trailing_partial_bytes == 0 {
        return Ok(PointerIndexRepair {
            preserved_entries: replay.entries.len(),
            truncated_bytes: 0,
            recovery: None,
        });
    }
    let current_len = len_to_u64(bytes.len())?;
    let trailing = len_to_u64(replay.trailing_partial_bytes)?;
    let repaired_len = current_len.checked_sub(trailing).ok_or_else(|| {
        PrikkError::MalformedData(
            "trailing pointer index byte count exceeds file length".to_string(),
        )
    })?;
    let root = layout.repository_mutation_root();
    let source = relative.to_string_lossy().replace('\\', "/");
    let entry =
        crate::recovery_log::entry_for(layout, &source, &bytes, repaired_len, "pointer index")?;
    let recovery = crate::recovery_log::append(root, &entry)?;
    truncate_existing_file_required(root, &relative, repaired_len)?;
    Ok(PointerIndexRepair {
        preserved_entries: replay.entries.len(),
        truncated_bytes: replay.trailing_partial_bytes,
        recovery: Some(recovery),
    })
}

/// Look up one ref's current published pointer: the last entry matching `ref_name_key`, with
/// the object index's own "last entry wins" rule. Refuses if the
/// index itself has a damaged entry, rather than silently searching around it. Also returns the
/// index's own tail status (`trailing_partial_bytes`, `tail_offset`) from the same replay -- a reader
/// never refuses on it (rule 1), but RFC 163's write-side guard (`RefStore::ensure_current_matches`)
/// is built on this same call so it never pays for a second whole read just to learn what this one
/// already decoded.
pub(in crate::refs) fn lookup_ref_pointer(
    layout: &RepositoryLayout,
    ref_name_key: [u8; 32],
) -> Result<(Option<PointerIndexEntry>, PointerIndexTailStatus)> {
    let replay = super::kept_pointer_index::replay_pointer_index_shared(layout)?;
    if replay.has_item_failure() {
        return Err(PrikkError::Integrity(
            "ref pointer index has a damaged entry; run `prikk doctor --rebuild-pointer-index \
             --plan-only`, then `prikk doctor --rebuild-pointer-index`"
                .to_string(),
        ));
    }
    let tail = PointerIndexTailStatus {
        trailing_partial_bytes: replay.trailing_partial_bytes,
        tail_offset: replay.tail_offset,
    };
    let entry = replay
        .entries
        .iter()
        .rev()
        .find(|entry| entry.ref_name_key == ref_name_key)
        .cloned();
    Ok((entry, tail))
}

/// The pointer index's own tail status, as of one replay -- what RFC 163 §2's write-side refusal names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::refs) struct PointerIndexTailStatus {
    pub(in crate::refs) trailing_partial_bytes: usize,
    pub(in crate::refs) tail_offset: usize,
}

/// Test-only convenience matching the retired `refs/pointer.rs::write_ref_pointer_candidate`'s own
/// 3-argument call shape exactly, for fixtures that need to plant a specific pointer state directly
/// without going through a real publish. Computes `ref_name_key` itself.
///
/// `cfg(any(test, feature = "test-support"))`, not just `cfg(test)`: the `test-support` half exists
/// solely so `force_ref_pointer_to_arbitrary_state_for_test_support` below (design-v1.md §13.10) has
/// something to call -- same reasoning as `remove_pointer_entries_for_test`'s own doc.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn write_ref_pointer_candidate_for_test(
    layout: &RepositoryLayout,
    ref_name: &str,
    ref_state_id: ObjectId,
) -> Result<()> {
    append_ref_pointer_entry(
        layout,
        &PointerIndexEntry {
            ref_name_key: crate::foundation::layout::ref_name_key_bytes(ref_name),
            ref_name: ref_name.to_string(),
            ref_state_id,
        },
    )
}

/// Test-only: like `write_ref_pointer_candidate_for_test`, but takes `ref_name_key` explicitly
/// instead of deriving it from `ref_name` -- for fixtures that need the two to disagree
/// (`read_one_pointer_entry`'s own coherence check, design-v1.md §13.12).
#[cfg(test)]
pub(crate) fn write_ref_pointer_entry_with_explicit_key_for_test(
    layout: &RepositoryLayout,
    ref_name_key: [u8; 32],
    ref_name: &str,
    ref_state_id: ObjectId,
) -> Result<()> {
    append_ref_pointer_entry(
        layout,
        &PointerIndexEntry {
            ref_name_key,
            ref_name: ref_name.to_string(),
            ref_state_id,
        },
    )
}

/// Durably append one new pointer entry -- the publish moment itself (see module doc). Never checks
/// for an existing entry first: unlike the object index's same-id-different-bytes idempotency guard
/// (`write_object_to_container`), a duplicate pointer entry is not wasteful the way a duplicate
/// signed object would be (this record is small, though not fixed-width -- `ref_name` varies), and
/// "last entry wins" already makes a benign duplicate harmless -- so the caller's own CAS check
/// (`expected_previous_ref_state_id` against the current lookup) is what refuses a genuine conflict,
/// not this function.
pub(in crate::refs) fn append_ref_pointer_entry(
    layout: &RepositoryLayout,
    entry: &PointerIndexEntry,
) -> Result<()> {
    let record = encode_pointer_index_record(entry)?;
    // RFC 102 Stage 6 Step 2, design-v1.md §15.7/§15.9: resolver-routed, not hardcoded to `A` --
    // Step 1's own hardcoding was correct only because nothing could ever make `B` live yet. Once
    // Step 2's compactor exists, a writer still appending to `A` after compaction published `B`
    // would be a silently lost write (the review's own finding: "the reader resolves `B`, the record
    // went to `A`, and nothing reports it"). Safe against the compactor racing this exact
    // resolve-then-append sequence only because every caller already holds this container's lock
    // (`acquire_container_locks`) for the whole critical section -- the compactor cannot run
    // concurrently, so "resolve, then write to what was just resolved" cannot go stale mid-sequence.
    let slot = resolve_live_slot(
        layout,
        &layout.ref_pointer_index_generation_log_path(),
        &layout.ref_pointer_index_slot_path(ContainerSlot::A),
        &layout.ref_pointer_index_slot_path(ContainerSlot::B),
        POINTER_INDEX_DAMAGE_TEXT,
        POINTER_INDEX_AMBIGUOUS_TEXT,
        decode_pointer_index_entries_for_resolver,
        fold_one_pointer_index_entry,
    )?;
    let relative = layout.repository_relative(&layout.ref_pointer_index_slot_path(slot))?;
    append_file_required(layout.repository_mutation_root(), &relative, &record)
}

/// Splice out every entry matching `ref_name_key` -- the container-native way to simulate "this
/// ref's pointer is genuinely missing" under an append-only model, mirroring `index.rs`'s own
/// `remove_index_entry_for_test` (RFC 102 Stage 3) exactly in spirit. Entries here are
/// variable-width (`ref_name`), so each record's own span is derived from consecutive outcome
/// offsets rather than a fixed frame length.
///
/// `cfg(any(test, feature = "test-support"))`, not just `cfg(test)`: the `test-support` half exists
/// solely so `remove_ref_pointer_entry_for_test_support` below (the genuinely `pub`,
/// cross-crate-visible wrapper, design-v1.md §13.9) has something to call. `#[cfg(test)]` alone would
/// never be active when this crate is compiled as a normal dependency of another crate's integration
/// tests -- see that function's own doc for why a `pub` method was rejected in favor of this feature.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn remove_pointer_entries_for_test(
    layout: &RepositoryLayout,
    ref_name_key: [u8; 32],
) -> Result<()> {
    // RFC 102 Stage 6 Step 2 review's residual note: hardcoding `A` here would silently splice the
    // *retired* slot after a compaction, passing for the wrong reason (or failing confusingly) rather
    // than acting on the live slot every real reader resolves. Resolver-routed, matching every
    // production writer this stage just fixed for the identical reason.
    let slot = resolve_live_slot(
        layout,
        &layout.ref_pointer_index_generation_log_path(),
        &layout.ref_pointer_index_slot_path(ContainerSlot::A),
        &layout.ref_pointer_index_slot_path(ContainerSlot::B),
        POINTER_INDEX_DAMAGE_TEXT,
        POINTER_INDEX_AMBIGUOUS_TEXT,
        decode_pointer_index_entries_for_resolver,
        fold_one_pointer_index_entry,
    )?;
    let path = layout.ref_pointer_index_slot_path(slot);
    let bytes = std::fs::read(&path)?;
    let replay = decode_pointer_index_records(&bytes)?;
    let mut entries = replay.entries.iter();
    let mut retained = Vec::new();
    for (index, outcome) in replay.record_outcomes.iter().enumerate() {
        let end = replay
            .record_outcomes
            .get(index + 1)
            .map_or(bytes.len() - replay.trailing_partial_bytes, |next| {
                next.offset
            });
        let span = bytes.get(outcome.offset..end).unwrap_or_default();
        match &outcome.status {
            PointerIndexRecordStatus::Evaluated => {
                let Some(entry) = entries.next() else {
                    return Err(PrikkError::Integrity(
                        "pointer index replay outcome/entry count mismatch".to_string(),
                    ));
                };
                if entry.ref_name_key == ref_name_key {
                    continue;
                }
            }
            PointerIndexRecordStatus::Failed { .. } => {}
        }
        retained.extend_from_slice(span);
    }
    retained.extend_from_slice(
        bytes
            .get(bytes.len() - replay.trailing_partial_bytes..)
            .unwrap_or_default(),
    );
    std::fs::write(&path, retained)?;
    Ok(())
}

/// Drop one ref's pointer entry, simulating the state left by a crash between "pointer promoted" and
/// "before the next read" -- for use by another crate's own integration tests only (design-v1.md
/// §13.9). Gated by the non-default `test-support` feature, never `#[cfg(test)]`: an integration test
/// in a dependent crate compiles this crate as a normal (non-test) dependency, so a `#[cfg(test)]`
/// item would never be visible to it regardless of feature flags.
///
/// **Deliberately not exposed without the feature.** This function's only purpose is to damage a
/// repository -- a genuinely `pub`, always-available method with that purpose has no place in a
/// product whose entire claim is that history is not silently lost. Nothing outside `#[cfg(test)]` or
/// this feature-gated module may call it, checked by review each time this feature's surface changes.
#[cfg(feature = "test-support")]
pub fn remove_ref_pointer_entry_for_test_support(
    layout: &RepositoryLayout,
    ref_name: &str,
) -> Result<()> {
    remove_pointer_entries_for_test(
        layout,
        crate::foundation::layout::ref_name_key_bytes(ref_name),
    )
}

/// Force-append a pointer entry for `ref_state_id`, bypassing publish's CAS check and the ref log
/// entirely -- for use by another crate's own integration tests only (design-v1.md §13.10). This can
/// point a ref at a **false but validly-shaped** state: any `ObjectId` accepted here, including one
/// that does not name the ref's own current or next real transition, becomes the ref's current
/// pointer the instant this returns. That is a materially different, and more dangerous, hazard than
/// `remove_ref_pointer_entry_for_test_support`'s "make a pointer appear absent": a missing pointer is
/// detectably wrong, a wrong-but-present one is not, until something cross-checks it against the log.
/// The name says so on purpose -- see that function's own doc for why a bare `#[cfg(test)]` cannot
/// reach a dependent crate's integration tests regardless of feature flags, and why this stays behind
/// the same non-default `test-support` feature rather than becoming genuinely `pub`.
#[cfg(feature = "test-support")]
pub fn force_ref_pointer_to_arbitrary_state_for_test_support(
    layout: &RepositoryLayout,
    ref_name: &str,
    ref_state_id: ObjectId,
) -> Result<()> {
    write_ref_pointer_candidate_for_test(layout, ref_name, ref_state_id)
}

#[cfg(test)]
mod tests;

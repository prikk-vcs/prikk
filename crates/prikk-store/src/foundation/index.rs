//! Object index: append-only, rebuildable, off the durability path (RFC 102 Stage 3, design-v1.md
//! §4), and the write protocol that keeps it sound (design §5, handoff §3).
//!
//! One framed record per entry: object id, container (type + slot), offset, length, and the
//! container record's own frame checksum. Framing reuses the same shape as `container.rs` (magic,
//! version, body_len, checksum, body) with its own magic and a fixed-width body -- five fixed-size
//! fields, no length-prefixing needed inside the body itself.
//!
//! **The write protocol is the part no framing can enforce, and is stated here at the call site, not
//! only in the design doc**: [`write_object_to_container`] appends the object record to its
//! container and makes it durable *first*; only then does it append the index entry. A crash between
//! the two leaves an object present and unindexed -- recovered by [`rebuild_index_from_containers`],
//! the safe direction. The reverse order would let a reader see a valid, checksummed index entry
//! pointing at bytes that are not there, which must never happen.
//!
//! **Read validation (design §12/§10.3's ruling)**: an ordinary lookup trusts the index for
//! location -- one index read, one seek into the container, no container scan. The bytes found are
//! then validated by recomputing `ObjectEnvelope::object_id()` from the decoded content, which is
//! free of extra I/O since the object must be decoded anyway; a mismatch is a reported defect, never
//! a silent fallback to scanning. `verify` (a different call path, not this one) is what does the
//! full container scan.

use prikk_error::{PrikkError, Result};
use prikk_object::{ObjectEnvelope, ObjectId, ObjectType};

use crate::foundation::byte_cursor::ByteCursor;
use crate::foundation::container::{self, ContainerRecordStatus};
use crate::foundation::file_codec::push_u16;
use crate::foundation::frame_resync::{
    partial_before_sound_frame_message, require_progress, resync_to_next_magic,
    sound_frame_after_partial, tallied_sha256,
};
use crate::foundation::fsutil::{
    append_file_pair_reporting_offset_required, append_file_pair_reporting_offset_unsynced,
    append_file_required, len_to_u64, read_file_if_exists, read_file_range_if_exists,
    sync_appended_file_required, write_file_atomically,
};
use crate::foundation::kept_file;
use crate::foundation::layout::{
    ContainerSlot, RepositoryFormat, RepositoryLayout, persisted_object_types,
};
use std::collections::{BTreeMap, BTreeSet};

const INDEX_MAGIC: &[u8; 8] = b"PIDXENT1";
const INDEX_VERSION: u16 = 1;
const INDEX_HEADER_LEN: usize = 8 + 2 + 8 + 32;
/// object_id(32) + object_type code(2) + slot(1) + offset(8) + length(8) + container_checksum(32).
const INDEX_BODY_LEN: usize = 32 + 2 + 1 + 8 + 8 + 32;

/// The byte length of one index record (the body is fixed-width). Used by the kept-index tests, which are Linux and macOS only.
#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
pub(crate) const INDEX_RECORD_LEN: usize = INDEX_HEADER_LEN + INDEX_BODY_LEN;

/// One index entry: where one object's container record lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct IndexEntry {
    pub(crate) object_id: ObjectId,
    pub(crate) object_type: ObjectType,
    pub(crate) slot: ContainerSlot,
    pub(crate) offset: u64,
    pub(crate) length: u64,
    pub(crate) container_checksum: [u8; 32],
}

/// Outcome of attempting to decode one index record frame. Mirrors `container::ContainerRecordStatus`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum IndexRecordStatus {
    Evaluated,
    Failed { message: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IndexRecordOutcome {
    pub(crate) offset: usize,
    pub(crate) status: IndexRecordStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IndexReplay {
    pub(crate) entries: Vec<IndexEntry>,
    pub(crate) trailing_partial_bytes: usize,
    pub(crate) record_outcomes: Vec<IndexRecordOutcome>,
}

impl IndexReplay {
    #[must_use]
    pub(crate) fn has_item_failure(&self) -> bool {
        self.record_outcomes
            .iter()
            .any(|outcome| matches!(outcome.status, IndexRecordStatus::Failed { .. }))
    }
}

/// **What the object index promises** (0.71.0 Series 3a): the `(type, offset)` of every record an entry names in the first slot of its container. An entry is appended only after its
/// record is durable, so a record that **a whole index** does not name was never promised to anyone: the leftover of a write that stopped (a size that reached the disk before
/// its data, which leaves zeros). [`Self::Unknown`] is for an index that cannot say what was named (damaged, cut in the middle of an entry, missing or empty): every record then counts as named.
pub(crate) enum IndexNaming {
    Unknown,
    Entries(BTreeSet<(ObjectType, u64)>),
}

impl IndexNaming {
    /// From the replay as it was read.
    #[must_use]
    pub(crate) fn from_replay(replay: &IndexReplay) -> Self {
        if replay.has_item_failure()
            || replay.trailing_partial_bytes != 0
            || replay.entries.is_empty()
        {
            return Self::Unknown;
        }
        Self::Entries(
            replay
                .entries
                .iter()
                .filter(|entry| entry.slot == ContainerSlot::A)
                .map(|entry| (entry.object_type, entry.offset))
                .collect(),
        )
    }

    /// Whether a record of `object_type` at `offset` is promised.
    #[must_use]
    pub(crate) fn names(&self, object_type: ObjectType, offset: usize) -> bool {
        match self {
            Self::Unknown => true,
            Self::Entries(set) => {
                u64::try_from(offset).is_ok_and(|offset| set.contains(&(object_type, offset)))
            }
        }
    }
}

fn slot_code(slot: ContainerSlot) -> u8 {
    match slot {
        ContainerSlot::A => 0,
        ContainerSlot::B => 1,
    }
}

fn slot_from_code(code: u8) -> Result<ContainerSlot> {
    match code {
        0 => Ok(ContainerSlot::A),
        1 => Ok(ContainerSlot::B),
        other => Err(PrikkError::MalformedData(format!(
            "unrecognized container slot code {other}"
        ))),
    }
}

fn encode_entry_body(entry: &IndexEntry) -> Vec<u8> {
    let mut body = Vec::with_capacity(INDEX_BODY_LEN);
    body.extend_from_slice(entry.object_id.as_bytes());
    push_u16(&mut body, entry.object_type.code());
    body.push(slot_code(entry.slot));
    body.extend_from_slice(&entry.offset.to_be_bytes());
    body.extend_from_slice(&entry.length.to_be_bytes());
    body.extend_from_slice(&entry.container_checksum);
    body
}

fn decode_entry_body(body: &[u8]) -> Result<IndexEntry> {
    let mut cursor = ByteCursor::new(body);
    let object_id = ObjectId::from_bytes(cursor.read_array::<32>()?);
    let object_type = ObjectType::from_code(cursor.read_u16()?)?;
    let slot = slot_from_code(cursor.read_array::<1>()?[0])?;
    let offset = cursor.read_u64()?;
    let length = cursor.read_u64()?;
    let container_checksum = cursor.read_array::<32>()?;
    if !cursor.is_finished() {
        return Err(PrikkError::MalformedData(
            "trailing bytes in index entry body".to_string(),
        ));
    }
    Ok(IndexEntry {
        object_id,
        object_type,
        slot,
        offset,
        length,
        container_checksum,
    })
}

/// Encode one index entry as the bytes the index container stores.
pub(crate) fn encode_index_record(entry: &IndexEntry) -> Result<Vec<u8>> {
    let body = encode_entry_body(entry);
    let body_len = len_to_u64(body.len())?;
    let checksum = index_record_checksum(body_len, &body);
    let mut out = Vec::with_capacity(INDEX_HEADER_LEN + body.len());
    out.extend_from_slice(INDEX_MAGIC);
    push_u16(&mut out, INDEX_VERSION);
    out.extend_from_slice(&body_len.to_be_bytes());
    out.extend_from_slice(&checksum);
    out.extend_from_slice(&body);
    Ok(out)
}

fn index_record_checksum(body_len: u64, body: &[u8]) -> [u8; 32] {
    let mut preimage = Vec::new();
    preimage.extend_from_slice(INDEX_MAGIC);
    preimage.extend_from_slice(&INDEX_VERSION.to_be_bytes());
    preimage.extend_from_slice(&body_len.to_be_bytes());
    preimage.extend_from_slice(body);
    tallied_sha256(&preimage)
}

struct IndexHeader {
    body_len: u64,
    checksum: [u8; 32],
}

fn parse_index_header(header: &[u8]) -> Result<IndexHeader> {
    let mut cursor = ByteCursor::new(header);
    let magic = cursor.read_array::<8>()?;
    if &magic != INDEX_MAGIC {
        return Err(PrikkError::MalformedData(
            "invalid index record magic".to_string(),
        ));
    }
    let version = cursor.read_u16()?;
    if version != INDEX_VERSION {
        return Err(PrikkError::UnsupportedFormatVersion(u32::from(version)));
    }
    let body_len = cursor.read_u64()?;
    let checksum = cursor.read_array::<32>()?;
    if !cursor.is_finished() {
        return Err(PrikkError::MalformedData(
            "trailing bytes in index header".to_string(),
        ));
    }
    Ok(IndexHeader { body_len, checksum })
}

enum FrameAttempt {
    Record {
        entry: IndexEntry,
        next_offset: usize,
    },
    TrailingPartial {
        remaining: usize,
    },
    Invalid {
        message: String,
    },
}

/// Parse one frame of a buffer that starts `base` bytes into the file (`0` for the whole file): messages that name a byte offset name the **file's**
/// (`base + offset`), so a tail read decodes exactly as the whole-file decode would have reported.
fn parse_frame_at_reporting(bytes: &[u8], offset: usize, base: usize) -> FrameAttempt {
    let remaining = bytes.len().saturating_sub(offset);
    if remaining < INDEX_HEADER_LEN {
        return FrameAttempt::TrailingPartial { remaining };
    }
    let header_end = offset + INDEX_HEADER_LEN;
    let Some(header) = bytes.get(offset..header_end) else {
        return FrameAttempt::TrailingPartial { remaining };
    };
    let header_values = match parse_index_header(header) {
        Ok(values) => values,
        Err(err) => {
            return FrameAttempt::Invalid {
                message: err.to_string(),
            };
        }
    };
    // RFC 160 F3: **a fixed-width record's header states its width**. A torn append leaves a correct header, so a header that claims
    // any other length is not a prefix of an index entry: it is malformed, whatever follows (and never a "torn tail").
    if u64::try_from(INDEX_BODY_LEN).ok() != Some(header_values.body_len) {
        return FrameAttempt::Invalid {
            message: format!(
                "index record at byte offset {} claims a body of {} bytes, but every index entry's body is exactly {INDEX_BODY_LEN}",
                base + offset,
                header_values.body_len
            ),
        };
    }
    let Ok(body_len) = usize::try_from(header_values.body_len) else {
        return FrameAttempt::Invalid {
            message: "index body length does not fit usize".to_string(),
        };
    };
    let Some(body_end) = header_end.checked_add(body_len) else {
        return FrameAttempt::Invalid {
            message: "index body end overflow".to_string(),
        };
    };
    let Some(body) = bytes.get(header_end..body_end) else {
        return FrameAttempt::TrailingPartial { remaining };
    };
    let expected = index_record_checksum(header_values.body_len, body);
    if expected != header_values.checksum {
        return FrameAttempt::Invalid {
            message: format!("index checksum mismatch at byte offset {}", base + offset),
        };
    }
    match decode_entry_body(body) {
        Ok(entry) => FrameAttempt::Record {
            entry,
            next_offset: body_end,
        },
        Err(err) => FrameAttempt::Invalid {
            message: err.to_string(),
        },
    }
}

/// Isolate-and-continue reading, matching the WAL/ref-log/container read path exactly (RFC 102
/// Stage 2's reader, reused via `frame_resync::resync_to_next_magic`, not re-derived): a damaged
/// index entry is named at its own offset and the scan continues past it.
///
/// `start_offset` lets a caller resume scanning partway through an already-known-current prefix
/// (RFC 111 §6.1, `ObjectWriteSession`'s tail-decode) rather than always from the beginning --
/// offsets in the returned `IndexRecordOutcome`s and any `checksum mismatch at byte offset` messages
/// stay absolute (true file position), not relative to `start_offset`, since callers report and
/// compare against the real file. Every existing caller passes `0`, unchanged.
pub(crate) fn decode_index_records(bytes: &[u8], start_offset: usize) -> Result<IndexReplay> {
    decode_index_records_at(bytes, start_offset, 0)
}

/// [`decode_index_records`] over a buffer that is **the file from `base` onward**: the offsets it reports and the offsets its messages
/// name are the file's (`base + position`), so decoding a tail read equals decoding the whole file from `base` (RFC 102, the append-length
/// round: an `ObjectWriteSession` reads only the bytes appended since its snapshot, not the whole index).
pub(crate) fn decode_index_records_at(
    bytes: &[u8],
    start_offset: usize,
    base: usize,
) -> Result<IndexReplay> {
    let mut entries = Vec::new();
    let mut record_outcomes = Vec::new();
    let mut offset = start_offset;
    loop {
        match parse_frame_at_reporting(bytes, offset, base) {
            FrameAttempt::Record { entry, next_offset } => {
                record_outcomes.push(IndexRecordOutcome {
                    offset: base + offset,
                    status: IndexRecordStatus::Evaluated,
                });
                entries.push(entry);
                offset = require_progress("object index", offset, next_offset)?;
            }
            FrameAttempt::TrailingPartial { remaining } => {
                // RFC 160 F3: a torn tail is a prefix of ONE frame. If a sound frame starts in the remainder, this is damage.
                let sound_after =
                    sound_frame_after_partial(bytes, offset, INDEX_MAGIC.as_slice(), |c| {
                        matches!(
                            parse_frame_at_reporting(bytes, c, base),
                            FrameAttempt::Record { .. }
                        )
                    });
                let Some(next) = sound_after else {
                    return Ok(IndexReplay {
                        entries,
                        trailing_partial_bytes: remaining,
                        record_outcomes,
                    });
                };
                let message = partial_before_sound_frame_message(base + offset, base + next);
                record_outcomes.push(IndexRecordOutcome {
                    offset: base + offset,
                    status: IndexRecordStatus::Failed { message },
                });
                offset = require_progress("object index", offset, next)?;
            }
            FrameAttempt::Invalid { message } => {
                record_outcomes.push(IndexRecordOutcome {
                    offset: base + offset,
                    status: IndexRecordStatus::Failed { message },
                });
                match resync_to_next_magic(bytes, offset + 1, INDEX_MAGIC.as_slice()) {
                    Some(next) => offset = next,
                    None => {
                        return Ok(IndexReplay {
                            entries,
                            trailing_partial_bytes: 0,
                            record_outcomes,
                        });
                    }
                }
            }
        }
    }
}

/// Read and replay the on-disk index, off the durability path (design §4) -- a missing file replays
/// as empty, the same reader-equivalence rule Stage 1 established for the WAL.
pub(crate) fn replay_index(layout: &RepositoryLayout) -> Result<IndexReplay> {
    Ok(replay_index_with_extent(layout)?.0)
}

/// Like [`replay_index`], but also returns the byte length actually decoded into `entries` --
/// `bytes.len() - trailing_partial_bytes`, never the raw stat size -- the exact quantity
/// `ObjectWriteSession`'s snapshot needs to stay self-checking without ever mistaking a torn trailing
/// write for "decoded" (RFC 111 §6.1 addendum §3.2). Counted identically to `replay_index` (same
/// call, underneath).
pub(crate) fn replay_index_with_extent(layout: &RepositoryLayout) -> Result<(IndexReplay, u64)> {
    #[cfg(test)]
    let _whole_read_scope =
        crate::foundation::fsutil::whole_read_guard::declare("index-whole-decode");
    let relative = layout.repository_relative(&layout.container_index_path())?;
    let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative)? else {
        return Ok((
            IndexReplay {
                entries: Vec::new(),
                trailing_partial_bytes: 0,
                record_outcomes: Vec::new(),
            },
            0,
        ));
    };
    #[cfg(test)]
    record_replay_index_decode_for_test();
    let replay = decode_index_records(&bytes, 0)?;
    let extent = len_to_u64(bytes.len().saturating_sub(replay.trailing_partial_bytes))?;
    Ok((replay, extent))
}

/// The index file as one `stat` shows it (see [`kept_file::FileState`]).
pub(crate) type IndexFileState = kept_file::FileState;

/// One `stat` of the index file.
pub(crate) fn stat_index_file(layout: &RepositoryLayout) -> Result<IndexFileState> {
    let relative = layout.repository_relative(&layout.container_index_path())?;
    kept_file::stat_file(layout.repository_mutation_root(), &relative)
}

/// What [`replay_index_tail_verified`] found.
pub(crate) enum VerifiedTail {
    /// The file is no longer the one the caller's copy was decoded from, is shorter than the copy's extent, or its bytes at the copy's
    /// last record are not the ones the copy decoded (the canary). The caller re-reads the file whole.
    NotTheSameFile,
    /// The same file, with these appended records decoded and the extent they end at.
    Tail(IndexReplay, u64),
}

/// Decode what was appended to the index since `start_offset` **and prove the file is the one the caller's decoded copy came from**
/// (0.58.0 S4): [`kept_file::read_verified_tail`] with the index's frame decoder. A tail that is damaged or ends in a partial record is
/// **returned, not judged**: the caller applies the damaged-index rule (rule 3) it has always applied.
pub(crate) fn replay_index_tail_verified(
    layout: &RepositoryLayout,
    start_offset: u64,
    observed: IndexFileState,
    canary: &[u8],
) -> Result<VerifiedTail> {
    #[cfg(test)]
    record_replay_index_decode_for_test();
    let relative = layout.repository_relative(&layout.container_index_path())?;
    let kept_file::VerifiedBytes::Tail(tail) = kept_file::read_verified_tail(
        layout.repository_mutation_root(),
        &relative,
        start_offset,
        observed,
        canary,
    )?
    else {
        return Ok(VerifiedTail::NotTheSameFile);
    };
    let start = usize::try_from(start_offset)
        .map_err(|_| PrikkError::Integrity("index start offset exceeds usize".to_string()))?;
    let replay = decode_index_records_at(&tail, 0, start)?;
    let extent = len_to_u64(start + tail.len().saturating_sub(replay.trailing_partial_bytes))?;
    Ok(VerifiedTail::Tail(replay, extent))
}

// RFC 111 §7/§8's cost gate: counts how many times this function actually decodes the on-disk index
// (the line above, not the early "missing file" return above it, which decodes nothing). Thread-local,
// matching `fsutil/anchored/failpoints.rs`'s existing counting shape -- so parallel `cargo test`
// threads never see each other's counts.
#[cfg(test)]
std::thread_local! {
    static REPLAY_INDEX_DECODE_COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn record_replay_index_decode_for_test() {
    REPLAY_INDEX_DECODE_COUNT.with(|count| count.set(count.get() + 1));
}

#[cfg(test)]
pub(crate) fn reset_replay_index_decode_count_for_test() {
    REPLAY_INDEX_DECODE_COUNT.with(|count| count.set(0));
}

#[cfg(test)]
pub(crate) fn replay_index_decode_count_for_test() -> usize {
    REPLAY_INDEX_DECODE_COUNT.with(|count| count.get())
}

// 0.50.0 step 1 Part D1: counts calls to `rebuild_index_from_containers` -- the full object-store
// rescan A5's fix pays whenever the index has a tail or interior damage, and `FileObjectStore`'s own
// per-handle memo (`object_store.rs`) exists to pay at most once per handle per index-file state
// instead of once per lookup. Thread-local, the same reasoning `REPLAY_INDEX_DECODE_COUNT` already
// gives.
#[cfg(test)]
std::thread_local! {
    static REBUILD_INDEX_FROM_CONTAINERS_COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn record_rebuild_index_from_containers_for_test() {
    REBUILD_INDEX_FROM_CONTAINERS_COUNT.with(|count| count.set(count.get() + 1));
}

#[cfg(test)]
pub(crate) fn reset_rebuild_index_from_containers_count_for_test() {
    REBUILD_INDEX_FROM_CONTAINERS_COUNT.with(|count| count.set(0));
}

#[cfg(test)]
pub(crate) fn rebuild_index_from_containers_count_for_test() -> usize {
    REBUILD_INDEX_FROM_CONTAINERS_COUNT.with(|count| count.get())
}

/// Read exactly the container record `entry` names, decoding at its known offset ("one seek", design
/// §12/§10.3) rather than scanning its container from the start. Does **not** validate the decoded
/// envelope's recomputed id against `entry.object_id` -- callers that need that check (an ordinary
/// object read) do it themselves, since the error message differs by context (a read reports it
/// against the id the caller asked for; the write-time idempotency check above reports it as a
/// same-id-different-bytes conflict).
pub(crate) fn read_object_envelope_at(
    layout: &RepositoryLayout,
    entry: &IndexEntry,
) -> Result<ObjectEnvelope> {
    read_object_envelope_at_with(layout, entry, |relative, offset, len| {
        read_file_range_if_exists(layout.repository_mutation_root(), relative, offset, len)
    })
}

/// [`read_object_envelope_at`] reading its two ranges through `kept`'s descriptors (0.60.0 S2): the same checks and the same errors, with the
/// container opened once per `kept` instead of once per range.
pub(crate) fn read_object_envelope_at_kept(
    layout: &RepositoryLayout,
    entry: &IndexEntry,
    kept: &crate::foundation::fsutil::KeptRangeReader,
) -> Result<ObjectEnvelope> {
    read_object_envelope_at_with(layout, entry, |relative, offset, len| {
        kept.read_file_range_if_exists(layout.repository_mutation_root(), relative, offset, len)
    })
}

fn read_object_envelope_at_with(
    layout: &RepositoryLayout,
    entry: &IndexEntry,
    read_range: impl Fn(&std::path::Path, u64, usize) -> Result<Option<Vec<u8>>>,
) -> Result<ObjectEnvelope> {
    let container_relative =
        layout.repository_relative(&layout.container_slot_path(entry.object_type, entry.slot))?;
    let missing = || {
        PrikkError::Integrity(format!(
            "index names container {:?} slot {:?}, which does not exist",
            entry.object_type, entry.slot
        ))
    };
    let past_the_end = || {
        PrikkError::Integrity(format!(
            "index entry for {} names an offset past its container's end",
            entry.object_id
        ))
    };
    // **A positioned read, not a whole-container read** (RFC 102, the append-length round): this used to read the entire container into
    // memory to decode one record at a known offset, so an object read's memory followed the container's size. Now the frame's own
    // header is read first (it says how long the frame is, exactly as the full-buffer parse trusted it), then exactly that frame; the
    // frame is validated and decoded as before, and every error reads as it did.
    let Some(header) = read_range(
        &container_relative,
        entry.offset,
        container::FRAME_HEADER_LEN,
    )?
    else {
        return Err(missing());
    };
    let offset = usize::try_from(entry.offset)
        .map_err(|_| PrikkError::Integrity("index entry offset exceeds usize".to_string()))?;
    if header.len() < container::FRAME_HEADER_LEN {
        return Err(past_the_end());
    }
    let frame_len =
        container::frame_len_from_header(entry.object_type, &header).map_err(|err| {
            PrikkError::Integrity(format!(
                "container record at offset {offset} failed to validate: {err}"
            ))
        })?;
    // The frame the header claims must be the frame the index recorded (both are header plus body, as `append_object_to_container`
    // writes them): a damaged header, or an index entry that disagrees with its container, is an integrity finding named here, **before
    // the frame is read** -- never an allocation sized by a length read from disk.
    if u64::try_from(frame_len).ok() != Some(entry.length) {
        return Err(PrikkError::Integrity(format!(
            "container record at offset {offset} for {} claims a frame of {frame_len} bytes, but the index recorded {}",
            entry.object_id, entry.length
        )));
    }
    let Some(window) = read_range(&container_relative, entry.offset, frame_len)? else {
        return Err(missing());
    };
    let record = container::decode_container_record_in_window(entry.object_type, &window, offset)?
        .ok_or_else(past_the_end)?;
    Ok(record.envelope)
}

/// The outcome of deciding what a write should do, given the object's existing index location (if
/// any) -- wherever that location came from: a fresh decode (`FileObjectStore`) or an in-memory
/// snapshot (`ObjectWriteSession`). The decision logic itself does not care which, so it exists once
/// (RFC 111 §6.1 addendum, C2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WriteDecision {
    /// No existing entry names this object id: append it.
    New,
    /// An existing entry already names this object, and the candidate adds no signature to it: no-op.
    AlreadyPresent(ObjectId),
    /// RFC 156 §5b, format 7 only: the candidate carries signatures the stored record does not. Append
    /// this envelope — the stored record's signatures and the candidate's, in canonical order — as the
    /// id's superseding record.
    Merge(ObjectEnvelope),
}

/// RFC 102 Stage 3 preserves `publish_immutable_file`'s exact idempotency contract (the loose-file
/// mechanism this replaces): a same-id rewrite is a silent no-op only when its full envelope bytes
/// match what is already stored -- signatures included, which `object_id` itself does not cover. A
/// same-id rewrite with different bytes is an error, not a silent accept, exactly as
/// `compare_existing`'s `bytes != candidate` check already enforced.
pub(crate) fn decide_write_outcome(
    layout: &RepositoryLayout,
    object_type: ObjectType,
    envelope: &ObjectEnvelope,
    existing: Option<&IndexEntry>,
) -> Result<WriteDecision> {
    let object_id = envelope.object_id();
    let Some(existing) = existing else {
        return Ok(WriteDecision::New);
    };
    if existing.object_type != object_type {
        return Err(PrikkError::Integrity(format!(
            "existing index entry for {object_id} has type {}, expected {object_type}",
            existing.object_type
        )));
    }
    let existing_envelope = read_object_envelope_at(layout, existing)?;
    if existing_envelope == *envelope {
        return Ok(WriteDecision::AlreadyPresent(object_id));
    }
    // The id covers the object's type, schema and payload, so a difference in any of them under one id
    // is not another signer's copy — it is corruption, and stays a refusal in every format.
    if existing_envelope.object_type != envelope.object_type
        || existing_envelope.schema_version != envelope.schema_version
        || existing_envelope.canonical_payload != envelope.canonical_payload
    {
        return Err(PrikkError::Integrity(format!(
            "existing container record for {object_id} differs from candidate in its payload, not \
             only its signatures -- refusing"
        )));
    }
    // RFC 156 §5b: a format-6 repository keeps one record per id, so another envelope for a stored id —
    // the same payload under other signatures — is refused as it always was, naming the way out.
    if layout.format() == RepositoryFormat::CurrentV6 {
        return Err(PrikkError::Integrity(format!(
            "existing container record for {object_id} differs from candidate -- this repository \
             is format 6, which holds one record per object id; `prikk format upgrade` moves it to \
             format 10, where another signer's copy merges"
        )));
    }
    // Format 7: the union. Signatures the stored record already carries are skipped; if the candidate
    // adds none, there is nothing to write.
    let mut union = existing_envelope;
    let before = union.signatures.len();
    for signature in &envelope.signatures {
        if union
            .signatures
            .binary_search_by(|stored| stored.canonical_cmp(signature))
            .is_err()
        {
            union.add_signature(signature.clone())?;
        }
    }
    if union.signatures.len() == before {
        return Ok(WriteDecision::AlreadyPresent(object_id));
    }
    Ok(WriteDecision::Merge(union))
}

/// The write protocol (design §5, handoff §3): append the object record to its container and make
/// it durable, **then and only then** append the index entry. Never `atomic_replace` -- both appends
/// go through `append_file_required` (`durable_append`), matching every other durability-bearing
/// write in this codebase. Unconditional -- no idempotency check here; callers decide via
/// [`decide_write_outcome`] first and only reach this on [`WriteDecision::New`].
///
/// **Deliberately does not report the resulting index extent** (RFC 111 Stage 1 review v1, B1): a stat
/// taken here immediately after this call's own append cannot distinguish "just this record" from
/// "this record plus a concurrent writer's" -- both make the file longer, and a caller that trusted
/// this return value to set its own `known_length` could set it *past* the extent it has actually
/// decoded, which is `known_length`'s one invariant to never violate (a later genuine append could
/// then make a stat coincidentally match, and a stale idempotency decision would pass the freshness
/// check that exists to catch exactly that). The caller re-derives ground truth the same way every
/// other freshness check does -- by calling `IndexSnapshot::ensure_current` again, whose own
/// tail-decode is frame-aligned by construction and picks up this write, any concurrent one, or both.
pub(crate) fn append_object_to_container(
    layout: &RepositoryLayout,
    object_type: ObjectType,
    envelope: &ObjectEnvelope,
) -> Result<IndexEntry> {
    let record = container::frame_container_record_with_known_body(object_type, envelope, None)?;
    append_framed_object_record(layout, object_type, envelope.object_id(), &record)
}

/// As [`append_object_to_container`], but threading an optional known-raw-encoding hint through to
/// [`container::encode_container_record_with_known_body`] -- 0.55.0 step 3 Part 3b-ii. `None` here
/// takes the identical path [`append_object_to_container`] does, so every existing caller of that
/// function is unaffected by this one's existence.
pub(crate) fn append_object_to_container_with_known_body(
    layout: &RepositoryLayout,
    object_type: ObjectType,
    envelope: &ObjectEnvelope,
    known_body: Option<&[u8]>,
) -> Result<IndexEntry> {
    let record =
        container::frame_container_record_with_known_body(object_type, envelope, known_body)?;
    append_framed_object_record(layout, object_type, envelope.object_id(), &record)
}

/// The durable-append tail shared by [`append_object_to_container`] and
/// [`append_object_to_container_with_known_body`], once each has its own framed `record` in hand --
/// everything below is unchanged from before 0.55.0 step 3 Part 3b-ii split the encode step out, except that the record is
/// appended in its two pieces (header, body) and not copied into one buffer first (0.59.0 P5b1a).
fn append_framed_object_record(
    layout: &RepositoryLayout,
    object_type: ObjectType,
    object_id: ObjectId,
    record: &container::FramedRecord<'_>,
) -> Result<IndexEntry> {
    let container_relative =
        layout.repository_relative(&layout.container_slot_path(object_type, ContainerSlot::A))?;

    // RFC 102, ruled 2026-09-12: **this function must run under the object-store lock**, which
    // `object_store::append_object_under_lock` -- its only production caller -- holds across the
    // whole call. The exclusive region has to span from the length taken by the append just below through the index
    // append at the end of this function, and nothing shorter is correct: `offset` is derived from
    // the container's length *before* the append and recorded in the index *after* it, so two
    // writers that read the same length both record the same offset and one index entry ends up
    // pointing at the other's record.
    //
    // `O_APPEND` (`fsutil/anchored/regular.rs:81`) already makes the container *bytes* safe -- both
    // records land intact, in some order -- which is exactly why the damage showed up as an
    // unreadable index entry rather than a torn container, and why guarding only the write would
    // have fixed nothing.
    //
    // The lock is taken one level up rather than here because `foundation` is the bottom layer and
    // must not depend on `crate::lock` (the coupling gate rejects `foundation -> lock`; it caught
    // this placement on the first attempt). `append_object_under_lock` is the single chokepoint that
    // enforces it, and `every_object_append_goes_through_the_locked_wrapper` is the test that keeps
    // it the only one.
    let length = len_to_u64(record.len())?;
    let container_checksum = record.checksum();

    // Step 1: append the object record to its container. Must be durable before step 2 -- a crash
    // here leaves nothing indexed yet, which is not a problem: nothing durable claims this object
    // exists, so there is nothing for a reader to find prematurely.
    //
    // **The offset is the container's length immediately before this append, read from the descriptor
    // the record is appended to** (`append_file_pair_reporting_offset_required`: one open, one `fstat`, one
    // write, both syncs) -- not from reading the container. This used to be
    // `read_file_if_exists(container)?.map_or(0, |bytes| bytes.len())`: the whole container read into
    // memory on every object append, only to learn its length, so a commit's memory followed everything
    // the store held and a first commit of many files read quadratic bytes (RFC 102, `MEASURED and RULED
    // 2026-09-26`). The meaning is unchanged: the length before the append, inside the same lock hold
    // (see above), a torn tail from an interrupted append counted in it exactly as the read counted it, a
    // missing container refused by the append, a symlink at the final component never followed, and a
    // non-regular file refused.
    let offset = append_file_pair_reporting_offset_required(
        layout.repository_mutation_root(),
        &container_relative,
        record.header(),
        record.body(),
    )?;

    // Step 2: only now append the index entry. A crash between step 1 and here leaves the object
    // present-but-unindexed -- the safe direction (design §5): `rebuild_index_from_containers`
    // recovers it. The reverse order is never used, anywhere in this module.
    let entry = IndexEntry {
        object_id,
        object_type,
        slot: ContainerSlot::A,
        offset,
        length,
        container_checksum,
    };
    let index_bytes = encode_index_record(&entry)?;
    let index_relative = layout.repository_relative(&layout.container_index_path())?;
    append_file_required(
        layout.repository_mutation_root(),
        &index_relative,
        &index_bytes,
    )?;

    Ok(entry)
}

/// 0.71.0 Series 3b, step 1 of a chunk: **place** the object's record in its container **and make nothing durable, and name nothing**. Returns the index entry the record will have; the
/// caller keeps it and passes the chunk's entries to [`append_index_entries`] after [`make_placed_records_durable`]. The same framing and the same offset rule as
/// [`append_object_to_container_with_known_body`] (the length read from the descriptor the record is appended to, under the object-store lock the caller holds).
pub(crate) fn place_object_record(
    layout: &RepositoryLayout,
    object_type: ObjectType,
    envelope: &ObjectEnvelope,
    known_body: Option<&[u8]>,
) -> Result<IndexEntry> {
    let record =
        container::frame_container_record_with_known_body(object_type, envelope, known_body)?;
    let container_relative =
        layout.repository_relative(&layout.container_slot_path(object_type, ContainerSlot::A))?;
    let offset = append_file_pair_reporting_offset_unsynced(
        layout.repository_mutation_root(),
        &container_relative,
        record.header(),
        record.body(),
    )?;
    Ok(IndexEntry {
        object_id: envelope.object_id(),
        object_type,
        slot: ContainerSlot::A,
        offset,
        length: len_to_u64(record.len())?,
        container_checksum: record.checksum(),
    })
}

/// 0.71.0 Series 3b, step 2: **one wait on each container a chunk placed a record in** (in the order of `persisted_object_types`). *A record is on the disk before anything names it.*
pub(crate) fn make_placed_records_durable(
    layout: &RepositoryLayout,
    touched: &BTreeSet<ObjectType>,
) -> Result<()> {
    for object_type in persisted_object_types() {
        if !touched.contains(&object_type) {
            continue;
        }
        let relative = layout
            .repository_relative(&layout.container_slot_path(object_type, ContainerSlot::A))?;
        sync_appended_file_required(layout.repository_mutation_root(), &relative)?;
    }
    Ok(())
}

/// 0.71.0 Series 3b, step 3: **the chunk's index entries in one write, and one wait on the index.** *The index never names a record that is not durable*: this runs only after
/// [`make_placed_records_durable`]. The bytes are the entries one by one, in order, as the single-object write appends them.
pub(crate) fn append_index_entries(
    layout: &RepositoryLayout,
    entries: &[IndexEntry],
) -> Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    // One buffer of the entries in order.
    let mut bytes = Vec::new();
    for entry in entries {
        bytes.extend_from_slice(&encode_index_record(entry)?);
    }
    let index_relative = layout.repository_relative(&layout.container_index_path())?;
    append_file_required(layout.repository_mutation_root(), &index_relative, &bytes)
}

/// Rebuild the index by scanning every container. Not a new operation (design §4): the same
/// per-record content-hash check `verify` already performs, iterated over a scan of every
/// `persisted_object_types()` container's slot A (the only slot Stage 3 ever writes -- rebuilding
/// slot B is Stage 6's concern once compaction can produce one). Returns every sound record found,
/// skipping damaged ones (they are `verify`'s job to report, not rebuild's job to paper over) --
/// callers that need to know about damage should inspect the container replay themselves, not rely
/// on this function's silence about it.
///
/// **Reachable since RFC 102's repair round**: [`repair_index_from_containers`] is the caller, wired
/// to `prikk doctor --repair-index`. This function still only *computes* the rebuilt entries and
/// writes nothing -- the atomic replacement is that function's job, deliberately kept separate so
/// this one stays a pure scan that tests can assert against without touching the index on disk.
pub(crate) fn rebuild_index_from_containers(layout: &RepositoryLayout) -> Result<Vec<IndexEntry>> {
    #[cfg(test)]
    let _whole_read_scope = crate::foundation::fsutil::whole_read_guard::declare("index-rebuild");
    Ok(scan_containers_for_index(layout)?.sound)
}

/// A record that is all there and does not parse (it fails its checksum, or its envelope does not decode): what a complete failed frame is, with what an index entry for it records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CompleteFailedFrame {
    pub(crate) object_type: ObjectType,
    pub(crate) offset: u64,
    pub(crate) length: u64,
    /// The checksum its header carries.
    pub(crate) container_checksum: [u8; 32],
    /// **What its bytes give**: the id of the envelope when the body decodes (a flipped checksum leaves it whole), else the SHA-256 of the frame. Never asked for by a reader.
    pub(crate) id: ObjectId,
    /// The SHA-256 of the frame, as an id: the name used when the envelope's id is that of a sound record.
    pub(crate) frame_hash_id: ObjectId,
}

/// One scan of every container: the sound records (what the index lists) and the complete failed frames.
pub(crate) struct ContainerScan {
    pub(crate) sound: Vec<IndexEntry>,
    pub(crate) complete_failed: Vec<CompleteFailedFrame>,
}

fn scan_containers_for_index(layout: &RepositoryLayout) -> Result<ContainerScan> {
    #[cfg(test)]
    record_rebuild_index_from_containers_for_test();
    let mut sound = Vec::new();
    let mut complete_failed = Vec::new();
    for object_type in persisted_object_types() {
        let relative = layout
            .repository_relative(&layout.container_slot_path(object_type, ContainerSlot::A))?;
        let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative)? else {
            continue;
        };
        let replay = container::decode_container_records(object_type, &bytes)?;
        // `records` holds only sound frames, in the same order `record_outcomes` visits its
        // `Evaluated` entries -- both are built in lockstep by `decode_container_records`, so
        // advancing this iterator once per `Evaluated` outcome pairs each with its own envelope.
        let mut records = replay.records.iter();
        for outcome in &replay.record_outcomes {
            match &outcome.status {
                ContainerRecordStatus::Evaluated {
                    frame_len,
                    checksum,
                } => {
                    let Some(record) = records.next() else {
                        return Err(PrikkError::Integrity(
                            "container replay outcome/record count mismatch".to_string(),
                        ));
                    };
                    sound.push(IndexEntry {
                        object_id: record.envelope.object_id(),
                        object_type,
                        slot: ContainerSlot::A,
                        offset: len_to_u64(outcome.offset)?,
                        length: len_to_u64(*frame_len)?,
                        container_checksum: *checksum,
                    });
                }
                failed @ ContainerRecordStatus::Failed { .. } => {
                    if !failed.is_damage(true) {
                        continue;
                    }
                    let Some((frame_len, checksum)) =
                        container::frame_extent_at(&bytes, outcome.offset)
                    else {
                        continue;
                    };
                    let frame = bytes
                        .get(outcome.offset..outcome.offset + frame_len)
                        .unwrap_or_default();
                    let frame_hash_id = ObjectId::from_bytes(prikk_hash::sha256(frame));
                    let id = frame
                        .get(container::FRAME_HEADER_LEN..)
                        .and_then(|body| {
                            crate::foundation::file_codec::decode_envelope_file(body).ok()
                        })
                        .map_or(frame_hash_id, |envelope| envelope.object_id());
                    complete_failed.push(CompleteFailedFrame {
                        object_type,
                        offset: len_to_u64(outcome.offset)?,
                        length: len_to_u64(frame_len)?,
                        container_checksum: checksum,
                        id,
                        frame_hash_id,
                    });
                }
            }
        }
    }
    Ok(ContainerScan {
        sound,
        complete_failed,
    })
}

/// What one `--repair-index` run changed. Counts, not a narrative: an operator needs to know whether
/// the repair did anything, and a reader of the report needs to tell "nothing was wrong" from
/// "nothing could be done".
///
/// `#[non_exhaustive]` (RFC 147's ruling on report types, applied here): a type the library produces
/// and a consumer only reads, which will gain fields as the repair learns to report more. Breaking a
/// downstream struct literal once is the price of never breaking one again.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexRepairReport {
    /// Sound entries the index held before the repair.
    pub entries_before: usize,
    /// Entries the rebuilt index holds, scanned from the containers themselves.
    pub entries_after: usize,
    /// Objects whose recorded location changed -- the defect's own signature. A non-zero count here
    /// means entries were pointing at the wrong record, which is exactly what concurrent appends
    /// used to produce.
    pub entries_relocated: usize,
    /// Objects the index did not resolve to their own bytes before the repair and does after. This
    /// is the count that answers "did this fix my repository?"
    pub objects_recovered: usize,
    /// True when the rebuilt index is equal to the existing one **as a set of entries**, so nothing
    /// was written. Not byte equality: see `repair_index_from_containers` on why order differs
    /// between a healthy index and its own rebuild.
    pub already_correct: bool,
    /// RFC 162 rule 2: object ids the old index named that a fresh container scan could not
    /// re-derive -- gone from the rebuilt index, because their own container frame is itself damaged
    /// or unreadable. **Never silent**: when non-empty, these are also durably recorded in the
    /// recovery log before the rebuild is installed (the caller's `save_lost` callback), and the repair's own caller must name any work that still references them
    /// (`verify`'s connectivity check, RFC 162 rule 2) and exit non-zero.
    pub lost_ids: Vec<ObjectId>,
    /// Series 3a: records that are all there and do not parse, which the rebuilt index **names** so that `verify` keeps calling them damage (kept from the old index, or, when the old
    /// index could not say what it named, one entry for each such record). Never an object a reader asks for.
    pub damaged_records_named: usize,
}

/// The entries the rebuilt index holds for the frames that do not parse (module doc of [`IndexNaming`]): an old entry that named the frame is kept **as it was** (its id, unless that id is a
/// sound record's, when the frame's hash stands in so that no id has two entries); an old index that cannot say what it named gets one entry for each such frame, with the id its bytes give.
/// An index that is whole and does not name the frame is the evidence that it is the leftover of a stopped write: no entry.
fn entries_naming_failed_frames(
    old_entries: &[IndexEntry],
    old_naming: &IndexNaming,
    failed: &[CompleteFailedFrame],
    sound: &[IndexEntry],
) -> Vec<IndexEntry> {
    let sound_ids: BTreeSet<ObjectId> = sound.iter().map(|entry| entry.object_id).collect();
    let mut kept = Vec::new();
    for frame in failed {
        let named_before: Vec<&IndexEntry> = old_entries
            .iter()
            .filter(|entry| {
                entry.slot == ContainerSlot::A
                    && entry.object_type == frame.object_type
                    && entry.offset == frame.offset
            })
            .collect();
        if !named_before.is_empty() {
            kept.extend(named_before.into_iter().map(|entry| {
                let mut kept_entry = *entry;
                if sound_ids.contains(&kept_entry.object_id) {
                    kept_entry.object_id = frame.frame_hash_id;
                }
                kept_entry
            }));
        } else if matches!(old_naming, IndexNaming::Unknown) {
            // The old index cannot say what it named, so the frame counts as named (as `verify` reads it): an entry that names damage, which no reader ever asks for.
            kept.push(IndexEntry {
                object_id: if sound_ids.contains(&frame.id) {
                    frame.frame_hash_id
                } else {
                    frame.id
                },
                object_type: frame.object_type,
                slot: ContainerSlot::A,
                offset: frame.offset,
                length: frame.length,
                container_checksum: frame.container_checksum,
            });
        }
    }
    kept
}

/// Rebuild the object index from the containers and install it atomically.
///
/// RFC 102's repair round: concurrent object appends could record an entry against a stale container
/// length, leaving one entry pointing at another record's bytes -- the containers stayed intact
/// (`O_APPEND`) while the index did not, so every byte needed to rebuild is still on disk. This
/// scans them and replaces the index.
///
/// **Idempotent by construction**: the rebuilt entries are compared against the existing ones **as a
/// set**, and the write is skipped entirely when they match, so a clean repository is not rewritten
/// and `already_correct` says so. A byte comparison would not do — the rebuild walks containers in
/// type order while a live index is in write order, so a healthy index is a permutation of its own
/// rebuild and would be rewritten on every run. Nothing here touches a container -- repair is an index-only operation,
/// and that is asserted by test, not just intended.
///
/// The install is [`write_file_atomically`]: write a temporary, fsync it, rename over the
/// destination, sync the parent. A crash before the rename leaves the old index whole; after it,
/// the new one. There is no window in which a reader sees a partial index.
///
/// `save_lost` durably records the lost ids before the rebuilt index is installed (RFC 162 rule 2, RFC 168 §3.1); the caller
/// supplies it, so this layer names no recovery type. Its result comes back with the report, `None` when nothing was lost.
pub(crate) fn repair_index_from_containers<S>(
    layout: &RepositoryLayout,
    save_lost: impl FnOnce(&[ObjectId]) -> Result<S>,
) -> Result<(IndexRepairReport, Option<S>)> {
    #[cfg(test)]
    let _whole_read_scope = crate::foundation::fsutil::whole_read_guard::declare("index-rebuild");
    let index_relative = layout.repository_relative(&layout.container_index_path())?;
    let existing_bytes = read_file_if_exists(layout.repository_mutation_root(), &index_relative)?
        .unwrap_or_default();
    let existing_replay = decode_index_records(&existing_bytes, 0)?;
    let before = existing_replay.entries.clone();

    let scan = scan_containers_for_index(layout)?;
    let sound = scan.sound;
    // Series 3a (addendum 1): **a rebuild keeps what the old index named, and names damage when the old index cannot say.** `verify` calls a frame that does not parse a leftover of a
    // stopped write unless an entry names it; a rebuilt index that names no failed frame would turn the damage the old index named into a leftover, and `verify` would say 0 over a lost object.
    let kept = entries_naming_failed_frames(
        &before,
        &IndexNaming::from_replay(&existing_replay),
        &scan.complete_failed,
        &sound,
    );
    let damaged_records_named = kept.len();
    let mut rebuilt = sound.clone();
    rebuilt.extend(kept);

    // "Recovered" is measured against what the *read path* would have done, not against entry
    // counts: an object whose entry pointed at the wrong record was indexed but unreadable, and that
    // is the case an operator is actually asking about.
    let before_locations: BTreeMap<ObjectId, (u64, u64)> = before
        .iter()
        .map(|entry| (entry.object_id, (entry.offset, entry.length)))
        .collect();
    let mut entries_relocated = 0_usize;
    let mut objects_recovered = 0_usize;
    for entry in &sound {
        match before_locations.get(&entry.object_id) {
            Some(&(offset, length)) if offset == entry.offset && length == entry.length => {}
            Some(_) => {
                entries_relocated += 1;
                objects_recovered += 1;
            }
            None => objects_recovered += 1,
        }
    }

    let mut rebuilt_bytes = Vec::with_capacity(rebuilt.len() * (INDEX_HEADER_LEN + INDEX_BODY_LEN));
    for entry in &rebuilt {
        rebuilt_bytes.extend_from_slice(&encode_index_record(entry)?);
    }

    // **Compared as a set, not as bytes.** The rebuild walks `persisted_object_types()` in type
    // order while the live index is in write order, so a perfectly healthy index is a permutation of
    // the rebuilt one and a byte comparison would rewrite it on every run -- the opposite of the
    // idempotence this verb promises. Measured, not predicted: the first version of this function
    // reported "rebuilt (4 -> 4 entries)" on an untouched repository.
    //
    // Order carries no meaning in the index (every reader decodes all records and looks up by id),
    // so equal sets mean equal indexes. Duplicates and stale entries both make the sets differ, which
    // is what should trigger a rewrite.
    let mut existing_sorted = before.clone();
    let mut rebuilt_sorted = rebuilt.clone();
    let sort_key = |entry: &IndexEntry| {
        (
            entry.object_id,
            entry.object_type.code(),
            entry.offset,
            entry.length,
        )
    };
    existing_sorted.sort_by_key(sort_key);
    rebuilt_sorted.sort_by_key(sort_key);
    // RFC 162 rule 1: "`--repair-index` rewrites whenever the file is not byte for byte the encoding of
    // its sound entries." The set comparison above catches a relocated/orphaned/duplicate entry (M1),
    // but not a file that decodes to the right sound entries while *also* carrying extra bytes beyond
    // them -- a torn append (M2), or any other damaged/trailing bytes the isolate-and-continue decoder
    // tolerated rather than raised. `existing_replay.trailing_partial_bytes == 0 &&
    // !existing_replay.has_item_failure()` is exactly "the file is nothing but a clean concatenation of
    // its own decoded entries, in their own order" (the index's encoding is lossless and
    // order-preserving for sound frames), so this is the byte-for-byte check without re-encoding and
    // comparing bytes directly.
    let existing_is_clean =
        existing_replay.trailing_partial_bytes == 0 && !existing_replay.has_item_failure();
    let already_correct = existing_is_clean && existing_sorted == rebuilt_sorted;

    // RFC 162 rule 2: "`--repair-index` never forgets silently." An id the old index named, that a
    // fresh container scan cannot re-derive at all, is about to be dropped from the index by this very
    // rebuild -- durably record it *before* installing the rebuild, the same "save first" discipline
    // the WAL repair already uses (`wal.rs::save_removed_bytes`, called before its own truncation).
    let before_ids: BTreeSet<ObjectId> = before.iter().map(|entry| entry.object_id).collect();
    // An id whose record is damaged is lost (it cannot be re-derived) **and** still named: the entry stays (above), so the index may come out unchanged. The id is saved all the same,
    // as every lost id was before: a run that reports a loss leaves the record of it, whether or not it rewrote the index. A second run says it again and saves it again (the index stays idempotent).
    let sound_ids: BTreeSet<ObjectId> = sound.iter().map(|entry| entry.object_id).collect();
    let lost_ids: Vec<ObjectId> = before_ids.difference(&sound_ids).copied().collect();
    let saved = if lost_ids.is_empty() {
        None
    } else {
        Some(save_lost(&lost_ids)?)
    };

    if !already_correct {
        write_file_atomically(
            layout.repository_mutation_root(),
            &index_relative,
            &rebuilt_bytes,
        )?;
    }

    Ok((
        IndexRepairReport {
            entries_before: before.len(),
            entries_after: rebuilt.len(),
            entries_relocated,
            objects_recovered,
            already_correct,
            lost_ids,
            damaged_records_named,
        },
        saved,
    ))
}

/// Remove exactly one object's index entry, leaving its container bytes untouched -- the container-
/// native way to simulate "this object is genuinely missing" (as opposed to "damaged"): the object
/// exists nowhere the read path will find it, but nothing decodes incorrectly if directly scanned. No
/// production code ever does this (the index is append-only); it exists only so tests that used to
/// simulate a missing object via `std::fs::remove_file` on a loose object path have an equivalent
/// under containers. Every index entry frame is exactly `INDEX_HEADER_LEN + INDEX_BODY_LEN` bytes
/// (fixed-width body, unlike `wal.rs`/`container.rs`'s variable-length envelope bodies), so removal
/// is a direct byte-range splice, not a rewrite-and-reindex.
/// Splice one entry out of an index file in place, so a test can produce the index-missing-an-entry
/// state a repair path exists to correct.
#[cfg(test)]
pub(crate) fn remove_index_entry_for_test(
    layout: &RepositoryLayout,
    object_id: ObjectId,
) -> Result<()> {
    let path = layout.container_index_path();
    let bytes = std::fs::read(&path)?;
    let replay = decode_index_records(&bytes, 0)?;
    let mut entries = replay.entries.iter();
    for outcome in &replay.record_outcomes {
        let IndexRecordStatus::Evaluated = &outcome.status else {
            continue;
        };
        let Some(entry) = entries.next() else {
            return Err(PrikkError::Integrity(
                "index replay outcome/entry count mismatch".to_string(),
            ));
        };
        if entry.object_id != object_id {
            continue;
        }
        let frame_len = INDEX_HEADER_LEN + INDEX_BODY_LEN;
        let end = outcome.offset + frame_len;
        let mut retained = bytes.get(..outcome.offset).unwrap_or_default().to_vec();
        retained.extend_from_slice(bytes.get(end..).unwrap_or_default());
        std::fs::write(&path, retained)?;
        return Ok(());
    }
    Err(PrikkError::Integrity(format!(
        "no index entry for {object_id} to remove"
    )))
}

#[cfg(test)]
mod tests;

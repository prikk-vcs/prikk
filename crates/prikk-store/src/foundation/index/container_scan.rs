//! **The scan of every container for the object index's rebuild** (0.71.0 Series 3a): the sound records the index lists, the complete frames that do not parse, and which entries name them.
//! Split from `index.rs` for its size; the rebuild and the repair there are the callers.

use prikk_error::{PrikkError, Result};
use prikk_object::{ObjectId, ObjectType};

use std::collections::BTreeSet;

#[cfg(test)]
use super::record_rebuild_index_from_containers_for_test;
use super::{IndexEntry, IndexNaming};
use crate::foundation::container::{self, ContainerRecordStatus, Promise};
use crate::foundation::fsutil::{len_to_u64, read_file_if_exists};
use crate::foundation::layout::{ContainerSlot, RepositoryLayout, persisted_object_types};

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

/// A frame that is **incomplete** (its header claims more bytes than a sound record there could have, or a later sound frame starts inside the range it claims): the leftover of a stopped write, unless an entry of the index names it
/// (Series 3 fix round §3: the entry is a promise, and a flipped length field is damage).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IncompleteFrame {
    pub(crate) object_type: ObjectType,
    pub(crate) offset: u64,
    /// The SHA-256 of the bytes from its offset to the next frame the scan reached (or the end), as an id: the name used when an old entry's id is that of a sound record.
    pub(crate) frame_hash_id: ObjectId,
}

/// One scan of every container: the sound records (what the index lists), the complete failed frames and the incomplete ones.
pub(crate) struct ContainerScan {
    pub(crate) sound: Vec<IndexEntry>,
    pub(crate) complete_failed: Vec<CompleteFailedFrame>,
    pub(crate) incomplete: Vec<IncompleteFrame>,
}

pub(super) fn scan_containers_for_index(layout: &RepositoryLayout) -> Result<ContainerScan> {
    #[cfg(test)]
    record_rebuild_index_from_containers_for_test();
    let mut sound = Vec::new();
    let mut complete_failed = Vec::new();
    let mut incomplete = Vec::new();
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
        for (position, outcome) in replay.record_outcomes.iter().enumerate() {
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
                    if matches!(
                        failed,
                        ContainerRecordStatus::Failed {
                            complete: false,
                            ..
                        }
                    ) {
                        let end = replay
                            .record_outcomes
                            .get(position + 1)
                            .map_or(bytes.len(), |next| next.offset);
                        incomplete.push(IncompleteFrame {
                            object_type,
                            offset: len_to_u64(outcome.offset)?,
                            frame_hash_id: ObjectId::from_bytes(prikk_hash::sha256(
                                bytes.get(outcome.offset..end).unwrap_or_default(),
                            )),
                        });
                        continue;
                    }
                    if !failed.is_damage(Promise::CannotSay) {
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
        // A record cut short at the end (no sound frame after it): no outcome, the bytes are counted as a tail.
        if replay.trailing_partial_bytes != 0 {
            let at = bytes.len().saturating_sub(replay.trailing_partial_bytes);
            incomplete.push(IncompleteFrame {
                object_type,
                offset: len_to_u64(at)?,
                frame_hash_id: ObjectId::from_bytes(prikk_hash::sha256(
                    bytes.get(at..).unwrap_or_default(),
                )),
            });
        }
    }
    Ok(ContainerScan {
        sound,
        complete_failed,
        incomplete,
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
pub(super) fn entries_naming_failed_frames(
    old_entries: &[IndexEntry],
    old_naming: &IndexNaming,
    failed: &[CompleteFailedFrame],
    incomplete: &[IncompleteFrame],
    sound: &[IndexEntry],
) -> Vec<IndexEntry> {
    let sound_ids: BTreeSet<ObjectId> = sound.iter().map(|entry| entry.object_id).collect();
    let mut kept = Vec::new();
    // An entry that names an incomplete frame is kept as it was (its length too): it is a promise, and a repair that dropped it would make the damage quiet. Where no entry names it (the index
    // was whole and did not, or could not say), nothing is kept: the frame stays the leftover it is read as.
    for frame in incomplete {
        for entry in old_entries.iter().filter(|entry| {
            entry.slot == ContainerSlot::A
                && entry.object_type == frame.object_type
                && entry.offset == frame.offset
        }) {
            let mut kept_entry = *entry;
            if sound_ids.contains(&kept_entry.object_id) {
                kept_entry.object_id = frame.frame_hash_id;
            }
            kept.push(kept_entry);
        }
    }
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

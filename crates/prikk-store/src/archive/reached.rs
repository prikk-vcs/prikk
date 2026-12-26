//! 0.71.0 Series 2: **`archive export` leaves out what nothing reaches** (RFC 155 R1, as amended 2026-12-24).
//!
//! *Reached* is **one walk, `verify`'s** ([`crate::verify::reachability::reach_for_archive`]): every local ref's state, every received ref's, accepted work not yet
//! sealed, and what the trust chain names; a Tag is reached when a reached RefState names it. Claims and attestations travel whatever they name.
//!
//! **The filter applies only when the walk finished** and every container reads as whole frames. In doubt (a record that does not parse, an object that cannot be
//! read, a root or an object a read object names that is not held, a pointer or index file that cannot be read) **nothing is left out**: the export is what 0.70.0
//! writes, and says so. Of two records of one Block or RefState, **the later travels** -- the one `verify` judges ([`superseded_positions`], shared).
//!
//! The sections are written header-first (the body length is known before the first byte), so the plan is made first: one scan of each object container under the
//! export's five locks gives every frame's offset, length and id, and the frames that travel are coalesced into **runs** the section then copies.

use std::collections::BTreeSet;
use std::fs::File;

use prikk_error::Result;
use prikk_object::{ObjectId, ObjectType};

use super::verify::SectionFrameSource;
use crate::foundation::container::{ContainerRecordStatus, decode_frames_with};
use crate::foundation::layout::{ContainerSlot, RepositoryLayout, persisted_object_types};
use crate::verify::reachability::{reach_for_archive, superseded_positions};

/// What one object container's section holds: the byte runs of its file that travel, and what was left out of it.
#[derive(Debug, Clone, Default)]
pub(super) struct SectionPlan {
    /// `(offset, length)` of each run of whole frames that travels, in file order, adjacent frames coalesced.
    pub(super) runs: Vec<(u64, u64)>,
    /// The section's body length: the runs' total.
    pub(super) body_len: u64,
    /// Frames that travel.
    pub(super) kept: usize,
    /// Frames of an object that nothing reaches, left out (the number `verify` counts as unreached).
    pub(super) unreached: usize,
    /// Earlier frames of a Block or a RefState that a later frame of the same id replaces, left out.
    pub(super) superseded: usize,
}

/// What the export carries.
#[derive(Debug, Clone)]
pub(super) enum Plan {
    /// Every byte of every container, as 0.70.0 writes it. `reason` is why the walk could not be trusted to say what nothing reaches.
    Everything { reason: String },
    /// The reached frames, one plan per object container in [`persisted_object_types`]'s order.
    Filtered(Vec<(ObjectType, SectionPlan)>),
}

/// Plan the export. **Never an `Err`**: whatever cannot be read leaves everything in.
pub(super) fn plan(layout: &RepositoryLayout) -> Plan {
    #[cfg(test)]
    if EXPORT_EVERYTHING.with(std::cell::Cell::get) {
        return Plan::Everything {
            reason: "this thread asked for the export of 0.70.0".to_string(),
        };
    }
    // A test hook (`test-support` only, see `foundation::test_hooks::forge_for_test`): the export 0.70.0 wrote, to make the archive of a repository that holds what the filter now leaves out.
    #[cfg(feature = "test-support")]
    if crate::foundation::test_hooks::forge_for_test("export-everything") {
        return Plan::Everything {
            reason: "the test hook export-everything is set".to_string(),
        };
    }
    let reach = reach_for_archive(layout);
    if let Some(reason) = reach.incomplete {
        return Plan::Everything { reason };
    }
    let mut sections = Vec::new();
    for object_type in persisted_object_types() {
        match plan_container(layout, object_type, &reach.reached) {
            Ok(section) => sections.push((object_type, section)),
            Err(reason) => {
                return Plan::Everything {
                    reason: format!("the {object_type} container: {reason}"),
                };
            }
        }
    }
    Plan::Filtered(sections)
}

/// One container, or why it cannot be trusted to be only whole frames.
fn plan_container(
    layout: &RepositoryLayout,
    object_type: ObjectType,
    reached: &BTreeSet<ObjectId>,
) -> std::result::Result<SectionPlan, String> {
    let path = layout.container_slot_path(object_type, ContainerSlot::A);
    let mut file = match File::open(&path) {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(SectionPlan::default()),
        Err(err) => return Err(format!("cannot be opened: {err}")),
    };
    let len = file
        .metadata()
        .map_err(|err| format!("cannot be read: {err}"))?
        .len();
    if len == 0 {
        return Ok(SectionPlan::default());
    }
    let section_len = usize::try_from(len).map_err(|_| "is too long to scan".to_string())?;
    let mut source = SectionFrameSource::new(&mut file, 0, section_len);
    let mut ids: Vec<ObjectId> = Vec::new();
    let summary = decode_frames_with(object_type, &mut source, None, |record| {
        ids.push(record.envelope.object_id());
        Ok(())
    })
    .map_err(|err| format!("cannot be scanned: {err}"))?;
    if summary.trailing_partial_bytes != 0 {
        return Err("ends in a partial record".to_string());
    }
    let mut frames: Vec<(u64, u64)> = Vec::with_capacity(ids.len());
    for outcome in &summary.record_outcomes {
        match &outcome.status {
            ContainerRecordStatus::Evaluated { frame_len, .. } => {
                frames.push((outcome.offset as u64, *frame_len as u64));
            }
            ContainerRecordStatus::Failed { message, .. } => {
                return Err(format!("holds a record that does not parse ({message})"));
            }
        }
    }
    // The frames must tile the file exactly: nothing between them, nothing after the last.
    let mut next = 0u64;
    for (offset, frame_len) in &frames {
        if *offset != next {
            return Err("holds bytes that are not a record".to_string());
        }
        next = offset + frame_len;
    }
    if next != len || frames.len() != ids.len() {
        return Err("holds bytes that are not a record".to_string());
    }

    // What travels: of a Block's or a RefState's records of one id the **last** (`verify`'s own rule); a Claim and an Attestation always; every other frame when
    // the walk reached its id.
    let superseded = if matches!(object_type, ObjectType::Block | ObjectType::RefState) {
        superseded_positions(&ids)
    } else {
        BTreeSet::new()
    };
    let always = matches!(
        object_type,
        ObjectType::Attestation | ObjectType::RecognitionClaim
    );
    let mut section = SectionPlan::default();
    for (position, ((offset, frame_len), id)) in frames.iter().zip(&ids).enumerate() {
        let travels = if superseded.contains(&position) {
            section.superseded += 1;
            false
        } else if always || reached.contains(id) {
            true
        } else {
            section.unreached += 1;
            false
        };
        if !travels {
            continue;
        }
        section.kept += 1;
        section.body_len += frame_len;
        match section.runs.last_mut() {
            Some((start, run_len)) if *start + *run_len == *offset => *run_len += frame_len,
            _ => section.runs.push((*offset, *frame_len)),
        }
    }
    Ok(section)
}

/// Accepted patches no block seals yet, which travel (they are roots of the walk): the number `prikk sync pending` lists, for the line that says so.
pub(super) fn accepted_unsealed_patches(layout: &RepositoryLayout) -> Result<usize> {
    Ok(crate::patch_set_digest::patch_ids_pending(layout)?.len())
}

/// [`super::write_section`] for a container whose frames partly travel: the header (the body length is the runs' total, known from the plan), each run copied from
/// the container file in chunks and hashed as it goes, then the checksum trailer. The section is exactly the frames of the plan, in file order.
pub(super) fn write_section_runs(
    out: &mut dyn std::io::Write,
    kind: super::ArchiveSectionKind,
    source: &std::path::Path,
    plan: &SectionPlan,
    offset: u64,
) -> Result<super::ManifestEntry> {
    use std::io::{Read, Seek, SeekFrom};
    let code = kind.wire_code();
    let body_len = plan.body_len;
    out.write_all(super::SECTION_MAGIC)?;
    out.write_all(&code.to_be_bytes())?;
    out.write_all(&body_len.to_be_bytes())?;
    let mut hasher = prikk_hash::IncrementalSha256::new();
    hasher.update(super::SECTION_MAGIC);
    hasher.update(&code.to_be_bytes());
    hasher.update(&body_len.to_be_bytes());

    let mut written = 0u64;
    if !plan.runs.is_empty() {
        let mut file = File::open(source)?;
        let mut buffer = vec![0u8; super::STREAM_CHUNK_BYTES];
        for (start, run_len) in &plan.runs {
            file.seek(SeekFrom::Start(*start))?;
            let mut remaining = *run_len;
            while remaining > 0 {
                let take = usize::try_from(remaining.min(super::STREAM_CHUNK_BYTES as u64))
                    .unwrap_or(super::STREAM_CHUNK_BYTES);
                let Some(slice) = buffer.get_mut(..take) else {
                    break;
                };
                file.read_exact(slice)?;
                hasher.update(slice);
                out.write_all(slice)?;
                written += take as u64;
                remaining -= take as u64;
            }
        }
    }
    if written != body_len {
        return Err(prikk_error::PrikkError::Integrity(format!(
            "archive export: {} wrote {written} of {body_len} planned bytes -- it changed while the whole-repository lock was held, which should not be possible",
            kind.label()
        )));
    }
    let checksum = hasher.finalize();
    out.write_all(&checksum)?;
    Ok(super::ManifestEntry {
        kind,
        offset,
        length: body_len,
        checksum,
    })
}

#[cfg(test)]
std::thread_local! {
    static EXPORT_EVERYTHING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test seam, this thread only: [`super::export_archive`] carries everything, as 0.70.0 wrote it, for the duration of `body`. A fixture that writes objects nothing reaches (a store-level test of
/// object admission, say) needs an archive that holds them.
#[cfg(test)]
pub(crate) fn exporting_everything<T>(body: impl FnOnce() -> T) -> T {
    EXPORT_EVERYTHING.with(|flag| flag.set(true));
    let result = body();
    EXPORT_EVERYTHING.with(|flag| flag.set(false));
    result
}

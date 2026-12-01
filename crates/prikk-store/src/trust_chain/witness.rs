//! **The chain's witness** (0.61.0 release prep P6; external review 064, finding 2): an append-only file, `trust/witness.container`, **outside the chain file**, that records the
//! chain's length and trust tip after each append, so that **a chain file that is lost or cut is never silent**.
//!
//! Without it a chain checked only from its own root is self-attesting (RFC 172 §3A): deleting `trust/transitions.container`, or cutting it at a record boundary, made the
//! derivation fall back to the root epoch, and `verify` and `doctor` said nothing (a retired key in the root epoch was adopted again). **The witness catches loss and truncation.
//! It does not catch a consistent rewrite of both files**: whoever can write `.prikk` can still rewrite its trust, and that stays RFC 172 §3A's self-attesting case.
//!
//! **The encoding** (decided once, before format 9 ships): the frames of `framed.rs` (magic `PTRUWIT1`, version 1, the body's length, a SHA-256 checksum, the body), whose body is
//! the chain's new length (`u64`, big-endian) and the hash of the record at that length (32 bytes): 40 bytes. **Record `i` of the witness (counting from 1) is for chain
//! length `i`**, so the witness is exactly one record behind or level with the chain.
//!
//! **The rule the derivation holds** ([`check`]): every witness record names a record the chain holds, and the record there hashes to the witness's tip; the chain is not
//! shorter than the witness; and **the chain is at most one record ahead** (a kill between the chain's append and the witness's). Anything else is `PRIKK-TRUST-CHAIN-BROKEN`.
//! **Every writer completes a witness the chain is one ahead of before it appends** (`append_record`), so the gap never grows past one.

use prikk_error::{PrikkError, Result};

use super::TrustHash;
use super::container::{StoredTransition, replay_transitions};
use super::framed::{FrameSpec, FramedReplay, decode_frames, encode_frame_of};
use crate::foundation::byte_cursor::ByteCursor;
use crate::foundation::fsutil::{
    append_file_required, create_new_file_required, read_file_if_exists,
};
use crate::foundation::layout::RepositoryLayout;

/// The witness's frame magic.
pub(crate) const WITNESS_MAGIC: &[u8; 8] = b"PTRUWIT1";
/// The witness's frame version.
pub(crate) const WITNESS_VERSION: u16 = 1;
/// A witness record's body: the chain's length (8 bytes) and the hash of its record at that length (32).
const BODY_LEN: usize = 8 + 32;

/// What the witness recorded after one chain append.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WitnessRecord {
    /// The chain's length after the append (the record's own place, counting from 1).
    pub(crate) len: u64,
    /// The hash of the chain's record at that length: the trust tip.
    pub(crate) tip: TrustHash,
}

pub(crate) struct WitnessSpec;

impl FrameSpec for WitnessSpec {
    const MAGIC: &'static [u8; 8] = WITNESS_MAGIC;
    const VERSION: u16 = WITNESS_VERSION;
    const MAX_BODY: u64 = BODY_LEN as u64;
    const NOUN: &'static str = "trust witness";
    type Item = WitnessRecord;

    fn decode_body(body: &[u8]) -> Result<WitnessRecord> {
        let mut cursor = ByteCursor::new(body);
        let len = cursor.read_u64()?;
        let tip = cursor.read_array::<32>()?;
        if !cursor.is_finished() {
            return Err(PrikkError::MalformedData(
                "a trust witness record has bytes after its tip".to_string(),
            ));
        }
        Ok(WitnessRecord { len, tip })
    }
}

/// Everything a whole read of the witness learned.
pub(crate) type WitnessReplay = FramedReplay<WitnessRecord>;

fn encode_body(record: &WitnessRecord) -> Vec<u8> {
    let mut body = Vec::with_capacity(BODY_LEN);
    body.extend_from_slice(&record.len.to_be_bytes());
    body.extend_from_slice(&record.tip);
    body
}

fn relative(layout: &RepositoryLayout) -> Result<std::path::PathBuf> {
    layout.repository_relative(&layout.trust_witness_container_path())
}

/// Read the witness; an absent file is an empty witness. **Only a format-9 repository has one.**
pub(crate) fn replay_witness(layout: &RepositoryLayout) -> Result<WitnessReplay> {
    if !layout.format().has_trust_chain() {
        return Ok(WitnessReplay::empty());
    }
    let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative(layout)?)?
    else {
        return Ok(WitnessReplay::empty());
    };
    decode_frames::<WitnessSpec>(&bytes)
}

/// The witness's own tail and damage, as `verify`'s tails row reports them (as the chain's: `(trailing partial bytes, where they begin, the first damaged frame's message)`).
pub(crate) fn tail_status(layout: &RepositoryLayout) -> (usize, usize, Option<String>) {
    match replay_witness(layout) {
        Ok(replay) => (
            replay.trailing_partial_bytes,
            replay.tail_offset,
            replay.first_failure().map(|(offset, message)| {
                format!("a record at byte offset {offset} does not read: {message}")
            }),
        ),
        Err(error) => (0, 0, Some(error.to_string())),
    }
}

/// The witness a chain implies: one record per chain record, each naming the chain's length and the record's hash. What a file's chain (a trust-record file) is judged against,
/// and what every writer leaves.
pub(crate) fn witness_for(chain: &[StoredTransition]) -> Vec<WitnessRecord> {
    chain
        .iter()
        .enumerate()
        .map(|(index, stored)| WitnessRecord {
            len: u64::try_from(index + 1).unwrap_or(u64::MAX),
            tip: stored.hash,
        })
        .collect()
}

/// **The rule** (see the module's comment): `Err` names what is wrong, in words a person can act on, for a `ChainDefect`'s detail.
pub(crate) fn check(
    chain: &[StoredTransition],
    witness: &[WitnessRecord],
) -> std::result::Result<(), String> {
    for (index, recorded) in witness.iter().enumerate() {
        let place = u64::try_from(index + 1).unwrap_or(u64::MAX);
        if recorded.len != place {
            return Err(format!(
                "the chain's witness has a record that says the chain's length is {}, as its record {place}; a witness holds one record per chain record, in order",
                recorded.len
            ));
        }
        match chain.get(index) {
            None => {
                return Err(format!(
                    "the chain holds {} record(s) and its witness (outside the chain file) records {}: the chain file was lost or cut",
                    chain.len(),
                    witness.len()
                ));
            }
            Some(stored) if stored.hash != recorded.tip => {
                return Err(format!(
                    "the chain's record {place} is not the one its witness recorded (its hash differs from the trust tip the witness holds for that length): the chain file was replaced or cut and written again"
                ));
            }
            Some(_) => {}
        }
    }
    if chain.len() > witness.len() + 1 {
        return Err(format!(
            "the chain holds {} record(s) and its witness only {}: more than one record ahead (the witness file was lost or cut, or a record was appended without it)",
            chain.len(),
            witness.len()
        ));
    }
    Ok(())
}

fn ensure_container_exists(layout: &RepositoryLayout, relative: &std::path::Path) -> Result<()> {
    if read_file_if_exists(layout.repository_mutation_root(), relative)?.is_some() {
        return Ok(());
    }
    match create_new_file_required(layout.repository_mutation_root(), relative, &[]) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(err) => Err(err.into()),
    }
}

/// Append one witness record. **Exactly one durable write.** The caller holds the writer's locks.
pub(crate) fn append_witness(layout: &RepositoryLayout, record: &WitnessRecord) -> Result<()> {
    let frame = encode_frame_of::<WitnessSpec>(&encode_body(record))?;
    let relative = relative(layout)?;
    ensure_container_exists(layout, &relative)?;
    append_file_required(layout.repository_mutation_root(), &relative, &frame)
}

/// **Before a writer appends to the chain: complete the witness the chain is one ahead of** (a kill between the previous writer's two appends), so the gap is never two.
/// Refuses, writing nothing, over a witness with an unclean tail (`doctor --repair-tails` cuts it) or one that disagrees with the chain beyond the one-ahead gap.
pub(crate) fn complete_witness_before_append(layout: &RepositoryLayout) -> Result<()> {
    let witness = replay_witness(layout)?;
    crate::foundation::tail_guard::require_no_unclean_tail(
        "the trust witness",
        witness.trailing_partial_bytes,
        witness.tail_offset,
        "run `prikk doctor --repair-tails`, which truncates it (nothing was applied)",
    )?;
    let chain = replay_transitions(layout)?;
    let held: Vec<WitnessRecord> = witness.items;
    if let Err(detail) = check(&chain.items, &held) {
        return Err(super::container::damaged_chain_error(&detail));
    }
    if chain.items.len() == held.len() + 1 {
        if let Some(last) = chain.items.last() {
            append_witness(
                layout,
                &WitnessRecord {
                    len: u64::try_from(chain.items.len()).unwrap_or(u64::MAX),
                    tip: last.hash,
                },
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "witness/tests.rs"]
mod tests;

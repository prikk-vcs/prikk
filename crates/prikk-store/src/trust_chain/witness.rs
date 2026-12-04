//! **The chain's witness** (0.61.0 release prep P6; external review 064, finding 2): an append-only file, `trust/witness.container`, **outside the chain file**, that records the
//! chain's length and trust tip after each append, so that **a chain file that is lost or cut while its witness survives is never silent**. (**The pair, chain and witness, lost or cut together, is silent at format 9 and is `PRIKK-TRUST-CHAIN-BROKEN` at format 10, where `anchor.rs` holds a second witness outside `trust/`**; a rewrite of all of them consistently is silent at both.)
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
        decode_witness_body(body)
    }
}

/// A witness record's body, decoded. **The anchor's records are the witness's** (`anchor.rs`: the same 40 bytes, in frames of its own magic).
pub(crate) fn decode_witness_body(body: &[u8]) -> Result<WitnessRecord> {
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

/// Everything a whole read of the witness learned.
pub(crate) type WitnessReplay = FramedReplay<WitnessRecord>;

/// A witness record's body, encoded (and the anchor's).
pub(crate) fn encode_witness_body(record: &WitnessRecord) -> Vec<u8> {
    let mut body = Vec::with_capacity(BODY_LEN);
    body.extend_from_slice(&record.len.to_be_bytes());
    body.extend_from_slice(&record.tip);
    body
}

fn relative(layout: &RepositoryLayout) -> Result<std::path::PathBuf> {
    layout.repository_relative(&layout.trust_witness_container_path())
}

/// Read the witness; an absent file is an empty witness. **Only a format-9 or format-10 repository has one.**
pub(crate) fn replay_witness(layout: &RepositoryLayout) -> Result<WitnessReplay> {
    Ok(replay_witness_present(layout)?.0)
}

/// [`replay_witness`], and whether the file is there. **At format 10 `init` and `format upgrade` make it, so an absent one is a loss and not an empty witness** (the chain
/// is then judged as having lost its witness: `PRIKK-TRUST-CHAIN-BROKEN`); at 9 an absent witness is the empty one it always was (the first append creates it).
pub(crate) fn replay_witness_present(layout: &RepositoryLayout) -> Result<(WitnessReplay, bool)> {
    if !layout.format().has_trust_chain() {
        return Ok((WitnessReplay::empty(), true));
    }
    let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative(layout)?)?
    else {
        return Ok((WitnessReplay::empty(), !layout.format().has_trust_anchor()));
    };
    Ok((decode_frames::<WitnessSpec>(&bytes)?, true))
}

/// Whether the witness file is there, whatever the repository's format.
pub(crate) fn witness_file_exists(layout: &RepositoryLayout) -> Result<bool> {
    Ok(read_file_if_exists(layout.repository_mutation_root(), &relative(layout)?)?.is_some())
}

/// The sentence for a witness that is not there at format 10.
pub(crate) fn absent_detail() -> String {
    "the chain's witness (`.prikk/trust/witness.container`) is absent: it was deleted, or a tool that skips the files it does not know dropped it".to_string()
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

/// What a sentence of [`check_against`] calls the file it holds the chain to: the witness, or (0.63.0) the anchor. **One rule for both files**, with the file named.
pub(crate) struct Words {
    /// `witness` or `anchor`.
    pub(crate) noun: &'static str,
    /// `a` or `an`.
    pub(crate) article: &'static str,
    /// Where the file lives, as the sentence says it.
    pub(crate) place: &'static str,
}

/// The witness's words: **every sentence the witness's rule gives is what it was before the anchor.**
pub(crate) const WITNESS_WORDS: Words = Words {
    noun: "witness",
    article: "a",
    place: "outside the chain file",
};

/// The anchor's words.
pub(crate) const ANCHOR_WORDS: Words = Words {
    noun: "anchor",
    article: "an",
    place: "outside `.prikk/trust/`",
};

/// **The rule** (see the module's comment) for the witness: [`check_against`] with the witness's words.
pub(crate) fn check(
    chain: &[StoredTransition],
    witness: &[WitnessRecord],
) -> std::result::Result<(), String> {
    check_against(chain, witness, &WITNESS_WORDS)
}

/// **The rule**, for one of the two files that hold the chain to account: `Err` names what is wrong, in words a person can act on, for a `ChainDefect`'s detail.
/// The chain must extend what the file records ([`check_prefix`]) and be **at most one record ahead** of it (a kill between the appends).
pub(crate) fn check_against(
    chain: &[StoredTransition],
    records: &[WitnessRecord],
    words: &Words,
) -> std::result::Result<(), String> {
    check_prefix(chain, records, words)?;
    if chain.len() > records.len() + 1 {
        return Err(format!(
            "the chain holds {} record(s) and its {} only {}: more than one record ahead (the {} file was lost or cut, or a record was appended without it)",
            chain.len(),
            words.noun,
            records.len(),
            words.noun
        ));
    }
    Ok(())
}

/// **The first half of the rule, alone:** every record the file holds names the chain's record at that place, with that tip. **The chain may be any number of records ahead.**
/// What `format upgrade` holds an anchor to before it replaces it (0.63.0 Series 2b: a 0.62.0 writer after a killed upgrade appends to the chain without the anchor, so the
/// gap there is not one, but the anchor is still a prefix of its own chain). The sentences are [`check_against`]'s own.
pub(crate) fn check_prefix(
    chain: &[StoredTransition],
    records: &[WitnessRecord],
    words: &Words,
) -> std::result::Result<(), String> {
    let Words {
        noun,
        article,
        place: outside,
    } = words;
    for (index, recorded) in records.iter().enumerate() {
        let place = u64::try_from(index + 1).unwrap_or(u64::MAX);
        if recorded.len != place {
            return Err(format!(
                "the chain's {noun} has a record that says the chain's length is {}, as its record {place}; {article} {noun} holds one record per chain record, in order",
                recorded.len
            ));
        }
        match chain.get(index) {
            None => {
                return Err(format!(
                    "the chain holds {} record(s) and its {noun} ({outside}) records {}: the chain file was lost or cut",
                    chain.len(),
                    records.len()
                ));
            }
            Some(stored) if stored.hash != recorded.tip => {
                return Err(format!(
                    "the chain's record {place} is not the one its {noun} recorded (its hash differs from the trust tip the {noun} holds for that length): the chain file was replaced or cut and written again"
                ));
            }
            Some(_) => {}
        }
    }
    Ok(())
}

/// Make the witness, empty, if it is not there (`format upgrade`'s: at format 10 it exists from `init` and from the upgrade). Idempotent.
pub(crate) fn ensure_witness_exists(layout: &RepositoryLayout) -> Result<()> {
    ensure_container_exists(layout, &relative(layout)?)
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
    let frame = encode_frame_of::<WitnessSpec>(&encode_witness_body(record))?;
    let relative = relative(layout)?;
    ensure_container_exists(layout, &relative)?;
    append_file_required(layout.repository_mutation_root(), &relative, &frame)
}

/// **Before a writer appends to the chain: complete the witness the chain is one ahead of** (a kill between the previous writer's two appends), so the gap is never two.
/// Refuses, writing nothing, over a witness with an unclean tail (`doctor --repair-tails` cuts it) or one that disagrees with the chain beyond the one-ahead gap.
pub(crate) fn complete_witness_before_append(layout: &RepositoryLayout) -> Result<()> {
    let (witness, present) = replay_witness_present(layout)?;
    if !present {
        return Err(super::container::damaged_chain_error(&absent_detail()));
    }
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

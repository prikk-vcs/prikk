//! **The chain's anchor** (0.63.0 Series 2; RFC 172 §11): a second witness, `.prikk/anchor/trust.container`, **outside `trust/`**, in the witness's own frames (magic `PTRUANC1`, version
//! 1, the same 40-byte body: the chain's length and the trust tip at it), one record per chain length. **Written at format 10 only.** At 9 a file that is there is held too (0.64.0), as a prefix of
//! the chain ([`require_held_anchor_is_a_prefix_of_the_chain`]'s rule: the chain may be any number of records ahead, since nothing at 9 appends to it); at 8 and below no file may hold anything.
//!
//! **Why a second witness.** The chain and its witness live side by side in `.prikk/trust/`. Lose or cut them together (a restore of `trust/` from an older backup, a tool that skips
//! files it does not know, a hand), and the adopted set falls back to the root epoch: a key the chain retired, possibly because it was stolen, is adopted again, and `verify` and
//! `doctor` exit 0. The anchor is the same record kept where those cases do not reach: **an absent anchor at format 10 is a refusal**, not a fallback.
//!
//! **The rule is the witness's** ([`super::witness::check_against`], one function for both files, with the file named in its sentences): every anchor record names a chain record and its
//! tip; the chain is not shorter than the anchor; **the chain is at most one record ahead** (a kill between the appends). Anything else is `PRIKK-TRUST-CHAIN-BROKEN`, and the way out
//! is the sound-copy sequence. **Every writer completes what is behind before it appends** (`container::append_record`): the witness to the chain, then the anchor to the witness, so the
//! chain is never more than one record ahead of the anchor.
//!
//! **What it does not catch**, and says so: all of `.prikk` restored to one older state (a rollback of the whole repository, which no local file can see), and someone rewriting the
//! chain, the witness and the anchor consistently (RFC 172 §3A's self-attesting case: whoever can write `.prikk` writes the root epoch).

use prikk_error::Result;

use super::framed::{FrameSpec, FramedReplay, decode_frames, encode_frame_of};
use super::witness::{WitnessRecord, decode_witness_body, encode_witness_body};
use crate::foundation::fsutil::{
    append_file_required, ensure_directory_required, read_file_if_exists, write_file_atomically,
};
use crate::foundation::layout::{RepositoryFormat, RepositoryLayout};

/// The anchor's frame magic.
pub(crate) const ANCHOR_MAGIC: &[u8; 8] = b"PTRUANC1";
/// The anchor's frame version.
pub(crate) const ANCHOR_VERSION: u16 = 1;
/// An anchor record's body: the chain's length (8 bytes) and the hash of its record at that length (32).
const BODY_LEN: u64 = 8 + 32;

pub(crate) struct AnchorSpec;

impl FrameSpec for AnchorSpec {
    const MAGIC: &'static [u8; 8] = ANCHOR_MAGIC;
    const VERSION: u16 = ANCHOR_VERSION;
    const MAX_BODY: u64 = BODY_LEN;
    const NOUN: &'static str = "trust anchor";
    type Item = WitnessRecord;

    fn decode_body(body: &[u8]) -> Result<WitnessRecord> {
        decode_witness_body(body)
    }
}

/// Everything a whole read of the anchor learned.
pub(crate) type AnchorReplay = FramedReplay<WitnessRecord>;

/// A read of the anchor: its records, and whether the file is there at all (**at format 10 an absent file is not an empty anchor**).
pub(crate) struct AnchorRead {
    pub(crate) replay: AnchorReplay,
    pub(crate) present: bool,
}

fn relative(layout: &RepositoryLayout) -> Result<std::path::PathBuf> {
    layout.repository_relative(&layout.trust_anchor_container_path())
}

/// Read the anchor file as it is, **whatever the format**: `None` where there is none.
pub(crate) fn replay_held_anchor(layout: &RepositoryLayout) -> Result<Option<AnchorReplay>> {
    match read_file_if_exists(layout.repository_mutation_root(), &relative(layout)?)? {
        Some(bytes) => Ok(Some(decode_frames::<AnchorSpec>(&bytes)?)),
        None => Ok(None),
    }
}

/// Read the anchor as format 10 does. **Only a format-10 repository writes one**: below it the result is an empty, present anchor (nothing to judge). At format 10 an absent file is `present: false`.
pub(crate) fn replay_anchor(layout: &RepositoryLayout) -> Result<AnchorRead> {
    if !layout.format().has_trust_anchor() {
        return Ok(AnchorRead {
            replay: AnchorReplay::empty(),
            present: true,
        });
    }
    let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative(layout)?)?
    else {
        return Ok(AnchorRead {
            replay: AnchorReplay::empty(),
            present: false,
        });
    };
    Ok(AnchorRead {
        replay: decode_frames::<AnchorSpec>(&bytes)?,
        present: true,
    })
}

/// **An anchor file already there, held to the chain before `format upgrade` replaces it** (0.63.0 Series 2b, review F1). The upgrade writes the anchor whole from the witness,
/// which would erase what a format-10 repository's anchor had caught (the chain and witness cut back together, then a lost marker, then the way out the marker's own
/// sentence names). **Whatever format the layout stands for** (a lost marker opens as 9, a killed upgrade leaves a 9) the file is read as it is, and: every whole record it holds
/// must name the chain's record at that place with that tip ([`super::witness::check_prefix`], with the anchor's words). **The chain may be any number of records ahead:** a
/// 0.62.0 writer after a killed upgrade appends without the anchor. A record the chain lacks or has another of, or a record of the anchor that does not read, is a refusal
/// (`PRIKK-TRUST-CHAIN-BROKEN`'s sentence and the sound-copy way out), and nothing is written. **A torn tail is not a loss:** it holds no whole record, and the anchor is replaced
/// whole after. No anchor file is no refusal (nothing was caught).
pub(crate) fn require_held_anchor_is_a_prefix_of_the_chain(
    layout: &RepositoryLayout,
) -> Result<()> {
    let Some(held) = replay_held_anchor(layout)? else {
        return Ok(());
    };
    if let Some((offset, message)) = held.first_failure() {
        return Err(super::container::damaged_chain_error(&format!(
            "a record of the chain's anchor at byte offset {offset} does not read: {message}"
        )));
    }
    let chain = super::container::replay_transitions_file(layout)?;
    if let Err(detail) =
        super::witness::check_prefix(&chain.items, &held.items, &super::witness::ANCHOR_WORDS)
    {
        return Err(super::container::damaged_chain_error(&detail));
    }
    Ok(())
}

/// Whether the anchor file is there, **whatever it holds** (`init` at format 10 writes it empty). The lost-marker restore's one question: a repository that holds it was format 10,
/// or an upgrade to 10 was stopped after the anchor's rename.
pub(crate) fn anchor_file_exists(layout: &RepositoryLayout) -> Result<bool> {
    Ok(read_file_if_exists(layout.repository_mutation_root(), &relative(layout)?)?.is_some())
}

/// **A format-9 repository that holds a sound anchor file** (0.63.0; held since 0.64.0): an upgrade to 10 stopped after the anchor's rename leaves this, and so does a marker written back
/// to 9. Every reader holds the chain to it, and nothing at 9 adds to it, so what is appended from here is not covered; `verify` and `doctor` say it and name `format upgrade`.
/// **An anchor the chain does not agree with is not named here:** it is `PRIKK-TRUST-CHAIN-BROKEN`. (The name keeps the published `anchor_not_read` and `PRIKK-DOCTOR-ANCHOR-NOT-READ`.)
pub(crate) fn held_but_not_read(layout: &RepositoryLayout) -> bool {
    layout.format() == RepositoryFormat::V9
        && anchor_file_exists(layout).unwrap_or(true)
        && require_held_anchor_is_a_prefix_of_the_chain(layout).is_ok()
}

/// **A held anchor that is more than one record behind the chain, brought level with it** (0.63.0, the lost-marker restore, which writes format 10, or 11 where the chain holds a move-earlier record, over it): what an upgrade
/// stopped after the anchor's rename leaves once an older writer has appended. Format 10 would call that gap a loss. Written whole from the chain's records, **which hold every
/// record the anchor held** ([`require_held_anchor_is_a_prefix_of_the_chain`], checked again here). An anchor within one record of the chain is left as it is, its torn tail
/// included: `doctor --repair-tails` cuts that at format 10. The caller holds the writers' locks and has derived the trust set from the chain.
///
/// **What it wrote is returned** (0.64.0): the number of whole records the anchor held and the number it holds now, or `None` where it wrote nothing.
pub(crate) fn level_a_far_behind_anchor(
    layout: &RepositoryLayout,
) -> Result<Option<(usize, usize)>> {
    require_held_anchor_is_a_prefix_of_the_chain(layout)?;
    let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative(layout)?)?
    else {
        return Ok(None);
    };
    let held = decode_frames::<AnchorSpec>(&bytes)?.items.len();
    let chain = super::container::replay_transitions_file(layout)?;
    if chain.items.len() <= held + 1 {
        return Ok(None);
    }
    write_anchor_whole(layout, &super::witness::witness_for(&chain.items))?;
    Ok(Some((held, chain.items.len())))
}

/// The anchor's own tail and damage, as `verify`'s tails row reports them (as the witness's: `(trailing partial bytes, where they begin, the first damaged frame's message)`).
pub(crate) fn tail_status(layout: &RepositoryLayout) -> (usize, usize, Option<String>) {
    match replay_anchor(layout) {
        Ok(read) => (
            read.replay.trailing_partial_bytes,
            read.replay.tail_offset,
            read.replay.first_failure().map(|(offset, message)| {
                format!("a record at byte offset {offset} does not read: {message}")
            }),
        ),
        Err(error) => (0, 0, Some(error.to_string())),
    }
}

/// Append one anchor record. **Exactly one durable write.** The caller holds the writer's locks. The file must exist (`init` and `format upgrade` create it): an absent anchor is
/// refused before any writer gets here (`complete_anchor_before_append`), and this does not create one.
pub(crate) fn append_anchor(layout: &RepositoryLayout, record: &WitnessRecord) -> Result<()> {
    let frame = encode_frame_of::<AnchorSpec>(&encode_witness_body(record))?;
    append_file_required(
        layout.repository_mutation_root(),
        &relative(layout)?,
        &frame,
    )
}

/// The refusal for an anchor that is not there: **at format 10 it is a loss, never an empty anchor.**
pub(crate) fn absent_detail() -> String {
    "the chain's anchor (`.prikk/anchor/trust.container`, outside `.prikk/trust/`) is absent: it was deleted, a tool that skips the files it does not know dropped it, or `.prikk/trust/` was restored from a copy that has none"
        .to_string()
}

/// **Before a writer appends to the chain at format 10: complete the anchor the chain is one ahead of** (a kill between the previous writer's appends), after
/// `complete_witness_before_append` has completed the witness, so the anchor's record is the witness's. Refuses, writing nothing, over an absent anchor, one with an unclean tail
/// (`doctor --repair-tails` cuts it) or one that disagrees with the chain beyond the one-ahead gap. **Below format 10 it does nothing.**
pub(crate) fn complete_anchor_before_append(layout: &RepositoryLayout) -> Result<()> {
    if !layout.format().has_trust_anchor() {
        return Ok(());
    }
    let read = replay_anchor(layout)?;
    if !read.present {
        return Err(super::container::damaged_chain_error(&absent_detail()));
    }
    crate::foundation::tail_guard::require_no_unclean_tail(
        "the trust anchor",
        read.replay.trailing_partial_bytes,
        read.replay.tail_offset,
        "run `prikk doctor --repair-tails`, which truncates it (nothing was applied)",
    )?;
    let chain = super::container::replay_transitions(layout)?;
    let held: Vec<WitnessRecord> = read.replay.items;
    if let Err(detail) =
        super::witness::check_against(&chain.items, &held, &super::witness::ANCHOR_WORDS)
    {
        return Err(super::container::damaged_chain_error(&detail));
    }
    // The record comes from the witness, which `complete_witness_before_append` has just made level with the chain; the check above held the anchor to at most one behind.
    if chain.items.len() == held.len() + 1 {
        let witness = super::witness::replay_witness(layout)?;
        if let Some(next) = witness.items.get(held.len()) {
            append_anchor(layout, next)?;
        }
    }
    Ok(())
}

/// **The anchor, written whole from the witness's records** (`format upgrade`, 0.63.0 Series 2 A2/A4): a temporary file and a rename in `.prikk/anchor/`, which it makes if it is
/// not there. **It replaces any anchor already there**: a format-9 repository may hold one from a killed upgrade, after which 0.62.0 may have appended to the chain. A kill
/// leaves the old file or the new, never a part of one.
pub(crate) fn write_anchor_whole(
    layout: &RepositoryLayout,
    records: &[WitnessRecord],
) -> Result<()> {
    let mut bytes = Vec::new();
    for record in records {
        bytes.extend_from_slice(&encode_frame_of::<AnchorSpec>(&encode_witness_body(
            record,
        ))?);
    }
    let relative = relative(layout)?;
    let directory = layout.repository_relative(&layout.trust_anchor_dir())?;
    ensure_directory_required(layout.repository_mutation_root(), &directory)?;
    write_file_atomically(layout.repository_mutation_root(), &relative, &bytes)
}

#[cfg(test)]
#[path = "anchor/tests.rs"]
mod tests;

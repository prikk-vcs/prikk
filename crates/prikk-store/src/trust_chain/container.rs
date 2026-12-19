//! `trust/transitions.container`: the framed, append-only file of [`TransitionRecord`]s (RFC 172 §3A).
//!
//! **Framed and read exactly as the trust-key container is** (`trust_index.rs`): the magic, the version, the body length, the SHA-256 checksum over all
//! three and the body; an interrupted append is a trailing partial frame (a prefix of one frame, with no sound frame after it), a damaged frame is isolated and
//! the reader goes on (RFC 164 Rule A), and a claim no record of this format can make (a body over [`MAX_BODY_LEN`]) or a complete frame whose checksum or body
//! fails is never a torn tail. **It never compacts**: the chain is the evidence, so no later record may replace an earlier one.
//!
//! **Created on its first append, never at `init` or at `format upgrade`** (upgrade writes the marker only, RFC 172 §6): an absent file reads as an empty chain,
//! as `author-keys.container` does for a repository older than it.

use std::path::Path;

use prikk_error::{PrikkError, Result};

use super::framed::{FrameSpec, FramedReplay, decode_frames, encode_frame_of};
use super::{
    MAX_BODY_LEN, TRANSITION_MAGIC, TRANSITION_VERSION, TransitionRecord, TrustHash,
    decode_record_body, encode_record_body, record_hash_of_body,
};
use crate::foundation::fsutil::{
    append_file_required, create_new_file_required, read_file_if_exists,
};
use crate::foundation::layout::RepositoryLayout;

/// A record as the container holds it: decoded, with the hash of its body as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredTransition {
    pub(crate) record: TransitionRecord,
    pub(crate) hash: TrustHash,
}

/// The chain container's frames (`framed.rs` reads them, as it reads the witness's).
pub(crate) struct TransitionSpec;

impl FrameSpec for TransitionSpec {
    const MAGIC: &'static [u8; 8] = TRANSITION_MAGIC;
    const VERSION: u16 = TRANSITION_VERSION;
    const MAX_BODY: u64 = MAX_BODY_LEN;
    const NOUN: &'static str = "trust transition";
    type Item = StoredTransition;

    fn decode_body(body: &[u8]) -> Result<StoredTransition> {
        Ok(StoredTransition {
            record: decode_record_body(body)?,
            hash: record_hash_of_body(body),
        })
    }
}

/// Everything a whole read of the container learned.
pub(crate) type ChainReplay = FramedReplay<StoredTransition>;

/// The frame bytes of `record`.
pub(crate) fn encode_frame(record: &TransitionRecord) -> Result<Vec<u8>> {
    encode_frame_of::<TransitionSpec>(&encode_record_body(record)?)
}

/// Isolate-and-continue reading, as every other container's decode loop here.
pub(crate) fn decode_chain_records(bytes: &[u8]) -> Result<ChainReplay> {
    decode_frames::<TransitionSpec>(bytes)
}

fn relative(layout: &RepositoryLayout) -> Result<std::path::PathBuf> {
    layout.repository_relative(&layout.trust_transitions_container_path())
}

/// Read the whole container; an absent file is an empty chain. **Only a format-9 repository has a chain**: in a format-6, 7 or 8 repository the container is never
/// read (a file planted there is not a chain).
pub(crate) fn replay_transitions(layout: &RepositoryLayout) -> Result<ChainReplay> {
    if !layout.format().has_trust_chain() {
        return Ok(ChainReplay::empty());
    }
    replay_transitions_file(layout)
}

/// The chain file as it is, **whatever format the layout stands for** (a lost marker included): what `format upgrade` reads to hold an anchor
/// already there to the chain before it writes anything. An absent file is an empty chain.
pub(crate) fn replay_transitions_file(layout: &RepositoryLayout) -> Result<ChainReplay> {
    let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative(layout)?)?
    else {
        return Ok(ChainReplay::empty());
    };
    decode_chain_records(&bytes)
}

/// The container's own tail and damage, as `verify`'s tails row reports them (0.61.0): `(trailing partial bytes, where they begin, the first damaged frame's message)`.
/// A read that fails is reported as damage, as every other row does.
pub(crate) fn tail_status(layout: &RepositoryLayout) -> (usize, usize, Option<String>) {
    match replay_transitions(layout) {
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

fn ensure_container_exists(layout: &RepositoryLayout, relative: &Path) -> Result<()> {
    if read_file_if_exists(layout.repository_mutation_root(), relative)?.is_some() {
        return Ok(());
    }
    match create_new_file_required(layout.repository_mutation_root(), relative, &[]) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(err) => Err(err.into()),
    }
}

/// Append one record: **the one durable write of a transition**, followed by **the witness's append of the chain's new length and trust tip** (`witness.rs`) and, at format 10,
/// **the anchor's** (`anchor.rs`), in that order. The caller holds the writer's locks and has checked that the container has no unclean tail and that the record links to the
/// chain's last record.
///
/// **Three appends, and a kill between them leaves the chain one record ahead of its witness or its anchor**, which the derivation accepts; **the next writer completes what is
/// behind first** (`complete_witness_before_append`, then `complete_anchor_before_append`, the anchor's record taken from the witness), so the gap is never two. A witness or an
/// anchor with an unclean tail, or one that is absent at format 10, refuses here, writing nothing. **Below format 10 the anchor is neither completed nor written.**
pub(crate) fn append_record(layout: &RepositoryLayout, record: &TransitionRecord) -> Result<()> {
    super::witness::complete_witness_before_append(layout)?;
    super::anchor::complete_anchor_before_append(layout)?;
    let body = encode_record_body(record)?;
    let tip = record_hash_of_body(&body);
    let frame = encode_frame_of::<TransitionSpec>(&body)?;
    let relative = relative(layout)?;
    ensure_container_exists(layout, &relative)?;
    append_file_required(layout.repository_mutation_root(), &relative, &frame)?;
    #[cfg(feature = "test-support")]
    crate::foundation::test_hooks::pause_for_test("PRIKK_TEST_PAUSE_AFTER_CHAIN_APPEND");
    let recorded = super::witness::WitnessRecord {
        len: record.seq,
        tip,
    };
    super::witness::append_witness(layout, &recorded)?;
    if layout.format().has_trust_anchor() {
        super::anchor::append_anchor(layout, &recorded)?;
    }
    Ok(())
}

/// The message a writer refuses with over an unusable chain container (shared by every call site, so the way out is said once).
pub(crate) fn damaged_chain_error(detail: &str) -> PrikkError {
    PrikkError::Integrity(format!(
        "the trust chain is damaged ({detail}); no writer trusts a damaged chain, and nothing repairs one automatically (that would change what is trusted). The way out is the sound-copy sequence: start from a copy of this repository's own `.prikk/` taken before the damage, run `prikk verify` on that copy, and re-apply the trust changes made since (`prikk trust maintainer add --key-id <id> --public-key <hex>` and `prikk trust maintainer remove --key-id <id>`)"
    ))
}

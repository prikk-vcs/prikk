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

use super::{
    MAX_BODY_LEN, TRANSITION_MAGIC, TRANSITION_VERSION, TransitionRecord, TrustHash,
    decode_record_body, encode_record_body, record_hash_of_body,
};
use crate::foundation::byte_cursor::ByteCursor;
use crate::foundation::file_codec::push_u16;
use crate::foundation::frame_resync::{
    ScanBudget, complete_by_checksum, partial_before_sound_frame_message, require_progress,
    resync_to_next_magic, sound_frame_after_partial, tallied_sha256,
};
use crate::foundation::fsutil::{
    append_file_required, create_new_file_required, len_to_u64, read_file_if_exists,
};
use crate::foundation::layout::RepositoryLayout;

const HEADER_LEN: usize = 8 + 2 + 8 + 32;

/// A record as the container holds it: decoded, with the hash of its body as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredTransition {
    pub(crate) record: TransitionRecord,
    pub(crate) hash: TrustHash,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TransitionFrameStatus {
    Evaluated,
    Failed { message: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TransitionFrameOutcome {
    pub(crate) offset: usize,
    pub(crate) status: TransitionFrameStatus,
}

/// Everything a whole read of the container learned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChainReplay {
    pub(crate) transitions: Vec<StoredTransition>,
    pub(crate) trailing_partial_bytes: usize,
    /// Where the trailing partial frame begins; meaningful when `trailing_partial_bytes != 0`.
    pub(crate) tail_offset: usize,
    pub(crate) record_outcomes: Vec<TransitionFrameOutcome>,
}

impl ChainReplay {
    pub(crate) fn empty() -> Self {
        Self {
            transitions: Vec::new(),
            trailing_partial_bytes: 0,
            tail_offset: 0,
            record_outcomes: Vec::new(),
        }
    }

    /// Whether any frame failed to decode (a damaged record inside the chain).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn has_item_failure(&self) -> bool {
        self.record_outcomes
            .iter()
            .any(|outcome| matches!(outcome.status, TransitionFrameStatus::Failed { .. }))
    }

    /// The first damaged frame's message and offset.
    #[must_use]
    pub(crate) fn first_failure(&self) -> Option<(usize, &str)> {
        self.record_outcomes
            .iter()
            .find_map(|outcome| match &outcome.status {
                TransitionFrameStatus::Failed { message } => {
                    Some((outcome.offset, message.as_str()))
                }
                TransitionFrameStatus::Evaluated => None,
            })
    }
}

fn checksum(body_len: u64, body: &[u8]) -> [u8; 32] {
    let mut preimage = Vec::with_capacity(8 + 2 + 8 + body.len());
    preimage.extend_from_slice(TRANSITION_MAGIC);
    preimage.extend_from_slice(&TRANSITION_VERSION.to_be_bytes());
    preimage.extend_from_slice(&body_len.to_be_bytes());
    preimage.extend_from_slice(body);
    tallied_sha256(&preimage)
}

/// The frame bytes of `record`.
pub(crate) fn encode_frame(record: &TransitionRecord) -> Result<Vec<u8>> {
    let body = encode_record_body(record)?;
    let body_len = len_to_u64(body.len())?;
    let mut out = Vec::with_capacity(HEADER_LEN + body.len());
    out.extend_from_slice(TRANSITION_MAGIC);
    push_u16(&mut out, TRANSITION_VERSION);
    out.extend_from_slice(&body_len.to_be_bytes());
    out.extend_from_slice(&checksum(body_len, &body));
    out.extend_from_slice(&body);
    Ok(out)
}

enum Attempt {
    Record {
        stored: Box<StoredTransition>,
        next_offset: usize,
    },
    TrailingPartial {
        remaining: usize,
    },
    Invalid {
        message: String,
        /// A claim this format's records can never make, or a complete frame whose checksum or body fails: never the remnant of an interrupted append.
        never_a_tail: bool,
    },
}

fn parse_frame_at(bytes: &[u8], offset: usize, budget: &mut ScanBudget) -> Attempt {
    let remaining = bytes.len().saturating_sub(offset);
    if remaining < HEADER_LEN {
        return Attempt::TrailingPartial { remaining };
    }
    let header_end = offset + HEADER_LEN;
    let Some(header) = bytes.get(offset..header_end) else {
        return Attempt::TrailingPartial { remaining };
    };
    let mut cursor = ByteCursor::new(header);
    let parsed = (|| -> Result<_> {
        Ok((
            cursor.read_array::<8>()?,
            cursor.read_u16()?,
            cursor.read_u64()?,
            cursor.read_array::<32>()?,
        ))
    })();
    let Ok((magic, version, body_len, expected_checksum)) = parsed else {
        return Attempt::Invalid {
            message: "a trust transition frame header does not read".to_string(),
            never_a_tail: false,
        };
    };
    let complete_checksum_verifies = |budget: &mut ScanBudget| {
        complete_by_checksum(bytes, offset, HEADER_LEN, budget, checksum).is_some()
    };
    if &magic != TRANSITION_MAGIC {
        // RFC 164 §9.2: a corrupted magic alone does not rule out a complete record: the checksum decides.
        let never_a_tail = complete_checksum_verifies(budget);
        return Attempt::Invalid {
            message: if never_a_tail {
                "invalid trust transition magic, but a complete record's own checksum verifies"
                    .to_string()
            } else {
                "invalid trust transition magic".to_string()
            },
            never_a_tail,
        };
    }
    if version != TRANSITION_VERSION {
        let never_a_tail = complete_checksum_verifies(budget);
        return Attempt::Invalid {
            message: format!("unsupported trust transition version {version}"),
            never_a_tail,
        };
    }
    // RFC 160 F3: a header that claims more than any record of this format can hold is not a prefix of one.
    if body_len > MAX_BODY_LEN {
        return Attempt::Invalid {
            message: format!(
                "trust transition at byte offset {offset} claims a body of {body_len} bytes, more than the {MAX_BODY_LEN} a record of this format can hold"
            ),
            never_a_tail: true,
        };
    }
    let Ok(body_len_usize) = usize::try_from(body_len) else {
        return Attempt::Invalid {
            message: "trust transition body length does not fit usize".to_string(),
            never_a_tail: true,
        };
    };
    let Some(body_end) = header_end.checked_add(body_len_usize) else {
        return Attempt::Invalid {
            message: "trust transition body end overflow".to_string(),
            never_a_tail: true,
        };
    };
    let Some(body) = bytes.get(header_end..body_end) else {
        // A corrupted length can claim a body past the end of the file: before conceding a torn tail, see whether the checksum verifies against the length to the end.
        if complete_checksum_verifies(budget) {
            return Attempt::Invalid {
                message: "trust transition length claims more bytes than remain, but a complete record's own checksum verifies against the length to the end of the file".to_string(),
                never_a_tail: true,
            };
        }
        return Attempt::TrailingPartial { remaining };
    };
    budget.charge((body.len() + HEADER_LEN) as u64);
    if checksum(body_len, body) != expected_checksum {
        return Attempt::Invalid {
            message: format!("trust transition checksum mismatch at byte offset {offset}"),
            never_a_tail: true,
        };
    }
    match decode_record_body(body) {
        Ok(record) => Attempt::Record {
            stored: Box::new(StoredTransition {
                record,
                hash: record_hash_of_body(body),
            }),
            next_offset: body_end,
        },
        // The checksum vouched for these exact bytes: a record that still fails to decode is a complete record with an unsound body.
        Err(error) => Attempt::Invalid {
            message: error.to_string(),
            never_a_tail: true,
        },
    }
}

fn is_sound_frame(bytes: &[u8], candidate: usize) -> bool {
    matches!(
        parse_frame_at(bytes, candidate, &mut ScanBudget::for_input(bytes.len())),
        Attempt::Record { .. }
    )
}

/// Isolate-and-continue reading, as every other container's decode loop here.
pub(crate) fn decode_chain_records(bytes: &[u8]) -> Result<ChainReplay> {
    let mut replay = ChainReplay::empty();
    let mut offset = 0_usize;
    let mut budget = ScanBudget::for_input(bytes.len());
    loop {
        match parse_frame_at(bytes, offset, &mut budget) {
            Attempt::Record {
                stored,
                next_offset,
            } => {
                replay.record_outcomes.push(TransitionFrameOutcome {
                    offset,
                    status: TransitionFrameStatus::Evaluated,
                });
                replay.transitions.push(*stored);
                offset = require_progress("trust transition", offset, next_offset)?;
            }
            Attempt::TrailingPartial { remaining } => {
                // RFC 160 F3: a torn tail is a prefix of ONE frame; a sound frame in the remainder makes this damage.
                let Some(next) = sound_frame_after_partial(
                    bytes,
                    offset,
                    TRANSITION_MAGIC.as_slice(),
                    |candidate| is_sound_frame(bytes, candidate),
                ) else {
                    replay.trailing_partial_bytes = remaining;
                    replay.tail_offset = offset;
                    return Ok(replay);
                };
                replay.record_outcomes.push(TransitionFrameOutcome {
                    offset,
                    status: TransitionFrameStatus::Failed {
                        message: partial_before_sound_frame_message(offset, next),
                    },
                });
                offset = require_progress("trust transition", offset, next)?;
            }
            Attempt::Invalid {
                message,
                never_a_tail,
            } => {
                // RFC 164 Rule A: an invalid frame is damage only if a sound frame follows it; otherwise it and everything after it is a tail.
                let sound_after = (!never_a_tail)
                    .then(|| {
                        sound_frame_after_partial(
                            bytes,
                            offset,
                            TRANSITION_MAGIC.as_slice(),
                            |candidate| is_sound_frame(bytes, candidate),
                        )
                    })
                    .flatten();
                if sound_after.is_none() && !never_a_tail {
                    replay.trailing_partial_bytes = bytes.len().saturating_sub(offset);
                    replay.tail_offset = offset;
                    return Ok(replay);
                }
                replay.record_outcomes.push(TransitionFrameOutcome {
                    offset,
                    status: TransitionFrameStatus::Failed { message },
                });
                let resumed = sound_after
                    .or_else(|| resync_to_next_magic(bytes, offset + 1, TRANSITION_MAGIC));
                let Some(next) = resumed else {
                    replay.trailing_partial_bytes = 0;
                    replay.tail_offset = bytes.len();
                    return Ok(replay);
                };
                offset = require_progress("trust transition", offset, next)?;
            }
        }
    }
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

/// Append one record: **the one durable write of a transition.** The caller holds the writer's locks and has checked that the container has no unclean tail and that
/// the record links to the chain's last record.
pub(crate) fn append_record(layout: &RepositoryLayout, record: &TransitionRecord) -> Result<()> {
    let frame = encode_frame(record)?;
    let relative = relative(layout)?;
    ensure_container_exists(layout, &relative)?;
    append_file_required(layout.repository_mutation_root(), &relative, &frame)
}

/// The message a writer refuses with over an unusable chain container (shared by every call site, so the way out is said once).
pub(crate) fn damaged_chain_error(detail: &str) -> PrikkError {
    PrikkError::Integrity(format!(
        "the trust chain is damaged ({detail}); no writer trusts a damaged chain, and nothing repairs one automatically (that would change what is trusted). The way out is the sound-copy sequence: start from a copy of this repository's own `.prikk/` taken before the damage, run `prikk verify` on that copy, and re-apply the trust changes made since (`prikk trust maintainer add` and `remove`)"
    ))
}

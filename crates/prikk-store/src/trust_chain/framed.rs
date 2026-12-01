//! **The one framed, append-only file codec of the trust chain's two files** (0.61.0 release prep P6): `trust/transitions.container` (the chain) and the chain's witness
//! (`trust/witness.container`, `witness.rs`) are read, torn and damaged **by the same code**, so a rule about tails and damaged frames cannot hold for one and drift for the other.
//!
//! **Framed and read exactly as the trust-key container is** (`trust_index.rs`): the magic, the version, the body length, the SHA-256 checksum over all three and the body;
//! an interrupted append is a trailing partial frame (a prefix of one frame, with no sound frame after it), a damaged frame is isolated and the reader goes on (RFC 164
//! Rule A), and a claim no record of the format can make (a body over [`FrameSpec::MAX_BODY`]) or a complete frame whose checksum or body fails is never a torn tail.
//! What differs between the two files is a [`FrameSpec`]: the magic, the version, the largest body, the noun the messages use, and how a body decodes.

use prikk_error::Result;

use crate::foundation::byte_cursor::ByteCursor;
use crate::foundation::file_codec::push_u16;
use crate::foundation::frame_resync::{
    ScanBudget, complete_by_checksum, partial_before_sound_frame_message, require_progress,
    resync_to_next_magic, sound_frame_after_partial, tallied_sha256,
};
use crate::foundation::fsutil::len_to_u64;

pub(super) const HEADER_LEN: usize = 8 + 2 + 8 + 32;

/// What one kind of framed file is.
pub(crate) trait FrameSpec {
    /// The frame's magic.
    const MAGIC: &'static [u8; 8];
    /// The frame's version.
    const VERSION: u16;
    /// The largest body a record of this format can hold (a header that claims more is not the prefix of one).
    const MAX_BODY: u64;
    /// What the messages call a frame (`trust transition`).
    const NOUN: &'static str;
    /// A decoded frame.
    type Item;
    /// Decode a frame's body, which the checksum has vouched for.
    ///
    /// # Errors
    /// A body that is not one of this format's.
    fn decode_body(body: &[u8]) -> Result<Self::Item>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FrameStatus {
    Evaluated,
    Failed { message: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FrameOutcome {
    pub(crate) offset: usize,
    pub(crate) status: FrameStatus,
}

/// Everything a whole read of a framed file learned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FramedReplay<T> {
    pub(crate) items: Vec<T>,
    pub(crate) trailing_partial_bytes: usize,
    /// Where the trailing partial frame begins; meaningful when `trailing_partial_bytes != 0`.
    pub(crate) tail_offset: usize,
    pub(crate) record_outcomes: Vec<FrameOutcome>,
}

impl<T> FramedReplay<T> {
    pub(crate) fn empty() -> Self {
        Self {
            items: Vec::new(),
            trailing_partial_bytes: 0,
            tail_offset: 0,
            record_outcomes: Vec::new(),
        }
    }

    /// Whether any frame failed to decode (a damaged record inside the file).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn has_item_failure(&self) -> bool {
        self.record_outcomes
            .iter()
            .any(|outcome| matches!(outcome.status, FrameStatus::Failed { .. }))
    }

    /// The first damaged frame's message and offset.
    #[must_use]
    pub(crate) fn first_failure(&self) -> Option<(usize, &str)> {
        self.record_outcomes
            .iter()
            .find_map(|outcome| match &outcome.status {
                FrameStatus::Failed { message } => Some((outcome.offset, message.as_str())),
                FrameStatus::Evaluated => None,
            })
    }
}

fn checksum<S: FrameSpec>(body_len: u64, body: &[u8]) -> [u8; 32] {
    let mut preimage = Vec::with_capacity(8 + 2 + 8 + body.len());
    preimage.extend_from_slice(S::MAGIC);
    preimage.extend_from_slice(&S::VERSION.to_be_bytes());
    preimage.extend_from_slice(&body_len.to_be_bytes());
    preimage.extend_from_slice(body);
    tallied_sha256(&preimage)
}

/// The frame bytes of a body.
///
/// # Errors
/// A body whose length does not fit a `u64`.
pub(crate) fn encode_frame_of<S: FrameSpec>(body: &[u8]) -> Result<Vec<u8>> {
    let body_len = len_to_u64(body.len())?;
    let mut out = Vec::with_capacity(HEADER_LEN + body.len());
    out.extend_from_slice(S::MAGIC);
    push_u16(&mut out, S::VERSION);
    out.extend_from_slice(&body_len.to_be_bytes());
    out.extend_from_slice(&checksum::<S>(body_len, body));
    out.extend_from_slice(body);
    Ok(out)
}

enum Attempt<T> {
    Record {
        item: Box<T>,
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

fn parse_frame_at<S: FrameSpec>(
    bytes: &[u8],
    offset: usize,
    budget: &mut ScanBudget,
) -> Attempt<S::Item> {
    let noun = S::NOUN;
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
            message: format!("a {noun} frame header does not read"),
            never_a_tail: false,
        };
    };
    let complete_checksum_verifies = |budget: &mut ScanBudget| {
        complete_by_checksum(bytes, offset, HEADER_LEN, budget, checksum::<S>).is_some()
    };
    if &magic != S::MAGIC {
        // RFC 164 §9.2: a corrupted magic alone does not rule out a complete record: the checksum decides.
        let never_a_tail = complete_checksum_verifies(budget);
        return Attempt::Invalid {
            message: if never_a_tail {
                format!("invalid {noun} magic, but a complete record's own checksum verifies")
            } else {
                format!("invalid {noun} magic")
            },
            never_a_tail,
        };
    }
    if version != S::VERSION {
        let never_a_tail = complete_checksum_verifies(budget);
        return Attempt::Invalid {
            message: format!("unsupported {noun} version {version}"),
            never_a_tail,
        };
    }
    // RFC 160 F3: a header that claims more than any record of this format can hold is not a prefix of one.
    if body_len > S::MAX_BODY {
        return Attempt::Invalid {
            message: format!(
                "{noun} at byte offset {offset} claims a body of {body_len} bytes, more than the {} a record of this format can hold",
                S::MAX_BODY
            ),
            never_a_tail: true,
        };
    }
    let Ok(body_len_usize) = usize::try_from(body_len) else {
        return Attempt::Invalid {
            message: format!("{noun} body length does not fit usize"),
            never_a_tail: true,
        };
    };
    let Some(body_end) = header_end.checked_add(body_len_usize) else {
        return Attempt::Invalid {
            message: format!("{noun} body end overflow"),
            never_a_tail: true,
        };
    };
    let Some(body) = bytes.get(header_end..body_end) else {
        // A corrupted length can claim a body past the end of the file: before conceding a torn tail, see whether the checksum verifies against the length to the end.
        if complete_checksum_verifies(budget) {
            return Attempt::Invalid {
                message: format!(
                    "{noun} length claims more bytes than remain, but a complete record's own checksum verifies against the length to the end of the file"
                ),
                never_a_tail: true,
            };
        }
        return Attempt::TrailingPartial { remaining };
    };
    budget.charge((body.len() + HEADER_LEN) as u64);
    if checksum::<S>(body_len, body) != expected_checksum {
        return Attempt::Invalid {
            message: format!("{noun} checksum mismatch at byte offset {offset}"),
            never_a_tail: true,
        };
    }
    match S::decode_body(body) {
        Ok(item) => Attempt::Record {
            item: Box::new(item),
            next_offset: body_end,
        },
        // The checksum vouched for these exact bytes: a record that still fails to decode is a complete record with an unsound body.
        Err(error) => Attempt::Invalid {
            message: error.to_string(),
            never_a_tail: true,
        },
    }
}

fn is_sound_frame<S: FrameSpec>(bytes: &[u8], candidate: usize) -> bool {
    matches!(
        parse_frame_at::<S>(bytes, candidate, &mut ScanBudget::for_input(bytes.len())),
        Attempt::Record { .. }
    )
}

/// Isolate-and-continue reading, as every other container's decode loop here.
///
/// # Errors
/// A decode loop that stops advancing (never, by construction: `require_progress`).
pub(crate) fn decode_frames<S: FrameSpec>(bytes: &[u8]) -> Result<FramedReplay<S::Item>> {
    let noun = S::NOUN;
    let mut replay = FramedReplay::empty();
    let mut offset = 0_usize;
    let mut budget = ScanBudget::for_input(bytes.len());
    loop {
        match parse_frame_at::<S>(bytes, offset, &mut budget) {
            Attempt::Record { item, next_offset } => {
                replay.record_outcomes.push(FrameOutcome {
                    offset,
                    status: FrameStatus::Evaluated,
                });
                replay.items.push(*item);
                offset = require_progress(noun, offset, next_offset)?;
            }
            Attempt::TrailingPartial { remaining } => {
                // RFC 160 F3: a torn tail is a prefix of ONE frame; a sound frame in the remainder makes this damage.
                let Some(next) =
                    sound_frame_after_partial(bytes, offset, S::MAGIC.as_slice(), |candidate| {
                        is_sound_frame::<S>(bytes, candidate)
                    })
                else {
                    replay.trailing_partial_bytes = remaining;
                    replay.tail_offset = offset;
                    return Ok(replay);
                };
                replay.record_outcomes.push(FrameOutcome {
                    offset,
                    status: FrameStatus::Failed {
                        message: partial_before_sound_frame_message(offset, next),
                    },
                });
                offset = require_progress(noun, offset, next)?;
            }
            Attempt::Invalid {
                message,
                never_a_tail,
            } => {
                // RFC 164 Rule A: an invalid frame is damage only if a sound frame follows it; otherwise it and everything after it is a tail.
                let sound_after = (!never_a_tail)
                    .then(|| {
                        sound_frame_after_partial(bytes, offset, S::MAGIC.as_slice(), |candidate| {
                            is_sound_frame::<S>(bytes, candidate)
                        })
                    })
                    .flatten();
                if sound_after.is_none() && !never_a_tail {
                    replay.trailing_partial_bytes = bytes.len().saturating_sub(offset);
                    replay.tail_offset = offset;
                    return Ok(replay);
                }
                replay.record_outcomes.push(FrameOutcome {
                    offset,
                    status: FrameStatus::Failed { message },
                });
                let resumed =
                    sound_after.or_else(|| resync_to_next_magic(bytes, offset + 1, S::MAGIC));
                let Some(next) = resumed else {
                    replay.trailing_partial_bytes = 0;
                    replay.tail_offset = bytes.len();
                    return Ok(replay);
                };
                offset = require_progress(noun, offset, next)?;
            }
        }
    }
}

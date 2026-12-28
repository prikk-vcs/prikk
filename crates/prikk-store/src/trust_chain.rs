//! The trust chain: every change to a repository's adopted keys, recorded as one append (RFC 172 §3A; 0.61.0 Series 2).
//!
//! **A format-9 repository's `trust/transitions.container`** holds records `{ seq, previous_record_hash, action, signed_by, signature, statement }`. The
//! one-step verbs (`trust maintainer add`, `remove`, and in Series 3 `retire` and `rotate`) write **unsigned** records and never read a seed; a signed
//! record is written only by `trust apply` (Series 4), from a statement a maintainer signed beforehand. **The encoding is defined whole now**
//! (`Retire`, `Rotate`, the signature and the statement included) so that Series 3 and 4 add verbs and no format step.
//!
//! # The encoding (version 1)
//!
//! A frame in the container is the same frame every append-only container here uses: the 8-byte magic [`TRANSITION_MAGIC`], the `u16` version `1`, the
//! `u64` body length, the SHA-256 checksum (over magic, version, length and body), then the body. **The body, every integer big-endian:**
//!
//! | field | bytes |
//! |---|---|
//! | `seq` | `u64`, `1` for the first record, then `+1` |
//! | `previous_record_hash` | 32 bytes: the hash of the record before it, or, for the first record, the hash of the root epoch |
//! | `action` | a `u8` tag, then its fields (below) |
//! | `signed` | a `u8`: `0` (unsigned) or `1`; any other value is damage |
//! | *if signed:* `signed_by` | `u16` length, then the key id's bytes |
//! | *if signed:* `trust_tip`, `in_history` | 32 bytes each: the statement |
//! | *if signed:* `signature` | 64 bytes |
//!
//! **Actions:** `1` `Add { key_id, public_key }` (`u16`-prefixed id, 32 bytes); `2` `Remove { key_id }`; `3` `Retire { key_id, point, reason }`; `4`
//! `Rotate { from, to, public_key, point }`; `5` `MovePointEarlier { key_id, point }` (format 11); `6` `RetireAuthor { key_id, public_key, point, reason }` (format 12; an AUTHOR key, never signed). **A retire's `reason`** follows its point: a `u8` `0` (none) or `1`, and, if `1`, a `u16`-prefixed UTF-8 string of
//! 1 to [`MAX_REASON_BYTES`] bytes with no control character (a writer refuses one, a decoder calls it damage); it is inside the action's bytes, so a
//! signature covers it. **A point** (RFC 172 §3C's snapshot of ref tips) is a `u32` count, then per ref a `u16`-prefixed ref name, the 32-byte
//! tip block, a `u8` `0` or `1`, and, if `1`, the 32-byte tip ref-state (`--at <ref>=<block>` names a block and no ref-state).
//!
//! **The three signing fields travel together.** A record is signed (`signed_by`, the statement and the signature) or it is not; the type
//! ([`Signing`]) makes the half-signed record unrepresentable and the decoder refuses one.
//!
//! # The hashes
//!
//! **SHA-256 throughout.** *Domain separation* by a context string that ends in a NUL byte.
//!
//! * **The record hash** is `SHA-256("prikk.trust.transition.record.v1\0" ‖ body)`, over **the whole body as stored** (the signature included).
//! * **The root epoch's hash** is `SHA-256("prikk.trust.root-epoch.v1\0" ‖ count ‖ (key id ‖ public key)…)` over the adopted keys the policy held when the chain began,
//!   in adoption order (`count` a `u32`, the id `u16`-prefixed, the key 32 bytes). **A repository with no chain has no record: its trust tip is this hash**, so
//!   every repository has one.
//! * **The trust tip** is the hash of the last record, or the root epoch's hash while there is none.
//! * **What a signature covers** is `"prikk.trust.transition.signature.v1\0" ‖ previous_record_hash ‖ action ‖ signed_by ‖ trust_tip ‖ in_history`, the bytes of the
//!   record's own encoding in that order. **`seq` is not covered, on purpose:** the maintainer who signs a statement opens no repository and cannot know the
//!   sequence number the record will take (RFC 172 §3B), while `previous_record_hash` (which a statement's `trust_tip` must equal) and the hash chain fix
//!   the record's position, and a record whose `seq` is not its position does not link.
//!
//! # Strict decoding
//!
//! An unknown action tag, a flag that is not `0` or `1`, a length that runs past the body, a point larger than [`MAX_POINT_REFS`] and **trailing bytes after the
//! last field** are damage, never skipped. A frame that decodes is not thereby a link in a chain: [`crate::trust_chain::derive`] checks `seq`, the
//! hashes and the signatures.

use prikk_crypto::{ED25519_KEY_LEN, ED25519_SIGNATURE_LEN};
use prikk_error::{PrikkError, Result};
use prikk_object::ObjectId;

use crate::foundation::byte_cursor::ByteCursor;
use crate::foundation::file_codec::{push_string_u16, push_u32, push_u64};

pub(crate) mod anchor;
pub(crate) mod container;
pub(crate) mod derive;
pub(crate) mod framed;
pub(crate) mod key_pairs;
pub(crate) mod named_objects;
pub(crate) mod point_reach;
pub(crate) mod record_file;
pub(crate) mod statement;
pub(crate) mod view;
pub(crate) mod witness;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod writers_tests;

/// The frame magic of `trust/transitions.container`.
pub(crate) const TRANSITION_MAGIC: &[u8; 8] = b"PTRUTRN1";
/// The frame version.
pub(crate) const TRANSITION_VERSION: u16 = 1;
/// The most refs a point may list (a point is a snapshot of every ref's tip; more than this is not a repository's).
pub(crate) const MAX_POINT_REFS: usize = 65_535;
/// The longest body a record may have, so a header that claims more is damage and never a torn tail: a point of [`MAX_POINT_REFS`] refs, each a `u16`-prefixed
/// name (at most 65,535 bytes), two ids and a flag, is far below a gigabyte, and a real point is kilobytes; this is the bound the format promises.
pub(crate) const MAX_BODY_LEN: u64 = 16 * 1024 * 1024;
/// The longest `reason` a `Retire` may carry, in bytes (a sentence or two: `lost`, `laptop stolen, reported 2026-11-30`).
pub const MAX_REASON_BYTES: usize = 1024;

const RECORD_DOMAIN: &[u8] = b"prikk.trust.transition.record.v1\0";
const ROOT_EPOCH_DOMAIN: &[u8] = b"prikk.trust.root-epoch.v1\0";
const SIGNATURE_DOMAIN: &[u8] = b"prikk.trust.transition.signature.v1\0";

const TAG_ADD: u8 = 1;
const TAG_REMOVE: u8 = 2;
const TAG_RETIRE: u8 = 3;
const TAG_ROTATE: u8 = 4;
const TAG_MOVE_EARLIER: u8 = 5;
const TAG_RETIRE_AUTHOR: u8 = 6;

/// The words an unknown action's decode error begins with: a reader that finds them says the record may be a **newer prikk's**, and never calls it damage (0.69.0 Series 1c).
pub(crate) const UNKNOWN_ACTION: &str = "unknown trust transition action ";

/// A 32-byte SHA-256 value: a record's hash, the root epoch's hash, a trust tip.
pub type TrustHash = [u8; 32];

/// One ref in a [`TrustPoint`]: its name, its tip block, and, when the point was taken from the live ref, its tip ref-state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointRef {
    /// The ref's name (`heads/main`, `tags/v1`).
    pub ref_name: String,
    /// The block at the ref's tip when the point was taken.
    pub tip_block: ObjectId,
    /// The ref-state at the tip; `None` for `--at <ref>=<block>`, which names a block only.
    pub tip_ref_state: Option<ObjectId>,
}

/// RFC 172 §3C's snapshot of ref tips: what a `Retire` or `Rotate` counts the retired key's objects against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustPoint {
    /// One entry per ref, in the order the record holds them.
    pub refs: Vec<PointRef>,
}

/// What a record does to the set of adopted keys.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum TransitionAction {
    /// Adopt `public_key` under `key_id`.
    Add {
        /// The id adopted.
        key_id: String,
        /// Its public key.
        public_key: [u8; ED25519_KEY_LEN],
    },
    /// Stop adopting `key_id` (its id stays bound to its key).
    Remove {
        /// The id removed.
        key_id: String,
    },
    /// Retire `key_id` from `point`, optionally saying why (RFC 172 §3C: `retire --reason lost`).
    Retire {
        /// The id retired.
        key_id: String,
        /// The snapshot of ref tips the retirement counts from.
        point: TrustPoint,
        /// Why, as the maintainer wrote it: 1 to 1,024 bytes of UTF-8 with no control character, or `None`.
        reason: Option<String>,
    },
    /// Hand `from`'s place to `to` from `point` (Series 3 writes it).
    Rotate {
        /// The retired id.
        from: String,
        /// The id adopted.
        to: String,
        /// `to`'s public key.
        public_key: [u8; ED25519_KEY_LEN],
        /// The snapshot of ref tips the hand-over counts from.
        point: TrustPoint,
    },
    /// **Move an already retired key's point earlier** (0.69.0, repository format 11): `key_id` was retired, and a theft found since means less of what it signed may count.
    /// The reader **intersects** every point a key holds, so this record can only shrink what counts, whatever a writer checked.
    MovePointEarlier {
        /// The retired id.
        key_id: String,
        /// The snapshot of ref tips the key's objects must be reached by as well.
        point: TrustPoint,
    },
    /// **Retire an AUTHOR key** (0.72.0, repository format 12): from `point` on, work under `key_id` that no local ref held then reads `retired`, not `sound`. It changes **no adopted
    /// MAINTAINER key**, never carries a signature (a statement signs maintainer changes only), and the id's role is the action's: an author id and a maintainer id may be one string.
    RetireAuthor {
        /// The AUTHOR key id retired.
        key_id: String,
        /// **The key that is retired**, not only the id (review of the build, 2026-12-28): the public key recorded for the id when the record was written. Work reads `retired` when the
        /// key it verifies against, or the id it names, is retired, so the same seed under another id does not read `sound`.
        public_key: [u8; ED25519_KEY_LEN],
        /// The snapshot of ref tips whose work stays `sound` (every local ref's tip when the record was written).
        point: TrustPoint,
        /// Why, as the maintainer wrote it: 1 to 1,024 bytes of UTF-8 with no control character, or `None`.
        reason: Option<String>,
    },
}

impl TransitionAction {
    /// A stable kebab id of the action (`add`, `remove`, `retire`, `rotate`, `move-earlier`).
    #[must_use]
    pub const fn id(&self) -> &'static str {
        match self {
            Self::Add { .. } => "add",
            Self::Remove { .. } => "remove",
            Self::Retire { .. } => "retire",
            Self::Rotate { .. } => "rotate",
            Self::MovePointEarlier { .. } => "move-earlier",
            Self::RetireAuthor { .. } => "retire-author",
        }
    }
}

/// The statement a signed record carries (RFC 172 §7 item 4): **the trust tip the signer saw and the block a local ref must hold**, both under the signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Statement {
    /// The trust tip the statement is valid at; it must equal the record's `previous_record_hash`.
    pub trust_tip: TrustHash,
    /// The block a local ref's history must hold for the statement to apply.
    pub in_history: ObjectId,
}

/// A signed record's three signing fields, which exist together or not at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signing {
    /// The key id of the signer.
    pub signed_by: String,
    /// The statement, covered by the signature.
    pub statement: Statement,
    /// The Ed25519 signature over the record's signature preimage (the page `trust_chain.rs` documents).
    pub signature: [u8; ED25519_SIGNATURE_LEN],
}

/// One record of the chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitionRecord {
    /// `1` for the first record, then `+1`.
    pub seq: u64,
    /// The hash of the record before it, or the root epoch's hash for the first.
    pub previous_record_hash: TrustHash,
    /// What the record does.
    pub action: TransitionAction,
    /// `None` for an unsigned record, which is what every one-step verb writes.
    pub signing: Option<Signing>,
}

fn push_point(out: &mut Vec<u8>, point: &TrustPoint) -> Result<()> {
    if point.refs.len() > MAX_POINT_REFS {
        return Err(PrikkError::MalformedData(format!(
            "a trust point lists at most {MAX_POINT_REFS} refs, this one {}",
            point.refs.len()
        )));
    }
    push_u32(
        out,
        u32::try_from(point.refs.len()).map_err(|_| {
            PrikkError::MalformedData("a trust point's ref count does not fit u32".to_string())
        })?,
    );
    for entry in &point.refs {
        push_string_u16(out, &entry.ref_name)?;
        out.extend_from_slice(entry.tip_block.as_bytes());
        match &entry.tip_ref_state {
            None => out.push(0),
            Some(state) => {
                out.push(1);
                out.extend_from_slice(state.as_bytes());
            }
        }
    }
    Ok(())
}

/// Whether `reason` may be recorded: non-empty, at most [`MAX_REASON_BYTES`] bytes, and no control character (a newline, a tab and an escape included).
///
/// # Errors
/// [`PrikkError::MalformedData`] naming which rule it breaks.
pub fn check_reason(reason: &str) -> Result<()> {
    if reason.is_empty() {
        return Err(PrikkError::MalformedData(
            "a retirement's reason is not empty (leave it out to give none)".to_string(),
        ));
    }
    if reason.len() > MAX_REASON_BYTES {
        return Err(PrikkError::MalformedData(format!(
            "a retirement's reason is at most {MAX_REASON_BYTES} bytes, this one {}",
            reason.len()
        )));
    }
    if reason.chars().any(char::is_control) {
        return Err(PrikkError::MalformedData(
            "a retirement's reason holds a control character (a newline, a tab or an escape)"
                .to_string(),
        ));
    }
    Ok(())
}

fn push_reason(out: &mut Vec<u8>, reason: Option<&str>) -> Result<()> {
    match reason {
        None => out.push(0),
        Some(text) => {
            check_reason(text)?;
            out.push(1);
            push_string_u16(out, text)?;
        }
    }
    Ok(())
}

fn read_reason(cursor: &mut ByteCursor<'_>) -> Result<Option<String>> {
    match cursor.read_array::<1>()?[0] {
        0 => Ok(None),
        1 => {
            let text = cursor.read_string_u16()?;
            check_reason(&text)?;
            Ok(Some(text))
        }
        other => Err(PrikkError::MalformedData(format!(
            "a retirement's reason flag is {other}, not 0 or 1"
        ))),
    }
}

pub(crate) fn push_action(out: &mut Vec<u8>, action: &TransitionAction) -> Result<()> {
    match action {
        TransitionAction::Add { key_id, public_key } => {
            out.push(TAG_ADD);
            push_string_u16(out, key_id)?;
            out.extend_from_slice(public_key);
        }
        TransitionAction::Remove { key_id } => {
            out.push(TAG_REMOVE);
            push_string_u16(out, key_id)?;
        }
        TransitionAction::Retire {
            key_id,
            point,
            reason,
        } => {
            out.push(TAG_RETIRE);
            push_string_u16(out, key_id)?;
            push_point(out, point)?;
            push_reason(out, reason.as_deref())?;
        }
        TransitionAction::Rotate {
            from,
            to,
            public_key,
            point,
        } => {
            out.push(TAG_ROTATE);
            push_string_u16(out, from)?;
            push_string_u16(out, to)?;
            out.extend_from_slice(public_key);
            push_point(out, point)?;
        }
        TransitionAction::MovePointEarlier { key_id, point } => {
            out.push(TAG_MOVE_EARLIER);
            push_string_u16(out, key_id)?;
            push_point(out, point)?;
        }
        TransitionAction::RetireAuthor {
            key_id,
            public_key,
            point,
            reason,
        } => {
            out.push(TAG_RETIRE_AUTHOR);
            push_string_u16(out, key_id)?;
            out.extend_from_slice(public_key);
            push_point(out, point)?;
            push_reason(out, reason.as_deref())?;
        }
    }
    Ok(())
}

/// The body of `record`, as stored.
///
/// # Errors
/// [`PrikkError::MalformedData`] for a field too long for its length prefix.
pub fn encode_record_body(record: &TransitionRecord) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    push_u64(&mut out, record.seq);
    out.extend_from_slice(&record.previous_record_hash);
    push_action(&mut out, &record.action)?;
    match &record.signing {
        None => out.push(0),
        Some(signing) => {
            out.push(1);
            push_string_u16(&mut out, &signing.signed_by)?;
            out.extend_from_slice(&signing.statement.trust_tip);
            out.extend_from_slice(signing.statement.in_history.as_bytes());
            out.extend_from_slice(&signing.signature);
        }
    }
    if u64::try_from(out.len()).map_or(true, |len| len > MAX_BODY_LEN) {
        return Err(PrikkError::MalformedData(format!(
            "a trust transition record is at most {MAX_BODY_LEN} bytes"
        )));
    }
    Ok(out)
}

fn read_point(cursor: &mut ByteCursor<'_>) -> Result<TrustPoint> {
    let count = usize::try_from(cursor.read_u32()?).map_err(|_| {
        PrikkError::MalformedData("a trust point's ref count does not fit usize".to_string())
    })?;
    if count > MAX_POINT_REFS {
        return Err(PrikkError::MalformedData(format!(
            "a trust point lists {count} refs, more than the {MAX_POINT_REFS} the format allows"
        )));
    }
    // Each entry is at least a 2-byte name length, 32 bytes of block and a flag.
    let mut refs = Vec::with_capacity(cursor.bounded_capacity(count, 2 + 32 + 1));
    for _ in 0..count {
        let ref_name = cursor.read_string_u16()?;
        let tip_block = ObjectId::from_bytes(cursor.read_array::<32>()?);
        let tip_ref_state = match cursor.read_array::<1>()?[0] {
            0 => None,
            1 => Some(ObjectId::from_bytes(cursor.read_array::<32>()?)),
            other => {
                return Err(PrikkError::MalformedData(format!(
                    "a trust point's ref-state flag is {other}, not 0 or 1"
                )));
            }
        };
        refs.push(PointRef {
            ref_name,
            tip_block,
            tip_ref_state,
        });
    }
    Ok(TrustPoint { refs })
}

pub(crate) fn read_action(cursor: &mut ByteCursor<'_>) -> Result<TransitionAction> {
    match cursor.read_array::<1>()?[0] {
        TAG_ADD => Ok(TransitionAction::Add {
            key_id: cursor.read_string_u16()?,
            public_key: cursor.read_array::<ED25519_KEY_LEN>()?,
        }),
        TAG_REMOVE => Ok(TransitionAction::Remove {
            key_id: cursor.read_string_u16()?,
        }),
        TAG_RETIRE => {
            let key_id = cursor.read_string_u16()?;
            let point = read_point(cursor)?;
            let reason = read_reason(cursor)?;
            Ok(TransitionAction::Retire {
                key_id,
                point,
                reason,
            })
        }
        TAG_ROTATE => Ok(TransitionAction::Rotate {
            from: cursor.read_string_u16()?,
            to: cursor.read_string_u16()?,
            public_key: cursor.read_array::<ED25519_KEY_LEN>()?,
            point: read_point(cursor)?,
        }),
        TAG_MOVE_EARLIER => Ok(TransitionAction::MovePointEarlier {
            key_id: cursor.read_string_u16()?,
            point: read_point(cursor)?,
        }),
        TAG_RETIRE_AUTHOR => {
            let key_id = cursor.read_string_u16()?;
            let public_key = cursor.read_array::<ED25519_KEY_LEN>()?;
            let point = read_point(cursor)?;
            let reason = read_reason(cursor)?;
            Ok(TransitionAction::RetireAuthor {
                key_id,
                public_key,
                point,
                reason,
            })
        }
        other => Err(PrikkError::MalformedData(format!(
            "{UNKNOWN_ACTION}{other}"
        ))),
    }
}

/// Decode one record's body. **Strict:** an unknown action, a flag other than `0` or `1`, a short field and trailing bytes are all errors.
///
/// # Errors
/// [`PrikkError::MalformedData`] naming what is wrong.
pub fn decode_record_body(body: &[u8]) -> Result<TransitionRecord> {
    let mut cursor = ByteCursor::new(body);
    let seq = cursor.read_u64()?;
    let previous_record_hash = cursor.read_array::<32>()?;
    let action = read_action(&mut cursor)?;
    let signing = match cursor.read_array::<1>()?[0] {
        0 => None,
        1 => {
            let signed_by = cursor.read_string_u16()?;
            let trust_tip = cursor.read_array::<32>()?;
            let in_history = ObjectId::from_bytes(cursor.read_array::<32>()?);
            let signature = cursor.read_array::<ED25519_SIGNATURE_LEN>()?;
            Some(Signing {
                signed_by,
                statement: Statement {
                    trust_tip,
                    in_history,
                },
                signature,
            })
        }
        other => {
            return Err(PrikkError::MalformedData(format!(
                "a trust transition's signed flag is {other}, not 0 or 1"
            )));
        }
    };
    if !cursor.is_finished() {
        return Err(PrikkError::MalformedData(
            "trailing bytes in a trust transition record".to_string(),
        ));
    }
    Ok(TransitionRecord {
        seq,
        previous_record_hash,
        action,
        signing,
    })
}

/// The record's hash: `SHA-256("prikk.trust.transition.record.v1\0" ‖ body)`, over the body as stored.
///
/// # Errors
/// As [`encode_record_body`].
#[cfg(test)]
pub fn record_hash(record: &TransitionRecord) -> Result<TrustHash> {
    Ok(record_hash_of_body(&encode_record_body(record)?))
}

/// [`record_hash`] of a body already in hand.
#[must_use]
pub fn record_hash_of_body(body: &[u8]) -> TrustHash {
    prikk_hash::sha256_parts(&[RECORD_DOMAIN, body])
}

/// The root epoch's hash over the adopted keys, in adoption order (see the module doc).
///
/// # Errors
/// [`PrikkError::MalformedData`] for an id too long for its length prefix.
pub fn root_epoch_hash(adopted: &[(String, [u8; ED25519_KEY_LEN])]) -> Result<TrustHash> {
    let mut body = Vec::new();
    push_u32(
        &mut body,
        u32::try_from(adopted.len()).map_err(|_| {
            PrikkError::MalformedData("the root epoch holds too many keys".to_string())
        })?,
    );
    for (key_id, public_key) in adopted {
        push_string_u16(&mut body, key_id)?;
        body.extend_from_slice(public_key);
    }
    Ok(prikk_hash::sha256_parts(&[ROOT_EPOCH_DOMAIN, &body]))
}

/// The bytes a signature covers (see the module doc): the previous hash, the action, the signer, the statement. **`None` for an unsigned record.**
///
/// # Errors
/// As [`encode_record_body`].
pub fn signature_preimage(record: &TransitionRecord) -> Result<Option<Vec<u8>>> {
    let Some(signing) = &record.signing else {
        return Ok(None);
    };
    signature_preimage_of(
        &record.previous_record_hash,
        &record.action,
        &signing.signed_by,
        &signing.statement,
    )
    .map(Some)
}

/// The bytes a signature covers, from the parts: **what a maintainer signs before any record exists** (Series 4's `trust statement`).
///
/// # Errors
/// As [`encode_record_body`].
pub fn signature_preimage_of(
    previous_record_hash: &TrustHash,
    action: &TransitionAction,
    signed_by: &str,
    statement: &Statement,
) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    out.extend_from_slice(SIGNATURE_DOMAIN);
    out.extend_from_slice(previous_record_hash);
    push_action(&mut out, action)?;
    push_string_u16(&mut out, signed_by)?;
    out.extend_from_slice(&statement.trust_tip);
    out.extend_from_slice(statement.in_history.as_bytes());
    Ok(out)
}

/// Whether the chain file holds a record that moves a retired key's point earlier, **read whatever format the layout stands for** (a lost marker included): what decides a
/// lost marker's restore, since such a record is format 11's alone.
///
/// # Errors
/// The chain file's own read errors.
pub(crate) fn chain_holds_move_earlier(
    layout: &crate::foundation::layout::RepositoryLayout,
) -> Result<bool> {
    Ok(container::replay_transitions_file(layout)?
        .items
        .iter()
        .any(|stored| {
            matches!(
                stored.record.action,
                TransitionAction::MovePointEarlier { .. }
            )
        }))
}

/// Whether the chain file holds a record that retires an AUTHOR key (0.72.0), **read whatever format the layout stands for**: format 12's alone, so it decides a lost marker's
/// restore as a move-earlier record decides 11's.
///
/// # Errors
/// The chain file's own read errors.
pub(crate) fn chain_holds_author_retirement(
    layout: &crate::foundation::layout::RepositoryLayout,
) -> Result<bool> {
    Ok(container::replay_transitions_file(layout)?
        .items
        .iter()
        .any(|stored| matches!(stored.record.action, TransitionAction::RetireAuthor { .. })))
}

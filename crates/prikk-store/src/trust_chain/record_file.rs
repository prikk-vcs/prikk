//! **The trust-record file** (RFC 172 §8 item 3; 0.61.0 Series 5 part 0): a repository's whole trust record, as it is, for `trust import` to give a fresh stage.
//!
//! It holds **the root epoch's policy** (the adopted ids, in adoption order, when the record has a policy), **every key bound** (an id and its first key, removed ids
//! included: a removed id stays bound to the key it was first adopted with) and **the chain's records**, each as the frame the container holds. **It carries no history
//! and no seed.** A stage that imports it answers every trust question as the source does: the same adopted set, the same bindings and retirements, the same trust tip.
//!
//! # The bytes
//!
//! A frame like every container's: the 8-byte magic `PTRUSTE1`, the `u16` version `1`, the `u64` body length, the SHA-256 checksum over those three and the body, then the
//! body, every integer big-endian:
//!
//! | field | bytes |
//! |---|---|
//! | policy flag | a `u8`: `0` (no policy: the source never adopted a key by `add`/`setup`, its chain alone is its record) or `1` |
//! | *if 1:* policy | `u32` count, then each adopted id `u16`-prefixed |
//! | keys | `u32` count, then each bound id `u16`-prefixed and its 32-byte public key |
//! | chain | `u32` count, then each record as `u64` frame length and the chain container's own frame (`PTRUTRN1`, `trust_chain.rs`) |
//!
//! **Strict:** exactly one frame; a wrong magic, version, length or checksum, a flag other than `0` or `1`, a count that runs past the body, a duplicate bound id, a chain
//! frame that does not decode or has bytes after it, and trailing bytes after the chain are errors. That the chain *derives* is judged by the importer, before any write.

use prikk_crypto::ED25519_KEY_LEN;
use prikk_error::{PrikkError, Result};

use super::TransitionRecord;
use super::container::{decode_chain_records, encode_frame};
use crate::foundation::byte_cursor::ByteCursor;
use crate::foundation::file_codec::{push_string_u16, push_u32};

/// The magic of a trust-record file.
const RECORD_FILE_MAGIC: &[u8; 8] = b"PTRUSTE1";
const RECORD_FILE_VERSION: u16 = 1;
const HEADER_LEN: usize = 8 + 2 + 8 + 32;
/// The largest body a trust-record file may have: every chain record may be [`MAX_BODY_LEN`], but a real chain is kilobytes; this is the bound the format promises.
const MAX_FILE_BODY: u64 = 256 * 1024 * 1024;

/// A repository's whole trust record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustRecordFile {
    /// The root epoch's adopted ids, in adoption order; `None` when no policy snapshot exists.
    pub policy: Option<Vec<String>>,
    /// Every key bound, in the order the key container holds them (an id's first key).
    pub keys: Vec<(String, [u8; ED25519_KEY_LEN])>,
    /// The chain's records, in order.
    pub chain: Vec<TransitionRecord>,
}

fn checksum(version: u16, body_len: u64, body: &[u8]) -> [u8; 32] {
    prikk_hash::sha256_parts(&[
        RECORD_FILE_MAGIC,
        &version.to_be_bytes(),
        &body_len.to_be_bytes(),
        body,
    ])
}

impl TrustRecordFile {
    /// The file's bytes: one frame.
    ///
    /// # Errors
    /// A field too long for its prefix, or a body over the bound.
    pub fn encode(&self) -> Result<Vec<u8>> {
        let count = |len: usize| {
            u32::try_from(len)
                .map_err(|_| PrikkError::MalformedData("a trust record is too large".to_string()))
        };
        let mut body = Vec::new();
        match &self.policy {
            None => body.push(0),
            Some(ids) => {
                body.push(1);
                push_u32(&mut body, count(ids.len())?);
                for id in ids {
                    push_string_u16(&mut body, id)?;
                }
            }
        }
        push_u32(&mut body, count(self.keys.len())?);
        for (id, key) in &self.keys {
            push_string_u16(&mut body, id)?;
            body.extend_from_slice(key);
        }
        push_u32(&mut body, count(self.chain.len())?);
        for record in &self.chain {
            let frame = encode_frame(record)?;
            body.extend_from_slice(&u64::try_from(frame.len()).unwrap_or(u64::MAX).to_be_bytes());
            body.extend_from_slice(&frame);
        }
        let body_len = u64::try_from(body.len())
            .ok()
            .filter(|len| *len <= MAX_FILE_BODY)
            .ok_or_else(|| PrikkError::MalformedData("a trust record is too large".to_string()))?;
        let mut out = Vec::with_capacity(HEADER_LEN + body.len());
        out.extend_from_slice(RECORD_FILE_MAGIC);
        out.extend_from_slice(&RECORD_FILE_VERSION.to_be_bytes());
        out.extend_from_slice(&body_len.to_be_bytes());
        out.extend_from_slice(&checksum(RECORD_FILE_VERSION, body_len, &body));
        out.extend_from_slice(&body);
        Ok(out)
    }

    /// Decode a trust-record file, strictly.
    ///
    /// # Errors
    /// [`PrikkError::MalformedData`] naming what is wrong.
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let bad =
            |what: &str| PrikkError::MalformedData(format!("not a trust-record file: {what}"));
        let short = || bad("shorter than its header");
        let mut header = ByteCursor::new(bytes);
        if header.read_array::<8>().map_err(|_| short())? != *RECORD_FILE_MAGIC {
            return Err(bad("the magic is not PTRUSTE1"));
        }
        let version = header.read_u16().map_err(|_| short())?;
        if version != RECORD_FILE_VERSION {
            return Err(bad(&format!(
                "version {version}, which this version does not read"
            )));
        }
        let body_len = header.read_u64().map_err(|_| short())?;
        if body_len > MAX_FILE_BODY {
            return Err(bad("the body is larger than a trust record can be"));
        }
        let claimed = header.read_array::<32>().map_err(|_| short())?;
        let body = bytes.get(HEADER_LEN..).ok_or_else(short)?;
        if u64::try_from(body.len()).ok() != Some(body_len) {
            return Err(bad("the length is not the rest of the file"));
        }
        if claimed != checksum(version, body_len, body) {
            return Err(bad("the checksum does not match"));
        }
        let mut cursor = ByteCursor::new(body);
        let policy = match cursor.read_array::<1>()?[0] {
            0 => None,
            1 => {
                let n =
                    usize::try_from(cursor.read_u32()?).map_err(|_| bad("a count does not fit"))?;
                let mut ids = Vec::with_capacity(cursor.bounded_capacity(n, 2));
                for _ in 0..n {
                    ids.push(cursor.read_string_u16()?);
                }
                Some(ids)
            }
            other => return Err(bad(&format!("the policy flag is {other}, not 0 or 1"))),
        };
        let n = usize::try_from(cursor.read_u32()?).map_err(|_| bad("a count does not fit"))?;
        let mut keys: Vec<(String, [u8; ED25519_KEY_LEN])> =
            Vec::with_capacity(cursor.bounded_capacity(n, 2 + ED25519_KEY_LEN));
        for _ in 0..n {
            let id = cursor.read_string_u16()?;
            let key = cursor.read_array::<ED25519_KEY_LEN>()?;
            if keys.iter().any(|(held, _)| *held == id) {
                return Err(bad(&format!("{id} is bound twice")));
            }
            keys.push((id, key));
        }
        let n = usize::try_from(cursor.read_u32()?).map_err(|_| bad("a count does not fit"))?;
        let mut chain = Vec::with_capacity(cursor.bounded_capacity(n, 8));
        for _ in 0..n {
            let len =
                usize::try_from(cursor.read_u64()?).map_err(|_| bad("a frame does not fit"))?;
            let frame = cursor.read_exact(len)?;
            let replay = decode_chain_records(frame)?;
            if replay.first_failure().is_some()
                || replay.trailing_partial_bytes != 0
                || replay.transitions.len() != 1
            {
                return Err(bad("a chain record is not exactly one sound frame"));
            }
            chain.extend(replay.transitions.into_iter().map(|stored| stored.record));
        }
        if !cursor.is_finished() {
            return Err(bad("trailing bytes after the chain"));
        }
        Ok(Self {
            policy,
            keys,
            chain,
        })
    }
}

#[cfg(test)]
mod tests;

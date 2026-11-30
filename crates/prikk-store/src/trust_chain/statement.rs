//! **The statement file** (RFC 172 §3B; 0.61.0 Series 4 part 1): one signed trust record, made **before** any repository is opened, for `trust apply` to append.
//!
//! A statement holds exactly what the signed record holds that the signer can know: **the action, `signed_by`, `trust_tip`, `in_history` and the signature.** It does not
//! hold `seq` or `previous_record_hash`: the applying repository's own chain supplies the first, and the statement's `trust_tip` **is** the second (a record appended
//! at a tip has that tip for its previous hash, and the signature covers it). The signature is [`signature_preimage_of`]'s, so the record `apply` builds verifies
//! as it stands.
//!
//! # The bytes
//!
//! A frame like every container's: the 8-byte magic `PTRUSTM1`, the `u16` version `1`, the `u64` body length, the SHA-256 checksum over those three and the body, then the
//! body, every integer big-endian:
//!
//! | field | bytes |
//! |---|---|
//! | `action` | a `u8` tag and its fields, exactly as in a record (`trust_chain.rs`) |
//! | `signed_by` | `u16` length, then the key id's bytes |
//! | `trust_tip` | 32 bytes |
//! | `in_history` | 32 bytes: a block id |
//! | `signature` | 64 bytes |
//!
//! **Strict:** the file is exactly one frame; a wrong magic or version, a length that is not the rest of the file, a checksum that does not match, an unknown action, a
//! body that does not end where its fields do, and a body over [`MAX_BODY_LEN`] are all errors.

use prikk_crypto::{ED25519_SIGNATURE_LEN, Ed25519KeyPair};
use prikk_error::{PrikkError, Result};
use prikk_object::ObjectId;

use super::{
    MAX_BODY_LEN, Signing, Statement, TransitionAction, TransitionRecord, TrustHash, push_action,
    read_action, signature_preimage_of,
};
use crate::foundation::byte_cursor::ByteCursor;
use crate::foundation::file_codec::push_string_u16;

/// The magic of a statement file.
pub(crate) const STATEMENT_MAGIC: &[u8; 8] = b"PTRUSTM1";
/// The frame version.
pub(crate) const STATEMENT_VERSION: u16 = 1;
const HEADER_LEN: usize = 8 + 2 + 8 + 32;

/// A decoded statement: the action and the signed fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementFile {
    /// What the signer authorizes.
    pub action: TransitionAction,
    /// The signer, the statement (`trust_tip`, `in_history`) and the signature.
    pub signing: Signing,
}

fn checksum(version: u16, body_len: u64, body: &[u8]) -> TrustHash {
    prikk_hash::sha256_parts(&[
        STATEMENT_MAGIC,
        &version.to_be_bytes(),
        &body_len.to_be_bytes(),
        body,
    ])
}

impl StatementFile {
    /// Sign `action` for the repository whose trust tip is `trust_tip` and which holds `in_history`, with `seed`. **Opens nothing and reads no file.**
    ///
    /// # Errors
    /// An id too long for its length prefix, or an action that cannot be encoded.
    pub fn sign(
        action: TransitionAction,
        signed_by: &str,
        seed: &[u8; 32],
        trust_tip: TrustHash,
        in_history: ObjectId,
    ) -> Result<Self> {
        let statement = Statement {
            trust_tip,
            in_history,
        };
        let preimage = signature_preimage_of(&trust_tip, &action, signed_by, &statement)?;
        let signature = Ed25519KeyPair::from_seed(seed).sign(&preimage);
        Ok(Self {
            action,
            signing: Signing {
                signed_by: signed_by.to_string(),
                statement,
                signature,
            },
        })
    }

    /// The file's bytes: one frame.
    ///
    /// # Errors
    /// A field too long for its prefix, or a body over [`MAX_BODY_LEN`].
    pub fn encode(&self) -> Result<Vec<u8>> {
        let mut body = Vec::new();
        push_action(&mut body, &self.action)?;
        push_string_u16(&mut body, &self.signing.signed_by)?;
        body.extend_from_slice(&self.signing.statement.trust_tip);
        body.extend_from_slice(self.signing.statement.in_history.as_bytes());
        body.extend_from_slice(&self.signing.signature);
        let body_len = u64::try_from(body.len())
            .ok()
            .filter(|len| *len <= MAX_BODY_LEN)
            .ok_or_else(|| PrikkError::MalformedData("a statement is too large".to_string()))?;
        let mut out = Vec::with_capacity(HEADER_LEN + body.len());
        out.extend_from_slice(STATEMENT_MAGIC);
        out.extend_from_slice(&STATEMENT_VERSION.to_be_bytes());
        out.extend_from_slice(&body_len.to_be_bytes());
        out.extend_from_slice(&checksum(STATEMENT_VERSION, body_len, &body));
        out.extend_from_slice(&body);
        Ok(out)
    }

    /// Decode a statement file, strictly.
    ///
    /// # Errors
    /// [`PrikkError::MalformedData`] naming what is wrong.
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let bad = |what: &str| PrikkError::MalformedData(format!("not a trust statement: {what}"));
        let mut header = ByteCursor::new(bytes);
        let short = || bad("shorter than a statement's header");
        if header.read_array::<8>().map_err(|_| short())? != *STATEMENT_MAGIC {
            return Err(bad("the magic is not PTRUSTM1"));
        }
        let version = header.read_u16().map_err(|_| short())?;
        if version != STATEMENT_VERSION {
            return Err(bad(&format!(
                "version {version}, which this version does not read"
            )));
        }
        let body_len = header.read_u64().map_err(|_| short())?;
        if body_len > MAX_BODY_LEN {
            return Err(bad("the body is larger than a statement can be"));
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
        let action = read_action(&mut cursor)?;
        let signed_by = cursor.read_string_u16()?;
        let trust_tip = cursor.read_array::<32>()?;
        let in_history = ObjectId::from_bytes(cursor.read_array::<32>()?);
        let signature = cursor.read_array::<ED25519_SIGNATURE_LEN>()?;
        if !cursor.is_finished() {
            return Err(bad("trailing bytes after the signature"));
        }
        Ok(Self {
            action,
            signing: Signing {
                signed_by,
                statement: Statement {
                    trust_tip,
                    in_history,
                },
                signature,
            },
        })
    }

    /// The record `apply` appends at `seq`: the statement's trust tip is its previous hash.
    #[must_use]
    pub fn to_record(&self, seq: u64) -> TransitionRecord {
        TransitionRecord {
            seq,
            previous_record_hash: self.signing.statement.trust_tip,
            action: self.action.clone(),
            signing: Some(self.signing.clone()),
        }
    }

    /// Whether the signature verifies, against `public_key`, over the statement's own fields.
    #[must_use]
    pub fn verifies_against(&self, public_key: &[u8; 32]) -> bool {
        signature_preimage_of(
            &self.signing.statement.trust_tip,
            &self.action,
            &self.signing.signed_by,
            &self.signing.statement,
        )
        .is_ok_and(|preimage| {
            prikk_crypto::verify_ed25519(public_key, &preimage, &self.signing.signature).is_ok()
        })
    }
}

#[cfg(test)]
mod tests;

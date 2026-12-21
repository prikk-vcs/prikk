#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::print_stderr))]

//! Prikk cryptographic primitives.
//!
//! v1 scope is intentionally minimal: Ed25519 keypair construction, detached signing, and detached
//! verification. Trust stores, key persistence, key rotation, revocation, and signature policy are
//! out of scope here and belong to later phases (RFC-025). This crate is the single home for the v1
//! signing/verification algorithm so authoring, sealing, and verification cannot diverge.

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use prikk_error::{PrikkError, Result};

/// Length in bytes of an Ed25519 secret seed and of an Ed25519 public key.
pub const ED25519_KEY_LEN: usize = 32;
/// Length in bytes of an Ed25519 detached signature.
pub const ED25519_SIGNATURE_LEN: usize = 64;

/// An Ed25519 keypair used to produce detached signatures.
///
/// # Examples
///
/// `from_seed` is deterministic -- the same 32-byte seed always derives the same public key, which
/// is what lets a caller re-derive a signer from stored key material rather than a `KeyPair` value
/// itself needing to be persisted.
///
/// ```
/// use prikk_crypto::Ed25519KeyPair;
///
/// let seed = [7u8; 32];
/// let first = Ed25519KeyPair::from_seed(&seed);
/// let second = Ed25519KeyPair::from_seed(&seed);
/// assert_eq!(
///     first.public_key_bytes(),
///     second.public_key_bytes(),
///     "the same seed must derive the same public key every time"
/// );
///
/// let signature = first.sign(b"a message");
/// assert_eq!(signature.len(), prikk_crypto::ED25519_SIGNATURE_LEN);
/// ```
pub struct Ed25519KeyPair {
    signing: SigningKey,
}

impl Ed25519KeyPair {
    /// Construct a keypair from a 32-byte secret seed.
    ///
    /// Used for caller-provided key material and for deterministic test keys. The seed is the
    /// Ed25519 secret scalar source; callers are responsible for its confidentiality.
    #[must_use]
    pub fn from_seed(seed: &[u8; ED25519_KEY_LEN]) -> Self {
        Self {
            signing: SigningKey::from_bytes(seed),
        }
    }

    /// Generate a fresh keypair from the operating-system CSPRNG.
    ///
    /// Fails closed if the OS entropy source is unavailable.
    pub fn generate() -> Result<Self> {
        let seed = Self::generate_seed()?;
        Ok(Self::from_seed(&seed))
    }

    /// Draw a fresh 32-byte secret seed from the operating-system CSPRNG.
    ///
    /// Fails closed if the OS entropy source is unavailable. Unlike [`Self::generate`], which
    /// derives a keypair and discards the seed, this returns the seed itself -- for a caller
    /// (RFC 135's `prikk key generate`) that must let the user keep it. The returned bytes are the
    /// sole secret; treat them with the same confidentiality as any other private key material.
    pub fn generate_seed() -> Result<[u8; ED25519_KEY_LEN]> {
        let mut seed = [0_u8; ED25519_KEY_LEN];
        getrandom::fill(&mut seed)
            .map_err(|e| PrikkError::Integrity(format!("OS CSPRNG unavailable: {e}")))?;
        Ok(seed)
    }

    /// The 32-byte public (verifying) key for this keypair.
    #[must_use]
    pub fn public_key_bytes(&self) -> [u8; ED25519_KEY_LEN] {
        self.signing.verifying_key().to_bytes()
    }

    /// Produce a detached 64-byte Ed25519 signature over `message`.
    #[must_use]
    pub fn sign(&self, message: &[u8]) -> [u8; ED25519_SIGNATURE_LEN] {
        self.signing.sign(message).to_bytes()
    }
}

/// Verify a detached Ed25519 `signature` over `message` against a 32-byte `public_key`.
///
/// Uses strict verification (rejects non-canonical encodings and small-order keys). Returns an
/// error if the public key or signature is malformed, or if verification fails.
///
/// # Examples
///
/// A signature is only valid for the exact message it was produced over -- verifying it against
/// different bytes must fail rather than silently succeed, which is the property every caller
/// checking authenticity actually relies on.
///
/// ```
/// use prikk_crypto::{Ed25519KeyPair, verify_ed25519};
///
/// let keypair = Ed25519KeyPair::from_seed(&[9u8; 32]);
/// let public_key = keypair.public_key_bytes();
/// let message = b"authenticate this";
/// let signature = keypair.sign(message);
///
/// assert!(verify_ed25519(&public_key, message, &signature).is_ok());
/// assert!(
///     verify_ed25519(&public_key, b"a different message", &signature).is_err(),
///     "a signature must not verify against bytes it was never produced over"
/// );
/// ```
pub fn verify_ed25519(
    public_key: &[u8; ED25519_KEY_LEN],
    message: &[u8],
    signature: &[u8],
) -> Result<()> {
    let verifying = VerifyingKey::from_bytes(public_key)
        .map_err(|e| PrikkError::InvalidSignature(format!("malformed public key: {e}")))?;
    let signature_array: [u8; ED25519_SIGNATURE_LEN] = signature.try_into().map_err(|_| {
        PrikkError::InvalidSignature(format!(
            "signature must be {ED25519_SIGNATURE_LEN} bytes, got {}",
            signature.len()
        ))
    })?;
    let signature = Signature::from_bytes(&signature_array);
    verifying
        .verify_strict(message, &signature)
        .map_err(|e| PrikkError::InvalidSignature(format!("signature verification failed: {e}")))
}

/// Why a 32-byte public key cannot verify anything (0.61.0 Series 1 part 2). **Decided by the library's own checks, never by a list of bad points here.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PublicKeyDefect {
    /// The bytes are not a valid Ed25519 public key (they do not decode to a point on the curve).
    NotAPoint,
    /// A point of small order (the all-zero key among them): strict verification rejects every signature under it.
    SmallOrder,
}

impl PublicKeyDefect {
    /// A stable kebab id of the defect.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::NotAPoint => "not-a-point",
            Self::SmallOrder => "small-order",
        }
    }

    /// What is wrong, in a sentence a person can act on.
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::NotAPoint => {
                "it is not a valid Ed25519 public key (its bytes decode to no point on the curve)"
            }
            Self::SmallOrder => {
                "it is a small-order point, which strict verification rejects for every signature"
            }
        }
    }
}

/// `None` when `public_key` can verify a signature; otherwise why it cannot. **The same strictness [`verify_ed25519`] applies:** the key must decode
/// (`VerifyingKey::from_bytes`) and must not be weak (`VerifyingKey::is_weak`, the check `verify_strict` makes of a key).
#[must_use]
pub fn public_key_defect(public_key: &[u8; ED25519_KEY_LEN]) -> Option<PublicKeyDefect> {
    match VerifyingKey::from_bytes(public_key) {
        Err(_) => Some(PublicKeyDefect::NotAPoint),
        Ok(key) if key.is_weak() => Some(PublicKeyDefect::SmallOrder),
        Ok(_) => None,
    }
}

/// The id prikk derives for a key: `ed25519-` and the first 16 lowercase hex characters of its public key. A name, not a security property: binding one
/// id to one public key is what enforces identity. **One function for both doors** (signing's key-id file check and `trust maintainer add`).
#[must_use]
pub fn derived_key_id(public_key: &[u8; ED25519_KEY_LEN]) -> String {
    let mut hex = String::with_capacity(ED25519_KEY_LEN * 2);
    for byte in public_key.iter().take(8) {
        hex.push_str(&format!("{byte:02x}"));
    }
    format!("ed25519-{hex}")
}

/// Whether `key_id` has the shape of a derived id (`ed25519-` and exactly 16 lowercase hex characters): the shape a reader takes for a fingerprint.
#[must_use]
pub fn has_derived_key_id_shape(key_id: &str) -> bool {
    key_id.strip_prefix("ed25519-").is_some_and(|rest| {
        rest.len() == 16
            && rest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

#[cfg(test)]
mod tests;

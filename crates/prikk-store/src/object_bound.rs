//! The per-object bound, and the one place that decides whether an object of a given encoded size travels (0.73.0 part 6).
//!
//! Three commands judge the same thing: `prikk commit` (which says, after its output, when a file it took in is too large to be shared or backed up), `prikk bundle export` (which refuses
//! a ref that reaches such an object) and `prikk archive export` (which refuses an archive that would carry one). They once each held their own copy of the bound and of the comparison. Now
//! they ask [`travels`], and the bound is [`bound`]: **an object travels when its encoded size is at most the bound**, so a file of 268,435,387 bytes travels (its object is that and 69
//! bytes of header, 268,435,456 bytes) and one more byte does not. What the object's size *is* stays each command's own question (the bundle encodes an envelope, the archive reads a
//! record's declared length, `commit` knows a blob's content length: [`blob_encoded_len`]); only the judgement is here.
//!
//! A test never needs an object of 256 MiB: a thread lowers the bound with [`lower_for_test`], and a command run as a binary (`test-support` builds only) reads it from
//! `PRIKK_TEST_OBJECT_BOUND`.

use prikk_error::Result;
use prikk_object::{BlobKind, BlobPayload, CanonicalEncode, ObjectEnvelope, ObjectType};

use crate::foundation::file_codec::encode_envelope_file;

/// The real per-object bound: 256 MiB, the bundle's own total bound (`bundle::DEFAULT_BUNDLE_MAX_OBJECT_BYTES` is the same number, and a test of the bundle pins that they agree). Held here, not read from
/// `bundle`, so that this leaf is reached by the lower layer (`commit`) and the upper (`bundle`, `archive`) alike, and reaches neither.
pub(crate) const DEFAULT_BOUND: u64 = 256 * 1024 * 1024;

/// The bound on one object's encoded size, in bytes: the real one (256 MiB), except where a test has lowered it.
pub(crate) fn bound() -> u64 {
    #[cfg(feature = "test-support")]
    {
        if let Some(bound) = LOWERED_FOR_TEST.with(|cell| *cell.borrow()) {
            return bound;
        }
        if let Some(bound) = std::env::var("PRIKK_TEST_OBJECT_BOUND")
            .ok()
            .and_then(|text| text.parse::<u64>().ok())
        {
            return bound;
        }
    }
    DEFAULT_BOUND
}

/// Whether an object of `encoded_len` bytes is over `bound`: **the one comparison** (an object of exactly the bound travels). The bundle and the archive hand it the `bound` they have already
/// read, so that a walk over many objects reads it once.
pub(crate) fn is_over(encoded_len: u64, bound: u64) -> bool {
    encoded_len > bound
}

/// Whether an object of `encoded_len` bytes travels: in a bundle, in an archive, and back in through `bundle import`, `archive import` and `archive verify`.
pub(crate) fn travels(encoded_len: u64) -> bool {
    !is_over(encoded_len, bound())
}

/// The encoded size of the blob object that holds a file of `content_len` bytes: the content and the header of the object around it (69 bytes, the same for text and for binary).
pub(crate) fn blob_encoded_len(content_len: u64) -> Result<u64> {
    let empty = ObjectEnvelope::unsigned(
        ObjectType::Blob,
        1,
        BlobPayload::new(BlobKind::Binary, Vec::new()).to_canonical_bytes()?,
    );
    let header = u64::try_from(encode_envelope_file(&empty)?.len()).unwrap_or(u64::MAX);
    Ok(header.saturating_add(content_len))
}

#[cfg(feature = "test-support")]
std::thread_local! {
    static LOWERED_FOR_TEST: std::cell::RefCell<Option<u64>> = const { std::cell::RefCell::new(None) };
}

/// Lower the bound for the commands on this thread, until [`clear_for_test`] runs.
#[cfg(feature = "test-support")]
pub(crate) fn lower_for_test(bound: u64) {
    LOWERED_FOR_TEST.with(|cell| *cell.borrow_mut() = Some(bound));
}

/// Put the bound back on this thread.
#[cfg(feature = "test-support")]
pub(crate) fn clear_for_test() {
    LOWERED_FOR_TEST.with(|cell| *cell.borrow_mut() = None);
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    /// The length `blob_encoded_len` gives is the length of the object the store writes, for text and binary, empty and not.
    #[test]
    fn blob_encoded_len_is_the_length_of_the_encoded_object() {
        for kind in [BlobKind::Text, BlobKind::Binary] {
            for content in [0_usize, 1, 5, 4096, 70_000] {
                let envelope = ObjectEnvelope::unsigned(
                    ObjectType::Blob,
                    1,
                    BlobPayload::new(kind, vec![b'x'; content])
                        .to_canonical_bytes()
                        .expect("a blob payload encodes"),
                );
                let encoded = encode_envelope_file(&envelope).expect("an envelope encodes");
                assert_eq!(
                    blob_encoded_len(content as u64).expect("a length"),
                    encoded.len() as u64,
                    "{kind:?} with {content} bytes"
                );
            }
        }
    }

    /// 268,435,387 bytes of file travel; one more does not.
    #[test]
    fn a_file_of_the_bound_less_the_header_travels_and_one_more_byte_does_not() {
        let largest = 268_435_456_u64 - 69;
        assert!(travels(blob_encoded_len(largest).expect("a length")));
        assert!(!travels(blob_encoded_len(largest + 1).expect("a length")));
    }
}

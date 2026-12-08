//! How a replayed entry's content is classified. Split out of `patch_replay.rs` (size-check); nothing else moved.

use prikk_object::{NodeKind, ObjectId};

use super::ReplayManifestEntry;

/// How a replayed entry's content is classified: **the one classification** `checkout --patch-plan`'s
/// content report and RFC 157's `tree`/`cat` share, so they cannot disagree on whether a file is text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ManifestEncoding {
    /// A text node: its bytes are the reconstructed content.
    Text,
    /// A binary node, with the blob that stores its current content.
    Binary(ObjectId),
    /// Neither: a kind replay did not track. Nothing produces it since RFC 136 §10.1a (see
    /// [`ReplayManifestEntry::kind`]).
    Opaque,
}

/// Classify one replayed entry (RFC 143 §5; RFC 157 §3's `encoding`).
pub(crate) fn classify_manifest_entry(entry: &ReplayManifestEntry) -> ManifestEncoding {
    classify_kind(entry.kind, entry.blob_id)
}

/// [`classify_manifest_entry`] over the fields it reads: the one classification, for an entry that holds no bytes too.
pub(crate) fn classify_kind(kind: Option<NodeKind>, blob_id: Option<ObjectId>) -> ManifestEncoding {
    match (kind, blob_id) {
        (Some(NodeKind::BinaryFile), Some(blob_id)) => ManifestEncoding::Binary(blob_id),
        (Some(NodeKind::TextFile), _) => ManifestEncoding::Text,
        _ => ManifestEncoding::Opaque,
    }
}

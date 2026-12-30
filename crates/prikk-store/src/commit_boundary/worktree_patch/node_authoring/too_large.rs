//! 0.73.0 step 1, part 6: what `commit` says when a file it took in is too large to be shared or backed up, judged by `object_bound` -- the one function that decides it for this note, the bundle
//! and the archive. Disclosure only: nothing here refuses a commit.

use prikk_object::{ObjectEnvelope, ObjectId};

use crate::commit_boundary::worktree_patch::{FileTooLargeToShare, TooLargeKind};
use crate::object_store::ObjectReader;

use super::{AuthorError, read_file_blob_bytes_if_present};

/// 0.73.0 part 6: record `path` when the blob object of a file of `content_len` bytes does not travel -- by `object_bound`, the one judgement the bundle and the archive make too.
pub(super) fn note_if_too_large(
    too_large: &mut Vec<FileTooLargeToShare>,
    path: &str,
    content_len: usize,
    kind: TooLargeKind,
) -> std::result::Result<(), AuthorError> {
    let size = u64::try_from(content_len).unwrap_or(u64::MAX);
    let encoded = crate::object_bound::blob_encoded_len(size).map_err(AuthorError::Store)?;
    if !crate::object_bound::travels(encoded) {
        too_large.push(FileTooLargeToShare {
            path: path.to_string(),
            size,
            bound: crate::object_bound::bound(),
            largest_file_that_travels: crate::object_bound::bound().saturating_sub(
                crate::object_bound::blob_encoded_len(0).map_err(AuthorError::Store)?,
            ),
            kind,
        });
    }
    Ok(())
}

/// 0.73.0 part 6: a text edit carries its new text and the old text it replaces in the patch, so a file rewritten wholesale can make **the patch** the object over the bound, though no blob is.
/// Judged by the patch's own encoded size; then each edit whose carried text does not travel by itself is recorded (all of them where only the sum is over), by the size of the text it
/// carries. An edit whose old text is over the bound already replaces a version that could not be shared, and is left out, as a replaced binary file is.
pub(super) fn note_patch_if_too_large(
    too_large: &mut Vec<FileTooLargeToShare>,
    patch: &ObjectEnvelope,
    edit_text_carried: &[(String, u64, u64)],
) -> std::result::Result<(), AuthorError> {
    let bound = crate::object_bound::bound();
    // Only a patch near the bound is encoded again: the encoding is what append does, and the bound is far above any ordinary patch.
    let near = u64::try_from(patch.canonical_payload.len()).unwrap_or(u64::MAX);
    if near.saturating_add(4096) <= bound {
        return Ok(());
    }
    let encoded = u64::try_from(
        crate::foundation::file_codec::encode_envelope_file(patch)
            .map_err(AuthorError::Store)?
            .len(),
    )
    .unwrap_or(u64::MAX);
    if crate::object_bound::travels(encoded) {
        return Ok(());
    }
    let header = crate::object_bound::blob_encoded_len(0).map_err(AuthorError::Store)?;
    let largest = bound.saturating_sub(header);
    let carried_over = |size: u64| !crate::object_bound::travels(size.saturating_add(header));
    // What the edits of versions that were over the bound already carry is not this commit's doing: if the patch would travel without them, there is nothing new to say.
    let exempt: u64 = edit_text_carried
        .iter()
        .filter(|(_, _, old_len)| carried_over(*old_len))
        .map(|(_, new_len, old_len)| new_len.saturating_add(*old_len))
        .sum();
    if crate::object_bound::travels(encoded.saturating_sub(exempt)) {
        return Ok(());
    }
    let alone: Vec<&(String, u64, u64)> = edit_text_carried
        .iter()
        .filter(|(_, new_len, old_len)| carried_over(*new_len) && !carried_over(*old_len))
        .collect();
    let named: Vec<&(String, u64, u64)> = if alone.is_empty() {
        edit_text_carried
            .iter()
            .filter(|(_, _, old_len)| !carried_over(*old_len))
            .collect()
    } else {
        alone
    };
    for (path, new_len, _) in named {
        too_large.push(FileTooLargeToShare {
            path: path.clone(),
            size: *new_len,
            bound,
            largest_file_that_travels: largest,
            kind: TooLargeKind::TextEdit,
        });
    }
    Ok(())
}

/// 0.73.0 part 6: whether the stored blob `blob_id` (a file's version before this commit) is itself over the bound. A blob that is not stored, or cannot be read, is not judged over it:
/// the note is a disclosure, and never the reason a commit is refused.
pub(super) fn blob_is_over_the_bound(object_store: &impl ObjectReader, blob_id: ObjectId) -> bool {
    let Ok(Some(bytes)) = read_file_blob_bytes_if_present(object_store, blob_id) else {
        return false;
    };
    let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    crate::object_bound::blob_encoded_len(size)
        .is_ok_and(|encoded| !crate::object_bound::travels(encoded))
}

/// 0.73.0 part 6: a binary file replaced (`ReplaceBinary`): noted only where the version before was within the bound. One over it already could not be shared, and the commit that took it in said
/// so. The version before is read only for a new version that is over the bound, and a note never refuses a commit: a blob that cannot be read is not judged.
pub(super) fn note_replaced_if_too_large(
    object_store: &impl ObjectReader,
    too_large: &mut Vec<FileTooLargeToShare>,
    old_blob_id: ObjectId,
    path: &str,
    new_len: usize,
) -> std::result::Result<(), AuthorError> {
    let new_len_u64 = u64::try_from(new_len).unwrap_or(u64::MAX);
    let new_over = !crate::object_bound::travels(
        crate::object_bound::blob_encoded_len(new_len_u64).map_err(AuthorError::Store)?,
    );
    if new_over && !blob_is_over_the_bound(object_store, old_blob_id) {
        note_if_too_large(too_large, path, new_len, TooLargeKind::ReplacedFile)?;
    }
    Ok(())
}

//! The branch the current-branch pointer **names**, and whether a branch is closed (0.64.0 Series 2c).
//!
//! [`super::current_branch`] answers with the default a command may use, and refuses a closed branch. `branch switch` needs the name of the
//! branch it is leaving even then: its files are what the worktree holds.

use prikk_error::Result;
use prikk_object::{ObjectType, RefStatePayload};

use super::{RefStore, malformed_pointer, validate_local_branch_ref};
use crate::foundation::layout::RepositoryLayout;
use crate::object_store::{FileObjectStore, ObjectReader};

/// The canonical name in `.prikk/current-branch`; `None` where there is no file. A file that holds no one valid local branch ref name
/// followed by a newline is a `Precondition` naming it.
pub(super) fn pointed_name(layout: &RepositoryLayout) -> Result<Option<String>> {
    let relative = layout.repository_relative(&layout.current_branch_path())?;
    let Some(bytes) = crate::foundation::fsutil::read_file_if_exists(
        layout.repository_mutation_root(),
        &relative,
    )?
    else {
        return Ok(None);
    };
    let text = match std::str::from_utf8(&bytes) {
        Ok(text) => text,
        Err(err) => {
            return Err(malformed_pointer(layout, format!("not UTF-8: {err}")));
        }
    };
    let Some(name) = text.strip_suffix('\n') else {
        return Err(malformed_pointer(layout, "no trailing newline".to_string()));
    };
    validate_local_branch_ref(name)
        .map(Some)
        .map_err(|err| malformed_pointer(layout, err.to_string()))
}

/// Whether local branch `ref_name` is published and closed. `false` where nothing is published under it.
pub(crate) fn branch_is_closed(layout: &RepositoryLayout, ref_name: &str) -> Result<bool> {
    let Some(ref_state_id) = RefStore::new(layout.clone()).read_current_ref_state_id(ref_name)?
    else {
        return Ok(false);
    };
    let envelope = FileObjectStore::new(layout.clone())
        .read_typed(ref_state_id, ObjectType::RefState)?
        .ok_or_else(|| crate::refs::missing_ref_state(layout, Some(ref_name), ref_state_id))?;
    Ok(
        RefStatePayload::decode_canonical(&envelope.canonical_payload, envelope.schema_version)?
            .closed,
    )
}

/// [`crate::ref_extension::ensure_ref_may_be_extended`] for a writer that publishes nothing itself (`commit` and `rollback-draft` queue): the ref's current RefState,
/// read now. A ref that has no RefState yet (an unborn branch) may be extended (0.65.0 Series 3, A1).
///
/// # Errors
///
/// The refusal for a closed branch, or the read's own error.
pub fn ensure_ref_not_closed(layout: &RepositoryLayout, ref_name: &str) -> Result<()> {
    if branch_is_closed(layout, ref_name)? {
        return Err(crate::ref_extension::branch_closed_refusal(ref_name));
    }
    Ok(())
}

/// The branch the current-branch pointer names, where that branch is closed: for `branch switch`, which leaves it, for the reports that name it, and
/// (0.67.0 A1) for a command that does not write to the branch, which reads it as with `--ref`. No writer defaults to a closed branch
/// ([`super::current_branch`]).
///
/// # Errors
///
/// The pointer or the branch it names cannot be read.
pub fn closed_current_branch(layout: &RepositoryLayout) -> Result<Option<String>> {
    Ok(match pointed_name(layout)? {
        Some(name) if branch_is_closed(layout, &name)? => Some(name),
        _ => None,
    })
}

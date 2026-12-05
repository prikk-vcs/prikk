//! 0.64.0 Series 2h: **the one permission rule.** `commit` records one thing about a file's permissions, whether anyone may execute it
//! (`0o100755` or `0o100644`), and nothing where the platform has no such mode. Every reader that judges *clean*, *unchanged* or
//! *modified* asks here, so none can call clean what `commit` would record, or report a difference it would not.

use std::path::Path;

use prikk_error::Result;
use prikk_object::{NodeKind, ObjectId};

use crate::foundation::fsutil::{
    MutationRoot, set_regular_file_mode_required, stat_file_state_if_exists,
    write_worktree_file_atomically,
};

/// The mode recorded for a regular file with no executable bit, and for a new file on a platform with no mode to observe.
pub(crate) const REGULAR_FILE_MODE: u32 = 0o100_644;
/// The mode recorded for a regular file with an executable bit.
pub(crate) const EXECUTABLE_FILE_MODE: u32 = 0o100_755;

/// A file as a state records it: its content, its kind and its mode.
pub(crate) type RecordedFile = (ObjectId, NodeKind, u32);

/// An observed `st_mode` as `commit` records it; `None` where there is no mode to observe (DC-87 §3.3/§4.3).
pub(crate) fn normalize_file_mode(observed: Option<u32>) -> Option<u32> {
    observed.map(|mode| {
        if mode & 0o111 != 0 {
            EXECUTABLE_FILE_MODE
        } else {
            REGULAR_FILE_MODE
        }
    })
}

/// Whether `commit` would record a permission change for a file observed as `observed` over a recorded `mode`.
pub(crate) fn mode_differs(observed: Option<u32>, mode: u32) -> bool {
    normalize_file_mode(observed).is_some_and(|observed| observed != mode)
}

/// The mode of the worktree file at `relative`, read as `commit`'s walk reads it. `None`: absent, or no mode to observe.
pub(crate) fn observed_file_mode(root: &MutationRoot, relative: &Path) -> Result<Option<u32>> {
    Ok(stat_file_state_if_exists(root, relative)?.and_then(|stat| stat.mode))
}

/// The same mode from metadata a caller already holds (not following a link). `None` too where `root`'s filesystem does not keep one.
pub(crate) fn mode_in(root: &MutationRoot, metadata: &std::fs::Metadata) -> Option<u32> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        root.keeps_modes().then(|| metadata.permissions().mode())
    }
    #[cfg(not(unix))]
    {
        let _ = (root, metadata);
        None
    }
}

/// The permission bits a writer gives a file whose recorded mode is `wanted`, where the file's bits now are `prior` (`None`: there is no file, or
/// no mode to read). **A writer never widens what the user narrowed** (0.64.0 Series 2i, W1):
///
/// - no file: the recorded mode's own bits (`0o755` or `0o644`), as a created file has always had;
/// - `wanted` executable: `x` is added to a class only where it can read the file (`u+x` where `u+r`, and the same for group and other);
/// - `wanted` plain: `x` is removed from all three;
/// - every other bit is the file's own.
pub(crate) fn bits_to_write(wanted: u32, prior: Option<u32>) -> u32 {
    let Some(prior) = prior else {
        return wanted & 0o7777;
    };
    let prior = prior & 0o7777;
    if wanted & 0o111 == 0 {
        return prior & !0o111;
    }
    let readable = (prior & 0o444) >> 2;
    prior | readable
}

/// Write `bytes` at `relative`, replacing what is there, and give the file the bits [`bits_to_write`] says: a replaced file keeps the permission
/// bits it had, other than the executable bit. The write is atomic (a new file, then a rename), so the new file is `0600` until its bits are set: a
/// run stopped between the two leaves it narrower than the user had it, never wider.
pub(crate) fn write_keeping_bits(
    root: &MutationRoot,
    relative: &Path,
    bytes: &[u8],
    wanted: u32,
) -> Result<()> {
    let prior = observed_file_mode(root, relative)?;
    write_worktree_file_atomically(root, relative, bytes)?;
    set_regular_file_mode_required(root, relative, bits_to_write(wanted, prior))
}

/// A file that already holds its bytes: **untouched** where its executable bit is already `wanted`'s (no `chmod`, no rewrite), and otherwise given the
/// bits [`bits_to_write`] says. Whether the writer may change it at all is for the plan (`mode_may_be_set`) to have said.
pub(crate) fn keep_or_set_bits(root: &MutationRoot, relative: &Path, wanted: u32) -> Result<()> {
    let observed = observed_file_mode(root, relative)?;
    if observed.is_some_and(|_| !mode_differs(observed, wanted)) {
        return Ok(());
    }
    set_regular_file_mode_required(root, relative, bits_to_write(wanted, observed))
}

/// Whether a writer may give a file that already holds the wanted bytes the `wanted` mode: nothing of the user's is lost.
///
/// So where the file's mode is already the wanted one, or is the one the state being replaced records (`prior`), or where the run is
/// finishing a stopped one (`stopped`) and the file is as that run's write left it: new, so not yet executable. Any other difference is a
/// change `commit` would record, and the writer refuses as it does for other content.
pub(crate) fn mode_may_be_set(
    observed: Option<u32>,
    wanted: u32,
    prior: impl IntoIterator<Item = u32>,
    stopped: bool,
) -> bool {
    !mode_differs(observed, wanted)
        || prior
            .into_iter()
            .any(|prior| !mode_differs(observed, prior))
        || (stopped
            && wanted == EXECUTABLE_FILE_MODE
            && normalize_file_mode(observed) == Some(REGULAR_FILE_MODE))
}

#[cfg(test)]
mod tests;

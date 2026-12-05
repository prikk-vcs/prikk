//! 0.64.0 Series 2h: **the one permission rule.** `commit` records one thing about a file's permissions, whether anyone may execute it
//! (`0o100755` or `0o100644`), and nothing where the platform has no such mode. Every reader that judges *clean*, *unchanged* or
//! *modified* asks here, so none can call clean what `commit` would record, or report a difference it would not.

use std::path::Path;

use prikk_error::Result;
use prikk_object::{NodeKind, ObjectId};

use crate::foundation::fsutil::{MutationRoot, stat_file_state_if_exists};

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

/// The same mode from metadata a caller already holds (not following a link).
pub(crate) fn mode_in(metadata: &std::fs::Metadata) -> Option<u32> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        Some(metadata.permissions().mode())
    }
    #[cfg(not(unix))]
    {
        let _ = metadata;
        None
    }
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
mod tests {
    use super::{EXECUTABLE_FILE_MODE, REGULAR_FILE_MODE, mode_differs, mode_may_be_set};

    /// Only the executable bit counts, and where there is no mode nothing differs. Perturb: compare the permission bits exactly, and the
    /// `0o100664` and `0o100600` rows go red.
    #[test]
    fn only_what_commit_records_differs() {
        for observed in [0o100_644, 0o100_664, 0o100_600] {
            assert!(
                !mode_differs(Some(observed), REGULAR_FILE_MODE),
                "{observed:o}"
            );
            assert!(
                mode_differs(Some(observed), EXECUTABLE_FILE_MODE),
                "{observed:o}"
            );
        }
        for observed in [0o100_755, 0o100_700, 0o100_654] {
            assert!(
                mode_differs(Some(observed), REGULAR_FILE_MODE),
                "{observed:o}"
            );
            assert!(
                !mode_differs(Some(observed), EXECUTABLE_FILE_MODE),
                "{observed:o}"
            );
        }
        assert!(!mode_differs(None, REGULAR_FILE_MODE));
        assert!(!mode_differs(None, EXECUTABLE_FILE_MODE));
    }

    /// A stopped write leaves a file not yet executable; it never leaves one executable that should not be.
    #[test]
    fn a_writer_sets_a_mode_only_where_nothing_of_the_users_is_lost() {
        let (plain, executable) = (Some(0o100_644), Some(0o100_755));
        assert!(!mode_may_be_set(executable, REGULAR_FILE_MODE, [], false));
        assert!(!mode_may_be_set(executable, REGULAR_FILE_MODE, [], true));
        assert!(!mode_may_be_set(plain, EXECUTABLE_FILE_MODE, [], false));
        assert!(mode_may_be_set(plain, EXECUTABLE_FILE_MODE, [], true));
        assert!(mode_may_be_set(
            executable,
            REGULAR_FILE_MODE,
            [EXECUTABLE_FILE_MODE],
            false
        ));
        assert!(mode_may_be_set(None, EXECUTABLE_FILE_MODE, [], false));
    }
}

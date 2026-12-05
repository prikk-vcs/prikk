//! 0.64.0 Series 2i (B1): **whether the filesystem under a root keeps an executable bit.** FAT and exFAT take a `chmod` and forget it, and
//! show every file with the mode the mount was given; a mode read there says nothing the user chose. Where it is not kept, a mode is
//! unobserved, as on Windows (`RootFileStat::mode` is `None`), and everything that reads one agrees without being asked.
//!
//! Judged by what the filesystem **does**, never by its name, and **nothing is stored** (a stored answer goes stale when a repository is
//! copied to another filesystem). **A reader writes nothing to ask it.**
//!
//! Only the worktree root is asked (`MutationRoot::observing_modes`): a command that reads no worktree file's mode makes no probe.
//!
//! 1. **A flip on an anonymous file** (Linux, `O_TMPFILE` in the root's directory): `fchmod` it to `0700`, see the bit; to `0600`, see it
//!    clear. The file has no name and is gone at close, so nothing is written to the directory; on a read-only mount it cannot be made and
//!    step 2 answers. This is the only step that cannot be fooled by a mount option (`fmask=0077` reads `0700` everywhere).
//! 2. **Otherwise, what prikk itself made:** `FORMAT` is created `0600`. Read back as `0600`, the filesystem kept it; as anything else, it
//!    did not (FAT reads `0644`, exFAT `0755`). A repository whose `FORMAT` cannot be read has no evidence, and keeps what 2h did: modes
//!    are observed.

use super::MutationRoot;

/// The answer for `root`'s filesystem. Called once per root; see `MutationRoot::keeps_modes`.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) fn probe(root: &MutationRoot) -> bool {
    #[cfg(target_os = "linux")]
    if let Some(answer) = flip_an_anonymous_file(root) {
        return answer;
    }
    what_prikk_made(root).unwrap_or(true)
}

/// Other Unix targets have a mode and no way here to ask; they are observed, as before.
#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
pub(super) fn probe(_root: &MutationRoot) -> bool {
    true
}

/// Windows has no executable bit to keep.
#[cfg(not(unix))]
pub(super) fn probe(_root: &MutationRoot) -> bool {
    false
}

#[cfg(target_os = "linux")]
fn flip_an_anonymous_file(root: &MutationRoot) -> Option<bool> {
    use rustix::fs::{self, Mode, OFlags};

    let directory = root.duplicate_directory().ok()?;
    // Not made (unsupported, read-only, no permission): no answer from here.
    let file = fs::openat(
        &directory.fd,
        ".",
        OFlags::TMPFILE | OFlags::RDWR | OFlags::CLOEXEC,
        Mode::RUSR | Mode::WUSR,
    )
    .ok()?;
    let owner_may_execute = |mode: u32| -> Option<bool> {
        fs::fchmod(&file, Mode::from_raw_mode(mode)).ok()?;
        Some(fs::fstat(&file).ok()?.st_mode & 0o100 != 0)
    };
    Some(owner_may_execute(0o700) == Some(true) && owner_may_execute(0o600) == Some(false))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn what_prikk_made(root: &MutationRoot) -> Option<bool> {
    use std::path::Path;

    use rustix::fs::{self, AtFlags};

    use super::directory::open_existing_directory_for_read;

    // Only the worktree root is asked (`MutationRoot::observing_modes`), and `.prikk` is in it.
    let Ok(Some(directory)) = open_existing_directory_for_read(root, Path::new(".prikk")) else {
        return None;
    };
    let stat = fs::statat(&directory.fd, "FORMAT", AtFlags::SYMLINK_NOFOLLOW).ok()?;
    Some(stat.st_mode & 0o777 == 0o600)
}

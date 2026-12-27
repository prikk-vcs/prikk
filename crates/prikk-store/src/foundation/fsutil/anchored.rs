//! Root-scoped filesystem mutation primitives. Every function here is a thin, **unconditional** call
//! through the durability contract (DC-76, `super::contract::DurabilityContract`) — the guarantee
//! each one provides is stated on the trait method it calls, not repeated here. `Linux`
//! (`linux::LinuxDurability`), `Macos` (`macos::MacosDurability`, DC-81), `Windows`
//! (`windows::WindowsDurability`, DC-87 Stage 2), and `NoDurability` (`none::NoDurability`, every
//! method an "unsupported" error, for every remaining target) are the implementors.
//! `ACTIVE_DURABILITY` below is the single gated constant that picks among them; no `target_os` gate
//! appears at any call site in this file (DC-82's bar) — a further platform is one more `#[cfg]` arm
//! on `ACTIVE_DURABILITY`, not one more arm at every one of these nine functions.

use std::path::Path;

use prikk_error::{PrikkError, Result};

mod directory;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
mod failpoints;
mod held_directories;
mod keeps_modes;
#[cfg(test)]
pub(crate) mod keeps_modes_test;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(
    all(test, not(target_os = "windows")),
    not(any(target_os = "linux", target_os = "macos", target_os = "windows"))
))]
mod none;
mod read;
mod regular;
#[cfg(test)]
pub(crate) mod whole_read_guard;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
mod windows_authority;

pub(crate) use directory::MutationRoot;
pub(crate) use held_directories::DirectoryHold;
#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
pub(crate) use read::opens_for_range_read_for_test;
#[cfg(test)]
pub(crate) use read::read_tally;
pub(crate) use read::{
    ChangeStamp, EntryKind, FileIdentity, KeptRangeReader, RootDirEntry, RootFileStat,
    inspect_entry, list_directory, read_file_if_exists, read_file_range_if_exists,
    read_file_required, stat_file_content_state_if_exists, stat_file_identity_if_exists,
    stat_file_state_if_exists, tolerating_a_path_that_holds_no_regular_file,
};
#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
pub(crate) use regular::append_pieces;

use crate::foundation::fsutil::contract::DurabilityContract;
#[cfg(target_os = "linux")]
pub(in crate::foundation::fsutil) use linux::LinuxDurability;
#[cfg(target_os = "macos")]
pub(in crate::foundation::fsutil) use macos::MacosDurability;
#[cfg(any(
    all(test, not(target_os = "windows")),
    not(any(target_os = "linux", target_os = "macos", target_os = "windows"))
))]
pub(in crate::foundation::fsutil) use none::NoDurability;
#[cfg(target_os = "windows")]
pub(in crate::foundation::fsutil) use windows::WindowsDurability;

#[cfg(all(test, target_os = "windows"))]
pub(in crate::foundation::fsutil) use failpoints::set_anchor_verification_barrier as set_anchor_verification_barrier_for_test;
#[cfg(all(
    test,
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
pub(in crate::foundation::fsutil) use failpoints::set_directory_create_barrier as set_directory_create_barrier_for_test;
#[cfg(all(
    test,
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
pub(crate) use failpoints::{Point as TestFailPoint, fail_once as fail_once_for_test};
// DC-98: `windows/tests.rs::object_write_sync_failure_retains_and_classifies_windows` needs a
// specific skip-count -- `RequiredFileSync` at skip 0 (container append's own sync) and skip 1
// (index append's own sync), the same two ordinals `caller_tests::sync_matrix`'s Unix original
// uses. Confirmed identical on Windows by a probe (`.git-exclude/reviewed/DC-98-stage-2-followups-\
// ruling-v1.md` §2, CI run `31983187612`) before this widening, not assumed from the call graph.
#[cfg(all(
    test,
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
pub(crate) use failpoints::armed as failpoint_armed_for_test;
#[cfg(all(
    test,
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
pub(crate) use failpoints::clear as clear_failpoint_for_test;
#[cfg(all(
    test,
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
pub(crate) use failpoints::fail_after as fail_after_for_test;
// 0.55.0 step 3 Part 2: the instrument's only caller, `caller_tests::sync_count`, is itself gated
// `cfg(all(test, any(target_os = "linux", target_os = "macos")))` (`fsutil.rs`'s own comment on
// that module explains why: the two sync-shaped `Point`s this instrument cares about beyond
// `RequiredFileSync` have no Windows counterpart). Matching that gate exactly here, rather than
// including `windows`, is what keeps this re-export from reading as dead code on that target.
#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
pub(crate) use failpoints::directory_sync_call_count_for_test;
#[cfg(all(
    feature = "test-support",
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
pub(crate) use failpoints::process_sync_calls;
#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
pub(crate) use failpoints::reset_sync_call_count_for_test;
#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
pub(crate) use failpoints::sync_call_count_for_test;

/// The one gated symbol DC-82 exists to introduce: picks the active `DurabilityContract`
/// implementor for this build. Every function below calls through it unconditionally.
#[cfg(target_os = "linux")]
const ACTIVE_DURABILITY: LinuxDurability = LinuxDurability;
#[cfg(target_os = "macos")]
const ACTIVE_DURABILITY: MacosDurability = MacosDurability;
#[cfg(target_os = "windows")]
const ACTIVE_DURABILITY: WindowsDurability = WindowsDurability;
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
const ACTIVE_DURABILITY: NoDurability = NoDurability;

/// **Name the file an i/o failure was about** (0.68.0 Series 3 W2): an error that came from the operating system (`PrikkError::from(std::io::Error)`, with its kind) says *Permission denied*
/// and nothing of where, as `create_new_file_required` found for a file it creates; it takes the same form, `<path>: <error>`. The path is the whole one (the root's own path and the
/// relative one the caller named), the one a person can act on; where the root cannot say it, the relative one. An error that already carries the path, or one that has no kind (the ones
/// prikk states itself), is left as it is.
fn naming_the_file<'a>(
    root: &'a MutationRoot,
    relative: &'a Path,
) -> impl FnOnce(PrikkError) -> PrikkError + 'a {
    move |error| match error {
        PrikkError::Io {
            kind: Some(kind),
            context,
        } => {
            let shown = shown_path(root, relative);
            // "Already names it" is the whole path, or the relative one followed by `: ` (0.72.0: a bare `contains` of a short relative name such as `d` is true of *Permission denied*).
            let context = if context.contains(&shown)
                || context.contains(&format!("{}: ", relative.display()))
            {
                context
            } else {
                format!("{shown}: {context}")
            };
            PrikkError::Io {
                kind: Some(kind),
                context,
            }
        }
        other => other,
    }
}

/// The whole path of `relative` under `root`, as a person can act on it: the root's own path and the relative one the caller named; where the root cannot say it, the relative one.
fn shown_path(root: &MutationRoot, relative: &Path) -> String {
    root.fallback_path(relative)
        .unwrap_or_else(|_| relative.to_path_buf())
        .display()
        .to_string()
}

/// **The integrity error of a path that is not a regular file** (a directory, a socket, a device where a file belongs), **naming the whole path** in the form `<path>: <error>` (0.68.0
/// Series 3b). `what` says what was being done to it (`read`, `stat`, `mutation`). One place makes it, so no site can leave the path out.
#[cfg(not(target_os = "windows"))]
fn not_a_regular_file(what: &str, root: &MutationRoot, relative: &Path) -> PrikkError {
    PrikkError::Integrity(format!(
        "{}: {what} target is not a regular file",
        shown_path(root, relative)
    ))
}

/// Write mutable metadata through a unique same-directory temporary file. **A failure names the destination file**, whichever step of the write it was (the temporary file in a directory
/// this user cannot write, the write, a sync, the rename).
pub(crate) fn write_file_atomically(
    root: &MutationRoot,
    relative: &Path,
    bytes: &[u8],
) -> Result<()> {
    ACTIVE_DURABILITY
        .atomic_replace(root, relative, bytes)
        .map_err(naming_the_file(root, relative))
}

/// Write a worktree file through its retained worktree-root authority.
pub(crate) fn write_worktree_file_atomically(
    root: &MutationRoot,
    relative: &Path,
    bytes: &[u8],
) -> Result<()> {
    write_file_atomically(root, relative, bytes)
}

/// Append bytes, sync the file, and always re-establish retained-parent durability.
pub(crate) fn append_file_required(
    root: &MutationRoot,
    relative: &Path,
    bytes: &[u8],
) -> Result<()> {
    ACTIVE_DURABILITY.durable_append(root, relative, bytes)
}

/// Append to a derived file whose loss reads as a miss, syncing nothing (`DurabilityContract::append_without_sync`).
pub(crate) fn append_cache_file(root: &MutationRoot, relative: &Path, bytes: &[u8]) -> Result<()> {
    ACTIVE_DURABILITY
        .append_without_sync(root, relative, bytes)
        .map_err(naming_the_file(root, relative))
}

/// [`append_file_required`], returning the file's length immediately before the append -- read from the descriptor the bytes are
/// appended to, never by reading the file (`DurabilityContract::durable_append_reporting_offset`). The caller holds the lock that makes
/// that length the record's offset.
pub(crate) fn append_file_reporting_offset_required(
    root: &MutationRoot,
    relative: &Path,
    bytes: &[u8],
) -> Result<u64> {
    ACTIVE_DURABILITY.durable_append_reporting_offset(root, relative, bytes)
}

/// [`append_file_reporting_offset_required`] of `head` then `body`, appended as one vectored write: the two pieces are never copied
/// into one buffer where the platform can write them apart (`DurabilityContract::durable_append_pair_reporting_offset`).
pub(crate) fn append_file_pair_reporting_offset_required(
    root: &MutationRoot,
    relative: &Path,
    head: &[u8],
    body: &[u8],
) -> Result<u64> {
    ACTIVE_DURABILITY.durable_append_pair_reporting_offset(root, relative, head, body)
}

/// 0.71.0 Series 3b: [`append_file_pair_reporting_offset_required`] **without its wait**. The caller owes [`sync_appended_file_required`] on the same file before anything names the record.
pub(crate) fn append_file_pair_reporting_offset_unsynced(
    root: &MutationRoot,
    relative: &Path,
    head: &[u8],
    body: &[u8],
) -> Result<u64> {
    ACTIVE_DURABILITY.append_pair_reporting_offset_without_sync(root, relative, head, body)
}

/// 0.71.0 Series 3b: the one wait for the unsynced appends made to `relative` (`DurabilityContract::sync_appended_file`).
pub(crate) fn sync_appended_file_required(root: &MutationRoot, relative: &Path) -> Result<()> {
    ACTIVE_DURABILITY.sync_appended_file(root, relative)
}

/// RFC 168 §3.3, the pointer and `ref-name` writer (RFC 166 D1): empty the file, then append the bytes, both in place and both
/// flushed. A torn state is an empty or short value, which the readers already refuse. An absent file (a repository created
/// before the file existed) is created exclusively, the one new-name case.
pub(crate) fn rewrite_in_place_or_create_required(
    root: &MutationRoot,
    relative: &Path,
    bytes: &[u8],
) -> Result<()> {
    if read_file_range_if_exists(root, relative, 0, 0)?.is_none() {
        return Ok(create_new_file_required(root, relative, bytes)?);
    }
    truncate_file_empty_required(root, relative)?;
    append_file_required(root, relative, bytes)
}

/// Durably overwrite bytes of an existing regular file in place, at `offset` (RFC 168 §3.3): no rename, no new name, one code path
/// on every platform.
pub(crate) fn overwrite_in_place_required(
    root: &MutationRoot,
    relative: &Path,
    offset: u64,
    bytes: &[u8],
) -> Result<()> {
    ACTIVE_DURABILITY.durable_overwrite(root, relative, offset, bytes)
}

/// Truncate an existing regular file to a retained length and sync its parent.
pub(crate) fn truncate_existing_file_required(
    root: &MutationRoot,
    relative: &Path,
    len: u64,
) -> Result<()> {
    ACTIVE_DURABILITY.durable_truncate(root, relative, len)
}

/// Set an existing regular file's mode bits (DC-73: worktree materialization needs to write the
/// mode a `CreateFile`/`ChangePerm` operation recorded, not whatever the anchored create primitive
/// defaults new files to). No-follow, matching every other anchored open — a symlink at the final
/// component is refused rather than chmod'd through.
pub(crate) fn set_regular_file_mode_required(
    root: &MutationRoot,
    relative: &Path,
    mode: u32,
) -> Result<()> {
    // Where the filesystem forgets a `chmod`, no mode is written (it would be ignored or refused), as on Windows.
    if !root.keeps_modes() {
        return Ok(());
    }
    ACTIVE_DURABILITY.set_permission_bits(root, relative, mode)
}

/// Create or truncate a regular file, then sync it and its retained parent.
pub(crate) fn truncate_file_empty_required(root: &MutationRoot, relative: &Path) -> Result<()> {
    ACTIVE_DURABILITY.durable_truncate_to_empty(root, relative)
}

/// Create a **lock file** exclusively: the body written and the file synced, **no directory sync** (0.59.0 P5b3a, option C; the contract method's doc says
/// why). The error shape is [`create_new_file_required`]'s: "already exists" as it is, every other failure naming the file.
pub(crate) fn create_lock_file_required(
    root: &MutationRoot,
    relative: &Path,
    bytes: &[u8],
) -> std::io::Result<()> {
    ACTIVE_DURABILITY
        .create_exclusive_without_directory_sync(root, relative, bytes)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                error
            } else {
                std::io::Error::new(error.kind(), format!("{}: {error}", relative.display()))
            }
        })
}

/// Create, write, and durably publish an exclusive regular file.
pub(crate) fn create_new_file_required(
    root: &MutationRoot,
    relative: &Path,
    bytes: &[u8],
) -> std::io::Result<()> {
    ACTIVE_DURABILITY
        .create_exclusive(root, relative, bytes)
        .map_err(|error| {
            // "Already exists" is the answer callers act on and is passed through as it is. Every other
            // failure names the file: a bare "Access is denied. (os error 5)" did not, and a failed CI
            // run could not say which file it was about. The kind is kept.
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                error
            } else {
                std::io::Error::new(error.kind(), format!("{}: {error}", relative.display()))
            }
        })
}

/// Remove a file and sync the exact parent handle that owned the unlink.
pub(crate) fn remove_file_required(root: &MutationRoot, relative: &Path) -> Result<()> {
    remove_file_if_present_required(root, relative).map(|_| ())
}

/// Remove a file if present and sync its exact parent even for observed absence.
pub(crate) fn remove_file_if_present_required(
    root: &MutationRoot,
    relative: &Path,
) -> Result<bool> {
    ACTIVE_DURABILITY.remove_if_present(root, relative)
}

/// Remove an empty directory if present and sync its exact parent (0.59.0 step G2e). A directory that holds anything is an error.
pub(crate) fn remove_empty_directory_if_present_required(
    root: &MutationRoot,
    relative: &Path,
) -> Result<bool> {
    ACTIVE_DURABILITY.remove_empty_directory_if_present(root, relative)
}

/// Release a **lock file** where a destructor cannot report the result: the unlink, **no sync** (0.59.0 P5b3a, option C).
pub(crate) fn remove_lock_file_best_effort(root: &MutationRoot, relative: &Path) {
    let _ = ACTIVE_DURABILITY.remove_if_present_without_sync(root, relative);
}

/// Remove a worktree file through its retained worktree-root authority.
pub(crate) fn remove_worktree_file_required(root: &MutationRoot, relative: &Path) -> Result<()> {
    remove_file_required(root, relative)
}

/// Ensure a relative directory tree exists, durably, tolerating a concurrent creator (G8).
pub(crate) fn ensure_directory_required(root: &MutationRoot, relative: &Path) -> Result<()> {
    ACTIVE_DURABILITY.ensure_directory(root, relative)
}

/// Durably confirm that `relative` — an existing regular file — is recorded in its containing
/// directory (DC-88). `relative` names the entry to confirm, not the directory to sync.
pub(crate) fn sync_directory_required(root: &MutationRoot, relative: &Path) -> Result<()> {
    ACTIVE_DURABILITY.durable_directory_entry(root, relative)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn io_error(error: rustix::io::Errno) -> PrikkError {
    PrikkError::from(std::io::Error::from(error))
}

/// **The one place a file reaches the platform's sync** (0.58.0 P1): `fsync` on Linux, `fcntl(F_FULLFSYNC)` on macOS (what
/// `std`'s `sync_all` calls there), `FlushFileBuffers` on Windows. Every durable write in this crate syncs a file through
/// here, so the test-only counter (`failpoints::sync_call_count_for_test`) counts at the primitive and a new caller cannot be
/// missed. A directory reaches the platform's sync in one place too: `AnchoredDirectory::sync`. In a build that is neither
/// `cfg(test)` nor `test-support` the count line does not exist, and this is `file.sync_all()`.
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn sync_file(file: &std::fs::File) -> std::io::Result<()> {
    #[cfg(any(test, feature = "test-support"))]
    failpoints::count_sync_call(false);
    file.sync_all()
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn prikk_to_io(error: PrikkError) -> std::io::Error {
    std::io::Error::other(error.to_string())
}

/// Shared by `directory.rs`'s `PathOnlyAuthority` (`MutationRoot::ensure_root`'s fallback,
/// unrelated to the durability dispatch above) and `none::NoDurability` (every method). Gated to
/// match both callers' own gate exactly — visible in test builds on every target that is not
/// Windows (Windows has its own real authority and implementor, in test builds too), and for real
/// on every target that is none of Linux, macOS, or Windows.
#[cfg(any(
    all(test, not(target_os = "windows")),
    not(any(target_os = "linux", target_os = "macos", target_os = "windows"))
))]
fn unsupported_mutation<T>() -> Result<T> {
    Err(PrikkError::Io {
        kind: None,
        context: "repository mutation requires Linux, macOS, or Windows root-scoped filesystem \
         capabilities"
            .to_string(),
    })
}

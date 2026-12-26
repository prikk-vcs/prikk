//! The Windows implementation of the durability contract (DC-87 Stage 2, design-v1.md §2-§4).
//!
//! **G1 (root-anchored, no-follow resolution), what it holds and what it does not.** Every path
//! this module resolves is walked one component at a time (`directory.rs`'s
//! `WindowsAuthority`/`prepare_windows_directory_required`/`open_existing_windows_directory_required`),
//! each component opened with `FILE_FLAG_OPEN_REPARSE_POINT` and checked for the
//! `FILE_ATTRIBUTE_REPARSE_POINT` bit before being treated as a plain directory or file. A reparse
//! point already in place when a component is opened is detected and refused, unconditionally.
//! **What this does not close**: the walk is not handle-anchored between steps the way `openat` is
//! on Linux/macOS -- there is no Win32 primitive that resolves a child by name against an
//! already-open directory handle, and the identity check that would substitute for one
//! (`file_index`/`volume_serial_number`) is behind the unstable `windows_by_handle` feature. A
//! concurrent local process that replaces a component *after* this module's check and *before* the
//! next component's open is not detected -- one precise window, requiring a concurrent local
//! attacker, documented in `docs/src/reference/platform-support.md` and accepted there on the
//! condition that it be stated rather than elided (`prerequisite-ruling-v1.md` §4.1).
//!
//! **`FILE_SHARE_DELETE` is a whole-backend rule, enforced in one place.** [`open_no_follow`] is
//! the only function in this module that calls `CreateFile` (via `std::fs::OpenOptions`), and it
//! always requests `FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE` -- matching `std`'s own
//! documented default, stated explicitly here rather than relied on implicitly, so a future call
//! site cannot narrow it by omission. Without it, [`remove_if_present`](DurabilityContract::remove_if_present)'s
//! guarantee is false on Windows: `DeleteFileW` fails against a file another handle holds open
//! without that flag, unlike POSIX `unlink`, which never fails for that reason.
//!
//! **Two documented no-ops.** [`set_permission_bits`](DurabilityContract::set_permission_bits) and
//! [`durable_directory_entry`](DurabilityContract::durable_directory_entry) are each `Ok(())` with
//! no filesystem effect -- see their own doc comments below for exactly why each is safe rather
//! than merely silent.
//!
//! **One weaker-guarantee method, documented rather than approximated.**
//! [`atomic_replace`](DurabilityContract::atomic_replace) rests on rename semantics Windows does
//! not provide identically to POSIX -- see its own doc comment for the specific gap and why it is
//! acceptable given today's callers.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use prikk_error::{PrikkError, Result};

use super::directory::{
    MutationRoot, open_existing_windows_directory_required, prepare_windows_directory_required,
};
use super::regular::{required_file_name, required_parent};
use super::{failpoints, prikk_to_io};
use crate::foundation::fsutil::contract::DurabilityContract;
use crate::foundation::fsutil::{ChangeStamp, temporary_path};

/// `CreateFile`'s `dwFlagsAndAttributes` bit required to obtain a handle to a directory at all
/// (Microsoft Learn, `CreateFileA`, `dwFlagsAndAttributes`: *"You must set this flag to obtain a
/// handle to a directory."*), value `0x02000000`.
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
/// Same reference: land on a reparse point itself rather than transparently following it, value
/// `0x00200000`.
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
/// Microsoft Learn, "File Attribute Constants (WinNT.h)": *"A file or directory that has an
/// associated reparse point, or a file that is a symbolic link."*, value `0x00000400`.
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
/// Same `CreateFileA` reference, `dwShareMode` table: `FILE_SHARE_READ` (`0x00000001`) |
/// `FILE_SHARE_WRITE` (`0x00000002`) | `FILE_SHARE_DELETE` (`0x00000004`). This matches `std`'s own
/// documented default share mode -- stated explicitly so it cannot be narrowed by omission at any
/// call site, since [`open_no_follow`] is the only place a share mode is chosen.
const SHARE_READ_WRITE_DELETE: u32 = 0x0000_0001 | 0x0000_0002 | 0x0000_0004;

/// The `kind` is kept (0.67.0 Series 3 fix 2): `PrikkError::Io` says it is `Some` when the value was built from a real `std::io::Error`, and
/// `refusal::init_error` decides `init`'s refusals by it. Dropping it printed a plain `i/o error` here for what Linux and macOS name.
fn io_error(path: &Path, error: io::Error) -> PrikkError {
    PrikkError::Io {
        kind: Some(error.kind()),
        context: format!("{}: {error}", path.display()),
    }
}

/// The single open primitive every operation in this module funnels through -- the enforcement
/// point for `FILE_SHARE_DELETE` (module doc) and for `FILE_FLAG_OPEN_REPARSE_POINT` (no
/// transparent reparse-point following at the component being opened). `for_directory` adds
/// `FILE_FLAG_BACKUP_SEMANTICS`, required to obtain a directory handle via `CreateFile` at all.
///
/// DC-98 Stage 2, classification row #3: this is also the one Windows boundary `required_open`
/// injects at -- every mutation *and* read open funnels here, unlike Unix's several separate
/// `required_open` call sites (`directory.rs`, `regular.rs`, `read.rs`). One injection point
/// covers what Unix expresses as many; see `windows/tests.rs` for the call-ordinal discipline this
/// collapsing requires of any ported test (`.git-exclude/reviewed/DC-98-stage-2-classification-ruling-v1.md`
/// §3).
fn open_no_follow(path: &Path, options: &mut OpenOptions, for_directory: bool) -> io::Result<File> {
    let mut flags = FILE_FLAG_OPEN_REPARSE_POINT;
    if for_directory {
        flags |= FILE_FLAG_BACKUP_SEMANTICS;
    }
    failpoints::required_open().map_err(prikk_to_io)?;
    options
        .share_mode(SHARE_READ_WRITE_DELETE)
        .custom_flags(flags)
        .open(path)
}

fn is_reparse_point(metadata: &std::fs::Metadata) -> bool {
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

fn open_directory_handle(path: &Path) -> io::Result<File> {
    open_no_follow(path, OpenOptions::new().read(true), true)
}

fn validate_directory_not_reparse_point(file: &File, path: &Path) -> Result<()> {
    let metadata = file.metadata().map_err(|error| io_error(path, error))?;
    if is_reparse_point(&metadata) {
        return Err(PrikkError::Io {
            kind: None,
            context: format!(
                "refusing to resolve through a reparse point: {}",
                path.display()
            ),
        });
    }
    if !metadata.is_dir() {
        return Err(PrikkError::Io {
            kind: None,
            context: format!("expected a directory: {}", path.display()),
        });
    }
    Ok(())
}

/// Open `path` as a directory handle, refusing a reparse point or non-directory. Component-level
/// building block for `windows_authority.rs`'s `WindowsAuthority`. Returns the validated handle
/// (rather than discarding it) so a caller that needs this component's identity -- only the final
/// component of a walk, per DC-96 -- can read it from the same open, not a second one.
pub(super) fn open_directory_no_follow(path: &Path) -> Result<File> {
    let file = open_directory_handle(path).map_err(|error| io_error(path, error))?;
    validate_directory_not_reparse_point(&file, path)?;
    Ok(file)
}

/// Read `file`'s identity (DC-96) -- the `windows.rs`-local wrapper around `prikk_ffi::identity_of`
/// that also attaches `path` to any I/O error, matching every other function in this module.
pub(super) fn identity_no_follow(file: &File, path: &Path) -> Result<prikk_ffi::FileIdentity> {
    prikk_ffi::identity_of(file).map_err(|error| io_error(path, error))
}

/// `open_directory_no_follow`, but `None` (not an error) when `path` does not exist.
pub(super) fn stat_directory_no_follow(path: &Path) -> Result<Option<()>> {
    match open_directory_handle(path) {
        Ok(file) => {
            validate_directory_not_reparse_point(&file, path)?;
            Ok(Some(()))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_error(path, error)),
    }
}

/// Open or create `path` as a directory, tolerating a concurrent creator (G8) the same way
/// `AnchoredDirectory::ensure_child` does on Unix: try the open first, create only on `NotFound`,
/// and treat a create-time `AlreadyExists` as the concurrent winner rather than an error. Returns
/// the validated handle for the same reason `open_directory_no_follow` does.
///
/// DC-98 Stage 2, classification rows #1/#2: `failpoints::directory_create` and
/// `failpoints::wait_at_directory_create` sit at the same position as Linux/macOS's own
/// `AnchoredDirectory::ensure_child` -- immediately before the create syscall, on the `NotFound`
/// branch -- so a genuine two-thread race can be forced here the same way G8's Unix control does.
pub(super) fn ensure_directory_component_no_follow(path: &Path) -> Result<File> {
    match open_directory_handle(path) {
        Ok(file) => {
            validate_directory_not_reparse_point(&file, path)?;
            Ok(file)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            failpoints::directory_create()?;
            failpoints::wait_at_directory_create();
            match fs::create_dir(path) {
                Ok(()) => open_directory_no_follow(path),
                Err(create_error) if create_error.kind() == io::ErrorKind::AlreadyExists => {
                    open_directory_no_follow(path)
                }
                Err(create_error) => Err(io_error(path, create_error)),
            }
        }
        Err(error) => Err(io_error(path, error)),
    }
}

/// Coarse classification of a resolved entry, for `read.rs`'s `WindowsReader::inspect_entry`/
/// `list_directory`. Any reparse point classifies as `ReparsePoint` regardless of its specific tag
/// (junction, mount point, or symbolic link) -- distinguishing them needs the reparse tag itself
/// (`FSCTL_GET_REPARSE_POINT`), a raw `DeviceIoControl` call this design does not need and does not
/// take: every caller of this classification treats "some kind of indirection" as the thing to not
/// silently follow, the same coarseness `EntryKind::Symlink` already has on the caller side.
pub(super) enum RawKind {
    File,
    Directory,
    ReparsePoint,
    Other,
}

/// Classify `path`'s final component without following it, `None` (not an error) when absent.
pub(super) fn classify_no_follow(path: &Path) -> Result<Option<RawKind>> {
    match open_no_follow(path, OpenOptions::new().read(true), true) {
        Ok(file) => {
            let metadata = file.metadata().map_err(|error| io_error(path, error))?;
            let kind = if is_reparse_point(&metadata) {
                RawKind::ReparsePoint
            } else if metadata.is_dir() {
                RawKind::Directory
            } else if metadata.is_file() {
                RawKind::File
            } else {
                RawKind::Other
            };
            Ok(Some(kind))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_error(path, error)),
    }
}

/// Stat `path`'s final component without reading its content, `None` when absent, with its change stamp read from the same handle (no second open).
/// Refuses a reparse point or non-file the same way `open_existing_file_no_follow` does, since a
/// stat that silently accepted either would be a weaker guarantee than the read path gives.
pub(super) fn stat_file_no_follow(
    path: &Path,
) -> Result<Option<(std::fs::Metadata, Option<ChangeStamp>)>> {
    match open_existing_file_no_follow(path, OpenOptions::new().read(true))? {
        Some(file) => Ok(Some((
            file.metadata().map_err(|error| io_error(path, error))?,
            change_stamp(&file),
        ))),
        None => Ok(None),
    }
}

/// The change time (`FILE_BASIC_INFO::ChangeTime`, moved to the Unix epoch) and the file's identity. `None` where either cannot be read.
fn change_stamp(file: &File) -> Option<ChangeStamp> {
    /// Seconds from 1601-01-01 to 1970-01-01.
    const EPOCH_DIFFERENCE_SECS: i64 = 11_644_473_600;
    let ticks = prikk_ffi::change_time_of(file).ok()?;
    let (volume, identity) = match prikk_ffi::identity_of(file).ok()? {
        prikk_ffi::FileIdentity::Id128 {
            volume_serial_number,
            file_id,
        } => (volume_serial_number, u128::from_le_bytes(file_id)),
        prikk_ffi::FileIdentity::Id64 {
            volume_serial_number,
            file_index,
        } => (u64::from(volume_serial_number), u128::from(file_index)),
    };
    Some(ChangeStamp {
        secs: ticks.div_euclid(10_000_000) - EPOCH_DIFFERENCE_SECS,
        nanos: u32::try_from(ticks.rem_euclid(10_000_000) * 100).ok()?,
        volume,
        file: identity,
    })
}

/// Open an existing regular file, no-follow, refusing a reparse point or non-file. `None` (not an
/// error) when `path` does not exist -- the shape every caller here needs, since "does the entry
/// exist" and "is it the right shape" are different questions with different callers.
pub(super) fn open_existing_file_no_follow(
    path: &Path,
    options: &mut OpenOptions,
) -> Result<Option<File>> {
    match open_no_follow(path, options, false) {
        Ok(file) => {
            let metadata = file.metadata().map_err(|error| io_error(path, error))?;
            if is_reparse_point(&metadata) {
                return Err(PrikkError::Io {
                    kind: None,
                    context: format!("refusing to open a reparse point: {}", path.display()),
                });
            }
            if !metadata.is_file() {
                return Err(PrikkError::Io {
                    kind: None,
                    context: format!("expected a regular file: {}", path.display()),
                });
            }
            Ok(Some(file))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_error(path, error)),
    }
}

fn required_existing_file_no_follow(path: &Path, options: &mut OpenOptions) -> Result<File> {
    open_existing_file_no_follow(path, options)?.ok_or_else(|| PrikkError::Io {
        kind: None,
        context: format!("required file is absent: {}", path.display()),
    })
}

fn resolved_existing_path(root: &MutationRoot, relative: &Path) -> Result<PathBuf> {
    let parent = required_parent(relative)?;
    let name = required_file_name(relative)?;
    let resolved_parent = open_existing_windows_directory_required(root, parent)?;
    Ok(resolved_parent.join(name))
}

fn resolved_prepared_path(root: &MutationRoot, relative: &Path) -> Result<PathBuf> {
    let parent = required_parent(relative)?;
    let name = required_file_name(relative)?;
    let resolved_parent = prepare_windows_directory_required(root, parent)?;
    Ok(resolved_parent.join(name))
}

/// The Windows durability contract implementation. Zero-sized, matching
/// `LinuxDurability`/`MacosDurability`/`NoDurability`'s shape exactly.
pub(in crate::foundation::fsutil) struct WindowsDurability;

impl DurabilityContract for WindowsDurability {
    fn atomic_replace(&self, root: &MutationRoot, relative: &Path, bytes: &[u8]) -> Result<()> {
        // Weaker guarantee, documented rather than approximated (design-v1.md §3.2): `ReplaceFileW`
        // has three documented partial-completion error codes and `REPLACEFILE_WRITE_THROUGH` is
        // documented "not supported"; `MOVEFILE_WRITE_THROUGH`'s same-volume durability guarantee
        // was investigated to three independent primary sources and found genuinely undeterminable
        // (`narrow-round-ruling-v1.md` §1). `std::fs::rename` is used with no durability lever
        // asserted -- content is written and flushed before the rename, but the rename itself is
        // not claimed durable on return. **Acceptable for the rebuildable callers** (`commit_index.rs`,
        // `lifecycle_cache.rs`, and the object index's own rebuilt install in `foundation/index.rs`,
        // RFC 162 rule 1: a reader falls back to scanning the containers when it is missing or
        // damaged), whose absence or corruption after an interrupted replace changes no result.
        // **Not equally true of the recovery files** `wal.rs::save_removed_bytes`,
        // `refs/pointer_index.rs`'s own copy, and `foundation/index.rs::save_lost_ids` write through
        // this same path (RFC 162 rule 3's "a repair keeps every byte it removes"; each caller's own
        // repair only proceeds after this call returns `Ok`, so nothing is ever truncated or dropped
        // without an attempted save first) -- but on Windows this call's own durability is weaker than
        // that promise: `durability-recovery.md` states the caveat. If a future caller puts
        // durability-bearing state behind this method that a crash losing it would make unsafe (not
        // merely a weaker forensic record), this comment -- not the reader's expectations -- is what
        // has to change.
        let parent = required_parent(relative)?;
        let name = required_file_name(relative)?;
        let resolved_parent = prepare_windows_directory_required(root, parent)?;
        let destination = resolved_parent.join(name);
        let temp_path = temporary_path(relative, root.writer_token())?;
        let temp_name = required_file_name(&temp_path)?;
        let temp_full = resolved_parent.join(temp_name);
        let mut file = open_no_follow(
            &temp_full,
            OpenOptions::new().write(true).create(true).truncate(true),
            false,
        )
        .map_err(|error| io_error(&temp_full, error))?;
        file.write_all(bytes)
            .map_err(|error| io_error(&temp_full, error))?;
        failpoints::mutable_file_sync()?;
        super::sync_file(&file).map_err(|error| io_error(&temp_full, error))?;
        drop(file);
        failpoints::mutable_rename()?;
        fs::rename(&temp_full, &destination).map_err(|error| io_error(&destination, error))
    }

    fn durable_append_reporting_offset(
        &self,
        root: &MutationRoot,
        relative: &Path,
        bytes: &[u8],
    ) -> Result<u64> {
        let path = resolved_existing_path(root, relative)?;
        let mut file = required_existing_file_no_follow(&path, OpenOptions::new().append(true))?;
        // The length before the append, from the handle the record is appended to (see the trait method's doc).
        let offset = file
            .metadata()
            .map_err(|error| io_error(&path, error))?
            .len();
        failpoints::append_write()?;
        file.write_all(bytes)
            .map_err(|error| io_error(&path, error))?;
        failpoints::required_file_sync()?;
        super::sync_file(&file).map_err(|error| io_error(&path, error))?;
        Ok(offset)
    }

    fn append_pair_reporting_offset_without_sync(
        &self,
        root: &MutationRoot,
        relative: &Path,
        head: &[u8],
        body: &[u8],
    ) -> Result<u64> {
        let path = resolved_existing_path(root, relative)?;
        let mut file = required_existing_file_no_follow(&path, OpenOptions::new().append(true))?;
        let offset = file
            .metadata()
            .map_err(|error| io_error(&path, error))?
            .len();
        failpoints::append_write()?;
        let bytes = [head, body].concat();
        file.write_all(&bytes)
            .map_err(|error| io_error(&path, error))?;
        Ok(offset)
    }

    fn sync_appended_file(&self, root: &MutationRoot, relative: &Path) -> Result<()> {
        let path = resolved_existing_path(root, relative)?;
        let file = required_existing_file_no_follow(&path, OpenOptions::new().append(true))?;
        failpoints::required_file_sync()?;
        super::sync_file(&file).map_err(|error| io_error(&path, error))?;
        Ok(())
    }

    fn durable_overwrite(
        &self,
        root: &MutationRoot,
        relative: &Path,
        offset: u64,
        bytes: &[u8],
    ) -> Result<()> {
        let path = resolved_existing_path(root, relative)?;
        let mut file = required_existing_file_no_follow(&path, OpenOptions::new().write(true))?;
        failpoints::in_place_write()?;
        file.seek(SeekFrom::Start(offset))
            .map_err(|error| io_error(&path, error))?;
        file.write_all(bytes)
            .map_err(|error| io_error(&path, error))?;
        failpoints::required_file_sync()?;
        super::sync_file(&file).map_err(|error| io_error(&path, error))
    }

    fn durable_truncate(&self, root: &MutationRoot, relative: &Path, len: u64) -> Result<()> {
        let path = resolved_existing_path(root, relative)?;
        let file = required_existing_file_no_follow(&path, OpenOptions::new().write(true))?;
        failpoints::truncate()?;
        file.set_len(len).map_err(|error| io_error(&path, error))?;
        failpoints::required_file_sync()?;
        super::sync_file(&file).map_err(|error| io_error(&path, error))
    }

    fn durable_truncate_to_empty(&self, root: &MutationRoot, relative: &Path) -> Result<()> {
        self.durable_truncate(root, relative, 0)
    }

    fn create_exclusive(
        &self,
        root: &MutationRoot,
        relative: &Path,
        bytes: &[u8],
    ) -> std::io::Result<()> {
        let path = resolved_prepared_path(root, relative).map_err(prikk_to_io)?;
        let mut file = open_no_follow(
            &path,
            OpenOptions::new().write(true).create_new(true),
            false,
        )?;
        file.write_all(bytes)?;
        failpoints::required_file_sync().map_err(prikk_to_io)?;
        super::sync_file(&file)
    }

    fn set_permission_bits(&self, root: &MutationRoot, relative: &Path, mode: u32) -> Result<()> {
        // Documented no-op (design-v1.md §3.3, ruled 2026-08-16). NTFS has no POSIX execute bit --
        // executability is determined by file extension and association, not filesystem metadata
        // `chmod` could set. Prikk records `mode` internally and never derives it from the
        // filesystem (the DC-87 mode-carrying fix, merged before this stage), so a round-trip --
        // authored here, checked out again on Linux -- restores the node's own recorded mode
        // faithfully regardless of what this method does or does not touch on disk. NTFS ACLs
        // could carry an execute permission, but `SetNamedSecurityInfo`-class APIs are a materially
        // larger, security-sensitive surface for a property nothing reads back -- ruled against.
        let _ = (root, relative, mode);
        Ok(())
    }

    fn remove_if_present(&self, root: &MutationRoot, relative: &Path) -> Result<bool> {
        let parent = required_parent(relative)?;
        let name = required_file_name(relative)?;
        let resolved_parent = open_existing_windows_directory_required(root, parent)?;
        let path = resolved_parent.join(name);
        failpoints::unlink()?;
        match fs::remove_file(&path) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(io_error(&path, error)),
        }
    }

    fn remove_empty_directory_if_present(
        &self,
        root: &MutationRoot,
        relative: &Path,
    ) -> Result<bool> {
        let parent = required_parent(relative)?;
        let name = required_file_name(relative)?;
        let resolved_parent = open_existing_windows_directory_required(root, parent)?;
        let path = resolved_parent.join(name);
        failpoints::unlink()?;
        // `remove_dir` removes an empty directory only (a non-empty one is an error), and does not remove a symbolic link to one as a file.
        match fs::remove_dir(&path) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(io_error(&path, error)),
        }
    }

    fn ensure_directory(&self, root: &MutationRoot, relative: &Path) -> Result<()> {
        prepare_windows_directory_required(root, relative)?;
        Ok(())
    }

    fn durable_directory_entry(&self, root: &MutationRoot, relative: &Path) -> Result<()> {
        // Documented no-op (design-v1.md §3.4). `FlushFileBuffers`'s own documentation covers file,
        // communications-device, named-pipe, and volume handles and says nothing about a directory
        // handle -- there is no contract to implement against (corroborated: a production key-value
        // store hit `ERROR_INVALID_FUNCTION` on SMB and unverifiable silent success on local NTFS
        // attempting exactly this). Safe as a no-op because this method's only two production
        // callers (`worktree.rs:151`, `:199`) sit inside the unclean-shutdown marker's bracket
        // (`worktree_marker.rs`): a crash between this call and the entry actually becoming durable
        // leaves the marker dirty, and commit-authoring refuses to infer deletion from worktree
        // absence until the worktree is re-verified. Worst case is a spurious refusal, never a
        // silent wrong inference.
        let _ = (root, relative);
        Ok(())
    }
}

#[cfg(test)]
mod tests;

//! Root-relative reads used by mutation-authorizing workflows.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::fs::File;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::io::Read;

use prikk_error::{PrikkError, Result};

use super::MutationRoot;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use super::directory::open_existing_directory_for_read;
#[cfg(target_os = "windows")]
use super::directory::open_existing_windows_directory_for_read;
use super::regular::{required_file_name, required_parent};
#[cfg(target_os = "windows")]
use super::windows::{
    RawKind, classify_no_follow, open_existing_file_no_follow, stat_file_no_follow,
};
#[cfg(any(target_os = "linux", target_os = "macos"))]
use super::{failpoints, io_error};

#[cfg(any(target_os = "linux", target_os = "macos"))]
use rustix::fs::{self, AtFlags, FileType, Mode, OFlags};
#[cfg(target_os = "windows")]
use std::io::Read as _;

/// No-follow classification of a root-relative final entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EntryKind {
    Regular,
    Directory,
    Symlink,
    Other,
}

/// Size, modification time, and raw mode of one validated regular-file entry, gathered without
/// opening or reading its content (DC-56: the commit-index cache consults this to decide whether a
/// content read can be skipped).
///
/// `mode` is `None` on a platform with no observable POSIX mode (DC-87 §3.3/§4.3) — never a
/// synthetic value standing in for one. Consumers that need a mode to compare or record are the
/// ones that decide what `None` means for them; this type does not manufacture that answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RootFileStat {
    pub(crate) size: u64,
    pub(crate) mtime_secs: i64,
    pub(crate) mtime_nanos: u32,
    pub(crate) mode: Option<u32>,
    pub(crate) change: Option<ChangeStamp>,
}

/// What still tells a rewrite apart when its size and modification time are the same (0.64.0, C1): the **change time**, which the file system sets at every write and every
/// metadata change and which no ordinary call sets back, and the **file's identity** (which volume, which file). Linux and macOS take both from the one `stat`; Windows from the
/// handle the stat already holds. `None` where the platform gives none: nothing is then trusted unread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ChangeStamp {
    /// Seconds since the Unix epoch.
    pub(crate) secs: i64,
    pub(crate) nanos: u32,
    pub(crate) volume: u64,
    pub(crate) file: u128,
}

/// The identity of a regular file, `(device, inode)`, where the platform has one (0.58.0 S4): Linux and macOS. `None` on every other
/// platform, where `std` offers none (`file_index` and `volume_serial_number` are unstable), and **never a synthetic stand-in**: a
/// consumer that needs an identity (the kept object index) keeps nothing without one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileIdentity {
    pub(crate) device: u64,
    pub(crate) inode: u64,
}

/// A regular file's identity and size, from one `stat` and no open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RootFileIdentity {
    pub(crate) identity: Option<FileIdentity>,
    pub(crate) size: u64,
}

/// One no-follow root-relative directory entry.
pub(crate) struct RootDirEntry {
    pub(crate) name: OsString,
    pub(crate) kind: EntryKind,
}

/// The platform-varying half of root-relative reads (DC-87 Stage 1). Mirrors
/// `DurabilityContract`'s own "one gated dispatch constant, every call site unconditional" shape
/// (`anchored.rs`'s `ACTIVE_DURABILITY`) rather than adding to that trait -- DC-87 §6 forbids
/// changing `DurabilityContract`'s method set, and these four operations are reads, not durability
/// guarantees, so they get their own contract rather than being folded into that one. A future
/// Windows implementor (Stage 2) is a third `impl AnchoredReader`, gated to its own platform, with
/// no change to the four public functions below.
trait AnchoredReader {
    fn read_file_if_exists(&self, root: &MutationRoot, relative: &Path) -> Result<Option<Vec<u8>>>;
    /// [`read_file_if_exists`] for `len` bytes starting at `offset` (fewer if the file ends first; none if `offset` is at or past its
    /// end): the same no-follow, regular-file-only open, then a positioned read -- the file is never read whole.
    fn read_file_range_if_exists(
        &self,
        root: &MutationRoot,
        relative: &Path,
        offset: u64,
        len: usize,
    ) -> Result<Option<Vec<u8>>>;
    fn stat_file_state_if_exists(
        &self,
        root: &MutationRoot,
        relative: &Path,
        with_mode: bool,
    ) -> Result<Option<RootFileStat>>;
    /// [`Self::stat_file_state_if_exists`] with the file's `(device, inode)` where the platform has one. The default has none.
    fn stat_file_identity_if_exists(
        &self,
        root: &MutationRoot,
        relative: &Path,
    ) -> Result<Option<RootFileIdentity>> {
        Ok(self
            .stat_file_state_if_exists(root, relative, false)?
            .map(|stat| RootFileIdentity {
                identity: None,
                size: stat.size,
            }))
    }
    fn list_directory(&self, root: &MutationRoot, relative: &Path) -> Result<Vec<RootDirEntry>>;
    fn inspect_entry(&self, root: &MutationRoot, relative: &Path) -> Result<Option<EntryKind>>;
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
const ACTIVE_READER: PosixReader = PosixReader;
#[cfg(target_os = "windows")]
const ACTIVE_READER: WindowsReader = WindowsReader;
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
const ACTIVE_READER: PathOnlyReader = PathOnlyReader;

/// Read a regular file's bytes, returning `None` only when a path component is absent.
pub(crate) fn read_file_if_exists(root: &MutationRoot, relative: &Path) -> Result<Option<Vec<u8>>> {
    // P1 (RFC 160): a whole read of a store-growing file fails the test that does it, unless a declared scope covers it.
    #[cfg(test)]
    super::whole_read_guard::check_whole_read(relative);
    let read = ACTIVE_READER
        .read_file_if_exists(root, relative)
        .map_err(super::naming_the_file(root, relative))?;
    #[cfg(test)]
    if let Some(bytes) = &read {
        read_tally::record(relative, bytes.len());
    }
    #[cfg(feature = "test-support")]
    if let Some(bytes) = &read {
        crate::foundation::test_hooks::count_read_bytes_for_test(relative, bytes.len());
    }
    Ok(read)
}

/// Read `len` bytes of a regular file starting at `offset` (fewer if the file ends first), returning `None` only when a path component
/// is absent. Opened exactly as [`read_file_if_exists`] opens (no final-component symlink, regular files only), but read with a
/// positioned read: **the file is never read whole** (RFC 102, the append-length round: an object read used to read its entire
/// container to decode one record at a known offset).
pub(crate) fn read_file_range_if_exists(
    root: &MutationRoot,
    relative: &Path,
    offset: u64,
    len: usize,
) -> Result<Option<Vec<u8>>> {
    let read = ACTIVE_READER
        .read_file_range_if_exists(root, relative, offset, len)
        .map_err(super::naming_the_file(root, relative))?;
    #[cfg(test)]
    if let Some(bytes) = &read {
        read_tally::record(relative, bytes.len());
    }
    #[cfg(feature = "test-support")]
    if let Some(bytes) = &read {
        crate::foundation::test_hooks::count_read_bytes_for_test(relative, bytes.len());
    }
    Ok(read)
}

/// Stat a regular file's size, mtime, and mode without opening or reading its content.
pub(crate) fn stat_file_state_if_exists(
    root: &MutationRoot,
    relative: &Path,
) -> Result<Option<RootFileStat>> {
    ACTIVE_READER
        .stat_file_state_if_exists(root, relative, true)
        .map_err(super::naming_the_file(root, relative))
}

/// [`stat_file_state_if_exists`] for a caller that does not read the mode: `mode` is `None`, and the filesystem is not asked whether it keeps one
/// (a command that only compares what a file's stat says has changed makes no probe, 0.64.0 Series 2i).
pub(crate) fn stat_file_content_state_if_exists(
    root: &MutationRoot,
    relative: &Path,
) -> Result<Option<RootFileStat>> {
    ACTIVE_READER
        .stat_file_state_if_exists(root, relative, false)
        .map_err(super::naming_the_file(root, relative))
}

/// **A tracked path that no longer holds a regular file is a path whose stat does not match** (0.72.0 Series 1a). `result` is a read or a stat of one path of a cache's entry
/// ([`stat_file_content_state_if_exists`], [`read_file_if_exists`]); where it failed because the user changed what stands there (a directory, a link, a pipe or a device in place of the file, a
/// parent directory that became a file or a link, a path this user may not enter or read), that is `Ok(None)`, the answer for a file that is not there. Any other failure (`EIO`, a damaged
/// descriptor) is returned as it was. The commit-index is a cache that `commit` does not rely on where the file differs, so a changed working tree is never damage in it.
pub(crate) fn tolerating_a_path_that_holds_no_regular_file<T>(
    root: &MutationRoot,
    relative: &Path,
    result: Result<Option<T>>,
) -> Result<Option<T>> {
    match result {
        Err(error) if holds_no_regular_file(root, relative, &error) => Ok(None),
        other => other,
    }
}

/// Whether `error`, from a read or stat of `relative`, says that the user changed what stands there rather than that reading failed.
///
/// **By what stands on the disk, never by the words of the error** (0.72.0 round 1 review, F7). The refusal of a parent that became a file or a link comes with another `kind` on each
/// backend: `NotADirectory` or `PermissionDenied` from the operating system on Linux and macOS, and **no kind** on Windows (`windows.rs::validate_directory_not_reparse_point`:
/// *expected a directory*, *refusing to resolve through a reparse point*, a folder replaced by a file, a link or a junction) and on the path-only backend. So an error that is an integrity
/// refusal or has no kind is judged by asking again, entry by entry from the top, what stands at each component ([`a_component_is_not_what_a_cache_entry_names`]).
fn holds_no_regular_file(root: &MutationRoot, relative: &Path, error: &PrikkError) -> bool {
    match error {
        // A parent that is a file or a link, or a path this user may not enter or read (the operating system's own word).
        PrikkError::Io {
            kind: Some(std::io::ErrorKind::NotADirectory | std::io::ErrorKind::PermissionDenied),
            ..
        } => true,
        // The reader's own refusal of a final component that is a directory, a link, a pipe or a device (`not_a_regular_file`), or a refusal that says nothing of its kind: asked again.
        PrikkError::Integrity(_) | PrikkError::Io { kind: None, .. } => {
            a_component_is_not_what_a_cache_entry_names(root, relative)
        }
        _ => false,
    }
}

/// Walk `relative` from its first component, asking what stands at each prefix **without following a link** ([`inspect_entry`]): a prefix that is not a folder (a file, a link, a
/// junction, a pipe) before the last component, or a last component that is not a regular file, is a path the user changed. A component that is absent, or any failure of the question
/// itself, is `false`: the error is then returned as it was.
fn a_component_is_not_what_a_cache_entry_names(root: &MutationRoot, relative: &Path) -> bool {
    let components: Vec<_> = relative.components().collect();
    let mut prefix = PathBuf::new();
    for (position, component) in components.iter().enumerate() {
        prefix.push(component);
        let last = position + 1 == components.len();
        match inspect_entry(root, &prefix) {
            Ok(Some(EntryKind::Directory)) if !last => {}
            Ok(Some(EntryKind::Regular)) if last => return false,
            Ok(Some(_)) => return true,
            Ok(None) | Err(_) => return false,
        }
    }
    false
}

/// Stat a regular file's size and, on Linux and macOS, its `(device, inode)`, without opening or reading its content.
pub(crate) fn stat_file_identity_if_exists(
    root: &MutationRoot,
    relative: &Path,
) -> Result<Option<RootFileIdentity>> {
    ACTIVE_READER
        .stat_file_identity_if_exists(root, relative)
        .map_err(super::naming_the_file(root, relative))
}

/// List a root-relative directory and classify entries without following symlinks.
pub(crate) fn list_directory(root: &MutationRoot, relative: &Path) -> Result<Vec<RootDirEntry>> {
    ACTIVE_READER
        .list_directory(root, relative)
        .map_err(super::naming_the_file(root, relative))
}

/// Read and require a root-relative regular file.
pub(crate) fn read_file_required(root: &MutationRoot, relative: &Path) -> Result<Vec<u8>> {
    read_file_if_exists(root, relative)?.ok_or_else(|| PrikkError::Io {
        kind: None,
        context: format!(
            "required root-relative file is absent: {}",
            relative.display()
        ),
    })
}

/// Inspect a root-relative entry without following its final component.
pub(crate) fn inspect_entry(root: &MutationRoot, relative: &Path) -> Result<Option<EntryKind>> {
    ACTIVE_READER.inspect_entry(root, relative)
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
std::thread_local! {
    static OPENS_FOR_RANGE_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Regular files this thread has opened for a read of the posix reader's (`cfg(test)`): what 0.60.0 S2's controls count, in place of `openat`.
#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
pub(crate) fn opens_for_range_read_for_test() -> usize {
    OPENS_FOR_RANGE_READ.with(std::cell::Cell::get)
}

/// Open `relative` for a read, exactly as every posix read opens it (parent directories walked without following a link, the final component not
/// followed, regular files only). `None` only when a path component is absent.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn open_regular_file_for_read(root: &MutationRoot, relative: &Path) -> Result<Option<(File, u64)>> {
    let Some(directory) = open_existing_directory_for_read(root, required_parent(relative)?)?
    else {
        return Ok(None);
    };
    failpoints::required_open()?;
    #[cfg(test)]
    OPENS_FOR_RANGE_READ.with(|count| count.set(count.get() + 1));
    let fd = match fs::openat(
        &directory.fd,
        required_file_name(relative)?,
        OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(error) => return Err(io_error(error)),
    };
    let stat = fs::fstat(&fd).map_err(io_error)?;
    if !FileType::from_raw_mode(stat.st_mode).is_file() {
        return Err(super::not_a_regular_file("read", root, relative));
    }
    let size = u64::try_from(stat.st_size).unwrap_or(0);
    Ok(Some((File::from(fd), size)))
}

/// A positioned read of up to `len` bytes at `offset` from an open file. **Never allocates more than the file holds from `offset`**: `len` is often a
/// length read from disk (an object read passes the frame length its own header claims), so it is clamped to `size` (the file's size from an `fstat` of this
/// descriptor, taken for this read) *before* the buffer is made: a damaged header cannot ask for an allocation the file cannot fill.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn read_range_from_open_file(file: &File, size: u64, offset: u64, len: usize) -> Result<Vec<u8>> {
    use std::os::unix::fs::FileExt;
    let available = size.saturating_sub(offset);
    let len = len.min(usize::try_from(available).unwrap_or(usize::MAX));
    let mut bytes = vec![0_u8; len];
    let mut filled = 0_usize;
    while filled < len {
        let at = offset
            .checked_add(filled as u64)
            .ok_or_else(|| PrikkError::Integrity("read range overflows u64".to_string()))?;
        let slot = bytes.get_mut(filled..).unwrap_or_default();
        match file.read_at(slot, at) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error.into()),
        }
    }
    bytes.truncate(filled);
    Ok(bytes)
}

/// **Kept descriptors for one function's positioned reads** (0.60.0 S2): the first read of a file opens it (the checks of
/// [`open_regular_file_for_read`], unchanged), every later read of it uses that descriptor, so a function that reads thousands of objects from a few
/// containers opens each container once, not once per read. The descriptors are **the value's, and nothing else's**: the value is made inside the
/// function that reads, borrowed by nothing that outlives it, and dropped when that function returns -- a descriptor is never held by a command's state,
/// across a lock wait, or past the command. Each read sees the file's size as it is at that read (a positioned read of an appended file sees what was
/// appended), and the reader above checks every record against the id it asked for, so a container that was replaced under a kept descriptor reads as
/// the old file's bytes at the index's offset: an id mismatch, named, never a wrong answer. On a platform without positioned reads on a descriptor
/// (Windows) it keeps nothing and reads exactly as [`read_file_range_if_exists`] does.
#[derive(Default)]
pub(crate) struct KeptRangeReader {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    files: std::cell::RefCell<std::collections::BTreeMap<PathBuf, File>>,
}

impl KeptRangeReader {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// [`read_file_range_if_exists`], through a kept descriptor where the platform has one.
    pub(crate) fn read_file_range_if_exists(
        &self,
        root: &MutationRoot,
        relative: &Path,
        offset: u64,
        len: usize,
    ) -> Result<Option<Vec<u8>>> {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            let mut files = self.files.borrow_mut();
            if !files.contains_key(relative) {
                let Some((file, _)) = open_regular_file_for_read(root, relative)? else {
                    return Ok(None);
                };
                files.insert(relative.to_path_buf(), file);
            }
            let Some(file) = files.get(relative) else {
                return Ok(None);
            };
            // The size as it is at this read: a kept descriptor of an appended file sees the appended bytes.
            let bytes = read_range_from_open_file(file, file.metadata()?.len(), offset, len)?;
            #[cfg(test)]
            read_tally::record(relative, bytes.len());
            Ok(Some(bytes))
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            let _ = self;
            read_file_range_if_exists(root, relative, offset, len)
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
struct PosixReader;

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl AnchoredReader for PosixReader {
    fn read_file_if_exists(&self, root: &MutationRoot, relative: &Path) -> Result<Option<Vec<u8>>> {
        let Some(directory) = open_existing_directory_for_read(root, required_parent(relative)?)?
        else {
            return Ok(None);
        };
        failpoints::required_open()?;
        let fd = match fs::openat(
            &directory.fd,
            required_file_name(relative)?,
            OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        ) {
            Ok(fd) => fd,
            Err(rustix::io::Errno::NOENT) => return Ok(None),
            Err(error) => return Err(io_error(error)),
        };
        let stat = fs::fstat(&fd).map_err(io_error)?;
        if !FileType::from_raw_mode(stat.st_mode).is_file() {
            return Err(super::not_a_regular_file("read", root, relative));
        }
        let mut bytes = Vec::new();
        File::from(fd).read_to_end(&mut bytes)?;
        Ok(Some(bytes))
    }

    fn read_file_range_if_exists(
        &self,
        root: &MutationRoot,
        relative: &Path,
        offset: u64,
        len: usize,
    ) -> Result<Option<Vec<u8>>> {
        let Some((file, size)) = open_regular_file_for_read(root, relative)? else {
            return Ok(None);
        };
        read_range_from_open_file(&file, size, offset, len).map(Some)
    }

    fn stat_file_state_if_exists(
        &self,
        root: &MutationRoot,
        relative: &Path,
        with_mode: bool,
    ) -> Result<Option<RootFileStat>> {
        let Some(directory) = open_existing_directory_for_read(root, required_parent(relative)?)?
        else {
            return Ok(None);
        };
        let stat = match fs::statat(
            &directory.fd,
            required_file_name(relative)?,
            AtFlags::SYMLINK_NOFOLLOW,
        ) {
            Ok(stat) => stat,
            Err(rustix::io::Errno::NOENT) => return Ok(None),
            Err(error) => return Err(io_error(error)),
        };
        if !FileType::from_raw_mode(stat.st_mode).is_file() {
            return Err(super::not_a_regular_file("stat", root, relative));
        }
        // `RootFileStat::mode` is `u32` on every platform; `stat.st_mode`'s raw width is
        // platform-native (`u32` on Linux, `u16` on macOS/apple) — Linux's own `u32::from(u32)`
        // trips `clippy::useless_conversion` (the reflexive `From` blanket impl compiles but isn't
        // wanted here), so the widening is branched explicitly rather than written as one line.
        #[cfg(target_os = "linux")]
        let mode = stat.st_mode;
        #[cfg(target_os = "macos")]
        let mode = u32::from(stat.st_mode);
        #[cfg(target_os = "linux")]
        let volume = stat.st_dev;
        #[cfg(target_os = "macos")]
        let volume = u64::from(u32::from_ne_bytes(stat.st_dev.to_ne_bytes()));
        Ok(Some(RootFileStat {
            size: u64::try_from(stat.st_size).unwrap_or_default(),
            mtime_secs: stat.st_mtime,
            mtime_nanos: u32::try_from(stat.st_mtime_nsec).unwrap_or_default(),
            mode: (with_mode && root.keeps_modes()).then_some(mode),
            change: Some(ChangeStamp {
                secs: stat.st_ctime,
                nanos: u32::try_from(stat.st_ctime_nsec).unwrap_or_default(),
                volume,
                file: u128::from(stat.st_ino),
            }),
        }))
    }

    fn stat_file_identity_if_exists(
        &self,
        root: &MutationRoot,
        relative: &Path,
    ) -> Result<Option<RootFileIdentity>> {
        let Some(directory) = open_existing_directory_for_read(root, required_parent(relative)?)?
        else {
            return Ok(None);
        };
        let stat = match fs::statat(
            &directory.fd,
            required_file_name(relative)?,
            AtFlags::SYMLINK_NOFOLLOW,
        ) {
            Ok(stat) => stat,
            Err(rustix::io::Errno::NOENT) => return Ok(None),
            Err(error) => return Err(io_error(error)),
        };
        if !FileType::from_raw_mode(stat.st_mode).is_file() {
            return Err(super::not_a_regular_file("stat", root, relative));
        }
        // `st_dev` is `u64` on Linux and `i32` on macOS; `st_ino` is `u64` on both. Branched, like `mode` above, so that Linux's
        // reflexive conversion does not trip `clippy::useless_conversion`.
        #[cfg(target_os = "linux")]
        let device = stat.st_dev;
        #[cfg(target_os = "macos")]
        let device = u64::from(u32::from_ne_bytes(stat.st_dev.to_ne_bytes()));
        Ok(Some(RootFileIdentity {
            identity: Some(FileIdentity {
                device,
                inode: stat.st_ino,
            }),
            size: u64::try_from(stat.st_size).unwrap_or_default(),
        }))
    }

    fn list_directory(&self, root: &MutationRoot, relative: &Path) -> Result<Vec<RootDirEntry>> {
        use std::os::unix::ffi::OsStrExt;

        let directory =
            open_existing_directory_for_read(root, relative)?.ok_or_else(|| PrikkError::Io {
                kind: None,
                context: format!("directory is absent: {}", relative.display()),
            })?;
        let mut stream = fs::Dir::read_from(&directory.fd).map_err(io_error)?;
        let mut entries = Vec::new();
        for entry in &mut stream {
            let entry = entry.map_err(io_error)?;
            let name = std::ffi::OsStr::from_bytes(entry.file_name().to_bytes()).to_os_string();
            if name == "." || name == ".." {
                continue;
            }
            let child = join_relative(relative, &name);
            let kind = inspect_entry(root, &child)?.ok_or_else(|| PrikkError::Io {
                // 0.60.0 J-1c2: the kind a vanished entry has, so a caller that must tell it (`init` meeting another `init`) reads it from the kind.
                kind: Some(std::io::ErrorKind::NotFound),
                context: format!("directory entry disappeared: {}", child.display()),
            })?;
            entries.push(RootDirEntry { name, kind });
        }
        Ok(entries)
    }

    fn inspect_entry(&self, root: &MutationRoot, relative: &Path) -> Result<Option<EntryKind>> {
        let Some(directory) = open_existing_directory_for_read(root, required_parent(relative)?)?
        else {
            return Ok(None);
        };
        let stat = match fs::statat(
            &directory.fd,
            required_file_name(relative)?,
            AtFlags::SYMLINK_NOFOLLOW,
        ) {
            Ok(stat) => stat,
            Err(rustix::io::Errno::NOENT) => return Ok(None),
            Err(error) => return Err(io_error(error)),
        };
        Ok(Some(classify(FileType::from_raw_mode(stat.st_mode))))
    }
}

#[cfg(target_os = "windows")]
struct WindowsReader;

#[cfg(target_os = "windows")]
impl AnchoredReader for WindowsReader {
    fn read_file_if_exists(&self, root: &MutationRoot, relative: &Path) -> Result<Option<Vec<u8>>> {
        let Some(parent) =
            open_existing_windows_directory_for_read(root, required_parent(relative)?)?
        else {
            return Ok(None);
        };
        let path = parent.join(required_file_name(relative)?);
        let mut options = std::fs::OpenOptions::new();
        options.read(true);
        let Some(mut file) = open_existing_file_no_follow(&path, &mut options)? else {
            return Ok(None);
        };
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(Some(bytes))
    }

    fn read_file_range_if_exists(
        &self,
        root: &MutationRoot,
        relative: &Path,
        offset: u64,
        len: usize,
    ) -> Result<Option<Vec<u8>>> {
        use std::os::windows::fs::FileExt;
        let Some(parent) =
            open_existing_windows_directory_for_read(root, required_parent(relative)?)?
        else {
            return Ok(None);
        };
        let path = parent.join(required_file_name(relative)?);
        let mut options = std::fs::OpenOptions::new();
        options.read(true);
        let Some(file) = open_existing_file_no_follow(&path, &mut options)? else {
            return Ok(None);
        };
        // Never allocate more than the file holds from `offset` (see the Posix reader): clamp `len` to the handle's own length first.
        let available = file.metadata()?.len().saturating_sub(offset);
        let len = len.min(usize::try_from(available).unwrap_or(usize::MAX));
        let mut bytes = vec![0_u8; len];
        let mut filled = 0_usize;
        while filled < len {
            let at = offset
                .checked_add(filled as u64)
                .ok_or_else(|| PrikkError::Integrity("read range overflows u64".to_string()))?;
            let slot = bytes.get_mut(filled..).unwrap_or_default();
            match file.seek_read(slot, at) {
                Ok(0) => break,
                Ok(read) => filled += read,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error.into()),
            }
        }
        bytes.truncate(filled);
        Ok(Some(bytes))
    }

    fn stat_file_state_if_exists(
        &self,
        root: &MutationRoot,
        relative: &Path,
        _with_mode: bool,
    ) -> Result<Option<RootFileStat>> {
        let Some(parent) =
            open_existing_windows_directory_for_read(root, required_parent(relative)?)?
        else {
            return Ok(None);
        };
        let path = parent.join(required_file_name(relative)?);
        let Some((metadata, change)) = stat_file_no_follow(&path)? else {
            return Ok(None);
        };
        let modified = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .unwrap_or_default();
        Ok(Some(RootFileStat {
            size: metadata.len(),
            mtime_secs: i64::try_from(modified.as_secs()).unwrap_or_default(),
            mtime_nanos: modified.subsec_nanos(),
            // No POSIX mode on Windows (DC-87 §3.3/§4.3) -- never a synthetic stand-in.
            mode: None,
            change,
        }))
    }

    fn list_directory(&self, root: &MutationRoot, relative: &Path) -> Result<Vec<RootDirEntry>> {
        let Some(resolved) = open_existing_windows_directory_for_read(root, relative)? else {
            return Err(PrikkError::Io {
                kind: None,
                context: format!("directory is absent: {}", relative.display()),
            });
        };
        let mut entries = Vec::new();
        for entry in std::fs::read_dir(&resolved)
            .map_err(|error| fallback_io_error(&resolved, "open directory", error))?
        {
            let entry =
                entry.map_err(|error| fallback_io_error(&resolved, "read directory", error))?;
            let name = entry.file_name();
            let child = join_relative(relative, &name);
            let kind = self
                .inspect_entry(root, &child)?
                .ok_or_else(|| PrikkError::Io {
                    // 0.60.0 J-1c2: as above.
                    kind: Some(std::io::ErrorKind::NotFound),
                    context: format!("directory entry disappeared: {}", child.display()),
                })?;
            entries.push(RootDirEntry { name, kind });
        }
        Ok(entries)
    }

    fn inspect_entry(&self, root: &MutationRoot, relative: &Path) -> Result<Option<EntryKind>> {
        let Some(parent) =
            open_existing_windows_directory_for_read(root, required_parent(relative)?)?
        else {
            return Ok(None);
        };
        let path = parent.join(required_file_name(relative)?);
        let Some(kind) = classify_no_follow(&path)? else {
            return Ok(None);
        };
        Ok(Some(match kind {
            RawKind::File => EntryKind::Regular,
            RawKind::Directory => EntryKind::Directory,
            // Any reparse point (junction, mount point, or symbolic link) classifies as
            // `Symlink` -- see `windows::RawKind`'s own doc for why the coarser distinction is
            // the one this design needs.
            RawKind::ReparsePoint => EntryKind::Symlink,
            RawKind::Other => EntryKind::Other,
        }))
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
struct PathOnlyReader;

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
impl AnchoredReader for PathOnlyReader {
    fn read_file_if_exists(&self, root: &MutationRoot, relative: &Path) -> Result<Option<Vec<u8>>> {
        let path = root.fallback_path(relative)?;
        match std::fs::read(&path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(fallback_io_error(&path, "read", error)),
        }
    }

    fn read_file_range_if_exists(
        &self,
        root: &MutationRoot,
        relative: &Path,
        offset: u64,
        len: usize,
    ) -> Result<Option<Vec<u8>>> {
        use std::io::{Read, Seek, SeekFrom};
        let path = root.fallback_path(relative)?;
        let mut file = match std::fs::File::open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(fallback_io_error(&path, "read", error)),
        };
        // Clamped to the file's own length as the other readers are; `Take::read_to_end` reserves nothing from its limit (it grows the
        // buffer only as bytes arrive), so a damaged claim could not force an allocation here either, but the clamp makes that a
        // property of this function and not of a standard-library detail.
        let available = file
            .metadata()
            .map_err(|error| fallback_io_error(&path, "stat", error))?
            .len()
            .saturating_sub(offset);
        file.seek(SeekFrom::Start(offset))
            .map_err(|error| fallback_io_error(&path, "seek", error))?;
        let mut bytes = Vec::new();
        file.take((len as u64).min(available))
            .read_to_end(&mut bytes)
            .map_err(|error| fallback_io_error(&path, "read", error))?;
        Ok(Some(bytes))
    }

    fn stat_file_state_if_exists(
        &self,
        root: &MutationRoot,
        relative: &Path,
        with_mode: bool,
    ) -> Result<Option<RootFileStat>> {
        let path = root.fallback_path(relative)?;
        match std::fs::symlink_metadata(&path) {
            Ok(metadata) => {
                if !metadata.is_file() {
                    return Err(super::not_a_regular_file("stat", root, relative));
                }
                // A POSIX mode is only observable where `std::os::unix::fs::MetadataExt` exists —
                // other Unix-family targets besides Linux/macOS reach this fallback (e.g. *BSD) and
                // still have a real mode. `None` (DC-87 §3.3/§4.3) is reserved for platforms with no
                // POSIX mode at all, not a stand-in for "didn't bother computing it."
                #[cfg(unix)]
                let (mode, mtime_secs, mtime_nanos) = {
                    use std::os::unix::fs::MetadataExt;
                    (
                        (with_mode && root.keeps_modes()).then_some(metadata.mode()),
                        metadata.mtime(),
                        u32::try_from(metadata.mtime_nsec()).unwrap_or_default(),
                    )
                };
                #[cfg(not(unix))]
                let (mode, mtime_secs, mtime_nanos): (Option<u32>, i64, u32) = (None, 0_i64, 0_u32);
                #[cfg(unix)]
                let change = {
                    use std::os::unix::fs::MetadataExt;
                    Some(ChangeStamp {
                        secs: metadata.ctime(),
                        nanos: u32::try_from(metadata.ctime_nsec()).unwrap_or_default(),
                        volume: metadata.dev(),
                        file: u128::from(metadata.ino()),
                    })
                };
                #[cfg(not(unix))]
                let change = None;
                Ok(Some(RootFileStat {
                    size: metadata.len(),
                    mtime_secs,
                    mtime_nanos,
                    mode,
                    change,
                }))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(fallback_io_error(&path, "stat", error)),
        }
    }

    fn list_directory(&self, root: &MutationRoot, relative: &Path) -> Result<Vec<RootDirEntry>> {
        let path = root.fallback_path(relative)?;
        let reader = match std::fs::read_dir(&path) {
            Ok(reader) => reader,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(PrikkError::Io {
                    kind: None,
                    context: format!("directory is absent: {}", relative.display()),
                });
            }
            Err(error) => return Err(fallback_io_error(&path, "open directory", error)),
        };
        let mut entries = Vec::new();
        for entry in reader {
            let entry = entry.map_err(|error| fallback_io_error(&path, "read directory", error))?;
            let name = entry.file_name();
            let child = join_relative(relative, &name);
            let kind = inspect_entry(root, &child)?.ok_or_else(|| PrikkError::Io {
                // 0.60.0 J-1c2: the kind a vanished entry has, so a caller that must tell it (`init` meeting another `init`) reads it from the kind.
                kind: Some(std::io::ErrorKind::NotFound),
                context: format!("directory entry disappeared: {}", child.display()),
            })?;
            entries.push(RootDirEntry { name, kind });
        }
        Ok(entries)
    }

    fn inspect_entry(&self, root: &MutationRoot, relative: &Path) -> Result<Option<EntryKind>> {
        let path = root.fallback_path(relative)?;
        let metadata = match std::fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(fallback_io_error(&path, "stat", error)),
        };
        let kind = if metadata.file_type().is_symlink() {
            EntryKind::Symlink
        } else if metadata.is_file() {
            EntryKind::Regular
        } else if metadata.is_dir() {
            EntryKind::Directory
        } else {
            EntryKind::Other
        };
        Ok(Some(kind))
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn classify(file_type: FileType) -> EntryKind {
    match file_type {
        FileType::RegularFile => EntryKind::Regular,
        FileType::Directory => EntryKind::Directory,
        FileType::Symlink => EntryKind::Symlink,
        FileType::Fifo
        | FileType::Socket
        | FileType::CharacterDevice
        | FileType::BlockDevice
        | FileType::Unknown => EntryKind::Other,
    }
}

/// DC-71 B2: the fallback read path's raw `std::io::Error` carries no path, which is exactly the
/// gap that made an "i/o error: No such file or directory" report unisolable to one of several
/// commands in a sequence — every fallback I/O failure now names the absolute path it was
/// attempting, not just the OS errno.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn fallback_io_error(path: &Path, action: &str, error: std::io::Error) -> PrikkError {
    PrikkError::Io {
        kind: None,
        context: format!("failed to {action} {}: {error}", path.display()),
    }
}

fn join_relative(parent: &Path, name: &std::ffi::OsStr) -> PathBuf {
    if parent.as_os_str().is_empty() {
        PathBuf::from(name)
    } else {
        parent.join(name)
    }
}

/// **Test-only read tally** (RFC 102, the append-length round): the bytes this thread has read through [`read_file_if_exists`] (and so
/// [`read_file_required`]), by root-relative path. The control "an object append does not read its container" reads the container's
/// entry; a positive control reads an object back and sees the entry grow, so the counter is known to be able to see a container read.
#[cfg(test)]
pub(crate) mod read_tally {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};

    thread_local! {
        static BYTES: RefCell<BTreeMap<PathBuf, u64>> = const { RefCell::new(BTreeMap::new()) };
    }

    pub(super) fn record(relative: &Path, bytes: usize) {
        BYTES.with(|tally| {
            *tally
                .borrow_mut()
                .entry(relative.to_path_buf())
                .or_insert(0) += bytes as u64;
        });
    }

    /// Bytes read through the anchored reader from `relative` since the last [`reset`] on this thread.
    pub(crate) fn bytes_read(relative: &Path) -> u64 {
        BYTES.with(|tally| tally.borrow().get(relative).copied().unwrap_or(0))
    }

    /// Every path this thread has read through the anchored reader since the last [`reset`], with the bytes read from each.
    pub(crate) fn snapshot() -> BTreeMap<PathBuf, u64> {
        BYTES.with(|tally| tally.borrow().clone())
    }

    /// Zero this thread's tally.
    pub(crate) fn reset() {
        BYTES.with(|tally| tally.borrow_mut().clear());
    }
}

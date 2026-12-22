//! What `init` creates, in one list, and the question that list answers: **does this `.prikk` hold only what a killed `init` leaves?**
//!
//! 0.59.0 step K4. `init` used to be a run of `create_empty_file_once` calls; the list below is that run, in the same order, as data. `init` walks
//! it to create, and [`RepositoryLayout::holds_only_a_killed_inits_state`] walks it to ask, so the two cannot drift: a name added to `init` is a
//! name added here, and a test compares the list with what a real `init` leaves on disk.
//!
//! **Why the question exists.** A repository whose `FORMAT` marker is absent or empty is either an `init` that did not finish (nothing stored, so
//! `init` may finish it and write the marker) or a repository that lost its marker (a number nobody can read back: `init` must not label it, and
//! `prikk format upgrade` is the verb that proves it and writes the marker). **Unpopulated** is the first and nothing else: every entry of
//! `.prikk` is one `init` creates, each file is empty or holds exactly the bytes `init` writes there, and there is no other file or directory.
//! Anything else, an unknown name included, is populated.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use prikk_error::Result;

use super::format_marker::marker_number;
use super::{
    CURRENT_FORMAT_VERSION, ContainerSlot, FORMAT_8_VERSION, FORMAT_9_VERSION,
    RECOVERY_LOG_RELATIVE, RepositoryFormat, RepositoryLayout, create_if_absent,
    persisted_object_types,
};
use crate::foundation::fsutil::{
    EntryKind, ensure_directory_required, list_directory, read_file_range_if_exists,
};

/// The name `FORMAT` is written under before it is renamed into place (`write_file_atomically` appends `.tmp.<pid>.<random>`).
pub(super) const FORMAT_TEMP_PREFIX: &str = "FORMAT.tmp.";

/// **The markers `init` can write, from the one list `init` writes from and the killed-`init` question reads** (0.62.0 Series 1; 0.63.0 Series 2): this prikk's format, 10, and the two
/// before it, 9 and 8. A killed `init --repository-format 8` leaves a `FORMAT.tmp.*` holding a prefix of `8\n`, which must read as a killed `init`'s, and a list kept in two places would drift.
pub(super) const INIT_MARKERS: [&[u8]; 3] =
    [CURRENT_FORMAT_VERSION, FORMAT_9_VERSION, FORMAT_8_VERSION];

/// The marker for format `number`, if `init` writes it.
pub(super) fn init_marker_for(number: u32) -> Option<&'static [u8]> {
    marker_among(&INIT_MARKERS, number)
}

/// The marker of `markers` that names format `number`, read as `open` reads a marker (`format_marker::marker_number`).
pub(super) fn marker_among<'a>(markers: &[&'a [u8]], number: u32) -> Option<&'a [u8]> {
    markers
        .iter()
        .copied()
        .find(|marker| marker_number(marker) == Some(number))
}

/// The name the current-branch pointer is written under before it is renamed into place (0.63.0 Series 3 D2).
pub(super) const CURRENT_BRANCH_TEMP_PREFIX: &str = "current-branch.tmp.";

/// [`create_empty_file_once`] for a file whose directory may be absent too (0.70.0 Series 4d: the archive import's journal, in a repository an older prikk made). **The directory is
/// ensured only where the file is absent**: `ensure_directory_required` syncs the directory it finds as well as one it makes, and this runs at every write command, which would
/// have paid one more directory sync each, in every repository, for a name that exists.
pub(super) fn create_empty_file_once_in(
    layout: &RepositoryLayout,
    directory: &Path,
    path: &Path,
) -> Result<()> {
    let relative = layout.repository_relative(path)?;
    if read_file_range_if_exists(layout.repository_mutation_root(), &relative, 0, 0)?.is_none() {
        ensure_directory_required(layout.repository_mutation_root(), directory)?;
        create_if_absent(layout, &relative, &[])?;
    }
    Ok(())
}

pub(super) fn create_empty_file_once(layout: &RepositoryLayout, path: &Path) -> Result<()> {
    let relative = layout.repository_relative(path)?;
    // An existence check, not a read: a zero-length ranged read opens exactly as the whole read did (same refusals, same failpoint)
    // and reads no byte. It used to read the whole file, so `init` over an existing repository read every container and the index
    // whole (RFC 160 P1's inventory found it; the whole-read guard is red if it is put back).
    if read_file_range_if_exists(layout.repository_mutation_root(), &relative, 0, 0)?.is_none() {
        create_if_absent(layout, &relative, &[])?;
    }
    Ok(())
}

/// The directory of the archive import's journal, relative to `.prikk` (0.70.0 Series 4d).
pub(super) const IMPORT_DIRECTORY: &str = "import";

/// The bytes `init` writes into the current-branch pointer.
const CURRENT_BRANCH_AT_INIT: &[u8] = b"heads/main\n";

/// What [`RepositoryLayout::holds_only_inits_entries`] accepts besides `init`'s own entries.
#[derive(Debug, Clone, Copy)]
struct Tolerated {
    /// The CLI's `worktree.baseline`.
    baseline: bool,
    /// Whatever the trust files hold.
    trust: bool,
    /// The default session's active lock, which `init` and `setup` hold while they write the record (0.64.0 Series 2d I1).
    active_lock: bool,
}

/// One thing `init` creates, named relative to `.prikk`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum InitEntry {
    /// A directory.
    Directory(PathBuf),
    /// A file, created exclusively with these bytes (empty for every file but the current-branch pointer).
    File { path: PathBuf, bytes: &'static [u8] },
}

impl RepositoryLayout {
    /// Everything `init` creates at this layout's format, except `FORMAT` (written last, by the caller) and the worktree baseline (recorded by the CLI after `init`), in the
    /// order it is created. **At format 8 and 9 it is what 0.62.0 created, byte for byte, and the archive import's empty journal (0.70.0 Series 4d).**
    pub(super) fn init_entries(&self) -> Result<Vec<InitEntry>> {
        self.init_entries_for(self.format())
    }

    /// [`Self::init_entries`] for `format`: at format 10 also the chain's witness and its anchor, **both empty** (RFC 172 §11.3 item 3: a chain of one record with no witness can then no
    /// longer be confused with a kill between the two appends).
    pub(super) fn init_entries_for(&self, format: RepositoryFormat) -> Result<Vec<InitEntry>> {
        let mut entries = Vec::new();
        for dir in self.required_repository_directories()? {
            entries.push(InitEntry::Directory(dir));
        }
        fn empty(
            entries: &mut Vec<InitEntry>,
            layout: &RepositoryLayout,
            path: PathBuf,
        ) -> Result<()> {
            entries.push(InitEntry::File {
                path: layout.repository_relative(&path)?,
                bytes: &[],
            });
            Ok(())
        }
        empty(
            &mut entries,
            self,
            self.worktree_unclean_shutdown_marker_path(),
        )?;
        empty(&mut entries, self, self.provisional_worktree_marker_path())?;
        empty(&mut entries, self, self.default_queue_wal_path())?;
        empty(&mut entries, self, self.default_active_ref_name_path())?;
        // The recovery log and the default session's witness (`ensure_write_state`, which every later writer also calls).
        entries.push(InitEntry::Directory(PathBuf::from("recovery")));
        empty(
            &mut entries,
            self,
            self.prikk_dir().join(RECOVERY_LOG_RELATIVE),
        )?;
        empty(
            &mut entries,
            self,
            self.active_session_dir(super::DEFAULT_ACTIVE_NAME)
                .join("witness"),
        )?;
        // 0.70.0 Series 4d: the archive import's journal, empty (an empty journal reads as no import in progress). The import writes into this file and never
        // removes it, so none of its runs depends on a new name.
        entries.push(InitEntry::Directory(PathBuf::from(IMPORT_DIRECTORY)));
        empty(&mut entries, self, self.import_journal_path())?;
        empty(&mut entries, self, self.default_declarations_path())?;
        entries.push(InitEntry::File {
            path: self.repository_relative(&self.current_branch_path())?,
            bytes: CURRENT_BRANCH_AT_INIT,
        });
        for object_type in persisted_object_types() {
            empty(
                &mut entries,
                self,
                self.container_slot_path(object_type, ContainerSlot::A),
            )?;
            empty(
                &mut entries,
                self,
                self.container_slot_path(object_type, ContainerSlot::B),
            )?;
        }
        empty(&mut entries, self, self.container_index_path())?;
        empty(&mut entries, self, self.container_generation_log_path())?;
        empty(
            &mut entries,
            self,
            self.ref_log_container_slot_path(ContainerSlot::A),
        )?;
        empty(
            &mut entries,
            self,
            self.ref_log_container_slot_path(ContainerSlot::B),
        )?;
        empty(
            &mut entries,
            self,
            self.ref_pointer_index_slot_path(ContainerSlot::A),
        )?;
        empty(
            &mut entries,
            self,
            self.ref_pointer_index_slot_path(ContainerSlot::B),
        )?;
        empty(
            &mut entries,
            self,
            self.ref_pointer_index_generation_log_path(),
        )?;
        empty(
            &mut entries,
            self,
            self.received_index_slot_path(ContainerSlot::A),
        )?;
        empty(
            &mut entries,
            self,
            self.received_index_slot_path(ContainerSlot::B),
        )?;
        empty(
            &mut entries,
            self,
            self.received_index_generation_log_path(),
        )?;
        empty(&mut entries, self, self.trust_key_container_path())?;
        empty(&mut entries, self, self.author_key_container_path())?;
        empty(
            &mut entries,
            self,
            self.trust_policy_container_slot_path(ContainerSlot::A),
        )?;
        empty(
            &mut entries,
            self,
            self.trust_policy_container_slot_path(ContainerSlot::B),
        )?;
        empty(&mut entries, self, self.trust_policy_generation_log_path())?;
        if format.has_trust_anchor() {
            empty(&mut entries, self, self.trust_witness_container_path())?;
            entries.push(InitEntry::Directory(
                self.repository_relative(&self.trust_anchor_dir())?,
            ));
            empty(&mut entries, self, self.trust_anchor_container_path())?;
        }
        Ok(entries)
    }

    /// `true` when `.prikk` holds only what a killed `init` leaves (see the module doc). Reads no file whole: a populated container is read for one
    /// byte past what `init` writes there, and the walk stops at the first entry that is not `init`'s.
    pub(crate) fn holds_only_a_killed_inits_state(&self) -> Result<bool> {
        self.holds_only_inits_entries(Tolerated {
            baseline: false,
            trust: false,
            active_lock: false,
        })
    }

    /// `true` when `.prikk` holds nothing yet but what `init` creates **and the worktree baseline `prikk init` records after it** (0.59.0 K6): a repository
    /// no one has adopted a key in, committed to, or sealed. What `prikk setup` may finish rather than refuse.
    pub(crate) fn holds_nothing_yet_checked(&self) -> Result<bool> {
        self.holds_only_inits_entries(Tolerated {
            baseline: true,
            trust: false,
            active_lock: false,
        })
    }

    /// [`Self::holds_nothing_yet_checked`]'s state **with an active lock lying in it**: what a run killed while it held the lock leaves.
    pub(crate) fn holds_nothing_yet_but_an_active_lock_checked(&self) -> Result<bool> {
        let lock = self.repository_relative(&self.active_lock_path(super::DEFAULT_ACTIVE_NAME))?;
        Ok(
            read_file_range_if_exists(self.repository_mutation_root(), &lock, 0, 1)?.is_some()
                && self.holds_only_inits_entries(Tolerated {
                    baseline: true,
                    trust: false,
                    active_lock: true,
                })?,
        )
    }

    /// `true` when `.prikk` holds no history yet: [`Self::holds_nothing_yet_checked`]'s state, **with whatever the trust files hold** (0.63.0 Series 3 D2.3 B). A
    /// repository `prikk setup` made has a key adopted, so its trust files are not empty, and it has no published ref, nothing queued and no switch marker:
    /// every file that could say otherwise (the refs, the WAL, the objects, the marker) is still `init`'s. What a rerun of `init` may complete an empty
    /// current-branch pointer in.
    pub(crate) fn holds_no_history_yet(&self) -> Result<bool> {
        self.holds_only_inits_entries(Tolerated {
            baseline: true,
            trust: true,
            active_lock: false,
        })
    }

    fn holds_only_inits_entries(&self, tolerated: Tolerated) -> Result<bool> {
        let mut expected: BTreeMap<PathBuf, InitEntry> = BTreeMap::new();
        // The question is asked of the widest list (format 10's): a killed `init` at 8 or 9 left a subset of it, and every entry it holds is one of its entries.
        for entry in self.init_entries_for(RepositoryFormat::V10)? {
            let path = match &entry {
                InitEntry::Directory(path) | InitEntry::File { path, .. } => path.clone(),
            };
            expected.insert(path, entry);
        }
        self.directory_holds_only_inits_entries(Path::new(""), &expected, tolerated)
    }

    /// The files an adopted key writes (`prikk setup`, `trust maintainer add`): whatever sits directly in the trust directory (the key, policy and author-key
    /// containers, the chain and its witness, a trust import's journal) or in the anchor's. Each may hold any bytes, or be absent from `init`'s list (the chain is
    /// created by its first record). Named by directory, so this question does not list the chain's own files (`trust_chain_members_gate`).
    fn is_a_trust_file(&self, child: &Path) -> bool {
        let directories = [self.trust_dir(), self.trust_anchor_dir()];
        child.parent().is_some_and(|parent| {
            directories
                .iter()
                .filter_map(|directory| self.repository_relative(directory).ok())
                .any(|directory| directory == parent)
        })
    }

    fn directory_holds_only_inits_entries(
        &self,
        relative: &Path,
        expected: &BTreeMap<PathBuf, InitEntry>,
        tolerated: Tolerated,
    ) -> Result<bool> {
        let root = self.repository_mutation_root();
        for entry in list_directory(root, relative)? {
            let name = entry.name.to_string_lossy().into_owned();
            let child = relative.join(&entry.name);
            if relative.as_os_str().is_empty() {
                // The marker itself is the caller's question. Its temporary is `init`'s own, holding at most a prefix of what it writes.
                if name == "FORMAT" && entry.kind == EntryKind::Regular {
                    continue;
                }
                if tolerated.baseline
                    && name == "worktree.baseline"
                    && entry.kind == EntryKind::Regular
                {
                    continue;
                }
                // `init`'s two temporaries (D2 added the second): each holds at most a prefix of what it is written to carry.
                let temporary_of: Option<&[&[u8]]> = if name.starts_with(FORMAT_TEMP_PREFIX) {
                    Some(&INIT_MARKERS)
                } else if name.starts_with(CURRENT_BRANCH_TEMP_PREFIX) {
                    Some(&[CURRENT_BRANCH_AT_INIT])
                } else {
                    None
                };
                if let (Some(carries), EntryKind::Regular) = (temporary_of, entry.kind) {
                    let held = read_file_range_if_exists(
                        root,
                        &child,
                        0,
                        carries.iter().map(|bytes| bytes.len()).max().unwrap_or(0) + 1,
                    )?
                    .unwrap_or_default();
                    if carries.iter().any(|bytes| bytes.starts_with(&held)) {
                        continue;
                    }
                    return Ok(false);
                }
            }
            if tolerated.active_lock
                && entry.kind == EntryKind::Regular
                && child
                    == self
                        .repository_relative(&self.active_lock_path(super::DEFAULT_ACTIVE_NAME))?
            {
                continue;
            }
            if tolerated.trust && entry.kind == EntryKind::Regular && self.is_a_trust_file(&child) {
                continue;
            }
            match (expected.get(&child), entry.kind) {
                (Some(InitEntry::Directory(_)), EntryKind::Directory) => {
                    if !self.directory_holds_only_inits_entries(&child, expected, tolerated)? {
                        return Ok(false);
                    }
                }
                (Some(InitEntry::File { bytes, .. }), EntryKind::Regular) => {
                    let held = read_file_range_if_exists(root, &child, 0, bytes.len() + 1)?
                        .unwrap_or_default();
                    if !(held.is_empty() || held.as_slice() == *bytes) {
                        return Ok(false);
                    }
                }
                _ => return Ok(false),
            }
        }
        Ok(true)
    }
}

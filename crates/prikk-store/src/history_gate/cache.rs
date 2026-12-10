//! 0.66.0: **what has been judged clean**, kept under `.prikk/cache/` so that a write does not judge the same history again.
//!
//! **A cache can only skip a judgement, never grant one.** An id is here only after it, and everything behind it, was judged clean under
//! the header's key (the trust tip and this binary's version) and the writer that judged it had published. Another key, a header that
//! does not read, or a record that is not exactly the one this header makes of its id reads as absent, never as an error. `verify` does not
//! read this file.
//!
//! The file is a header and fixed-size records. A write appends its new records without a sync (losing them costs one judgement); a file of
//! another key, or whose length is not a whole number of records, is replaced. A warm write asks about the newest record, so a lookup
//! reads the header and the last few records, and the whole file only when the id is not among them.
//!
//! | after the publication, before or during the cache write | work done | lost | the next write | damage |
//! |---|---|---|---|---|
//! | killed before the append | the ref moved | the new records | judges from the tip back to the first kept record, then keeps | none |
//! | killed during the append (a torn record) | the ref moved | the torn record and those after it | the torn record never matches; the file is replaced at the next keep | `doctor` notes it |
//! | killed during a replace (another key, or after a tear) | the ref moved | nothing of the old file, or the new one whole | a miss, or a hit | none |
//! | the append fails (no space, read-only cache) | the ref moved | the new records | as the first row | none |

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use prikk_object::ObjectId;

use crate::foundation::fsutil::{
    append_cache_file, read_file_if_exists, read_file_range_if_exists, write_file_atomically,
};
use crate::foundation::kept_file::stat_file;
use crate::foundation::layout::RepositoryLayout;

const FILE_NAME: &str = "trusted-history.v1";
const MAGIC: &[u8] = b"PRIKK-TRUSTED-HISTORY-v1\0";
const CHECK_LEN: usize = 8;
const RECORD_LEN: usize = 32 + CHECK_LEN;
/// How many of the newest records a lookup reads before it reads them all.
const NEWEST: usize = 100;
/// The judgement a kept entry was reached under.
const BINARY_VERSION: &str = env!("CARGO_PKG_VERSION");

type Record = [u8; RECORD_LEN];

fn cache_path(layout: &RepositoryLayout) -> PathBuf {
    layout.cache_dir().join(FILE_NAME)
}

/// Why a kept judgement is not used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Miss {
    Absent,
    Damaged,
    TrustChanged,
    Upgraded,
}

/// The header for `trust_tip` as a binary of `version` judges.
pub(super) fn header(trust_tip: &[u8; 32], version: &str) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(
        &u16::try_from(version.len())
            .unwrap_or(u16::MAX)
            .to_be_bytes(),
    );
    out.extend_from_slice(version.as_bytes());
    out.extend_from_slice(trust_tip);
    let check = prikk_hash::sha256(&out);
    out.extend_from_slice(&check);
    out
}

/// One record: the id, and a check that binds it to the header it sits under.
pub(super) fn record(header: &[u8], id: &[u8; 32]) -> Record {
    let mut keyed = header.to_vec();
    keyed.extend_from_slice(id);
    let check = prikk_hash::sha256(&keyed);
    let mut out = [0_u8; RECORD_LEN];
    for (slot, byte) in out.iter_mut().zip(id.iter().chain(check.iter())) {
        *slot = *byte;
    }
    out
}

/// A header as read: its version, its trust tip, and its length.
fn read_header(bytes: &[u8]) -> Option<(&[u8], [u8; 32], usize)> {
    let rest = bytes.strip_prefix(MAGIC)?;
    let (length, rest) = rest.split_at_checked(2)?;
    let length = usize::from(u16::from_be_bytes(length.try_into().ok()?));
    let (version, rest) = rest.split_at_checked(length)?;
    let (tip, rest) = rest.split_at_checked(32)?;
    let checked = MAGIC.len() + 2 + length + 32;
    if prikk_hash::sha256(bytes.get(..checked)?).as_slice() != rest.get(..32)? {
        return None;
    }
    Some((version, tip.try_into().ok()?, checked + 32))
}

fn records(bytes: &[u8]) -> impl Iterator<Item = Record> + '_ {
    bytes
        .chunks_exact(RECORD_LEN)
        .filter_map(|chunk| chunk.try_into().ok())
}

/// The kept records under one key, or why there are none.
pub(super) struct Kept {
    header: Vec<u8>,
    relative: Option<PathBuf>,
    /// How many whole records the file held when it was opened.
    count: usize,
    /// A length that is not a whole number of records.
    torn: bool,
    pub(super) miss: Option<Miss>,
    newest: Option<Vec<u8>>,
    all: Option<HashSet<Record>>,
}

impl Kept {
    pub(super) fn open(layout: &RepositoryLayout, trust_tip: &[u8; 32]) -> Self {
        let header = header(trust_tip, BINARY_VERSION);
        let relative = layout.repository_relative(&cache_path(layout)).ok();
        let mut kept = Self {
            header,
            relative,
            count: 0,
            torn: false,
            miss: Some(Miss::Absent),
            newest: None,
            all: None,
        };
        let Some(relative) = kept.relative.clone() else {
            return kept;
        };
        let root = layout.repository_mutation_root();
        let size = match stat_file(root, &relative) {
            Ok(state) if state.identity.is_none() && state.size == 0 => return kept,
            Ok(state) => usize::try_from(state.size).unwrap_or(0),
            Err(_) => {
                kept.miss = Some(Miss::Damaged);
                return kept;
            }
        };
        // Long enough for any version string a header was written with.
        let Some(start) = read_range(layout, &relative, 0, size.min(256)) else {
            kept.miss = Some(Miss::Damaged);
            return kept;
        };
        kept.miss = match read_header(&start) {
            None => Some(Miss::Damaged),
            Some((version, _, _)) if version != BINARY_VERSION.as_bytes() => Some(Miss::Upgraded),
            Some((_, tip, _)) if tip != *trust_tip => Some(Miss::TrustChanged),
            Some(_) => None,
        };
        if kept.miss.is_none() {
            let body = size.saturating_sub(kept.header.len());
            kept.count = body / RECORD_LEN;
            kept.torn = body % RECORD_LEN != 0;
        }
        kept
    }

    /// The whole records from number `first` on.
    fn read_from(&self, layout: &RepositoryLayout, first: usize) -> Vec<u8> {
        let wanted = self.count.saturating_sub(first) * RECORD_LEN;
        let offset = self.header.len() + first * RECORD_LEN;
        self.relative
            .as_deref()
            .filter(|_| wanted != 0)
            .and_then(|relative| read_range(layout, relative, offset, wanted))
            .unwrap_or_default()
    }

    /// Whether `id` is kept.
    pub(super) fn holds(&mut self, layout: &RepositoryLayout, id: ObjectId) -> bool {
        if self.miss.is_some() || self.count == 0 {
            return false;
        }
        let wanted = record(&self.header, id.as_bytes());
        if let Some(all) = &self.all {
            return all.contains(&wanted);
        }
        let first = self.count.saturating_sub(NEWEST);
        let newest = match &self.newest {
            Some(newest) => newest,
            None => {
                let read = self.read_from(layout, first);
                self.newest.insert(read)
            }
        };
        if records(newest).any(|kept| kept == wanted) {
            return true;
        }
        if first == 0 {
            return false;
        }
        let all: HashSet<Record> = records(&self.read_from(layout, 0)).collect();
        self.all.insert(all).contains(&wanted)
    }
}

fn read_range(
    layout: &RepositoryLayout,
    relative: &Path,
    offset: usize,
    length: usize,
) -> Option<Vec<u8>> {
    let offset = u64::try_from(offset).ok()?;
    read_file_range_if_exists(layout.repository_mutation_root(), relative, offset, length)
        .ok()
        .flatten()
}

/// Keep `ids` under `trust_tip`. The caller holds the active lock. The file is looked at again here, so that what is appended to is the file
/// as it is now. Best-effort: a failure to write leaves fewer entries, never an error.
pub(super) fn keep(layout: &RepositoryLayout, trust_tip: &[u8; 32], ids: &[ObjectId]) {
    let kept = Kept::open(layout, trust_tip);
    let Some(relative) = kept.relative.as_deref() else {
        return;
    };
    let mut added = Vec::with_capacity(ids.len() * RECORD_LEN);
    for id in ids {
        added.extend_from_slice(&record(&kept.header, id.as_bytes()));
    }
    let root = layout.repository_mutation_root();
    if kept.miss.is_none() && !kept.torn {
        if !added.is_empty() {
            let _ = append_cache_file(root, relative, &added);
        }
        return;
    }
    // Another key, damage, or a torn tail: replaced, keeping the records that still read under this key.
    let mut fresh = kept.header.clone();
    for old in records(&kept.read_from(layout, 0)) {
        if is_whole(&kept.header, &old) {
            fresh.extend_from_slice(&old);
        }
    }
    fresh.extend_from_slice(&added);
    let _ = write_file_atomically(root, relative, &fresh);
}

fn is_whole(header: &[u8], kept: &Record) -> bool {
    kept.get(..32)
        .and_then(|id| <[u8; 32]>::try_from(id).ok())
        .is_some_and(|id| record(header, &id) == *kept)
}

/// Whether the file is there and damaged: a header that does not read, a length that is not whole records, or a record whose check does
/// not hold. A file of another key is not damaged. For `doctor`'s note.
///
/// # Errors
/// **A file that cannot be read** (0.67.0 fix round 1 F2), in words: prikk cannot tell whether it is damaged, so nothing calls it damaged and
/// nothing removes it.
pub(super) fn damage(layout: &RepositoryLayout) -> Result<bool, String> {
    let Ok(relative) = layout.repository_relative(&cache_path(layout)) else {
        return Ok(false);
    };
    let read = read_file_if_exists(layout.repository_mutation_root(), &relative)
        .map_err(|err| format!("it could not be read: {err}"))?;
    let Some(bytes) = read else {
        return Ok(false);
    };
    let Some((_, _, start)) = read_header(&bytes) else {
        return Ok(true);
    };
    let header = bytes.get(..start).unwrap_or(&[]);
    let body = bytes.get(start..).unwrap_or(&[]);
    Ok(body.len() % RECORD_LEN != 0 || records(body).any(|kept| !is_whole(header, &kept)))
}

/// **What is at the cache's path** (0.67.0 C1): for `doctor`'s note and `doctor --rebuild-caches`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OnDisk {
    /// No file.
    Absent,
    /// A file that is not damaged (of any key).
    Whole,
    /// A file [`is_damaged`] says is damaged.
    Damaged,
    /// Something prikk did not write there: a directory, a symbolic link, or another kind, in words.
    NotAFile(&'static str),
    /// **An entry prikk could not inspect** (0.67.0 fix round 1 F2): its kind, or the file, could not be read; why, in words. prikk does not know
    /// what it is, so nothing removes it.
    NotInspected(String),
}

/// What is at the cache's path. Reads nothing but the entry's kind, and the file when it is one.
pub(super) fn on_disk(layout: &RepositoryLayout) -> OnDisk {
    use crate::foundation::fsutil::EntryKind;
    let Ok(relative) = layout.repository_relative(&cache_path(layout)) else {
        return OnDisk::Absent;
    };
    match crate::foundation::fsutil::inspect_entry(layout.repository_mutation_root(), &relative) {
        Ok(None) => OnDisk::Absent,
        // 0.67.0 fix round 1 F2: an entry whose kind cannot be read was taken for a file, and a file that cannot be read for a damaged one, which
        // `--rebuild-caches` then removed. A command that removes something must know what it is.
        Err(err) => OnDisk::NotInspected(format!("its kind could not be read: {err}")),
        Ok(Some(EntryKind::Regular)) => match damage(layout) {
            Ok(true) => OnDisk::Damaged,
            Ok(false) => OnDisk::Whole,
            Err(why) => OnDisk::NotInspected(why),
        },
        Ok(Some(EntryKind::Directory)) => OnDisk::NotAFile("a directory"),
        Ok(Some(EntryKind::Symlink)) => OnDisk::NotAFile("a symbolic link"),
        Ok(Some(EntryKind::Other)) => OnDisk::NotAFile("neither a file nor a directory"),
    }
}

/// Remove the cache file. The caller holds the active lock (every keep is made under it) and has seen a file there.
///
/// # Errors
/// The removal's own error.
pub(super) fn remove(layout: &RepositoryLayout) -> prikk_error::Result<()> {
    let relative = layout.repository_relative(&cache_path(layout))?;
    crate::foundation::fsutil::remove_file_if_present_required(
        layout.repository_mutation_root(),
        &relative,
    )
    .map(|_| ())
}

#[cfg(test)]
mod tests;

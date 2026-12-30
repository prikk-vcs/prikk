//! Container-backed object store (RFC 102 Stage 3). Public API (`FileObjectStore`, `ObjectReader`,
//! `ObjectWriter`) is unchanged from the loose-file implementation this replaces -- every other call
//! site in the workspace uses only that trait interface, so none of them needed to change. Only the
//! internals moved: reads and writes now go through `index.rs`'s lookup/write-protocol functions,
//! which target `container.rs`'s per-type container files instead of one file per object.

use std::cell::RefCell;
use std::collections::HashMap;

mod index_snapshot;
use index_snapshot::IndexSnapshot;
#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
pub(crate) use index_snapshot::index_data_copies_for_test;

use prikk_error::{PrikkError, Result};
use prikk_object::{ObjectEnvelope, ObjectId, ObjectType};

use crate::foundation::index::append_object_to_container_with_known_body;
use crate::foundation::index::{
    self, IndexEntry, WriteDecision, append_object_to_container, decide_write_outcome,
    read_object_envelope_at,
};
use crate::foundation::layout::{LockableContainer, RepositoryLayout};
use crate::lock::{ContainerLockGuard, acquire_container_locks};

/// What to do when a container holds an object the object index does not list (Series 3f). **Here, not in `refs` or `verify`:** the object reader's own sentence needs it, and a store layer that
/// named a higher one for its words would close a dependency cycle through it.
pub const INDEX_LOST_IT: &str = "run `prikk doctor --repair-index`, which rebuilds the object index from the containers (nothing is lost, and commits waiting for a `seal` are kept)";

/// **Series 3f**: a container holds a record of `id` and the object index does not list it (the caller found the object absent). `false` when nothing can be read: the sentence then says
/// what it said before. Asked only when a sentence about a missing object is about to be printed.
#[must_use]
pub(crate) fn object_index_lost_it(layout: &RepositoryLayout, id: ObjectId) -> bool {
    a_container_holds_a_record_of(layout, id).unwrap_or(false)
}

/// Whether any object container holds a (parsing) record of `id`, whatever the index says: the answer to *was it given to this repository and lost from its index*, asked only of
/// an object the trust chain names and the index does not hold.
pub(crate) fn a_container_holds_a_record_of(
    layout: &RepositoryLayout,
    id: ObjectId,
) -> Result<bool> {
    #[cfg(test)]
    let _whole_read_scope = crate::foundation::fsutil::whole_read_guard::declare("verify-scan");
    for object_type in crate::foundation::layout::persisted_object_types() {
        let path =
            layout.container_slot_path(object_type, crate::foundation::layout::ContainerSlot::A);
        let relative = layout.repository_relative(&path)?;
        let Some(bytes) = crate::foundation::fsutil::read_file_if_exists(
            layout.repository_mutation_root(),
            &relative,
        )?
        else {
            continue;
        };
        let replay = crate::foundation::container::decode_container_records(object_type, &bytes)?;
        if replay
            .records
            .iter()
            .any(|record| record.envelope.object_id() == id)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Which of `ids` a Blob container holds a (parsing) record of, whatever the object index says: **one pass over the container for the whole set** (F1: every id a patch only names and the
/// index does not list is asked at once, not one scan each), **one frame at a time** -- the container is never held whole (`archive export` of a repository with one edited-then-deleted file
/// must not need a multiple of everything the repository stores). A record that does not parse does not stop the search for the others. Asked only when such an id exists.
pub(crate) fn blob_container_holds_records_of(
    layout: &RepositoryLayout,
    ids: &std::collections::BTreeSet<ObjectId>,
) -> Result<std::collections::BTreeSet<ObjectId>> {
    let mut found = std::collections::BTreeSet::new();
    if ids.is_empty() {
        return Ok(found);
    }
    let path = layout.container_slot_path(
        ObjectType::Blob,
        crate::foundation::layout::ContainerSlot::A,
    );
    let mut file = match std::fs::File::open(&path) {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(found),
        Err(err) => return Err(err.into()),
    };
    let len = file.metadata()?.len();
    let section_len = usize::try_from(len)
        .map_err(|_| PrikkError::Integrity("the blob container is too long to scan".to_string()))?;
    let mut source =
        crate::foundation::frame_source::SectionFrameSource::new(&mut file, 0, section_len);
    crate::foundation::container::decode_frames_with(
        ObjectType::Blob,
        &mut source,
        None,
        |record| {
            let id = record.envelope.object_id();
            if ids.contains(&id) {
                found.insert(id);
            }
            Ok(())
        },
    )?;
    Ok(found)
}

/// **0.71.0 Series 3f**: what a sentence that says an object is *missing* or *not held* adds when `reader` is a repository's and a container holds a record of `id` that the object index does not
/// list (the index file is gone, or cut at an entry): `"; a container holds it and the object index does not list it: run `prikk doctor --repair-index` ..."`, else the empty string. The
/// containers are read **only when the sentence is about to be printed** (the caller already failed to find the object).
#[must_use]
pub(crate) fn index_lost_suffix(reader: &(impl ObjectReader + ?Sized), id: ObjectId) -> String {
    match reader.repository_layout() {
        Some(layout) if object_index_lost_it(layout, id) => format!(
            "; a container holds it and the object index does not list it: {}",
            INDEX_LOST_IT
        ),
        _ => String::new(),
    }
}

/// Read-only object access boundary.
pub trait ObjectReader {
    /// Read an object by ID.
    fn read_object(&self, id: ObjectId) -> Result<Option<ObjectEnvelope>>;

    /// The repository this reader reads, when it reads one (0.71.0 Series 3f): what a sentence about an object that is *not held* asks, **only when it is about to be printed**, whether a container
    /// holds a record the object index does not list. A reader of a delivery, or of memory, has none.
    fn repository_layout(&self) -> Option<&RepositoryLayout> {
        None
    }

    /// Read and require a specific object type. Default-implemented in terms of `read_object` alone
    /// (RFC 111 §6.1: every implementor -- `FileObjectStore`, `ObjectReadSnapshot`,
    /// `ObjectWriteSession`, `MemoryObjectStore` -- gets this for free, and any function generic over
    /// `impl ObjectReader` can call it without depending on a concrete type). One body, not one per
    /// implementor (Stage 1 review v1 §3): every concrete type's own `read_typed` delegates here too.
    fn read_typed(&self, id: ObjectId, object_type: ObjectType) -> Result<Option<ObjectEnvelope>> {
        let Some(envelope) = self.read_object(id)? else {
            return Ok(None);
        };
        if envelope.object_type != object_type {
            return Err(PrikkError::ObjectTypeMismatch {
                expected: object_type.to_string(),
                actual: envelope.object_type.to_string(),
            });
        }
        Ok(Some(envelope))
    }

    /// Whether an object with this id and type is present. The default reads it; an implementor
    /// holding an index answers from the index without reading the object (RFC 136 increment 1b:
    /// checking a snapshot's content Blobs must not read every file's bytes).
    fn has_object(&self, id: ObjectId, object_type: ObjectType) -> Result<bool> {
        Ok(self.read_typed(id, object_type)?.is_some())
    }
}

/// Write object boundary.
pub trait ObjectWriter {
    /// Write an object envelope after validation.
    fn write_object(&mut self, envelope: &ObjectEnvelope) -> Result<ObjectId>;
}

/// A position in an `entries: Vec<IndexEntry>`, checked to fit `u32` -- 0.55.0 step 3 Part 1 (2C,
/// ruling C1): a workspace-wide index past 4 billion entries is not realistic today, but the
/// conversion is still checked, never `as`, so a repository that somehow reached one refuses with a
/// named cause instead of silently wrapping to the wrong entry.
fn checked_index_position(position: usize) -> Result<u32> {
    u32::try_from(position).map_err(|_| {
        PrikkError::Integrity(format!(
            "object index has grown past u32::MAX entries (position {position}); the id-to-position \
             map cannot represent it"
        ))
    })
}

/// Build an id-to-position map from a freshly-decoded or -rebuilt `entries`, in its own forward
/// (append) order -- 0.55.0 step 3 Part 1 (2C, ruling C1). A later insert for a repeated id
/// overwrites the earlier one, so the map's own stored position for any id is always whichever
/// record is last in `entries`, exactly the "last entry wins" result `.iter().rev().find(...)`
/// already gave -- confirmed by a dedicated test, not just asserted here (ruling C3: duplicates are
/// not rare, every format-7 signature merge appends a new record for the same id).
fn index_position_map(entries: &[IndexEntry]) -> Result<HashMap<ObjectId, u32>> {
    let mut by_id = HashMap::with_capacity(entries.len());
    for (position, entry) in entries.iter().enumerate() {
        by_id.insert(entry.object_id, checked_index_position(position)?);
    }
    Ok(by_id)
}

/// The one true incremental-extend step (0.55.0 step 3 Part 1's own `ensure_current_impl`
/// branch, factored out in Part 2 (F2) so the property test in `tests/c1_id_position_map.rs`
/// exercises this exact code instead of a hand-copied reproduction of it -- a copy can pass even
/// when the real branch is broken, as the review's own control 2 found only through an unrelated
/// pre-existing test).
///
/// F3: every new entry's position is computed and checked *before* `by_id` or `entries` is
/// mutated at all. The previous shape inserted into `by_id` as it went, so a `checked_index_
/// position` failure partway through a batch left `by_id` and `entries` out of step (unreachable
/// below `u32::MAX` entries, but no longer possible either way).
fn extend_entries_and_by_id(
    entries: &mut Vec<IndexEntry>,
    by_id: &mut HashMap<ObjectId, u32>,
    tail_entries: Vec<IndexEntry>,
) -> Result<()> {
    let start = entries.len();
    let mut positions = Vec::with_capacity(tail_entries.len());
    for offset in 0..tail_entries.len() {
        let position = start.checked_add(offset).ok_or_else(|| {
            PrikkError::Integrity(
                "object index position overflowed usize while extending".to_string(),
            )
        })?;
        positions.push(checked_index_position(position)?);
    }
    for (entry, &position) in tail_entries.iter().zip(positions.iter()) {
        by_id.insert(entry.object_id, position);
    }
    entries.extend(tail_entries);
    Ok(())
}

/// `resolve_object_location_entries`'s own decode-or-rebuild result, memoized against the index
/// file's raw stat length (0.50.0 step 1 Part D1) -- see [`FileObjectStore`]'s own field doc for why.
#[derive(Debug, Clone)]
struct LookupCache {
    /// The index file's raw stat length `entries` was computed against. A length match means
    /// nothing has written to the index since, so `entries` is still exactly what a fresh decode
    /// (or rebuild) would produce -- recomputing it would re-pay the same cost for the same answer.
    index_file_length: u64,
    entries: Vec<IndexEntry>,
    /// 0.55.0 step 3 Part 1 (2C, ruling C1): id -> position in `entries`, built once alongside
    /// `entries` itself (this cache is always replaced wholesale, never incrementally extended --
    /// `resolve_cached`'s own cold path below is the only place that builds it).
    by_id: HashMap<ObjectId, u32>,
}

/// File-backed object store.
#[derive(Debug, Clone)]
pub struct FileObjectStore {
    layout: RepositoryLayout,
    /// 0.50.0 step 1 Part D1: `resolve_object_location_entries`'s fallback scan (`rebuild_index_from_
    /// containers`, paid whenever the index has a tail or interior damage) used to run again on
    /// *every* unlocked lookup this handle made, for as long as the tail or damage was on disk --
    /// `log`/`cat`/`show`/`tree` over N objects each paid N full container rescans. Memoized here,
    /// one `RefCell` per handle: a `Clone`d handle gets its own independent cache (a fresh memo, not
    /// shared state), matching every other `Clone` of this type today. Invalidated purely by the
    /// index file's own raw stat length changing -- the same signal `IndexSnapshot::ensure_current`
    /// uses, chosen for the same reason: cheaper than re-deciding whether a rebuild is still needed.
    lookup_cache: RefCell<Option<LookupCache>>,
}

impl FileObjectStore {
    /// Create a file object store for a repository layout.
    #[must_use]
    pub fn new(layout: RepositoryLayout) -> Self {
        Self {
            layout,
            lookup_cache: RefCell::new(None),
        }
    }

    /// Return the repository layout.
    #[must_use]
    pub fn layout(&self) -> &RepositoryLayout {
        &self.layout
    }

    /// Return true if an object with this id and type is indexed.
    #[must_use]
    pub fn contains_object(&self, object_type: ObjectType, id: ObjectId) -> bool {
        if object_type == ObjectType::RefUpdate {
            return false;
        }
        matches!(
            self.resolve_cached(id),
            Ok(Some(entry)) if entry.object_type == object_type
        )
    }

    /// [`resolve_object_location_entries`], memoized per handle (0.50.0 step 1 Part D1) -- see
    /// this type's own `lookup_cache` field doc for why and [`LookupCache`] for the invalidation rule.
    fn resolve_cached(&self, id: ObjectId) -> Result<Option<IndexEntry>> {
        let current_length = current_index_file_length(&self.layout)?;
        if let Some(cache) = self.lookup_cache.borrow().as_ref() {
            if cache.index_file_length == current_length {
                // In range by construction: every `by_id` value is a position `index_position_map`
                // checked against `entries.len()` at the time it was inserted. `.get()` is used
                // anyway to satisfy `clippy::indexing_slicing`, not because this can fail.
                return Ok(cache
                    .by_id
                    .get(&id)
                    .and_then(|&position| cache.entries.get(position as usize))
                    .copied());
            }
        }
        let entries = resolve_object_location_entries(&self.layout)?;
        let by_id = index_position_map(&entries)?;
        let found = by_id
            .get(&id)
            .and_then(|&position| entries.get(position as usize))
            .copied();
        *self.lookup_cache.borrow_mut() = Some(LookupCache {
            index_file_length: current_length,
            entries,
            by_id,
        });
        Ok(found)
    }
}

impl ObjectReader for FileObjectStore {
    fn repository_layout(&self) -> Option<&RepositoryLayout> {
        Some(&self.layout)
    }

    fn read_object(&self, id: ObjectId) -> Result<Option<ObjectEnvelope>> {
        let Some(entry) = self.resolve_cached(id)? else {
            return Ok(None);
        };
        read_object_at_entry(&self.layout, &entry, id)
    }

    fn has_object(&self, id: ObjectId, object_type: ObjectType) -> Result<bool> {
        Ok(matches!(
            self.resolve_cached(id)?,
            Some(entry) if entry.object_type == object_type
        ))
    }
}

impl ObjectWriter for FileObjectStore {
    fn write_object(&mut self, envelope: &ObjectEnvelope) -> Result<ObjectId> {
        if envelope.object_type == ObjectType::RefUpdate {
            return Err(PrikkError::UnsupportedObjectType(
                "RefUpdate is stored inline in ref logs for v1".to_string(),
            ));
        }
        self.layout.validate_format()?;
        crate::format::validate_object_envelope(self.layout.format(), envelope)?;
        // The write protocol (design §5, handoff §3) lives in `index.rs`, not here: append the
        // object record to its container and make it durable, then and only then append the index
        // entry. Stated at that call site too, not only here. The idempotency decision itself (RFC
        // 111 §6.1 addendum, C2) is `index::decide_write_outcome`, shared verbatim with
        // `ObjectWriteSession` below -- only where its `existing` lookup comes from differs: this
        // type always re-decodes the whole index (unchanged cost, a safe default for any call site
        // not migrated to a snapshot-backed type).
        // RFC 156 Stage 2b: the decision is made under the object-store lock, against the index as it
        // is then, so a concurrent writer's record for the same id is seen and merged, never lost.
        let layout = &self.layout;
        append_object_under_lock(layout, envelope.object_type, || {
            let existing = resolve_object_location_locked(layout, envelope.object_id())?;
            locked_write(layout, envelope, existing.as_ref())
        })
    }
}

/// Append one object under the object-store lock — **the only production route to
/// [`append_object_to_container`]**, and the whole of RFC 102's 2026-09-12 ruling.
///
/// The lock spans the entire append: the container length read, the container append, and the index
/// append. That span is the requirement, not an implementation detail — `offset` is derived from the
/// length *before* the append and written to the index *after* it, so two writers that read the same
/// length both record the same offset and one index entry ends up pointing at the other's record.
/// `O_APPEND` keeps the container bytes intact either way, which is why the damage surfaced as an
/// unreadable index entry rather than a torn container.
///
/// **Measured before this lock existed**: twelve concurrent `prikk tag create` in one repository left
/// two index entries claiming one offset and `prikk verify` failing — two runs of four here, four of
/// four on the reviewer's machine. Ordinary commands: `commit` holds `ActiveLock`, while `tag
/// create`, `merge` and `sync build` held nothing at all, so nothing serialised them.
///
/// **Taken here, not inside `append_object_to_container`**, because `foundation` is the bottom layer
/// and must not depend on `crate::lock` — the coupling gate rejected `foundation -> lock` when the
/// acquisition was placed there. Taken here, not per caller, because the eleven object-append call
/// sites across `commit`, `seal`, `merge`, `bundle import`, `sync accept/build/seal`, `tag create`
/// and ref publication all funnel through `ObjectWriter::write_object` — five of them holding no
/// lock whatsoever.
///
/// **This lock is a leaf: nothing is acquired while it is held**, which is what makes it safe to take
/// inside a call `publish_ref` already makes while holding `RefLock` plus the ref container locks.
/// The nesting is one-directional and no inversion is expressible. It is fail-fast like every other
/// lock here, so two overlapping object appends now produce one visible `lock conflict` instead of a
/// silently wrong index.
///
/// **RFC 156 Stage 2b: the write decision is made inside this hold, not before it.** `choose` runs with
/// the lock held and reads the index as it is *now*, so two writers merging signatures into one id each
/// see the other's record — decide-then-lock would let the second append a union that omits the first's
/// signature. `choose` only reads; it acquires nothing, so the lock stays a leaf.
fn append_object_under_lock<'a>(
    layout: &RepositoryLayout,
    object_type: ObjectType,
    choose: impl FnOnce() -> Result<LockedWrite<'a>>,
) -> Result<ObjectId> {
    let _object_store_lock = acquire_container_locks(layout, &[LockableContainer::ObjectStore])?;
    let appended = match choose()? {
        LockedWrite::AlreadyPresent(id) => return Ok(id),
        LockedWrite::Append(envelope) => envelope,
    };
    let envelope: &ObjectEnvelope = &appended;
    append_object_to_container(layout, object_type, envelope).map(|entry| entry.object_id)
}

/// As [`append_object_under_lock`], but for a caller that already holds the `ObjectStore`
/// container lock itself, across many appends -- RFC 155 Part I-A2's own fix (review
/// `rfc155-impl-IA-review-v1`, finding IA1(a)): `archive::import`'s stage 1 holds `ObjectStore`
/// from the journal to the commit point, so taking it again here, per append, would be that same
/// process conflicting with its own continuous hold (this crate's locks are fail-fast exclusive
/// creates, not a reentrant mutex -- confirmed the hard way in Part I-A, whose first attempt at
/// holding this lock through stage 1 hit exactly that `LockConflict` against itself).
///
/// `guard` is checked, not assumed, to actually hold `ObjectStore`
/// ([`ContainerLockGuard::holds`]) -- a caller cannot reach the container-append primitive while
/// believing it holds a lock it does not.
/// 0.55.0 step 3 Part 3b-ii added `known_body`: an optional known-raw-encoding hint, used only
/// when `choose`'s own result is `LockedWrite::Append(Cow::Borrowed(..))` (the `New` outcome: the
/// candidate is appended unchanged), never for `Cow::Owned` (`Merge`: the content genuinely
/// differs from any hint taken before the merge). This is a structural check against the exact
/// value this call's own decision just produced, not a trust of what the caller claims. This
/// function's only caller (`write_object_under_held_lock_with_known_body`) passes `None` on every
/// path but `bundle import`'s pass 2, so every other write keeps today's behavior exactly.
fn append_object_under_held_lock_with_known_body<'a>(
    layout: &RepositoryLayout,
    guard: &ContainerLockGuard,
    object_type: ObjectType,
    choose: impl FnOnce() -> Result<LockedWrite<'a>>,
    known_body: Option<&[u8]>,
) -> Result<ObjectId> {
    if !guard.holds(LockableContainer::ObjectStore) {
        return Err(PrikkError::lock_conflict(
            "append_object_under_held_lock was called without the object-store lock actually \
             held -- refusing rather than appending unsynchronized"
                .to_string(),
        ));
    }
    let appended = match choose()? {
        LockedWrite::AlreadyPresent(id) => return Ok(id),
        LockedWrite::Append(envelope) => envelope,
    };
    let body_override = match &appended {
        std::borrow::Cow::Borrowed(_) => known_body,
        std::borrow::Cow::Owned(_) => None,
    };
    let envelope: &ObjectEnvelope = &appended;
    append_object_to_container_with_known_body(layout, object_type, envelope, body_override)
        .map(|entry| entry.object_id)
}

/// The index file's current raw byte length, independent of what any decode of it produced --
/// needed after a reader's scan fallback (below), whose `entries` come from the containers, not from
/// decoding this file, so there is no decode-derived extent to reuse.
fn current_index_file_length(layout: &RepositoryLayout) -> Result<u64> {
    let relative = layout.repository_relative(&layout.container_index_path())?;
    Ok(crate::foundation::fsutil::stat_file_state_if_exists(
        layout.repository_mutation_root(),
        &relative,
    )?
    .map_or(0, |stat| stat.size))
}

/// RFC 162 rule 1: the object index is a pure cache, and a reader never refuses while the containers
/// are sound. Unlike `foundation::index::replay_index` (the foundation-layer primitive, which reports a damaged
/// entry rather than rebuilding -- `foundation` must not depend on `crate::lock`, so it cannot rebuild
/// itself; 0.58.0 P2a removed its test-only wrapper `lookup_object_location`), this is the object-store layer's own lookup: if the index is damaged, **or
/// has a trailing-partial tail (0.50.0 step 1, A5)**, it scans the containers in memory
/// (`rebuild_index_from_containers`, the same scan `doctor --repair-index` uses, but without
/// installing anything) -- this is the round's chosen half of rule 1's "a reader falls back to
/// scanning the containers, or rebuilds under the lock." A5's own defect: the most-recently-written
/// object's index entry is exactly the one a crash leaves torn (the record is durable in its own
/// container before the index is appended), and the tail-only branch used to search only `replay.
/// entries`, which never contains that record -- reporting it `None` ("not found") though the object
/// is fully sound, a false "missing object" indistinguishable here from a real one until the
/// caller's own context (a ref's `verify` scan, say) turns it into one. The trailing-partial case
/// must take the identical fallback the damaged case already does, not a narrower one. Scanning, not
/// persisting, was chosen for every caller specifically because persisting from here would be a
/// hidden write: this function's only caller is `FileObjectStore::resolve_cached`, which `verify`
/// (documented read-only end to end, RFC 111 §6.1) reaches through the ordinary `ObjectReader`
/// interface.
///
/// **Returns every entry, not a single lookup** (0.50.0 step 1 Part D1): the common, sound case costs
/// exactly what it always did (one index decode, no lock, no scan); the damaged-or-tailed case pays
/// for one full container rescan, but `FileObjectStore::resolve_cached` -- this function's only
/// caller -- now memoizes the result per handle instead of calling this again for every object the
/// handle looks up, so that one rescan is paid at most once per handle per index-file state, not once
/// per lookup. A handle that reads N objects while a tail or damage is on disk used to pay N full
/// rescans for it; it now pays one.
fn resolve_object_location_entries(layout: &RepositoryLayout) -> Result<Vec<IndexEntry>> {
    let replay = index::replay_index(layout)?;
    if replay.has_item_failure() || replay.trailing_partial_bytes != 0 {
        index::rebuild_index_from_containers(layout)
    } else {
        Ok(replay.entries)
    }
}

/// The id of the object whose record starts at `offset` of `object_type`'s container (slot A), as the object index names it: `None` when the index cannot be read or names none there. Read-only, and
/// only for a sentence (`archive export` names the object it refuses by its id); a refusal never depends on it.
pub(crate) fn object_id_recorded_at(
    layout: &RepositoryLayout,
    object_type: ObjectType,
    offset: u64,
) -> Option<ObjectId> {
    let replay = index::replay_index(layout).ok()?;
    replay
        .entries
        .iter()
        .find(|entry| {
            entry.slot == crate::foundation::layout::ContainerSlot::A
                && entry.object_type == object_type
                && entry.offset == offset
        })
        .map(|entry| entry.object_id)
}

/// Like [`resolve_object_location_entries`], but for use only from inside `append_object_under_lock`'s hold --
/// this is rule 1's writer half: called before the write decision is made, so a writer that finds the
/// index damaged rebuilds it **on disk** (the lock it already holds makes this safe to persist) and
/// never appends behind damage.
fn resolve_object_location_locked(
    layout: &RepositoryLayout,
    id: ObjectId,
) -> Result<Option<IndexEntry>> {
    let replay = index::replay_index(layout)?;
    // RFC 162 rule 1: "a write never buries a torn index tail." A trailing partial with no `Failed`
    // item is not refused on read (a reader just does not see whatever is in it), but a *writer* is
    // about to append new bytes at the file's current end -- if that end is a torn tail, the append
    // would land behind it, sandwiching the tail between two sound regions and turning a clean tail
    // into interior damage. So the writer rebuilds first on *either* condition, not only on damage.
    let entries = if replay.has_item_failure() || replay.trailing_partial_bytes != 0 {
        index::repair_index_from_containers(layout, |lost| {
            crate::recovery_log::save_lost_ids(layout, lost)
        })?;
        index::replay_index(layout)?.entries
    } else {
        replay.entries
    };
    Ok(entries
        .into_iter()
        .rev()
        .find(|entry| entry.object_id == id))
}

/// What a writer does once it holds the object-store lock.
enum LockedWrite<'a> {
    /// The id already holds everything the candidate carries.
    AlreadyPresent(ObjectId),
    /// Append this record: the candidate itself, or the union of it and the stored record.
    Append(std::borrow::Cow<'a, ObjectEnvelope>),
}

/// The shared decision, as a locked write: `New` appends the candidate, `Merge` appends the union.
fn locked_write<'a>(
    layout: &RepositoryLayout,
    candidate: &'a ObjectEnvelope,
    existing: Option<&IndexEntry>,
) -> Result<LockedWrite<'a>> {
    Ok(
        match decide_write_outcome(layout, candidate.object_type, candidate, existing)? {
            WriteDecision::AlreadyPresent(id) => LockedWrite::AlreadyPresent(id),
            WriteDecision::New => LockedWrite::Append(std::borrow::Cow::Borrowed(candidate)),
            WriteDecision::Merge(union) => LockedWrite::Append(std::borrow::Cow::Owned(union)),
        },
    )
}

#[cfg(test)]
thread_local! {
    static BEFORE_OBJECT_STORE_LOCK: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

/// Test seam, unreachable from production: run `change` once, after a write session's lock-free check
/// and before it takes the object-store lock — the window in which another writer can store the same id.
#[cfg(test)]
pub(crate) fn before_object_store_lock_for_test(change: impl FnOnce() + 'static) {
    BEFORE_OBJECT_STORE_LOCK.with(|slot| *slot.borrow_mut() = Some(Box::new(change)));
}

/// Test-support only (RFC 156 Stage 0): append `envelope` as a **new record** for its id — to its
/// container and the index — **bypassing the write decision**, which would refuse a second envelope for
/// an id already stored. It builds the state RFC 156's union rule will write (a superseding record whose
/// signatures are the stored ones plus more) so released binaries can be measured against it before the
/// rule exists. Never compiled into a shipped build.
/// Gated on the feature alone: its only callers are other crates' tests, which build with it.
#[cfg(feature = "test-support")]
pub fn append_superseding_record_for_test_support(
    layout: &RepositoryLayout,
    envelope: &ObjectEnvelope,
) -> Result<()> {
    layout.validate_format()?;
    crate::format::validate_object_envelope(layout.format(), envelope)?;
    append_object_under_lock(layout, envelope.object_type, || {
        Ok(LockedWrite::Append(std::borrow::Cow::Borrowed(envelope)))
    })
    .map(|_| ())
}

/// Read validation shared by every reader below (`FileObjectStore`, `ObjectReadSnapshot`,
/// `ObjectWriteSession`): the index is trusted for *location*, but the bytes found there are always
/// checked against the id actually asked for by recomputing it from the decoded content -- free,
/// since decoding already happened. A mismatch is reported, never silently accepted and never a
/// fallback to scanning ("one seek", design §12/§10.3).
fn read_object_at_entry(
    layout: &RepositoryLayout,
    entry: &IndexEntry,
    id: ObjectId,
) -> Result<Option<ObjectEnvelope>> {
    read_object_at_entry_with(layout, entry, id, None)
}

/// [`read_object_at_entry`], through `kept`'s descriptors when given.
fn read_object_at_entry_with(
    layout: &RepositoryLayout,
    entry: &IndexEntry,
    id: ObjectId,
    kept: Option<&crate::foundation::fsutil::KeptRangeReader>,
) -> Result<Option<ObjectEnvelope>> {
    let envelope = match kept {
        Some(kept) => crate::foundation::index::read_object_envelope_at_kept(layout, entry, kept)?,
        None => read_object_envelope_at(layout, entry)?,
    };
    let computed = envelope.object_id();
    if computed != id {
        return Err(PrikkError::Integrity(format!(
            "index entry for {id} resolves to an envelope with computed id {computed}"
        )));
    }
    if envelope.object_type != entry.object_type {
        return Err(PrikkError::Integrity(format!(
            "index entry for {id} names type {}, envelope decoded as {}",
            entry.object_type, envelope.object_type
        )));
    }
    crate::format::validate_read_schema(layout.format(), &envelope)?;
    Ok(Some(envelope))
}

/// Read-only object access for one operation's lifetime (RFC 111 §6.1). Takes one decoded index
/// snapshot at construction and never re-decodes -- correct because a reader never writes, so it can
/// never observe its *own* write as missing the way a writer holding a stale snapshot could (RFC 111
/// Q3). A snapshot taken here may miss an object a concurrent writer appends after construction; that
/// is `verify`'s own already-documented point-in-time semantics, unchanged by this type (RFC 111 Q4).
pub struct ObjectReadSnapshot {
    layout: RepositoryLayout,
    snapshot: IndexSnapshot,
}

impl ObjectReadSnapshot {
    /// Open a read-only snapshot of `layout`'s object index, decoding it exactly once.
    pub fn open(layout: &RepositoryLayout) -> Result<Self> {
        #[cfg(feature = "test-support")]
        crate::foundation::test_hooks::count_for_test("PRIKK_TEST_COUNT_OBJECT_SNAPSHOTS");
        Ok(Self {
            layout: layout.clone(),
            snapshot: IndexSnapshot::open(layout)?,
        })
    }

    /// Return true if an object with this id and type is indexed, as of when this snapshot was
    /// taken.
    #[must_use]
    pub fn contains_object(&self, object_type: ObjectType, id: ObjectId) -> bool {
        if object_type == ObjectType::RefUpdate {
            return false;
        }
        matches!(self.snapshot.lookup(id), Some(entry) if entry.object_type == object_type)
    }

    /// Whether the object index lists `id` under any type, as of when this snapshot was taken. Reads no container.
    #[must_use]
    pub(crate) fn index_lists(&self, id: ObjectId) -> bool {
        self.snapshot.lookup(id).is_some()
    }
}

impl ObjectReadSnapshot {
    /// Bring the snapshot up to the object index as it is now: a stat, the last record, and a decode of only what was appended (the same
    /// refresh `check_write` makes). 0.59.0 RS2b: for a caller that read a pointer **after** the snapshot opened and found the RefState it names
    /// missing -- every object that RefState needs was durable before it, so the refreshed snapshot holds them all. Reads and takes no lock.
    pub(crate) fn refresh(&mut self) -> Result<()> {
        self.snapshot.ensure_current(&self.layout)
    }

    /// Every refusal [`ObjectWriteSession::check_write`] can return for `envelope`, decided without any write capability: an unsupported
    /// type, an envelope the repository format rejects, or an id already stored under different bytes. The decision half of a write,
    /// for a caller that must know what the store would refuse (`bundle import`'s and `bundle preview`'s one decision, 0.58.0 B′b).
    /// It refreshes the snapshot's own index tail (a read), appends nothing, and takes no lock; a caller that needs the answer to hold
    /// for a later write holds the lock itself.
    pub(crate) fn check_write(&mut self, envelope: &ObjectEnvelope) -> Result<()> {
        if envelope.object_type == ObjectType::RefUpdate {
            return Err(PrikkError::UnsupportedObjectType(
                "RefUpdate is stored inline in ref logs for v1".to_string(),
            ));
        }
        self.layout.validate_format()?;
        crate::format::validate_object_envelope(self.layout.format(), envelope)?;
        self.snapshot.ensure_current(&self.layout)?;
        let existing = self.snapshot.lookup(envelope.object_id());
        decide_write_outcome(&self.layout, envelope.object_type, envelope, existing).map(|_| ())
    }
}

impl ObjectReader for ObjectReadSnapshot {
    fn repository_layout(&self) -> Option<&RepositoryLayout> {
        Some(&self.layout)
    }

    fn read_object(&self, id: ObjectId) -> Result<Option<ObjectEnvelope>> {
        let Some(entry) = self.snapshot.lookup(id) else {
            return Ok(None);
        };
        read_object_at_entry(&self.layout, entry, id)
    }

    fn has_object(&self, id: ObjectId, object_type: ObjectType) -> Result<bool> {
        Ok(matches!(self.snapshot.lookup(id), Some(entry) if entry.object_type == object_type))
    }
}

impl ObjectReadSnapshot {
    /// This snapshot's objects, read through **kept container descriptors** (0.60.0 S2): the same index, the same checks, the same errors, with each
    /// container opened once for the returned reader instead of once per range read. For one function that reads many objects and takes no lock
    /// (`show`): the reader borrows the snapshot, so it cannot outlive it, and it closes every descriptor when it is dropped -- keep it in the
    /// function that reads, never in a command's state, and never across a lock wait.
    #[must_use]
    pub fn with_kept_containers(&self) -> KeptContainerReader<'_> {
        KeptContainerReader {
            snapshot: self,
            kept: crate::foundation::fsutil::KeptRangeReader::new(),
        }
    }
}

/// [`ObjectReadSnapshot`]'s objects through kept container descriptors; see [`ObjectReadSnapshot::with_kept_containers`].
pub struct KeptContainerReader<'a> {
    snapshot: &'a ObjectReadSnapshot,
    kept: crate::foundation::fsutil::KeptRangeReader,
}

impl ObjectReader for KeptContainerReader<'_> {
    fn repository_layout(&self) -> Option<&RepositoryLayout> {
        Some(&self.snapshot.layout)
    }

    fn read_object(&self, id: ObjectId) -> Result<Option<ObjectEnvelope>> {
        let Some(entry) = self.snapshot.snapshot.lookup(id) else {
            return Ok(None);
        };
        read_object_at_entry_with(&self.snapshot.layout, entry, id, Some(&self.kept))
    }

    fn has_object(&self, id: ObjectId, object_type: ObjectType) -> Result<bool> {
        self.snapshot.has_object(id, object_type)
    }
}

/// Read-write object access for one writing operation's lifetime (RFC 111 §6.1). Holds the same kind
/// of in-memory index snapshot `ObjectReadSnapshot` does, but every write decision first calls
/// `IndexSnapshot::ensure_current` (see its own doc), and every successful write calls it again
/// afterward instead of computing what changed itself (Stage 1 review v1, B1) -- `ensure_current`'s
/// own tail-decode is the only thing ever allowed to grow `entries`/`known_length`, whether what it
/// finds is this session's own write, a concurrent one, or both.
pub struct ObjectWriteSession {
    layout: RepositoryLayout,
    snapshot: IndexSnapshot,
    /// 0.71.0 Series 3b: the records the current chunk has placed in their containers and **not yet named in the index** (see [`PendingChunk`]). Empty except between a batched write and its flush.
    pending: PendingChunk,
    /// 0.71.0 Series 3 fix round §1: a chunk's wait, or its index append, **failed**. That chunk is never named and never flushed again (a second `fsync` after a reported failure returns 0 on Linux for
    /// pages that never reached the disk), and no batched write follows it.
    chunk_failed: bool,
}

/// A chunk ends at 4 MiB of records **or** 4,000 objects, whichever comes first (0.71.0 Series 3b): the waits grow with the bytes, and no run of large objects is one long chunk.
const CHUNK_BYTES: u64 = 4 * 1024 * 1024;
const CHUNK_OBJECTS: usize = 4_000;

#[cfg(test)]
thread_local! {
    /// A test's smaller chunk (objects), so a chunk ends inside an import of a few objects.
    static CHUNK_OBJECTS_FOR_TEST: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// What an import left, for the §1 controls: `(records placed in the containers, entries the index names, whether every entry names a different record)`.
#[cfg(test)]
pub(crate) fn placed_and_named_for_test(layout: &RepositoryLayout) -> Result<(usize, usize, bool)> {
    let mut placed = 0;
    for object_type in crate::foundation::layout::persisted_object_types() {
        let path =
            layout.container_slot_path(object_type, crate::foundation::layout::ContainerSlot::A);
        if let Ok(bytes) = std::fs::read(path) {
            placed += crate::foundation::container::decode_container_records(object_type, &bytes)?
                .records
                .len();
        }
    }
    let entries = index::replay_index(layout)?.entries;
    let named: std::collections::BTreeSet<_> = entries
        .iter()
        .map(|entry| (entry.object_type, entry.offset))
        .collect();
    Ok((placed, entries.len(), named.len() == entries.len()))
}

/// The objects at which a chunk ends.
fn chunk_objects() -> usize {
    #[cfg(test)]
    if let Some(objects) = CHUNK_OBJECTS_FOR_TEST.with(std::cell::Cell::get) {
        return objects;
    }
    CHUNK_OBJECTS
}

/// A test's chunk size, for this thread, until the guard is dropped.
#[cfg(test)]
pub(crate) fn chunk_objects_for_test(objects: usize) -> impl Drop {
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            CHUNK_OBJECTS_FOR_TEST.with(|cell| cell.set(None));
        }
    }
    CHUNK_OBJECTS_FOR_TEST.with(|cell| cell.set(Some(objects)));
    Restore
}

/// 0.71.0 Series 3b: one chunk of an import's writes. **Records first** (appended to their containers, in order, with no wait), **then one wait on each container touched, then the chunk's index
/// entries in one write and one wait on the index** (`ObjectWriteSession::flush_batch`). Until the flush the session answers from this map as well as from the index, so a later object of
/// the chunk is decided and read exactly as it was when each object was named at once.
#[derive(Default)]
struct PendingChunk {
    entries: Vec<IndexEntry>,
    by_id: HashMap<ObjectId, IndexEntry>,
    touched: std::collections::BTreeSet<ObjectType>,
    bytes: u64,
}

impl ObjectWriteSession {
    /// Open a read-write session over `layout`'s object index, decoding it exactly once.
    pub fn open(layout: &RepositoryLayout) -> Result<Self> {
        Ok(Self {
            layout: layout.clone(),
            snapshot: IndexSnapshot::open(layout)?,
            pending: PendingChunk::default(),
            chunk_failed: false,
        })
    }

    /// Bring the session's snapshot up to the object index as it is now (the refresh every write makes first). 0.59.0 RS2b: for a caller that
    /// read a pointer after the session opened and found the RefState it names missing. Reads and takes no lock.
    pub(crate) fn refresh(&mut self) -> Result<()> {
        self.snapshot.ensure_current(&self.layout)
    }

    /// Return true if an object with this id and type is indexed, refreshing the snapshot first if
    /// something else has grown the index since it was last known-current.
    pub fn contains_object(&mut self, object_type: ObjectType, id: ObjectId) -> Result<bool> {
        if object_type == ObjectType::RefUpdate {
            return Ok(false);
        }
        self.snapshot.ensure_current(&self.layout)?;
        Ok(matches!(self.lookup(id), Some(entry) if entry.object_type == object_type))
    }

    /// Where the session finds `id`: the chunk in progress first (its record is placed and not yet named in the index), then the index.
    fn lookup(&self, id: ObjectId) -> Option<&IndexEntry> {
        self.pending
            .by_id
            .get(&id)
            .or_else(|| self.snapshot.lookup(id))
    }

    /// The refusal of every single-object write while a chunk is open: its records are placed and not named, and a single write would name its own record in front of them.
    fn refuse_while_a_chunk_is_open(&self) -> Result<()> {
        if self.pending.entries.is_empty() {
            return Ok(());
        }
        Err(PrikkError::Integrity(
            "an object write was made while a batch of placed records was not yet flushed (an internal error: the import must flush before it writes one object at a time)"
                .to_string(),
        ))
    }
}

impl ObjectReader for ObjectWriteSession {
    fn repository_layout(&self) -> Option<&RepositoryLayout> {
        Some(&self.layout)
    }

    fn read_object(&self, id: ObjectId) -> Result<Option<ObjectEnvelope>> {
        let Some(entry) = self.lookup(id) else {
            return Ok(None);
        };
        read_object_at_entry(&self.layout, entry, id)
    }

    /// Answers from the same snapshot `read_object` reads, without refreshing it -- a session's own
    /// writes are already in it (`write_object` refreshes after every append).
    fn has_object(&self, id: ObjectId, object_type: ObjectType) -> Result<bool> {
        Ok(matches!(self.lookup(id), Some(entry) if entry.object_type == object_type))
    }
}

impl ObjectWriteSession {
    /// Every refusal [`ObjectWriter::write_object`] can return for `envelope`, decided without writing
    /// anything: an unsupported type, an envelope the repository format rejects, or an id already
    /// stored under different envelope bytes.
    ///
    /// **One decision, two callers.** `write_object` makes this exact decision and then appends; a
    /// caller that must refuse before its first write — `import_bundle`, whose refusal must leave the
    /// repository as it found it — runs it over every object first. Only an I/O failure, or a lock
    /// held by a concurrent writer, can then stop a write this approved.
    pub(crate) fn check_write(&mut self, envelope: &ObjectEnvelope) -> Result<()> {
        self.decide_write(envelope).map(|_| ())
    }

    fn decide_write(&mut self, envelope: &ObjectEnvelope) -> Result<WriteDecision> {
        if envelope.object_type == ObjectType::RefUpdate {
            return Err(PrikkError::UnsupportedObjectType(
                "RefUpdate is stored inline in ref logs for v1".to_string(),
            ));
        }
        self.layout.validate_format()?;
        crate::format::validate_object_envelope(self.layout.format(), envelope)?;
        self.snapshot.ensure_current(&self.layout)?;
        let existing = self.lookup(envelope.object_id());
        decide_write_outcome(&self.layout, envelope.object_type, envelope, existing)
    }
}

impl ObjectWriteSession {
    /// As [`ObjectWriter::write_object`], but appends under a `LockableContainer::ObjectStore`
    /// lock `guard` already holds, rather than acquiring it itself for this one append -- RFC 155
    /// Part I-A2's own fix (see [`append_object_under_held_lock`]'s own doc for why the ordinary
    /// path cannot be reused by a caller that holds this lock continuously). Everything else
    /// about the write -- the lock-free decision first, the re-check under the lock, refreshing
    /// this session's own snapshot afterward -- is identical to `write_object`; only which
    /// primitive performs the append differs.
    pub(crate) fn write_object_under_held_lock(
        &mut self,
        envelope: &ObjectEnvelope,
        guard: &ContainerLockGuard,
    ) -> Result<ObjectId> {
        self.write_object_under_held_lock_with_known_body(envelope, guard, None)
    }

    /// As [`Self::write_object_under_held_lock`], but with an optional known-raw-encoding hint
    /// (`known_body`) -- 0.55.0 step 3 Part 3b-ii, for a caller that already holds bytes it can
    /// prove equal `envelope`'s own canonical encoding (`bundle import`'s pass 2, for the already
    /// digest-verified bundle frame it just re-read). `decide_write` -- the one decision every
    /// "refused import writes nothing" guarantee in this codebase rests on -- still runs exactly
    /// as it always does; only the final serialization step, deeper in
    /// `append_object_under_held_lock_with_known_body`, may skip re-encoding, and only for the
    /// `New` outcome. `None` here is exactly [`Self::write_object_under_held_lock`]'s own body, so
    /// every existing caller of that method is unaffected by this one's existence.
    pub(crate) fn write_object_under_held_lock_with_known_body(
        &mut self,
        envelope: &ObjectEnvelope,
        guard: &ContainerLockGuard,
        known_body: Option<&[u8]>,
    ) -> Result<ObjectId> {
        self.refuse_while_a_chunk_is_open()?;
        match self.decide_write(envelope)? {
            WriteDecision::AlreadyPresent(id) => Ok(id),
            WriteDecision::New | WriteDecision::Merge(_) => {
                #[cfg(test)]
                if let Some(change) = BEFORE_OBJECT_STORE_LOCK.with(|slot| slot.borrow_mut().take())
                {
                    change();
                }
                let layout = &self.layout;
                let snapshot = &mut self.snapshot;
                let object_id = append_object_under_held_lock_with_known_body(
                    layout,
                    guard,
                    envelope.object_type,
                    || {
                        snapshot.ensure_current_locked(layout)?;
                        let existing = snapshot.lookup(envelope.object_id()).copied();
                        locked_write(layout, envelope, existing.as_ref())
                    },
                    known_body,
                )?;
                self.snapshot.ensure_current(&self.layout)?;
                Ok(object_id)
            }
        }
    }
}

impl ObjectWriteSession {
    /// 0.71.0 Series 3b: [`Self::write_object_under_held_lock_with_known_body`] for an import that writes many objects under one hold of the object-store lock: the decision is the same
    /// (and is made against the chunk in progress as well as the index), and the record is **placed in its container with no wait**; the index entry waits for the flush.
    /// A chunk is flushed here when it reaches [`CHUNK_BYTES`] or [`CHUNK_OBJECTS`]; **the caller flushes the last one ([`Self::flush_batch`]) before it does anything else that depends on
    /// its objects** (author keys, a pointer, a publication, the report).
    pub(crate) fn write_object_batched(
        &mut self,
        envelope: &ObjectEnvelope,
        guard: &ContainerLockGuard,
        known_body: Option<&[u8]>,
    ) -> Result<ObjectId> {
        Self::require_object_store_lock(guard)?;
        self.refuse_after_a_failed_chunk()?;
        if let WriteDecision::AlreadyPresent(id) = self.decide_write(envelope)? {
            return Ok(id);
        }
        // Decided again under the hold, against the index as it is now and the chunk placed so far (as every held-lock write does).
        self.snapshot.ensure_current_locked(&self.layout)?;
        let existing = self.lookup(envelope.object_id()).copied();
        let appended = match locked_write(&self.layout, envelope, existing.as_ref())? {
            LockedWrite::AlreadyPresent(id) => return Ok(id),
            LockedWrite::Append(appended) => appended,
        };
        let body_override = match &appended {
            std::borrow::Cow::Borrowed(_) => known_body,
            std::borrow::Cow::Owned(_) => None,
        };
        let entry = index::place_object_record(
            &self.layout,
            envelope.object_type,
            &appended,
            body_override,
        )?;
        let object_id = entry.object_id;
        self.pending.bytes = self.pending.bytes.saturating_add(entry.length);
        self.pending.touched.insert(entry.object_type);
        self.pending.by_id.insert(object_id, entry);
        self.pending.entries.push(entry);
        if self.pending.bytes >= CHUNK_BYTES || self.pending.entries.len() >= chunk_objects() {
            self.flush_batch(guard)?;
        }
        Ok(object_id)
    }

    /// 0.71.0 Series 3b: end the chunk in progress. **One wait on each container it placed a record in, then its index entries in one write, then one wait on the index.** Nothing is named before
    /// its record is durable, and nothing the caller does after this returns can be on the disk before the index entries are. A flush of an empty chunk does nothing.
    pub(crate) fn flush_batch(&mut self, guard: &ContainerLockGuard) -> Result<()> {
        Self::require_object_store_lock(guard)?;
        if self.pending.entries.is_empty() {
            return Ok(());
        }
        // The chunk leaves the session **before** its first wait: whatever happens next, it is never flushed a second time, and what the caller's flush-on-error finds is an empty chunk.
        let chunk = std::mem::take(&mut self.pending);
        let named = index::make_placed_records_durable(&self.layout, &chunk.touched)
            .and_then(|()| index::append_index_entries(&self.layout, &chunk.entries));
        if let Err(error) = named {
            self.chunk_failed = true;
            return Err(error);
        }
        self.snapshot.ensure_current(&self.layout)
    }

    /// After a chunk whose wait or index append failed, no batched write is made: its records are on the disk or not, and the index must not come to name what a later wait cannot vouch for.
    fn refuse_after_a_failed_chunk(&self) -> Result<()> {
        if !self.chunk_failed {
            return Ok(());
        }
        Err(PrikkError::Integrity(
            "an earlier batch of this import could not be made durable; nothing more is written by this run (run the import again: it completes what the index does not yet name)"
                .to_string(),
        ))
    }

    fn require_object_store_lock(guard: &ContainerLockGuard) -> Result<()> {
        if guard.holds(LockableContainer::ObjectStore) {
            return Ok(());
        }
        Err(PrikkError::lock_conflict(
            "a batched object write was made without the object-store lock actually held -- refusing rather than appending unsynchronized"
                .to_string(),
        ))
    }
}

impl ObjectWriter for ObjectWriteSession {
    fn write_object(&mut self, envelope: &ObjectEnvelope) -> Result<ObjectId> {
        self.refuse_while_a_chunk_is_open()?;
        // Every refusal first, outside the lock (the same decision `check_write` makes)...
        match self.decide_write(envelope)? {
            WriteDecision::AlreadyPresent(id) => Ok(id),
            WriteDecision::New | WriteDecision::Merge(_) => {
                // ...then decided again under the lock, against the index as it is now (RFC 156
                // Stage 2b): a concurrent writer may have stored this id since.
                #[cfg(test)]
                if let Some(change) = BEFORE_OBJECT_STORE_LOCK.with(|slot| slot.borrow_mut().take())
                {
                    change();
                }
                let layout = &self.layout;
                let snapshot = &mut self.snapshot;
                let object_id = append_object_under_lock(layout, envelope.object_type, || {
                    snapshot.ensure_current_locked(layout)?;
                    let existing = snapshot.lookup(envelope.object_id()).copied();
                    locked_write(layout, envelope, existing.as_ref())
                })?;
                // Do not trust the append's own return value for what changed (RFC 111 Stage 1
                // review v1, B1): re-derive by re-checking freshness through the same primitive
                // every other read decision uses. `ensure_current`'s tail-decode is frame-aligned
                // by construction and correctly picks up this write, a concurrent writer's, or
                // both -- a stat taken immediately after only this call's own append cannot tell
                // those apart.
                self.snapshot.ensure_current(&self.layout)?;
                Ok(object_id)
            }
        }
    }
}

// DC-97 correction of the comment this replaced: the Linux/macOS-only reasoning was true when
// written (DC-71/DC-81, before DC-87 made Windows a mutating platform) and nobody revisited it once
// Windows mutation shipped -- found only by DC-97's own G5 investigation, back when this module's
// now-deleted `tests::immutable` still made the claimed Windows evidence for G5. `publish_immutable`
// and its tests are gone entirely as of DC-98 (G5 retired, zero production callers). What remains
// here is gated the same way regardless: `RepositoryLayout::init` and real repository mutation are
// not Linux/macOS-only, so what is still unix-only inside this module (failpoints, symlinks, FIFOs)
// is gated per-test/per-file instead of by one blanket gate.
#[cfg(test)]
impl ObjectWriteSession {
    /// The session's own current view of the object index's byte extent -- exposed only so tests can
    /// assert it lands on the true file length rather than a value this type accumulated itself (RFC
    /// 111 §6.1 addendum §3.3, the load-bearing assertion the design review named explicitly).
    pub(crate) fn known_index_length_for_test(&self) -> u64 {
        self.snapshot.known_length()
    }

    /// The session's own current view of how many index entries it holds -- exposed only for tests.
    pub(crate) fn entry_count_for_test(&self) -> usize {
        self.snapshot.entry_count()
    }
}

#[cfg(all(
    test,
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
mod tests;

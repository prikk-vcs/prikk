//! Object store and layout tests.

mod c1_id_position_map;
mod d1_lookup_memo;
// 0.58.0 S4: the kept object index is Linux and macOS only (its identity is `(device, inode)`), and so are its tests.
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod index_session;

// DC-98 Stage 1: `mod immutable;` and `mod races;` (G5's own conformance and race tests) removed
// along with `DurabilityContract::publish_immutable` -- zero production callers, and G5 retired as
// a guarantee. DC-97 had deferred splitting `races.rs`'s helper rather than deciding it under time
// pressure; the answer turned out to be that the file goes away entirely, resolving that question
// by deletion.

use prikk_object::{ObjectEnvelope, ObjectType};

use crate::{
    FileObjectStore, MemoryObjectStore, ObjectReadSnapshot, ObjectReader, ObjectWriteSession,
    ObjectWriter, RepositoryLayout,
};

use crate::test_gates::test_support::{dummy_signature, unique_temp_dir};

#[test]
fn memory_store_roundtrips_object() {
    let mut store = MemoryObjectStore::new();
    let envelope = ObjectEnvelope::unsigned(ObjectType::Blob, 1, b"payload".to_vec());
    let id = store.write_object(&envelope);
    assert!(id.is_ok());
    if let Ok(id) = id {
        let read = store.read_object(id);
        assert_eq!(read, Ok(Some(envelope)));
    }
}

#[test]
fn repository_init_creates_required_directories() {
    let root = unique_temp_dir("layout");
    let layout = RepositoryLayout::init(root.clone());
    assert!(layout.is_ok());
    if let Ok(layout) = layout {
        for dir in layout.required_directories() {
            assert!(dir.is_dir(), "missing directory: {}", dir.display());
        }
        assert!(layout.default_queue_wal_path().parent().is_some());
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn file_store_roundtrips_signed_object() {
    let root = unique_temp_dir("filestore");
    let layout = RepositoryLayout::init(root.clone());
    assert!(layout.is_ok());
    if let Ok(layout) = layout {
        let mut envelope = ObjectEnvelope::unsigned(ObjectType::Blob, 1, b"payload".to_vec());
        assert!(envelope.add_signature(dummy_signature()).is_ok());
        let mut store = FileObjectStore::new(layout);
        let id = store.write_object(&envelope);
        assert!(id.is_ok());
        if let Ok(id) = id {
            let read = store.read_object(id);
            assert_eq!(read, Ok(Some(envelope)));
        }
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn object_reads_and_writes_remain_on_retained_repository_root() -> prikk_error::Result<()> {
    let root = unique_temp_dir("object-root-replacement");
    let layout = RepositoryLayout::init(root.clone())?;
    let mut first = ObjectEnvelope::unsigned(ObjectType::Blob, 1, b"first".to_vec());
    first.add_signature(dummy_signature())?;
    let mut store = FileObjectStore::new(layout.clone());
    let first_id = store.write_object(&first)?;
    let displaced = root.join(".prikk-displaced");
    std::fs::rename(layout.prikk_dir(), &displaced)?;
    std::fs::create_dir(root.join(".prikk"))?;
    std::fs::write(root.join(".prikk/FORMAT"), b"replacement")?;

    assert!(layout.validate_format().is_ok());
    assert_eq!(store.read_object(first_id)?, Some(first));
    let mut second = ObjectEnvelope::unsigned(ObjectType::Blob, 1, b"second".to_vec());
    second.add_signature(dummy_signature())?;
    let second_id = store.write_object(&second)?;
    assert!(store.read_object(second_id)?.is_some());
    assert_eq!(std::fs::read(root.join(".prikk/FORMAT"))?, b"replacement");

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

// --- RFC 111 §6.1: ObjectReadSnapshot / ObjectWriteSession -------------------------------------

#[test]
fn read_snapshot_roundtrips_an_object_written_before_it_was_opened() -> prikk_error::Result<()> {
    let root = unique_temp_dir("read-snapshot-roundtrip");
    let layout = RepositoryLayout::init(root.clone())?;
    let mut envelope = ObjectEnvelope::unsigned(ObjectType::Blob, 1, b"before".to_vec());
    envelope.add_signature(dummy_signature())?;
    let mut store = FileObjectStore::new(layout.clone());
    let id = store.write_object(&envelope)?;

    let snapshot = ObjectReadSnapshot::open(&layout)?;
    assert_eq!(snapshot.read_object(id)?, Some(envelope.clone()));
    assert!(snapshot.contains_object(ObjectType::Blob, id));
    assert_eq!(snapshot.read_typed(id, ObjectType::Blob)?, Some(envelope));

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

#[test]
fn read_snapshot_does_not_see_an_object_written_after_it_was_opened() -> prikk_error::Result<()> {
    let root = unique_temp_dir("read-snapshot-staleness");
    let layout = RepositoryLayout::init(root.clone())?;
    let snapshot = ObjectReadSnapshot::open(&layout)?;

    let mut envelope = ObjectEnvelope::unsigned(ObjectType::Blob, 1, b"after".to_vec());
    envelope.add_signature(dummy_signature())?;
    let mut store = FileObjectStore::new(layout.clone());
    let id = store.write_object(&envelope)?;

    // RFC 111 Q3/Q4: a reader's staleness under-reports, it never returns wrong content -- the
    // snapshot taken before this write simply does not know about it.
    assert_eq!(snapshot.read_object(id)?, None);
    assert!(!snapshot.contains_object(ObjectType::Blob, id));

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

#[test]
fn write_session_rewriting_the_same_object_is_a_no_op() -> prikk_error::Result<()> {
    let root = unique_temp_dir("write-session-idempotent");
    let layout = RepositoryLayout::init(root.clone())?;
    let mut envelope = ObjectEnvelope::unsigned(ObjectType::Blob, 1, b"stable".to_vec());
    envelope.add_signature(dummy_signature())?;

    let mut session = ObjectWriteSession::open(&layout)?;
    let first_id = session.write_object(&envelope)?;
    let length_after_first = session.known_index_length_for_test();
    let count_after_first = session.entry_count_for_test();

    let second_id = session.write_object(&envelope)?;
    assert_eq!(first_id, second_id);
    assert_eq!(
        session.known_index_length_for_test(),
        length_after_first,
        "a same-id-same-bytes rewrite must not grow the index"
    );
    assert_eq!(session.entry_count_for_test(), count_after_first);

    let on_disk_length = std::fs::metadata(layout.container_index_path())?.len();
    assert_eq!(session.known_index_length_for_test(), on_disk_length);

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// **Control (RFC 102, the append-length round, site C) -- a session's own write reads only the index bytes it appended.** A session
/// opens on a repository that already holds sixty objects, then writes forty more; the anchored reader's tally for the object index shows
/// **exactly the bytes those forty writes appended** read back (the tail since the snapshot, not the whole index). A positive control
/// reads the whole index and sees the tally move by the whole file.
/// **Perturb:** make `replay_index_tail_verified` read the whole file (`read_file_if_exists`) and decode from `start_offset`, as it
/// did before this round: the tally is the whole index forty times over and the equality goes red.
#[test]
fn a_write_sessions_own_write_reads_only_the_index_bytes_it_appended() -> prikk_error::Result<()> {
    let root = unique_temp_dir("write-session-tail-read");
    let layout = RepositoryLayout::init(root.clone())?;
    let relative = layout.repository_relative(&layout.container_index_path())?;
    let write = |session: &mut ObjectWriteSession, index: usize| -> prikk_error::Result<()> {
        let mut envelope = ObjectEnvelope::unsigned(
            ObjectType::Blob,
            1,
            format!("session-blob-{index}").into_bytes(),
        );
        envelope.add_signature(dummy_signature())?;
        session.write_object(&envelope)?;
        Ok(())
    };
    {
        let mut first = ObjectWriteSession::open(&layout)?;
        for index in 0..60 {
            write(&mut first, index)?;
        }
    }
    let mut session = ObjectWriteSession::open(&layout)?;
    let before = std::fs::metadata(layout.container_index_path())?.len();
    crate::foundation::fsutil::read_tally::reset();
    for index in 60..100 {
        write(&mut session, index)?;
    }
    let after = std::fs::metadata(layout.container_index_path())?.len();
    assert!(after > before, "the forty writes grew the index");
    assert_eq!(
        crate::foundation::fsutil::read_tally::bytes_read(&relative),
        after - before,
        "a session reads back exactly what its own writes appended, not the index"
    );
    crate::foundation::fsutil::read_tally::reset();
    // A ranged read of every byte: the whole-read guard forbids a whole read of the index outside a declared scope.
    crate::foundation::fsutil::read_file_range_if_exists(
        layout.repository_mutation_root(),
        &relative,
        0,
        usize::MAX,
    )?;
    assert_eq!(
        crate::foundation::fsutil::read_tally::bytes_read(&relative),
        after,
        "fixture sanity: the tally sees a whole read of the index"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

#[test]
fn write_session_rejects_a_same_id_rewrite_with_different_bytes() -> prikk_error::Result<()> {
    let root = unique_temp_dir("write-session-conflict");
    // Format 6's rule: one record per id (RFC 156 §5b). Format 7 merges instead.
    let layout = crate::test_gates::test_support::init_format_6_repository(root.clone())?;
    let mut first = ObjectEnvelope::unsigned(ObjectType::Blob, 1, b"conflict".to_vec());
    first.add_signature(dummy_signature())?;

    let mut session = ObjectWriteSession::open(&layout)?;
    session.write_object(&first)?;

    let mut second = first.clone();
    second.signatures.clear();
    let mut signature = dummy_signature();
    if let Some(byte) = signature.signature_bytes.get_mut(0) {
        *byte ^= 0x01;
    }
    second.add_signature(signature)?;
    assert_eq!(second.object_id(), first.object_id());

    let mut file_store = FileObjectStore::new(layout.clone());
    let Err(file_store_error) = file_store.write_object(&second) else {
        panic!("expected FileObjectStore to reject a same-id-different-bytes rewrite");
    };
    let Err(session_error) = session.write_object(&second) else {
        panic!("expected ObjectWriteSession to reject a same-id-different-bytes rewrite");
    };
    assert_eq!(
        session_error.to_string(),
        file_store_error.to_string(),
        "the session must report the same conflict FileObjectStore does"
    );

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

#[test]
fn write_session_appending_a_new_object_updates_the_snapshot() -> prikk_error::Result<()> {
    let root = unique_temp_dir("write-session-new-object");
    let layout = RepositoryLayout::init(root.clone())?;
    let mut envelope = ObjectEnvelope::unsigned(ObjectType::Blob, 1, b"new".to_vec());
    envelope.add_signature(dummy_signature())?;

    let mut session = ObjectWriteSession::open(&layout)?;
    assert_eq!(session.entry_count_for_test(), 0);
    let id = session.write_object(&envelope)?;
    assert_eq!(session.entry_count_for_test(), 1);
    assert_eq!(
        session.known_index_length_for_test(),
        std::fs::metadata(layout.container_index_path())?.len()
    );
    assert_eq!(session.read_object(id)?, Some(envelope));

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// RFC 111 §6.1 addendum, C1's own scenario made executable: a writer *not* routed through the
/// session (exactly `refs/publication.rs`'s current shape) writes while a session is open. The
/// session's next write decision -- for a *different* object -- must see the nested write's entry via
/// `ensure_current`'s tail-decode, not duplicate it, and its own view of the index extent must land on
/// the true current file length, not a value it accumulated itself.
#[test]
fn write_session_catches_up_after_a_nested_unmediated_writer() -> prikk_error::Result<()> {
    let root = unique_temp_dir("write-session-nested-writer");
    let layout = RepositoryLayout::init(root.clone())?;

    let mut session = ObjectWriteSession::open(&layout)?;
    let mut own = ObjectEnvelope::unsigned(ObjectType::Blob, 1, b"session-own".to_vec());
    own.add_signature(dummy_signature())?;
    session.write_object(&own)?;

    // A separate, unmediated writer -- exactly `refs/publication.rs`'s current shape -- appends while
    // the session above is open and does not know about it.
    let mut nested = ObjectEnvelope::unsigned(ObjectType::Blob, 1, b"nested-writer".to_vec());
    nested.add_signature(dummy_signature())?;
    let mut nested_store = FileObjectStore::new(layout.clone());
    let nested_id = nested_store.write_object(&nested)?;

    // The session's next decision, for yet another new object, must first catch up.
    let mut third = ObjectEnvelope::unsigned(ObjectType::Blob, 1, b"session-third".to_vec());
    third.add_signature(dummy_signature())?;
    session.write_object(&third)?;

    assert_eq!(
        session.entry_count_for_test(),
        3,
        "the session must see the nested writer's entry, not just its own two"
    );
    assert!(
        session.read_object(nested_id)?.is_some(),
        "the session must be able to read the object it never wrote itself"
    );
    let on_disk_length = std::fs::metadata(layout.container_index_path())?.len();
    assert_eq!(
        session.known_index_length_for_test(),
        on_disk_length,
        "known_length must land on the true current extent, not the session's own running total"
    );

    // Ground truth: exactly one index entry per object id, never a duplicate from the session
    // re-appending something it thought was missing.
    let fresh = ObjectReadSnapshot::open(&layout)?;
    assert_eq!(fresh.read_object(nested_id)?, Some(nested));

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// RFC 102: **every writer to the object store must go through a function that holds the lock**, and
/// there are two such functions — `append_object_under_lock` for appends and
/// `doctor::repair_object_index` for the rebuild.
///
/// The lock is correct only if nothing bypasses it, and that is a property of the *call graph*, not
/// of any one function — no assertion inside either can observe it. So this reads the source: in
/// production code, each guarded name may appear only where it is defined, where it is imported, and
/// inside its own locked caller.
///
/// **`repair_index_from_containers` joined this guard after the fact, and that is the point.** The
/// repair verb shipped taking no lock at all: a lock was added for every writer, and then a new
/// writer was written that did not take it. Forty concurrent `doctor --repair-index` runs beside
/// forty `tag create` runs left `verify` failing in four rounds of six. A guard that already covered
/// the repair path would have caught that without anyone having to think of it.
#[test]
fn every_object_store_writer_goes_through_a_locked_caller() {
    let crate_src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut offenders = Vec::new();
    // RFC 162 rule 1: `repair_index_from_containers` now has several legitimate locked callers
    // (`doctor.rs`'s own repair verb, plus `object_store.rs`'s writer-rebuild and reader-rebuild
    // paths) -- one flag per `GUARDED[i].locked_calls[j]`, so every expected call site is checked
    // individually rather than only a total count.
    let mut locked_call_seen: Vec<Vec<bool>> = GUARDED
        .iter()
        .map(|guarded| vec![false; guarded.locked_calls.len()])
        .collect();

    let mut files_scanned = 0_usize;
    let mut stack = vec![crate_src.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(read_dir) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read_dir.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            // Test code legitimately drives the raw append -- `foundation/index/tests.rs` exists to
            // exercise the write protocol itself, below the lock.
            if crate::test_gates::source_classification::is_test_source(
                path.strip_prefix(&crate_src).unwrap_or(&path),
            ) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            files_scanned += 1;
            let relative = path.strip_prefix(&crate_src).unwrap_or(&path).to_path_buf();
            for (number, line) in text.lines().enumerate() {
                for (guarded_index, guarded) in GUARDED.iter().enumerate() {
                    if !line.contains(guarded.name) {
                        continue;
                    }
                    let is_definition = line.contains(guarded.definition);
                    let is_import = line.trim_start().starts_with("self,")
                        || line.contains("use crate::foundation::index");
                    let is_comment =
                        line.trim_start().starts_with("//") || line.trim_start().starts_with("///");
                    // Exact match on the trimmed line, not `contains`: a shallower-indented expected
                    // call text (e.g. 8 spaces) is otherwise a substring of a deeper-indented
                    // occurrence of the very same statement (e.g. 12 spaces inside an `if`), which
                    // would satisfy the wrong list entry and leave the real one looking unseen.
                    let matched_locked_call =
                        guarded
                            .locked_calls
                            .iter()
                            .position(|(caller_file, locked_call)| {
                                relative == std::path::Path::new(caller_file)
                                    && line.trim() == *locked_call
                            });
                    if let Some(call_index) = matched_locked_call {
                        if let Some(seen) = locked_call_seen
                            .get_mut(guarded_index)
                            .and_then(|seen| seen.get_mut(call_index))
                        {
                            *seen = true;
                        }
                        continue;
                    }
                    if is_definition || is_import || is_comment {
                        continue;
                    }
                    offenders.push(format!(
                        "{}:{}: {}",
                        relative.display(),
                        number + 1,
                        line.trim()
                    ));
                }
            }
        }
    }

    // Two guards against a vacuous pass: the walk must have read a realistic number of production
    // files, and the wrapper's own call must have been seen. A scan that silently read nothing
    // would otherwise report "no offenders" and look exactly like success.
    assert!(
        files_scanned > 100,
        "expected to scan the whole production tree; scanned only {files_scanned} files"
    );
    for (guarded, seen) in GUARDED.iter().zip(&locked_call_seen) {
        for (call_index, was_seen) in seen.iter().enumerate() {
            assert!(
                *was_seen,
                "{}'s expected locked call {:?} was never seen -- a lower count means the scan is \
                 not reading what it thinks it is",
                guarded.name,
                guarded.locked_calls.get(call_index)
            );
        }
    }
    assert!(
        offenders.is_empty(),
        "these production sites reach the object store without its lock: {offenders:#?}"
    );
}

/// One function that may only be reached from a caller holding the object-store lock.
struct GuardedFunction {
    name: &'static str,
    definition: &'static str,
    /// Every `(caller_file, locked_call)` pair this function is legitimately called from, each
    /// already holding the object-store lock (freshly acquired, or inherited from an enclosing
    /// `append_object_under_lock` hold -- RFC 162 rule 1 added the latter kind).
    locked_calls: &'static [(&'static str, &'static str)],
}

const GUARDED: &[GuardedFunction] = &[
    GuardedFunction {
        name: "append_object_to_container",
        definition: "pub(crate) fn append_object_to_container",
        // 0.55.0 step 3 Part 3b-ii added a second locked caller: `append_object_under_held_lock_
        // with_known_body`'s own call to `append_object_to_container_with_known_body` (the
        // substring match above catches both names) -- the exact same lock-held guarantee, over
        // the sibling entry point that can skip re-encoding a `New` object's own bytes.
        locked_calls: &[
            (
                "object_store.rs",
                "append_object_to_container(layout, object_type, envelope).map(|entry| entry.object_id)",
            ),
            (
                "object_store.rs",
                "append_object_to_container_with_known_body(layout, object_type, envelope, body_override)",
            ),
        ],
    },
    // 0.71.0 Series 3b: the three steps of a chunk are reached only from `ObjectWriteSession`'s batched write and its flush, each of which checks that the object-store lock is held.
    GuardedFunction {
        name: "place_object_record",
        definition: "pub(crate) fn place_object_record",
        locked_calls: &[("object_store.rs", "let entry = index::place_object_record(")],
    },
    GuardedFunction {
        name: "make_placed_records_durable",
        definition: "pub(crate) fn make_placed_records_durable",
        locked_calls: &[(
            "object_store.rs",
            "let named = index::make_placed_records_durable(&self.layout, &chunk.touched)",
        )],
    },
    GuardedFunction {
        name: "append_index_entries",
        definition: "pub(crate) fn append_index_entries",
        locked_calls: &[(
            "object_store.rs",
            ".and_then(|()| index::append_index_entries(&self.layout, &chunk.entries));",
        )],
    },
    GuardedFunction {
        name: "repair_index_from_containers",
        definition: "pub(crate) fn repair_index_from_containers",
        // RFC 162 rule 1: `object_store.rs` now has two locked callers (the writer's own pre-append
        // rebuild, and `ensure_current_locked`'s re-check under the lock) -- both match this one
        // trimmed line, whatever their own indentation, so one entry covers both.
        locked_calls: &[
            (
                "doctor.rs",
                "crate::foundation::index::repair_index_from_containers(layout, |lost| {",
            ),
            (
                "object_store.rs",
                "index::repair_index_from_containers(layout, |lost| {",
            ),
            // 0.58.0 S4: `ensure_current_locked`'s repair moved with `IndexSnapshot` to its own module; `repair_and_load` is reached
            // only with `already_locked` set (the writer's re-check under the lock).
            (
                "object_store/index_snapshot.rs",
                "index::repair_index_from_containers(layout, |lost| {",
            ),
        ],
    },
];

/// RFC 102 control 1, ruled 2026-09-12: two writers appending **different** objects to the object
/// store at the same time.
///
/// The rendezvous is in the test, immediately before `write_object`, and deliberately **not** inside
/// the exclusive region: the pre-fix version of this race was demonstrated with a barrier at the
/// `AppendWrite` failpoint (both threads read the same container length, both proceed, both record
/// the same offset), but that barrier cannot survive the fix — the second thread can no longer enter
/// the region, so waiting inside it deadlocks.
///
/// **It does not assert that a racer was refused.** It did, and that assertion flaked in the
/// architect's own gate run: `left: 0, right: 1`, both `Ok`. A fail-fast lock does not guarantee a
/// conflict — the loser can reach it after the winner has already released — so "exactly one
/// refused" was a claim about *timing*, not about the lock, and a control that depends on winning a
/// race is a control that fails for the wrong reason. What is asserted instead is what must hold
/// under every interleaving: **at most one conflict, at least one success, and no two index entries
/// sharing a location.**
///
/// The refusal itself is proved deterministically by
/// `an_append_meeting_a_held_object_store_lock_is_refused`, which holds the lock from the test and
/// cannot flake. That is the division of labour: the racing test guards the *invariant*, the held-lock
/// test guards the *behaviour*.
///
/// The offset assertion is still the one that caught the real defect — twelve concurrent
/// `prikk tag create` left two index entries claiming one offset and `prikk verify` failing, in two
/// runs of four.
#[test]
fn two_racing_object_appends_serialise_and_never_share_an_offset() -> prikk_error::Result<()> {
    use std::sync::{Arc, Barrier};

    let root = unique_temp_dir("object-store-race");
    let layout = RepositoryLayout::init(root.clone())?;
    let start = Arc::new(Barrier::new(2));

    let mut handles = Vec::new();
    for tag in [b"racer-one".as_slice(), b"racer-two".as_slice()] {
        let layout = layout.clone();
        let start = Arc::clone(&start);
        handles.push(std::thread::spawn(move || {
            let mut object = ObjectEnvelope::unsigned(ObjectType::Blob, 1, tag.to_vec());
            let signed = object.add_signature(dummy_signature());
            let mut store = FileObjectStore::new(layout);
            // Everything expensive is done; from here the two threads are as close together as this
            // process can put them.
            start.wait();
            signed.and_then(|()| store.write_object(&object))
        }));
    }

    let results: Vec<_> = handles
        .into_iter()
        .map(|handle| match handle.join() {
            Ok(result) => result,
            Err(_) => panic!("a racing writer thread panicked"),
        })
        .collect();

    let conflicts = results
        .iter()
        .filter(|result| matches!(result, Err(prikk_error::PrikkError::LockConflict { .. })))
        .count();
    let succeeded = results.iter().filter(|result| result.is_ok()).count();
    assert_eq!(
        conflicts + succeeded,
        2,
        "every outcome must be either a success or a lock conflict: {results:?}"
    );
    assert!(
        succeeded >= 1,
        "at least one racer must get through: {results:?}"
    );
    assert!(
        conflicts <= 1,
        "at most one racer may be refused -- two would mean nobody made progress: {results:?}"
    );

    // The correctness property: whatever the index holds, no two entries may claim one location.
    let index_bytes = std::fs::read(layout.container_index_path())?;
    let replay = crate::foundation::index::decode_index_records(&index_bytes, 0)?;
    assert!(
        !replay.entries.is_empty(),
        "the index must hold the winner's entry -- an empty index would pass the loop below vacuously"
    );
    let mut seen = std::collections::BTreeSet::new();
    for entry in replay.entries {
        assert!(
            seen.insert((entry.object_type, entry.offset)),
            "two index entries claim (type {:?}, offset {}) -- the defect this lock exists to \
             prevent",
            entry.object_type,
            entry.offset
        );
    }

    // And the winner's object is readable back through the ordinary path.
    let store = ObjectReadSnapshot::open(&layout)?;
    for result in results.into_iter().flatten() {
        assert!(
            store.read_object(result)?.is_some(),
            "winner must be readable"
        );
    }

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// RFC 102 repair control 2: a crash during `--repair-index` leaves one whole index, never a mix.
///
/// The repair installs through `write_file_atomically` — write a temporary, fsync, rename, sync the
/// parent — so the two interesting interruption points are *before* the rename (the old index must
/// survive intact) and *at* it. Driven through the same `MutableFileSync`/`MutableRename` failpoints
/// `fsutil::tests` already uses for this primitive, rather than a new harness.
///
/// The assertion is deliberately about **bytes**, not about a report: a repair that half-wrote the
/// index would still return a plausible-looking `IndexRepairReport`.
#[test]
fn a_crash_during_index_repair_leaves_the_previous_index_intact() -> prikk_error::Result<()> {
    use crate::foundation::fsutil::{TestFailPoint, fail_once_for_test};

    for point in [TestFailPoint::MutableFileSync, TestFailPoint::MutableRename] {
        let root = unique_temp_dir("index-repair-crash");
        let layout = RepositoryLayout::init(root.clone())?;
        let mut store = FileObjectStore::new(layout.clone());
        for content in [b"one".as_slice(), b"two".as_slice(), b"three".as_slice()] {
            let mut object = ObjectEnvelope::unsigned(ObjectType::Blob, 1, content.to_vec());
            object.add_signature(dummy_signature())?;
            store.write_object(&object)?;
        }

        // Damage the index so the repair has real work to do -- otherwise it short-circuits on
        // `already_correct` and never reaches the write at all, and this control would pass
        // without ever exercising the thing it names.
        let index_relative = layout.repository_relative(&layout.container_index_path())?;
        let healthy = std::fs::read(layout.container_index_path())?;
        let truncated: Vec<u8> = healthy.iter().take(healthy.len() / 2).copied().collect();
        crate::foundation::fsutil::write_file_atomically(
            layout.repository_mutation_root(),
            &index_relative,
            &truncated,
        )?;
        let before = std::fs::read(layout.container_index_path())?;

        fail_once_for_test(point);
        assert!(
            crate::doctor::repair_object_index(&layout).is_err(),
            "{point:?}: the injected failure must surface"
        );
        assert_eq!(
            std::fs::read(layout.container_index_path())?,
            before,
            "{point:?}: the index on disk must be exactly what it was before the repair"
        );

        // And the repair still works on the retry, which is what makes the failure recoverable
        // rather than merely non-destructive.
        let (report, _) = crate::doctor::repair_object_index(&layout)?;
        assert!(
            !report.already_correct,
            "{point:?}: the retry must do the work"
        );
        assert_eq!(report.entries_after, 3, "{point:?}");

        let _ = std::fs::remove_dir_all(root);
    }
    Ok(())
}

/// RFC 102 v3 control (b): a repair that meets a held object-store lock is **refused**, and leaves
/// the index exactly as it found it.
///
/// Deterministic, unlike the racing form — the lock is taken by the test and simply never released
/// until the assertion is done, so there is no timing to lose. It is also the control that states
/// the operator-visible consequence: a repair arriving during a write does not wait, it refuses.
#[test]
fn a_repair_meeting_a_held_object_store_lock_is_refused_and_writes_nothing()
-> prikk_error::Result<()> {
    let root = unique_temp_dir("index-repair-locked");
    let layout = RepositoryLayout::init(root.clone())?;
    let mut store = FileObjectStore::new(layout.clone());
    for content in [b"one".as_slice(), b"two".as_slice()] {
        let mut object = ObjectEnvelope::unsigned(ObjectType::Blob, 1, content.to_vec());
        object.add_signature(dummy_signature())?;
        store.write_object(&object)?;
    }
    // Damage it, so a repair that ran would visibly change the file -- otherwise `already_correct`
    // would short-circuit and this control could pass without the lock doing anything.
    let index_relative = layout.repository_relative(&layout.container_index_path())?;
    let healthy = std::fs::read(layout.container_index_path())?;
    let truncated: Vec<u8> = healthy.iter().take(healthy.len() / 2).copied().collect();
    crate::foundation::fsutil::write_file_atomically(
        layout.repository_mutation_root(),
        &index_relative,
        &truncated,
    )?;
    let before = std::fs::read(layout.container_index_path())?;

    let held = crate::lock::acquire_container_locks(
        &layout,
        &[crate::foundation::layout::LockableContainer::ObjectStore],
    )?;
    let refused = crate::doctor::repair_object_index(&layout);
    assert!(
        matches!(refused, Err(prikk_error::PrikkError::LockConflict { .. })),
        "a repair must refuse while the object store is locked, got {refused:?}"
    );
    assert_eq!(
        std::fs::read(layout.container_index_path())?,
        before,
        "a refused repair must not have written"
    );
    drop(held);

    // And it works once the lock is free, which is what makes the refusal a wait-and-retry rather
    // than a dead end.
    let (report, _) = crate::doctor::repair_object_index(&layout)?;
    assert!(!report.already_correct);
    assert_eq!(report.entries_after, 2);

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// The same shape for an ordinary append (v3 §3's optional companion): a deterministic counterpart to
/// `two_racing_object_appends_serialise_and_never_share_an_offset`, which depends on two threads
/// actually overlapping. That racing test has not flaked here, so this is insurance against a faster
/// filesystem rather than a fix for anything observed.
#[test]
fn an_append_meeting_a_held_object_store_lock_is_refused() -> prikk_error::Result<()> {
    let root = unique_temp_dir("append-locked");
    let layout = RepositoryLayout::init(root.clone())?;
    let held = crate::lock::acquire_container_locks(
        &layout,
        &[crate::foundation::layout::LockableContainer::ObjectStore],
    )?;

    let mut object = ObjectEnvelope::unsigned(ObjectType::Blob, 1, b"blocked".to_vec());
    object.add_signature(dummy_signature())?;
    let mut store = FileObjectStore::new(layout.clone());
    let refused = store.write_object(&object);
    assert!(
        matches!(refused, Err(prikk_error::PrikkError::LockConflict { .. })),
        "an append must refuse while the object store is locked, got {refused:?}"
    );
    drop(held);
    assert!(store.write_object(&object).is_ok(), "and succeed once free");

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// RFC 156 Stage 2b control 5: two merges into one id, interleaved so the second writer stores its copy
/// after the first decided outside the lock but before it took the lock. The first writer re-reads
/// under the lock, so the stored record keeps both writers' signatures.
#[test]
fn two_merges_interleaved_before_the_lock_keep_both_writers_signatures() -> prikk_error::Result<()>
{
    let root = unique_temp_dir("object-store-interleaved-merge");
    let layout = RepositoryLayout::init(root.clone())?;
    let base = crate::test_gates::test_support::signed_patch_envelope();
    FileObjectStore::new(layout.clone()).write_object(&base)?;

    let mut first_writer = base.clone();
    first_writer.signatures.clear();
    first_writer.add_signature(dummy_signature())?;
    let mut second_writer = base.clone();
    second_writer.signatures.clear();
    second_writer.add_signature({
        let mut other = crate::test_gates::test_support::dummy_signature();
        other.key_id = "zzz-another-signer".to_string();
        other
    })?;

    let concurrent_layout = layout.clone();
    let concurrent = second_writer.clone();
    crate::object_store::before_object_store_lock_for_test(move || {
        let stored = ObjectWriteSession::open(&concurrent_layout)
            .and_then(|mut session| session.write_object(&concurrent));
        assert!(stored.is_ok(), "the interleaved writer stores: {stored:?}");
    });
    let mut session = ObjectWriteSession::open(&layout)?;
    session.write_object(&first_writer)?;

    let stored = FileObjectStore::new(layout.clone())
        .read_object(base.object_id())?
        .ok_or_else(|| prikk_error::PrikkError::Integrity("not stored".to_string()))?;
    for signature in base
        .signatures
        .iter()
        .chain(&first_writer.signatures)
        .chain(&second_writer.signatures)
    {
        assert!(
            stored.signatures.contains(signature),
            "{} is missing from the stored record",
            signature.key_id
        );
    }
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// 0.71.0 Series 3 fix round §1: **a chunk whose wait, or whose index append, failed is never named and never flushed again.** On Linux a second `fsync` after a reported failure returns 0 for
/// pages that never reached the disk, so a retry of the same chunk would let the index name them. `RequiredFileSync` fails once in the flush of the first chunk (the container's wait) and
/// then, in a second run, at the index's wait (`fail_after` 1): the flush the caller makes on error finds nothing to do, no later batched write is made, the index holds no entry for
/// the failed chunk's records (first case) or not one entry twice (second case), and the same objects written by a fresh session complete.
/// **Red control:** `flush_batch` leaving the chunk in the session until it succeeds (the code before this fix) turns the first assertions red.
#[test]
#[allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]
fn a_chunk_whose_wait_failed_is_never_named_and_never_flushed_again() -> prikk_error::Result<()> {
    use crate::foundation::fsutil::{TestFailPoint, fail_after_for_test};
    use crate::foundation::index::replay_index;
    use crate::lock::acquire_container_locks;
    let blob = |n: u8| -> prikk_error::Result<ObjectEnvelope> {
        let mut object = ObjectEnvelope::unsigned(ObjectType::Blob, 1, vec![n; 64]);
        object.add_signature(dummy_signature())?;
        Ok(object)
    };
    for (skip, what) in [(0_usize, "the container's wait"), (1, "the index's wait")] {
        let root = unique_temp_dir("object-failed-chunk");
        let layout = RepositoryLayout::init(root.clone())?;
        let _chunk = super::chunk_objects_for_test(2);
        let mut session = ObjectWriteSession::open(&layout)?;
        let guard = acquire_container_locks(&layout, &[crate::LockableContainer::ObjectStore])?;
        session.write_object_batched(&blob(1)?, &guard, None)?;
        fail_after_for_test(TestFailPoint::RequiredFileSync, skip);
        let failed = session.write_object_batched(&blob(2)?, &guard, None);
        assert!(failed.is_err(), "{what}: the flush inside the loop fails");
        let named_after_failure = replay_index(&layout)?.entries.len();
        assert_eq!(
            named_after_failure,
            if skip == 0 { 0 } else { 2 },
            "{what}: the container's wait failing names nothing; the index's wait failing leaves the one append it made"
        );
        // The caller's flush-on-error finds an empty chunk and does nothing; a later batched write is refused.
        session.flush_batch(&guard)?;
        assert!(
            session
                .write_object_batched(&blob(3)?, &guard, None)
                .is_err(),
            "{what}: nothing more is written by this session"
        );
        assert_eq!(
            replay_index(&layout)?.entries.len(),
            named_after_failure,
            "{what}: no second append, and no entry for the failed chunk's records beyond the first"
        );
        let ids: std::collections::BTreeSet<_> = replay_index(&layout)?
            .entries
            .iter()
            .map(|entry| entry.object_id)
            .collect();
        assert_eq!(ids.len(), named_after_failure, "{what}: no entry twice");
        drop(guard);
        drop(session);
        // The same objects written again by a fresh session complete, and every one is read.
        let mut again = ObjectWriteSession::open(&layout)?;
        let guard = acquire_container_locks(&layout, &[crate::LockableContainer::ObjectStore])?;
        for n in 1..=3 {
            again.write_object_batched(&blob(n)?, &guard, None)?;
        }
        again.flush_batch(&guard)?;
        let reader = ObjectReadSnapshot::open(&layout)?;
        for n in 1..=3 {
            assert!(
                reader.read_object(blob(n)?.object_id())?.is_some(),
                "{what}: object {n}"
            );
        }
        let _ = std::fs::remove_dir_all(root);
    }
    Ok(())
}

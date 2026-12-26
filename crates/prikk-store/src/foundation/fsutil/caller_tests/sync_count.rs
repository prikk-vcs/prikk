//! 0.55.0 step 3 Part 2: the sync-per-object-write accounting, measured directly with
//! `sync_call_count_for_test` rather than inferred by sweeping `fail_after` ordinals upward until
//! one stops firing. 0.58.0 P1: counted at the platform's sync primitive (files and directories), so the numbers below are the
//! kernel's, not a list's; the pins moved from 5 and `3 + 2N` to 10 and `5 + 5N` (the directory walk's syncs, uncounted before), and 0.58.0 P2a to 7 and `5 + 2N`
//! (a directory opened once per hold).

use prikk_object::{ObjectEnvelope, ObjectType};

use crate::foundation::fsutil::{
    directory_sync_call_count_for_test, reset_sync_call_count_for_test, sync_call_count_for_test,
};
use crate::lock::acquire_container_locks;
use crate::test_gates::test_support::{dummy_signature, unique_temp_dir};
use crate::{
    FileObjectStore, LockableContainer, ObjectWriteSession, ObjectWriter, RepositoryLayout,
};

fn signed_blob(payload: &[u8]) -> prikk_error::Result<ObjectEnvelope> {
    let mut object = ObjectEnvelope::unsigned(ObjectType::Blob, 1, payload.to_vec());
    object.add_signature(dummy_signature())?;
    Ok(object)
}

/// A single object write, outside any lock the caller holds, costs 5 syncs: 3 files' and 2 directories'. (0.59.0 P5b3a: the lock's file sync
/// stays and **its two directory syncs, at the create and at the removal, are gone**, so 7 became 5. 0.58.0 P2a: through P1 it was 10 =
/// 3 + 7: the write takes the object-store lock itself, and with the lock's hold open the container append and the index append share one
/// walk instead of making two. Through 0.57.0's counter it read 5 for what the kernel counted as 10.)
/// `strace -f -e trace=fsync,fdatasync` on a real `bundle import` agrees per operation (`commit_and_seal::p1_sync_count_per_operation`).
#[test]
fn single_object_write_outside_a_held_lock_costs_five_syncs() -> prikk_error::Result<()> {
    let root = unique_temp_dir("object-sync-count-single");
    let layout = RepositoryLayout::init(root.clone())?;
    let mut store = FileObjectStore::new(layout);
    let object = signed_blob(b"sync-count-single")?;
    reset_sync_call_count_for_test();
    store.write_object(&object)?;
    assert_eq!(
        (
            sync_call_count_for_test(),
            directory_sync_call_count_for_test()
        ),
        (5, 2),
        "the lock (1 file, its body; 2 directories, its walk) + 2 files (container, index)"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// **A lock costs one file sync, and no directory sync of its own** (0.59.0 P5b3a, option C). Acquired and released, the active lock makes
/// exactly the syncs of its first walk (the directories its path passes through, 2) and the one sync of its **body**.
/// **Perturb:** the body's `sync_file` removed from the lock's create reads one fewer and goes red (the failpoint before it would not notice);
/// the old durable create and removal (`create_exclusive`, `remove_if_present`) read two more directories.
#[test]
fn a_lock_costs_one_file_sync_and_no_directory_sync_of_its_own() -> prikk_error::Result<()> {
    let root = unique_temp_dir("lock-sync-count");
    let layout = RepositoryLayout::init(root.clone())?;
    reset_sync_call_count_for_test();
    {
        let _lock = crate::ActiveLock::acquire(&layout, crate::DEFAULT_ACTIVE_NAME)?;
    }
    assert_eq!(
        (
            sync_call_count_for_test(),
            directory_sync_call_count_for_test()
        ),
        (3, 2),
        "the lock's body (1 file) + its first walk (2 directories), and nothing for its name"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// Inside a loop that holds the `ObjectStore` container lock once (`write_object_under_held_lock`, the shape `archive import`,
/// `bundle import`, `sync accept` and `commit` use), N objects cost `3 + 2*N` syncs: the lock once (1 file, 2 directories), then per
/// object 2 files (container, index) and **no directory sync**, because the directories the object's path walks through are opened
/// once, and their parents synced once, at the first object under the hold. Measured at N = 1, 10 and 100, so the marginal cost is
/// shown flat at 2. Through P1 this read `5 + 5*N` (directories `4 + 3*N`); the 3 per object were the walk's parent syncs. Through P5b3a it read `5 + 2*N` (directories 4): the lock's creation and removal each synced a directory.
#[test]
fn held_lock_loop_costs_two_file_syncs_per_object_and_no_directory_sync() -> prikk_error::Result<()>
{
    for object_count in [1_usize, 10, 100] {
        let root = unique_temp_dir(&format!("object-sync-count-loop-{object_count}"));
        let layout = RepositoryLayout::init(root.clone())?;
        let mut session = ObjectWriteSession::open(&layout)?;
        reset_sync_call_count_for_test();
        {
            let guard = acquire_container_locks(&layout, &[LockableContainer::ObjectStore])?;
            for index in 0..object_count {
                let object = signed_blob(format!("sync-count-loop-{index}").as_bytes())?;
                session.write_object_under_held_lock(&object, &guard)?;
            }
        }
        let total = sync_call_count_for_test();
        let directories = directory_sync_call_count_for_test();
        assert_eq!(
            (total, directories),
            (3 + 2 * object_count, 2),
            "object_count {object_count}: the lock (1 file + 2 directories) once, then per object 2 files and no directory"
        );
        let _ = std::fs::remove_dir_all(root);
    }
    Ok(())
}

/// 0.71.0 Series 3b: **a chunk costs one wait on each container it touched and one on the index**, whatever the number of objects: N blobs under one hold are `3 + 2` syncs for one chunk, and each further
/// chunk adds 2. A chunk ends at 4,000 objects or 4 MiB of records, whichever comes first. What was written reads back through a fresh reader, and an object written twice in one chunk is
/// appended once.
#[test]
#[allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]
fn a_chunk_costs_one_wait_on_each_container_and_one_on_the_index() -> prikk_error::Result<()> {
    use crate::object_store::{FileObjectStore, ObjectReader};
    // (objects, bytes of each, chunks)
    for (object_count, object_bytes, chunks) in [
        (1_usize, 16_usize, 1_usize),
        (10, 16, 1),
        (3_999, 16, 1),
        (4_000, 16, 1),
        (4_001, 16, 2),
        (9_000, 16, 3),
        (3, 1024 * 1024, 1),
        (4, 1024 * 1024, 1),
        (5, 1024 * 1024, 2),
        (9, 1024 * 1024, 3),
    ] {
        let root = unique_temp_dir(&format!(
            "object-sync-count-chunk-{object_count}-{object_bytes}"
        ));
        let layout = RepositoryLayout::init(root.clone())?;
        let mut session = ObjectWriteSession::open(&layout)?;
        let mut ids = Vec::new();
        reset_sync_call_count_for_test();
        {
            let guard = acquire_container_locks(&layout, &[LockableContainer::ObjectStore])?;
            for index in 0..object_count {
                let mut body = vec![0_u8; object_bytes];
                body[..8].copy_from_slice(&(index as u64).to_be_bytes());
                let object = signed_blob(&body)?;
                ids.push(session.write_object_batched(&object, &guard, None)?);
                // Seen at once by the session that placed it, before any flush.
                assert!(session.has_object(ids[index], prikk_object::ObjectType::Blob)?);
            }
            if object_count == 10 {
                // The same object again, in the open chunk: decided against the chunk, not appended twice.
                let again = signed_blob(&{
                    let mut body = vec![0_u8; object_bytes];
                    body[..8].copy_from_slice(&0_u64.to_be_bytes());
                    body
                })?;
                assert_eq!(session.write_object_batched(&again, &guard, None)?, ids[0]);
            }
            session.flush_batch(&guard)?;
        }
        assert_eq!(
            (
                sync_call_count_for_test(),
                directory_sync_call_count_for_test()
            ),
            (3 + 2 * chunks, 2),
            "{object_count} objects of {object_bytes} bytes: the lock (1 file + 2 directories) once, then two waits for each of {chunks} chunk(s)"
        );
        // A fresh reader finds every object, and the container holds exactly one record for each.
        let store = FileObjectStore::new(layout.clone());
        for id in &ids {
            assert!(store.read_object(*id)?.is_some(), "{object_count}: {id}");
        }
        let container = std::fs::read(layout.container_slot_path(
            prikk_object::ObjectType::Blob,
            crate::foundation::layout::ContainerSlot::A,
        ))?;
        let mut records = 0;
        let mut offset = 0_usize;
        while offset + 50 <= container.len() {
            let body = u64::from_be_bytes(container[offset + 10..offset + 18].try_into().unwrap());
            offset += 50 + usize::try_from(body).unwrap();
            records += 1;
        }
        assert_eq!(records, object_count, "one record for each object");
        let _ = std::fs::remove_dir_all(root);
    }
    Ok(())
}

/// A single-object write while a chunk is open is refused (an internal error: the import flushes first), so that no record is ever named in front of the records placed before it.
#[test]
#[allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]
fn a_single_write_while_a_chunk_is_open_is_refused() -> prikk_error::Result<()> {
    let root = unique_temp_dir("object-chunk-open-refuses-single");
    let layout = RepositoryLayout::init(root.clone())?;
    let mut session = ObjectWriteSession::open(&layout)?;
    let guard = acquire_container_locks(&layout, &[LockableContainer::ObjectStore])?;
    session.write_object_batched(&signed_blob(b"first")?, &guard, None)?;
    let refused = session
        .write_object_under_held_lock(&signed_blob(b"second")?, &guard)
        .expect_err("a chunk is open");
    assert!(refused.to_string().contains("not yet flushed"), "{refused}");
    session.flush_batch(&guard)?;
    session.write_object_under_held_lock(&signed_blob(b"second")?, &guard)?;
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

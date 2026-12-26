//! 0.71.0 Series 3 fix round §1, for `bundle import`: **a chunk whose wait, or whose index append, failed is never named and never flushed again.** `RequiredFileSync` fails at each
//! ordinal in turn during an import of five objects in chunks of two; whatever the ordinal reaches, the index never names a record twice, **the records of a chunk whose wait failed are
//! placed and not named** (the code before the fix flushed the chunk again, the second wait returned 0, and the index named them), and the same bundle imported again completes.
//! **Red control:** `flush_batch` leaving the chunk in the session until it succeeds turns `a_failed_chunk_is_left_unnamed` red.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::unwrap_used)]

use super::{BundleImportOptions, export_bundle, import_bundle_from_bytes, seal_two_block_history};
use crate::foundation::fsutil::{
    TestFailPoint, clear_failpoint_for_test, fail_after_for_test, failpoint_armed_for_test,
};
use crate::object_store::{chunk_objects_for_test, placed_and_named_for_test};
use crate::test_gates::test_support::unique_temp_dir;
use crate::{FileObjectStore, ObjectReader, RepositoryLayout};

#[test]
fn a_failed_chunk_is_left_unnamed_and_the_import_run_again_completes() -> prikk_error::Result<()> {
    let source_root = unique_temp_dir("bundle-failed-chunk-source");
    let source = RepositoryLayout::init(source_root.clone())?;
    seal_two_block_history(&source)?;
    let (report, bytes) = export_bundle(&source, "heads/main")?;
    let _chunk = chunk_objects_for_test(2);
    let mut left_unnamed = 0;
    let mut failures = 0;
    for skip in 0..40 {
        let target_root = unique_temp_dir("bundle-failed-chunk-target");
        let target = RepositoryLayout::init(target_root.clone())?;
        fail_after_for_test(TestFailPoint::RequiredFileSync, skip);
        let result =
            import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits());
        let fired = !failpoint_armed_for_test();
        clear_failpoint_for_test();
        let (placed, named, distinct) = placed_and_named_for_test(&target)?;
        assert!(distinct, "skip {skip}: an entry names a record twice");
        assert!(
            named <= placed,
            "skip {skip}: the index names a record that is not there"
        );
        if result.is_err() {
            failures += 1;
            if placed > named {
                left_unnamed += 1;
            }
        }
        // A failed wait of the lock's own body leaves its file (`prikk unlock` clears it); that is not what this sweep judges.
        remove_lock_files(target.prikk_dir());
        // The same bundle, imported again, completes, and every object is read.
        let again =
            import_bundle_from_bytes(&target, &bytes, &BundleImportOptions::default_limits())?;
        assert_eq!(again.object_count, report.object_count, "skip {skip}");
        let store = FileObjectStore::new(target.clone());
        assert!(
            store.read_object(again.ref_state_id)?.is_some(),
            "skip {skip}"
        );
        let _ = std::fs::remove_dir_all(target_root);
        if !fired {
            break;
        }
    }
    assert!(
        failures >= 3,
        "the sweep reached the flushes: {failures} failures"
    );
    assert!(
        left_unnamed >= 1,
        "a chunk whose wait failed is placed and not named in at least one run (none of {failures} was)"
    );
    let _ = std::fs::remove_dir_all(source_root);
    Ok(())
}

/// Every `*.lock` file below `directory` (what `prikk unlock` clears), for a run whose own wait on a lock's body was the one that failed.
fn remove_lock_files(directory: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            remove_lock_files(&path);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "lock")
        {
            let _ = std::fs::remove_file(path);
        }
    }
}

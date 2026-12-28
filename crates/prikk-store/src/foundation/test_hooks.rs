//! **The test hooks of a command run as a binary** (`prikk-store`'s `test-support` feature, which no shipped build enables). A leaf: it reads the
//! environment and the filesystem through `std` only, so a module anywhere in the crate can call it without an edge into the module whose window
//! it marks (0.67.0: the hooks lived in `refs::publication`, and a call from `object_store` or `trust_chain` closed a cycle through `refs`).

/// The test hooks of a command run as a binary (`prikk-store`'s `test-support` feature, which no shipped build enables): with `<var>=<go file>` set, a
/// publication writes `<go file>.waiting` at the hook's point and waits until `<go file>` exists (at most 60 seconds), holding whatever it holds.
/// - **`PRIKK_TEST_PAUSE_AFTER_POINTER`** (0.58.0 F2): after the pointer is written and before the log record: the window in which the ref's pointer
///   leads its log while the publisher is running.
/// - **`PRIKK_TEST_PAUSE_BEFORE_POINTER`** (0.60.0 T): after the pointer-index and ref-log container locks are taken and before the pointer is
///   written: the window in which a publisher holds those locks and the ref still names the old tip.
/// - **`PRIKK_TEST_PAUSE_AFTER_TRUST_DERIVED`** (0.66.0 candidate fix 3): in the history gate's judgement, after its one derivation of the trust set
///   and before any record is judged: the window in which a trust change lands beside a judgement (`history_gate::judge_all`).
/// - **`PRIKK_TEST_PAUSE_AFTER_CHAIN_READ`** (0.67.0 N1): in a read of the trust chain's files, after the chain and before its witness and anchor: the
///   window in which a lock-free reader sees the chain before a trust change and its witness after it (`trust_chain::derive::ChainFiles::read`).
/// - **`PRIKK_TEST_PAUSE_AFTER_TRUST_SET_DERIVED`** (0.67.0 N1): after a derivation of the trust set that found no defect: the window between two
///   derivations of one command (`trust_chain::derive::derive_trust_set`), and (0.68.0 Series 3 W1) the window after `trust export`'s one read, in
///   which a trust change lands beside it (`trust_chain::derive::derive_with_input`).
/// - **`PRIKK_TEST_PAUSE_AFTER_TRUST_KEY_APPEND`** and **`PRIKK_TEST_PAUSE_AFTER_CHAIN_APPEND`** (0.68.0 Series 3b C): in a trust writer, after the key container's append and before
///   the policy snapshot's (`trust::adopt_maintainer`), and after the chain's append and before its witness's (`trust_chain::container::append_record`): the windows a lock-free
///   reader (`trust export`) sees between two appends of one trust change.
/// - **`PRIKK_TEST_PAUSE_AFTER_DEPARTURE_DERIVED`** (0.67.0 fix round 1 F3): in a departure plan, after its one derivation of the trust set: the
///   window in which a trust change lands beside a lock-free plan (`trust_retirement::plan::plan_departure`).
/// - **`PRIKK_TEST_PAUSE_AFTER_FIRST_ARCHIVE_OBJECT_WRITE`**, **`PRIKK_TEST_PAUSE_BEFORE_ARCHIVE_STAGE_3`**, **`PRIKK_TEST_PAUSE_BEFORE_ARCHIVE_SELF_CUT`**
///   (0.68.0 Series 1b): in `archive import`, after the journal exists and the first object is written; after stage 2 and before any of stage 3's reads
///   of the file; and after a refusal and before it cuts the import back: the windows in which the archive file changes under the import, and in which a
///   real kill leaves the journal (`archive::import`).
/// - **`PRIKK_TEST_PAUSE_AFTER_ARCHIVE_JOURNAL_READ`** (0.69.0 Series 2 B2): in `archive import`, after the journal is read and before the locks: the window
///   in which `doctor --cancel-import` of that journal runs to its end beside the import.
#[cfg(feature = "test-support")]
pub(crate) fn pause_for_test(var: &str) {
    let Some(go) = std::env::var_os(var) else {
        return;
    };
    let go = std::path::PathBuf::from(go);
    let mut waiting = go.clone().into_os_string();
    waiting.push(".waiting");
    let _ = std::fs::write(&waiting, b"waiting");
    for _ in 0..1200 {
        if go.exists() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// **The forging hooks** of a command run as a binary (`prikk-store`'s `test-support` feature, which no shipped build enables; 0.70.0 fix rounds 3 and 4): with
/// `PRIKK_TEST_FORGE=<kinds>` set (comma-separated), a command makes the object a faulty or hostile maintainer's build would, so that a test can hold the refusal of a delivery
/// that brings it. No shipped command makes any of these.
/// - **`root`**: a sealed Block signs a state root its patches do not produce (`block_state::seal_block_classified`). `PRIKK_TEST_SEAL_WRONG_ROOT` is the same hook, kept.
/// - **`author`**: a Patch's AUTHOR signature does not verify (`author_signing::author_signature`: one byte of the signature flipped).
/// - **`checkpoint`**: a checkpoint is written whether or not one is due, and its snapshot manifest does not describe its Block (`seal_block_classified`: one entry of the state left out); `validate_snapshot_manifest` then lets that same process (the sender's export) pass it.
/// - **`unrecorded-author`**: a Patch's AUTHOR key material is not recorded where the patch is authored (`node_authoring`), so a delivery carries none for it.
/// - **`export-everything`** (0.71.0 Series 2): `archive export` carries every record, as 0.70.0 wrote it (`archive::reached::plan`), so a test can make the archive of a repository that holds what the export now leaves out.
/// - **`blob-not-stored`** (F1, release preparation): the blob a `CreateFile` names is not stored (`node_authoring::write_content_blob`), so a history names a blob nothing holds.
/// - **`delete-wrong-preimage`** (F1): a file delete records an id that is not the file's content (`node_authoring::plan_delete`).
/// - **`baseline`**: a merge Block records as its baseline the other side's tip, which is not a common ancestor of its parents (`seal_block_classified`).
#[cfg(feature = "test-support")]
pub(crate) fn forge_for_test(kind: &str) -> bool {
    std::env::var("PRIKK_TEST_FORGE")
        .is_ok_and(|kinds| kinds.split(',').any(|candidate| candidate.trim() == kind))
        || (kind == "root" && std::env::var_os("PRIKK_TEST_SEAL_WRONG_ROOT").is_some())
}

/// **`PRIKK_TEST_COUNT_READ_BYTES=<file>`** (0.72.0 Series 2): each read of a repository file through `fsutil` (`read_file_if_exists`, `read_file_range_if_exists`) appends `<path relative to the root>\t<bytes>` to `<file>`, so a test of
/// a command run as a binary can add up what was read, by file, at N and at 2N states (bytes, not time).
#[cfg(feature = "test-support")]
pub(crate) fn count_read_bytes_for_test(relative: &std::path::Path, bytes: usize) {
    use std::io::Write as _;
    let Some(file) = std::env::var_os("PRIKK_TEST_COUNT_READ_BYTES") else {
        return;
    };
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
    {
        let _ = writeln!(file, "{}\t{bytes}", relative.display());
    }
}

/// The counting hooks of a command run as a binary (`test-support` only): with `<var>=<file>` set, each pass appends one line to `<file>`.
/// - **`PRIKK_TEST_COUNT_REF_LOG_READS`** (0.67.0 N2): each whole read and decode of the ref log container (`kept_ref_log::load_ref_log_whole`).
/// - **`PRIKK_TEST_COUNT_OBJECT_SNAPSHOTS`** (0.67.0 N2): each object snapshot opened (`ObjectReadSnapshot::open`).
#[cfg(feature = "test-support")]
pub(crate) fn count_for_test(var: &str) {
    use std::io::Write as _;
    let Some(file) = std::env::var_os(var) else {
        return;
    };
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
    {
        let _ = file.write_all(b"read\n");
    }
}

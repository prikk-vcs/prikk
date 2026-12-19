#![allow(clippy::expect_used, clippy::indexing_slicing)]

use prikk_error::Result;
use prikk_object::{
    CanonicalEncode, CreateFile, NodeId, ObjectEnvelope, ObjectId, ObjectType, Operation,
    OperationKind, PatchPayload, PatchPurpose,
};

use super::{
    WriteDecision, append_object_to_container, decide_write_outcome, rebuild_index_from_containers,
    replay_index,
};
use crate::foundation::container;
use crate::foundation::fsutil::{append_file_required, read_file_range_if_exists};
use crate::foundation::layout::{ContainerSlot, RepositoryLayout};
use crate::test_gates::test_support::{
    sample_object_id, signed_patch_blob_envelope, signed_patch_envelope,
};

/// One object's index entry, last entry wins: the foundation-layer lookup these tests read through. (0.58.0 P2a: this is what the
/// test-only `lookup_object_location` was, minus its refusal on a damaged entry; every caller below reads a sound index, and the one
/// test of the refusal now asserts what production does instead.)
fn lookup_object_location(
    layout: &RepositoryLayout,
    object_id: ObjectId,
) -> Result<Option<super::IndexEntry>> {
    Ok(replay_index(layout)?
        .entries
        .into_iter()
        .rev()
        .find(|entry| entry.object_id == object_id))
}

/// Composes the pieces `write_object_to_container` used to be, exactly reproducing its old
/// behavior (idempotency check, then unconditional append on `New`) -- for the tests below that are
/// about the container/index write pipeline itself (append-only, rebuild, damaged-index handling),
/// not about the idempotency decision specifically (RFC 111 §6.1 addendum, C2 moved those two tests
/// down to `decide_write_outcome` directly, below).
fn write_object_to_container_for_test(
    layout: &RepositoryLayout,
    object_type: ObjectType,
    envelope: &ObjectEnvelope,
) -> Result<ObjectId> {
    let existing = lookup_object_location(layout, envelope.object_id())?;
    match decide_write_outcome(layout, object_type, envelope, existing.as_ref())? {
        WriteDecision::AlreadyPresent(id) => Ok(id),
        WriteDecision::New => {
            append_object_to_container(layout, object_type, envelope).map(|entry| entry.object_id)
        }
        WriteDecision::Merge(union) => {
            append_object_to_container(layout, object_type, &union).map(|entry| entry.object_id)
        }
    }
}

fn normal_patch_envelope(label: &str) -> Result<ObjectEnvelope> {
    let payload = PatchPayload {
        operations: vec![Operation {
            op_seq: 1,
            op_id: None,
            preconditions: Vec::new(),
            kind: OperationKind::CreateFile(CreateFile {
                path: "a.txt".to_string(),
                node_id: NodeId::from_bytes([0x61; 32]),
                blob_id: sample_object_id(label),
                mode: 0o100_644,
            }),
        }],
        intent: None,
        preconditions: Vec::new(),
        purpose: PatchPurpose::Normal,
        message: None,
    };
    let mut envelope =
        ObjectEnvelope::unsigned(ObjectType::Patch, 1, payload.to_canonical_bytes()?);
    // 0.67.0 Series 3 B set the shared fixture's `created_at` to 0, as prikk writes it. The fixed run's digests below were written by 0.47.0
    // with 7 here, and a local append stores what it is given, so this patch keeps 7 and the pinned bytes stay those 0.47.0 wrote.
    let mut signature = crate::test_gates::test_support::rollback_author_signature();
    signature.created_at = 7;
    envelope.add_signature(signature)?;
    Ok(envelope)
}

#[test]
fn write_then_lookup_round_trips() -> Result<()> {
    let root = crate::test_gates::test_support::unique_temp_dir("index-write-lookup");
    let layout = RepositoryLayout::init(root.clone())?;
    let envelope = signed_patch_envelope();
    let id = write_object_to_container_for_test(&layout, ObjectType::Patch, &envelope)?;
    assert_eq!(id, envelope.object_id());

    let entry = lookup_object_location(&layout, id)?.expect("entry must be found after write");
    assert_eq!(entry.object_id, id);
    assert_eq!(entry.object_type, ObjectType::Patch);
    assert_eq!(entry.slot, ContainerSlot::A);
    assert_eq!(entry.offset, 0);

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// Handoff §4 / §5 acceptance criterion 2, demonstrated rather than merely inspected (the same
/// technique `worktree_marker/tests.rs::marker_dirty_set_appends_rather_than_replaces` used for RFC
/// 102 Stage 1's own version of this criterion): `atomic_replace` would overwrite each file's content
/// outright on every write, so a second, distinct object landing in a container/index file that is
/// exactly the first object's bytes with the second's appended after is only possible if both files
/// are genuinely appended to -- confirming by observed behavior what `write_object_to_container`'s own
/// imports (`append_file_required`, never `write_file_atomically`) already show by inspection.
#[test]
fn container_and_index_writes_append_rather_than_replace() -> Result<()> {
    let root = crate::test_gates::test_support::unique_temp_dir("index-append-not-replace");
    let layout = RepositoryLayout::init(root.clone())?;
    let container_path = layout.container_slot_path(ObjectType::Patch, ContainerSlot::A);
    let index_path = layout.container_index_path();

    write_object_to_container_for_test(
        &layout,
        ObjectType::Patch,
        &normal_patch_envelope("first")?,
    )?;
    let container_after_first = std::fs::read(&container_path)?;
    let index_after_first = std::fs::read(&index_path)?;
    assert!(!container_after_first.is_empty());
    assert!(!index_after_first.is_empty());

    write_object_to_container_for_test(
        &layout,
        ObjectType::Patch,
        &normal_patch_envelope("second")?,
    )?;
    let container_after_second = std::fs::read(&container_path)?;
    let index_after_second = std::fs::read(&index_path)?;

    assert!(container_after_second.len() > container_after_first.len());
    assert!(container_after_second.starts_with(&container_after_first));
    assert!(index_after_second.len() > index_after_first.len());
    assert!(index_after_second.starts_with(&index_after_first));

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// RFC 111 §6.1 addendum, C2: moved down onto `decide_write_outcome` itself, proving the rule
/// independent of either caller (`FileObjectStore` and `ObjectWriteSession` both reach this same
/// function; only where their `existing` lookup comes from differs).
#[test]
fn decide_write_outcome_is_idempotent_for_a_matching_existing_object() -> Result<()> {
    let root = crate::test_gates::test_support::unique_temp_dir("index-idempotent-rewrite");
    let layout = RepositoryLayout::init(root.clone())?;
    let envelope = signed_patch_envelope();
    write_object_to_container_for_test(&layout, ObjectType::Patch, &envelope)?;
    let existing = lookup_object_location(&layout, envelope.object_id())?;

    assert_eq!(
        decide_write_outcome(&layout, ObjectType::Patch, &envelope, existing.as_ref())?,
        WriteDecision::AlreadyPresent(envelope.object_id()),
        "the same envelope against its own existing entry must be a no-op decision"
    );
    assert_eq!(
        decide_write_outcome(&layout, ObjectType::Patch, &envelope, None)?,
        WriteDecision::New,
        "with no existing entry the same envelope must decide New, regardless of what is on disk"
    );

    let replay = super::replay_index(&layout)?;
    assert_eq!(
        replay.entries.len(),
        1,
        "the index itself must still hold exactly one entry: this test never appends a second one"
    );

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

#[test]
fn rebuild_recovers_every_sound_object_across_all_container_types() -> Result<()> {
    let root = crate::test_gates::test_support::unique_temp_dir("index-rebuild-multi-type");
    let layout = RepositoryLayout::init(root.clone())?;
    let patch = normal_patch_envelope("rebuild-patch")?;
    let blob = signed_patch_blob_envelope();
    write_object_to_container_for_test(&layout, ObjectType::Patch, &patch)?;
    write_object_to_container_for_test(&layout, ObjectType::Blob, &blob)?;

    let rebuilt = rebuild_index_from_containers(&layout)?;
    let ids: Vec<_> = rebuilt.iter().map(|entry| entry.object_id).collect();
    assert!(ids.contains(&patch.object_id()));
    assert!(ids.contains(&blob.object_id()));
    assert_eq!(rebuilt.len(), 2);

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// The acceptance criterion (handoff §5 criterion 3): a crash between the container append and the
/// index append leaves the object present and unindexed, recoverable by rebuild -- never the reverse
/// (an index entry pointing at bytes that are not there). Simulated by calling exactly step 1 of
/// `write_object_to_container`'s own protocol (append the container record) without step 2.
#[test]
fn crash_between_container_and_index_append_leaves_the_object_unindexed_and_recoverable()
-> Result<()> {
    let root = crate::test_gates::test_support::unique_temp_dir("index-crash-ordering");
    let layout = RepositoryLayout::init(root.clone())?;
    let envelope = signed_patch_envelope();

    // Step 1 only, matching `write_object_to_container`'s own first step exactly -- no index append
    // follows, simulating a crash right after the container append became durable.
    let record_bytes = container::encode_container_record(ObjectType::Patch, &envelope)?;
    let container_relative = layout
        .repository_relative(&layout.container_slot_path(ObjectType::Patch, ContainerSlot::A))?;
    append_file_required(
        layout.repository_mutation_root(),
        &container_relative,
        &record_bytes,
    )?;

    // The object is present (a container scan finds it)...
    let container_bytes =
        std::fs::read(layout.container_slot_path(ObjectType::Patch, ContainerSlot::A))?;
    let container_replay =
        container::decode_container_records(ObjectType::Patch, &container_bytes)?;
    assert_eq!(container_replay.records.len(), 1);
    assert_eq!(container_replay.records[0].envelope, envelope);

    // ...but unindexed: an ordinary lookup finds nothing, never a dangling entry pointing at these
    // bytes (the property that must never be violated, design §5).
    assert!(lookup_object_location(&layout, envelope.object_id())?.is_none());

    // Recovered by rebuild, the safe direction.
    let rebuilt = rebuild_index_from_containers(&layout)?;
    assert_eq!(rebuilt.len(), 1);
    assert_eq!(rebuilt[0].object_id, envelope.object_id());

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// RFC 111 §6.1 addendum, C2: moved down onto `decide_write_outcome` itself. Preserves
/// `publish_immutable_file`'s exact idempotency contract (the loose-file mechanism this replaces): a
/// same-`object_id` rewrite is a silent no-op only when its full envelope bytes match what is already
/// stored. `object_id` does not cover signatures, so two envelopes can share an id while differing in
/// signature content -- that must still be a reported conflict, not silently accepted, exactly as the
/// old `compare_existing`'s `bytes != candidate` check enforced.
#[test]
fn decide_write_outcome_rejects_a_same_id_rewrite_with_different_signatures() -> Result<()> {
    let root = crate::test_gates::test_support::unique_temp_dir("index-conflicting-rewrite");
    // Format 6's rule: one record per id (RFC 156 §5b). Format 7 merges instead.
    let layout = crate::test_gates::test_support::init_format_6_repository(root.clone())?;
    let first = signed_patch_envelope();
    write_object_to_container_for_test(&layout, ObjectType::Patch, &first)?;
    let existing = lookup_object_location(&layout, first.object_id())?;

    // Same canonical_payload/type/schema -- hence the same object_id, which does not cover
    // signatures -- but a different signature.
    let mut second = first.clone();
    second.signatures.clear();
    let mut signature = crate::test_gates::test_support::rollback_author_signature();
    signature.signature_bytes[0] ^= 0x01;
    second.add_signature(signature)?;
    assert_eq!(
        second.object_id(),
        first.object_id(),
        "the two envelopes must share an object_id for this test to prove anything"
    );

    assert!(decide_write_outcome(&layout, ObjectType::Patch, &second, existing.as_ref()).is_err());

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// RFC 156 §5b, Stage 2a control 2: a **format-6** repository keeps refusing a second envelope for a
/// stored id — and the refusal names `prikk format upgrade`.
#[test]
fn a_format_6_repository_refuses_a_second_envelope_naming_the_upgrade() -> Result<()> {
    let root = crate::test_gates::test_support::unique_temp_dir("index-format-6-rewrite");
    RepositoryLayout::init_at_format(root.clone(), 9)?;
    std::fs::write(root.join(".prikk").join("FORMAT"), b"6\n")?;
    let layout = RepositoryLayout::open(root.clone())?;
    assert_eq!(
        layout.format(),
        crate::foundation::layout::RepositoryFormat::CurrentV6
    );
    let first = signed_patch_envelope();
    write_object_to_container_for_test(&layout, ObjectType::Patch, &first)?;
    let existing = lookup_object_location(&layout, first.object_id())?;
    let mut second = first.clone();
    second.signatures.clear();
    let mut signature = crate::test_gates::test_support::rollback_author_signature();
    signature.signature_bytes[0] ^= 0x01;
    second.add_signature(signature)?;

    let refused = decide_write_outcome(&layout, ObjectType::Patch, &second, existing.as_ref());
    assert!(
        matches!(refused, Err(prikk_error::PrikkError::Integrity(ref message))
            if message.contains("differs from candidate") && message.contains("prikk format upgrade")
                // 0.69.0 Series 5, D4: it said the upgrade moves the repository to format 8; it moves it to the current format, 10.
                && message.contains("moves it to format 10, where another signer's copy merges")
                && !message.contains("format 8")),
        "{refused:?}"
    );

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// 0.58.0 P2a: this test held `lookup_object_location`'s refusal on a damaged entry; that function was test-only and is gone. What
/// production does is the behaviour that matters: with a damaged index entry the object-store lookup falls back to scanning the
/// containers and finds the object (RFC 162 rule 1: the index is a pure cache), and the foundation-layer replay still reports the
/// damage.
#[test]
fn a_damaged_index_entry_is_reported_by_the_replay_and_production_still_finds_the_object()
-> Result<()> {
    use crate::{FileObjectStore, ObjectReader};

    let root = crate::test_gates::test_support::unique_temp_dir("index-damaged-entry");
    let layout = RepositoryLayout::init(root.clone())?;
    let envelope = signed_patch_envelope();
    write_object_to_container_for_test(&layout, ObjectType::Patch, &envelope)?;

    let index_path = layout.container_index_path();
    let mut bytes = std::fs::read(&index_path)?;
    let last = bytes.last_mut().expect("index file must be non-empty");
    *last ^= 0x01;
    std::fs::write(&index_path, &bytes)?;

    assert!(
        replay_index(&layout)?.has_item_failure(),
        "the replay reports the damaged entry"
    );
    let store = FileObjectStore::new(layout.clone());
    let found = store.read_object(envelope.object_id())?;
    assert_eq!(
        found.as_ref().map(ObjectEnvelope::object_id),
        Some(envelope.object_id()),
        "production falls back to a container scan and finds the object"
    );

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// RFC 156 Stage 2b control 7: an envelope whose payload differs from the stored record it is decided
/// against is not another signer's copy — it refuses as Integrity in format 7 too, never merges.
#[test]
fn a_payload_mismatch_under_one_id_refuses_as_integrity_in_format_7() -> Result<()> {
    let root = crate::test_gates::test_support::unique_temp_dir("index-payload-mismatch");
    let layout = RepositoryLayout::init(root.clone())?;
    // A new repository is format 8, which (like 7) holds several records per id; the refusal below is
    // about a *different payload*, not about the format.
    assert!(layout.format().holds_several_records_per_id());
    let first = signed_patch_envelope();
    write_object_to_container_for_test(&layout, ObjectType::Patch, &first)?;
    let existing = lookup_object_location(&layout, first.object_id())?;

    // The store is asked about `first`'s record for a candidate carrying other payload bytes — the state
    // a corrupted index entry or a hash collision would present.
    let mut other = first.clone();
    other.canonical_payload.push(0x00);
    let refused = decide_write_outcome(&layout, ObjectType::Patch, &other, existing.as_ref());
    assert!(
        matches!(refused, Err(prikk_error::PrikkError::Integrity(ref message))
            if message.contains("in its payload")),
        "{refused:?}"
    );

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// RFC 156 Stage 2b: in format 7 the same payload under another signature merges into the union, and a
/// candidate adding no signature is already present.
#[test]
fn a_format_7_repository_merges_another_signers_copy() -> Result<()> {
    let root = crate::test_gates::test_support::unique_temp_dir("index-format-7-merge");
    let layout = RepositoryLayout::init(root.clone())?;
    let first = signed_patch_envelope();
    write_object_to_container_for_test(&layout, ObjectType::Patch, &first)?;
    let existing = lookup_object_location(&layout, first.object_id())?;
    let mut second = first.clone();
    second.signatures.clear();
    second.add_signature({
        let mut other = crate::test_gates::test_support::dummy_signature();
        other.key_id = "zzz-another-signer".to_string();
        other
    })?;

    let decision = decide_write_outcome(&layout, ObjectType::Patch, &second, existing.as_ref())?;
    let WriteDecision::Merge(union) = decision else {
        return Err(prikk_error::PrikkError::Integrity(format!(
            "expected a merge, got {decision:?}"
        )));
    };
    assert_eq!(union.signatures.len(), first.signatures.len() + 1);
    assert!(
        first
            .signatures
            .iter()
            .chain(&second.signatures)
            .all(|signature| union.signatures.contains(signature))
    );
    let subset = first.clone();
    assert!(matches!(
        decide_write_outcome(&layout, ObjectType::Patch, &subset, existing.as_ref())?,
        WriteDecision::AlreadyPresent(_)
    ));

    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

// ---- RFC 102, the append-length round: an object append learns its container's length from a stat of the descriptor it appends
// ---- to, never by reading the container. Controls 1-4 of `rfcs/handoffs/102-container-based-durability/
// ---- append-length-without-reading-handoff-v1.md` (control 5, the race controls, stays where it was: `object_store/tests.rs`).

fn container_relative(layout: &RepositoryLayout, object_type: ObjectType) -> std::path::PathBuf {
    layout
        .repository_relative(&layout.container_slot_path(object_type, ContainerSlot::A))
        .expect("the container is under the repository")
}

fn blob_envelope(label: &str, size: usize) -> ObjectEnvelope {
    let mut payload = label.as_bytes().to_vec();
    payload.resize(size.max(payload.len()), b'.');
    ObjectEnvelope::unsigned(ObjectType::Blob, 1, payload)
}

/// **Control 1 -- an append does not read its container.** Forty blobs are appended to a repository's blob container through the file
/// store's own append path; the anchored reader's tally (`read_tally`, `cfg(test)`) shows **no byte** of that container read. A
/// positive control reads one object back -- which does read the container -- and sees the tally move, so the counter is known to be
/// able to see a container read.
/// **Perturb:** put `read_file_if_exists(container)?.map_or(0, |bytes| bytes.len())` back in `append_object_to_container` (the
/// whole-container read this round removed): the first assertion goes red.
#[test]
fn an_object_append_does_not_read_its_container() -> Result<()> {
    let root = crate::test_gates::test_support::unique_temp_dir("index-append-reads-nothing");
    let layout = RepositoryLayout::init(root.clone())?;
    let relative = container_relative(&layout, ObjectType::Blob);
    crate::foundation::fsutil::read_tally::reset();
    let mut last = None;
    for index in 0..40 {
        let envelope = blob_envelope(&format!("blob-{index}"), 4096);
        last = Some(append_object_to_container(
            &layout,
            ObjectType::Blob,
            &envelope,
        )?);
    }
    assert_eq!(
        crate::foundation::fsutil::read_tally::bytes_read(&relative),
        0,
        "forty appends read nothing of the container"
    );
    // The counter can see a container read: a whole read of the container moves it.
    let entry = last.expect("appended");
    // A positive control for the tally: a ranged read of the container's every byte (the whole-read guard forbids a whole read here).
    read_file_range_if_exists(layout.repository_mutation_root(), &relative, 0, usize::MAX)?;
    assert!(
        crate::foundation::fsutil::read_tally::bytes_read(&relative) > 0,
        "fixture sanity: the tally sees a container read"
    );
    let _ = entry;
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// **Control 2 -- offsets unchanged.** A real repository -- sealed history, so patches, blocks, blobs, ref states -- is checked entry
/// by entry: within each container, sorted by offset, every entry's offset equals the sum of the lengths of the records before it, the
/// first is 0, and the last ends exactly at the container's length; and `verify` finds nothing.
/// **Perturb:** `offset + 1` in `append_object_to_container`: red.
#[test]
fn every_index_entry_offset_is_the_sum_of_the_records_before_it_and_verify_is_clean() -> Result<()>
{
    let history = crate::test_gates::test_support::AnchoredHistory::standard("index-offsets", 30);
    let layout = &history.layout;
    let replay = crate::foundation::index::replay_index(layout)?;
    assert!(replay.entries.len() > 60, "fixture sanity: many objects");
    let mut by_container: std::collections::BTreeMap<String, Vec<(u64, u64)>> =
        std::collections::BTreeMap::new();
    for entry in &replay.entries {
        by_container
            .entry(format!("{:?}/{:?}", entry.object_type, entry.slot))
            .or_default()
            .push((entry.offset, entry.length));
    }
    assert!(
        by_container.len() >= 3,
        "fixture sanity: mixed object types"
    );
    for (container, mut records) in by_container {
        records.sort_unstable();
        let mut expected = 0_u64;
        for (offset, length) in &records {
            assert_eq!(
                *offset, expected,
                "{container}: an entry's offset is the sum of the records before it"
            );
            expected += length;
        }
        let object_type = replay
            .entries
            .iter()
            .find(|entry| format!("{:?}/{:?}", entry.object_type, entry.slot) == container)
            .map(|entry| entry.object_type)
            .expect("an entry");
        let file_len =
            std::fs::metadata(layout.container_slot_path(object_type, ContainerSlot::A))?.len();
        assert_eq!(
            expected, file_len,
            "{container}: the last record ends at the container's length"
        );
    }
    let verification = crate::verify_repository(layout)?;
    assert!(
        !verification.has_item_failure() && !verification.has_stage_failure(),
        "verify is clean: {verification:?}"
    );
    Ok(())
}

/// **Control 3 -- a torn tail counts in the length, exactly as the read counted it.** Garbage bytes appended to the end of a container
/// (what an interrupted append leaves) are part of the file; the next object's recorded offset is the container's **full** length,
/// torn bytes included. The same scenario ran on 0.47.0's code before this change and gave the same offset.
/// **Perturb:** take the length only up to the last complete frame (`offset` minus the garbage): red.
#[test]
fn a_torn_tail_counts_in_the_next_objects_offset() -> Result<()> {
    let root = crate::test_gates::test_support::unique_temp_dir("index-append-torn-tail");
    let layout = RepositoryLayout::init(root.clone())?;
    for index in 0..3 {
        append_object_to_container(
            &layout,
            ObjectType::Blob,
            &blob_envelope(&format!("before-{index}"), 300),
        )?;
    }
    let container = layout.container_slot_path(ObjectType::Blob, ContainerSlot::A);
    let mut file = std::fs::OpenOptions::new().append(true).open(&container)?;
    std::io::Write::write_all(&mut file, &[0xAB; 7])?;
    drop(file);
    let full_length = std::fs::metadata(&container)?.len();
    let entry =
        append_object_to_container(&layout, ObjectType::Blob, &blob_envelope("after", 300))?;
    assert_eq!(
        entry.offset, full_length,
        "the offset is the whole file's length, the 7 torn bytes included"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// Run `work` on a thread and wait at most `limit`: a regression that made an append **block** on a FIFO must fail this control, not
/// hang the suite.
fn within<T: Send + 'static>(
    limit: std::time::Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver.recv_timeout(limit).ok()
}

/// **Control 4 -- refusals unchanged.** A container replaced by a directory, by a symlink (to a real file, which must not be appended
/// to) and by a FIFO (which must never be blocked on) is refused, and a missing container is refused; each leaves the index empty.
/// **Perturb:** follow the final component (drop `OFlags::NOFOLLOW` from `open_existing_regular`): the symlink case goes red.
#[test]
fn an_append_to_a_container_that_is_not_a_regular_file_or_is_missing_is_refused() -> Result<()> {
    let attempt =
        |setup: &dyn Fn(&std::path::Path, &std::path::Path) -> Result<()>| -> Result<(bool, u64)> {
            let root = crate::test_gates::test_support::unique_temp_dir("index-append-refusals");
            let layout = RepositoryLayout::init(root.clone())?;
            let container = layout.container_slot_path(ObjectType::Blob, ContainerSlot::A);
            setup(&container, &root)?;
            let result = within(std::time::Duration::from_secs(10), {
                let layout = layout.clone();
                move || {
                    append_object_to_container(
                        &layout,
                        ObjectType::Blob,
                        &blob_envelope("refused", 300),
                    )
                    .is_err()
                }
            });
            let index_len = std::fs::metadata(layout.container_index_path())?.len();
            let _ = std::fs::remove_dir_all(&root);
            Ok((
                result.expect("the append returned (it did not block)"),
                index_len,
            ))
        };
    // A missing container.
    let (refused, index_len) = attempt(&|container, _| Ok(std::fs::remove_file(container)?))?;
    assert!(refused, "a missing container is refused");
    assert_eq!(index_len, 0, "and nothing is indexed");
    // A directory.
    let (refused, index_len) = attempt(&|container, _| {
        std::fs::remove_file(container)?;
        Ok(std::fs::create_dir(container)?)
    })?;
    assert!(refused, "a directory is refused");
    assert_eq!(index_len, 0);
    #[cfg(unix)]
    {
        // A symlink to a real file: refused, and the target is not appended to.
        let target = std::env::temp_dir().join(format!(
            "prikk-append-symlink-target-{}",
            std::process::id()
        ));
        std::fs::write(&target, b"target bytes")?;
        let (refused, index_len) = attempt(&|container, _| {
            std::fs::remove_file(container)?;
            Ok(std::os::unix::fs::symlink(&target, container)?)
        })?;
        assert!(refused, "a symlink at the final component is not followed");
        assert_eq!(index_len, 0);
        assert_eq!(
            std::fs::read(&target)?,
            b"target bytes",
            "the symlink's target was not appended to"
        );
        let _ = std::fs::remove_file(&target);
        // A FIFO: refused, never blocked on.
        let (refused, index_len) = attempt(&|container, _| {
            std::fs::remove_file(container)?;
            let status = std::process::Command::new("mkfifo")
                .arg(container)
                .status()?;
            assert!(status.success(), "mkfifo");
            Ok(())
        })?;
        assert!(refused, "a FIFO is refused");
        assert_eq!(index_len, 0);
    }
    Ok(())
}

// ---- The sweep's one in-round fix (S-2): an object read reads its record, not its container -------------------------------------

/// **An object read reads its record, not its container.** Forty blobs are appended; reading one back through
/// `read_object_envelope_at` reads exactly its frame header and its frame -- `FRAME_HEADER_LEN + length` bytes of the container -- and
/// returns the envelope that was written. (It used to read all forty records to decode one.)
/// **Perturb:** read the whole container in `read_object_envelope_at` again: the byte count goes red.
#[test]
fn an_object_read_reads_its_record_and_not_its_container() -> Result<()> {
    let root = crate::test_gates::test_support::unique_temp_dir("index-read-one-record");
    let layout = RepositoryLayout::init(root.clone())?;
    let relative = container_relative(&layout, ObjectType::Blob);
    let mut entries = Vec::new();
    let mut written = Vec::new();
    for index in 0..40 {
        let envelope = blob_envelope(&format!("blob-{index}"), 4096);
        entries.push(append_object_to_container(
            &layout,
            ObjectType::Blob,
            &envelope,
        )?);
        written.push(envelope);
    }
    let container_len =
        std::fs::metadata(layout.container_slot_path(ObjectType::Blob, ContainerSlot::A))?.len();
    let entry = entries[20];
    crate::foundation::fsutil::read_tally::reset();
    let read = super::read_object_envelope_at(&layout, &entry)?;
    assert_eq!(read, written[20], "the envelope that was written");
    let read_bytes = crate::foundation::fsutil::read_tally::bytes_read(&relative);
    assert_eq!(
        read_bytes,
        container::FRAME_HEADER_LEN as u64 + entry.length,
        "exactly the frame header, then the frame -- of a {container_len}-byte container"
    );
    assert!(
        read_bytes * 20 < container_len,
        "a small fraction of the container"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// **Object-read errors read as they did.** A frame damaged in its body (checksum), a frame with a bad magic, an entry whose offset
/// lands past the container's end or inside its last header, and a missing container each give the message they gave when the whole
/// container was read: the same scenarios were run on the code before this change and gave these strings.
/// **Perturb:** report the window's offset (0) instead of the container's in `decode_container_record_in_window`'s messages: the
/// checksum case goes red.
#[test]
fn object_read_errors_name_the_containers_offsets_as_they_always_did() -> Result<()> {
    let root = crate::test_gates::test_support::unique_temp_dir("index-read-errors");
    let layout = RepositoryLayout::init(root.clone())?;
    let mut entries = Vec::new();
    for index in 0..6 {
        entries.push(append_object_to_container(
            &layout,
            ObjectType::Blob,
            &blob_envelope(&format!("blob-{index}"), 500),
        )?);
    }
    let container = layout.container_slot_path(ObjectType::Blob, ContainerSlot::A);
    let message = |entry: &super::IndexEntry| -> String {
        super::read_object_envelope_at(&layout, entry)
            .expect_err("the read fails")
            .to_string()
    };
    // Past the end, and inside the last header.
    let length = std::fs::metadata(&container)?.len();
    let mut beyond = entries[5];
    beyond.offset = length;
    assert!(
        message(&beyond).contains("names an offset past its container's end"),
        "{}",
        message(&beyond)
    );
    let mut torn = entries[5];
    torn.offset = length - 10;
    assert!(
        message(&torn).contains("names an offset past its container's end"),
        "{}",
        message(&torn)
    );
    // A body byte flipped in record 3: checksum mismatch at the *container's* offset.
    let mut bytes = std::fs::read(&container)?;
    let target = entries[3].offset as usize;
    bytes[target + container::FRAME_HEADER_LEN + 5] ^= 0xFF;
    // A bad magic at record 4.
    let bad_magic = entries[4].offset as usize;
    bytes[bad_magic] ^= 0xFF;
    std::fs::write(&container, &bytes)?;
    assert_eq!(
        message(&entries[3]),
        format!(
            "integrity error: container record at offset {} failed to validate: container checksum mismatch at byte offset {}",
            entries[3].offset, entries[3].offset
        )
    );
    let bad = message(&entries[4]);
    assert!(
        bad.contains(&format!(
            "container record at offset {} failed to validate",
            entries[4].offset
        )),
        "{bad}"
    );
    // A missing container.
    std::fs::remove_file(&container)?;
    assert!(
        message(&entries[0]).contains("which does not exist"),
        "{}",
        message(&entries[0])
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// **The ranged read itself**: `len` bytes from `offset`; fewer where the file ends; none at or past the end; `None` for a missing
/// file; a directory and a symlink are refused, as for a whole read.
#[test]
fn a_ranged_read_returns_the_range_and_refuses_what_a_whole_read_refuses() -> Result<()> {
    use crate::foundation::fsutil::read_file_range_if_exists;
    let root = crate::test_gates::test_support::unique_temp_dir("index-ranged-read");
    let layout = RepositoryLayout::init(root.clone())?;
    let mutation = layout.repository_mutation_root();
    std::fs::write(layout.root().join(".prikk/ranged.bin"), b"0123456789")?;
    let relative = std::path::Path::new("ranged.bin");
    assert_eq!(
        read_file_range_if_exists(mutation, relative, 2, 4)?,
        Some(b"2345".to_vec())
    );
    assert_eq!(
        read_file_range_if_exists(mutation, relative, 6, 100)?,
        Some(b"6789".to_vec())
    );
    assert_eq!(
        read_file_range_if_exists(mutation, relative, 10, 4)?,
        Some(Vec::new())
    );
    assert_eq!(
        read_file_range_if_exists(mutation, relative, 500, 4)?,
        Some(Vec::new())
    );
    // **A length read from a damaged header must not size an allocation** (Addendum 1 §1a): asked for `usize::MAX / 2` bytes of a
    // ten-byte file, the read returns the ten bytes.
    assert_eq!(
        read_file_range_if_exists(mutation, relative, 0, usize::MAX / 2)?,
        Some(b"0123456789".to_vec()),
        "clamped to the file before anything is allocated"
    );
    assert_eq!(
        read_file_range_if_exists(mutation, relative, 4, usize::MAX / 2)?,
        Some(b"456789".to_vec())
    );
    assert_eq!(
        read_file_range_if_exists(mutation, std::path::Path::new("nothing.bin"), 0, 4)?,
        None
    );
    std::fs::create_dir(layout.root().join(".prikk/a-directory"))?;
    assert!(
        read_file_range_if_exists(mutation, std::path::Path::new("a-directory"), 0, 4).is_err()
    );
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(
            layout.root().join(".prikk/ranged.bin"),
            layout.root().join(".prikk/a-link"),
        )?;
        assert!(
            read_file_range_if_exists(mutation, std::path::Path::new("a-link"), 0, 4).is_err(),
            "a symlink at the final component is not followed"
        );
    }
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

// ---- RFC 102 append-length round, site C: the index tail is read, not the index -----------------------------------------------

/// What the tail replay did before this round, kept here as the reference: the whole file, decoded from `start`.
fn whole_read_tail_reference(
    layout: &RepositoryLayout,
    start: u64,
) -> Result<(super::IndexReplay, u64)> {
    let Ok(bytes) = std::fs::read(layout.container_index_path()) else {
        return Ok((
            super::IndexReplay {
                entries: Vec::new(),
                trailing_partial_bytes: 0,
                record_outcomes: Vec::new(),
            },
            0,
        ));
    };
    if bytes.len() as u64 <= start {
        return Ok((
            super::decode_index_records(&bytes, bytes.len())?,
            bytes.len() as u64,
        ));
    }
    let replay = super::decode_index_records(&bytes, usize::try_from(start).expect("fits"))?;
    let extent = (bytes.len() - replay.trailing_partial_bytes) as u64;
    Ok((replay, extent))
}

/// The production tail primitive ([`super::replay_index_tail_verified`], no canary) under the edge cases the whole-file decode had: a file
/// no longer than the start offset gives no entries and its own length as the extent; a missing file gives `(empty, 0)`.
fn tail_with_extent(layout: &RepositoryLayout, start: u64) -> Result<(super::IndexReplay, u64)> {
    let observed = super::stat_index_file(layout)?;
    if observed.size <= start {
        let empty = super::IndexReplay {
            entries: Vec::new(),
            trailing_partial_bytes: 0,
            record_outcomes: Vec::new(),
        };
        return Ok((empty, observed.size));
    }
    match super::replay_index_tail_verified(layout, start, observed, &[])? {
        super::VerifiedTail::Tail(replay, extent) => Ok((replay, extent)),
        super::VerifiedTail::NotTheSameFile => Err(prikk_error::PrikkError::Integrity(
            "not the same file".to_string(),
        )),
    }
}

/// **Control -- the tail read equals the whole-file decode.** Over a run of appends across every kind of container, then with a torn
/// index tail (the last frame cut short), a damaged frame (one flipped byte in a frame's checksummed body), a file cut short of
/// the start offset, and a missing index: for **every** record-boundary start offset, `replay_index_tail_verified` returns the same
/// entries, `trailing_partial_bytes`, record outcomes (each offset and each message the file's, not the tail's) and extent as decoding
/// the whole file from that offset did. The damaged case is compared by its `Err`/outcome shape too.
/// **Perturb:** decode with `base = 0` (offsets and messages relative to the tail): every case with a start offset above zero goes red;
/// shift the returned extent by one: red.
#[test]
fn the_index_tail_read_equals_the_whole_file_decode_at_every_start_offset() -> Result<()> {
    let root = crate::test_gates::test_support::unique_temp_dir("index-tail-equals-whole");
    let layout = RepositoryLayout::init(root.clone())?;
    fixed_append_run(&layout)?;
    let index_path = layout.container_index_path();
    let intact = std::fs::read(&index_path)?;
    let whole = super::decode_index_records(&intact, 0)?;
    let mut starts: Vec<u64> = whole
        .record_outcomes
        .iter()
        .map(|outcome| outcome.offset as u64)
        .collect();
    starts.push(intact.len() as u64);
    assert!(starts.len() > 10, "the run gives a real index");

    let compare = |label: &str| -> Result<()> {
        let on_disk_length = std::fs::metadata(&index_path).map_or(0, |meta| meta.len());
        let mut starts = starts.clone();
        starts.push(on_disk_length + 1); // beyond the end
        for start in starts {
            let reference = whole_read_tail_reference(&layout, start);
            let tail = tail_with_extent(&layout, start);
            match (reference, tail) {
                (Ok(expected), Ok(found)) => {
                    assert_eq!(found, expected, "{label}: start {start}");
                }
                (Err(_), Err(_)) => {}
                (expected, found) => panic!(
                    "{label}: start {start}: reference {:?} vs tail {:?}",
                    expected.map(|(replay, extent)| (replay.entries.len(), extent)),
                    found.map(|(replay, extent)| (replay.entries.len(), extent)),
                ),
            }
        }
        Ok(())
    };

    compare("intact")?;

    // A torn tail: the last frame cut short by a few bytes, and by all but one byte.
    for cut in [1_usize, 20, 90] {
        std::fs::write(&index_path, &intact[..intact.len() - cut])?;
        compare(&format!("torn by {cut}"))?;
    }
    let torn = tail_with_extent(&layout, starts[starts.len() - 3])?;
    assert!(
        torn.0.trailing_partial_bytes > 0,
        "fixture sanity: the torn case really has a torn tail"
    );

    // A damaged frame: one byte flipped inside a middle frame.
    let mut damaged = intact.clone();
    let middle = starts[starts.len() / 2] as usize;
    damaged[middle + 60] ^= 0xff;
    std::fs::write(&index_path, &damaged)?;
    compare("damaged middle frame")?;
    let (damaged_tail, _) = tail_with_extent(&layout, starts[starts.len() / 2 - 1])?;
    assert!(
        damaged_tail.has_item_failure(),
        "fixture sanity: the damaged case is seen as damaged"
    );
    let named = damaged_tail
        .record_outcomes
        .iter()
        .find_map(|outcome| match &outcome.status {
            super::IndexRecordStatus::Failed { message } => Some((outcome.offset, message.clone())),
            _ => None,
        })
        .expect("a failed outcome");
    assert_eq!(
        named.0, middle,
        "the failed outcome names the file's offset"
    );
    assert!(
        named.1.contains(&format!("byte offset {middle}")),
        "and its message names the file's offset too: {}",
        named.1
    );

    // A file cut short of the start offset takes the path it always took.
    std::fs::write(&index_path, &intact[..starts[3] as usize])?;
    compare("shorter than the start")?;
    let (empty, extent) = tail_with_extent(&layout, starts[5])?;
    assert!(empty.entries.is_empty() && empty.record_outcomes.is_empty());
    assert_eq!(extent, starts[3], "its own length is the extent");

    // No index at all.
    std::fs::remove_file(&index_path)?;
    compare("missing")?;
    let (none, extent) = tail_with_extent(&layout, 0)?;
    assert!(none.entries.is_empty());
    assert_eq!(extent, 0);
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

// ---- Handoff §1.3: no change to any output ----------------------------------------------------------------------------------

/// A fixed, deterministic run of appends across every kind of container the store has: the index entries and the containers it writes.
fn fixed_append_run(layout: &RepositoryLayout) -> Result<()> {
    let mut sequence: Vec<(ObjectType, ObjectEnvelope)> = Vec::new();
    for index in 0..4 {
        sequence.push((
            ObjectType::Blob,
            blob_envelope(&format!("blob-{index}"), 100 + 400 * index),
        ));
    }
    for label in ["p1", "p2", "p3"] {
        sequence.push((ObjectType::Patch, normal_patch_envelope(label)?));
    }
    for index in 0..2 {
        sequence.push((
            ObjectType::Block,
            ObjectEnvelope::unsigned(ObjectType::Block, 2, format!("block-{index}").into_bytes()),
        ));
        sequence.push((
            ObjectType::RefState,
            ObjectEnvelope::unsigned(
                ObjectType::RefState,
                1,
                format!("ref-state-{index}").into_bytes(),
            ),
        ));
    }
    sequence.push((
        ObjectType::Tag,
        ObjectEnvelope::unsigned(ObjectType::Tag, 1, b"a tag".to_vec()),
    ));
    sequence.push((ObjectType::Blob, blob_envelope("blob-last", 1000)));
    for (object_type, envelope) in &sequence {
        append_object_to_container(layout, *object_type, envelope)?;
    }
    Ok(())
}

/// **No output changes** (handoff §1.3): the same fixed run of appends writes byte-identical index and containers to what the code
/// before this round wrote (the digests below were produced by 0.47.0's `append_object_to_container`, whole-container read and all, on
/// this run), so an index entry's object id, type, slot, offset, length and checksum are unchanged.
/// **Perturb:** `offset + 1`: red.
#[test]
fn a_fixed_run_of_appends_writes_the_same_index_and_containers_as_before() -> Result<()> {
    let root = crate::test_gates::test_support::unique_temp_dir("index-fixed-run");
    let layout = RepositoryLayout::init(root.clone())?;
    fixed_append_run(&layout)?;
    let digest = |path: std::path::PathBuf| -> Result<String> {
        Ok(prikk_hash::to_hex(&prikk_hash::sha256(&std::fs::read(
            path,
        )?)))
    };
    let mut found = vec![("index".to_string(), digest(layout.container_index_path())?)];
    for object_type in [
        ObjectType::Blob,
        ObjectType::Patch,
        ObjectType::Block,
        ObjectType::RefState,
        ObjectType::Tag,
    ] {
        found.push((
            format!("{object_type}"),
            digest(layout.container_slot_path(object_type, ContainerSlot::A))?,
        ));
    }
    // Produced by the code before this round (`append_object_to_container` reading the whole container for its offset).
    let expected = [
        (
            "index",
            "5da3f04d1ef17074492bdaa1bd125d09ee2af762d3d26dedab1755ff6d7ee74f",
        ),
        (
            "blob",
            "6a9308889ddda362fe6b73d1bb83b54646627ad13d96c05212e4896960225153",
        ),
        (
            "patch",
            "fe7c104d9d89cd0b7548ef34b4634836901eb57f1cc27f7c4fb3011c26f931ad",
        ),
        (
            "block",
            "9ecf138543ee42cb07a80c1d4ac1302cc525ffffb27bfd8f5209fbef3fe8ed96",
        ),
        (
            "ref-state",
            "72e6629821240cbb178096c7457a6fc8d1f70a02d8864fb8a81cb293c8fab009",
        ),
        (
            "tag",
            "7b229168c2ddbc3ad72b5d7031f345a481f5720804cc24c7fa03ee111400ac95",
        ),
    ];
    let found: Vec<(&str, &str)> = found
        .iter()
        .map(|(name, digest)| (name.as_str(), digest.as_str()))
        .collect();
    assert_eq!(
        found, expected,
        "the index and every container are byte-identical to what the code before this round wrote"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

/// **A damaged header, or a disagreeing index length, is an integrity error and never an allocation** (Addendum 1 §1b). Three records:
/// one whose header claims a body of 2^62 bytes, one whose index entry records a length one byte too long, and one one byte too short.
/// Each read returns an `Integrity` error that names the object id and the container's offset, **before the frame is read**.
/// **Perturb:** drop the length comparison in `read_object_envelope_at`: the two disagreeing cases read successfully (or fail with the
/// wrong message) and this goes red. (Dropping the reader's clamp is shown red by the ranged-read control above; it aborts.)
#[test]
fn a_frame_that_claims_another_length_than_the_index_recorded_is_an_integrity_error() -> Result<()>
{
    let root = crate::test_gates::test_support::unique_temp_dir("index-read-claims-length");
    let layout = RepositoryLayout::init(root.clone())?;
    let mut entries = Vec::new();
    for index in 0..3 {
        entries.push(append_object_to_container(
            &layout,
            ObjectType::Blob,
            &blob_envelope(&format!("blob-{index}"), 500),
        )?);
    }
    let container = layout.container_slot_path(ObjectType::Blob, ContainerSlot::A);
    let mut bytes = std::fs::read(&container)?;
    // Record 0: the header's body length (big-endian u64 at bytes 10..18 of the frame) is 2^62.
    let at = entries[0].offset as usize + 10;
    bytes[at..at + 8].copy_from_slice(&(1_u64 << 62).to_be_bytes());
    std::fs::write(&container, &bytes)?;
    let message = |entry: &super::IndexEntry| -> String {
        super::read_object_envelope_at(&layout, entry)
            .expect_err("the read is refused")
            .to_string()
    };
    for (label, entry) in [
        ("a header claiming 2^62 bytes", entries[0]),
        (
            "an index entry one byte too long",
            super::IndexEntry {
                length: entries[1].length + 1,
                ..entries[1]
            },
        ),
        (
            "an index entry one byte too short",
            super::IndexEntry {
                length: entries[2].length - 1,
                ..entries[2]
            },
        ),
    ] {
        let text = message(&entry);
        assert!(
            text.starts_with("integrity error: container record at offset "),
            "{label}: {text}"
        );
        assert!(
            text.contains(&format!("offset {} for {}", entry.offset, entry.object_id)),
            "{label}: {text}"
        );
        assert!(text.contains("claims a frame of"), "{label}: {text}");
    }
    // The undamaged record still reads.
    assert!(super::read_object_envelope_at(&layout, &entries[2]).is_ok());
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

// ---- RFC 160 F3: `--repair-index` reads containers under the one rule ---------------------------------------------------------

/// **`--repair-index` indexes the sound frames behind a damaged one.** A blob container holding a frame whose length field claims 2^62
/// and, behind it, two sound frames: the rebuild reads the container under the torn-tail rule (a partial frame with a sound frame
/// behind it is damage, not a tail), so both sound objects are indexed. Before the rule the damaged frame swallowed them as a "torn
/// tail" and the rebuilt index silently lacked both.
/// **Perturb:** the old classification (`sound_frame_after_partial` -> `None`): the rebuilt index is empty and this goes red.
#[test]
fn the_index_rebuild_indexes_the_sound_frames_behind_a_damaged_one() -> Result<()> {
    let root = crate::test_gates::test_support::unique_temp_dir("index-rebuild-behind-damage");
    let layout = RepositoryLayout::init(root.clone())?;
    let damaged =
        container::encode_container_record(ObjectType::Blob, &blob_envelope("damaged", 100))?;
    let mut hostile = damaged.clone();
    hostile[10..18].copy_from_slice(&(1_u64 << 62).to_be_bytes());
    let one = blob_envelope("sound one", 100);
    let two = blob_envelope("sound two", 100);
    let mut bytes = hostile;
    bytes.extend_from_slice(&container::encode_container_record(ObjectType::Blob, &one)?);
    bytes.extend_from_slice(&container::encode_container_record(ObjectType::Blob, &two)?);
    std::fs::write(
        layout.container_slot_path(ObjectType::Blob, ContainerSlot::A),
        &bytes,
    )?;

    let rebuilt = rebuild_index_from_containers(&layout)?;
    let ids: std::collections::BTreeSet<_> = rebuilt.iter().map(|entry| entry.object_id).collect();
    assert!(
        ids.contains(&one.object_id()),
        "the first sound frame behind the damage is indexed"
    );
    assert!(ids.contains(&two.object_id()), "and the second");
    assert_eq!(rebuilt.len(), 2, "and the damaged frame is not");
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

// ---- 0.59.0 P5b1a: the record reaches the file in two pieces, and the store recovers from a cut at every byte --------------------

/// **An object's record is appended in its two pieces and the file holds the single-buffer bytes; cut at any byte, the store's own
/// index rebuild indexes the records before it and nothing of the cut.** Three blobs through the real append path (`writev` on Linux
/// and macOS): the container is byte-for-byte the three single-buffer encodings, each index entry names the offset and length of its
/// own record. Then the third record is cut at every byte (a power loss part way through its one write) and the rebuild is run over
/// each: the two sound records and no more, never an error.
/// **Perturb:** the body appended twice, or a header without its checksum, makes the container differ from the encodings.
#[test]
fn an_appended_record_is_the_single_buffer_bytes_and_a_cut_at_any_byte_is_recovered() -> Result<()>
{
    let root = crate::test_gates::test_support::unique_temp_dir("index-two-piece-append");
    let layout = RepositoryLayout::init(root.clone())?;
    let envelopes = [
        blob_envelope("one", 300),
        blob_envelope("two", 5),
        blob_envelope("three", 70_000),
    ];
    let mut expected = Vec::new();
    for envelope in &envelopes {
        let entry = append_object_to_container(&layout, ObjectType::Blob, envelope)?;
        let bytes = container::encode_container_record(ObjectType::Blob, envelope)?;
        assert_eq!(
            entry.offset,
            expected.len() as u64,
            "the offset is the length before the append"
        );
        assert_eq!(
            entry.length,
            bytes.len() as u64,
            "the length is the whole record"
        );
        expected.extend_from_slice(&bytes);
    }
    let path = layout.container_slot_path(ObjectType::Blob, ContainerSlot::A);
    assert_eq!(
        std::fs::read(&path)?,
        expected,
        "the container is the three single-buffer encodings"
    );

    let third = container::encode_container_record(ObjectType::Blob, &envelopes[2])?;
    let prior = &expected[..expected.len() - third.len()];
    let sound: std::collections::BTreeSet<_> = envelopes[..2]
        .iter()
        .map(ObjectEnvelope::object_id)
        .collect();
    // Every cut of a small record; every 997th byte of the large one would prove no more than its first and last 300 do.
    let cuts: Vec<usize> = (0..third.len())
        .filter(|cut| *cut < 300 || *cut + 300 >= third.len() || cut % 997 == 0)
        .collect();
    for cut in cuts {
        let mut torn = prior.to_vec();
        torn.extend_from_slice(&third[..cut]);
        std::fs::write(&path, &torn)?;
        let ids: std::collections::BTreeSet<_> = rebuild_index_from_containers(&layout)?
            .iter()
            .map(|entry| entry.object_id)
            .collect();
        assert_eq!(
            ids, sound,
            "cut {cut}: the sound records and nothing of the cut"
        );
    }
    std::fs::write(&path, &expected)?;
    assert_eq!(
        rebuild_index_from_containers(&layout)?.len(),
        3,
        "the whole record is indexed"
    );
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}

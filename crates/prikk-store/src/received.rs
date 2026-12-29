//! Received (imported) ref bookkeeping — DC-78 §D4's distinct `remotes/` namespace.
//!
//! A received ref is deliberately **not** a `refs/by-id/` pointer. `refs/by-id/`'s own consistency
//! check (a RefState object's embedded `ref_name` must equal its pointer's declared name — enforced
//! by `refs/verify/scan.rs`) cannot be satisfied by a renamed local identifier: the RefState object
//! keeps the *origin's own* embedded ref name (its content-addressed identity and signature would be
//! invalidated by editing it), so a pointer declaring `remotes/heads/main` could never agree with a
//! payload that says `heads/main`. Storing received refs under their own key, in their own small
//! index format, sidesteps that conflict entirely rather than patching the check to allow it — the
//! latter would be new verification-path surface, which §D6 rules out.
//!
//! `verify_repository` reads this index in its `ReceivedRefs` stage, which replays the index and checks each
//! pointer's RefState, target, attestations and previous state (`verify.rs`, the `ReceivedRefs` stage). Every
//! object a received pointer leads to (RefState, Block, Patch, Blob, Attestation) is an ordinary object-store
//! entry, also checked by the type-based object scan.
//!
//! RFC 102 Stage 5, design-v1.md §14/Step 0 item 2: backed by `received_index.rs`'s shared, append-
//! only, last-entry-wins container (the refs container+pointer-index pattern, applied here because a
//! received ref's own name doesn't exist at `init` either — the same architecturally-forced shape
//! Stage 4 hit with refs). Replaced the old one-file-per-ref directory entirely, not layered on top of
//! it.
//!
//! RFC 131 §2.2a ruling (b): the `received` name family. This module's own bare name is the
//! family's, so it is the group's root; `received_index` is its child, below.

pub(crate) mod received_index;
pub(crate) mod remove;

use prikk_error::{PrikkError, Result};
use prikk_object::ObjectId;

use crate::foundation::layout::{RepositoryLayout, ref_name_key_bytes};
use crate::received::received_index::{
    ReceivedIndexEntry, append_received_index_entry,
    append_received_index_entry_after_the_tail_check, list_resolved_received_entries,
    lookup_received_index_entry,
};

/// One received ref pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedPointer {
    /// Local logical name, always `remotes/<origin ref name>`.
    pub ref_name: String,
    /// The received tip's RefState object id.
    pub ref_state_id: ObjectId,
}

/// Validate a received ref name: the reserved `remotes/` namespace, required rather than rejected
/// (the mirror image of `validate_local_branch_ref`/`validate_local_tag_ref`, which reject it).
pub fn validate_received_ref(ref_name: &str) -> Result<()> {
    if ref_name.is_empty() {
        return Err(PrikkError::InvalidName(
            "ref name must not be empty".to_string(),
        ));
    }
    if !ref_name.starts_with("remotes/") {
        return Err(PrikkError::InvalidName(format!(
            "ref {ref_name} is not a received ref; expected remotes/<name>"
        )));
    }
    let rest = &ref_name["remotes/".len()..];
    if rest.is_empty() {
        return Err(PrikkError::InvalidName(
            "received ref must include a name after remotes/".to_string(),
        ));
    }
    if ref_name.chars().any(|ch| ch == '\0' || ch.is_control()) {
        return Err(PrikkError::InvalidName(format!(
            "ref {ref_name} contains a forbidden control character"
        )));
    }
    if rest.starts_with('/') || rest.ends_with('/') || rest.contains("//") {
        return Err(PrikkError::InvalidName(format!(
            "received ref {ref_name} contains an empty path component"
        )));
    }
    if rest
        .split('/')
        .any(|component| component == "." || component == "..")
    {
        return Err(PrikkError::InvalidName(format!(
            "received ref {ref_name} contains a traversal component"
        )));
    }
    Ok(())
}

/// Write (or overwrite) a received ref's pointer. Each import replaces the prior received state for
/// that name outright — there is no CAS and no merge between two received histories under one name;
/// D4 explicitly leaves remote-tracking-ref semantics out of scope, so a re-import is simply "this is
/// what I have now," and turning that into real local history remains the operator's own deliberate
/// merge, using machinery that already exists. Never checks for an existing entry first — matching
/// `append_received_index_entry`'s own reasoning, "last entry wins" already makes a duplicate
/// harmless and there is no CAS to enforce here.
pub(crate) fn write_received_pointer(
    layout: &RepositoryLayout,
    ref_name: &str,
    ref_state_id: ObjectId,
) -> Result<()> {
    validate_received_ref(ref_name)?;
    // 0.58.0 P2b: the received pointer is what makes an import's objects visible; check the held directories first.
    layout.repository_mutation_root().check_held_directories()?;
    append_received_index_entry(
        layout,
        &ReceivedIndexEntry {
            ref_name_key: ref_name_key_bytes(ref_name),
            ref_name: ref_name.to_string(),
            ref_state_id,
        },
    )
}

/// As [`write_received_pointer`], for a test that needs to construct a received pointer directly --
/// without a real `sync accept`/`bundle import`/`archive import` round trip, which each apply their
/// own validation on the way in and so cannot be used to reach every shape the received-ref *reader*
/// (`verify_received_ref_state`) must still classify correctly. Re-exported at the crate root under
/// `feature = "test-support"` so `prikk-cli`'s own tests can call it.
#[cfg(feature = "test-support")]
pub fn write_received_pointer_for_test(
    layout: &RepositoryLayout,
    ref_name: &str,
    ref_state_id: ObjectId,
) -> Result<()> {
    write_received_pointer(layout, ref_name, ref_state_id)
}

/// As [`write_received_pointer`], but checked -- not assumed -- against a caller-supplied
/// [`crate::lock::ContainerLockGuard`] that must already hold `ReceivedIndex` (RFC 155 Part I-B2,
/// review `rfc155-impl-IB-review-v1` finding IB1(a)): `append_received_index_entry` itself never
/// acquires this lock -- every one of its other callers (`bundle_import`) already holds it
/// continuously across the whole operation, the same pattern `archive::import`'s stage 3 now also
/// follows. This wrapper exists so stage 3's own call site states that contract explicitly, the same
/// shape `write_object_under_held_lock`/`publish_under_held_lock` already check for their own
/// containers, rather than relying on it silently.
pub(crate) fn write_received_pointer_under_held_lock(
    layout: &RepositoryLayout,
    ref_name: &str,
    ref_state_id: ObjectId,
    guard: &crate::lock::ContainerLockGuard,
) -> Result<()> {
    if !guard.holds(crate::foundation::layout::LockableContainer::ReceivedIndex) {
        return Err(PrikkError::lock_conflict(
            "write_received_pointer_under_held_lock was called without the received-index lock \
             actually held -- refusing rather than writing unsynchronized"
                .to_string(),
        ));
    }
    // The caller made the tail check under this same hold before its first write (see `append_received_index_entry_after_the_tail_check`).
    validate_received_ref(ref_name)?;
    layout.repository_mutation_root().check_held_directories()?;
    append_received_index_entry_after_the_tail_check(
        layout,
        &ReceivedIndexEntry {
            ref_name_key: ref_name_key_bytes(ref_name),
            ref_name: ref_name.to_string(),
            ref_state_id,
        },
    )
}

/// Read a received ref's current pointer, if one has been imported.
pub fn read_received_pointer(
    layout: &RepositoryLayout,
    ref_name: &str,
) -> Result<Option<ReceivedPointer>> {
    validate_received_ref(ref_name)?;
    let key = ref_name_key_bytes(ref_name);
    Ok(lookup_received_index_entry(layout, key)?.map(ReceivedPointer::from))
}

/// Enumerate every received ref pointer, sorted by name — the received-namespace counterpart of
/// `RefStore::list_ref_pointers`.
pub fn list_received_pointers(layout: &RepositoryLayout) -> Result<Vec<ReceivedPointer>> {
    let mut pointers: Vec<ReceivedPointer> = list_resolved_received_entries(layout)?
        .into_iter()
        .map(ReceivedPointer::from)
        .collect();
    pointers.sort_by(|left, right| left.ref_name.cmp(&right.ref_name));
    Ok(pointers)
}

impl From<ReceivedIndexEntry> for ReceivedPointer {
    fn from(entry: ReceivedIndexEntry) -> Self {
        Self {
            ref_name: entry.ref_name,
            ref_state_id: entry.ref_state_id,
        }
    }
}

// Repository mutation is implemented on Linux, macOS and Windows (`platform-support.md`); tests that
// need a Linux-only, Unix-only or directory-sync mechanism carry their own narrower gate.
#[cfg(test)]
mod tests;

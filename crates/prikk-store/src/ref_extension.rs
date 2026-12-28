//! 0.65.0 Series 3 (A1): **may this ref be extended?** One question, one sentence, asked by every writer before its first write.
//!
//! A closed branch stays closed until `prikk branch reopen` opens it: no writer opens it by the way (before 0.65.0 a `seal`, a `merge --into` and a
//! `sync seal` each published an open RefState over a closed one, and `commit --ref` queued onto it). **The check reads the RefState the writer's own
//! publication will expect** (its compare-and-swap), so a close between the check and the write loses the swap instead of publishing onto a closed
//! branch; and the publication holds the same rule as a backstop for any writer that forgot to ask (`refs::publication`, A2).
//!
//! The sentence is one, and it names the way: *`heads/x` is closed; `prikk branch reopen heads/x` opens it again*. Its `refusal-v1` id is
//! [`BRANCH_CLOSED_REFUSAL`].

use prikk_error::{PrikkError, RefusalKind, Result};
use prikk_object::{ObjectType, RefStatePayload};

use crate::foundation::layout::RepositoryLayout;
use crate::object_store::ObjectReader;

/// The `refusal-v1` id of every refusal of a writer onto a closed branch.
pub const BRANCH_CLOSED_REFUSAL: &str = "branch-closed";

/// The clause every refusal of a closed branch ends in, naming the way out.
#[must_use]
pub fn reopen_clause(ref_name: &str) -> String {
    format!("`prikk branch reopen {ref_name}` opens it again")
}

/// The refusal of a writer onto the closed branch `ref_name`.
#[must_use]
pub fn branch_closed_refusal(ref_name: &str) -> PrikkError {
    PrikkError::Refusal {
        kind: RefusalKind::Named {
            id: BRANCH_CLOSED_REFUSAL,
        },
        message: format!("{ref_name} is closed; {}", reopen_clause(ref_name)),
    }
}

/// `Ok` when `state` (the RefState a writer's publication will expect) is open, the refusal when it is closed.
///
/// # Errors
/// [`branch_closed_refusal`] for a closed RefState.
pub fn ensure_ref_may_be_extended(ref_name: &str, state: &RefStatePayload) -> Result<()> {
    if state.closed {
        return Err(branch_closed_refusal(ref_name));
    }
    Ok(())
}

/// **A2, the invariant at the publication** (0.65.0 Series 3): an open RefState that follows a closed one **keeps its target and takes the next sequence.**
/// That is exactly a reopen, which changes nothing but the flag; any other open-after-closed publication is a writer that forgot [`ensure_ref_may_be_extended`],
/// and is refused with the same id. Called from `publish_body`'s `Ready` arm, beside the compare-and-swap and under the ref's lock; a publication that only
/// finishes a RefState the pointer already leads with (`ref complete`, a seal's own retry) states nothing new and is not asked.
///
/// A predecessor this repository cannot read is not this check's to refuse: the compare-and-swap and the classification beside it speak for it.
///
/// # Errors
/// [`branch_closed_refusal`] for an open, moved successor of a closed RefState.
pub(crate) fn ensure_closed_stays_closed(
    layout: &RepositoryLayout,
    ref_name: &str,
    expected_previous_ref_state_id: Option<prikk_object::ObjectId>,
    ref_state: &prikk_object::ObjectEnvelope,
) -> Result<()> {
    let Some(expected) = expected_previous_ref_state_id else {
        return Ok(());
    };
    let next =
        RefStatePayload::decode_canonical(&ref_state.canonical_payload, ref_state.schema_version)?;
    if next.closed {
        return Ok(());
    }
    // 0.72.0 Series 2: through a snapshot, not a fresh `FileObjectStore`. A fresh store decodes the whole object index for this one lookup, and a publication of N states
    // (an adopting import) asked it N times of an index that grows with N: 4 times the bytes for each doubling. A snapshot opened under the locks the publication already
    // holds starts from the copy of the index the hold keeps (`object_store::index_snapshot`: one `stat`, and a decode of only what was appended since), and from the whole
    // file whenever that copy cannot be shown current (always, on Windows, which has no file identity to keep it by) -- the same index, the same answer, and the same refusal for a damaged one. Nothing is written.
    let Some(previous_envelope) = crate::object_store::ObjectReadSnapshot::open(layout)?
        .read_typed(expected, ObjectType::RefState)?
    else {
        return Ok(());
    };
    let previous = RefStatePayload::decode_canonical(
        &previous_envelope.canonical_payload,
        previous_envelope.schema_version,
    )?;
    if previous.closed
        && (next.target_object_id != previous.target_object_id
            || previous.update_seq.checked_add(1) != Some(next.update_seq))
    {
        return Err(branch_closed_refusal(ref_name));
    }
    Ok(())
}

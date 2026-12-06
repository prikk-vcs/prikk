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
use crate::refs::RefStore;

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

/// [`ensure_ref_may_be_extended`] for a writer that publishes nothing itself (`commit` and `rollback-draft` queue): the ref's current RefState, read now.
/// A ref that has no RefState yet (an unborn branch) may be extended.
///
/// # Errors
/// The refusal for a closed branch, or the read's own error.
pub fn ensure_ref_not_closed(layout: &RepositoryLayout, ref_name: &str) -> Result<()> {
    let Some(ref_state_id) = RefStore::new(layout.clone()).read_current_ref_state_id(ref_name)?
    else {
        return Ok(());
    };
    let envelope = crate::FileObjectStore::new(layout.clone())
        .read_typed(ref_state_id, ObjectType::RefState)?
        .ok_or_else(|| crate::refs::missing_ref_state(Some(ref_name), ref_state_id))?;
    let state =
        RefStatePayload::decode_canonical(&envelope.canonical_payload, envelope.schema_version)?;
    ensure_ref_may_be_extended(ref_name, &state)
}

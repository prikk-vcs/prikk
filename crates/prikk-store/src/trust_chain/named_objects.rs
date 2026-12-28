//! 0.71.0 Series 2: **what a record of the trust chain names is reached** (a root of `verify`'s walk, and so of what `archive export` carries).
//!
//! A `Retire`, a `Rotate`, a `MovePointEarlier` and a `RetireAuthor` name a point (a block and, when taken from the live ref, a ref-state for each ref), and a signed record's
//! statement names the block a local ref must hold. Each is what a later reader counts a retired key's objects against, so none of them may be set aside as
//! "nothing reaches it", whatever happened to the ref that once held it.

use prikk_error::Result;
use prikk_object::ObjectId;

use super::TransitionAction;
use super::derive::derive_trust_set;
use crate::foundation::layout::RepositoryLayout;

/// Every block and ref-state a record of the chain names, in the order the records name them, each once.
///
/// # Errors
/// What [`derive_trust_set`] refuses: a trust container that cannot be read, or a chain defect (an `Integrity` error).
pub(crate) fn named_objects(layout: &RepositoryLayout) -> Result<Vec<ObjectId>> {
    let derived = derive_trust_set(layout)?;
    let mut named: Vec<ObjectId> = Vec::new();
    let mut push = |id: ObjectId| {
        if !named.contains(&id) {
            named.push(id);
        }
    };
    for stored in &derived.chain {
        let point = match &stored.record.action {
            TransitionAction::Retire { point, .. }
            | TransitionAction::Rotate { point, .. }
            | TransitionAction::MovePointEarlier { point, .. }
            | TransitionAction::RetireAuthor { point, .. } => Some(point),
            _ => None,
        };
        if let Some(point) = point {
            for entry in &point.refs {
                push(entry.tip_block);
                if let Some(state) = entry.tip_ref_state {
                    push(state);
                }
            }
        }
        if let Some(signing) = &stored.record.signing {
            push(signing.statement.in_history);
        }
    }
    Ok(named)
}

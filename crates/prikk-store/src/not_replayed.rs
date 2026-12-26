//! 0.71.0 Series 3 fix round §2: **a block that does not replay and that nothing local reaches is a note**, whether a received ref reaches it or nothing does. It is not this repository's own
//! history (no local ref, tag, queued work or retirement's point reaches it) and it is not damage (its record passes its checksum and its id): `verify` says so and exits `0`; the moment something
//! local reaches it, it fails `verify` again.

use std::collections::BTreeSet;

use prikk_object::{ObjectId, ObjectType};

use crate::block_state::{BlockStateOutcome, BlockStateStatus, NotReplayedReachedBy};

impl NotReplayedReachedBy {
    /// The word `verify --format json` writes (`received` or `nothing`).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Received => "received",
            Self::Nothing => "nothing",
        }
    }
}

/// A Block whose state root does not recompute, or whose checkpoint (snapshot manifest) does not describe it, and that nothing local reaches: a note, exit `0`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct NotReplayedNote {
    /// The object that does not replay.
    pub object_id: ObjectId,
    /// Its type (a `Block`).
    pub object_type: ObjectType,
    /// What reaches it: a received ref, or nothing.
    pub reached_by: NotReplayedReachedBy,
    /// What the check said.
    pub reason: String,
}

/// A `Failed` outcome (or one blocked behind such) of a block `excused` says nothing local reaches becomes [`BlockStateStatus::NotReplayed`]; returns what each said. Run after [`crate::block_state::excuse_unreached_outside_version_rule`].
pub(crate) fn excuse_not_replayed(
    outcomes: &mut [BlockStateOutcome],
    excused: impl Fn(&ObjectId) -> Option<NotReplayedReachedBy>,
) -> Vec<(ObjectId, String, NotReplayedReachedBy)> {
    let mut notes: Vec<(ObjectId, String, NotReplayedReachedBy)> = Vec::new();
    let mut now_excused: BTreeSet<ObjectId> = BTreeSet::new();
    for outcome in outcomes {
        let Some(reached_by) = excused(&outcome.block_id) else {
            continue;
        };
        let message = match &outcome.status {
            BlockStateStatus::Failed {
                message,
                kind,
                integrity: true,
            } if *kind == prikk_error::DecodeFailureKind::Corrupt => message.clone(),
            BlockStateStatus::NotEvaluated { blocked_by } if now_excused.contains(blocked_by) => {
                format!("state root not evaluated: parent {blocked_by} does not replay")
            }
            _ => continue,
        };
        now_excused.insert(outcome.block_id);
        notes.push((outcome.block_id, message.clone(), reached_by));
        outcome.status = BlockStateStatus::NotReplayed {
            message,
            reached_by,
        };
    }
    notes
}

/// What reaches `id` when nothing local does: `None` where the reachability walk did not finish (nothing is excused: what it could not read may reach the block), or where a local root or a record of the trust chain
/// reaches it; else a received ref (`all` holds it) or nothing. `sets` is `[all, local, trust_reached]`.
pub(crate) fn what_reaches(
    id: &ObjectId,
    sets: [&BTreeSet<ObjectId>; 3],
    walk_finished: bool,
) -> Option<NotReplayedReachedBy> {
    let [all, local, trust_reached] = sets;
    if !walk_finished || local.contains(id) || trust_reached.contains(id) {
        return None;
    }
    Some(if all.contains(id) {
        NotReplayedReachedBy::Received
    } else {
        NotReplayedReachedBy::Nothing
    })
}

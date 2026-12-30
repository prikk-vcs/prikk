//! **`trust maintainer retire` and `rotate`** (the store's upper layer: they read the refs and their history to build a point, which the trust chain below never does) (RFC 172 §3C; 0.61.0 Series 3 part 1): each writes **one unsigned chain record** and **never reads a seed**.
//!
//! Locks, the incomplete-publication precondition and the torn-tail guard are `remove`'s. **Both verbs refuse in a format-6, 7 or 8 repository, naming
//! `prikk format upgrade`, and write nothing** (RFC 172 §8 item 1): those formats have no chain to record a point in.

use prikk_crypto::ED25519_KEY_LEN;
use prikk_error::{PrikkError, Result};
use prikk_object::ObjectId;

use crate::trust_chain::derive::{DerivedTrust, derive_trust_set};
use crate::trust_chain::{TransitionAction, TrustPoint};

mod apply;
mod author_key;
mod plan;
mod point;
mod removal;
mod transfer;
pub(crate) use self::transfer::{Journal, journal_ways_on, read_journal};

pub use self::apply::{AppliedStatement, apply_statement};
pub(crate) use self::author_key::retired_author_patches_brought;
pub use self::author_key::{
    AuthorRetirementDone, AuthorRetirementOutcome, AuthorRetirementPlan, RetiredWorkBaseline,
    pending_patches_under_retired_authors, pending_patches_under_retired_authors_among,
    plan_author_retirement, retire_author_key, retired_author_patches_landed,
};
pub(crate) use self::plan::plan_departure_of;
pub use self::plan::{Departure, DeparturePlan, OthersAfterThePoint, Planned, plan_departure};
pub(crate) use self::point::current_point;
use self::point::point_at;
pub use self::removal::{RemovalDone, remove_trusted_maintainer_planned};
pub use self::transfer::{ImportedKey, ImportedTrust, export_trust_record, import_trust_record};
use crate::foundation::layout::{DEFAULT_ACTIVE_NAME, LockableContainer, RepositoryLayout};
use crate::lock::{ActiveLock, acquire_container_locks};
use crate::trust::{ActionRefusal, append_transition, check_action, check_key};

/// What a retirement or a rotation recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RecordedTransition {
    /// The point the record counts from.
    pub point: TrustPoint,
    /// The trust tip after the record (the hash of the record just written).
    pub trust_tip: String,
    /// 0.68.0 Series 1e: **the key of the id this record ended is adopted as another id too** (a pair an earlier prikk allowed): the key still seals as that id. `None`
    /// for a key adopted under no other id.
    pub still_adopted: Option<crate::KeyStillAdopted>,
    /// What the record did.
    pub outcome: TransitionOutcome,
}

/// What a `retire` did (0.69.0 Series 1c): a key left the adopted set, a retired key's point moved earlier, or its point was already where `--at` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TransitionOutcome {
    /// The key was adopted and is retired now.
    Retired,
    /// The key was retired already, and its point moved earlier (one `MovePointEarlier` record).
    MovedEarlier,
    /// The key was retired already, and its point is where `--at` names it: nothing was written.
    NothingToDo,
}

fn require_a_chain(layout: &RepositoryLayout, verb: &str) -> Result<()> {
    if layout.format().has_trust_chain() {
        return Ok(());
    }
    Err(PrikkError::Precondition(format!(
        "`trust maintainer {verb}` records a transition in the trust chain, which a format-{} repository does not have; run `prikk format upgrade` to move it to \
         format 10 (a prikk older than this one cannot open a format-10 repository). Nothing was written",
        layout.format().number()
    )))
}

/// The default point, for the cost instrument in `verify::tests::retirement`.
#[cfg(test)]
pub(crate) fn current_point_for_test(layout: &RepositoryLayout) -> Result<TrustPoint> {
    current_point(layout)
}

pub(super) fn the_point(
    layout: &RepositoryLayout,
    at: &[(String, ObjectId)],
) -> Result<TrustPoint> {
    if at.is_empty() {
        current_point(layout)
    } else {
        point_at(layout, at)
    }
}

/// `trust maintainer retire --key-id K [--at <ref>=<block> …] [--reason <text>]`: one `Retire` record. With no `--at` the point is every local ref's current tip.
///
/// **Refuses the last adopted key** (as `remove` does): a repository must not be left adopting nobody; `rotate` hands a key's place to another in one record.
///
/// # Errors
/// [`PrikkError::Precondition`] for an older format, an id that is not adopted (retired, removed or unknown), the last key, an `--at` that does not name a tip, a
/// reason that is not allowed; the store's own errors for a lock, an incomplete publication, a torn or damaged chain.
pub fn retire_trusted_maintainer(
    layout: &RepositoryLayout,
    key_id: &str,
    at: &[(String, ObjectId)],
    reason: Option<&str>,
) -> Result<RecordedTransition> {
    layout.require_current_format()?;
    require_a_chain(layout, "retire")?;
    let _active_lock = ActiveLock::acquire_for_write(layout, DEFAULT_ACTIVE_NAME)?;
    let _trust_policy_lock = acquire_container_locks(layout, &[LockableContainer::TrustPolicy])?;
    crate::refs::ensure_no_incomplete_publication(layout)?;
    let derived = derive_trust_set(layout)?;
    let point = the_point(layout, at)?;
    let action = TransitionAction::Retire {
        key_id: key_id.to_string(),
        point: point.clone(),
        reason: reason.map(str::to_string),
    };
    // RFC 172 §4, "after the append": a repeat finds the identical record at the trust tip and writes nothing. (Before the retired-key branch: that repeat is a retired key too.)
    if already_recorded(&derived, &action) {
        return recorded(layout, point, key_id, TransitionOutcome::Retired);
    }
    let retired_already = derived.retired.iter().any(|gone| gone.key_id == key_id)
        && !derived.adopted.iter().any(|key| key.key_id == key_id);
    if retired_already {
        return move_a_retired_key_earlier(layout, &derived, key_id, at, point);
    }
    check_action(&derived, &action).map_err(ActionRefusal::into_verb_error)?;
    append_transition(layout, &derived, action)?;
    recorded(layout, point, key_id, TransitionOutcome::Retired)
}

/// `retire` of a key that is retired already (0.69.0 Series 1c): **without `--at` it is refused** (it names `--at`); with it, the point only moves earlier, by **one
/// `MovePointEarlier` record, which only a format-11 repository's chain may hold**. The same function that judges a point ([`check_tightening`]) judges a statement's, and
/// every refusal comes before the first write. An equal point is *nothing to do*, exit 0, writing nothing.
fn move_a_retired_key_earlier(
    layout: &RepositoryLayout,
    derived: &DerivedTrust,
    key_id: &str,
    at: &[(String, ObjectId)],
    point: TrustPoint,
) -> Result<RecordedTransition> {
    let action = TransitionAction::MovePointEarlier {
        key_id: key_id.to_string(),
        point: point.clone(),
    };
    // (A repeat after a kill finds the record written, so its point is the one `--at` names: *nothing to do*, below.)
    if at.is_empty() {
        return Err(crate::trust::check_adopted(derived, key_id, "retire")
            .err()
            .map_or_else(
                || PrikkError::Integrity("a retired key is adopted".to_string()),
                ActionRefusal::into_verb_error,
            ));
    }
    match check_tightening(layout, derived, key_id, &point)? {
        Tightening::AlreadyThere => {
            return recorded(layout, point, key_id, TransitionOutcome::NothingToDo);
        }
        Tightening::Moves => {}
    }
    require_format_11_to_move(derived)?;
    check_action(derived, &action).map_err(ActionRefusal::into_verb_error)?;
    append_transition(layout, derived, action)?;
    recorded(layout, point, key_id, TransitionOutcome::MovedEarlier)
}

/// The refusal for a move on a repository whose format cannot hold it, **before any write**: it says what the upgrade does to older prikk.
pub(crate) fn require_format_11_to_move(derived: &DerivedTrust) -> Result<()> {
    if derived.admits_move_earlier {
        return Ok(());
    }
    Err(PrikkError::Precondition(
        "moving a retired key's point earlier needs repository format 11: `prikk format upgrade --to 11` moves this repository there (a prikk older than 0.69.0 then cannot open it, \
         and says `unsupported format version: 11`; every record already here stays as it is). Nothing was written"
            .to_string(),
    ))
}

/// `trust maintainer rotate --from K1 --to K2 --public-key <hex> [--at …]`: one `Rotate` record. K1 is retired at the point and K2 adopted from the record on; K2
/// passes the two checks `add` does (a fingerprint-shaped id must be the key's own, and the key must be one that can verify).
///
/// # Errors
/// As [`retire_trusted_maintainer`], and the refusals of `add` for the new id and key (a bound id, a case collision, a misleading binding).
pub fn rotate_trusted_maintainer(
    layout: &RepositoryLayout,
    from: &str,
    to: &str,
    public_key_hex: &str,
    at: &[(String, ObjectId)],
) -> Result<RecordedTransition> {
    layout.require_current_format()?;
    require_a_chain(layout, "rotate")?;
    let _active_lock = ActiveLock::acquire_for_write(layout, DEFAULT_ACTIVE_NAME)?;
    let _trust_policy_lock = acquire_container_locks(layout, &[LockableContainer::TrustPolicy])?;
    crate::refs::ensure_no_incomplete_publication(layout)?;
    // 0.67.0 Series 3 C8/C9: the new key's two arguments are named when they are not a key id and a public key.
    crate::trust::check_key_id_argument("--to", to)?;
    let public_key: [u8; ED25519_KEY_LEN] =
        crate::trust::decode_public_key_argument("--public-key", public_key_hex)?;
    check_key(to, &public_key)?;
    let derived = derive_trust_set(layout)?;
    let point = the_point(layout, at)?;
    let action = TransitionAction::Rotate {
        from: from.to_string(),
        to: to.to_string(),
        public_key,
        point: point.clone(),
    };
    if already_recorded(&derived, &action) {
        return recorded(layout, point, from, TransitionOutcome::Retired);
    }
    check_action(&derived, &action).map_err(ActionRefusal::into_verb_error)?;
    append_transition(layout, &derived, action)?;
    recorded(layout, point, from, TransitionOutcome::Retired)
}

/// Whether the last record at the trust tip is exactly `action`: the command already ran to its append, and a repeat has nothing to write.
fn already_recorded(derived: &DerivedTrust, action: &TransitionAction) -> bool {
    derived
        .chain
        .last()
        .is_some_and(|stored| &stored.record.action == action)
}

/// What a record that ended `ended` says of itself, from one derivation read after it.
fn recorded(
    layout: &RepositoryLayout,
    point: TrustPoint,
    ended: &str,
    outcome: TransitionOutcome,
) -> Result<RecordedTransition> {
    let derived = derive_trust_set(layout)?;
    Ok(RecordedTransition {
        point,
        trust_tip: prikk_hash::to_hex(&derived.trust_tip),
        still_adopted: crate::trust_chain::key_pairs::still_adopted(&derived, ended),
        outcome,
    })
}

/// How a retired key's new point stands to the one it has (the first point and every later one): it must be within each of them.
pub(crate) enum Tightening {
    /// Earlier than the present point: a record may move it.
    Moves,
    /// The same place: nothing to record.
    AlreadyThere,
}

/// **The one check of a retired key's new point**, for the verb and for a statement: a point that is not within every point the key has is refused (**a point only moves earlier,
/// never later**, and a ref the present point does not name would reach what it did not). A point equal to the tightest one is nothing to record.
pub(crate) fn check_tightening(
    layout: &RepositoryLayout,
    derived: &DerivedTrust,
    key_id: &str,
    point: &TrustPoint,
) -> Result<Tightening> {
    use crate::trust_chain::point_reach::PointReach;
    let Some(gone) = derived.retired.iter().find(|gone| gone.key_id == key_id) else {
        return Err(PrikkError::Integrity(
            "a key that is not retired has no point to move".to_string(),
        ));
    };
    let new = PointReach::compute(layout, point)?;
    let mut present = vec![PointReach::compute(layout, &gone.point)?];
    for (_, tighter) in &gone.tighter {
        present.push(PointReach::compute(layout, tighter)?);
    }
    if !present.iter().all(|reach| new.within(reach)) {
        return Err(PrikkError::Precondition(format!(
            "cannot move {key_id}'s point to the place --at names: it is not before the point {key_id} has now, which is where transition {} put it, and a point only moves earlier, never later. Name a block that each --at ref's history holds before that point, on a ref that point names (`prikk trust maintainer list --format json` holds it, as `tip_block` under `point` of the key's `retire` or `move-earlier` entry in `chain`)",
            gone.seq
        )));
    }
    if present.iter().any(|reach| reach.within(&new)) {
        return Ok(Tightening::AlreadyThere);
    }
    Ok(Tightening::Moves)
}

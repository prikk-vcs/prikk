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
mod plan;
mod point;
mod removal;
mod transfer;
pub(crate) use self::transfer::{Journal, journal_ways_on, read_journal};

pub use self::apply::{AppliedStatement, apply_statement};
pub(crate) use self::plan::plan_departure_of;
pub use self::plan::{Departure, DeparturePlan, Planned, plan_departure};
use self::point::{current_point, point_at};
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
    // RFC 172 §4, "after the append": a repeat finds the identical record at the trust tip and writes nothing.
    if already_recorded(&derived, &action) {
        return recorded(layout, point, key_id);
    }
    check_action(&derived, &action).map_err(ActionRefusal::into_verb_error)?;
    append_transition(layout, &derived, action)?;
    recorded(layout, point, key_id)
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
        return recorded(layout, point, from);
    }
    check_action(&derived, &action).map_err(ActionRefusal::into_verb_error)?;
    append_transition(layout, &derived, action)?;
    recorded(layout, point, from)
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
) -> Result<RecordedTransition> {
    let derived = derive_trust_set(layout)?;
    Ok(RecordedTransition {
        point,
        trust_tip: prikk_hash::to_hex(&derived.trust_tip),
        still_adopted: crate::trust_chain::key_pairs::still_adopted(&derived, ended),
    })
}

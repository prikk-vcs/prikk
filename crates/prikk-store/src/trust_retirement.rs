//! **`trust maintainer retire` and `rotate`** (the store's upper layer: they read the refs and their history to build a point, which the trust chain below never does) (RFC 172 §3C; 0.61.0 Series 3 part 1): each writes **one unsigned chain record** and **never reads a seed**.
//!
//! Locks, the incomplete-publication precondition and the torn-tail guard are `remove`'s. **Both verbs refuse in a format-6, 7 or 8 repository, naming
//! `prikk format upgrade`, and write nothing** (RFC 172 §8 item 1): those formats have no chain to record a point in.

use prikk_crypto::ED25519_KEY_LEN;
use prikk_error::{PrikkError, Result};
use prikk_object::{ObjectId, Signature};

use crate::trust_chain::derive::{DerivedTrust, derive_trust_set};
use crate::trust_chain::{TransitionAction, TrustPoint, check_reason};

mod apply;
mod plan;
mod point;
mod transfer;

pub use self::apply::{AppliedStatement, apply_statement};
pub use self::plan::{Departure, DeparturePlan, plan_departure};
use self::point::{current_point, point_at};
pub use self::transfer::{ImportedKey, ImportedTrust, export_trust_record, import_trust_record};
use crate::foundation::layout::{
    DEFAULT_ACTIVE_NAME, LockableContainer, RepositoryLayout,
    validate_maintainer_key_id_storage_safety,
};
use crate::lock::{ActiveLock, acquire_container_locks};
use crate::trust::{
    append_transition, decode_public_key_hex, key_id_bound_message, refuse_a_misleading_binding,
    validate_no_maintainer_key_id_collision,
};

/// What a retirement or a rotation recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RecordedTransition {
    /// The point the record counts from.
    pub point: TrustPoint,
    /// The trust tip after the record (the hash of the record just written).
    pub trust_tip: String,
}

fn require_a_chain(layout: &RepositoryLayout, verb: &str) -> Result<()> {
    if layout.format().has_trust_chain() {
        return Ok(());
    }
    Err(PrikkError::Precondition(format!(
        "`trust maintainer {verb}` records a transition in the trust chain, which a format-{} repository does not have; run `prikk format upgrade` to move it to \
         format 9 (a prikk older than this one cannot open a format-9 repository). Nothing was written",
        layout.format().number()
    )))
}

/// Why `key_id` cannot be retired or rotated from: it is not in the adopted set, said as the way it left it.
pub(super) fn not_adopted(derived: &DerivedTrust, key_id: &str, verb: &str) -> PrikkError {
    let why = if let Some(gone) = derived.retired.iter().find(|key| key.key_id == key_id) {
        format!(
            "{key_id} was already retired by transition {}; a retired key is not retired again",
            gone.seq
        )
    } else if derived.chain_bindings.contains_key(key_id) {
        format!("{key_id} is not adopted any more (it was removed)")
    } else {
        format!("{key_id} is not an adopted key")
    };
    PrikkError::Precondition(format!(
        "cannot {verb} {key_id}: {why}. `prikk trust maintainer list` shows what is adopted"
    ))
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
    if let Some(text) = reason {
        check_reason(text).map_err(|err| PrikkError::Precondition(err.to_string()))?;
    }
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
        return recorded(layout, point);
    }
    if !derived.adopted.iter().any(|key| key.key_id == key_id) {
        return Err(not_adopted(&derived, key_id, "retire"));
    }
    if derived.adopted.len() == 1 {
        return Err(PrikkError::Precondition(format!(
            "cannot retire {key_id}: it is the last adopted key, and a repository must not be left adopting nobody. Adopt the key that takes its place first \
             (`prikk trust maintainer add`), or hand its place over in one step with `prikk trust maintainer rotate --from {key_id} --to <id> --public-key <hex>`"
        )));
    }
    append_transition(layout, &derived, action)?;
    recorded(layout, point)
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
    Signature::validate_key_id(to)?;
    validate_maintainer_key_id_storage_safety(to)?;
    let public_key: [u8; ED25519_KEY_LEN] = decode_public_key_hex(public_key_hex)?;
    refuse_a_misleading_binding(to, Some(&public_key))?;
    if from == to {
        return Err(PrikkError::Precondition(format!(
            "cannot rotate {from} to itself: --to names the key that takes its place under a new id"
        )));
    }
    let derived = derive_trust_set(layout)?;
    let point = the_point(layout, at)?;
    let action = TransitionAction::Rotate {
        from: from.to_string(),
        to: to.to_string(),
        public_key,
        point: point.clone(),
    };
    if already_recorded(&derived, &action) {
        return recorded(layout, point);
    }
    if !derived.adopted.iter().any(|key| key.key_id == from) {
        return Err(not_adopted(&derived, from, "rotate"));
    }
    let adopted_ids: Vec<String> = derived
        .adopted
        .iter()
        .map(|key| key.key_id.clone())
        .collect();
    validate_no_maintainer_key_id_collision(&adopted_ids, to)?;
    if adopted_ids.iter().any(|id| id == to) {
        return Err(PrikkError::Precondition(format!(
            "cannot rotate to {to}: it is already adopted. `prikk trust maintainer retire --key-id {from}` retires {from} alone"
        )));
    }
    if let Some(gone) = derived.retired.iter().find(|key| key.key_id == to) {
        return Err(PrikkError::Precondition(format!(
            "cannot rotate to {to}: it was retired by transition {}, and a retired key is never adopted again",
            gone.seq
        )));
    }
    match derived.chain_bindings.get(to) {
        Some(bound) if *bound != public_key => {
            return Err(PrikkError::MaintainerKeyIdBound {
                key_id: to.to_string(),
                currently_adopted: false,
                message: key_id_bound_message(to, false),
            });
        }
        _ => {}
    }
    append_transition(layout, &derived, action)?;
    recorded(layout, point)
}

/// Whether the last record at the trust tip is exactly `action`: the command already ran to its append, and a repeat has nothing to write.
fn already_recorded(derived: &DerivedTrust, action: &TransitionAction) -> bool {
    derived
        .chain
        .last()
        .is_some_and(|stored| &stored.record.action == action)
}

fn recorded(layout: &RepositoryLayout, point: TrustPoint) -> Result<RecordedTransition> {
    Ok(RecordedTransition {
        point,
        trust_tip: prikk_hash::to_hex(&derive_trust_set(layout)?.trust_tip),
    })
}

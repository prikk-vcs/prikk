//! **`remove`, with the plan and the pair facts of the derivation it acted on** (0.69.0 Series 1b T2). The store's upper layer: the plan reads the refs and their history,
//! which the trust module below never does, so the removal is made there ([`crate::trust::remove_locked`]) and hands the derivation it read to the closure here.

use prikk_error::{PrikkError, Result};

use super::{Departure, DeparturePlan, Planned, plan_departure_of};
use crate::foundation::layout::RepositoryLayout;
use crate::trust::Removal;

/// What a removal did, with the facts of **the one derivation it acted on**: the words of a result line are of the state the removal read under its lock, not of three reads
/// made before it, so a trust change that lands beside the removal cannot make a line offer a command that is then refused.
#[derive(Debug)]
#[non_exhaustive]
pub struct RemovalDone {
    /// What the removal did.
    pub removal: Removal,
    /// The other ids the key is adopted as **at the moment the id left** (a pair an earlier prikk allowed); `None` for a key adopted under this id alone.
    pub still_adopted: Option<crate::KeyStillAdopted>,
    /// The other id under which this id's key was retired, if any: a retired key is not adopted again, so this id is not added back.
    pub retired_as: Option<String>,
    /// What the removal stopped verifying, by kind, from the same derivation. `None` when the removal did nothing or could not go through; an error is the plan's own (the
    /// removal was made regardless).
    pub plan: Option<Result<DeparturePlan>>,
}

/// [`crate::remove_trusted_maintainer`] that also returns the plan and the pair facts of the derivation it acted on.
///
/// # Errors
/// As [`crate::remove_trusted_maintainer`]; a plan that cannot be made is in [`RemovalDone::plan`], not here.
pub fn remove_trusted_maintainer_planned(
    layout: &RepositoryLayout,
    key_id: &str,
) -> Result<RemovalDone> {
    let (removal, (still_adopted, retired_as, plan)) = crate::trust::remove_locked(
        layout,
        key_id,
        |derived| {
            let still_adopted = crate::trust_chain::key_pairs::still_adopted(derived, key_id);
            let retired_as = crate::trust_chain::key_pairs::retired_as(derived, key_id).cloned();
            // Planned only where the removal can go through (the last key is never removed, and a key that is not adopted has nothing to plan).
            let plan = (derived.adopted.len() > 1
                && derived.adopted.iter().any(|key| key.key_id == key_id))
            .then(|| {
                plan_departure_of(layout, derived.clone(), key_id, Departure::Remove).and_then(
                    |planned| match planned {
                        Planned::Plan(plan) => Ok(plan),
                        Planned::NothingToPlan { why } => Err(PrikkError::Integrity(format!(
                            "the removal's plan found nothing to plan after the rule found a key to remove: {why}"
                        ))),
                    },
                )
            });
            (still_adopted, retired_as, plan)
        },
    )?;
    let (still_adopted, retired_as, plan) = if removal.removed() {
        (still_adopted, retired_as, plan)
    } else {
        (None, None, None)
    };
    Ok(RemovalDone {
        removal,
        still_adopted,
        retired_as,
        plan,
    })
}

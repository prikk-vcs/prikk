//! **One public key under more than one id: the one finder** (0.68.0 Series 1e).
//!
//! A repository made by 0.67.0 or earlier (or a trust record imported from one) can hold one public key under two ids. Series 1d stopped new ones
//! ([`crate::trust`]'s `check_key_not_held_by_another_id`); this module is what the commands that meet an existing one say, and what `doctor` finds. **Every
//! caller asks the one derived trust set** ([`DerivedTrust`]: every id ever bound and its key, the adopted set, the retired keys), through the two functions
//! here:
//!
//! * [`still_adopted`]: the key of an id, **adopted as another id too**. `retire`, `rotate --from`, `remove`, their `--plan-only`, and the mark in `trust
//!   maintainer list` ask it.
//! * [`ended_but_signing`]: **the harmful state**, an id that was retired or removed whose key is still adopted as another id: the retirement or removal does not
//!   take effect, because the key still seals as the other id. `doctor` asks it. Two ids that are both adopted harm nothing and are not named here.

use prikk_error::Result;

use super::derive::{DerivedTrust, derive_trust_set};
use crate::foundation::layout::RepositoryLayout;

/// How the id that holds a public key holds it now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HeldAs {
    /// Adopted.
    Adopted,
    /// Retired by transition `seq` (a rotation retires the id it rotates from).
    Retired { seq: u64 },
    /// Removed: bound still, adopted no more.
    Removed,
}

/// How a bound id holds its key now: adopted, retired by a transition, or removed. **The one classification** the 1d refusal (`trust::rules`) and the 1e finder both ask.
pub(crate) fn how_held(derived: &DerivedTrust, id: &str) -> HeldAs {
    if derived.adopted.iter().any(|key| key.key_id == id) {
        HeldAs::Adopted
    } else if let Some(gone) = derived.retired.iter().find(|key| key.key_id == id) {
        HeldAs::Retired { seq: gone.seq }
    } else {
        HeldAs::Removed
    }
}

/// The key of an id, and the other ids it is **adopted** as now.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct KeyStillAdopted {
    /// The other ids that hold the key adopted, in adoption order.
    pub ids: Vec<String>,
    /// Whether another adopted key (one that is not this one) would remain if every id in `ids` were retired: `false` means `retire` of the last of them is refused,
    /// and the way to stop the key is a `rotate` to a new key.
    pub another_key_remains: bool,
}

impl KeyStillAdopted {
    /// The ids, as a sentence reads them: `y`, or `y and w`.
    #[must_use]
    pub fn ids_in_words(&self) -> String {
        self.ids.join(" and ")
    }

    /// **The commands that stop the key from sealing as these ids**, one sentence for `retire`, `rotate --from`, `remove`, their `--plan-only`, and `doctor`. With another
    /// key adopted: `retire` of each id (and `remove`, when `with_remove`). With none: `retire` and `remove` refuse the last key, so a key from `prikk key generate` takes
    /// its place by `rotate`.
    #[must_use]
    pub fn way_to_stop(&self, with_remove: bool) -> String {
        let first = self.ids.first().map_or("", String::as_str);
        if self.another_key_remains {
            let retires: Vec<String> = self
                .ids
                .iter()
                .map(|id| format!("`prikk trust maintainer retire --key-id {id}`"))
                .collect();
            let mut words = format!(
                "{} (what it signed so far keeps verifying)",
                retires.join(" and ")
            );
            if with_remove {
                let removes: Vec<String> = self
                    .ids
                    .iter()
                    .map(|id| format!("`prikk trust maintainer remove --key-id {id}`"))
                    .collect();
                words.push_str(&format!(
                    ", or {} (what it signed stops verifying: `--plan-only` shows what first)",
                    removes.join(" and ")
                ));
            }
            words
        } else {
            let mut words = format!(
                "{} is the only adopted key, and `retire` and `remove` refuse the last key: {}, and \
                 `prikk trust maintainer rotate --from {first} --to <its id> --public-key <its public key>` hands the place over",
                self.ids_in_words(),
                crate::new_key_route::new_key_makes(crate::new_key_route::NewKeyRole::Maintainer)
            );
            if self.ids.len() > 1 {
                words.push_str(&format!(
                    "; then `prikk trust maintainer retire --key-id <id>` for each of the others ({})",
                    self.ids.get(1..).unwrap_or_default().join(", ")
                ));
            }
            words
        }
    }
}

/// An id that was retired or removed whose key is adopted as another id: the finding `doctor` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EndedButSigning {
    /// The id that ended.
    pub(crate) ended: String,
    /// How it ended: [`HeldAs::Retired`] or [`HeldAs::Removed`].
    pub(crate) how: HeldAs,
    /// The ids the key is adopted as, which keep it sealing.
    pub(crate) adopted_as: KeyStillAdopted,
}

/// The other id under which `key_id`'s public key **was retired**, if any: such a key is not adopted again, under this id either, so `remove` does not offer to add
/// `key_id` back, and `add` and `rotate` refuse it.
pub(crate) fn retired_as<'a>(derived: &'a DerivedTrust, key_id: &str) -> Option<&'a String> {
    let key = derived.bindings.get(key_id)?;
    derived
        .bindings
        .iter()
        .find(|(id, bound)| {
            id.as_str() != key_id
                && *bound == key
                && matches!(how_held(derived, id), HeldAs::Retired { .. })
        })
        .map(|(id, _)| id)
}

/// `retired_as` for a caller that holds no derived set (`remove`, before the key leaves): one derivation, read-only.
///
/// # Errors
/// As `derive_trust_set`: a trust record that cannot be read.
pub fn key_retired_as(layout: &RepositoryLayout, key_id: &str) -> Result<Option<String>> {
    Ok(retired_as(&derive_trust_set(layout)?, key_id).cloned())
}

/// What [`still_adopted`] says, for a key adopted as `ids` among `derived`'s adopted keys.
fn describe(derived: &DerivedTrust, key: &[u8; 32], ids: Vec<String>) -> Option<KeyStillAdopted> {
    (!ids.is_empty()).then(|| KeyStillAdopted {
        ids,
        another_key_remains: derived
            .adopted
            .iter()
            .any(|adopted| &adopted.public_key != key),
    })
}

/// The ids `key_id`'s public key is **adopted as now**, other than `key_id` itself; `None` for an id the record never bound, or a key adopted under no other id. It
/// reads the id's binding, so it answers the same for an id that is adopted, retired or removed.
pub(crate) fn still_adopted(derived: &DerivedTrust, key_id: &str) -> Option<KeyStillAdopted> {
    let key = derived.bindings.get(key_id)?;
    let ids = derived
        .adopted
        .iter()
        .filter(|adopted| adopted.key_id != key_id && &adopted.public_key == key)
        .map(|adopted| adopted.key_id.clone())
        .collect();
    describe(derived, key, ids)
}

/// `still_adopted` for a caller that holds no derived set (`remove`, before the key leaves): one derivation, read-only.
///
/// # Errors
/// As `derive_trust_set`: a trust record that cannot be read.
pub fn key_still_adopted_as(
    layout: &RepositoryLayout,
    key_id: &str,
) -> Result<Option<KeyStillAdopted>> {
    Ok(still_adopted(&derive_trust_set(layout)?, key_id))
}

/// What a repository's trust record says of one public key and the key id a signer would use for it (0.69.0 Series 1b T3): which advice about adopting it is true.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyStanding {
    /// Adopted under `key_id` itself already: there is nothing to adopt, and `add` would only say so.
    AdoptedAsItself,
    /// Adopted under these other ids and not under `key_id`: **it signs as them**, and `add --key-id <key_id>` is refused (a public key is adopted under one key id only).
    AdoptedAs(Vec<String>),
    /// Retired as `key_id` by transition `seq`: **a retired key is not adopted again**, under any id.
    Retired {
        /// The id it was retired as.
        key_id: String,
        /// The transition that retired it.
        seq: u64,
    },
    /// Removed, as these ids and not as `key_id`: `add --key-id <key_id>` is refused; the ids it had are the ones to add it back under.
    RemovedAs(Vec<String>),
    /// `key_id` is bound here to **another** key (adopted, retired or removed): an id keeps its first key.
    IdBoundToAnotherKey,
    /// The record knows no such key under another id, and `key_id` is free or was this key's own: `add --key-id <key_id> --public-key <the key>` works.
    AddWorks,
}

/// Which advice about adopting `public_key` under `key_id` is true in this repository, from **one** derivation.
///
/// # Errors
/// As `derive_trust_set`: a trust record that cannot be read.
pub fn key_standing(
    layout: &RepositoryLayout,
    key_id: &str,
    public_key: &[u8; 32],
) -> Result<KeyStanding> {
    let derived = derive_trust_set(layout)?;
    if derived
        .bindings
        .get(key_id)
        .is_some_and(|bound| bound != public_key)
    {
        return Ok(KeyStanding::IdBoundToAnotherKey);
    }
    if let Some(gone) = derived
        .retired
        .iter()
        .find(|gone| &gone.public_key == public_key)
    {
        return Ok(KeyStanding::Retired {
            key_id: gone.key_id.clone(),
            seq: gone.seq,
        });
    }
    let adopted: Vec<String> = derived
        .adopted
        .iter()
        .filter(|key| &key.public_key == public_key)
        .map(|key| key.key_id.clone())
        .collect();
    if adopted.iter().any(|id| id == key_id) {
        return Ok(KeyStanding::AdoptedAsItself);
    }
    if !adopted.is_empty() {
        return Ok(KeyStanding::AdoptedAs(adopted));
    }
    let removed: Vec<String> = derived
        .bindings
        .iter()
        .filter(|(_, bound)| *bound == public_key)
        .map(|(id, _)| id.clone())
        .collect();
    if !removed.is_empty() && !removed.iter().any(|id| id == key_id) {
        return Ok(KeyStanding::RemovedAs(removed));
    }
    Ok(KeyStanding::AddWorks)
}

/// **The harmful state**, each id of the record that is not adopted (retired or removed) whose key is adopted under another id.
pub(crate) fn ended_but_signing(derived: &DerivedTrust) -> Vec<EndedButSigning> {
    derived
        .bindings
        .iter()
        .filter_map(|(id, key)| {
            let how = how_held(derived, id);
            if how == HeldAs::Adopted {
                return None;
            }
            let ids = derived
                .adopted
                .iter()
                .filter(|adopted| &adopted.public_key == key)
                .map(|adopted| adopted.key_id.clone())
                .collect();
            describe(derived, key, ids).map(|adopted_as| EndedButSigning {
                ended: id.clone(),
                how,
                adopted_as,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;

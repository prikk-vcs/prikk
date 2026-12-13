//! **The rules of a trust change, in one function** (0.61.0 release prep, P0 item 1).
//!
//! `trust maintainer add`, `remove`, `retire` and `rotate` (the one-step verbs) and `trust apply` (a signed statement's action) each ask the same question of the
//! trust set a repository has now: *is this action valid?* **They ask it here**, of [`check_action`], so a rule added to it reaches every caller, and a rule none of
//! them could skip cannot be left out of one. What differs between the callers is only what each *says* and what each *does* with a refusal:
//!
//! * a verb phrases a refusal in its own words ([`ActionRefusal::into_verb_error`]), and treats two of them as nothing to do (`add` of an id adopted with that key,
//!   `remove` of an id that is not adopted: [`ActionRefusal::is_nothing_to_do`]);
//! * `apply` refuses every one of them as `statement-action-invalid`, except the refusals that carry an id of their own, which it passes through unchanged
//!   ([`ActionRefusal::into_statement_error`]).
//!
//! **Both conversions are exhaustive matches with no wildcard**, so a variant added to [`ActionRefusal`] does not compile until each says what it does with it. The
//! class test (`tests/trust_and_keys/p0_one_rule_for_verbs_and_statements.rs`) holds that every variant has a case for each caller.
//!
//! What stays with a caller is what is about the caller, not the trust set: a verb's `--at` and a statement's point (the point is built, or checked against what this
//! repository holds), the locks, and the append.

use prikk_crypto::ED25519_KEY_LEN;
use prikk_error::{PrikkError, RefusalKind};
use prikk_object::Signature;

use super::{
    key_id_bound_message, refuse_a_misleading_binding, validate_no_maintainer_key_id_collision,
};
use crate::foundation::layout::validate_maintainer_key_id_storage_safety;
use crate::trust_chain::derive::DerivedTrust;
use crate::trust_chain::{TransitionAction, check_reason};
use crate::trust_index::damaged_key_container_error;

/// 0.67.0 Series 3 C8/C9: the `refusal-v1` id of a key id given on the command line that is not one (malformed, or not safe to store).
/// Before, the refusal said "invalid signature" and printed the fallback id `refused`.
pub const MAINTAINER_KEY_ID_MALFORMED: &str = "maintainer-key-id-malformed";

/// 0.67.0 Series 3 C9: the `refusal-v1` id of a public key given on the command line that is not 64 lowercase hex characters. Before, the
/// refusal said "malformed persisted data" and printed the fallback id `refused`.
pub const MAINTAINER_PUBLIC_KEY_MALFORMED: &str = "maintainer-public-key-malformed";

/// The sentence for a key id the user gave as `argument` that is not one, or `None` for a well-formed id safe to store (0.67.0 Series 3
/// C8): it names the argument and the id, never a signature. `trust maintainer check` refuses with it as a usage error; `add` and `rotate`
/// through `check_key_id_argument`.
#[must_use]
pub fn key_id_argument_problem(argument: &str, key_id: &str) -> Option<String> {
    let why = Signature::key_id_problem(key_id)
        .map(|problem| format!("a key id {problem}"))
        .or_else(|| {
            validate_maintainer_key_id_storage_safety(key_id)
                .err()
                .map(|_| "a key id must not be a Windows reserved device name (CON, PRN, AUX, NUL, COM1 …)".to_string())
        })?;
    Some(format!("{argument} `{key_id}` is not a key id: {why}"))
}

/// [`check_key_id`] for an id the user gave as `argument`: the refusal is [`key_id_argument_problem`]'s, with [`MAINTAINER_KEY_ID_MALFORMED`].
pub(crate) fn check_key_id_argument(argument: &str, key_id: &str) -> prikk_error::Result<()> {
    match key_id_argument_problem(argument, key_id) {
        Some(message) => Err(PrikkError::Refusal {
            kind: RefusalKind::Named {
                id: MAINTAINER_KEY_ID_MALFORMED,
            },
            message,
        }),
        None => Ok(()),
    }
}

/// A public key the user gave as `argument`, decoded; one that is not 64 lowercase hex characters is refused naming the argument, with
/// [`MAINTAINER_PUBLIC_KEY_MALFORMED`] (0.67.0 Series 3 C9). The persisted-data decoder keeps its own words for a stored key.
pub(crate) fn decode_public_key_argument(
    argument: &str,
    hex: &str,
) -> prikk_error::Result<[u8; ED25519_KEY_LEN]> {
    match public_key_hex_problem(hex) {
        Some(problem) => Err(PrikkError::Refusal {
            kind: RefusalKind::Named {
                id: MAINTAINER_PUBLIC_KEY_MALFORMED,
            },
            message: format!("{argument} `{hex}` is not a public key: a public key {problem}"),
        }),
        None => super::decode_public_key_hex(hex),
    }
}

/// Why `hex` is not a public key's 64 lowercase hex characters, or `None` (0.67.0 Series 3 C9: shared by the stored-key decoder and the
/// argument's refusal, so the two cannot disagree about what a public key is).
pub(crate) fn public_key_hex_problem(hex: &str) -> Option<String> {
    if hex.len() != ED25519_KEY_LEN * 2 {
        return Some(format!(
            "must be {} lowercase hex characters",
            ED25519_KEY_LEN * 2
        ));
    }
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Some("contains non-hex bytes".to_string());
    }
    if hex.bytes().any(|byte| byte.is_ascii_uppercase()) {
        return Some("must use lowercase hex".to_string());
    }
    None
}

/// What a key id may be, on its own: well-formed, safe to store. The first thing `add` and `rotate` ask, before they read a key.
///
/// # Errors
/// The id's own refusals (`Signature::validate_key_id`, the storage-safety check).
pub(crate) fn check_key_id(key_id: &str) -> prikk_error::Result<()> {
    Signature::validate_key_id(key_id)?;
    validate_maintainer_key_id_storage_safety(key_id)
}

/// What a key id and its key may be, on their own: the id well-formed and safe to store, the key one that can verify, and an id of the derived shape the key's own.
///
/// # Errors
/// [`check_key_id`]'s, and [`refuse_a_misleading_binding`]'s.
pub(crate) fn check_key(
    key_id: &str,
    public_key: &[u8; ED25519_KEY_LEN],
) -> prikk_error::Result<()> {
    check_key_id(key_id)?;
    refuse_a_misleading_binding(key_id, Some(public_key))
}

/// Why an action is not valid now. One variant per rule.
#[derive(Debug, Clone)]
pub(crate) enum ActionRefusal {
    /// The id or key is one no verb accepts (a malformed or unsafe id, an id of the derived shape that is not the key's own, a key that cannot verify), or the id
    /// collides, ignoring case, with an adopted one, or the key container is damaged and cannot say whether an id is bound. **Carries the error the check raised, with
    /// the id it has.**
    Key(PrikkError),
    /// A retirement's reason is not one a reason may be.
    Reason(String),
    /// The key is not in the adopted set. `why` says how it left it (retired, removed, never adopted).
    NotAdopted {
        key_id: String,
        verb: &'static str,
        why: String,
    },
    /// The key is the last adopted one.
    LastKey { key_id: String, verb: &'static str },
    /// The id was retired by transition `seq`, and a retired key is never adopted again.
    Retired {
        key_id: String,
        seq: u64,
        rotating: bool,
    },
    /// The id is bound to another key (adopted now, or removed and remembered).
    Bound {
        key_id: String,
        currently_adopted: bool,
    },
    /// The id is adopted already (with this very key: a different key is [`Self::Bound`]).
    AlreadyAdopted { key_id: String },
    /// A rotation from an id to itself.
    RotateToItself { id: String },
    /// A rotation to an id that is adopted already.
    RotateToAdopted { from: String, to: String },
    /// **The public key is bound to another id** (0.68.0 Series 1d): the trust record has bound this very key to `holder`, adopted, retired or removed now, and a key is
    /// adopted under one id, ever. `key_id` is the id the action asked for; `rotating_from` is the id a rotation hands its place over from.
    KeyHeld {
        key_id: String,
        public_key: [u8; ED25519_KEY_LEN],
        holder: String,
        held: HeldAs,
        rotating_from: Option<String>,
    },
}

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

/// Every [`ActionRefusal`] by name, for the class test: each must have a case for each caller. **Add a variant here when you add one above** (the match in
/// [`ActionRefusal::name`] does not compile without it).
#[cfg(test)]
pub(crate) const ACTION_REFUSAL_NAMES: [&str; 10] = [
    "key",
    "reason",
    "not-adopted",
    "last-key",
    "retired",
    "bound",
    "already-adopted",
    "rotate-to-itself",
    "rotate-to-adopted",
    "key-held",
];

impl ActionRefusal {
    /// The variant's name, as `ACTION_REFUSAL_NAMES` lists it.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Key(_) => "key",
            Self::Reason(_) => "reason",
            Self::NotAdopted { .. } => "not-adopted",
            Self::LastKey { .. } => "last-key",
            Self::Retired { .. } => "retired",
            Self::Bound { .. } => "bound",
            Self::AlreadyAdopted { .. } => "already-adopted",
            Self::RotateToItself { .. } => "rotate-to-itself",
            Self::RotateToAdopted { .. } => "rotate-to-adopted",
            Self::KeyHeld { .. } => "key-held",
        }
    }

    /// Whether the verb it was raised for has nothing to do: `add` of an id adopted with this key, `remove` of an id that is not adopted. (`retire` and `rotate` of
    /// an id that is not adopted are refusals, and so is a statement for either.)
    #[must_use]
    pub(crate) fn is_nothing_to_do(&self) -> bool {
        matches!(
            self,
            Self::AlreadyAdopted { .. } | Self::NotAdopted { verb: "remove", .. }
        )
    }

    /// The error a one-step verb raises, in the words it has always used.
    #[must_use]
    pub(crate) fn into_verb_error(self) -> PrikkError {
        match self {
            Self::Key(error) => error,
            Self::Reason(message) => PrikkError::Precondition(message),
            Self::NotAdopted { key_id, verb, why } => PrikkError::Precondition(format!(
                "cannot {verb} {key_id}: {why}. `prikk trust maintainer list` shows what is adopted"
            )),
            Self::LastKey { key_id, verb } => last_key_refusal(match verb {
                "retire" => format!(
                    "cannot retire {key_id}: it is the last adopted key, and a repository must not be left adopting nobody. The key that takes its place is a new one: \
                     `prikk key generate --out <path> --role maintainer` makes it and prints its id and public key. Adopt it first (`prikk trust maintainer add --key-id <its id> --public-key <its public key>`), \
                     or hand the place over in one step with `prikk trust maintainer rotate --from {key_id} --to <its id> --public-key <its public key>`"
                ),
                _ => "cannot remove the last trusted maintainer key; a repository policy must not be explicitly empty".to_string(),
            }),
            Self::Retired {
                key_id,
                seq,
                rotating: false,
            } => PrikkError::Precondition(format!(
                "cannot adopt {key_id}: it was retired by transition {seq}, and a retired key is never adopted again, under this id or any other. \
                 `prikk key generate --out <path> --role maintainer` makes a new key and prints its id and public key; adopt that under its own id: `prikk trust maintainer add --key-id <its id> --public-key <its public key>`"
            )),
            Self::Retired {
                key_id,
                seq,
                rotating: true,
            } => PrikkError::Precondition(format!(
                "cannot rotate to {key_id}: it was retired by transition {seq}, and a retired key is never adopted again"
            )),
            Self::Bound {
                key_id,
                currently_adopted,
            } => bound_error(&key_id, currently_adopted),
            Self::AlreadyAdopted { key_id } => {
                PrikkError::Precondition(format!("{key_id} is already adopted"))
            }
            Self::RotateToItself { id } => PrikkError::Precondition(format!(
                "cannot rotate {id} to itself: --to names the key that takes its place under a new id"
            )),
            Self::RotateToAdopted { from, to } => PrikkError::Precondition(format!(
                "cannot rotate to {to}: it is already adopted. `prikk trust maintainer retire --key-id {from}` retires {from} alone"
            )),
            held @ Self::KeyHeld { .. } => key_held_error(&held, false),
        }
    }

    /// The error `trust apply` raises: `statement-action-invalid` with the sentence, except the refusals that carry an id of their own, which pass through.
    #[must_use]
    pub(crate) fn into_statement_error(self) -> PrikkError {
        let invalid = |message: String| PrikkError::Refusal {
            kind: RefusalKind::Named {
                id: "statement-action-invalid",
            },
            message,
        };
        match self {
            Self::Key(error) => error,
            Self::Reason(message) => invalid(message),
            Self::NotAdopted { key_id, verb, why } => invalid(format!(
                "cannot {verb} {key_id}: {why}. `prikk trust maintainer list` shows what is adopted"
            )),
            Self::LastKey { key_id, verb } => last_key_refusal(format!(
                "cannot {verb} {key_id}: it is the last adopted key, and a repository must not be left adopting nobody"
            )),
            Self::Retired {
                key_id,
                seq,
                rotating: false,
            } => invalid(format!(
                "cannot adopt {key_id}: it was retired by transition {seq}, and a retired key is never adopted again"
            )),
            Self::Retired {
                key_id,
                seq,
                rotating: true,
            } => invalid(format!(
                "cannot rotate to {key_id}: it was retired by transition {seq}, and a retired key is never adopted again"
            )),
            Self::Bound {
                key_id,
                currently_adopted,
            } => bound_error(&key_id, currently_adopted),
            Self::AlreadyAdopted { key_id } => invalid(format!("{key_id} is already adopted")),
            Self::RotateToItself { id } => invalid(format!("cannot rotate {id} to itself")),
            Self::RotateToAdopted { to, .. } => {
                invalid(format!("cannot rotate to {to}: it is already adopted"))
            }
            held @ Self::KeyHeld { .. } => key_held_error(&held, true),
        }
    }
}

/// The `refusal-v1` id of an action that would bind a public key to a second id (0.68.0 Series 1d). Its own: the id-bound ids
/// (`maintainer-key-id-adopted-with-different-key`, `maintainer-key-id-bound-to-removed-key`) say the opposite, that an id is held by a different key.
pub(crate) const MAINTAINER_KEY_BOUND_TO_ANOTHER_ID: &str = "maintainer-key-bound-to-another-id";

/// The sentence for [`ActionRefusal::KeyHeld`], with its way out. **A verb** says what to type; **a statement** (`for_statement`) is signed with no repository open, so
/// the person who can act is its signer: the sentence says a new statement is needed and what it must say. Both name the id that holds the key.
fn key_held_error(refusal: &ActionRefusal, for_statement: bool) -> PrikkError {
    let ActionRefusal::KeyHeld {
        key_id,
        public_key,
        holder,
        held,
        rotating_from,
    } = refusal
    else {
        return PrikkError::Integrity("a refusal that holds no key".to_string());
    };
    let hex = prikk_hash::to_hex(public_key);
    // What the person who acts types, or what the new statement must say.
    let add_new = if for_statement {
        "`prikk trust statement add --key-id <its id> --public-key <its public key> …`"
    } else {
        "`prikk trust maintainer add --key-id <its id> --public-key <its public key>`"
    };
    let (asked, new_key_step) = match rotating_from {
        Some(from) if for_statement => (
            format!("cannot rotate {from} to {key_id}"),
            format!(
                "a new statement is needed, for a new key made by `prikk key generate --out <path> --role maintainer` (it prints the id and the public key): \
             `prikk trust statement rotate --from {from} --to <its id> --public-key <its public key> …`"
            ),
        ),
        Some(from) => (
            format!("cannot rotate {from} to {key_id}"),
            format!(
                "`prikk key generate --out <path> --role maintainer` makes a new key and prints its id and public key; then `prikk trust maintainer rotate --from {from} \
                 --to <its id> --public-key <its public key>`"
            ),
        ),
        None if for_statement => (
            format!("cannot adopt {key_id}"),
            format!(
                "a new statement is needed, for a new key made by `prikk key generate --out <path> --role maintainer` (it prints the id and the public key): {add_new}"
            ),
        ),
        None => (
            format!("cannot adopt {key_id}"),
            format!(
                "`prikk key generate --out <path> --role maintainer` makes a new key and prints its id and public key; adopt that: {add_new}"
            ),
        ),
    };
    let message = match held {
        HeldAs::Adopted if rotating_from.as_deref() == Some(holder.as_str()) => format!(
            "{asked} with {holder}'s own public key: a rotation hands a place over to a new key, and a public key is adopted under one key id only. {new_key_step}"
        ),
        HeldAs::Adopted => {
            let alone = rotating_from.as_ref().map_or_else(String::new, |from| {
                if for_statement {
                    format!(" A statement that retires {from} alone would do what is wanted.")
                } else {
                    format!(
                        " `prikk trust maintainer retire --key-id {from}` retires {from} alone."
                    )
                }
            });
            format!(
                "{asked}: this public key is already adopted, as {holder}, and a public key is adopted under one key id only: it signs as {holder} (`prikk trust maintainer list` shows it).{alone}"
            )
        }
        HeldAs::Retired { seq } => format!(
            "{asked}: this public key was retired as {holder} by transition {seq}, and a retired key is not adopted again, under any id. {new_key_step}"
        ),
        HeldAs::Removed => {
            let back = if for_statement {
                format!(
                    "a new statement is needed, that adds it back as {holder}: `prikk trust statement add --key-id {holder} --public-key {hex} …`"
                )
            } else {
                format!(
                    "add it back as {holder}: `prikk trust maintainer add --key-id {holder} --public-key {hex}` (what {holder} signed verifies again)"
                )
            };
            format!(
                "{asked}: this public key was adopted as {holder} and removed, and a public key is adopted under one key id only. {back}"
            )
        }
    };
    PrikkError::Refusal {
        kind: RefusalKind::Named {
            id: MAINTAINER_KEY_BOUND_TO_ANOTHER_ID,
        },
        message,
    }
}

/// The refusal id of a change that would leave a repository adopting nobody (0.61.0 release prep P4): its own, because it is no damage. **The sentence is the one the verb
/// always had**; the words before it say a refusal, not an integrity error.
pub(crate) const LAST_MAINTAINER_KEY: &str = "last-maintainer-key";

/// The one place the last-key refusal is built, for the verbs, a statement and the format-6, 7 and 8 `remove`.
pub(crate) fn last_key_refusal(message: String) -> PrikkError {
    PrikkError::Refusal {
        kind: RefusalKind::Named {
            id: LAST_MAINTAINER_KEY,
        },
        message,
    }
}

fn bound_error(key_id: &str, currently_adopted: bool) -> PrikkError {
    PrikkError::MaintainerKeyIdBound {
        key_id: key_id.to_string(),
        currently_adopted,
        message: key_id_bound_message(key_id, currently_adopted),
    }
}

fn is_adopted(derived: &DerivedTrust, key_id: &str) -> bool {
    derived.adopted.iter().any(|key| key.key_id == key_id)
}

/// How `key_id` is not in the adopted set, said as the way it left it.
fn how_it_is_not_adopted(derived: &DerivedTrust, key_id: &str) -> String {
    if let Some(gone) = derived.retired.iter().find(|key| key.key_id == key_id) {
        format!(
            "{key_id} was already retired by transition {}; a retired key is not retired again",
            gone.seq
        )
    } else if derived.bindings.contains_key(key_id) {
        format!("{key_id} is not adopted any more (it was removed)")
    } else {
        format!("{key_id} is not an adopted key")
    }
}

/// `key_id` must be in the adopted set, for `verb`.
///
/// # Errors
/// [`ActionRefusal::NotAdopted`].
pub(crate) fn check_adopted(
    derived: &DerivedTrust,
    key_id: &str,
    verb: &'static str,
) -> Result<(), ActionRefusal> {
    if is_adopted(derived, key_id) {
        return Ok(());
    }
    Err(ActionRefusal::NotAdopted {
        key_id: key_id.to_string(),
        verb,
        why: how_it_is_not_adopted(derived, key_id),
    })
}

/// A key that leaves must not be the last one.
fn check_not_the_last(
    derived: &DerivedTrust,
    key_id: &str,
    verb: &'static str,
) -> Result<(), ActionRefusal> {
    if derived.adopted.len() == 1 {
        return Err(ActionRefusal::LastKey {
            key_id: key_id.to_string(),
            verb,
        });
    }
    Ok(())
}

/// An id about to be adopted: no adopted id collides with it, ignoring case.
fn check_no_collision(derived: &DerivedTrust, key_id: &str) -> Result<(), ActionRefusal> {
    let adopted: Vec<String> = derived
        .adopted
        .iter()
        .map(|key| key.key_id.clone())
        .collect();
    validate_no_maintainer_key_id_collision(&adopted, key_id).map_err(ActionRefusal::Key)
}

/// An id about to be adopted was not retired (a retired key is never adopted again: what it signed after its point must not start counting by a later `add`).
fn check_not_retired(
    derived: &DerivedTrust,
    key_id: &str,
    rotating: bool,
) -> Result<(), ActionRefusal> {
    if let Some(gone) = derived.retired.iter().find(|key| key.key_id == key_id) {
        return Err(ActionRefusal::Retired {
            key_id: key_id.to_string(),
            seq: gone.seq,
            rotating,
        });
    }
    Ok(())
}

/// An id about to be adopted is not bound to a different key (an id stays bound to the first key it was adopted with, removed or retired or not). **A key container
/// that cannot be read whole cannot say an id is unbound.**
fn check_not_bound_to_another(
    derived: &DerivedTrust,
    key_id: &str,
    public_key: &[u8; ED25519_KEY_LEN],
) -> Result<(), ActionRefusal> {
    match derived.bindings.get(key_id) {
        Some(bound) if bound != public_key => Err(ActionRefusal::Bound {
            key_id: key_id.to_string(),
            currently_adopted: is_adopted(derived, key_id),
        }),
        Some(_) => Ok(()),
        None if derived.key_container_damaged => {
            Err(ActionRefusal::Key(damaged_key_container_error()))
        }
        None => Ok(()),
    }
}

/// The public key about to be adopted under `key_id` is not already bound to another id (0.68.0 Series 1d): **a public key is adopted under one key id, ever**, whether the id
/// that holds it is adopted, retired or removed now. An id that already holds this key itself is no second binding (re-adding it stays allowed). A holder that is adopted
/// is named before one that is retired, and that before a removed one (a repository that holds the key under two ids already has a pair: the one that signs is named).
fn check_key_not_held_by_another_id(
    derived: &DerivedTrust,
    key_id: &str,
    public_key: &[u8; ED25519_KEY_LEN],
    rotating_from: Option<&str>,
) -> Result<(), ActionRefusal> {
    if derived.bindings.get(key_id) == Some(public_key) {
        return Ok(());
    }
    let holders: Vec<(&String, HeldAs)> = derived
        .bindings
        .iter()
        .filter(|(id, key)| id.as_str() != key_id && *key == public_key)
        .map(|(id, _)| {
            let held = if is_adopted(derived, id) {
                HeldAs::Adopted
            } else if let Some(gone) = derived.retired.iter().find(|key| &key.key_id == id) {
                HeldAs::Retired { seq: gone.seq }
            } else {
                HeldAs::Removed
            };
            (id, held)
        })
        .collect();
    let rank = |held: &HeldAs| match held {
        HeldAs::Adopted => 0,
        HeldAs::Retired { .. } => 1,
        HeldAs::Removed => 2,
    };
    match holders.into_iter().min_by_key(|(_, held)| rank(held)) {
        None => Ok(()),
        Some((holder, held)) => Err(ActionRefusal::KeyHeld {
            key_id: key_id.to_string(),
            public_key: *public_key,
            holder: holder.clone(),
            held,
            rotating_from: rotating_from.map(str::to_string),
        }),
    }
}

/// [`check_key_not_held_by_another_id`] for a caller that is not a chain record: `add` in a format-6, 7 or 8 repository, which has no chain and asks the same question of the
/// same derived set (0.68.0 Series 1d).
///
/// # Errors
/// [`ActionRefusal::KeyHeld`], said as the verb says it.
pub(crate) fn check_key_not_held(
    derived: &DerivedTrust,
    key_id: &str,
    public_key: &[u8; ED25519_KEY_LEN],
) -> prikk_error::Result<()> {
    check_key_not_held_by_another_id(derived, key_id, public_key, None)
        .map_err(ActionRefusal::into_verb_error)
}

/// **Whether `action` is valid now**, by the trust set `derived` (the one derivation's) and nothing else. The order is the order a person is told: what the id and key may
/// be, then the set's own state.
///
/// # Errors
/// The first [`ActionRefusal`] the action meets.
pub(crate) fn check_action(
    derived: &DerivedTrust,
    action: &TransitionAction,
) -> Result<(), ActionRefusal> {
    match action {
        TransitionAction::Add { key_id, public_key } => {
            check_key(key_id, public_key).map_err(ActionRefusal::Key)?;
            check_no_collision(derived, key_id)?;
            check_not_retired(derived, key_id, false)?;
            check_not_bound_to_another(derived, key_id, public_key)?;
            check_key_not_held_by_another_id(derived, key_id, public_key, None)?;
            if is_adopted(derived, key_id) {
                return Err(ActionRefusal::AlreadyAdopted {
                    key_id: key_id.clone(),
                });
            }
        }
        TransitionAction::Remove { key_id } => {
            check_adopted(derived, key_id, "remove")?;
            check_not_the_last(derived, key_id, "remove")?;
        }
        TransitionAction::Retire { key_id, reason, .. } => {
            if let Some(text) = reason {
                check_reason(text).map_err(|err| ActionRefusal::Reason(err.to_string()))?;
            }
            check_adopted(derived, key_id, "retire")?;
            check_not_the_last(derived, key_id, "retire")?;
        }
        TransitionAction::Rotate {
            from,
            to,
            public_key,
            ..
        } => {
            check_key(to, public_key).map_err(ActionRefusal::Key)?;
            if from == to {
                return Err(ActionRefusal::RotateToItself { id: from.clone() });
            }
            check_adopted(derived, from, "rotate")?;
            check_no_collision(derived, to)?;
            if is_adopted(derived, to) {
                return Err(ActionRefusal::RotateToAdopted {
                    from: from.clone(),
                    to: to.clone(),
                });
            }
            check_not_retired(derived, to, true)?;
            check_not_bound_to_another(derived, to, public_key)?;
            check_key_not_held_by_another_id(derived, to, public_key, Some(from))?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "rules/tests.rs"]
mod tests;

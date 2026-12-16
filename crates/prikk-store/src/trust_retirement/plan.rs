//! **`retire --plan-only` and `remove --plan-only`** (RFC 172 §3C; 0.61.0 Series 3 part 3): what would stop verifying, by object kind, and every ref that holds it.
//! **They write nothing**, and read no seed.
//!
//! The plan is the verdict `verify` would give, asked of a policy that has already lost the key: every object a local ref reaches (blocks, ref-states, tags and
//! ref-updates, the four kinds publication trust judges) is judged against the repository's policy now and against the policy after the departure, and **an
//! object that verifies now and would not afterwards is listed**. An object that fails today is not the plan's to name (`verify` says it already).
//!
//! * **`remove` K:** the policy without K. Everything K signed that no other adopted key also signed stops verifying.
//! * **`retire` K [`--at …`]:** the policy with K retired at the point the command would record. **At the default point nothing stops verifying**, and the plan says so.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use prikk_error::Result;
use prikk_object::{
    BlockPayload, ObjectEnvelope, ObjectId, ObjectType, RefStatePayload, TagPayload,
};

use super::the_point;
use crate::foundation::layout::RepositoryLayout;
use crate::object_store::{ObjectReadSnapshot, ObjectReader};
use crate::refs::RefStore;
use crate::trust::{MaintainerTrustPolicy, RetiredAdoption, verify_trusted_publication_envelope};
use crate::trust_chain::derive::derive_trust_set;

/// What a departure of a key would do to what verifies.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct DeparturePlan {
    /// The key.
    pub key_id: String,
    /// How many objects of each kind (`block`, `ref-state`, `tag`, `ref-update`) would stop verifying. Empty: nothing would.
    pub stops: BTreeMap<&'static str, usize>,
    /// How many of `stops` **only closed branches reach** (0.66.0): `verify` will list those as set aside and not fail on them. Closed as
    /// `verify` means it, under the policy after the departure.
    pub noted: usize,
    /// Every local ref whose history holds such an object, sorted.
    pub refs: Vec<String>,
    /// For a retirement: the point, one `<ref>=<block>:<ref-state>` per ref, as `trust statement retire --at` takes it (0.61.0 Series 4: a statement cannot read the refs, so
    /// the point it fixes under its signature is copied from here). Empty for a removal.
    pub statement_point: Vec<String>,
    /// 0.68.0 Series 1e: **the key is adopted as another id too** (a pair an earlier prikk allowed), so the departure of this id leaves the key sealing as that one.
    /// `None` for a key adopted under this id alone.
    pub still_adopted: Option<crate::KeyStillAdopted>,
    /// For a removal (0.68.0): **the other id under which this id's key was retired** (a pair an earlier prikk allowed). A retired key is not adopted again, so this id is
    /// not added back once removed, and what it signed stops verifying for good. `None` otherwise, and for a retirement.
    pub retired_as: Option<String>,
    /// **The blocks of other keys that come after the point** (0.69.0 Series 1c), per ref that holds stopped work: they still verify, and a new branch from the point leaves
    /// them out, so a person is told how much of other people's work is on the stopped refs before choosing the way on. Empty for a removal and when nothing stops.
    pub others_after_the_point: Vec<OthersAfterThePoint>,
    /// For a move of a retired key's point: **this repository's format cannot hold the record** (a format-9 or 10 repository), so the move needs `prikk format upgrade --to 11`
    /// first. The plan says so, and writes nothing either way.
    pub needs_format_11: bool,
}

/// The blocks signed by other adopted keys after the point, on one ref (see [`DeparturePlan::others_after_the_point`]).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct OthersAfterThePoint {
    /// The ref.
    pub ref_name: String,
    /// How many such blocks its history holds after the point.
    pub blocks: usize,
    /// How many each signing key id signed, sorted by id.
    pub by_key: Vec<(String, usize)>,
}

/// What asking for a plan came to (0.68.0 Series 3 W2): the plan, or **nothing to plan**, as the verb itself has it. `remove` of a key that is not adopted is a verb with nothing to
/// do (it exits 0, and says so); a plan of it is the same: the plan is of an action the verb would take. `retire` of such a key is a refusal, and so is its plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Planned {
    /// What the departure would do.
    Plan(DeparturePlan),
    /// A removal of a key that is not adopted: nothing would change, so there is nothing to plan. `why` says how the key left (retired, removed, never adopted), from the one
    /// derivation this plan read, and **is the same sentence whichever side of a trust change the key was read on**.
    NothingToPlan {
        /// How the key is not adopted.
        why: String,
    },
}

/// Which departure to plan.
#[derive(Debug, Clone, Copy)]
pub enum Departure<'a> {
    /// `trust maintainer remove`: this key's signatures never count.
    Remove,
    /// `trust maintainer retire [--at …]`: what the key signed counts up to the point (every local tip when `at` is empty).
    Retire {
        /// The `--at <ref>=<block>` pairs.
        at: &'a [(String, ObjectId)],
    },
}

fn kind_of(object_type: ObjectType) -> Option<&'static str> {
    match object_type {
        ObjectType::Block => Some("block"),
        ObjectType::RefState => Some("ref-state"),
        ObjectType::Tag => Some("tag"),
        ObjectType::RefUpdate => Some("ref-update"),
        _ => None,
    }
}

/// Plan `departure` of `key_id`. **Writes nothing and takes no lock.**
///
/// # Errors
/// [`prikk_error::PrikkError::Precondition`] for a retirement of a key that is not adopted, or an `--at` that names no tip; the store's own errors for an unreadable ref or object.
/// A removal of a key that is not adopted is not an error: [`Planned::NothingToPlan`].
pub fn plan_departure(
    layout: &RepositoryLayout,
    key_id: &str,
    departure: Departure<'_>,
) -> Result<Planned> {
    layout.require_current_format()?;
    let derived = derive_trust_set(layout)?;
    #[cfg(feature = "test-support")]
    crate::foundation::test_hooks::pause_for_test("PRIKK_TEST_PAUSE_AFTER_DEPARTURE_DERIVED");
    plan_departure_of(layout, derived, key_id, departure)
}

/// [`plan_departure`] of a derivation the caller already holds: **`remove` takes its plan from the derivation it acts on, under its lock** (0.69.0 Series 1b T2), so the words
/// it prints and the removal it makes are of one read of the trust set.
///
/// # Errors
/// As [`plan_departure`].
pub(crate) fn plan_departure_of(
    layout: &RepositoryLayout,
    derived: crate::trust_chain::derive::DerivedTrust,
    key_id: &str,
    departure: Departure<'_>,
) -> Result<Planned> {
    // The rule is the verbs' own ([`crate::trust::check_adopted`]): a plan is of an action the verb would take, and the verb has nothing to do for a removal of a key that is not
    // adopted (`ActionRefusal::is_nothing_to_do`). The answer comes from this one derivation: the command reads the trust set nowhere else first.
    let verb = match departure {
        Departure::Remove => "remove",
        Departure::Retire { .. } => "retire",
    };
    // A retirement of a retired key **with `--at`** is a move of its point; without `--at` it is the refusal the verb gives (naming `--at`).
    let tightening = matches!(departure, Departure::Retire { at } if !at.is_empty())
        && derived.retired.iter().any(|gone| gone.key_id == key_id)
        && !derived.adopted.iter().any(|key| key.key_id == key_id);
    if !tightening {
        if let Err(refusal) = crate::trust::check_adopted(&derived, key_id, verb) {
            // The sentence is the verb's own (`remove_trusted_maintainer`'s), from the same function. A retired key is a refusal for `remove` too.
            return match refusal.into_nothing_to_do() {
                Ok(why) => Ok(Planned::NothingToPlan { why }),
                Err(refusal) => Err(refusal.into_verb_error()),
            };
        }
    }
    let Some(public_key) = derived
        .adopted
        .iter()
        .find(|key| key.key_id == key_id)
        .map(|key| key.public_key)
        .or_else(|| {
            tightening
                .then(|| derived.retired.iter().find(|gone| gone.key_id == key_id))
                .flatten()
                .map(|gone| gone.public_key)
        })
    else {
        return Err(prikk_error::PrikkError::Integrity(
            "an adopted key is not in the adopted set".to_string(),
        ));
    };
    // 0.69.0 Series 1c: **a plan of a move is judged as the move is** (`check_tightening`, the one check): a point that is not within every point the key has is refused, and a
    // point that is where the key is already is nothing to plan. It reads the derivation the plan reads.
    if let (true, Departure::Retire { at }) = (tightening, departure) {
        let point = the_point(layout, at)?;
        if let super::Tightening::AlreadyThere =
            super::check_tightening(layout, &derived, key_id, &point)?
        {
            return Ok(Planned::NothingToPlan {
                why: format!("{key_id}'s point is already where --at names it"),
            });
        }
    }
    let needs_format_11 = tightening && !derived.admits_move_earlier;
    let still_adopted = crate::trust_chain::key_pairs::still_adopted(&derived, key_id);
    let retired_as = match departure {
        Departure::Remove => crate::trust_chain::key_pairs::retired_as(&derived, key_id).cloned(),
        Departure::Retire { .. } => None,
    };
    // 0.67.0 fix round 1 F3: the policy is built from the one derivation the check above read, as `trust maintainer list` does (N1). A second
    // derivation could read the state after a trust change that landed between them: this plan takes no lock.
    let now = crate::trust::maintainer_trust_policy_of(layout, derived)?;
    let mut statement_point = Vec::new();
    let mut new_point: Option<crate::trust_chain::TrustPoint> = None;
    let mut after = MaintainerTrustPolicy {
        keys: now
            .keys
            .iter()
            .filter(|adopted| adopted.key_id != key_id)
            .cloned()
            .collect(),
        retired: now.retired.clone(),
    };
    let tightened_from = if tightening {
        after.retired.iter().position(|gone| gone.key_id == key_id)
    } else {
        None
    };
    if let Departure::Retire { at } = departure {
        let point = the_point(layout, at)?;
        new_point = Some(point.clone());
        statement_point = point
            .refs
            .iter()
            .map(|entry| {
                format!(
                    "{}={}:{}",
                    entry.ref_name,
                    entry.tip_block.to_hex(),
                    entry
                        .tip_ref_state
                        .map_or_else(String::new, |state| state.to_hex())
                )
            })
            .collect();
        if let Some(slot) = tightened_from.and_then(|index| after.retired.get_mut(index)) {
            let tighter = slot.tightened(point);
            *slot = tighter;
        } else {
            after
                .retired
                .push(RetiredAdoption::proposed(layout, key_id, public_key, point));
        }
    }
    let store = ObjectReadSnapshot::open(layout)?;
    let mut judged: HashMap<ObjectId, Option<&'static str>> = HashMap::new();
    // Whether the walk from an object meets a departed one, kept across the refs: **each object is read once however many refs reach it**.
    let mut meets: HashMap<ObjectId, bool> = HashMap::new();
    let mut stops: BTreeMap<&'static str, BTreeSet<ObjectId>> = BTreeMap::new();
    let mut refs = BTreeSet::new();
    let ref_store = RefStore::new(layout.clone());
    let mut pointers = ref_store.list_ref_pointers()?;
    pointers.retain(|pointer| !pointer.ref_name.starts_with("remotes/"));
    let tips: Vec<(String, ObjectId)> = pointers
        .iter()
        .map(|pointer| (pointer.ref_name.clone(), pointer.ref_state_id))
        .collect();
    // The branches `verify` will count as closed: closed by a state that still counts afterwards.
    let mut closed = BTreeSet::new();
    for pointer in &pointers {
        if let Some(state) = store.read_object(pointer.ref_state_id)? {
            if crate::history_gate::closes_its_branch(&pointer.ref_name, &state)
                && verify_trusted_publication_envelope(&after, &state).is_ok()
            {
                closed.insert(pointer.ref_name.clone());
            }
        }
    }
    // Open refs first: what the walk then reads from a closed branch, no open ref reaches. Each such object is kept with what it names.
    pointers.sort_by_key(|pointer| closed.contains(&pointer.ref_name));
    let mut aside: HashMap<ObjectId, Vec<ObjectId>> = HashMap::new();
    let mut noted_updates: BTreeSet<ObjectId> = BTreeSet::new();
    // 0.67.0 N2: the log is read once for every ref (it was read and decoded once per ref: 1.98 s at 2,000 tags on 0.66.0).
    let mut logs = crate::refs::log_records_by_ref(layout)?;
    for pointer in pointers {
        let set_aside = closed.contains(&pointer.ref_name);
        let mut holds = false;
        // A ref-update lives in the ref's log, not in the object store: it is judged from there.
        let records = logs
            .remove(&crate::foundation::layout::ref_name_key_bytes(
                &pointer.ref_name,
            ))
            .unwrap_or_default();
        for record in records {
            let id = record.envelope.object_id();
            let verdict = *judged
                .entry(id)
                .or_insert_with(|| departed(&now, &after, &record.envelope));
            if let Some(kind) = verdict {
                stops.entry(kind).or_default().insert(id);
                holds = true;
                if set_aside {
                    noted_updates.insert(id);
                }
            }
        }
        holds |= walk_meeting(pointer.ref_state_id, &mut meets, |id| {
            let Some(envelope) = store.read_object(id)? else {
                return Ok((false, Vec::new()));
            };
            let verdict = departed(&now, &after, &envelope);
            if let Some(kind) = verdict {
                stops.entry(kind).or_default().insert(id);
            }
            let next = next_of(&envelope);
            if set_aside {
                aside.insert(id, next.clone());
            }
            Ok((verdict.is_some(), next))
        })?;
        if holds {
            refs.insert(pointer.ref_name);
        }
    }
    // A received ref that reaches one keeps it a failure. Followed only where there is such a record to take back, and only until it meets
    // what is already walked.
    if stops.values().flatten().any(|id| aside.contains_key(id)) {
        let mut stack: Vec<ObjectId> = crate::received::list_received_pointers(layout)?
            .into_iter()
            .map(|pointer| pointer.ref_state_id)
            .collect();
        let mut seen = BTreeSet::new();
        while let Some(id) = stack.pop() {
            if let Some(next) = aside.remove(&id) {
                stack.extend(next);
            } else if !meets.contains_key(&id) && seen.insert(id) {
                if let Some(envelope) = store.read_object(id)? {
                    stack.extend(next_of(&envelope));
                }
            }
        }
    }
    let noted = noted_updates.len()
        + stops
            .values()
            .flatten()
            .filter(|id| aside.contains_key(id))
            .count();
    let others_after_the_point = match &new_point {
        Some(point) if !stops.is_empty() => {
            others_after_the_point(layout, &store, &after, point, &tips, &refs)?
        }
        _ => Vec::new(),
    };
    Ok(Planned::Plan(DeparturePlan {
        key_id: key_id.to_string(),
        noted,
        others_after_the_point,
        needs_format_11,
        stops: stops
            .into_iter()
            .map(|(kind, ids)| (kind, ids.len()))
            .collect(),
        refs: refs.into_iter().collect(),
        statement_point,
        still_adopted,
        retired_as,
    }))
}

/// **The blocks other keys signed after `point`, on each of `refs`** (0.69.0 Series 1c): a block the point does not hold, that still verifies under the policy after the
/// departure, counted by the key that signed it. The walk stops at what the point holds (it is closed under ancestors) and reads each block once per ref.
fn others_after_the_point(
    layout: &RepositoryLayout,
    store: &ObjectReadSnapshot,
    after: &MaintainerTrustPolicy,
    point: &crate::trust_chain::TrustPoint,
    tips: &[(String, ObjectId)],
    refs: &BTreeSet<String>,
) -> Result<Vec<OthersAfterThePoint>> {
    let reach = crate::trust_chain::point_reach::PointReach::compute(layout, point)?;
    let mut out = Vec::new();
    for (ref_name, ref_state_id) in tips.iter().filter(|(name, _)| refs.contains(name)) {
        let Some(state) = store.read_object(*ref_state_id)? else {
            continue;
        };
        let Some(&tip) = next_of(&state).first() else {
            continue;
        };
        let mut by_key: BTreeMap<String, usize> = BTreeMap::new();
        let mut seen = BTreeSet::new();
        let mut stack = vec![tip];
        while let Some(id) = stack.pop() {
            if reach.holds_block(&id) || !seen.insert(id) {
                continue;
            }
            let Some(envelope) = store.read_object(id)? else {
                continue;
            };
            if envelope.object_type != ObjectType::Block {
                continue;
            }
            if let Ok(key_id) = verify_trusted_publication_envelope(after, &envelope) {
                *by_key.entry(key_id).or_default() += 1;
            }
            stack.extend(next_of(&envelope));
        }
        let blocks: usize = by_key.values().sum();
        if blocks > 0 {
            out.push(OthersAfterThePoint {
                ref_name: ref_name.clone(),
                blocks,
                by_key: by_key.into_iter().collect(),
            });
        }
    }
    out.sort_by(|left, right| left.ref_name.cmp(&right.ref_name));
    Ok(out)
}

/// Whether the walk from `start` meets an object for which `read` says so. `read` gives an object's own answer and what it names; an object
/// answered for an earlier ref is not read again, because `meets` holds what was found from it.
fn walk_meeting(
    start: ObjectId,
    meets: &mut HashMap<ObjectId, bool>,
    mut read: impl FnMut(ObjectId) -> Result<(bool, Vec<ObjectId>)>,
) -> Result<bool> {
    // Depth first with an explicit stack: an object is answered once everything it names is.
    let mut open: HashMap<ObjectId, (bool, Vec<ObjectId>)> = HashMap::new();
    let mut stack = vec![start];
    while let Some(&id) = stack.last() {
        if meets.contains_key(&id) {
            stack.pop();
        } else if let Some((own, named)) = open.remove(&id) {
            let found = own || named.iter().any(|next| meets.get(next) == Some(&true));
            meets.insert(id, found);
            stack.pop();
        } else {
            let (own, named) = read(id)?;
            stack.extend(named.iter().filter(|next| !meets.contains_key(next)));
            open.insert(id, (own, named));
        }
    }
    Ok(meets.get(&start) == Some(&true))
}

/// The kind of `envelope` when it verifies against `now` and not against `after`.
fn departed(
    now: &MaintainerTrustPolicy,
    after: &MaintainerTrustPolicy,
    envelope: &ObjectEnvelope,
) -> Option<&'static str> {
    let kind = kind_of(envelope.object_type)?;
    let verifies_now = verify_trusted_publication_envelope(now, envelope).is_ok();
    (verifies_now && verify_trusted_publication_envelope(after, envelope).is_err()).then_some(kind)
}

/// What a walk of one object goes on to: a ref-state's target and previous state, a tag's block, a block's parents (every parent).
fn next_of(envelope: &ObjectEnvelope) -> Vec<ObjectId> {
    let mut next = Vec::new();
    match envelope.object_type {
        ObjectType::RefState => {
            if let Ok(payload) = RefStatePayload::decode_canonical(
                &envelope.canonical_payload,
                envelope.schema_version,
            ) {
                next.push(payload.target_object_id);
                next.extend(payload.previous_ref_state_id);
            }
        }
        ObjectType::Tag => {
            if let Ok(payload) = TagPayload::decode_canonical(&envelope.canonical_payload) {
                next.push(payload.target_block_id);
            }
        }
        ObjectType::Block => {
            if let Ok(payload) = BlockPayload::decode_canonical(&envelope.canonical_payload) {
                next.extend(payload.parent_block_ids);
                next.extend(payload.mainline_parent_id);
            }
        }
        _ => {}
    }
    next
}

#[cfg(test)]
mod tests;

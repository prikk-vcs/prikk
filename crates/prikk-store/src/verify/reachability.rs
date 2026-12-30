//! RFC 164 Rule E: reachability from committed state, for classifying a stored object's own
//! dangling reference as damage (the object making the reference is itself reachable) or an
//! unreferenced remnant (it is not). Computed fresh on every `verify`/`doctor` run, from committed
//! state only -- never from an object's own claims -- so a remnant that later becomes reachable
//! (a new branch created over it, say) is damage on the very next run; nothing here is cached
//! across runs.
//!
//! **Roots** (RFC 164 §5): every local ref's current RefState, every received ref's current
//! RefState, every blob a queued (unsealed) patch in any active WAL session references, and --
//! 0.56.0 step 3h (#9), widening this set to answer `verify`/`doctor`'s own `Patch`/`Blob`
//! question, not only `Block`/`RefState`'s -- every patch id [`crate::patch_set_digest::
//! patch_ids_pending`] names (3g's own `pending` predicate: a held patch a held claim names and
//! no held Block seals; reused here unmodified, never restated). **Expansion**: a RefState reaches
//! its own `target_object_id` (a Block or a Tag) and its own `previous_ref_state_id` (keeping a
//! ref's whole published lineage reachable, not only its current tip); a Tag reaches its
//! `target_block_id`; a Block reaches `parent_block_ids`, `patch_ids`, `snapshot_blob_ref`,
//! `mainline_parent_id`, and `merge_baseline_block_id` -- this is "a sealed block reached from
//! them" (RFC 164 §5): transitively, through every block's own parents; **and, since 0.56.0 step
//! 3h, a `Patch`** (whether reached as a pending root above, or transitively through a reachable
//! Block's own `patch_ids`) **reaches every Blob its own operations reference** (`CreateFile`'s
//! `blob_id`, `ReplaceBinary`'s `old_blob_id`/`new_blob_id`, a file-kind `DeleteNode`'s own
//! `old_blob_id` -- [`crate::patch_replay::decode::patch_referenced_blob_ids`], the identical
//! decoder the queued-patch root case below already uses). This is "with the blobs they name" from
//! the handoff's own wording: a pending patch's blobs are reached through this one new expansion
//! step, with no separate root needed for them.
//!
//! **Scope, narrower than the general principle**: only `Block`'s own existing missing-reference
//! check (`parent_block_ids`, `patch_ids`, `snapshot_blob_ref` -- `verify_block_payload`) is made
//! reachability-aware. The RefState, Tag and Attestation references are existence-checked by
//! `verify` today, but not through this walk: `RefState.target_object_id` and a Tag's
//! `target_block_id` by `ensure_ref_target_valid` (`refs/verify/scan.rs`), and
//! `required_attestation_ids` *and*, once present, each required attestation's own
//! `target_block_id` by `ensure_required_attestations_present` (0.49.0 step 5, round 2;
//! `AttestationPayload::decode_canonical` and the target-block check added 0.50.0 step 2 Part B).
//! **`previous_ref_state_id`, ruled (0.52.0 step 0, Part C1):** this comment used to call it a
//! disclosed gap, "pending the owner's ruling" -- stale from the moment it was written.
//! `verify_received_refs` (`verify.rs`) already requires it, directly, for a **received** ref's own
//! current tip: one link, checked by reading the previous `RefState` and failing if it is absent.
//! That check landed thirteen minutes after this comment did (0.49.0 step 5, round 2 item 1) and
//! this doc was never updated. For a **local** ref, the same existence requirement holds
//! transitively, through the ref log's own replay (`refs/verify/scan.rs`'s `verify_update`, which
//! decodes every `new_ref_state_id` in sequence and checks each link's own `old_ref_state_id`
//! against the previous record -- so every non-genesis tip's own previous link was itself already
//! read and decoded, not merely compared by id). No other `RefState`'s own previous link is
//! checked anywhere: a superseded received tip from before 0.49.0 may genuinely lack its own chain,
//! and `verify` passes over it, by design. **0.56.0 step 3h adds forward expansion for a sealed or
//! pending `Patch`'s own referenced blobs (above), but still no missing-reference *existence*
//! check for them**: `verify_block_payload`'s own `UnreferencedRemnant`-vs-damage classification
//! stays Block-only (`parent_block_ids`, `patch_ids`, `snapshot_blob_ref`) -- a Patch whose own
//! `blob_id`/`old_blob_id`/`new_blob_id` names a Blob this repository never wrote is not reported
//! as damage by anything today, and this round does not change that; it only widens
//! *reachability*, never *existence checking*. `RecognitionClaim`'s own references are never
//! touched: they are "never trust-conferring and never existence-checked" by standing design (the
//! `ObjectType` doc), and reachability classification must not contradict that.
//!
//! **A reference this walk cannot read is never expanded past.** A missing or undecodable object is
//! simply not added to the reachable set and nothing is pushed from it -- the walk only ever trusts
//! an object's own claims once that very object was itself read and decoded successfully, matching
//! the rule's own security requirement.

use std::collections::{BTreeMap, BTreeSet};

use prikk_error::Result;
use prikk_object::{
    BlockPayload, ObjectEnvelope, ObjectId, ObjectType, RefStatePayload, TagPayload,
};

use crate::foundation::layout::{DEFAULT_ACTIVE_NAME, RepositoryLayout};
use crate::object_store::ObjectReader;
use crate::received::list_received_pointers;
use crate::refs::{PointerIndexReplay, pointer_summaries_of};
use crate::wal::{Wal, WalReplay};

/// `default_replay`: the `WalReplay` stage's own already-decoded result for
/// [`DEFAULT_ACTIVE_NAME`], when one exists. RFC 167 D5: this walk used to call `Wal::replay()` on
/// `default` a second time, unconditionally -- paying a (possibly hostile) WAL's decode cost twice
/// per `verify`, which is what RFC 167's M5 regression actually was (bisected to this module's own
/// introduction, `03d3be22`). Reusing the caller's own result for `default` closes it, mirroring
/// `verify_queued_patch_connectivity`'s identical fix for the same cost (RFC 162 Addendum 1 fix 4).
/// Every other active session has no shared result to reuse and is still replayed fresh -- the same
/// asymmetry `verify_queued_patch_connectivity` already has, for the same reason.
pub(super) fn compute_reachable_object_ids(
    layout: &RepositoryLayout,
    object_store: &impl ObjectReader,
    default_replay: Option<&WalReplay>,
    pointers_read: &Result<PointerIndexReplay>,
) -> Result<BTreeSet<ObjectId>> {
    compute_reachability(
        layout,
        object_store,
        default_replay,
        pointers_read,
        &BTreeMap::new(),
    )
    .map(|reached| reached.all)
}

/// What the one walk reached, and **from where** (0.60.0 J-2b, RFC 172 §3D): `all` is every object any root reaches (the set the walk has always
/// returned); `local` is the subset reached from a **local** root (a ref that is not under `remotes/`, tags included, a pending patch, a queued
/// patch's blobs). An object in `all` and not in `local` is **received only**: reached from nothing but `remotes/` refs.
pub(super) struct Reachability {
    pub(super) all: BTreeSet<ObjectId>,
    pub(super) local: BTreeSet<ObjectId>,
    /// 0.71.0 Series 3c: what a record of the trust chain names (a retirement's point), and what that reaches, **less what `local` holds** (the excuse asks `local` first). Not `local` (a record is not a ref), and **not received-only either**: history a retirement
    /// stands on is not a note when it does not replay.
    pub(super) trust_reached: BTreeSet<ObjectId>,
    /// 0.66.0: what **closed local branches reach and nothing else does** (no open branch, tag, received ref or pending patch), each with the
    /// first such branch's name. A subset of `local`.
    pub(super) closed_only: BTreeMap<ObjectId, String>,
    /// 0.71.0: **why this walk did not finish**, or `None` when it did. A walk is finished when every id it was asked to read was read: a root, or an object a read
    /// object names, that is **absent** (`Ok(None)`) or **cannot be read** (`Err`), or a trust chain that does not derive, leaves it unfinished. `verify` ignores
    /// this (it says each of those where it belongs); `archive export` filters only when it is `None` (RFC 155 R1: in doubt, nothing is left out).
    pub(super) incomplete: Option<String>,
}

/// The local branches whose current RefState closes them **and is itself trusted** (`counts`), by name, with that RefState's id. **A distrusted
/// record does not decide how distrusted records are judged:** a pointer whose RefState cannot be read, does not say so under its own name, or is
/// not signed by a key that counts, is not closed, and what it reaches is judged as an open branch's.
pub(super) fn closed_branches(
    object_store: &impl ObjectReader,
    pointers_read: &Result<PointerIndexReplay>,
    mut counts: impl FnMut(&ObjectEnvelope) -> bool,
) -> Result<BTreeMap<String, ObjectId>> {
    let mut closed = BTreeMap::new();
    for pointer in pointer_summaries_of(pointers_read.as_ref().map_err(Clone::clone))? {
        let Ok(Some(envelope)) =
            object_store.read_typed(pointer.ref_state_id, ObjectType::RefState)
        else {
            continue;
        };
        if crate::history_gate::closes_its_branch(&pointer.ref_name, &envelope) && counts(&envelope)
        {
            closed.insert(pointer.ref_name, pointer.ref_state_id);
        }
    }
    Ok(closed)
}

/// The one walk, with provenance: the open local roots first, then each closed branch, then the received roots, each continuing the same walk past
/// what is already reached, so every object is read once and **there is no second walk**. A received root that arrives at something only a closed
/// branch had reached takes it, and everything behind it, out of `closed_only` (from the references already read).
pub(super) fn compute_reachability(
    layout: &RepositoryLayout,
    object_store: &impl ObjectReader,
    default_replay: Option<&WalReplay>,
    pointers_read: &Result<PointerIndexReplay>,
    closed: &BTreeMap<String, ObjectId>,
) -> Result<Reachability> {
    compute_reachable_object_ids_with_pending_roots(
        layout,
        object_store,
        default_replay,
        pointers_read,
        closed,
        true,
    )
}

/// 0.56.0 step 3h test-support seam for a red control: [`compute_reachable_object_ids`] with the
/// new pending-patch root case (above) disabled -- reproduces the exact pre-3h gap this round
/// closes (a pending patch, and the blob it names, wrongly counted `unreached`) without a
/// process-global toggle. A parameter, not an env var, for the identical reason 3g's own red
/// control (`patch_ids_pending_disabling_held_block_subtraction_for_test`) gives: `cargo test -p
/// prikk-store --lib` runs this crate's whole suite in one process, in parallel, and
/// `std::env::set_var` would race every other test in the same binary that also calls this
/// function while this one has it set. `#[cfg(test)]`, not `feature = "test-support"`: this
/// function's own type (`pub(super)`, not `pub`) is already invisible outside this crate, so
/// nothing in `prikk-cli`'s own cross-crate integration suite could ever call it regardless of
/// feature gate -- its one real caller is this crate's own `#[cfg(test)] mod tests`, in the same
/// compilation unit, which is exactly what `#[cfg(test)]` (unlike `feature = "test-support"`)
/// guarantees always compiles together, with no risk of the lib-only `--features test-support`
/// build flagging it as dead code (confirmed: `cargo clippy --all-targets --features
/// test-support` did flag it when this was gated by the feature instead, for exactly that
/// reason, matching 3g's own report of the identical trap one level up in `patch_set_digest.rs`).
#[cfg(test)]
pub(super) fn compute_reachable_object_ids_excluding_pending_roots_for_test(
    layout: &RepositoryLayout,
    object_store: &impl ObjectReader,
    default_replay: Option<&WalReplay>,
    pointers_read: &Result<PointerIndexReplay>,
) -> Result<BTreeSet<ObjectId>> {
    compute_reachable_object_ids_with_pending_roots(
        layout,
        object_store,
        default_replay,
        pointers_read,
        &BTreeMap::new(),
        false,
    )
    .map(|reached| reached.all)
}

fn compute_reachable_object_ids_with_pending_roots(
    layout: &RepositoryLayout,
    object_store: &impl ObjectReader,
    default_replay: Option<&WalReplay>,
    pointers_read: &Result<PointerIndexReplay>,
    closed: &BTreeMap<String, ObjectId>,
    include_pending_roots: bool,
) -> Result<Reachability> {
    let mut reached: BTreeSet<ObjectId> = BTreeSet::new();
    let mut frontier: Vec<ObjectId> = Vec::new();
    let incomplete: std::cell::RefCell<Option<String>> = std::cell::RefCell::new(None);
    let note_incomplete = |why: String| {
        let mut slot = incomplete.borrow_mut();
        if slot.is_none() {
            *slot = Some(why);
        }
    };
    // 0.71.0: what a record of the trust chain names is a root (a retirement's point, a signed record's statement; *reached*, and judged as before). A chain that does not derive is
    // `verify`'s to say (`check_chain`); here it only leaves the walk unfinished.
    // They are reached, **not local**: what a record names is not thereby something a local ref published, so the judgement of an object (`local`) is the one it had
    // before, and they are walked with the received roots below.
    let mut trust_named: Vec<ObjectId> = Vec::new();
    if include_pending_roots {
        match crate::trust_chain::named_objects::named_objects(layout) {
            Ok(named) => trust_named = named,
            Err(err) => note_incomplete(format!("the trust chain does not derive: {err}")),
        }
    }

    // 0.59.0 RS2a: the pointers are the caller's one read, made before `object_store` was opened (`verify`'s ref view).
    for pointer in pointer_summaries_of(pointers_read.as_ref().map_err(Clone::clone))? {
        if !closed.contains_key(&pointer.ref_name) {
            frontier.push(pointer.ref_state_id);
        }
    }
    // 0.56.0 step 3h (#9): every pending patch (3g's own predicate, reused unmodified) is a root
    // too -- "reached by no pending patch" is one of the three disjuncts `verify`/`doctor`'s own
    // rule now tests. Pushed onto the same frontier as every other root, so the ordinary walk
    // below both marks the patch itself reached and (via `expand_frontier`'s new `Patch` arm)
    // reaches every blob its own operations name -- "with the blobs they name," the handoff's own
    // wording, falls out of this one addition with no separate blob root needed.
    if include_pending_roots {
        // 0.72.0: a claim taken back (`prikk sync unaccept`) roots nothing, so its patches read as unreached, as after `uncommit`. A log that cannot be read leaves every claim
        // counting here (nothing is called unreached because of it); `verify` reports the log itself (`check_appended_file_tails`).
        for patch_id in crate::patch_set_digest::patch_ids_pending_whatever_the_log(layout)? {
            frontier.push(patch_id);
        }
    }
    for name in layout.active_session_names()? {
        let replay_owned;
        let replay = if name == DEFAULT_ACTIVE_NAME {
            match default_replay {
                Some(replay) => replay,
                None => continue,
            }
        } else {
            let Ok(fresh) = Wal::for_layout(layout, &name).replay() else {
                continue;
            };
            replay_owned = fresh;
            &replay_owned
        };
        for record in &replay.records {
            let Ok(blob_ids) = crate::patch_replay::decode::patch_referenced_blob_ids(
                &record.envelope.canonical_payload,
                record.envelope.schema_version,
            ) else {
                continue;
            };
            reached.extend(blob_ids);
        }
    }

    // F1: what a patch only *names* (the old content a file delete records) is not an object the repository must hold. Not held, it is not a hole in the walk -- unless a container holds a
    // record of it (the index lost it), which is asked once for all of them after the walk.
    let needed_ids: std::cell::RefCell<BTreeSet<ObjectId>> =
        std::cell::RefCell::new(BTreeSet::new());
    let named_ids: std::cell::RefCell<BTreeSet<ObjectId>> =
        std::cell::RefCell::new(BTreeSet::new());
    let unheld_named: std::cell::RefCell<BTreeSet<ObjectId>> =
        std::cell::RefCell::new(BTreeSet::new());
    // `None` for an id already reached, or one that is missing or unreadable: not reachable, and nothing to expand past it. Its own absence (if
    // this id was itself a dangling reference) is reported by whichever existing check named it; this walk only builds forward from what it reads.
    let step = |id: ObjectId, reached: &mut BTreeSet<ObjectId>| {
        if reached.contains(&id) {
            return None;
        }
        let envelope = match object_store.read_object(id) {
            Ok(Some(envelope)) => envelope,
            Ok(None) => {
                if named_ids.borrow().contains(&id) && !needed_ids.borrow().contains(&id) {
                    unheld_named.borrow_mut().insert(id);
                } else {
                    note_incomplete(format!("{id} is named and not held"));
                }
                return None;
            }
            Err(err) => {
                note_incomplete(format!("{id} cannot be read: {err}"));
                return None;
            }
        };
        reached.insert(id);
        let (next, named) = expand_frontier_classified(&envelope);
        // Every id that anything but a file delete names is *needed* (a Block names its Patches and snapshot, a checkpoint's manifest names its content Blobs, ...); only a Patch's
        // delete operations name without needing. A Blob a manifest names and a delete also names is needed, whichever is met first.
        let mut named_set = named_ids.borrow_mut();
        let mut needed_set = needed_ids.borrow_mut();
        for id in &next {
            if envelope.object_type == ObjectType::Patch && named.contains(id) {
                named_set.insert(*id);
            } else {
                needed_set.insert(*id);
            }
        }
        Some(next)
    };
    // Open local roots first: an object one of them reaches is read once and is never set aside.
    while let Some(id) = frontier.pop() {
        if let Some(next) = step(id, &mut reached) {
            frontier.extend(next);
        }
    }
    let mut aside: BTreeMap<ObjectId, (&str, Vec<ObjectId>)> = BTreeMap::new();
    for (name, root) in closed {
        frontier.push(*root);
        while let Some(id) = frontier.pop() {
            if let Some(next) = step(id, &mut reached) {
                frontier.extend(next.iter().copied());
                aside.insert(id, (name.as_str(), next));
            }
        }
    }
    let local = reached.clone();
    for pointer in list_received_pointers(layout)? {
        frontier.push(pointer.ref_state_id);
    }

    while let Some(id) = frontier.pop() {
        if let Some((_, next)) = aside.remove(&id) {
            frontier.extend(next);
        } else if let Some(next) = step(id, &mut reached) {
            frontier.extend(next);
        }
    }
    // What the trust chain names is walked last, past what is already reached: an object only a closed branch reaches **stays set aside** (a point names the branch's tip, and
    // that must not make a closed branch's records count again), and one nothing else reaches is reached and judged as a received one.
    // 0.71.0 fix 1.3: what only the trust chain names and the repository was never given (a retirement's point on a branch a follower is not sent) is not a hole in the walk:
    // **unless a record of it is in a container**, which means the index lost it.
    // 0.71.0 Series 3c: what the trust chain names, and what that reaches, on its own (so that an object a retirement stands on is never taken for received-only history).
    let mut trust_reached: BTreeSet<ObjectId> = BTreeSet::new();
    let mut trust_stack: Vec<ObjectId> = trust_named.clone();
    while let Some(id) = trust_stack.pop() {
        // What a local root reaches is not asked again: the excuse asks `local` first, so the answer is the same and the walk reads less.
        if trust_reached.contains(&id) || local.contains(&id) {
            continue;
        }
        if let Ok(Some(envelope)) = object_store.read_object(id) {
            trust_reached.insert(id);
            trust_stack.extend(expand_frontier(&envelope));
        }
    }
    for id in trust_named {
        if !reached.contains(&id) && matches!(object_store.read_object(id), Ok(None)) {
            match crate::object_store::a_container_holds_a_record_of(layout, id) {
                Ok(false) => continue,
                Ok(true) => note_incomplete(format!(
                    "{id} is named by the trust chain, is in a container, and is not in the object index"
                )),
                Err(err) => note_incomplete(format!(
                    "{id} is named by the trust chain and the containers cannot be searched for it: {err}"
                )),
            }
        }
        frontier.push(id);
    }
    while let Some(id) = frontier.pop() {
        if let Some(next) = step(id, &mut reached) {
            frontier.extend(next);
        }
    }
    // F1: the blobs only a file delete names and the object index does not list: **one** search of the Blob container for all of them. One a container holds means the index lost it.
    let unheld = unheld_named.into_inner();
    if !unheld.is_empty() {
        match crate::object_store::blob_container_holds_records_of(layout, &unheld) {
            Ok(found) => {
                if let Some(id) = found.iter().next() {
                    note_incomplete(format!(
                        "{id} is named by a patch, is in a container, and is not in the object index"
                    ));
                }
            }
            Err(err) => note_incomplete(format!(
                "{} object(s) a patch only names are not held and the containers cannot be searched for them: {err}",
                unheld.len()
            )),
        }
    }
    // A received root's own pointer list that cannot be read is an `Err` above (`?`), which the caller reads as unfinished.
    Ok(Reachability {
        all: reached,
        local,
        trust_reached,
        closed_only: aside
            .into_iter()
            .map(|(id, (name, _))| (id, name.to_string()))
            .collect(),
        incomplete: incomplete.into_inner(),
    })
}

/// **Series 3f, for a sentence nobody wrote a hint for**: a message that says an object is missing or not held (`"missing"`, `"not held"`, `"does not hold"`, `"not listed"`) and names one by its id. When a container
/// holds a record of such an id and the object index does not list it, this is the sentence's advice (what to do, and that nothing is lost); `None` otherwise, and `None` when the message already says it. Asked
/// **only when a message is about to be printed**; the containers are not read for a message that says nothing of the kind.
#[must_use]
pub fn index_lost_advice(layout: &RepositoryLayout, message: &str) -> Option<String> {
    let says_not_held = [
        "missing",
        "not held",
        "does not hold",
        "not listed",
        "not hold",
    ]
    .iter()
    .any(|phrase| message.contains(phrase));
    if !says_not_held || message.contains(crate::object_store::INDEX_LOST_IT) {
        return None;
    }
    // 0.73.0 part 3: the advice is for an object **the index does not list**. A sentence names other ids too (a tag's own id, a block that is held), and a container holds those:
    // asking the containers alone made the advice appear beside every such sentence. Without a readable index nothing can be said to be absent from it.
    let Ok(index) = crate::object_store::ObjectReadSnapshot::open(layout) else {
        return None;
    };
    let mut seen: Vec<&str> = Vec::new();
    for token in message.split(|c: char| !c.is_ascii_hexdigit()) {
        if token.len() != 64 || seen.contains(&token) {
            continue;
        }
        seen.push(token);
        let Ok(id) = token.parse::<ObjectId>() else {
            continue;
        };
        if !index.index_lists(id) && crate::object_store::object_index_lost_it(layout, id) {
            return Some(format!(
                " ({token}: a container holds it and the object index does not list it: {})",
                crate::object_store::INDEX_LOST_IT
            ));
        }
    }
    None
}

/// 0.71.0 Series 2: what `archive export` filters by -- **`verify`'s own walk** (one function, [`compute_reachability`]), read for the export's five locks, and whether it
/// finished.
pub(crate) struct ArchiveReach {
    /// Every object any root reaches (a local ref's state, a received one's, accepted work not yet sealed, what the trust chain names).
    pub(crate) reached: BTreeSet<ObjectId>,
    /// `None` when the walk finished; otherwise the first thing it could not read or find. The export then leaves nothing out.
    pub(crate) incomplete: Option<String>,
    /// What the received index looks like (fix 1.1): the received refs are roots of the walk, and a file that lost records cannot say so.
    pub(crate) received: crate::received::received_index::ReceivedIndexShape,
}

/// The walk for the archive. **Never an `Err`**: whatever cannot be read is a walk that did not finish, which the export answers by carrying everything.
pub(crate) fn reach_for_archive(layout: &RepositoryLayout) -> ArchiveReach {
    let received = crate::received::received_index::shape_for_archive(layout);
    let unfinished = |why: String| ArchiveReach {
        reached: BTreeSet::new(),
        incomplete: Some(why),
        received: received.clone(),
    };
    let store = match crate::object_store::ObjectReadSnapshot::open(layout) {
        Ok(store) => store,
        Err(err) => return unfinished(format!("the object index cannot be read: {err}")),
    };
    let pointers = crate::refs::replay_pointer_index(layout);
    if let Err(err) = &pointers {
        return unfinished(format!("the ref pointer index cannot be read: {err}"));
    }
    // The pointer index and the ref log must agree: a pointer file that is gone, or cut at a record, reads as "no refs", which would make everything unreached.
    if let Err(why) = pointers_agree_with_the_log(layout, &pointers) {
        return unfinished(why);
    }
    let replay = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME).replay();
    match compute_reachability(
        layout,
        &store,
        replay.as_ref().ok(),
        &pointers,
        &BTreeMap::new(),
    ) {
        Ok(reached) => ArchiveReach {
            reached: reached.all,
            incomplete: reached.incomplete,
            received: received.clone(),
        },
        Err(err) => unfinished(format!(
            "the walk could not read what it starts from: {err}"
        )),
    }
}

/// Whether the local pointers and the ref log say the same thing: every ref the log has, at the state of its **last** update, is a pointer at that state, and every pointer
/// is a ref the log has. At an export (under the five locks, after the in-flight refusal) an honest repository agrees; a pointer index that is gone or cut does not, and the
/// walk from it would find no roots.
fn pointers_agree_with_the_log(
    layout: &RepositoryLayout,
    pointers: &Result<PointerIndexReplay>,
) -> std::result::Result<(), String> {
    let mut in_log: BTreeMap<String, (u64, ObjectId)> = BTreeMap::new();
    match crate::refs::read_and_decode_ref_log(layout, "verify-scan") {
        Ok(Some(decoded)) => {
            for envelope in decoded.replay.envelopes() {
                let update =
                    prikk_object::RefUpdatePayload::decode_canonical(&envelope.canonical_payload)
                        .map_err(|err| format!("a ref log record does not decode: {err}"))?;
                let newer = in_log
                    .get(&update.ref_name)
                    .is_none_or(|(seq, _)| update.update_seq >= *seq);
                if newer {
                    in_log.insert(
                        update.ref_name,
                        (update.update_seq, update.new_ref_state_id),
                    );
                }
            }
        }
        Ok(None) => {}
        Err(err) => return Err(format!("the ref log cannot be read: {err}")),
    }
    let summaries = pointer_summaries_of(pointers.as_ref().map_err(Clone::clone))
        .map_err(|err| format!("the ref pointer index cannot be read: {err}"))?;
    if summaries.len() != in_log.len() {
        return Err(format!(
            "the ref pointer index names {} ref(s) and the ref log {}",
            summaries.len(),
            in_log.len()
        ));
    }
    for pointer in summaries {
        match in_log.get(&pointer.ref_name) {
            Some((_, state)) if *state == pointer.ref_state_id => {}
            _ => {
                return Err(format!(
                    "the ref pointer index and the ref log do not agree about {}",
                    pointer.ref_name
                ));
            }
        }
    }
    Ok(())
}

/// The positions, among `ids` (one per sound record of a container, in order), of the records a **later record of the same id** replaces. The one decision
/// `verify` (which record of a Block or a RefState it judges) and `archive export` (which record travels) share: **the last one**.
pub(crate) fn superseded_positions(ids: &[ObjectId]) -> BTreeSet<usize> {
    let mut latest: BTreeMap<ObjectId, usize> = BTreeMap::new();
    for (position, id) in ids.iter().enumerate() {
        latest.insert(*id, position);
    }
    ids.iter()
        .enumerate()
        .filter(|(position, id)| latest.get(id) != Some(position))
        .map(|(position, _)| position)
        .collect()
}

/// The frontier-expansion step (0.52.0 step 0, Part C1): given one already-decoded, already-reached
/// object, which further ids does reachability extend to through it. A pure function over the
/// envelope alone -- no object-store read, no layout -- so the archive's own closure pass (which
/// builds its own id-to-references map from a streamed, already-decoded envelope, never a live
/// `ObjectReader`) can share this exact step rather than re-deriving an approximation of it. A
/// decode failure here means nothing is pushed, the same outcome the old inline `continue` gave:
/// this object is still marked reached by the caller, but the walk builds no further than it.
pub(crate) fn expand_frontier(envelope: &ObjectEnvelope) -> Vec<ObjectId> {
    expand_frontier_classified(envelope).0
}

/// [`expand_frontier`], and which of the ids it names are **only named** by a patch (the old content a file delete records: [`PatchBlobIds`](crate::patch_replay::decode::PatchBlobIds)). The
/// second list is a subset of the first; empty for every object but a Patch.
pub(crate) fn expand_frontier_classified(
    envelope: &ObjectEnvelope,
) -> (Vec<ObjectId>, Vec<ObjectId>) {
    let mut named_only = Vec::new();
    let mut next = Vec::new();
    match envelope.object_type {
        ObjectType::RefState => {
            let Ok(payload) = RefStatePayload::decode_canonical(
                &envelope.canonical_payload,
                envelope.schema_version,
            ) else {
                return (next, named_only);
            };
            next.push(payload.target_object_id);
            if let Some(previous) = payload.previous_ref_state_id {
                next.push(previous);
            }
        }
        ObjectType::Tag => {
            let Ok(payload) = TagPayload::decode_canonical(&envelope.canonical_payload) else {
                return (next, named_only);
            };
            next.push(payload.target_block_id);
        }
        ObjectType::Block => {
            let Ok(payload) = BlockPayload::decode_canonical(&envelope.canonical_payload) else {
                return (next, named_only);
            };
            next.extend(payload.parent_block_ids.iter().copied());
            next.extend(payload.patch_ids.iter().copied());
            if let Some(snapshot) = payload.snapshot_blob_ref {
                next.push(snapshot);
            }
            if let Some(mainline) = payload.mainline_parent_id {
                next.push(mainline);
            }
            if let Some(baseline) = payload.merge_baseline_block_id {
                next.push(baseline);
            }
        }
        // 0.56.0 step 3h (#9): a reachable Patch (sealed into a reachable Block's own `patch_ids`,
        // or itself a pending root above) reaches every Blob its own operations name. A decode
        // failure here returns the frontier built so far, exactly like every arm above: this
        // Patch stays reached (it was already inserted into `reached` by the caller before
        // `expand_frontier` runs), the walk simply builds no further past it.
        ObjectType::Patch => {
            let Ok(blob_ids) = crate::patch_replay::decode::patch_blob_ids(
                &envelope.canonical_payload,
                envelope.schema_version,
            ) else {
                return (next, named_only);
            };
            next.extend(blob_ids.needed);
            next.extend(blob_ids.named.iter().copied());
            named_only = blob_ids.named;
        }
        // 0.56.0 P4: a reachable Blob of kind `Snapshot` (a checkpoint's manifest, named by a
        // reachable Block's `snapshot_blob_ref`) reaches every content Blob its entries name. An
        // `EditText` names no Blob, so a text file edited step after step has its content Blobs named
        // only by the checkpoint manifests: without this arm every checkpoint's Blobs read as
        // unreached (one per checkpoint: Block 1 and every 64th after it), with the forgery-leftover warning, on an honest repository.
        // Every other Blob kind names nothing. A manifest that does not decode is treated like a Patch
        // that does not decode (above): the manifest Blob itself stays reached (the caller inserted
        // it before this runs), the walk builds no further past it, and the damage is `verify`'s
        // snapshot check to report, not this walk's.
        ObjectType::Blob => {
            let Ok(blob) = prikk_object::BlobPayload::decode_canonical(&envelope.canonical_payload)
            else {
                return (next, named_only);
            };
            if blob.blob_kind != prikk_object::BlobKind::Snapshot {
                return (next, named_only);
            }
            let Ok(manifest) = crate::snapshot::SnapshotManifest::decode(&blob.content) else {
                return (next, named_only);
            };
            for entry in &manifest.entries {
                if let crate::state_root::StateRootContent::Blob(blob_id) = &entry.content {
                    next.push(*blob_id);
                }
            }
        }
        ObjectType::RefUpdate
        | ObjectType::Attestation
        | ObjectType::BlockSummaryCache
        | ObjectType::RecoveryNote
        | ObjectType::RecognitionClaim => {}
    }
    (next, named_only)
}

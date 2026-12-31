//! RFC 165 R5: `prikk doctor --rebuild-pointer-index` -- re-deriving the ref-pointer index from the
//! ref log, the way out for a pointer-index record that is complete damage (RFC 164 §9.2) or
//! whatever else leaves it untrustworthy, as `ref complete` (R4) is the way out for the ref log
//! leading the pointer by one sound transition.
//!
//! **Structural, never trust-filtered, no signing.** Every ref's rebuilt state is its own newest
//! record in the ref log, in file order -- "last entry wins," the exact reduction `verify`'s own
//! `read_pointers` and `compact_ref_pointer_index` already perform and persist for the pointer index
//! itself, applied here to the ref log instead. No signature is re-verified while building this base:
//! every record durably in the log already passed `publish_locked`'s own trust check at write time,
//! so re-checking it here would be redundant work, not a new gate.
//!
//! **A current pointer that disagrees with the log is not automatically a lead.** It is a lead only
//! when its own `update_seq` is *ahead* of the log's own newest confirmed sequence for that ref --
//! trust re-enters only then, evaluated against RFC 165 R4's own rule
//! ([`crate::ref_completion::evaluate_known_lead`], the same table `ref complete` uses, deliberately
//! *not* `plan_ref_completion` itself, whose own pointer-index-damage gate would refuse every ref the
//! moment *any* ref's pointer record is damaged -- exactly the shape this rebuild exists to recover
//! from). A completable lead blocks the whole rebuild outright (completing it is the correct fix, and
//! overwriting it would drop an authorized transition); a lead that fails the rule is **dropped** --
//! named in the plan ([`DroppedLead`]), and simply absent from the rebuilt index, since the log never
//! confirmed it in the first place.
//!
//! **A disagreeing pointer whose own sequence is *behind* the log is stale, never a lead** (U4 review
//! v1's own finding): the common cause is the pointer index's own newest record for that ref being
//! damaged, so `current_pointer_tolerating_damage_elsewhere` resolves to an older, already-log-
//! confirmed entry instead. Nothing is dropped; the ref is simply **restored** ([`RestoredRef`]) to
//! what the log already soundly confirms. Conflating the two in the plan's own report would claim an
//! authorized transition is being discarded when none is -- K1's "the plan says exactly what will
//! happen" is precisely what this distinction protects.
//!
//! **Never a new way to decide "is this ref's current pointer a lead."** `current_pointer_tolerating_damage_elsewhere`
//! reads the pointer index directly (not `RefStore::read_current_ref_state_id`, which refuses the
//! moment *any* record in the container is damaged) -- the one place this module's own read departs
//! from `ref_completion`'s, and the reason the whole module exists.

use std::collections::{BTreeMap, BTreeSet};

use prikk_error::{PrikkError, Result};
use prikk_object::{ObjectId, ObjectType, RefStatePayload};

use crate::foundation::fsutil::{
    append_file_required, read_file_if_exists, truncate_file_empty_required,
};
use crate::foundation::generation::{self, GenerationRecord};
use crate::foundation::layout::{ContainerSlot, LockableContainer, RepositoryLayout};
use crate::foundation::tail_guard::require_no_unclean_tail;
use crate::lock::acquire_container_locks;
use crate::object_store::{FileObjectStore, ObjectReader};
use crate::ref_completion::{CompletionRefusal, evaluate_known_lead};
use crate::refs::{
    PointerIndexEntry, decode_pointer_index_entries_for_resolver, decode_ref_log_for_rebuild,
    empty_pointer_index_replay, encode_pointer_index_record, fold_one_pointer_index_entry,
    replay_pointer_index,
};
use crate::trust::{load_maintainer_trust_policy, verify_trusted_publication_envelope};

/// One ref's own before/after state in a rebuild plan. `before` is the ref's current pointer, read
/// tolerating damage elsewhere in the container (`None` when this ref has no pointer at all, *or*
/// when this ref's own pointer record is itself the damaged one). `after` is what the rebuilt index
/// would hold for it -- the ref log's own newest record, `None` when the ref never appears in the log
/// at all (an uncompleted, never-logged first publish, now dropped).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RefRebuildEntry {
    /// This entry's own ref.
    pub ref_name: String,
    /// The ref's current pointer, before a rebuild -- `None` if it has no readable pointer at all.
    pub before: Option<ObjectId>,
    /// What the rebuilt index would hold for this ref -- `None` if the ref never appears in the log.
    pub after: Option<ObjectId>,
}

/// A lead the rebuild found and refused to carry forward, because it failed RFC 165 R4's own rule --
/// named, per R5 item 4, not silently absent. **Only a pointer genuinely ahead of the log** (its own
/// `update_seq` at or past the log's own newest confirmed one for this ref) is ever reported here --
/// see [`RestoredRef`] for the other shape a stale pointer can take, which this type must never be
/// used for (U4 review v1's own finding: a damaged newest pointer record falls back to an *older*,
/// already-log-confirmed entry, which is behind the log, not ahead of it, and dropping nothing).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct DroppedLead {
    /// The ref whose lead was dropped.
    pub ref_name: String,
    /// The leading `RefState` id that was dropped.
    pub lead_ref_state_id: ObjectId,
    /// Which of RFC 165 R4's own conditions it failed.
    pub reason: CompletionRefusal,
}

/// A ref whose *current pointer* read as something other than the log's own newest state, but turned
/// out to be stale -- **behind** the log, not a lead at all. The usual cause: the pointer index's own
/// newest record for this ref is damaged, so `current_pointer_tolerating_damage_elsewhere` resolves
/// to an older, already-log-confirmed entry instead. Nothing authorized is dropped here; the rebuilt
/// index simply restores the ref to what the log already soundly confirms, which is exactly what a
/// correct read of the pointer would have shown had it not been damaged.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RestoredRef {
    /// The ref whose pointer was stale.
    pub ref_name: String,
    /// The stale `RefState` id the pointer read as, behind the log's own newest confirmed state.
    pub stale_ref_state_id: ObjectId,
}

/// K1: everything `prikk doctor --rebuild-pointer-index [--plan-only]` prints, and what a real run
/// writes from. `--plan-only` and a real run share this one computation (mirroring
/// `compact_ref_pointer_index`/`plan_compact_ref_pointer_index`'s own `CompactionMode` split): there
/// is no second computation that could disagree with the first.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RebuildPlan {
    /// Every ref's own before/after state.
    pub per_ref: Vec<RefRebuildEntry>,
    /// Every lead the rebuild found and refused to carry forward.
    pub dropped_leads: Vec<DroppedLead>,
    /// Every ref whose pointer read as stale (behind the log), restored rather than dropped.
    pub restored: Vec<RestoredRef>,
    /// 0.50.0 step 1, A6 item 5 (019 §5.4): whether a real run would write anything at all. `false`
    /// exactly when every ref's `before` already equals its `after` (so `dropped_leads` and
    /// `restored` are both empty too) **and the live slot holds no damaged record** -- the pointer index already matches the log, and a real
    /// run writes neither a new slot nor a new generation record rather than burning one on a no-op.
    pub wrote: bool,
    /// 0.73.0 part 17: the byte offsets of the damaged records the live slot of the old pointer index holds. A real run leaves them out of the new
    /// index and keeps the old slot's bytes in the recovery log. Their number is why `wrote` is `true` where every ref's `before` equals its `after`.
    pub damaged_records: Vec<usize>,
    /// 0.73.0 part 17, round 2: whether a damaged record may be the record of a publication that stopped before its ref-log record was written (its block is then on
    /// no branch). Such a publication blocks every other, so its record is the **last** of the slot it was written to: this is `true` where the last record is
    /// damaged, and where the slot was written by a compaction or a rebuild (the generation log holds a record), which put the records in the order of the
    /// refs, so that any of them may be it. `false` otherwise: the words about a lost block are then not said.
    pub may_hold_unconfirmed_publication: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RebuildMode {
    Execute,
    PlanOnly,
}

/// The pointer index's own current entries, tolerating damage anywhere else in the container --
/// `replay_pointer_index`'s own `entries` already contains only what decoded (damage is tracked
/// separately, in `record_outcomes`); reading it directly here, without `has_item_failure()`'s gate,
/// is what lets a damaged record for one ref "just not count" instead of refusing every ref.
fn current_pointer_tolerating_damage_elsewhere(
    entries: &[PointerIndexEntry],
    ref_name: &str,
) -> Option<ObjectId> {
    entries
        .iter()
        .rev()
        .find(|entry| entry.ref_name == ref_name)
        .map(|entry| entry.ref_state_id)
}

/// RFC 165 R5 amendment (external review 019 §5.1, architect-ruled): a pointer that leads the log by
/// more than one transition fails `evaluate_known_lead`'s condition (b) the same way an ordinary,
/// unrelated pointer would -- [`CompletionRefusal::NotALead`] does not distinguish them. But dropping
/// a pending chain that is otherwise sound -- every `RefState` in it signed by a trusted key, and each
/// one chaining to the next by exactly one transition, all the way back to the log's own tip --
/// discards every one of those authorized transitions, not only the first, which `evaluate_known_
/// lead`'s single-step rule was never asked to protect against. This walks that chain, read-only, and
/// returns its depth (`>= 2`) only when the whole thing verifies and chains; `None` for every other
/// shape (a broken, forked, or unsigned chain), which `run_pointer_index_rebuild` still drops exactly
/// as before.
fn deep_verifying_lead_depth(
    layout: &RepositoryLayout,
    ref_name: &str,
    leading_id: ObjectId,
    log_tip: Option<ObjectId>,
    log_tip_seq: Option<u64>,
) -> Result<Option<u64>> {
    let objects = FileObjectStore::new(layout.clone());
    let policy = load_maintainer_trust_policy(layout)?;
    let root_seq = log_tip_seq.map_or(1, |seq| seq + 1);
    let mut current_id = leading_id;
    let mut expected_seq: Option<u64> = None;
    let mut depth: u64 = 0;
    loop {
        let Some(envelope) = objects.read_typed(current_id, ObjectType::RefState)? else {
            return Ok(None);
        };
        if verify_trusted_publication_envelope(&policy, &envelope).is_err() {
            return Ok(None);
        }
        let state = RefStatePayload::decode_canonical(
            &envelope.canonical_payload,
            envelope.schema_version,
        )?;
        if state.ref_name != ref_name {
            return Ok(None);
        }
        if expected_seq.is_some_and(|expected| state.update_seq != expected) {
            return Ok(None);
        }
        depth += 1;
        if state.previous_ref_state_id == log_tip {
            return Ok((state.update_seq == root_seq && depth >= 2).then_some(depth));
        }
        let Some(previous_id) = state.previous_ref_state_id else {
            return Ok(None);
        };
        let Some(previous_seq) = state.update_seq.checked_sub(1) else {
            return Ok(None);
        };
        expected_seq = Some(previous_seq);
        current_id = previous_id;
    }
}

fn run_pointer_index_rebuild(layout: &RepositoryLayout, mode: RebuildMode) -> Result<RebuildPlan> {
    layout.require_current_format()?;
    let _lock = acquire_container_locks(
        layout,
        &[
            LockableContainer::RefPointerIndex,
            LockableContainer::RefLog,
        ],
    )?;

    // Refusal (1 of 2): the ref log has damage or a tail -- repair first. This is the rebuild's own
    // source of truth; its bytes must be trustworthy before anything is derived from them.
    let discovery = decode_ref_log_for_rebuild(layout)?;
    if let Some(message) = discovery.interior_damage {
        // RFC 165 R6: the same wording `ensure_may_publish`'s own `ref_log_damage_refusal` already
        // uses for the identical fact (complete damage in the ref log) -- one text for one condition,
        // regardless of which verb reads it. `--repair-tails` cannot fix this: it refuses outright on
        // interior damage (RFC 164 §9.2), the same as every other complete-damage case in this RFC.
        return Err(PrikkError::Integrity(format!(
            "the ref log has a damaged record: {message}; this is not a tail and no repair resolves \
             it. Make a bundle of each branch (`prikk bundle export --ref <branch> --output <file>`) and adopt each in a new repository \
             (`prikk bundle import --input <file> --adopt`), or restore a copy of `.prikk/` made before the damage"
        )));
    }
    require_no_unclean_tail(
        "the ref log",
        discovery.trailing_partial_bytes,
        discovery.tail_offset,
        "run `prikk doctor --repair-tails`, then retry",
    )?;

    // The ref log's own newest record per ref, in file order -- "last entry wins," the same
    // reduction `verify`'s `read_pointers` and `compact_ref_pointer_index` already persist for the
    // pointer index itself. `log_tip_seq` tells a pointer that is *not ahead* of the log (a candidate for "stale") from a genuine lead; **0.59.0
    // step G2c: a sequence alone does not say it is behind.** Two RefStates can exist at one `update_seq` for one ref (a fork: the pointer index
    // and the log came from two copies, or one was damaged and restored from another), so a pointer is *restored* only when its RefState id is
    // one of that ref's own log records (`log_chain`), which is what "behind the log" means. Any other pointer at or below the log's tip is a fork
    // and is refused, naming the sound copy. The published 0.58.0 compared sequences only: it called a sibling "stale, behind the log" and dropped it.
    let mut log_derived: BTreeMap<String, ObjectId> = BTreeMap::new();
    let mut log_tip_seq: BTreeMap<String, u64> = BTreeMap::new();
    let mut log_chain: BTreeMap<String, BTreeSet<ObjectId>> = BTreeMap::new();
    for record in &discovery.records {
        log_chain
            .entry(record.ref_name.clone())
            .or_default()
            .insert(record.new_ref_state_id);
        log_derived.insert(record.ref_name.clone(), record.new_ref_state_id);
        log_tip_seq.insert(record.ref_name.clone(), record.update_seq);
    }

    // 0.50.0 step 1 Part E (019 §5.7): this rebuild's own way out of a lost pointer-index generation
    // log (the ref log is its one source of truth, never either slot) -- detected once, up front, so
    // it can bypass `replay_pointer_index`'s own resolver, which now refuses in this exact state for
    // every *other* reader. "Without reading either slot as live": treat the pointer index's current
    // state as wholly untrusted (an empty replay, the same shape a reader sees for a container that
    // has never been written at all), and target slot A deterministically for the write below --
    // which physical slot gets overwritten does not matter, since neither was trusted to begin with
    // and the write fully reconstructs every ref from the log alone. The generation-log tail check
    // and the pointer-index tail check both assume a slot the generation log can actually name; in
    // this state there is none to check, so both are skipped (not silently passed -- this branch's
    // own `generation_lost` is a condition this rebuild is explicitly the way out for, named in the
    // plan below).
    let ref_pointer_generation_log_path = layout.ref_pointer_index_generation_log_path();
    let ref_pointer_slot_a_path = layout.ref_pointer_index_slot_path(ContainerSlot::A);
    let ref_pointer_slot_b_path = layout.ref_pointer_index_slot_path(ContainerSlot::B);
    let generation_lost = generation::generation_log_lost(
        layout,
        &ref_pointer_generation_log_path,
        &ref_pointer_slot_b_path,
    )?;
    let pointer_replay = if generation_lost {
        empty_pointer_index_replay()
    } else {
        let replay = replay_pointer_index(layout)?;
        // 0.50.0 step 1, A6 item 5 (019 §5.4): the ref log's own tail (above) and the generation
        // log's own tail (below) already refuse before this rebuild touches anything -- the pointer
        // index's own tail did not, so the plan proceeded (exit 0) and the torn slot was silently
        // abandoned, unsaved, the one tail among the three this function reads that this refusal did
        // not cover. Same wording and way out as the generation-log case (`0db67cc4`). Skipped when
        // `generation_lost`: there is no live slot to name a tail against in that state.
        require_no_unclean_tail(
            "the ref pointer index",
            replay.trailing_partial_bytes,
            replay.tail_offset,
            "run `prikk doctor --repair-tails`, then retry",
        )?;
        replay
    };
    let mut ref_names: BTreeSet<String> = log_derived.keys().cloned().collect();
    ref_names.extend(
        pointer_replay
            .entries
            .iter()
            .map(|entry| entry.ref_name.clone()),
    );

    // Refusal (2 of 2): any lead is completable -- complete it first; a rebuild would drop an
    // authorized transition. Collected across every ref before refusing, so one refusal names all of
    // them, not only the first found.
    let mut completable_leads: Vec<String> = Vec::new();
    let mut refused_deep_leads: Vec<(String, u64)> = Vec::new();
    let mut forked: Vec<(String, ObjectId)> = Vec::new();
    let mut dropped_leads: Vec<DroppedLead> = Vec::new();
    let mut restored: Vec<RestoredRef> = Vec::new();
    let mut per_ref: Vec<RefRebuildEntry> = Vec::new();
    let objects = FileObjectStore::new(layout.clone());

    for ref_name in &ref_names {
        let before = current_pointer_tolerating_damage_elsewhere(&pointer_replay.entries, ref_name);
        let after = log_derived.get(ref_name).copied();

        if let Some(leading_id) = before {
            if Some(leading_id) != after {
                let leading_state_envelope = objects
                    .read_typed(leading_id, ObjectType::RefState)?
                    .ok_or_else(|| {
                        PrikkError::Integrity(format!("missing RefState object: {leading_id}"))
                    })?;
                let leading_update_seq = RefStatePayload::decode_canonical(
                    &leading_state_envelope.canonical_payload,
                    leading_state_envelope.schema_version,
                )?
                .update_seq;
                let behind_the_log = log_tip_seq
                    .get(ref_name)
                    .is_some_and(|&tip_seq| leading_update_seq <= tip_seq);

                let in_the_chain = log_chain
                    .get(ref_name)
                    .is_some_and(|chain| chain.contains(&leading_id));
                if behind_the_log && !in_the_chain {
                    // 0.59.0 step G2c: at or below the log's tip, yet not one of its records: a fork, never stale.
                    forked.push((ref_name.clone(), leading_id));
                } else if behind_the_log {
                    // U4 review v1's own finding: a damaged newest pointer record resolves to an
                    // older, already-log-confirmed entry -- behind the log, not a lead, and nothing
                    // authorized is dropped. The rebuild simply restores the correct, sound value.
                    restored.push(RestoredRef {
                        ref_name: ref_name.clone(),
                        stale_ref_state_id: leading_id,
                    });
                } else {
                    // A genuine lead: ahead of (or with no history in) the log. Evaluate it against
                    // R4's own rule, tolerating pointer-index damage elsewhere -- `evaluate_known_
                    // lead`, not `plan_ref_completion`.
                    match evaluate_known_lead(layout, ref_name, leading_id)? {
                        Ok(_plan) => completable_leads.push(ref_name.clone()),
                        Err(CompletionRefusal::NotALead) => {
                            // 019 §5.1 (RFC 165 R5 amendment): a chain this deep, fully signed and
                            // chaining to the log's own tip, is refused, not dropped.
                            match deep_verifying_lead_depth(
                                layout,
                                ref_name,
                                leading_id,
                                after,
                                log_tip_seq.get(ref_name).copied(),
                            )? {
                                Some(depth) => {
                                    refused_deep_leads.push((ref_name.clone(), depth));
                                }
                                None => dropped_leads.push(DroppedLead {
                                    ref_name: ref_name.clone(),
                                    lead_ref_state_id: leading_id,
                                    reason: CompletionRefusal::NotALead,
                                }),
                            }
                        }
                        Err(refusal) => dropped_leads.push(DroppedLead {
                            ref_name: ref_name.clone(),
                            lead_ref_state_id: leading_id,
                            reason: refusal,
                        }),
                    }
                }
            }
        }

        per_ref.push(RefRebuildEntry {
            ref_name: ref_name.clone(),
            before,
            after,
        });
    }

    if !completable_leads.is_empty() {
        // 0.59.0 P5a2 (G3's last surface): a lead whose queue is sealed into it names the `seal` first, as every surface does (at most one ref
        // can be: the active queue has one owner); the others keep `ref complete`.
        let mut sealed = None;
        for ref_name in &completable_leads {
            if crate::ref_completion::queue_sealed_into_lead_now(layout, ref_name)?.is_some() {
                sealed = Some(ref_name.clone());
                break;
            }
        }
        let first_step = match &sealed {
            None => crate::ref_completion::complete_publication_step("<ref>", None),
            Some(sealed) => {
                let others = completable_leads
                    .iter()
                    .filter(|ref_name| *ref_name != sealed)
                    .cloned()
                    .collect::<Vec<_>>();
                let rest = if others.is_empty() {
                    String::new()
                } else {
                    format!(
                        "; for {}: {}",
                        others.join(", "),
                        crate::ref_completion::complete_publication_step("<ref>", None)
                    )
                };
                format!(
                    "for {sealed}, whose queued patches are already sealed in it: {}{rest}",
                    crate::ref_completion::seal_then_complete_steps(sealed)
                )
            }
        };
        return Err(PrikkError::Precondition(format!(
            "{} ref(s) have a completable lead; {first_step} -- a rebuild \
             would drop an authorized transition: {}",
            completable_leads.len(),
            completable_leads.join(", ")
        )));
    }

    if !refused_deep_leads.is_empty() {
        let detail = refused_deep_leads
            .iter()
            .map(|(ref_name, depth)| format!("{ref_name} ({depth} transitions deep)"))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(PrikkError::Precondition(format!(
            "{} ref(s) have a pointer more than one transition ahead of the ref log, every RefState \
             signed and chaining soundly back to it; a rebuild would drop every one of those \
             transitions, not only the first -- restore the ref log from a copy, then run the rebuild \
             again: {detail}",
            refused_deep_leads.len()
        )));
    }

    if !forked.is_empty() {
        let detail = forked
            .iter()
            .map(|(ref_name, id)| format!("{ref_name} (pointer RefState {id})"))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(PrikkError::Precondition(format!(
            "{} ref(s) have a pointer that names a RefState the ref log does not hold, at a sequence the log already has (a fork: the pointer \
             index and the log disagree about which transition came there); a rebuild would drop the pointer's RefState as if it were \
             stale, and no command resolves a fork in place: {detail}; {}",
            forked.len(),
            crate::refs::SOUND_COPY
        )));
    }

    // Refusal (2 of 2), in both modes: the generation log must be readable and whole, or the real run
    // refuses here. A plan that ignored it would say "nothing written" and then refuse (review v1's rule:
    // a plan exits as the real run would). Skipped when `generation_lost`: this rebuild is the named
    // way out of exactly that state (Part E), so it must proceed rather than refuse over the very
    // condition it exists to resolve. `live_slot` is arbitrary (`A`) in that branch -- deliberately
    // "without reading either slot as live" (the ruling's own words): the write below targets
    // `live_slot.other()`, and which physical slot that names does not matter, since neither was
    // trusted and the write below fully reconstructs every ref from the log alone.
    // 0.50.0 P3c (review v1, G3): this call's own damage text is, by construction, unreachable.
    // `generation_lost` (checked above) is `generation::generation_log_lost`'s own predicate --
    // "the log has no record and slot B has data," exactly `resolve_or_deduce`'s own condition for
    // entering the ambiguous-deduction branch that is the *only* place this `damage_text` parameter
    // is ever returned as an `Err` (every other outcome of that function returns `Ok` without
    // reading either slot's content at all). Since this call only runs in the `!generation_lost`
    // branch, that ambiguous branch can never be entered here. Left in place, not removed -- a
    // genuinely dead `Err` arm the type signature still requires, not a repair this round claims
    // to exercise -- and its own text still follows the same rule regardless, in case a future
    // change to `resolve_or_deduce` ever makes it reachable.
    let (live_slot, _, _) = if generation_lost {
        (ContainerSlot::A, 0, 0)
    } else {
        let (slot, trailing, tail_offset) = generation::resolve_live_slot_with_tail(
            layout,
            &ref_pointer_generation_log_path,
            &ref_pointer_slot_a_path,
            &ref_pointer_slot_b_path,
            "ref pointer index has a damaged entry that the rebuild cannot read past either; no \
             repair exists -- preserve the repository; the way out is a copy of this \
             repository's own `.prikk/` directory from a backup taken before the damage",
            "ref pointer index's generation log is lost, and its two slots fit two different \
             histories; run `prikk doctor --rebuild-pointer-index --plan-only`, then `prikk \
             doctor --rebuild-pointer-index` -- the ref log decides, not either slot",
            decode_pointer_index_entries_for_resolver,
            fold_one_pointer_index_entry,
        )?;
        require_no_unclean_tail(
            "the ref pointer index's generation log",
            trailing,
            tail_offset,
            "run `prikk doctor --repair-tails`, then retry",
        )?;
        (slot, trailing, tail_offset)
    };

    // 0.50.0 step 1, A6 item 5 (019 §5.4): every ref's `before` already equals its `after` exactly
    // when nothing was restored and no lead was dropped (both are only ever pushed from inside the
    // `before != after` branch above) -- the pointer index already matches the log, so there is
    // nothing a rebuild would change. Checked once here, in a mode-independent way, so a plan and a
    // real run agree on whether anything would be written without duplicating the condition.
    // 0.73.0 part 17: a damaged record in the live slot is no ref's `before` (an older record of a ref does not change what the ref reads as), and
    // yet the index is not sound: the run writes, and the plan says so.
    let damaged_records = pointer_replay.failed_record_offsets();
    let wrote =
        !per_ref.iter().all(|entry| entry.before == entry.after) || !damaged_records.is_empty();
    let may_hold_unconfirmed_publication = !damaged_records.is_empty()
        && (generation_lost
            || pointer_replay.newest_record_failed()
            || !read_file_if_exists(
                layout.repository_mutation_root(),
                &layout.repository_relative(&ref_pointer_generation_log_path)?,
            )?
            .unwrap_or_default()
            .is_empty());

    if mode == RebuildMode::Execute && wrote {
        // Part F, Option B (the review), corrected by Part F2: before flipping away from the live
        // slot, capture every byte this rebuild is about to leave behind or overwrite, then save all
        // three (slot A, slot B, the generation log) to the recovery log under one run. `meaning_
        // paths_for`'s pointer-index row no longer conditions its answer on which slot happens to be
        // live (fixed alongside this, in `recovery_log.rs`): a rebuild's own flip, by construction,
        // changes which slot that is, between the write and any later restore, and again on a second
        // restore of the same run (A1 item 5) -- a liveness-conditioned answer could never agree with
        // itself across all three of those moments.
        let _run = crate::recovery_log::begin_run();
        let root = layout.repository_mutation_root();
        #[cfg(test)]
        let _whole_read_scope = crate::foundation::fsutil::whole_read_guard::declare(
            "pointer-index-rebuild-recovery-save",
        );
        let live_relative =
            layout.repository_relative(&layout.ref_pointer_index_slot_path(live_slot))?;
        let live_bytes = read_file_if_exists(root, &live_relative)?.unwrap_or_default();

        let target_slot = live_slot.other();
        let target_relative =
            layout.repository_relative(&layout.ref_pointer_index_slot_path(target_slot))?;
        let target_before_bytes = read_file_if_exists(root, &target_relative)?.unwrap_or_default();
        let mut buffer = Vec::new();
        for record in &discovery.records {
            let entry = PointerIndexEntry {
                ref_name_key: crate::foundation::layout::ref_name_key_bytes(&record.ref_name),
                ref_name: record.ref_name.clone(),
                ref_state_id: record.new_ref_state_id,
            };
            buffer.extend_from_slice(&encode_pointer_index_record(&entry)?);
        }
        truncate_file_empty_required(root, &target_relative)?;
        append_file_required(root, &target_relative, &buffer)?;

        let generation_log_relative =
            layout.repository_relative(&ref_pointer_generation_log_path)?;
        let generation_log_before =
            read_file_if_exists(root, &generation_log_relative)?.unwrap_or_default();
        generation::append_generation_record(
            layout,
            &ref_pointer_generation_log_path,
            &GenerationRecord {
                live_slot: target_slot,
            },
        )?;
        let generation_log_after =
            read_file_if_exists(root, &generation_log_relative)?.unwrap_or_default();

        // The live slot's own bytes are never written by this rebuild -- `written` equals
        // `previous` -- so the saved entry's own `new_hash` stays valid until something else
        // (ordinarily, the next compaction) touches this slot, at which point a restore correctly
        // refuses rather than overwrite what that later write left. The target slot's `new_hash` is
        // what makes row 2 of the review's case table refuse: any ordinary write landing there after
        // the rebuild (a new branch, a publication) changes its hash, and a restore correctly
        // refuses rather than silently drop it.
        let live_source = live_relative.to_string_lossy().replace('\\', "/");
        let target_source = target_relative.to_string_lossy().replace('\\', "/");
        crate::recovery_log::append(
            root,
            &crate::recovery_log::Entry {
                kind: crate::recovery_log::Kind::Replace,
                run: [0; 8],
                source: live_source.clone(),
                offset: 0,
                label: "pointer index rebuild".to_string(),
                binary_version: env!("CARGO_PKG_VERSION").to_string(),
                prefix_hash: prikk_hash::sha256(&live_bytes),
                meaning: crate::recovery_log::meaning_now(
                    root,
                    &crate::recovery_log::meaning_paths_for(layout, &live_source)?,
                )?,
                removed: live_bytes.clone(),
                new_hash: prikk_hash::sha256(&live_bytes),
            },
        )?;
        crate::recovery_log::append(
            root,
            &crate::recovery_log::Entry {
                kind: crate::recovery_log::Kind::Replace,
                run: [0; 8],
                source: target_source.clone(),
                offset: 0,
                label: "pointer index rebuild".to_string(),
                binary_version: env!("CARGO_PKG_VERSION").to_string(),
                prefix_hash: prikk_hash::sha256(&target_before_bytes),
                meaning: crate::recovery_log::meaning_now(
                    root,
                    &crate::recovery_log::meaning_paths_for(layout, &target_source)?,
                )?,
                removed: target_before_bytes,
                new_hash: prikk_hash::sha256(&buffer),
            },
        )?;
        let generation_log_source = generation_log_relative.to_string_lossy().replace('\\', "/");
        crate::recovery_log::save_replace(
            layout,
            &generation_log_source,
            &generation_log_before,
            &generation_log_after,
            "pointer index rebuild",
        )?;
    }

    Ok(RebuildPlan {
        per_ref,
        dropped_leads,
        restored,
        wrote,
        damaged_records,
        may_hold_unconfirmed_publication,
    })
}

/// Report what [`rebuild_pointer_index`] would do, without writing anything.
pub fn plan_pointer_index_rebuild(layout: &RepositoryLayout) -> Result<RebuildPlan> {
    run_pointer_index_rebuild(layout, RebuildMode::PlanOnly)
}

/// RFC 165 R5: rebuild the ref-pointer index from the ref log, into the other slot, switching the
/// generation log atomically -- as compaction does. Refuses and writes nothing over ref-log damage
/// or a tail, or any completable lead.
pub fn rebuild_pointer_index(layout: &RepositoryLayout) -> Result<RebuildPlan> {
    run_pointer_index_rebuild(layout, RebuildMode::Execute)
}

#[cfg(test)]
mod tests;

//! **`trust apply <file>`** (RFC 172 §3B, §7 item 4; 0.61.0 Series 4 part 2): append a signed trust record a maintainer made beforehand with `trust statement`.
//!
//! **It reads no seed, and every check comes before the first write, in this order** (each refusal has an id a program reads):
//!
//! 1. **format 9** (`chain-needs-upgrade`, naming `prikk format upgrade`);
//! 2. **the statement decodes** (`input-undecodable`) and **its signature verifies against the signer's key adopted at this repository's current trust tip**:
//!    not retired, not removed, not unknown (`statement-signer-not-adopted`), not forged or changed (`statement-signature-invalid`);
//! 3. **the statement's trust tip equals this repository's** (`statement-trust-tip-mismatch`);
//! 4. **a local ref's history holds the `--in-history` block** (`block-not-in-history`; `remotes/` never counts, by the ancestry function's own type);
//! 5. **the action is valid now**, by the rules of the one-step verbs (`statement-action-invalid`, or the verbs' own ids for a key id or key they refuse).
//!
//! Then **one append**, the signed record. **A repeat after a kill finds the record at the trust tip and writes nothing**; any other repeat finds the tip moved and
//! is refused at check 3. **`verify` checks the signature (the block id included) and never re-checks that the block is still held**: an `uncommit` of it must not
//! become a finding no command clears.

use prikk_error::{PrikkError, RefusalKind, Result};
use prikk_object::{ObjectId, ObjectType, RefStatePayload, Signature};

use super::not_adopted;
use crate::foundation::layout::{
    DEFAULT_ACTIVE_NAME, LockableContainer, RepositoryLayout,
    validate_maintainer_key_id_storage_safety,
};
use crate::history::{LocalRefName, block_is_in_ref_history};
use crate::lock::{ActiveLock, acquire_container_locks};
use crate::object_store::{ObjectReadSnapshot, ObjectReader};
use crate::refs::{RefStore, resolve_ref_tip_block};
use crate::trust::{
    key_id_bound_message, refuse_a_misleading_binding, validate_no_maintainer_key_id_collision,
};
use crate::trust_chain::container::append_record;
use crate::trust_chain::derive::{DerivedTrust, derive_trust_set};
use crate::trust_chain::statement::StatementFile;
use crate::trust_chain::{MAX_POINT_REFS, TransitionAction, TrustPoint, check_reason};

/// What `trust apply` did, for the text and for `trust-apply-v1`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AppliedStatement {
    /// `true`: a record was appended. `false`: the statement's record was already the last (a repeat after a kill), and nothing was written.
    pub applied: bool,
    /// `add`, `remove`, `retire` or `rotate`.
    pub action: &'static str,
    /// The key the action is about (a rotation's `from`).
    pub key_id: String,
    /// A rotation's new key id.
    pub to: Option<String>,
    /// The maintainer who signed it.
    pub signed_by: String,
    /// The block the statement names (`--in-history`), in hex.
    pub in_history: String,
    /// The record's `seq`.
    pub seq: u64,
    /// How many transitions were under the trust tip the statement names.
    pub transitions_before: usize,
    /// The trust tip before, in hex.
    pub trust_tip_before: String,
    /// The trust tip after, in hex (equal to the one before for a repeat).
    pub trust_tip_after: String,
    /// The adopted key ids at the tip the statement names.
    pub adopted_before: Vec<String>,
    /// The adopted key ids after it.
    pub adopted_after: Vec<String>,
}

fn refuse(id: &'static str, message: impl Into<String>) -> PrikkError {
    PrikkError::Refusal {
        kind: RefusalKind::Named { id },
        message: message.into(),
    }
}

fn adopted_ids(derived: &DerivedTrust) -> Vec<String> {
    derived
        .adopted
        .iter()
        .map(|key| key.key_id.clone())
        .collect()
}

fn the_key_and_target(action: &TransitionAction) -> (String, Option<String>) {
    match action {
        TransitionAction::Add { key_id, .. }
        | TransitionAction::Remove { key_id }
        | TransitionAction::Retire { key_id, .. } => (key_id.clone(), None),
        TransitionAction::Rotate { from, to, .. } => (from.clone(), Some(to.clone())),
    }
}

/// Whether a statement's point names things this repository holds: every tip block a block, every ref-state a state of that ref whose target is that block. **A point that
/// names nothing here would retire a key from a place that is not this repository.**
fn check_point(layout: &RepositoryLayout, point: &TrustPoint) -> Result<()> {
    let invalid = |message: String| refuse("statement-action-invalid", message);
    if point.refs.is_empty() || point.refs.len() > MAX_POINT_REFS {
        return Err(invalid(
            "the statement's point lists no ref (a statement names the refs it counts from)"
                .to_string(),
        ));
    }
    let store = ObjectReadSnapshot::open(layout)?;
    for entry in &point.refs {
        if entry.ref_name.starts_with("remotes/") {
            return Err(invalid(format!(
                "the statement's point names {}, a received ref",
                entry.ref_name
            )));
        }
        match store.read_object(entry.tip_block)? {
            Some(block) if block.object_type == ObjectType::Block => {}
            _ => {
                return Err(invalid(format!(
                    "the statement's point names block {} for {}, which this repository does not hold",
                    entry.tip_block, entry.ref_name
                )));
            }
        }
        if let Some(state_id) = entry.tip_ref_state {
            let held = store.read_typed(state_id, ObjectType::RefState)?;
            let Some(envelope) = held else {
                return Err(invalid(format!(
                    "the statement's point names ref-state {state_id} for {}, which this repository does not hold",
                    entry.ref_name
                )));
            };
            let payload = RefStatePayload::decode_canonical(
                &envelope.canonical_payload,
                envelope.schema_version,
            )?;
            let (target, _) = resolve_ref_tip_block(&store, &payload)?;
            if payload.ref_name != entry.ref_name || target != entry.tip_block {
                return Err(invalid(format!(
                    "the statement's point names ref-state {state_id} for {} at block {}, and this repository's ref-state is for {} at {}",
                    entry.ref_name, entry.tip_block, payload.ref_name, target
                )));
            }
        }
    }
    Ok(())
}

/// Whether `action` is valid **now**, by the rules of the one-step verbs.
fn check_action(
    layout: &RepositoryLayout,
    derived: &DerivedTrust,
    action: &TransitionAction,
) -> Result<()> {
    let invalid = |message: String| refuse("statement-action-invalid", message);
    let ids = adopted_ids(derived);
    let adopted = |id: &str| ids.iter().any(|existing| existing == id);
    match action {
        TransitionAction::Add { key_id, public_key } => {
            Signature::validate_key_id(key_id)?;
            validate_maintainer_key_id_storage_safety(key_id)?;
            refuse_a_misleading_binding(key_id, Some(public_key))?;
            validate_no_maintainer_key_id_collision(&ids, key_id)?;
            if let Some(gone) = derived.retired.iter().find(|key| &key.key_id == key_id) {
                return Err(invalid(format!(
                    "cannot adopt {key_id}: it was retired by transition {}, and a retired key is never adopted again",
                    gone.seq
                )));
            }
            if let Some(bound) = derived.chain_bindings.get(key_id) {
                if bound != public_key {
                    return Err(PrikkError::MaintainerKeyIdBound {
                        key_id: key_id.clone(),
                        currently_adopted: adopted(key_id),
                        message: key_id_bound_message(key_id, adopted(key_id)),
                    });
                }
            }
            if adopted(key_id) {
                return Err(invalid(format!("{key_id} is already adopted")));
            }
        }
        TransitionAction::Remove { key_id } | TransitionAction::Retire { key_id, .. } => {
            let verb = action.id();
            if !adopted(key_id) {
                return Err(invalid(not_adopted(derived, key_id, verb).to_string()));
            }
            if ids.len() == 1 {
                return Err(invalid(format!(
                    "cannot {verb} {key_id}: it is the last adopted key, and a repository must not be left adopting nobody"
                )));
            }
            if let TransitionAction::Retire { point, reason, .. } = action {
                if let Some(text) = reason {
                    check_reason(text).map_err(|err| invalid(err.to_string()))?;
                }
                check_point(layout, point)?;
            }
        }
        TransitionAction::Rotate {
            from,
            to,
            public_key,
            point,
        } => {
            if from == to {
                return Err(invalid(format!("cannot rotate {from} to itself")));
            }
            if !adopted(from) {
                return Err(invalid(not_adopted(derived, from, "rotate").to_string()));
            }
            Signature::validate_key_id(to)?;
            validate_maintainer_key_id_storage_safety(to)?;
            refuse_a_misleading_binding(to, Some(public_key))?;
            validate_no_maintainer_key_id_collision(&ids, to)?;
            if adopted(to) {
                return Err(invalid(format!(
                    "cannot rotate to {to}: it is already adopted"
                )));
            }
            if let Some(gone) = derived.retired.iter().find(|key| &key.key_id == to) {
                return Err(invalid(format!(
                    "cannot rotate to {to}: it was retired by transition {}, and a retired key is never adopted again",
                    gone.seq
                )));
            }
            if let Some(bound) = derived.chain_bindings.get(to) {
                if bound != public_key {
                    return Err(PrikkError::MaintainerKeyIdBound {
                        key_id: to.clone(),
                        currently_adopted: false,
                        message: key_id_bound_message(to, false),
                    });
                }
            }
            check_point(layout, point)?;
        }
    }
    Ok(())
}

/// Apply the statement in `bytes`. See the module's comment for the order of the checks.
///
/// # Errors
/// A [`PrikkError::Refusal`] of kind [`RefusalKind::Named`] for each check above (and the one-step verbs' own errors for a key id or key they refuse); the store's own
/// errors for a lock, an incomplete publication, a torn or damaged chain.
pub fn apply_statement(layout: &RepositoryLayout, bytes: &[u8]) -> Result<AppliedStatement> {
    layout.require_current_format()?;
    if !layout.format().has_trust_chain() {
        return Err(refuse(
            "chain-needs-upgrade",
            format!(
                "`trust apply` records a transition in the trust chain, which a format-{} repository does not have; run `prikk format upgrade` to move it to format 9 \
                 (a prikk older than this one cannot open a format-9 repository). Nothing was written",
                layout.format().number()
            ),
        ));
    }
    let statement =
        StatementFile::decode(bytes).map_err(|err| refuse("input-undecodable", err.to_string()))?;
    let _active_lock = ActiveLock::acquire_for_write(layout, DEFAULT_ACTIVE_NAME)?;
    let _trust_policy_lock = acquire_container_locks(layout, &[LockableContainer::TrustPolicy])?;
    crate::refs::ensure_no_incomplete_publication(layout)?;
    let derived = derive_trust_set(layout)?;
    let (key_id, to) = the_key_and_target(&statement.action);
    let tip_named = prikk_hash::to_hex(&statement.signing.statement.trust_tip);
    let summary = |applied: bool,
                   seq: u64,
                   after: &DerivedTrust,
                   adopted_before: Vec<String>,
                   transitions_before: usize| {
        AppliedStatement {
            applied,
            action: statement.action.id(),
            key_id: key_id.clone(),
            to: to.clone(),
            signed_by: statement.signing.signed_by.clone(),
            in_history: statement.signing.statement.in_history.to_hex(),
            seq,
            transitions_before,
            trust_tip_before: tip_named.clone(),
            trust_tip_after: prikk_hash::to_hex(&after.trust_tip),
            adopted_before,
            adopted_after: adopted_ids(after),
        }
    };
    // After the append (RFC 172 §4): the statement's own record is the last, so a repeat writes nothing.
    if let Some(last) = derived.chain.last() {
        if last.record.action == statement.action
            && last.record.signing.as_ref() == Some(&statement.signing)
            && last.record.previous_record_hash == statement.signing.statement.trust_tip
        {
            let seq = last.record.seq;
            let before = usize::try_from(seq).map_or(0, |n| n.saturating_sub(1));
            return Ok(summary(false, seq, &derived, adopted_ids(&derived), before));
        }
    }
    // 2. The signer, adopted at the current trust tip, and the signature.
    let Some(signer) = derived
        .adopted
        .iter()
        .find(|key| key.key_id == statement.signing.signed_by)
    else {
        return Err(refuse(
            "statement-signer-not-adopted",
            format!(
                "the statement is signed by {}, which is not adopted here at this repository's trust tip (a retired, removed or unknown key cannot authorize a change); adopted: {}",
                statement.signing.signed_by,
                adopted_ids(&derived).join(", ")
            ),
        ));
    };
    if !statement.verifies_against(&signer.public_key) {
        return Err(refuse(
            "statement-signature-invalid",
            format!(
                "the statement's signature does not verify against {}'s adopted key: the file was changed, or it was not signed by that key",
                statement.signing.signed_by
            ),
        ));
    }
    // 3. This repository's trust tip.
    if statement.signing.statement.trust_tip != derived.trust_tip {
        return Err(refuse(
            "statement-trust-tip-mismatch",
            format!(
                "the statement was made for trust tip {tip_named}, and this repository's is {}: the trust record has moved (or this is another repository). Ask the signer for a statement made with `--trust-tip {}`",
                prikk_hash::to_hex(&derived.trust_tip),
                prikk_hash::to_hex(&derived.trust_tip)
            ),
        ));
    }
    // 4. The block, in a local ref's history.
    let block = statement.signing.statement.in_history;
    if !a_local_ref_holds(layout, block)? {
        return Err(refuse(
            "block-not-in-history",
            format!(
                "block {block} is in no local branch or tag's history here, so this statement was not made for this repository (a block only `remotes/` holds does not count). Ask the signer for a statement made with `--in-history <block>`, where `prikk trust maintainer list` shows the block (its `for a statement:` line), or use the unsigned verb"
            ),
        ));
    }
    // 5. The action, now.
    check_action(layout, &derived, &statement.action)?;
    // One append.
    crate::foundation::tail_guard::require_no_unclean_tail(
        "the trust chain",
        derived.chain_tail.trailing_partial_bytes,
        derived.chain_tail.tail_offset,
        "run `prikk doctor --repair-tails`, which truncates it (nothing was applied)",
    )?;
    let seq = u64::try_from(derived.chain.len())
        .ok()
        .and_then(|len| len.checked_add(1))
        .ok_or_else(|| PrikkError::Integrity("the trust chain is too long".to_string()))?;
    append_record(layout, &statement.to_record(seq))?;
    let after = derive_trust_set(layout)?;
    let transitions_before = derived.chain.len();
    let adopted_before = adopted_ids(&derived);
    Ok(summary(
        true,
        seq,
        &after,
        adopted_before,
        transitions_before,
    ))
}

fn a_local_ref_holds(layout: &RepositoryLayout, block: ObjectId) -> Result<bool> {
    for pointer in RefStore::new(layout.clone()).list_ref_pointers()? {
        let Ok(name) = LocalRefName::parse(&pointer.ref_name) else {
            continue;
        };
        if block_is_in_ref_history(layout, &name, block)? {
            return Ok(true);
        }
    }
    Ok(false)
}

//! **The one function that derives a repository's adopted set** (RFC 172 §3A): the root epoch (today's policy, read as written) plus the chain.
//!
//! Every reader of the trust set goes through [`derive_trust_set`] (`trust::load_maintainer_trust_policy` is its one public face); a test of the class
//! (`trust_chain::tests::no_reader_reads_the_policy_containers_except_through_the_derivation`) fails when another source file reads the policy or key containers
//! itself. **Once a chain exists the policy snapshot is never rewritten**, so a transition is one durable append and the snapshot is no second state to fall behind.
//!
//! **A repository with no chain reads exactly as 0.60.0 did**: with no record, this is the legacy read (`read_current_trust_policy_snapshot`, then each id's key
//! through `lookup_trust_key_entry`) with the same errors. **What a key's state is at each record follows today's rules:** an id stays bound to the key it was
//! first adopted with, a removed id stays bound, re-adding it with its key works, and a different key under a bound id is refused (here: a chain that does it is
//! broken).
//!
//! **A chain is judged here, once:** `seq` is the record's place, each `previous_record_hash` is the hash before it (the first one's is the root epoch's), a
//! signature verifies against the key adopted at that point and its statement names the trust tip it was appended at, and an action is one this build applies. A
//! failure is a [`ChainDefect`]: [`ChainDefectKind::Broken`] (`PRIKK-TRUST-CHAIN-BROKEN`) or [`ChainDefectKind::Invalid`] (`PRIKK-TRUST-TRANSITION-INVALID`).

use std::collections::BTreeMap;

use prikk_crypto::ED25519_KEY_LEN;
use prikk_error::{PrikkError, Result};

use super::container::{StoredTransition, damaged_chain_error, replay_transitions};
use super::{TransitionAction, TrustHash, TrustPoint, root_epoch_hash, signature_preimage};
use crate::foundation::layout::RepositoryLayout;
use crate::trust_index::{
    lookup_trust_key_entry, read_current_trust_policy_snapshot_with_tail, replay_trust_keys,
};

/// One adopted key, as the trust set holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyBinding {
    pub(crate) key_id: String,
    pub(crate) public_key: [u8; ED25519_KEY_LEN],
}

/// A key a `Retire` or `Rotate` took out of the adopted set, with the snapshot its objects are counted against (RFC 172 §3C; 0.61.0 Series 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RetiredKey {
    pub(crate) key_id: String,
    pub(crate) public_key: [u8; ED25519_KEY_LEN],
    /// The record that retired it.
    pub(crate) seq: u64,
    pub(crate) point: TrustPoint,
    /// A retirement's reason; `None` for a rotation's hand-over and for a retirement that gave none.
    pub(crate) reason: Option<String>,
    /// The id a rotation handed its place to.
    pub(crate) rotated_to: Option<String>,
}

/// Where a container's torn tail begins, when it has one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct TailStatus {
    pub(crate) trailing_partial_bytes: usize,
    pub(crate) tail_offset: usize,
}

/// Which finding a defective chain is reported as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChainDefectKind {
    /// A record that does not decode, or does not link, or cannot apply: `PRIKK-TRUST-CHAIN-BROKEN`.
    Broken,
    /// A claimed signature that does not verify against the key adopted at that point: `PRIKK-TRUST-TRANSITION-INVALID`.
    Invalid,
}

/// What is wrong with the chain, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChainDefect {
    pub(crate) kind: ChainDefectKind,
    /// The record's `seq`, when the defect is about one record.
    pub(crate) seq: Option<u64>,
    pub(crate) detail: String,
}

impl ChainDefect {
    fn broken(seq: Option<u64>, detail: impl Into<String>) -> Self {
        Self {
            kind: ChainDefectKind::Broken,
            seq,
            detail: detail.into(),
        }
    }

    fn invalid(seq: u64, detail: impl Into<String>) -> Self {
        Self {
            kind: ChainDefectKind::Invalid,
            seq: Some(seq),
            detail: detail.into(),
        }
    }

    /// The finding code.
    #[must_use]
    pub(crate) const fn code(&self) -> &'static str {
        match self.kind {
            ChainDefectKind::Broken => "PRIKK-TRUST-CHAIN-BROKEN",
            ChainDefectKind::Invalid => "PRIKK-TRUST-TRANSITION-INVALID",
        }
    }

    /// The sentence a refusal, `verify` and `doctor` carry: what is wrong, and the sound-copy sequence (nothing repairs a chain automatically: that would change what
    /// is trusted).
    #[must_use]
    pub(crate) fn sentence(&self) -> String {
        let place = self
            .seq
            .map_or_else(String::new, |seq| format!("transition {seq}: "));
        let detail = format!("{place}{}", self.detail);
        damaged_chain_error_text(&detail)
    }
}

fn damaged_chain_error_text(detail: &str) -> String {
    match damaged_chain_error(detail) {
        PrikkError::Integrity(message) => message,
        other => other.to_string(),
    }
}

/// The trust set a repository has now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DerivedTrust {
    /// Whether any key was ever adopted here: a policy snapshot exists, or the chain has a record. `false` is "never configured", which a publication check treats as
    /// missing and a read-only question treats as empty.
    pub(crate) configured: bool,
    /// The adopted keys, in the order they were adopted.
    pub(crate) adopted: Vec<KeyBinding>,
    /// The root epoch's hash (the trust tip while there is no chain).
    pub(crate) epoch_hash: TrustHash,
    /// The keys retired or rotated away, in the order the chain did it. **Not adopted** (nothing they sign after their point counts), and not forgotten: what
    /// they signed up to the point still counts (`verify`'s per-object judgement).
    pub(crate) retired: Vec<RetiredKey>,
    /// The chain's records, in order, each with the hash of its body.
    pub(crate) chain: Vec<StoredTransition>,
    /// The hash of the last record, or the root epoch's hash.
    pub(crate) trust_tip: TrustHash,
    /// The policy container's torn tail, if it has one.
    pub(crate) policy_tail: TailStatus,
    /// The chain container's torn tail, if it has one.
    pub(crate) chain_tail: TailStatus,
    /// Every id ever bound to a key and the key it is bound to (the epoch's key container, then the chain's adds). Filled only when the chain has a record; a
    /// repository with none asks the key container itself, as it always did.
    pub(crate) chain_bindings: BTreeMap<String, [u8; ED25519_KEY_LEN]>,
}

/// Derive the set, **reporting a defective chain as a value** (`verify` and `doctor` classify it; every other reader goes through [`derive_trust_set`], which fails
/// closed). The outer `Err` is an I/O or container failure unrelated to the chain's own links.
///
/// # Errors
/// The policy or key container's own errors, exactly as the legacy read gave them.
pub(crate) fn derive_detailed(
    layout: &RepositoryLayout,
) -> Result<std::result::Result<DerivedTrust, ChainDefect>> {
    let (snapshot, policy_trailing, policy_offset) =
        read_current_trust_policy_snapshot_with_tail(layout)?;
    // (`replay_transitions` reads nothing in a format-6, 7 or 8 repository: only format 9 has a chain.)
    let replay = replay_transitions(layout)?;
    let mut epoch: Vec<KeyBinding> = Vec::new();
    let configured_by_policy = snapshot.is_some();
    for key_id in snapshot.unwrap_or_default() {
        let entry = lookup_trust_key_entry(layout, &key_id)?.ok_or_else(|| {
            PrikkError::Integrity(format!(
                "trusted maintainer key {key_id} is missing or unreadable"
            ))
        })?;
        epoch.push(KeyBinding {
            key_id: entry.key_id,
            public_key: entry.public_key,
        });
    }
    let epoch_pairs: Vec<(String, [u8; ED25519_KEY_LEN])> = epoch
        .iter()
        .map(|key| (key.key_id.clone(), key.public_key))
        .collect();
    let epoch_hash = root_epoch_hash(&epoch_pairs)?;
    let chain_tail = TailStatus {
        trailing_partial_bytes: replay.trailing_partial_bytes,
        tail_offset: replay.tail_offset,
    };
    let policy_tail = TailStatus {
        trailing_partial_bytes: policy_trailing,
        tail_offset: policy_offset,
    };
    if let Some((offset, message)) = replay.first_failure() {
        return Ok(Err(ChainDefect::broken(
            None,
            format!("a record at byte offset {offset} does not read: {message}"),
        )));
    }
    let chain = replay.transitions;
    let mut derived = DerivedTrust {
        configured: configured_by_policy || !chain.is_empty(),
        adopted: epoch,
        epoch_hash,
        trust_tip: epoch_hash,
        retired: Vec::new(),
        chain: Vec::new(),
        policy_tail,
        chain_tail,
        chain_bindings: BTreeMap::new(),
    };
    if chain.is_empty() {
        return Ok(Ok(derived));
    }
    for entry in replay_trust_keys(layout)?.entries {
        derived
            .chain_bindings
            .entry(entry.key_id)
            .or_insert(entry.public_key);
    }
    if let Err(defect) = fold_chain(&mut derived, chain) {
        return Ok(Err(defect));
    }
    Ok(Ok(derived))
}

fn fold_chain(
    derived: &mut DerivedTrust,
    chain: Vec<StoredTransition>,
) -> std::result::Result<(), ChainDefect> {
    let mut previous = derived.epoch_hash;
    for (index, stored) in chain.iter().enumerate() {
        let record = &stored.record;
        let expected_seq = u64::try_from(index + 1).unwrap_or(u64::MAX);
        if record.seq != expected_seq {
            return Err(ChainDefect::broken(
                Some(record.seq),
                format!(
                    "it is record {expected_seq} of the chain but says it is {}",
                    record.seq
                ),
            ));
        }
        if record.previous_record_hash != previous {
            return Err(ChainDefect::broken(
                Some(record.seq),
                if index == 0 {
                    "its previous hash is not the hash of the root epoch (the policy as it stood when the chain began)"
                } else {
                    "its previous hash is not the hash of the record before it"
                },
            ));
        }
        if let Some(signing) = &record.signing {
            if signing.statement.trust_tip != record.previous_record_hash {
                return Err(ChainDefect::invalid(
                    record.seq,
                    "its statement names a trust tip other than the one it was appended at",
                ));
            }
            let Some(signer) = derived
                .adopted
                .iter()
                .find(|key| key.key_id == signing.signed_by)
            else {
                return Err(ChainDefect::invalid(
                    record.seq,
                    format!(
                        "it is signed by {}, which is not adopted at that point",
                        signing.signed_by
                    ),
                ));
            };
            let preimage = signature_preimage(record).ok().flatten().ok_or_else(|| {
                ChainDefect::broken(Some(record.seq), "its signature preimage cannot be built")
            })?;
            if prikk_crypto::verify_ed25519(&signer.public_key, &preimage, &signing.signature)
                .is_err()
            {
                return Err(ChainDefect::invalid(
                    record.seq,
                    format!(
                        "its signature does not verify against the key {} adopted at that point",
                        signing.signed_by
                    ),
                ));
            }
        }
        apply(derived, record.seq, &record.action)?;
        previous = stored.hash;
    }
    derived.trust_tip = previous;
    derived.chain = chain;
    Ok(())
}

fn apply(
    derived: &mut DerivedTrust,
    seq: u64,
    action: &TransitionAction,
) -> std::result::Result<(), ChainDefect> {
    match action {
        TransitionAction::Add { key_id, public_key } => {
            if let Some(gone) = derived.retired.iter().find(|key| &key.key_id == key_id) {
                return Err(ChainDefect::broken(
                    Some(seq),
                    format!(
                        "it adopts {key_id} again, but {key_id} was retired by transition {}: a retired key is never adopted again",
                        gone.seq
                    ),
                ));
            }
            bind(derived, seq, key_id, public_key)?;
            if !derived.adopted.iter().any(|key| &key.key_id == key_id) {
                derived.adopted.push(KeyBinding {
                    key_id: key_id.clone(),
                    public_key: *public_key,
                });
            }
        }
        TransitionAction::Remove { key_id } => {
            derived.adopted.retain(|key| &key.key_id != key_id);
        }
        TransitionAction::Retire {
            key_id,
            point,
            reason,
        } => {
            let key = take_adopted(derived, seq, "retires", key_id)?;
            derived.retired.push(RetiredKey {
                key_id: key.key_id,
                public_key: key.public_key,
                seq,
                point: point.clone(),
                reason: reason.clone(),
                rotated_to: None,
            });
        }
        TransitionAction::Rotate {
            from,
            to,
            public_key,
            point,
        } => {
            if from == to {
                return Err(ChainDefect::broken(
                    Some(seq),
                    format!("it rotates {from} to itself"),
                ));
            }
            if derived.adopted.iter().any(|key| &key.key_id == to) {
                return Err(ChainDefect::broken(
                    Some(seq),
                    format!("it rotates to {to}, which is already adopted"),
                ));
            }
            if let Some(gone) = derived.retired.iter().find(|key| &key.key_id == to) {
                return Err(ChainDefect::broken(
                    Some(seq),
                    format!(
                        "it rotates to {to}, which was retired by transition {}: a retired key is never adopted again",
                        gone.seq
                    ),
                ));
            }
            let key = take_adopted(derived, seq, "rotates", from)?;
            bind(derived, seq, to, public_key)?;
            derived.retired.push(RetiredKey {
                key_id: key.key_id,
                public_key: key.public_key,
                seq,
                point: point.clone(),
                reason: None,
                rotated_to: Some(to.clone()),
            });
            derived.adopted.push(KeyBinding {
                key_id: to.clone(),
                public_key: *public_key,
            });
        }
    }
    Ok(())
}

/// An id stays bound to the first key it was adopted with (a removed or retired id too): bind it now, or find it bound to the same key.
fn bind(
    derived: &mut DerivedTrust,
    seq: u64,
    key_id: &str,
    public_key: &[u8; ED25519_KEY_LEN],
) -> std::result::Result<(), ChainDefect> {
    match derived.chain_bindings.get(key_id) {
        Some(bound) if bound != public_key => Err(ChainDefect::broken(
            Some(seq),
            format!("it adopts {key_id} with a key other than the one {key_id} is bound to"),
        )),
        Some(_) => Ok(()),
        None => {
            derived
                .chain_bindings
                .insert(key_id.to_string(), *public_key);
            Ok(())
        }
    }
}

/// Take `key_id` out of the adopted set, or say the record names a key that is not adopted at that point.
fn take_adopted(
    derived: &mut DerivedTrust,
    seq: u64,
    verb: &str,
    key_id: &str,
) -> std::result::Result<KeyBinding, ChainDefect> {
    let position = derived
        .adopted
        .iter()
        .position(|key| key.key_id == key_id)
        .ok_or_else(|| {
            ChainDefect::broken(
                Some(seq),
                format!("it {verb} {key_id}, which is not adopted at that point"),
            )
        })?;
    Ok(derived.adopted.remove(position))
}

/// **The derivation, over a trust record held in memory** (0.61.0 Series 5): the root epoch from `snapshot` and `entries` (the key container, an id's first key first), then the
/// chain folded exactly as [`derive_detailed`] folds it. `trust import` judges a file's record with this **before it writes anything**, so a chain that does not derive
/// leaves the stage as it was. Tails are zero: a file holds none.
///
/// # Errors
/// A trusted id the entries do not bind (the same error the containers' own read gives).
pub(crate) fn derive_from_parts(
    snapshot: Option<&[String]>,
    entries: &[(String, [u8; ED25519_KEY_LEN])],
    chain: Vec<StoredTransition>,
) -> Result<std::result::Result<DerivedTrust, ChainDefect>> {
    let mut epoch: Vec<KeyBinding> = Vec::new();
    for key_id in snapshot.unwrap_or_default() {
        let (_, public_key) = entries.iter().find(|(id, _)| id == key_id).ok_or_else(|| {
            PrikkError::Integrity(format!(
                "trusted maintainer key {key_id} is missing or unreadable"
            ))
        })?;
        epoch.push(KeyBinding {
            key_id: key_id.clone(),
            public_key: *public_key,
        });
    }
    let epoch_pairs: Vec<(String, [u8; ED25519_KEY_LEN])> = epoch
        .iter()
        .map(|key| (key.key_id.clone(), key.public_key))
        .collect();
    let epoch_hash = root_epoch_hash(&epoch_pairs)?;
    let mut derived = DerivedTrust {
        configured: snapshot.is_some() || !chain.is_empty(),
        adopted: epoch,
        epoch_hash,
        trust_tip: epoch_hash,
        retired: Vec::new(),
        chain: Vec::new(),
        policy_tail: TailStatus::default(),
        chain_tail: TailStatus::default(),
        chain_bindings: BTreeMap::new(),
    };
    if chain.is_empty() {
        return Ok(Ok(derived));
    }
    for (id, key) in entries {
        derived.chain_bindings.entry(id.clone()).or_insert(*key);
    }
    if let Err(defect) = fold_chain(&mut derived, chain) {
        return Ok(Err(defect));
    }
    Ok(Ok(derived))
}

/// **The one derivation function.** Fails closed: a defective chain is an error naming the sound-copy sequence, so no reader acts on a set it cannot trust.
///
/// # Errors
/// The container errors of [`derive_detailed`]; a chain defect as [`PrikkError::Integrity`].
pub(crate) fn derive_trust_set(layout: &RepositoryLayout) -> Result<DerivedTrust> {
    match derive_detailed(layout)? {
        Ok(derived) => Ok(derived),
        Err(defect) => Err(PrikkError::Integrity(defect.sentence())),
    }
}

#[cfg(test)]
#[path = "derive/tests.rs"]
mod tests;

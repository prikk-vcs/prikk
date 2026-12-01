//! **`trust export` and `trust import`** (RFC 172 §8 item 3; 0.61.0 Series 5): a fresh stage with the live repository's trust.
//!
//! **A deliberate command, never a side effect of any other import** (RFC 172 §8 item 2 stands: `archive import`, `bundle import` and `sync accept` adopt nothing).
//! The file is [`TrustRecordFile`](crate::trust_chain::record_file::TrustRecordFile): the source's root epoch, every key it binds, and its chain, byte for byte; it carries
//! no history and no seed.
//!
//! * **`export`** reads no seed and opens the repository for reading. It works for a source never upgraded (no chain: the policy and its keys) and for a format-9 one.
//!   It refuses a source that has no trust record, and one whose containers have a torn tail or damage (it never exports a record that is mid-append).

use prikk_error::{PrikkError, RefusalKind, Result};

use crate::foundation::layout::RepositoryLayout;
use crate::trust_chain::derive::{TrustInput, derive_input, derive_trust_set};
use crate::trust_chain::record_file::TrustRecordFile;
use crate::trust_index::{read_current_trust_policy_snapshot_with_tail, replay_trust_keys};

pub(super) fn refuse(id: &'static str, message: impl Into<String>) -> PrikkError {
    PrikkError::Refusal {
        kind: RefusalKind::Named { id },
        message: message.into(),
    }
}

/// The trust record of `layout` as a file's bytes. **Reads only.**
///
/// # Errors
/// `no-trust-record` for a repository that never adopted a key; the chain's own refusal for a damaged chain; a torn tail on any of the three containers, naming
/// `prikk doctor --repair-tails`.
pub fn export_trust_record(layout: &RepositoryLayout) -> Result<Vec<u8>> {
    layout.require_current_format()?;
    let derived = derive_trust_set(layout)?;
    let keys = replay_trust_keys(layout)?;
    let (snapshot, policy_trailing, policy_offset) =
        read_current_trust_policy_snapshot_with_tail(layout)?;
    if keys.has_item_failure() {
        return Err(PrikkError::Integrity(
            "the trust key container has a damaged record; nothing is exported from it (run `prikk doctor`)"
                .to_string(),
        ));
    }
    for (what, trailing, offset) in [
        (
            "the trust key container",
            keys.trailing_partial_bytes,
            keys.tail_offset,
        ),
        ("the trust policy container", policy_trailing, policy_offset),
        (
            "the trust chain",
            derived.chain_tail.trailing_partial_bytes,
            derived.chain_tail.tail_offset,
        ),
    ] {
        if trailing != 0 {
            return Err(PrikkError::Integrity(format!(
                "{what} has an incomplete tail at byte offset {offset} ({trailing} byte(s)): the record is mid-append, and nothing is exported from it; run `prikk doctor --repair-tails`"
            )));
        }
    }
    if snapshot.is_none() && derived.chain.is_empty() {
        return Err(refuse(
            "no-trust-record",
            "this repository has no trust record to export: no key was ever adopted here",
        ));
    }
    let file = TrustRecordFile {
        policy: snapshot,
        keys: keys
            .entries
            .into_iter()
            .map(|entry| (entry.key_id, entry.public_key))
            .collect(),
        chain: derived
            .chain
            .iter()
            .map(|stored| stored.record.clone())
            .collect(),
    };
    // The file must derive to the very record it was read from.
    let check = derive_input(TrustInput::from_parts(
        file.policy.clone(),
        file.keys.clone(),
        derived.chain.clone(),
    ))?;
    match check {
        Ok(again) if again.trust_tip == derived.trust_tip => {}
        _ => {
            return Err(PrikkError::Integrity(
                "the trust record read from the containers does not derive to this repository's trust tip; nothing is exported"
                    .to_string(),
            ));
        }
    }
    file.encode()
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------
// trust import
// ---------------------------------------------------------------------------------------------------------------------------------------------------------------

use crate::foundation::layout::{DEFAULT_ACTIVE_NAME, LockableContainer};
use crate::lock::{ActiveLock, acquire_container_locks};
use crate::trust_chain::container::StoredTransition;
use crate::trust_chain::container::{append_record, replay_transitions};
use crate::trust_chain::{encode_record_body, record_hash_of_body};
use crate::trust_index::{
    TrustKeyEntry, append_trust_key_entry, append_trust_policy_snapshot, replay_trust_policy,
};

/// One key the imported record binds, and where it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ImportedKey {
    /// The bound id.
    pub key_id: String,
    /// Its public key, in hex.
    pub public_key: String,
    /// `adopted`, `removed` or `retired`.
    pub state: &'static str,
}

/// What `trust import` did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ImportedTrust {
    /// `true`: something was written. `false`: the stage already held exactly this record (a repeat after the last write).
    pub imported: bool,
    /// `true` when the stage held a prefix of this file's record and this run completed it.
    pub resumed: bool,
    /// Every key the record binds, with where it stands.
    pub keys: Vec<ImportedKey>,
    /// The adopted ids now, in adoption order.
    pub adopted: Vec<String>,
    /// How many transitions the chain holds.
    pub transitions: usize,
    /// The trust tip, in hex: the source's.
    pub trust_tip: String,
}

fn exists(what: &str) -> PrikkError {
    refuse(
        "trust-record-exists",
        format!(
            "this repository already has a trust record ({what}), and `trust import` only gives one to a repository that has none (made by `prikk init`, before any `trust maintainer add`; `prikk setup` writes one). Nothing was written"
        ),
    )
}

/// Import the trust record in `bytes` into `layout`.
///
/// **Only into a repository with no trust record, or one that holds exactly a prefix of this file's record** (a repeat after a kill completes it). **Every check comes
/// before the first write**: the stage's own state, the file's decoding, and the imported chain deriving (by `derive_input`, the one derivation). The
/// writes are ordered keys, then the policy snapshot, then the chain's records, so every state a kill can leave is a prefix of this record.
///
/// # Errors
/// `trust-record-exists` (a different record, or any other); `chain-needs-upgrade` (a chain into a format-6, 7 or 8 stage); `input-undecodable`;
/// `imported-chain-does-not-derive`; a torn tail or a damaged container of the stage, naming `prikk doctor --repair-tails`.
pub fn import_trust_record(layout: &RepositoryLayout, bytes: &[u8]) -> Result<ImportedTrust> {
    layout.require_current_format()?;
    let file = TrustRecordFile::decode(bytes)
        .map_err(|err| refuse("input-undecodable", err.to_string()))?;
    if !file.chain.is_empty() && !layout.format().has_trust_chain() {
        return Err(refuse(
            "chain-needs-upgrade",
            format!(
                "the file holds a trust chain, which a format-{} repository does not have; run `prikk format upgrade` to move the stage to format 9 (a prikk older than this one cannot open a format-9 repository), then import again. Nothing was written",
                layout.format().number()
            ),
        ));
    }
    // The imported record must derive, before anything is written.
    let mut stored = Vec::with_capacity(file.chain.len());
    for record in &file.chain {
        stored.push(StoredTransition {
            record: record.clone(),
            hash: record_hash_of_body(&encode_record_body(record)?),
        });
    }
    let derived = match derive_input(TrustInput::from_parts(
        file.policy.clone(),
        file.keys.clone(),
        stored,
    )) {
        Ok(Ok(derived)) => derived,
        Ok(Err(defect)) => {
            return Err(refuse(
                "imported-chain-does-not-derive",
                format!(
                    "the file's trust record does not derive, and nothing was written: {}",
                    defect.detail
                ),
            ));
        }
        Err(err) => {
            return Err(refuse(
                "imported-chain-does-not-derive",
                format!("the file's trust record does not derive, and nothing was written: {err}"),
            ));
        }
    };
    let _active_lock = ActiveLock::acquire_for_write(layout, DEFAULT_ACTIVE_NAME)?;
    let _trust_policy_lock = acquire_container_locks(layout, &[LockableContainer::TrustPolicy])?;
    crate::refs::ensure_no_incomplete_publication(layout)?;
    // What the stage holds now: it must be nothing, or a prefix of exactly this record.
    let key_replay = replay_trust_keys(layout)?;
    let policy_replay = replay_trust_policy(layout)?;
    let chain_replay = replay_transitions(layout)?;
    if key_replay.has_item_failure()
        || policy_replay.has_item_failure()
        || chain_replay.first_failure().is_some()
    {
        return Err(PrikkError::Integrity(
            "a trust container of this repository has a damaged record; nothing is imported over it (run `prikk doctor`)"
                .to_string(),
        ));
    }
    for (what, trailing, offset) in [
        (
            "the trust key container",
            key_replay.trailing_partial_bytes,
            key_replay.tail_offset,
        ),
        (
            "the trust policy container",
            policy_replay.trailing_partial_bytes,
            policy_replay.tail_offset,
        ),
        (
            "the trust chain",
            chain_replay.trailing_partial_bytes,
            chain_replay.tail_offset,
        ),
    ] {
        if trailing != 0 {
            return Err(PrikkError::Integrity(format!(
                "{what} has an incomplete tail at byte offset {offset} ({trailing} byte(s)); run `prikk doctor --repair-tails`, then run the same `trust import` again (nothing was applied)"
            )));
        }
    }
    let held_keys: Vec<(String, [u8; 32])> = key_replay
        .entries
        .iter()
        .map(|entry| (entry.key_id.clone(), entry.public_key))
        .collect();
    let keys_done = held_keys.len();
    if file.keys.get(..keys_done) != Some(&held_keys[..]) {
        return Err(exists(
            "its key container holds keys this file's record does not",
        ));
    }
    let policy_done = match (policy_replay.entries.as_slice(), &file.policy) {
        ([], _) => false,
        ([held], Some(ids)) if held.key_ids == *ids => true,
        _ => return Err(exists("its policy is not this file's")),
    };
    let held_chain: Vec<&crate::trust_chain::TransitionRecord> = chain_replay
        .transitions
        .iter()
        .map(|stored| &stored.record)
        .collect();
    let chain_done = held_chain.len();
    if chain_done > file.chain.len()
        || held_chain
            .iter()
            .zip(&file.chain)
            .any(|(held, own)| *held != own)
    {
        return Err(exists("its chain is not a prefix of this file's"));
    }
    // The order of the writes: keys, then the policy, then the chain. A state out of that order is not a prefix of this record.
    let keys_complete = keys_done == file.keys.len();
    let policy_complete = file.policy.is_none() || policy_done;
    if (policy_done && !keys_complete) || (chain_done > 0 && !(keys_complete && policy_complete)) {
        return Err(exists(
            "what it holds is not a prefix of this file's record",
        ));
    }
    let resumed = keys_done > 0 || policy_done || chain_done > 0;
    let finished = keys_complete && policy_complete && chain_done == file.chain.len();
    if !finished {
        for (id, key) in file.keys.iter().skip(keys_done) {
            append_trust_key_entry(
                layout,
                &TrustKeyEntry {
                    key_id: id.clone(),
                    public_key: *key,
                },
            )?;
        }
        if let (Some(ids), false) = (&file.policy, policy_done) {
            append_trust_policy_snapshot(layout, ids)?;
        }
        for record in file.chain.iter().skip(chain_done) {
            append_record(layout, record)?;
        }
    }
    let now = derive_trust_set(layout)?;
    if now.trust_tip != derived.trust_tip {
        return Err(PrikkError::Integrity(
            "after the import the repository's trust tip is not the file's; the record on disk is a prefix of the file's, and the same `trust import` completes it"
                .to_string(),
        ));
    }
    let state_of = |id: &str| -> &'static str {
        if now.adopted.iter().any(|key| key.key_id == id) {
            "adopted"
        } else if now.retired.iter().any(|key| key.key_id == id) {
            "retired"
        } else {
            "removed"
        }
    };
    // Every id the stage binds: the root epoch's keys, then the ids the chain's adds bound.
    let mut keys: Vec<ImportedKey> = file
        .keys
        .iter()
        .map(|(id, key)| ImportedKey {
            key_id: id.clone(),
            public_key: prikk_hash::to_hex(key),
            state: state_of(id),
        })
        .collect();
    for (id, key) in &now.bindings {
        if !file.keys.iter().any(|(held, _)| held == id) {
            keys.push(ImportedKey {
                key_id: id.clone(),
                public_key: prikk_hash::to_hex(key),
                state: state_of(id),
            });
        }
    }
    Ok(ImportedTrust {
        imported: !finished,
        resumed: resumed && !finished,
        keys,
        adopted: now.adopted.iter().map(|key| key.key_id.clone()).collect(),
        transitions: now.chain.len(),
        trust_tip: prikk_hash::to_hex(&now.trust_tip),
    })
}

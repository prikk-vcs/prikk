//! The trust sections an archive carries from a format-9 repository whose trust changed through the chain (0.61.0 Series 2 part 3).
//!
//! An archive's `TrustPolicy` and `MaintainerKeys` sections are an **inert record** of who this repository adopted: `archive verify` decodes them to say which
//! carried key signed what, and `archive import` never adopts from them (RFC 172 §8 item 2). A repository that has a chain keeps its root epoch in the policy
//! and key containers and everything after it in the chain, so copying the two containers' bytes would carry a stale set: `verify` of the archive would call a
//! key that was added by a transition unknown, and one that was removed still adopted. So **a repository with a chain carries the set it derives**: one policy
//! snapshot of the adopted ids, and the key material of every key the repository ever bound (the key container's entries, then the chain's `Add`s). **The chain
//! itself never travels**, and a repository with no chain carries its containers byte for byte, as before.

use prikk_error::Result;

use crate::foundation::layout::RepositoryLayout;
use crate::trust_chain::TransitionAction;
use crate::trust_chain::derive::derive_trust_set;
use crate::trust_index::{
    TrustKeyEntry, TrustPolicySnapshotEntry, encode_trust_key_record, encode_trust_policy_record,
    replay_trust_keys,
};

/// The bytes of the policy and key sections to carry, or `None` when the repository has no chain (its containers are carried as they are).
pub(super) fn derived_sections(layout: &RepositoryLayout) -> Result<Option<(Vec<u8>, Vec<u8>)>> {
    let derived = derive_trust_set(layout)?;
    if derived.chain.is_empty() {
        return Ok(None);
    }
    let policy = encode_trust_policy_record(&TrustPolicySnapshotEntry {
        key_ids: derived
            .adopted
            .iter()
            .map(|key| key.key_id.clone())
            .collect(),
    })?;
    let mut keys = Vec::new();
    let mut carried: Vec<String> = Vec::new();
    for entry in replay_trust_keys(layout)?.entries {
        keys.extend_from_slice(&encode_trust_key_record(&entry)?);
        carried.push(entry.key_id);
    }
    for stored in &derived.chain {
        if let TransitionAction::Add { key_id, public_key } = &stored.record.action {
            if !carried.contains(key_id) {
                keys.extend_from_slice(&encode_trust_key_record(&TrustKeyEntry {
                    key_id: key_id.clone(),
                    public_key: *public_key,
                })?);
                carried.push(key_id.clone());
            }
        }
    }
    Ok(Some((policy, keys)))
}

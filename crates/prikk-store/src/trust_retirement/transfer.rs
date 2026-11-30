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
use crate::trust_chain::derive::{derive_from_parts, derive_trust_set};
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
    let stored: Vec<_> = derived.chain.to_vec();
    let check = derive_from_parts(file.policy.as_deref(), &file.keys, stored)?;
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

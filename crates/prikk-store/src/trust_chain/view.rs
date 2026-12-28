//! What `trust maintainer list` shows of the chain (0.61.0 Series 2 part 4): the records as plain data, and the trust tip, read through the one derivation function.
//! **It reads no seed and opens nothing but the repository's own trust containers**; a defective chain is an error naming the sound-copy sequence (the list
//! refuses, as every other reader of the adopted set does).

use prikk_error::Result;

use super::derive::derive_trust_set;
use super::{TransitionAction, TrustPoint};
use crate::foundation::layout::RepositoryLayout;

/// One ref of a point, as it prints.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PointRefView {
    /// The ref's name.
    pub ref_name: String,
    /// The tip block, in hex.
    pub tip_block: String,
    /// The tip ref-state in hex, or `None` for `--at <ref>=<block>`.
    pub tip_ref_state: Option<String>,
}

/// One chain record, as `trust maintainer list` shows it. `key_id` is the key the action is about (a rotation's `from`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TransitionView {
    /// `1` for the first record.
    pub seq: u64,
    /// `add`, `remove`, `retire` or `rotate`.
    pub action: &'static str,
    /// The key the action is about.
    pub key_id: String,
    /// A rotation's new key id.
    pub to: Option<String>,
    /// The public key an `add` or a `rotate` adopts, in hex.
    pub public_key: Option<String>,
    /// A `retire`'s or `rotate`'s point.
    pub point: Option<Vec<PointRefView>>,
    /// A `retire`'s reason, when it gave one.
    pub reason: Option<String>,
    /// The signer's key id; `None` for an unsigned record.
    pub signed_by: Option<String>,
    /// A signed record's statement: the trust tip and the block it names, in hex.
    pub statement: Option<(String, String)>,
}

/// The chain and the trust tip.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TrustChainView {
    /// Whether this repository's format records trust changes in a chain (format 9): the list shows the chain only there.
    pub format_has_a_chain: bool,
    /// The trust tip, in hex: the hash of the last record, or of the root epoch while there is none.
    pub trust_tip: String,
    /// The records, in order; empty with no chain.
    pub records: Vec<TransitionView>,
    /// **Each adopted id whose public key is adopted as another id too** (0.68.0 Series 1e), and the other ids, from the same derivation: `trust maintainer list` marks
    /// each such row. An adopted id with no such key is not a key of the map.
    pub also_adopted_as: std::collections::BTreeMap<String, Vec<String>>,
}

fn point_view(point: &TrustPoint) -> Vec<PointRefView> {
    point
        .refs
        .iter()
        .map(|entry| PointRefView {
            ref_name: entry.ref_name.clone(),
            tip_block: entry.tip_block.to_hex(),
            tip_ref_state: entry.tip_ref_state.map(|state| state.to_hex()),
        })
        .collect()
}

/// Read the chain and the trust tip.
///
/// # Errors
/// The derivation's: a container error, or a defective chain (naming the sound-copy sequence).
pub fn trust_chain_view(layout: &RepositoryLayout) -> Result<TrustChainView> {
    Ok(view_of(layout, &derive_trust_set(layout)?))
}

/// The view of one derived set (0.67.0 N1: `trust maintainer list` shows its keys and its chain from one derivation).
pub(crate) fn view_of(
    layout: &RepositoryLayout,
    derived: &super::derive::DerivedTrust,
) -> TrustChainView {
    let records = derived
        .chain
        .iter()
        .map(|stored| {
            let record = &stored.record;
            let mut reason = None;
            let (action, key_id, to, public_key, point) = match &record.action {
                TransitionAction::Add { key_id, public_key } => (
                    record.action.id(),
                    key_id.clone(),
                    None,
                    Some(prikk_hash::to_hex(public_key)),
                    None,
                ),
                TransitionAction::Remove { key_id } => {
                    (record.action.id(), key_id.clone(), None, None, None)
                }
                TransitionAction::Retire {
                    key_id,
                    point,
                    reason: why,
                } => {
                    reason.clone_from(why);
                    (
                        record.action.id(),
                        key_id.clone(),
                        None,
                        None,
                        Some(point_view(point)),
                    )
                }
                TransitionAction::MovePointEarlier { key_id, point } => (
                    record.action.id(),
                    key_id.clone(),
                    None,
                    None,
                    Some(point_view(point)),
                ),
                TransitionAction::RetireAuthor {
                    key_id,
                    public_key,
                    point,
                    reason: why,
                } => {
                    reason.clone_from(why);
                    (
                        record.action.id(),
                        key_id.clone(),
                        None,
                        Some(prikk_hash::to_hex(public_key)),
                        Some(point_view(point)),
                    )
                }
                TransitionAction::Rotate {
                    from,
                    to,
                    public_key,
                    point,
                } => (
                    record.action.id(),
                    from.clone(),
                    Some(to.clone()),
                    Some(prikk_hash::to_hex(public_key)),
                    Some(point_view(point)),
                ),
            };
            TransitionView {
                seq: record.seq,
                action,
                key_id,
                to,
                public_key,
                point,
                reason,
                signed_by: record.signing.as_ref().map(|s| s.signed_by.clone()),
                statement: record.signing.as_ref().map(|s| {
                    (
                        prikk_hash::to_hex(&s.statement.trust_tip),
                        s.statement.in_history.to_hex(),
                    )
                }),
            }
        })
        .collect();
    TrustChainView {
        format_has_a_chain: layout.format().has_trust_chain(),
        trust_tip: prikk_hash::to_hex(&derived.trust_tip),
        records,
        also_adopted_as: derived
            .adopted
            .iter()
            .filter_map(|key| {
                super::key_pairs::still_adopted(derived, &key.key_id)
                    .map(|others| (key.key_id.clone(), others.ids))
            })
            .collect(),
    }
}

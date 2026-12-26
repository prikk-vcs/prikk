//! 0.65.0 Series 3, rule 3, and 0.66.0: **does the repository trust everything behind this point?**
//!
//! One function ([`judge`]) judges every record a history reaches with [`PublicationTrustVerifier`], the verifier `verify` itself uses (not a
//! copy of it), so a history this refuses is a history `verify` would report. **A retired signer passes** (a retirement keeps what the key
//! signed before it), **and a removed signer's work anywhere in the history refuses**, a middle block's as much as the tip's.
//!
//! For a branch it reads what `verify` reads for that branch: the chain of RefStates through `previous_ref_state_id`, each RefState's
//! RefUpdate in the ref's own log, and every Block reachable from any of those RefStates' targets. For a Block it reads the Block's ancestry.
//! It reads each Block once, so it is linear in the history: 1.2 to 1.8 seconds for 10,000 blocks (measured, release build). A caller that
//! has judged part of a history before says so (`known`), and the walk stops there.

use std::collections::{BTreeMap, BTreeSet};

use prikk_error::{PrikkError, Result};
use prikk_object::{
    ObjectEnvelope, ObjectId, ObjectType, RefKind, RefStatePayload, RefUpdatePayload,
};

use super::ancestry::{mainline_or_sole_parent, walk_ancestors};
use super::verifier::PublicationTrustVerifier;
use crate::foundation::layout::RepositoryLayout;
use crate::object_store::ObjectReader;
use crate::refs::RefStore;
use crate::trust::retired::{POINT_NOT_HELD_CODE, POINT_NOT_HELD_EITHER_WAY};
use crate::trust::{PublicationTrustIssue, SIGNED_AFTER_RETIREMENT_CODE};

/// What the first record the repository does not trust came to, and how many there were.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct HistoryTrustFinding {
    /// The first issue, in `verify`'s own words and code (`PRIKK-TRUST-PUBLICATION-UNTRUSTED` for a removed signer).
    pub first: PublicationTrustIssue,
    /// How many issues the walk found in all.
    pub issue_count: usize,
    /// How many records the walk judged.
    pub checked_records: usize,
    /// **The newest block on the branch's mainline whose whole history this repository trusts** (0.65.0): the walk starts at the tip and follows its one parent,
    /// or a merge block's `mainline_parent_id`, and stops at the first block that is not itself untrusted and has no untrusted block among its ancestors (the
    /// whole parent graph, not the mainline only). `None` when the walk reaches the root without one, or when the tip's own history cannot be walked. It is the
    /// block a branch made to leave the untrusted work behind can start from (`branch create --from`). Judged from the verdicts of the walk above, with no new read.
    pub newest_trusted_block: Option<ObjectId>,
    /// **Whether the repository has a trust chain** (format 9 and up): where it has none, `retire` refuses (it records a transition in the chain), and the
    /// ways out say so and put `prikk format upgrade` before it (0.67.0 F8).
    pub has_a_trust_chain: bool,
    /// **What this repository's trust record says of the key the first finding names** (0.69.0 Series 1c): its standing, from the set the judgement ran under, in the place of a
    /// fixed clause about one key id and retired keys. `None` where the first finding names no key (an unsigned record).
    pub key_note: Option<String>,
}

/// What the walk keeps of each Block it judges: whether the repository trusts it, and its parents (all of them, and the mainline one a merge names).
struct JudgedBlock {
    trusted: bool,
    parents: Vec<ObjectId>,
    mainline: Option<Option<ObjectId>>,
}

/// The newest block on the mainline from `tip` that is trusted and has no untrusted ancestor (the whole parent graph).
fn newest_trusted_on_mainline(
    judged: &BTreeMap<ObjectId, JudgedBlock>,
    tip: ObjectId,
    known: &mut dyn FnMut(ObjectId) -> bool,
) -> Option<ObjectId> {
    // `tainted[b]`: b is untrusted, or some ancestor of b is. Iterative post-order over the parent graph; each block is settled once.
    let mut tainted: BTreeMap<ObjectId, bool> = BTreeMap::new();
    let mut stack: Vec<(ObjectId, bool)> = vec![(tip, false)];
    while let Some((id, expanded)) = stack.pop() {
        if tainted.contains_key(&id) {
            continue;
        }
        let Some(block) = judged.get(&id) else {
            // Not read in this walk: it was judged clean before, with everything behind it.
            if !known(id) {
                return None;
            }
            tainted.insert(id, false);
            continue;
        };
        if expanded {
            let mut bad = !block.trusted;
            for parent in &block.parents {
                bad = bad || tainted.get(parent).copied().unwrap_or(true);
            }
            tainted.insert(id, bad);
        } else {
            stack.push((id, true));
            for parent in &block.parents {
                if !tainted.contains_key(parent) {
                    stack.push((*parent, false));
                }
            }
        }
    }
    let mut current = tip;
    let mut seen = BTreeSet::new();
    loop {
        if !seen.insert(current) {
            return None;
        }
        if !tainted.get(&current).copied().unwrap_or(true) {
            return Some(current);
        }
        match judged.get(&current)?.mainline {
            Some(Some(parent)) => current = parent,
            _ => return None,
        }
    }
}

/// What a write was about to build on, which decides how the ways out are worded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Building<'a> {
    /// A closed branch of this repository (`branch reopen`).
    ClosedBranch(&'a str),
    /// A branch of this repository.
    Branch(&'a str),
    /// History received from another repository (`remotes/…`, or what an import was about to adopt).
    Received(&'a str),
    /// A block named by its id.
    Block(ObjectId),
}

impl std::fmt::Display for Building<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ClosedBranch(name) | Self::Branch(name) | Self::Received(name) => {
                f.write_str(name)
            }
            Self::Block(id) => write!(f, "block {id}"),
        }
    }
}

impl HistoryTrustFinding {
    /// **The refusal's sentence, one shape for every refusal that judges history** (the writers', `branch reopen`'s, and the reason an adopting import keeps
    /// a branch under `remotes/`): `head` ends in *holds records this repository does not trust*; the count follows, then `then` (what was done instead, or
    /// nothing), then the first finding and the ways out. **0.67.0 W:** over a key that signed past its retirement point the finding's words end in the
    /// sequence that moves the sound history to a new repository, so the way out that works in place comes first and the finding after it.
    #[must_use]
    pub fn sentence(&self, head: &str, then: &str, building: Building<'_>, again: &str) -> String {
        let ways_out = self.ways_out(building, again);
        if self.first.code == SIGNED_AFTER_RETIREMENT_CODE {
            format!(
                "{head} ({} finding(s)){then}. Ways out: {ways_out}. The first finding, {}: {}",
                self.issue_count, self.first.code, self.first.message
            )
        } else {
            format!(
                "{head} ({} finding(s); the first, {}: {}){then}. Ways out: {ways_out}",
                self.issue_count, self.first.code, self.first.message
            )
        }
    }

    /// 0.66.0 (owner ruling Q6): **the ways out, chosen by the first finding's kind**: a removed signer can be added back and retired; a
    /// retirement is not undone; a record with no signature, or with one that does not verify, is not mended by any change of keys.
    /// `again` is what to run once the repository trusts the history.
    #[must_use]
    pub fn ways_out(&self, building: Building<'_>, again: &str) -> String {
        let start_over = self.start_over(building);
        let note = self.key_note.as_deref().unwrap_or(
            "a public key is adopted under one key id only, and `add` says if this repository holds the key already",
        );
        let unsigned = self.first.subject.as_ref().is_some_and(|subject| {
            subject
                .findings
                .iter()
                .all(|finding| finding.outcome == "unsigned")
        });
        match self.first.code {
            "PRIKK-TRUST-PUBLICATION-UNTRUSTED" if unsigned => format!(
                "the record carries no maintainer signature, so no change of keys makes it count: restore `.prikk/` from a sound copy, or \
                 {start_over}"
            ),
            "PRIKK-TRUST-PUBLICATION-UNTRUSTED" => match building {
                Building::Received(name) => format!(
                    "if you trust whoever signed it, adopt that key (`prikk trust maintainer add --key-id <id> --public-key <hex>`, the \
                     public key from the sender; {note}), then {again}; if you do not, do not build on {name}"
                ),
                _ if !self.has_a_trust_chain => format!(
                    "this repository has no trust chain (its format is older than 9), and `prikk trust maintainer retire` records a transition in \
                     one, so it needs `prikk format upgrade` first: if the key was removed by mistake, or its holder simply left, add it back \
                     (`prikk trust maintainer add --key-id <id> --public-key <hex>`; {note}), run `prikk format upgrade` (it refuses while `prikk verify` does not pass, so the key comes \
                     back first), then `prikk trust maintainer retire` it, which keeps what it signed and refuses what it signs next, then {again}; \
                     if the key was compromised, {start_over}"
                ),
                _ => format!(
                    "if the key was removed by mistake, or its holder simply left, add it back (`prikk trust maintainer add --key-id <id> --public-key <hex>`; {note}) and `prikk \
                     trust maintainer retire` it, which keeps what it signed and refuses what it signs next, then {again}; if the key was \
                     compromised, {start_over}"
                ),
            },
            SIGNED_AFTER_RETIREMENT_CODE => format!(
                "a retirement is not undone, so no change of keys makes that work count: {start_over}{}",
                self.then_close_and_review(building)
            ),
            POINT_NOT_HELD_CODE => format!(
                "the key was retired, and this repository does not hold everything the retirement's point names, so it is not known here whether the point reaches the object, and it does not count until it is known. \
                 Nothing is damaged. {POINT_NOT_HELD_EITHER_WAY}; then {again}"
            ),
            "PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE" => format!(
                "a signature that does not verify means the record was damaged or altered, and no change of keys mends it: restore \
                 `.prikk/` from a sound copy, or {start_over}"
            ),
            _ => "run `prikk verify`, which says what it found and the way out".to_string(),
        }
    }

    /// **What follows the new branch after a retirement (0.69.0 Series 1c): the old ref closed, and what came after the point read** before any of it is committed again. It is the
    /// in-place route, and it never advises copying the old tip's files.
    fn then_close_and_review(&self, building: Building<'_>) -> String {
        let (name, closed) = match building {
            Building::ClosedBranch(name) => (name, true),
            Building::Branch(name) => (name, false),
            Building::Received(_) | Building::Block(_) => return String::new(),
        };
        let Some(block) = self.newest_trusted_block else {
            return String::new();
        };
        let close = if closed {
            String::new()
        } else {
            format!("`prikk branch close {name}` (a closed branch still reads), then ")
        };
        format!(
            "; {close}`prikk diff --from {block} --to {name}` shows what came after it, and you commit on the new branch only what you trust"
        )
    }

    /// Leaving the untrusted work behind.
    fn start_over(&self, building: Building<'_>) -> String {
        let (leave, branch) = match building {
            Building::ClosedBranch(name) => ("closed", name),
            Building::Branch(name) => ("as it is", name),
            Building::Received(name) => return format!("do not build on {name}"),
            Building::Block(id) => {
                return match self.newest_trusted_block {
                    Some(block) => format!(
                        "start from {block} instead, the newest block behind {id} whose whole history this repository trusts"
                    ),
                    None => {
                        format!("do not build on {id}: no block behind it is free of that work")
                    }
                };
            }
        };
        match self.newest_trusted_block {
            Some(block) => format!(
                "leave {branch} {leave} and start a new branch from {block}, the newest block of {branch} whose whole history this repository trusts: \
                 `prikk branch create heads/<new> --from {block}`"
            ),
            None => format!("leave {branch} {leave}: no block of {branch} is free of that work"),
        }
    }
}

/// Where a history to judge starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Behind {
    /// A local branch's RefState: its chain, their log records, and every Block they reach.
    Branch(ObjectId),
    /// A Block and its ancestry (a tag's target, a block named by id, what received history brings).
    Block(ObjectId),
}

/// What a clean judgement read.
pub(super) struct Clean {
    /// The RefStates and Blocks judged here: each, with everything behind it, is trusted.
    pub(super) fresh: Vec<ObjectId>,
    pub(super) checked_records: usize,
}

/// Judge the whole history behind `ref_state_id` (a branch's RefState). `Ok(Ok(count))` is the number of records judged, all trusted; `Ok(Err(finding))` is a
/// history the repository does not trust (nothing is written either way); `Err` is a read that failed, which is neither.
///
/// # Errors
/// Returns an error when an object behind the RefState cannot be read or decoded, or when the RefState is not a branch's.
pub fn ensure_history_trusted(
    layout: &RepositoryLayout,
    object_store: &impl ObjectReader,
    ref_state_id: ObjectId,
) -> Result<std::result::Result<usize, HistoryTrustFinding>> {
    Ok(judge(
        layout,
        object_store,
        Behind::Branch(ref_state_id),
        &mut |_| false,
        // Nothing is kept here, so no key; the set is still derived once for the whole judgement.
        &super::verifier::OneDerivation::derive(layout),
    )?
    .map(|clean| clean.checked_records))
}

/// Judge the history behind `behind`, stopping at what `known` says was judged clean before.
///
/// # Errors
/// As [`ensure_history_trusted`].
pub(super) fn judge(
    layout: &RepositoryLayout,
    object_store: &impl ObjectReader,
    behind: Behind,
    known: &mut dyn FnMut(ObjectId) -> bool,
    trust: &super::verifier::OneDerivation,
) -> Result<std::result::Result<Clean, HistoryTrustFinding>> {
    let (start, block_start) = match behind {
        Behind::Branch(ref_state) => (ref_state, None),
        Behind::Block(block) => (block, Some(block)),
    };
    if known(start) {
        return Ok(Ok(Clean {
            fresh: Vec::new(),
            checked_records: 0,
        }));
    }
    // F1: judged under the set the cache key was taken from, and no other.
    let mut verifier = PublicationTrustVerifier::judging_under(layout, trust);
    // `verify` checks the chain once, whether or not any signed object is ever judged.
    verifier.check_chain();

    // The RefState chain, newest first, and every target it names.
    let mut chain: Vec<(ObjectId, ObjectEnvelope)> = Vec::new();
    let mut roots: BTreeSet<ObjectId> = block_start.into_iter().collect();
    let mut ref_name: Option<String> = None;
    // The newest RefState's target: the tip block the mainline walk starts from.
    let mut tip: Option<ObjectId> = block_start;
    // The RefState ids seen so far: a repeat is a cycle, and ends the walk at its first recurrence (not after a bound's worth of envelopes in memory).
    let mut in_chain: BTreeSet<ObjectId> = BTreeSet::new();
    let mut next = block_start.is_none().then_some(start);
    while let Some(id) = next {
        if known(id) {
            break;
        }
        if !in_chain.insert(id) {
            return Err(PrikkError::Integrity(format!(
                "RefState chain behind {start} does not end: {id} repeats"
            )));
        }
        let envelope = object_store
            .read_typed(id, ObjectType::RefState)?
            .ok_or_else(|| PrikkError::Integrity(format!("missing RefState {id}")))?;
        let payload = RefStatePayload::decode_canonical(
            &envelope.canonical_payload,
            envelope.schema_version,
        )?;
        if payload.kind != RefKind::Branch {
            return Err(PrikkError::Integrity(format!(
                "RefState {id} is not a branch's, so its history is not judged here"
            )));
        }
        match &ref_name {
            None => ref_name = Some(payload.ref_name.clone()),
            Some(name) if *name != payload.ref_name => {
                return Err(PrikkError::Integrity(format!(
                    "RefState {id} names {}, not {name}",
                    payload.ref_name
                )));
            }
            Some(_) => {}
        }
        if tip.is_none() {
            tip = Some(payload.target_object_id);
        }
        roots.insert(payload.target_object_id);
        next = payload.previous_ref_state_id;
        chain.push((id, envelope));
    }
    for (_, envelope) in &chain {
        verifier.verify(envelope)?;
    }

    // Each RefUpdate of this ref's own log that publishes a RefState of the chain.
    if let Some(ref_name) = &ref_name {
        let replay = RefStore::new(layout.clone()).replay_log(ref_name)?;
        for record in &replay.records {
            let update = RefUpdatePayload::decode_canonical(&record.envelope.canonical_payload)?;
            if in_chain.contains(&update.new_ref_state_id) {
                verifier.verify(&record.envelope)?;
            }
        }
    }

    // Every Block any of those RefStates reached, **each read once**: one set across the roots. The order of judgement, and so of the findings,
    // is root by root, the Blocks that root adds in id order.
    let mut judged: BTreeMap<ObjectId, JudgedBlock> = BTreeMap::new();
    let mut walked: BTreeSet<ObjectId> = BTreeSet::new();
    for root in roots {
        let mut added = BTreeMap::new();
        walk_ancestors(
            object_store,
            root,
            |id| !known(id) && walked.insert(id),
            |id, envelope, payload| {
                added.insert(id, (envelope, payload));
            },
        )?;
        for (block_id, (envelope, payload)) in added {
            let trusted = verifier.verify(&envelope)?.is_some();
            judged.insert(
                block_id,
                JudgedBlock {
                    trusted,
                    parents: payload.parent_block_ids.clone(),
                    mainline: mainline_or_sole_parent(&payload),
                },
            );
        }
    }

    let checked_records = verifier.checked_records;
    let issue_count = verifier.issues.len();
    let issues = std::mem::take(&mut verifier.issues);
    match issues.into_iter().next() {
        None => Ok(Ok(Clean {
            fresh: chain
                .iter()
                .map(|(id, _)| *id)
                .chain(judged.keys().copied())
                .collect(),
            checked_records,
        })),
        Some(first) => {
            let newest_trusted_block =
                tip.and_then(|tip| newest_trusted_on_mainline(&judged, tip, known));
            // The key the first finding names, and what the set this judgement ran under says of it.
            let key_note = first
                .subject
                .as_ref()
                .and_then(|subject| {
                    subject
                        .findings
                        .iter()
                        .find_map(|finding| finding.key_id.clone())
                })
                .and_then(|key_id| {
                    verifier
                        .standings()
                        .map(|standings| standings.words_for_id(&key_id))
                });
            Ok(Err(HistoryTrustFinding {
                first,
                issue_count,
                checked_records,
                newest_trusted_block,
                has_a_trust_chain: layout.format().has_trust_chain(),
                key_note,
            }))
        }
    }
}

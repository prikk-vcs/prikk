//! **The one function that derives a repository's adopted set** (RFC 172 §3A): the root epoch (today's policy, read as written) plus the chain.
//!
//! Every reader of the trust set goes through [`derive_trust_set`] (`trust::load_maintainer_trust_policy` is its one public face); a test of the class
//! (`trust_chain::tests::no_reader_reads_the_policy_containers_except_through_the_derivation`) fails when another source file reads the policy or key containers
//! itself. **Once a chain exists the policy snapshot is never rewritten**, so a transition is one durable append and the snapshot is no second state to fall behind.
//!
//! **There is one input type ([`TrustInput`]) and one epoch-and-fold over it ([`derive_input`])**: the containers are read into it, and a trust-record file is turned
//! into it, so a rule the fold enforces holds for both by the same code (0.61.0 release prep, P0 item 2).
//!
//! **A repository with no chain reads exactly as 0.60.0 did**: with no record, this is the legacy read (the policy snapshot, then each id's key from the key
//! container) with the same errors. **What a key's state is at each record follows today's rules:** an id stays bound to the key it was
//! first adopted with, a removed id stays bound, re-adding it with its key works, and a different key under a bound id is refused (here: a chain that does it is
//! broken).
//!
//! **A chain is judged here, once:** `seq` is the record's place, each `previous_record_hash` is the hash before it (the first one's is the root epoch's), a
//! signature verifies against the key adopted at that point and its statement names the trust tip it was appended at, and an action is one this build applies. A
//! failure is a [`ChainDefect`]: [`ChainDefectKind::Broken`] (`PRIKK-TRUST-CHAIN-BROKEN`) or [`ChainDefectKind::Invalid`] (`PRIKK-TRUST-TRANSITION-INVALID`).

use std::collections::BTreeMap;

use prikk_crypto::ED25519_KEY_LEN;
use prikk_error::{PrikkError, Result};

use super::anchor::{self, replay_anchor, replay_held_anchor};
use super::container::{StoredTransition, damaged_chain_error, replay_transitions};
use super::witness::{
    ANCHOR_WORDS, WitnessRecord, check as check_witness, check_against, check_prefix,
    replay_witness_present, witness_for,
};
use super::{TransitionAction, TrustHash, TrustPoint, root_epoch_hash, signature_preimage};
use crate::foundation::layout::{RepositoryFormat, RepositoryLayout};
use crate::trust_index::{
    damaged_key_container_error, read_current_trust_policy_snapshot_with_tail, replay_trust_keys,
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
    /// The later `MovePointEarlier` records for this key (each with its `seq`): each a point the key's objects must be reached by as well. **The effective point is the
    /// intersection of the first and all of these, so a record can only shrink what counts**, whatever its writer checked.
    pub(crate) tighter: Vec<(u64, TrustPoint)>,
}

/// An AUTHOR key a `RetireAuthor` record retired (0.72.0): its id, the record's place, and the point whose work stays `sound`. **Not a maintainer key: the adopted set is untouched.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RetiredAuthor {
    pub(crate) key_id: String,
    /// The public key that is retired (64 hex digits): work verified against it reads `retired` under any id.
    pub(crate) public_key: String,
    /// The record that retired it.
    pub(crate) seq: u64,
    pub(crate) point: TrustPoint,
    pub(crate) reason: Option<String>,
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
    /// **A record kind this prikk does not know** (0.69.0 Series 1c): a newer prikk may have written it. `PRIKK-TRUST-CHAIN-NEWER`; **never called damage**, and the way out is to
    /// upgrade prikk, not to restore a copy (an older copy may hold a wider trust than the chain does).
    Newer,
}

/// What is wrong with the chain, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChainDefect {
    pub(crate) kind: ChainDefectKind,
    /// The record's `seq`, when the defect is about one record.
    pub(crate) seq: Option<u64>,
    pub(crate) detail: String,
    /// The one check that compares the chain with the policy: the first record does not link to the root epoch.
    against_epoch: bool,
}

impl ChainDefect {
    fn broken(seq: Option<u64>, detail: impl Into<String>) -> Self {
        Self {
            kind: ChainDefectKind::Broken,
            seq,
            detail: detail.into(),
            against_epoch: false,
        }
    }

    /// A record of the chain that does not read, at `offset`: damage, **unless the reason is an action kind this prikk has no reader for**, which is a newer prikk's record.
    fn unreadable_record(offset: usize, message: &str) -> Self {
        let kind = if message.contains(super::UNKNOWN_ACTION) {
            ChainDefectKind::Newer
        } else {
            ChainDefectKind::Broken
        };
        Self {
            kind,
            seq: None,
            detail: format!("a record at byte offset {offset} does not read: {message}"),
            against_epoch: false,
        }
    }

    fn invalid(seq: u64, detail: impl Into<String>) -> Self {
        Self {
            kind: ChainDefectKind::Invalid,
            seq: Some(seq),
            detail: detail.into(),
            against_epoch: false,
        }
    }

    /// The finding code.
    #[must_use]
    pub(crate) const fn code(&self) -> &'static str {
        match self.kind {
            ChainDefectKind::Broken => "PRIKK-TRUST-CHAIN-BROKEN",
            ChainDefectKind::Invalid => "PRIKK-TRUST-TRANSITION-INVALID",
            ChainDefectKind::Newer => "PRIKK-TRUST-CHAIN-NEWER",
        }
    }

    /// The sentence a refusal, `verify` and `doctor` carry: what is wrong, and the sound-copy sequence (nothing repairs a chain automatically: that would change what
    /// is trusted).
    #[must_use]
    pub(crate) fn sentence(&self) -> String {
        if self.kind == ChainDefectKind::Newer {
            return format!(
                "this repository's trust chain holds a record kind this prikk does not know ({}): it was written by a newer prikk; upgrade prikk before restoring or changing anything here (\
                 a copy from before that record, restored under this prikk's advice, would bring back whatever trust the record narrowed)",
                self.detail
            );
        }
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
    /// The AUTHOR keys the chain retired (0.72.0), in the order it did it. Empty in a repository of a format below 12.
    pub(crate) retired_authors: Vec<RetiredAuthor>,
    /// The chain's records, in order, each with the hash of its body.
    pub(crate) chain: Vec<StoredTransition>,
    /// The hash of the last record, or the root epoch's hash.
    pub(crate) trust_tip: TrustHash,
    /// The policy container's torn tail, if it has one.
    pub(crate) policy_tail: TailStatus,
    /// The chain container's torn tail, if it has one.
    pub(crate) chain_tail: TailStatus,
    /// The chain witness's torn tail, if it has one (`witness.rs`).
    pub(crate) witness_tail: TailStatus,
    /// The chain anchor's torn tail, if it has one (`anchor.rs`; format 10).
    pub(crate) anchor_tail: TailStatus,
    /// Every id ever bound to a key and the key it is bound to: the key container's entries (an id's first key first), then the ids the chain's adds bound. **An id stays
    /// bound to its first key, removed or retired or not**, so this is what a rule asks when it is about to adopt an id, with or without a chain.
    pub(crate) bindings: BTreeMap<String, [u8; ED25519_KEY_LEN]>,
    /// Whether the key container has a damaged entry (the repository's own; a file has none). The bindings above are then what could be read, **and a rule about to
    /// adopt an id must not take an id's absence from them as proof the id is unbound.**
    pub(crate) key_container_damaged: bool,
    /// Whether this repository's format admits a record that moves a retired key's point earlier (format 11; a trust-record file always does, and `trust import` judges the
    /// repository's format itself). A writer's words name `format upgrade --to 11` where it does not.
    pub(crate) admits_move_earlier: bool,
    /// Whether this repository's format admits a record that retires an AUTHOR key (format 12; a trust-record file always does). A writer's words name `format upgrade --to 12` where it does not.
    pub(crate) admits_author_retirement: bool,
}

/// **What the derivation reads**, held in memory: the policy snapshot, the key container's entries, and the chain. **There is one input type and one
/// epoch-and-fold over it ([`derive_input`]).** The containers are read into it ([`TrustInput::read`]), and a trust-record file is turned into it
/// ([`TrustInput::from_parts`]), so a rule the fold enforces is enforced for a repository and for a file the same way, by the same code.
#[derive(Debug, Clone)]
pub(crate) struct TrustInput {
    /// The current policy snapshot's adopted ids, in adoption order (`None`: no snapshot was ever written).
    pub(crate) snapshot: Option<Vec<String>>,
    /// The key container's entries, in its order: every id ever bound and its key.
    pub(crate) entries: Vec<(String, [u8; ED25519_KEY_LEN])>,
    /// The chain's records, in order, each with the hash of its body.
    pub(crate) chain: Vec<StoredTransition>,
    /// The policy container's torn tail (zero for a file: it holds none).
    pub(crate) policy_tail: TailStatus,
    /// The key container's torn tail (zero for a file). **Read with the entries above** (0.68.0 Series 3 W1): `trust export` judges it from this read, not from one of its own.
    pub(crate) keys_tail: TailStatus,
    /// The chain container's torn tail (zero for a file).
    pub(crate) chain_tail: TailStatus,
    /// The chain's witness (`witness.rs`): one record per chain append, outside the chain file. **The derivation holds the chain to it** (the chain reaches its length, the
    /// record there is the one it names, the chain is at most one ahead). A file's is the witness its chain implies.
    pub(crate) witness: Vec<WitnessRecord>,
    /// The witness's torn tail (zero for a file).
    pub(crate) witness_tail: TailStatus,
    /// The witness's first record that does not read, as the defect it is (reported after the chain's own).
    witness_unreadable: Option<ChainDefect>,
    /// **Format 10 only: the witness file is not there** (`init` and `format upgrade` make it; an absent one is a loss). Reported after the rules below, so that a chain that
    /// also lost more than the witness says the more specific thing.
    witness_missing: bool,
    /// **The chain's anchor** (`anchor.rs`), outside `trust/`: what the derivation holds the chain to a second time. Format 10, by the witness's rule; format 9 where a file is there
    /// (0.64.0), as a prefix. `None` otherwise and for a trust-record file (the anchor travels in no artifact).
    pub(crate) anchor: Option<AnchorInput>,
    /// Whether the key container has a damaged entry (the derivation fails closed on it only when the snapshot needs a key from it).
    pub(crate) key_container_damaged: bool,
    /// The chain container's first record that does not read, as the defect it is. It is reported by [`derive_input`] **after** the epoch is read, as it always was.
    unreadable: Option<ChainDefect>,
    /// Whether a record that moves a retired key's point earlier may be in the chain: format 11 and 12, or a file.
    pub(crate) admits_move_earlier: bool,
    /// Whether a record that retires an AUTHOR key may be in the chain: format 12, or a file.
    pub(crate) admits_author_retirement: bool,
}

/// What the derivation reads of the anchor.
#[derive(Debug, Clone)]
pub(crate) struct AnchorInput {
    /// The anchor's records, in order.
    pub(crate) records: Vec<WitnessRecord>,
    /// Whether the file is there: **an absent anchor at format 10 is a loss**, never an empty anchor.
    pub(crate) present: bool,
    /// The anchor's torn tail (none for a file).
    pub(crate) tail: TailStatus,
    /// The anchor's first record that does not read, as the defect it is.
    pub(crate) unreadable: Option<ChainDefect>,
    /// Format 10's rule (the chain at most one record ahead). False at 9, where nothing appends to the anchor and the chain may be any number ahead.
    pub(crate) level: bool,
}

/// **The chain's own files**: the chain, its witness and its anchor. Read apart from the policy and key containers, so that their damage
/// hides nothing here.
struct ChainFiles {
    chain: Vec<StoredTransition>,
    chain_tail: TailStatus,
    unreadable: Option<ChainDefect>,
    witness: Vec<WitnessRecord>,
    witness_tail: TailStatus,
    witness_unreadable: Option<ChainDefect>,
    witness_missing: bool,
    anchor: Option<AnchorInput>,
}

impl ChainFiles {
    fn read(layout: &RepositoryLayout) -> Result<Self> {
        // (`replay_transitions` reads nothing in a format-6, 7 or 8 repository: only format 9 has a chain.)
        let replay = replay_transitions(layout)?;
        #[cfg(feature = "test-support")]
        crate::foundation::test_hooks::pause_for_test("PRIKK_TEST_PAUSE_AFTER_CHAIN_READ");
        let (witness, witness_present) = replay_witness_present(layout)?;
        // Format 10 has an anchor, present or lost. A format-9 repository may hold one (a stopped upgrade, a marker written back to 9): where it does, it is held (0.64.0). Its tail is
        // not reported there: nothing at 9 appends to it, and a torn tail holds no whole record.
        let level = layout.format().has_trust_anchor();
        let read = if level {
            let read = replay_anchor(layout)?;
            Some((read.replay, read.present))
        } else if layout.format() == RepositoryFormat::V9 {
            replay_held_anchor(layout)?.map(|replay| (replay, true))
        } else {
            None
        };
        let anchor = read.map(|(replay, present)| {
            let unreadable = replay.first_failure().map(|(offset, message)| {
                ChainDefect::broken(
                    None,
                    format!(
                        "a record of the chain's anchor at byte offset {offset} does not read: {message}"
                    ),
                )
            });
            let tail = if level {
                TailStatus {
                    trailing_partial_bytes: replay.trailing_partial_bytes,
                    tail_offset: replay.tail_offset,
                }
            } else {
                TailStatus::default()
            };
            AnchorInput {
                tail,
                records: replay.items,
                present,
                unreadable,
                level,
            }
        });
        let unreadable = replay
            .first_failure()
            .map(|(offset, message)| ChainDefect::unreadable_record(offset, message));
        let witness_unreadable = witness.first_failure().map(|(offset, message)| {
            ChainDefect::broken(
                None,
                format!(
                    "a record of the chain's witness at byte offset {offset} does not read: {message}"
                ),
            )
        });
        Ok(Self {
            chain_tail: TailStatus {
                trailing_partial_bytes: replay.trailing_partial_bytes,
                tail_offset: replay.tail_offset,
            },
            chain: replay.items,
            unreadable,
            witness_tail: TailStatus {
                trailing_partial_bytes: witness.trailing_partial_bytes,
                tail_offset: witness.tail_offset,
            },
            witness: witness.items,
            witness_unreadable,
            witness_missing: !witness_present,
            anchor,
        })
    }

    /// **What is wrong with the chain, as far as its own files say**: a record that does not read, records that do not follow one another, a
    /// chain its witness or its anchor does not agree with. Not judged here, because they need the root epoch: the first record's link to it,
    /// the records' signatures, and whether each action can apply.
    fn own_defect(self) -> Option<ChainDefect> {
        if let Some(defect) = self.unreadable {
            return Some(defect);
        }
        let mut previous = None;
        for (index, stored) in self.chain.iter().enumerate() {
            if let Some(defect) = link_defect(index, stored, previous) {
                return Some(defect);
            }
            previous = Some(stored.hash);
        }
        held_defect(
            &self.chain,
            self.witness_unreadable,
            &self.witness,
            self.anchor,
            self.witness_missing,
        )
    }
}

/// The record at `index` is not the next one: its `seq`, or its link to `previous` (the record before it, or the root epoch for the first;
/// `None` where there is nothing to hold it to).
fn link_defect(
    index: usize,
    stored: &StoredTransition,
    previous: Option<TrustHash>,
) -> Option<ChainDefect> {
    let record = &stored.record;
    let expected_seq = u64::try_from(index + 1).unwrap_or(u64::MAX);
    if record.seq != expected_seq {
        return Some(ChainDefect::broken(
            Some(record.seq),
            format!(
                "it is record {expected_seq} of the chain but says it is {}",
                record.seq
            ),
        ));
    }
    if previous.is_some_and(|previous| record.previous_record_hash != previous) {
        let mut defect = ChainDefect::broken(
            Some(record.seq),
            if index == 0 {
                "its previous hash is not the hash of the root epoch (the policy as it stood when the chain began)"
            } else {
                "its previous hash is not the hash of the record before it"
            },
        );
        defect.against_epoch = index == 0;
        return Some(defect);
    }
    None
}

/// What the witness and the anchor hold against `chain`.
fn held_defect(
    chain: &[StoredTransition],
    witness_unreadable: Option<ChainDefect>,
    witness: &[WitnessRecord],
    anchor: Option<AnchorInput>,
    witness_missing: bool,
) -> Option<ChainDefect> {
    // **The witness** (0.61.0 release prep P6): outside the chain file, it is what makes a chain that was lost or cut not silent **while the witness survives** (the pair lost together is silent at format 9, and is held by the anchor check below at format 10). A chain with no record and a witness is a lost
    // chain; a chain shorter than its witness, or one whose record at the witness's length is another, was cut; one more than a record ahead lost its witness.
    if let Some(defect) = witness_unreadable {
        return Some(defect);
    }
    if let Err(detail) = check_witness(chain, witness) {
        return Some(ChainDefect::broken(None, detail));
    }
    // **The anchor** (0.63.0 Series 2, RFC 172 §11; format 10): outside `trust/`, so that what takes the chain and its witness together does not take it. The same rule, with the
    // file named. A chain and a witness that agree with each other and are shorter than the anchor were lost or cut together; an absent anchor was deleted.
    if let Some(anchor) = anchor {
        if !anchor.present {
            return Some(ChainDefect::broken(None, anchor::absent_detail()));
        }
        if let Some(defect) = anchor.unreadable {
            return Some(defect);
        }
        let held = if anchor.level {
            check_against
        } else {
            check_prefix
        };
        if let Err(detail) = held(chain, &anchor.records, &ANCHOR_WORDS) {
            return Some(ChainDefect::broken(None, detail));
        }
    }
    // Last, so that a loss the rules above name more exactly is named by them: **a witness that is not there at format 10.**
    witness_missing.then(|| ChainDefect::broken(None, super::witness::absent_detail()))
}

impl TrustInput {
    /// Read the three containers, **in the order the writers append them, backwards: the policy, then the chain, then the keys** (0.68.0 Series 3b).
    ///
    /// Every writer appends the key container first, then the policy snapshot, then the chain records (`adopt_maintainer` and `adopt_unchecked_for_test_support` in `trust.rs`,
    /// `import_trust_record` in `trust_retirement/transfer.rs`). So what this reads is, at worst, **keys newer than its policy**: a key that is bound and not adopted, which
    /// is also what a crash between two appends leaves, and a state the derivation judges as it is. It never reads a policy that names a key the keys do not hold. **`trust
    /// export`'s one read relies on this** (`derive_with_input`, with no comparison of two reads); `test_gates/trust_chain_members_gate.rs` holds the order at both ends
    /// (a text scan of the order of the calls), so a writer that appended the policy first, or a reader that read the keys first, fails there.
    ///
    /// # Errors
    /// The policy or key container's own errors, exactly as the legacy read gave them (a damaged key container when the snapshot names an id).
    pub(crate) fn read(layout: &RepositoryLayout) -> Result<Self> {
        let (snapshot, policy_trailing, policy_offset) =
            read_current_trust_policy_snapshot_with_tail(layout)?;
        let files = ChainFiles::read(layout)?;
        let keys = replay_trust_keys(layout)?;
        let keys_damaged = keys.has_item_failure();
        let (keys_trailing, keys_offset) = (keys.trailing_partial_bytes, keys.tail_offset);
        // A damaged key container fails closed when the snapshot needs a key from it (it always did, one lookup per id); with no id to look up it was never asked.
        if keys_damaged && snapshot.as_ref().is_some_and(|ids| !ids.is_empty()) {
            return Err(damaged_key_container_error());
        }
        Ok(Self {
            snapshot,
            entries: keys
                .entries
                .into_iter()
                .map(|entry| (entry.key_id, entry.public_key))
                .collect(),
            chain: files.chain,
            key_container_damaged: keys_damaged,
            policy_tail: TailStatus {
                trailing_partial_bytes: policy_trailing,
                tail_offset: policy_offset,
            },
            keys_tail: TailStatus {
                trailing_partial_bytes: keys_trailing,
                tail_offset: keys_offset,
            },
            chain_tail: files.chain_tail,
            witness: files.witness,
            witness_tail: files.witness_tail,
            witness_unreadable: files.witness_unreadable,
            witness_missing: files.witness_missing,
            anchor: files.anchor,
            unreadable: files.unreadable,
            admits_move_earlier: layout.format().admits_move_earlier(),
            admits_author_retirement: layout.format().admits_author_retirement(),
        })
    }

    /// A record held in memory (a trust-record file's): no torn tail, every record readable.
    #[must_use]
    pub(crate) fn from_parts(
        snapshot: Option<Vec<String>>,
        entries: Vec<(String, [u8; ED25519_KEY_LEN])>,
        chain: Vec<StoredTransition>,
    ) -> Self {
        // A file holds no witness of its own: the witness its chain implies is what a writer would have left, so the one derivation judges the file's chain by the same rule.
        let witness = witness_for(&chain);
        Self {
            snapshot,
            entries,
            chain,
            key_container_damaged: false,
            policy_tail: TailStatus::default(),
            keys_tail: TailStatus::default(),
            chain_tail: TailStatus::default(),
            witness,
            witness_tail: TailStatus::default(),
            witness_unreadable: None,
            witness_missing: false,
            anchor: None,
            unreadable: None,
            admits_move_earlier: true,
            admits_author_retirement: true,
        }
    }
}

/// **The one derivation**, over an input: the root epoch from the snapshot and the entries, then the chain folded. Reports a defective chain as a value (`verify` and
/// `doctor` classify it; every other reader goes through [`derive_trust_set`], which fails closed). The outer `Err` is a trusted id the entries do not bind.
///
/// # Errors
/// A trusted id the entries do not bind (`trusted maintainer key <id> is missing or unreadable`, as the container read gave it).
pub(crate) fn derive_input(
    input: TrustInput,
) -> Result<std::result::Result<DerivedTrust, ChainDefect>> {
    let TrustInput {
        snapshot,
        entries,
        chain,
        policy_tail,
        // The key container's tail is for `trust export`, which reads it from the input; the set itself does not carry it.
        keys_tail: _,
        chain_tail,
        witness,
        witness_tail,
        witness_unreadable,
        witness_missing,
        anchor,
        key_container_damaged,
        unreadable,
        admits_move_earlier,
        admits_author_retirement,
    } = input;
    let anchor_tail = anchor
        .as_ref()
        .map_or_else(TailStatus::default, |held| held.tail);
    let configured_by_policy = snapshot.is_some();
    let mut epoch: Vec<KeyBinding> = Vec::new();
    for key_id in snapshot.unwrap_or_default() {
        // The last entry for an id is the one the container's lookup always gave.
        let (_, public_key) = entries
            .iter()
            .rev()
            .find(|(id, _)| *id == key_id)
            .ok_or_else(|| {
                PrikkError::Integrity(format!(
                    "trusted maintainer key {key_id} is missing or unreadable"
                ))
            })?;
        epoch.push(KeyBinding {
            key_id,
            public_key: *public_key,
        });
    }
    let epoch_pairs: Vec<(String, [u8; ED25519_KEY_LEN])> = epoch
        .iter()
        .map(|key| (key.key_id.clone(), key.public_key))
        .collect();
    let epoch_hash = root_epoch_hash(&epoch_pairs)?;
    if let Some(defect) = unreadable {
        return Ok(Err(defect));
    }
    let mut derived = DerivedTrust {
        configured: configured_by_policy || !chain.is_empty(),
        adopted: epoch,
        epoch_hash,
        trust_tip: epoch_hash,
        retired: Vec::new(),
        retired_authors: Vec::new(),
        chain: Vec::new(),
        policy_tail,
        chain_tail,
        witness_tail,
        anchor_tail,
        bindings: BTreeMap::new(),
        key_container_damaged,
        admits_move_earlier,
        admits_author_retirement,
    };
    for (id, key) in entries {
        derived.bindings.entry(id).or_insert(key);
    }
    if !chain.is_empty() {
        if let Err(defect) = fold_chain(&mut derived, chain) {
            return Ok(Err(defect));
        }
    }
    if let Some(defect) = held_defect(
        &derived.chain,
        witness_unreadable,
        &witness,
        anchor,
        witness_missing,
    ) {
        return Ok(Err(defect));
    }
    Ok(Ok(derived))
}

/// Derive the set of the repository at `layout`, **reporting a defective chain as a value** (see [`derive_input`]).
///
/// # Errors
/// The policy or key container's own errors, exactly as the legacy read gave them.
pub(crate) fn derive_detailed(
    layout: &RepositoryLayout,
) -> Result<std::result::Result<DerivedTrust, ChainDefect>> {
    agreed(|| derive_input(TrustInput::read(layout)?))
}

/// **The derivation and the one read it came from** (0.68.0 Series 3 W1): [`derive_trust_set`], with the [`TrustInput`] it derived from. `trust export` builds its file from
/// the input and the tip from the derivation, so the two are of one read of the containers, and a trust change that lands beside the export cannot make them disagree. Fails
/// closed on a chain defect, as [`derive_trust_set`] does.
///
/// # Errors
/// The container errors of [`derive_detailed`]; a chain defect as [`PrikkError::Integrity`].
pub(crate) fn derive_with_input(layout: &RepositoryLayout) -> Result<(TrustInput, DerivedTrust)> {
    let read = agreed(|| {
        let input = TrustInput::read(layout)?;
        Ok(derive_input(input.clone())?.map(|derived| (input, derived)))
    })?;
    #[cfg(feature = "test-support")]
    crate::foundation::test_hooks::pause_for_test("PRIKK_TEST_PAUSE_AFTER_TRUST_SET_DERIVED");
    read.map_err(|defect| PrikkError::Integrity(defect.sentence()))
}

/// **Damage is what two reads agree on** (0.67.0 N1; the external architect's reply 083 §2). A reader takes no lock, and a trust change appends to
/// the chain, then its witness, then its anchor: a reader that read the chain before the change and the witness or anchor after it finds them a
/// record ahead, which is the shape of a chain file that was cut. So **a chain defect is reported only when two reads in a row give the same
/// defect, with at most three reads**; where the reads agree on no defect, the answer is the last read's.
/// - It applies to every defect: there is no list of transient shapes to keep right.
/// - It cannot hide damage: a defect that is there is there at every read, and is reported, in the same words, one read later.
/// - Nothing is locked and nothing is repaired.
fn agreed<T>(
    mut read: impl FnMut() -> Result<std::result::Result<T, ChainDefect>>,
) -> Result<std::result::Result<T, ChainDefect>> {
    let mut previous: Option<ChainDefect> = None;
    for attempt in 1..=3 {
        match read()? {
            Ok(value) => return Ok(Ok(value)),
            Err(defect) if attempt == 3 || previous.as_ref() == Some(&defect) => {
                return Ok(Err(defect));
            }
            Err(defect) => previous = Some(defect),
        }
    }
    unreachable!("the third read returns")
}

fn fold_chain(
    derived: &mut DerivedTrust,
    chain: Vec<StoredTransition>,
) -> std::result::Result<(), ChainDefect> {
    let mut previous = derived.epoch_hash;
    for (index, stored) in chain.iter().enumerate() {
        if let Some(defect) = link_defect(index, stored, Some(previous)) {
            return Err(defect);
        }
        let record = &stored.record;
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
        if record.signing.is_some()
            && matches!(record.action, TransitionAction::RetireAuthor { .. })
        {
            return Err(ChainDefect::invalid(
                record.seq,
                "it retires an AUTHOR key and carries a signature: a signature covers a change to the adopted MAINTAINER keys, and an author retirement is never one",
            ));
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
                tighter: Vec::new(),
            });
        }
        TransitionAction::MovePointEarlier { key_id, point } => {
            if !derived.admits_move_earlier {
                return Err(ChainDefect::broken(
                    Some(seq),
                    format!(
                        "it moves {key_id}'s point earlier, which only a format-11 repository's chain may hold (if the chain is sound and the marker is the damaged part, because it reads 9 or 10: move `.prikk/FORMAT` aside, do not delete it, and run `prikk format upgrade`, which verifies the repository and restores 11; where it refuses, the chain is what is damaged: put the file back)"
                    ),
                ));
            }
            if derived.adopted.iter().any(|key| &key.key_id == key_id) {
                return Err(ChainDefect::broken(
                    Some(seq),
                    format!(
                        "it moves {key_id}'s point earlier, but {key_id} is adopted at that point, not retired"
                    ),
                ));
            }
            let Some(gone) = derived.retired.iter_mut().find(|key| &key.key_id == key_id) else {
                return Err(ChainDefect::broken(
                    Some(seq),
                    format!(
                        "it moves {key_id}'s point earlier, but {key_id} is not retired at that point"
                    ),
                ));
            };
            gone.tighter.push((seq, point.clone()));
        }
        TransitionAction::RetireAuthor {
            key_id,
            public_key,
            point,
            reason,
        } => {
            if !derived.admits_author_retirement {
                return Err(ChainDefect::broken(
                    Some(seq),
                    format!(
                        "it retires the AUTHOR key {key_id}, which only a format-12 repository's chain may hold (if the chain is sound and the marker is the damaged part, because it reads 9, 10 or 11: move `.prikk/FORMAT` aside, do not delete it, and run `prikk format upgrade --to 12`, which verifies the repository and restores 12; where it refuses, the chain is what is damaged: put the file back)"
                    ),
                ));
            }
            if let Some(earlier) = derived
                .retired_authors
                .iter()
                .find(|gone| &gone.key_id == key_id)
            {
                return Err(ChainDefect::broken(
                    Some(seq),
                    format!(
                        "it retires the AUTHOR key {key_id} again, but transition {} retired it already: there is no second retirement and no un-retire",
                        earlier.seq
                    ),
                ));
            }
            derived.retired_authors.push(RetiredAuthor {
                key_id: key_id.clone(),
                public_key: prikk_hash::to_hex(public_key),
                seq,
                point: point.clone(),
                reason: reason.clone(),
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
                tighter: Vec::new(),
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
    match derived.bindings.get(key_id) {
        Some(bound) if bound != public_key => Err(ChainDefect::broken(
            Some(seq),
            format!("it adopts {key_id} with a key other than the one {key_id} is bound to"),
        )),
        Some(_) => Ok(()),
        None => {
            derived.bindings.insert(key_id.to_string(), *public_key);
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

/// **The one derivation function.** Fails closed: a defective chain is an error naming the sound-copy sequence, so no reader acts on a set it cannot trust.
///
/// # Errors
/// The container errors of [`derive_detailed`]; a chain defect as [`PrikkError::Integrity`].
pub(crate) fn derive_trust_set(layout: &RepositoryLayout) -> Result<DerivedTrust> {
    match derive_detailed(layout)? {
        Ok(derived) => {
            #[cfg(feature = "test-support")]
            crate::foundation::test_hooks::pause_for_test(
                "PRIKK_TEST_PAUSE_AFTER_TRUST_SET_DERIVED",
            );
            Ok(derived)
        }
        Err(defect) => Err(PrikkError::Integrity(defect.sentence())),
    }
}

/// 0.66.0 (owner ruling Q3): **a command that queues a patch for a seal refuses on a damaged trust chain**, in the words `seal` refuses in.
/// The chain only: nothing here judges history; a repository with no adopted key, or with a damaged policy or key container, still queues.
/// **Their damage hides nothing of the chain's:** where the set cannot be derived, the chain's own files are judged
/// ([`ChainFiles::own_defect`]).
///
/// # Errors
/// A chain defect as [`PrikkError::Integrity`]; a trust file that cannot be read at all.
pub(crate) fn ensure_trust_chain_sound(layout: &RepositoryLayout) -> Result<()> {
    let refused = |defect: ChainDefect| Err(PrikkError::Integrity(defect.sentence()));
    // `Ok(true)`: the set derives. `Ok(false)`: the set cannot be derived for the policy's or the key container's own damage, which is not this
    // gate's: the chain's own files are judged instead. Each is read under N1's rule ([`agreed`]).
    let derived = agreed(|| {
        // An integrity error of the whole derivation is the policy's or the key container's own, which is not this gate's.
        match TrustInput::read(layout) {
            Ok(input) => {
                let policy_whole =
                    input.snapshot.is_some() && input.policy_tail.trailing_partial_bytes == 0;
                match derive_input(input) {
                    Ok(Ok(_)) => Ok(Ok(true)),
                    // A policy that is cut or gone no longer hashes to the epoch the chain began at: that is the policy's damage, not the chain's.
                    Ok(Err(defect)) if defect.against_epoch && !policy_whole => Ok(Ok(false)),
                    Ok(Err(defect)) => Ok(Err(defect)),
                    Err(PrikkError::Integrity(_)) => Ok(Ok(false)),
                    Err(error) => Err(error),
                }
            }
            Err(PrikkError::Integrity(_)) => Ok(Ok(false)),
            Err(error) => Err(error),
        }
    })?;
    match derived {
        Ok(true) => Ok(()),
        Err(defect) => refused(defect),
        Ok(false) => agreed(|| Ok(ChainFiles::read(layout)?.own_defect().map_or(Ok(()), Err)))?
            .map_or_else(refused, Ok),
    }
}

#[cfg(test)]
#[path = "derive/tests.rs"]
mod tests;

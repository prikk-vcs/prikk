//! A key a `Retire` or a `Rotate` took out of the adopted set, as the trust policy carries it (RFC 172 §3C; 0.61.0 Series 3 part 2).
//!
//! **A retired key is not adopted** (nothing it signs after its point counts, and `seal` refuses it), **and it is not forgotten**: an object it signed counts
//! **if and only if the retirement's point reaches the object** ([`crate::trust_chain::point_reach`]). The walk that decides it is made **once per point per
//! policy**, the first time an object signed by that key is judged, and kept (`OnceLock`) for the whole run: a repository that retires a key and never checks an
//! object it signed pays nothing.

use std::sync::{Arc, OnceLock};

use prikk_crypto::ED25519_KEY_LEN;
use prikk_object::{ObjectEnvelope, SignerRole};

use super::{AdoptedMaintainerKey, MaintainerTrustPolicy, PublicationTrustIssue};
use crate::foundation::layout::RepositoryLayout;
use crate::object_store::ObjectReader;
use crate::trust_chain::TrustPoint;
use crate::trust_chain::derive::DerivedTrust;
use crate::trust_chain::derive::RetiredKey;
use crate::trust_chain::point_reach::{IdChecked, PointReach};

type Walk = std::result::Result<PointReach, String>;

/// One retirement (or the retiring half of a rotation).
#[derive(Debug, Clone)]
pub struct RetiredAdoption {
    /// The retired key id.
    pub key_id: String,
    /// Its public key (an id stays bound to it).
    pub public_key: [u8; ED25519_KEY_LEN],
    /// The chain record that retired it.
    pub seq: u64,
    pub(crate) point: TrustPoint,
    /// The id a rotation handed this key's place to, when it was one.
    pub(crate) rotated_to: Option<String>,
    layout: RepositoryLayout,
    walk: Arc<OnceLock<Walk>>,
    /// The later points (each with its record's `seq`), each with its own walk. **An object counts only when every point reaches it** (0.69.0): a record that moves a point
    /// earlier can only shrink what counts.
    pub(crate) tighter: Vec<(u64, TrustPoint, Arc<OnceLock<Walk>>)>,
}

impl PartialEq for RetiredAdoption {
    fn eq(&self, other: &Self) -> bool {
        self.key_id == other.key_id
            && self.public_key == other.public_key
            && self.seq == other.seq
            && self.point == other.point
            && self.tighter.len() == other.tighter.len()
    }
}

impl Eq for RetiredAdoption {}

impl RetiredAdoption {
    /// A retirement **not yet recorded**: what `retire --plan-only` judges a policy with (`seq` `0`: it has no record).
    pub(crate) fn proposed(
        layout: &RepositoryLayout,
        key_id: &str,
        public_key: [u8; ED25519_KEY_LEN],
        point: TrustPoint,
    ) -> Self {
        Self {
            key_id: key_id.to_string(),
            public_key,
            seq: 0,
            point,
            rotated_to: None,
            layout: layout.clone(),
            walk: Arc::new(OnceLock::new()),
            tighter: Vec::new(),
        }
    }

    /// This retirement with one more point (what the plan of a move of a retired key's point judges).
    pub(crate) fn tightened(&self, point: TrustPoint) -> Self {
        let mut next = self.clone();
        next.tighter.push((0, point, Arc::new(OnceLock::new())));
        next
    }

    pub(crate) fn new(layout: &RepositoryLayout, key: &RetiredKey) -> Self {
        Self {
            key_id: key.key_id.clone(),
            public_key: key.public_key,
            seq: key.seq,
            point: key.point.clone(),
            rotated_to: key.rotated_to.clone(),
            layout: layout.clone(),
            walk: Arc::new(OnceLock::new()),
            tighter: key
                .tighter
                .iter()
                .map(|(seq, point)| (*seq, point.clone(), Arc::new(OnceLock::new())))
                .collect(),
        }
    }

    fn walk(&self) -> &Walk {
        self.walk.get_or_init(|| {
            PointReach::compute(&self.layout, &self.point).map_err(|err| err.to_string())
        })
    }

    /// **Make the walks of this retirement's points over `reader` now**, unless a walk was already made (0.70.0 Series 4b-fix). A judgement of objects a delivery carries,
    /// before they are stored, walks the point over the delivery and the repository together: a walk over the repository alone ends at every block the delivery has
    /// not stored yet, and reaches only the point's own tips. Each object `reader` serves is checked against its id ([`IdChecked`]).
    fn walk_over(&self, reader: &dyn ObjectReader) {
        let checked = IdChecked(reader);
        let walk_of = |point: &TrustPoint| {
            PointReach::compute_over(&checked, point).map_err(|err| err.to_string())
        };
        self.walk.get_or_init(|| walk_of(&self.point));
        for (_, point, walk) in &self.tighter {
            walk.get_or_init(|| walk_of(point));
        }
    }

    /// Whether the point reaches `envelope`, so that this key's signature on it still counts. **A walk that failed reaches nothing** (fail closed); the failure is
    /// [`Self::walk_error`].
    pub(crate) fn reaches(&self, envelope: &ObjectEnvelope) -> bool {
        self.walk()
            .as_ref()
            .is_ok_and(|reach| reach.reaches(envelope))
            && self.tighter.iter().all(|(_, point, walk)| {
                walk.get_or_init(|| {
                    PointReach::compute(&self.layout, point).map_err(|err| err.to_string())
                })
                .as_ref()
                .is_ok_and(|reach| reach.reaches(envelope))
            })
    }

    /// Why the walk of the point failed, when it did.
    pub(crate) fn walk_error(&self) -> Option<&str> {
        self.walk().as_ref().err().map(String::as_str)
    }

    /// The point in words, for a finding: the transition and the refs it lists, each with the block it holds.
    pub(crate) fn describe_point(&self) -> String {
        let refs_of = |point: &TrustPoint| {
            let refs: Vec<String> = point
                .refs
                .iter()
                .map(|entry| format!("{}={}", entry.ref_name, entry.tip_block.to_hex()))
                .collect();
            if refs.is_empty() {
                "a point that lists no ref".to_string()
            } else {
                refs.join(", ")
            }
        };
        // 0.69.0 Series 1c: **the point that counts is the last one a record moved it to**, and the finding names it and the transition that moved it (and the transition that
        // retired the key), so a person who sees a block stopped knows which record to look at.
        match self.tighter.last() {
            Some((moved_by, point, _)) => format!(
                "transition {} and moved earlier by transition {moved_by} to {}",
                self.seq,
                refs_of(point)
            ),
            None => format!("transition {} at {}", self.seq, refs_of(&self.point)),
        }
    }
}

/// The code of a MAINTAINER signature that does not verify against the key it names (an adopted key's or a retired one's): the one finding whose way out is no trust command.
pub(crate) const INVALID_SIGNATURE_CODE: &str = "PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE";

impl MaintainerTrustPolicy {
    /// **Before judging an object a delivery carries, with `reader` serving the delivery and the repository** (0.70.0 Series 4b-fix): make the walk of the point of each retired
    /// key that signed `envelope`, over `reader`. **Lazy as the walk is**: an object no retired key signed makes none, and a policy that retired nothing does nothing.
    /// A walk already made (by an earlier judgement of this policy) stays.
    pub(crate) fn walk_retired_over(&self, envelope: &ObjectEnvelope, reader: &dyn ObjectReader) {
        if self.retired.is_empty() {
            return;
        }
        for signature in envelope
            .signatures
            .iter()
            .filter(|signature| signature.signer_role == SignerRole::Maintainer)
        {
            if self.find(&signature.key_id).is_none() {
                if let Some(retired) = self.retired_find(&signature.key_id) {
                    retired.walk_over(reader);
                }
            }
        }
    }

    /// The walks of every retired key's points over `reader`, for a judgement of a whole history (the history gate), which meets what each retired key signed.
    pub(crate) fn walk_every_retired_over(&self, reader: &dyn ObjectReader) {
        for retired in &self.retired {
            retired.walk_over(reader);
        }
    }

    pub(crate) fn retired_find(&self, key_id: &str) -> Option<&RetiredAdoption> {
        self.retired.iter().find(|key| key.key_id == key_id)
    }

    /// **The word a finding uses for the key whose signature does not verify** (0.70.0 Series 4b-fix2): `retired` for a key this policy retired, `adopted` for every other key it
    /// counts. **One function for every message that names the kind**, so a retired key is never called adopted (a signature under a retired key's id fails the same check as one
    /// under an adopted key's, and the repository's reader was told *adopted key* for both). A key the policy does not know says `adopted`: the callers name a key the check
    /// found in the policy, so that case is not reached.
    pub(crate) fn key_kind(&self, key_id: &str) -> &'static str {
        if self.find(key_id).is_none() && self.retired_find(key_id).is_some() {
            "retired"
        } else {
            "adopted"
        }
    }

    /// [`Self::key_kind`] of the key the first `invalid` finding of `issue` names, with its article (`an adopted`, `a retired`), for a sentence that does not name the key.
    pub(crate) fn invalid_key_kind_with_article(
        &self,
        issue: &PublicationTrustIssue,
    ) -> &'static str {
        let key_id = issue.subject.as_ref().and_then(|subject| {
            subject
                .findings
                .iter()
                .find(|finding| finding.outcome == "invalid")
                .and_then(|finding| finding.key_id.as_deref())
        });
        match key_id.map(|key_id| self.key_kind(key_id)) {
            Some("retired") => "a retired",
            _ => "an adopted",
        }
    }

    /// The public key whose signature **counts on `envelope`**: an adopted key's, or a retired key's when its point reaches the object (RFC 172 §3C). `None`:
    /// no key of this id counts here (it is not adopted, or retired and the object is past its point).
    pub(crate) fn counting_key(
        &self,
        envelope: &ObjectEnvelope,
        key_id: &str,
    ) -> Option<[u8; ED25519_KEY_LEN]> {
        if let Some(key) = self.find(key_id) {
            return Some(key.public_key);
        }
        self.retired_find(key_id)
            .filter(|retired| retired.reaches(envelope))
            .map(|retired| retired.public_key)
    }
}

/// The policy a derived trust set gives: the adopted keys and the retired ones.
pub(super) fn policy_of(layout: &RepositoryLayout, derived: DerivedTrust) -> MaintainerTrustPolicy {
    MaintainerTrustPolicy {
        retired: derived
            .retired
            .iter()
            .map(|key| RetiredAdoption::new(layout, key))
            .collect(),
        keys: derived
            .adopted
            .into_iter()
            .map(|key| AdoptedMaintainerKey {
                key_id: key.key_id,
                public_key: key.public_key,
            })
            .collect(),
    }
}

/// **The way on after a retirement's point (or a move of it), in place** (RFC 172 §3C; 0.69.0 Series 1c): a ref whose history passes through an object a retired key signed
/// after the point does not verify, and nothing re-signs history. The way on is **a new branch from the point, here**, with the old refs closed and what came after the point
/// reviewed and committed again only where it is trusted. **No sentence advises copying the old tip's files** (`extract` of the old tip would bring the stopped work, a thief's
/// included, into the new branch unread). Every command in it is run end to end, to `verify` 0, by `trust_and_keys/s3p4_the_way_out_after_an_earlier_point.rs` (with the thief's change held absent from the new branch) and `s1c_c_the_words_and_the_plan.rs`.
pub(crate) const WAY_ON_IN_PLACE: &str = "(1) here, under an adopted key, `prikk branch create heads/<new> --from <point block>` (the block the point names: the findings name it as `<ref>=<block>`, and `prikk trust maintainer list --format json` holds the point, as `tip_block` under `point` of the key's `retire` or `move-earlier` entry in `chain`); \
     (2) `prikk branch close <ref>` for each ref that holds the stopped work (`prikk verify` names them, and so does `prikk trust maintainer retire --key-id <id> --at <ref>=<block> --plan-only`); \
     (3) `prikk diff --from <point block> --to <old tip>` shows what came after the point: commit on the new branch only what you trust";

/// The code of a finding about an object signed by a retired key that the retirement's point does not reach (RFC 172 §3C).
pub(crate) const SIGNED_AFTER_RETIREMENT_CODE: &str = "PRIKK-TRUST-SIGNED-AFTER-RETIREMENT";

impl MaintainerTrustPolicy {
    /// **A signature by a retired key on an object the point does not reach is a signature by a key not adopted for that object** (the verdict says so:
    /// `PRIKK-TRUST-PUBLICATION-UNTRUSTED`, `unverifiable`). **For an object a local ref reaches, `verify` says it more exactly**: the same subject, with the key,
    /// the point and the object named, and the way on in place. `None` when `issue` is not that case.
    pub(crate) fn after_retirement(
        &self,
        issue: &PublicationTrustIssue,
    ) -> Option<PublicationTrustIssue> {
        if issue.code != "PRIKK-TRUST-PUBLICATION-UNTRUSTED" {
            return None;
        }
        let subject = issue.subject.as_ref()?;
        let retired = subject
            .findings
            .iter()
            .find_map(|finding| self.retired_find(finding.key_id.as_deref()?))?;
        let walked = retired.walk_error().map_or_else(String::new, |why| {
            format!(" (the point could not be walked: {why})")
        });
        Some(PublicationTrustIssue::about(
            SIGNED_AFTER_RETIREMENT_CODE,
            format!(
                "{} {} is signed by {}, which {} retired at {}, and the point does not reach it, so the signature does not count{walked}; nothing re-signs history, \
                 and the way on is in place: {WAY_ON_IN_PLACE}",
                subject.object_type,
                subject.object_id,
                retired.key_id,
                if retired.rotated_to.is_some() {
                    "was rotated away and"
                } else {
                    "was"
                },
                retired.describe_point()
            ),
            subject.clone(),
        ))
    }
}

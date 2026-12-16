//! A key a `Retire` or a `Rotate` took out of the adopted set, as the trust policy carries it (RFC 172 §3C; 0.61.0 Series 3 part 2).
//!
//! **A retired key is not adopted** (nothing it signs after its point counts, and `seal` refuses it), **and it is not forgotten**: an object it signed counts
//! **if and only if the retirement's point reaches the object** ([`crate::trust_chain::point_reach`]). The walk that decides it is made **once per point per
//! policy**, the first time an object signed by that key is judged, and kept (`OnceLock`) for the whole run: a repository that retires a key and never checks an
//! object it signed pays nothing.

use std::sync::{Arc, OnceLock};

use prikk_crypto::ED25519_KEY_LEN;
use prikk_object::ObjectEnvelope;

use super::{AdoptedMaintainerKey, MaintainerTrustPolicy, PublicationTrustIssue};
use crate::foundation::layout::RepositoryLayout;
use crate::trust_chain::TrustPoint;
use crate::trust_chain::derive::DerivedTrust;
use crate::trust_chain::derive::RetiredKey;
use crate::trust_chain::point_reach::PointReach;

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
        let refs: Vec<String> = self
            .point
            .refs
            .iter()
            .map(|entry| {
                let block = entry.tip_block.to_hex();
                format!("{}={}", entry.ref_name, block)
            })
            .collect();
        format!(
            "transition {} at {}",
            self.seq,
            if refs.is_empty() {
                "a point that lists no ref".to_string()
            } else {
                refs.join(", ")
            }
        )
    }
}

impl MaintainerTrustPolicy {
    pub(crate) fn retired_find(&self, key_id: &str) -> Option<&RetiredAdoption> {
        self.retired.iter().find(|key| key.key_id == key_id)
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

/// **The sound-copy sequence from a retirement's point** (RFC 172 §3C): the way out of a ref whose history passes through an object a retired key signed after the point.
/// Nothing re-signs history, so the history up to the point is carried to a new repository and the later work is written again under a trusted key. **Every command in it
/// is run end to end, to `verify` 0, by `trust_and_keys/s3p4_the_way_out_after_an_earlier_point.rs`.**
pub(crate) const SOUND_COPY_FROM_THE_POINT: &str = "(1) here, under an adopted key, `prikk branch create heads/sound --from <point block>` (the block the retirement names: `prikk trust maintainer list` shows the point); \
     (2) `prikk bundle export --ref heads/sound --output sound.bundle`; \
     (3) in a new empty directory, `prikk init`, `prikk trust maintainer add --key-id <id> --public-key <hex>` for the retired key and for a key that stays adopted, \
     `prikk bundle import --input sound.bundle --adopt`, then `prikk trust maintainer retire --key-id <the retired key>`; \
     (4) the later work, written again under an adopted key: `prikk extract --ref <the old tip> <dir>` here, then in the new directory `prikk branch switch heads/sound`, \
     copy the files in, `prikk commit` and `prikk seal`";

/// The code of a finding about an object signed by a retired key that the retirement's point does not reach (RFC 172 §3C).
pub(crate) const SIGNED_AFTER_RETIREMENT_CODE: &str = "PRIKK-TRUST-SIGNED-AFTER-RETIREMENT";

impl MaintainerTrustPolicy {
    /// **A signature by a retired key on an object the point does not reach is a signature by a key not adopted for that object** (the verdict says so:
    /// `PRIKK-TRUST-PUBLICATION-UNTRUSTED`, `unverifiable`). **For an object a local ref reaches, `verify` says it more exactly**: the same subject, with the key,
    /// the point and the object named, and a way out that is the sound-copy sequence from the point. `None` when `issue` is not that case.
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
                 and the way out is the sound-copy sequence from the point: {SOUND_COPY_FROM_THE_POINT}",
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

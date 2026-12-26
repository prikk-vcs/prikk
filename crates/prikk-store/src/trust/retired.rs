//! A key a `Retire` or a `Rotate` took out of the adopted set, as the trust policy carries it (RFC 172 §3C; 0.61.0 Series 3 part 2).
//!
//! **A retired key is not adopted** (nothing it signs after its point counts, and `seal` refuses it), **and it is not forgotten**: an object it signed counts
//! **if and only if the retirement's point reaches the object** ([`crate::trust_chain::point_reach`]). The walk that decides it is made **once per point per
//! policy**, the first time an object signed by that key is judged, and kept (`OnceLock`) for the whole run: a repository that retires a key and never checks an
//! object it signed pays nothing.

use std::sync::{Arc, OnceLock};

use prikk_crypto::ED25519_KEY_LEN;
use prikk_object::{ObjectEnvelope, ObjectId, SignerRole};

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

    /// **What of a point this repository does not hold, by ref** (0.71.0 round 1 fix 1.1): the refs the point lists whose block or ref-state the walk could not read, and the ones it could.
    /// A retirement names **every local branch** of the retiring repository, so a private branch the follower is never given is ordinary: `held` is then not empty, and **the point cannot be
    /// ruled out, nor can it be waited for**. `None` when every point was walked to its end, or a walk failed.
    pub(crate) fn point_not_held(&self) -> Option<PointNotHeld> {
        let mut points = vec![(&self.point, self.walk())];
        for (_, point, walk) in &self.tighter {
            points.push((
                point,
                walk.get_or_init(|| {
                    PointReach::compute(&self.layout, point).map_err(|err| err.to_string())
                }),
            ));
        }
        for (point, walked) in points {
            let Ok(reach) = walked else { continue };
            let Some(missing) = reach.first_unheld() else {
                continue;
            };
            let mut not_held = Vec::new();
            let mut held = Vec::new();
            for entry in &point.refs {
                let absent = reach.is_unheld(&entry.tip_block)
                    || entry
                        .tip_ref_state
                        .as_ref()
                        .is_some_and(|state| reach.is_unheld(state));
                if absent {
                    not_held.push((entry.ref_name.clone(), entry.tip_block));
                } else {
                    held.push(entry.ref_name.clone());
                }
            }
            return Some(PointNotHeld {
                missing,
                not_held,
                held,
            });
        }
        None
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

impl PublicationTrustIssue {
    /// **Whether this is a record that carries no MAINTAINER signature at all** (0.71.0 Series 1b): `PRIKK-TRUST-PUBLICATION-UNTRUSTED` whose every finding is `unsigned`. Nobody signed it, so
    /// no key can be adopted that makes it count, and *adopt the key that signed it* has no key to name. Decided by the typed findings, never by the words.
    #[must_use]
    pub(crate) fn is_unsigned(&self) -> bool {
        self.code == "PRIKK-TRUST-PUBLICATION-UNTRUSTED"
            && self.subject.as_ref().is_some_and(|subject| {
                !subject.findings.is_empty()
                    && subject
                        .findings
                        .iter()
                        .all(|finding| finding.outcome == "unsigned")
            })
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

/// **What a retirement's point names that this repository does not hold** (0.71.0 round 1 fix 1.1): see [`RetiredAdoption::point_not_held`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PointNotHeld {
    /// The first object the walk could not read (the lowest id).
    pub(crate) missing: ObjectId,
    /// The refs of the point whose tip block (or recorded ref-state) is not held, each with its block.
    pub(crate) not_held: Vec<(String, ObjectId)>,
    /// The refs of the point this repository holds. **Not empty: a branch of the retiring repository was never given here**, and a delivery that holds it may never come.
    pub(crate) held: Vec<String>,
}

impl PointNotHeld {
    /// **Which branch is not held, by name and block**: `heads/wip at <block>`; several joined; or, when no listed tip is the missing object (it lies under a held tip), the object.
    pub(crate) fn what_is_not_held(&self) -> String {
        if self.not_held.is_empty() {
            return format!("{} (under a block the point names)", self.missing);
        }
        self.not_held
            .iter()
            .map(|(name, block)| format!("{name} at {block}"))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// **What is known and what is not**, as the sentence of a finding begins it: with a ref of the point held, *nothing that is held reaches it, and the ref not held cannot be ruled out*; with none held,
    /// *this repository does not hold what the point names*.
    pub(crate) fn lead(&self) -> String {
        if self.some_are_held() {
            format!(
                "Nothing the point names and this repository holds reaches it, and {} is not held here, so it cannot be ruled out that the point reaches it",
                self.what_is_not_held()
            )
        } else {
            format!(
                "This repository does not hold {}, which the point names, so it is not known here whether the point reaches it",
                self.what_is_not_held()
            )
        }
    }

    /// Whether the point also names a ref this repository holds, so the one not held may be a branch it is never given.
    pub(crate) fn some_are_held(&self) -> bool {
        !self.held.is_empty() && !self.not_held.is_empty()
    }

    /// **The way on, in the order the facts allow it**: bring a delivery that holds what is not held; and where the point also names a ref that is held, **if it is not a branch you are given, or whoever
    /// retired the key says so, treat the object as signed after the retirement**, with that finding's way on.
    pub(crate) fn way_on(&self) -> String {
        if self.some_are_held() {
            format!(
                "If you are to have {}, import a delivery that holds it ({POINT_DELIVERY}), and `prikk verify` judges it again with the history it names. \
                 **If it is not a branch you are given, or whoever retired the key says so, treat this as signed after the retirement**, which is the way on of `{SIGNED_AFTER_RETIREMENT_CODE}`: {WAY_ON_IN_PLACE}",
                self.what_is_not_held()
            )
        } else {
            POINT_NOT_HELD_WAY_ON.to_string()
        }
    }
}

/// The code of a finding about an object signed by a retired key that the retirement's point does not reach (RFC 172 §3C).
pub(crate) const SIGNED_AFTER_RETIREMENT_CODE: &str = "PRIKK-TRUST-SIGNED-AFTER-RETIREMENT";

/// **The way on when no ref the point names is held** (0.71.0 Series 1b; round 1 fix 1.1), for a follower with no key as for anyone: bring a delivery that holds the history the point names, and the
/// object is judged again with it. Run end to end, a keyless follower's, by `trust_and_keys/series1b_the_point_is_not_held_here.rs`.
pub(crate) const POINT_NOT_HELD_WAY_ON: &str = "The way on needs no key of yours: import a delivery that holds the point's block (a bundle or an archive of that history, from whoever sent you the trust record or anyone who holds it: \
     `prikk bundle import --input <file> --adopt` or `prikk archive import <file> --adopt`), and `prikk verify` judges it again with the history it names";

/// The delivery half of the way on, as the sentence for a point of which only some refs are held says it.
const POINT_DELIVERY: &str = "a bundle or an archive of that history, from whoever sent you the trust record or anyone who holds it: `prikk bundle import --input <file> --adopt` or `prikk archive import <file> --adopt`";

/// **The way on where a finding of this kind is described without the point in hand** (`doctor`'s way out, the gate's refusal): both ways, in order.
pub(crate) const POINT_NOT_HELD_EITHER_WAY: &str = "bring a delivery that holds the history the point names (a bundle or an archive, from whoever sent you the trust record or anyone who holds it: `prikk bundle import --input <file> --adopt` or `prikk archive import <file> --adopt`), \
     and `prikk verify` judges it again with the history it names; **if the point also names a branch that was never given to this repository, or whoever retired the key says so, treat the object as signed after the retirement** (the way on of `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`, which `prikk verify` prints for an object a held point does not reach)";

/// **The code of a finding about an object signed by a retired key when this repository does not hold what the point names** (0.71.0 Series 1b; external reply 100 §5): the walk of
/// the point stopped at a block (or a ref-state) it does not hold, so *the point does not reach it* is **not known here**, which is not *no*. It is **not damage and not a finding against the key**;
/// the signature does not count until the history the point names is held (fail closed). The way out needs no key: a delivery that holds the point's block.
pub(crate) const POINT_NOT_HELD_CODE: &str = "PRIKK-TRUST-RETIREMENT-POINT-NOT-HELD";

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
        // 0.71.0 Series 1b: a point whose block this repository does not hold says nothing of the object: *not known here* is not *no*.
        // Round 1 fix 1.1: it names the ref that is not held, says the key **was retired**, and where the point also names a ref that is held, says the private-branch way on.
        if let Some(not_held) = retired.point_not_held() {
            return Some(PublicationTrustIssue::about(
                POINT_NOT_HELD_CODE,
                format!(
                    "{} {} is signed by {}, which {} retired at {}. {}: the signature does not count until it is known. Nothing is damaged. {}",
                    subject.object_type,
                    subject.object_id,
                    retired.key_id,
                    if retired.rotated_to.is_some() {
                        "was rotated away and"
                    } else {
                        "was"
                    },
                    retired.describe_point(),
                    not_held.lead(),
                    not_held.way_on()
                ),
                subject.clone(),
            ));
        }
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

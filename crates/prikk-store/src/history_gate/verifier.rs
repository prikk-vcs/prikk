//! Repository-local publication-trust verification.

use prikk_error::{PrikkError, Result};
use prikk_object::{ObjectEnvelope, ObjectId};

use crate::foundation::layout::RepositoryLayout;
use crate::trust::{MaintainerTrustPolicy, PublicationTrustIssue, load_maintainer_trust_policy};

/// The code of a finding about received history signed by a key this repository has not adopted (RFC 172 §3D).
pub(crate) const RECEIVED_UNADOPTED_CODE: &str = "PRIKK-TRUST-RECEIVED-UNADOPTED";

/// The code of a note about a record that only closed branches reach, signed by a key that does not count.
pub(crate) const CLOSED_BRANCH_SET_ASIDE_CODE: &str = "PRIKK-TRUST-CLOSED-BRANCH-SET-ASIDE";

/// **The trust set a history judgement uses, derived once** (0.66.0 candidate fix 3, F1): the cache key the judgement is kept under, the chain's
/// defect, and the policy, all from one derivation. A judgement made under one set and kept under another set's key would grant, later, what that
/// other set refuses (on format 8 a set's key comes back after "add K, remove K"), so the verifier the history gate uses is **given** this and
/// reads no trust file of its own.
#[derive(Debug, Clone)]
pub(crate) struct OneDerivation {
    /// The key a clean judgement is kept under: `None` where the set cannot be derived (keep nothing).
    pub(crate) trust_tip: Option<crate::trust_chain::TrustHash>,
    /// The chain's own defect, as [`PublicationTrustVerifier::check_chain`] reports it.
    chain_defect: Option<(&'static str, String)>,
    /// The policy built from the same set as [`load_maintainer_trust_policy`] builds it, or its error's words.
    policy: std::result::Result<MaintainerTrustPolicy, String>,
    /// What the set says of each key, so a sentence about adopting a key is of **this** set (0.69.0 Series 1c).
    standings: Option<crate::trust_chain::key_pairs::Standings>,
}

impl OneDerivation {
    /// The walks of every retired key's points, over `reader` (a delivery and the repository together), before the history is judged (0.70.0 Series 4b-fix).
    pub(crate) fn walk_retired_over(&self, reader: &dyn crate::object_store::ObjectReader) {
        if let Ok(policy) = &self.policy {
            policy.walk_every_retired_over(reader);
        }
    }

    /// Derive the trust set once. Each outcome gives the verifier what its own reads gave it before: a defective chain is the chain's finding
    /// and no policy is read (the finding stands for the policy's check); a set that cannot be read is the policy's error, reported lazily.
    pub(crate) fn derive(layout: &RepositoryLayout) -> Self {
        match crate::trust_chain::derive::derive_detailed(layout) {
            Ok(Ok(derived)) => {
                let standings = Some(crate::trust_chain::key_pairs::Standings::of(&derived));
                Self {
                    trust_tip: Some(derived.trust_tip),
                    chain_defect: None,
                    standings,
                    policy: crate::trust::maintainer_trust_policy_of(layout, derived)
                        .map_err(|err| err.to_string()),
                }
            }
            Ok(Err(defect)) => Self {
                trust_tip: None,
                chain_defect: Some((defect.code(), defect.sentence())),
                standings: None,
                policy: Err(PrikkError::Integrity(defect.sentence()).to_string()),
            },
            Err(err) => Self {
                trust_tip: None,
                chain_defect: None,
                standings: None,
                policy: Err(err.to_string()),
            },
        }
    }
}

pub(crate) struct PublicationTrustVerifier<'a> {
    layout: &'a RepositoryLayout,
    /// The history gate's one derivation (F1); `None` for `verify`'s verifier, which reads the set itself and keeps nothing.
    given: Option<&'a OneDerivation>,
    policy: Option<MaintainerTrustPolicy>,
    policy_issue_added: bool,
    pub(crate) checked_records: usize,
    pub(crate) issues: Vec<PublicationTrustIssue>,
    /// Received-only objects signed by an unadopted key (RFC 172 §3D): information, never an issue.
    pub(crate) received_unadopted: Vec<ReceivedUnadopted>,
    /// Records only closed branches reach, signed by a key that does not count (0.66.0): notes, never issues.
    pub(crate) set_aside: Vec<ClosedBranchSetAside>,
    /// Every MAINTAINER signature's outcome for the envelope the last [`Self::verify`] checked (0.57.0
    /// step 3, S3), from the same single verification pass as its verdict.
    pub(crate) last_outcomes: Vec<(String, crate::trust::PublicationSignatureOutcome)>,
}

impl<'a> PublicationTrustVerifier<'a> {
    pub(crate) const fn new(layout: &'a RepositoryLayout) -> Self {
        Self {
            layout,
            given: None,
            policy: None,
            policy_issue_added: false,
            checked_records: 0,
            issues: Vec::new(),
            received_unadopted: Vec::new(),
            set_aside: Vec::new(),
            last_outcomes: Vec::new(),
        }
    }

    /// **The chain, checked once** (0.61.0 Series 2 part 4): a record that does not link (`PRIKK-TRUST-CHAIN-BROKEN`) or a signature that does not verify against the
    /// key adopted at that point (`PRIKK-TRUST-TRANSITION-INVALID`) is one blocking issue, found whether or not any signed object is ever checked. **A whole chain says
    /// nothing, and an unsigned transition is never a finding** (nothing clears a past transition, so a warning for it would be unactionable). The finding also stands
    /// for the policy's own check, which would fail on the same chain: it is not reported twice.
    ///
    /// **Only the chain's own defects are reported here.** A failure of the policy or key container (damage, an ambiguous generation log) is the policy's own, reported
    /// where it always was: lazily, as `PRIKK-TRUST-POLICY-INVALID`, when an object is checked, and by the container rows; so it is not an error of this stage.
    /// A verifier for the history gate that judges under `given` and reads no trust file (F1).
    pub(crate) const fn judging_under(
        layout: &'a RepositoryLayout,
        given: &'a OneDerivation,
    ) -> Self {
        let mut verifier = Self::new(layout);
        verifier.given = Some(given);
        verifier
    }

    /// **What the trust set the verifier judged under says of each key** (0.69.0 Series 1c): the history gate's given derivation, or (for `verify`, which reads the set itself)
    /// the set read now, at the moment a sentence needs it.
    pub(crate) fn standings(&self) -> Option<crate::trust_chain::key_pairs::Standings> {
        match self.given {
            Some(given) => given.standings.clone(),
            None => crate::trust_chain::derive::derive_trust_set(self.layout)
                .ok()
                .map(|derived| crate::trust_chain::key_pairs::Standings::of(&derived)),
        }
    }

    /// The policy to judge with: the given one, or (for `verify`) the set read now. An error is its words.
    fn policy_now(&self) -> std::result::Result<MaintainerTrustPolicy, String> {
        match self.given {
            Some(given) => given.policy.clone(),
            None => load_maintainer_trust_policy(self.layout).map_err(|err| err.to_string()),
        }
    }

    pub(crate) fn check_chain(&mut self) {
        if let Some(given) = self.given {
            if let Some((code, sentence)) = &given.chain_defect {
                self.policy_issue_added = true;
                self.issues
                    .push(PublicationTrustIssue::new(code, sentence.clone()));
            }
            return;
        }
        if let Ok(Err(defect)) = crate::trust_chain::derive::derive_detailed(self.layout) {
            self.policy_issue_added = true;
            self.issues
                .push(PublicationTrustIssue::new(defect.code(), defect.sentence()));
        }
    }

    /// Whether `envelope`'s publication signature counts, **as a question and not as a finding**: nothing is counted or recorded (0.66.0:
    /// whether a branch's close is trusted decides how that branch's records are judged). A policy that cannot be read, or a damaged chain,
    /// trusts nothing; [`Self::verify`] is what reports it.
    pub(crate) fn counts(&mut self, envelope: &ObjectEnvelope) -> bool {
        if self.policy.is_none() && !self.policy_issue_added {
            self.policy = self.policy_now().ok();
        }
        self.policy.as_ref().is_some_and(|policy| {
            crate::trust::verify_trusted_publication_envelope(policy, envelope).is_ok()
        })
    }

    /// Returns the matched adopted key id on success (DC-78 §D3), so a caller checking a Block can
    /// report which key sealed it. `None` covers both a recorded trust-policy failure and an
    /// unmatched signature — either way, nothing to report.
    pub(crate) fn verify(&mut self, envelope: &ObjectEnvelope) -> Result<Option<String>> {
        self.verify_with(envelope, Reached::Locally)
    }

    /// [`Self::verify`] for a record **only closed branches reach** (0.66.0): the one verdict that changes is the same as for received history,
    /// "signed, and only by keys that do not count here" (a removed key, or a retired one past its point). That is a note (`set_aside`), not an
    /// issue. An unsigned record, a signature that does not verify and an invalid policy stay issues.
    pub(crate) fn verify_set_aside(
        &mut self,
        envelope: &ObjectEnvelope,
        branch: &str,
    ) -> Result<Option<String>> {
        self.verify_with(envelope, Reached::ByClosedBranches(branch))
    }

    /// [`Self::verify`] for an object **reached only from `remotes/` refs** (RFC 172 §3D): the one verdict that changes is "no adopted key signed it, and every
    /// signature on it is by a key this repository has not adopted" (`PRIKK-TRUST-PUBLICATION-UNTRUSTED` with a key id on every finding): that is
    /// information (`received_unadopted`), not an issue. **Everything else stays an issue, exactly as for a local object:** an unsigned object, a signature
    /// by an adopted key that does not verify, an invalid policy.
    pub(crate) fn verify_received_only(
        &mut self,
        envelope: &ObjectEnvelope,
    ) -> Result<Option<String>> {
        self.verify_with(envelope, Reached::FromRemotes)
    }

    fn verify_with(
        &mut self,
        envelope: &ObjectEnvelope,
        reached: Reached<'_>,
    ) -> Result<Option<String>> {
        self.last_outcomes.clear();
        self.checked_records = self
            .checked_records
            .checked_add(1)
            .ok_or_else(|| PrikkError::Integrity("publication trust count overflow".to_string()))?;
        if self.policy.is_none() && !self.policy_issue_added {
            match self.policy_now() {
                Ok(policy) => self.policy = Some(policy),
                Err(err) => {
                    self.policy_issue_added = true;
                    self.issues.push(PublicationTrustIssue::new(
                        "PRIKK-TRUST-POLICY-INVALID",
                        format!("publication trust policy is invalid: {err}"),
                    ));
                    return Ok(None);
                }
            }
        }
        let Some(policy) = self.policy.as_ref() else {
            return Ok(None);
        };
        let (verdict, outcomes) =
            crate::trust::verify_trusted_publication_envelope_with_outcomes(policy, envelope);
        self.last_outcomes = outcomes;
        match verdict {
            Ok(key_id) => Ok(Some(key_id)),
            Err(issue) => {
                match reached {
                    Reached::Locally => {}
                    Reached::FromRemotes => {
                        if let Some(found) = received_unadopted_of(
                            &issue,
                            self.standings().as_ref(),
                            self.policy.as_ref(),
                        ) {
                            self.received_unadopted.extend(found);
                            return Ok(None);
                        }
                    }
                    Reached::ByClosedBranches(branch) => {
                        if let Some(found) = received_unadopted_of(
                            &issue,
                            self.standings().as_ref(),
                            self.policy.as_ref(),
                        ) {
                            self.set_aside.extend(
                                found.into_iter().map(|item| {
                                    ClosedBranchSetAside::new(item, branch.to_string())
                                }),
                            );
                            return Ok(None);
                        }
                    }
                }
                // 0.61.0 Series 3: a local object signed by a retired key past its point is a finding of its own (RFC 172 §3C); received-only history stays
                // information (the branch above), and nothing else about the verdict changes.
                let issue = self
                    .policy
                    .as_ref()
                    .and_then(|policy| policy.after_retirement(&issue))
                    .unwrap_or(issue);
                self.issues.push(issue);
                Ok(None)
            }
        }
    }
}

/// Where a record is reached from, which decides what a signature by a key that does not count is.
#[derive(Clone, Copy)]
enum Reached<'a> {
    Locally,
    FromRemotes,
    ByClosedBranches(&'a str),
}

/// The `received_unadopted` findings of an `UNTRUSTED` verdict, one per signing key, **only** when every finding names a key (an `unsigned` object has
/// none, and stays an issue).
fn received_unadopted_of(
    issue: &PublicationTrustIssue,
    standings: Option<&crate::trust_chain::key_pairs::Standings>,
    policy: Option<&MaintainerTrustPolicy>,
) -> Option<Vec<ReceivedUnadopted>> {
    if issue.code != "PRIKK-TRUST-PUBLICATION-UNTRUSTED" {
        return None;
    }
    let subject = issue.subject.as_ref()?;
    let mut found = Vec::new();
    for finding in &subject.findings {
        if finding.outcome != "unverifiable" {
            return None;
        }
        let key_id = finding.key_id.clone()?;
        // 0.71.0 Series 1b: a retired key whose point names a block this repository does not hold is *not known here*, which is not *adopt the key* (a retired key is never adopted again).
        let unheld = policy
            .and_then(|policy| policy.retired_find(&key_id))
            .and_then(|retired| retired.point_not_held().map(|held| (retired, held)));
        if let Some((retired, not_held)) = unheld {
            found.push(ReceivedUnadopted::point_not_held(
                subject.object_type,
                subject.object_id,
                key_id,
                &retired.describe_point(),
                &not_held,
            ));
            continue;
        }
        // Round 1 fix 1.2: a retired key whose point **is** held and does not reach the object: the key was retired, the point does not reach this, and a retired key is not adopted again.
        if let Some(retired) = policy.and_then(|policy| policy.retired_find(&key_id)) {
            found.push(ReceivedUnadopted::signed_after_retirement(
                subject.object_type,
                subject.object_id,
                key_id,
                &retired.describe_point(),
            ));
            continue;
        }
        let note = standings.map_or_else(
            || "a public key is adopted under one key id only, and `add` says if this repository holds the key already".to_string(),
            |standings| standings.words_for_id(&key_id),
        );
        found.push(ReceivedUnadopted::new(
            subject.object_type,
            subject.object_id,
            key_id,
            &note,
        ));
    }
    (!found.is_empty()).then_some(found)
}

/// Received history signed by a key this repository has not adopted (0.60.0 J-2b; RFC 172 §3D): an object reachable **only** from `remotes/` refs, every
/// MAINTAINER signature of which is by an unadopted key. **Information, not a failure**: it is in [`crate::RepositoryVerification::received_unadopted`], never in
/// `publication_trust_issues` (whose every item blocks). One per signing key of the object.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ReceivedUnadopted {
    /// `PRIKK-TRUST-RECEIVED-UNADOPTED`.
    pub code: &'static str,
    /// The object's type (`block` or `ref-state`).
    pub object_type: prikk_object::ObjectType,
    /// The object's id.
    pub object_id: ObjectId,
    /// The signing key this repository has not adopted.
    pub key_id: String,
    /// The sentence, which says plainly that the history is not verified, and names the line that adopts the key.
    pub message: String,
}

impl ReceivedUnadopted {
    pub(crate) fn new(
        object_type: prikk_object::ObjectType,
        object_id: ObjectId,
        key_id: String,
        note: &str,
    ) -> Self {
        let message = format!(
            "received history signed by {key_id}, which this repository has not adopted, is not verified ({object_type} {object_id}); to trust it, adopt the \
             key with `prikk trust maintainer add --key-id {key_id} --public-key <hex>` ({note}) and run `prikk verify` again, or forget it with `prikk received remove`"
        );
        Self {
            code: RECEIVED_UNADOPTED_CODE,
            object_type,
            object_id,
            key_id,
            message,
        }
    }
}

impl ReceivedUnadopted {
    /// **Signed by a retired key whose point is held and does not reach the object** (0.71.0 round 1 fix 1.2): the key was retired, the point does not reach this, and a retired key is not adopted again; what is
    /// left is to forget the received history. `prikk verify` says it for a ref `remotes/…` reaches; a local branch that reaches it is the finding `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`.
    fn signed_after_retirement(
        object_type: prikk_object::ObjectType,
        object_id: ObjectId,
        key_id: String,
        point: &str,
    ) -> Self {
        let message = format!(
            "received history signed by {key_id}, which was retired here at {point}, is not verified ({object_type} {object_id}): the point does not reach it, so the signature does not count, and a retired key is not \
             adopted again, under any id. Nothing is damaged. `prikk received remove <ref>` forgets the received history (what is stored stays stored); nothing re-signs it"
        );
        Self {
            code: RECEIVED_UNADOPTED_CODE,
            object_type,
            object_id,
            key_id,
            message,
        }
    }

    /// **Signed by a retired key whose point names a block this repository does not hold** (0.71.0 Series 1b): not verified *yet*, and the way on is a delivery that holds the block, not a key.
    fn point_not_held(
        object_type: prikk_object::ObjectType,
        object_id: ObjectId,
        key_id: String,
        point: &str,
        not_held: &crate::trust::retired::PointNotHeld,
    ) -> Self {
        let message = format!(
            "received history signed by {key_id}, which was retired here at {point}, is not verified yet ({object_type} {object_id}). {}: it does not count until it is known. Nothing is damaged. {}; or forget it with `prikk received remove`",
            not_held.lead(),
            not_held.way_on()
        );
        Self {
            code: RECEIVED_UNADOPTED_CODE,
            object_type,
            object_id,
            key_id,
            message,
        }
    }
}

/// A record that **only closed branches reach**, signed by a key that does not count here (0.66.0): **a note, not a failure**. It is in
/// [`crate::RepositoryVerification::closed_branch_set_aside`], never in `publication_trust_issues`. One per signing key of the record.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ClosedBranchSetAside {
    /// `PRIKK-TRUST-CLOSED-BRANCH-SET-ASIDE`.
    pub code: &'static str,
    /// The record's type (`block`, `ref-state` or `ref-update`).
    pub object_type: prikk_object::ObjectType,
    /// The record's id.
    pub object_id: ObjectId,
    /// The signing key that does not count.
    pub key_id: String,
    /// The first closed branch that reaches it.
    pub ref_name: String,
    /// The sentence: set aside, still readable.
    pub message: String,
}

impl ClosedBranchSetAside {
    fn new(signed: ReceivedUnadopted, ref_name: String) -> Self {
        let ReceivedUnadopted {
            object_type,
            object_id,
            key_id,
            ..
        } = signed;
        let message = format!(
            "{object_type} {object_id}, signed by {key_id}, which does not count here, is reached only by closed branches ({ref_name}): set \
             aside, still readable (`prikk extract --ref {ref_name} <dir>`); writers refuse to build on it"
        );
        Self {
            code: CLOSED_BRANCH_SET_ASIDE_CODE,
            object_type,
            object_id,
            key_id,
            ref_name,
            message,
        }
    }
}

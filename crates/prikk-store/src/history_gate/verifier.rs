//! Repository-local publication-trust verification.

use prikk_error::{PrikkError, Result};
use prikk_object::{ObjectEnvelope, ObjectId};

use crate::foundation::layout::RepositoryLayout;
use crate::trust::{MaintainerTrustPolicy, PublicationTrustIssue, load_maintainer_trust_policy};

/// The code of a finding about received history signed by a key this repository has not adopted (RFC 172 §3D).
pub(crate) const RECEIVED_UNADOPTED_CODE: &str = "PRIKK-TRUST-RECEIVED-UNADOPTED";

/// The code of a note about a record that only closed branches reach, signed by a key that does not count.
pub(crate) const CLOSED_BRANCH_SET_ASIDE_CODE: &str = "PRIKK-TRUST-CLOSED-BRANCH-SET-ASIDE";

pub(crate) struct PublicationTrustVerifier<'a> {
    layout: &'a RepositoryLayout,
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
    pub(crate) fn check_chain(&mut self) {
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
            self.policy = load_maintainer_trust_policy(self.layout).ok();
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
            match load_maintainer_trust_policy(self.layout) {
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
                        if let Some(found) = received_unadopted_of(&issue) {
                            self.received_unadopted.extend(found);
                            return Ok(None);
                        }
                    }
                    Reached::ByClosedBranches(branch) => {
                        if let Some(found) = received_unadopted_of(&issue) {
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
fn received_unadopted_of(issue: &PublicationTrustIssue) -> Option<Vec<ReceivedUnadopted>> {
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
        found.push(ReceivedUnadopted::new(
            subject.object_type,
            subject.object_id,
            key_id,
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
    ) -> Self {
        let message = format!(
            "received history signed by {key_id}, which this repository has not adopted, is not verified ({object_type} {object_id}); to trust it, adopt the \
             key with `prikk trust maintainer add --key-id {key_id} --public-key <hex>` and run `prikk verify` again, or forget it with `prikk received remove`"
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

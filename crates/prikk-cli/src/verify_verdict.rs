//! RFC 118 stage 5: `prikk verify`'s blocking-condition declaration.
//!
//! `RepositoryVerification` has no method meaning "would `prikk verify` refuse this repository" --
//! the authoritative answer used to live only as an else-if chain, hand-written, inside
//! `main.rs::run_verify`. `--format json` needs the identical answer in a machine-readable shape,
//! and two independently hand-written lists that happen to agree today is exactly the defect RFC
//! 118 exists to remove: they could silently diverge the next time either one is edited alone.
//!
//! [`VERDICT_CONDITIONS`] is the single declaration both consumers read: `main.rs::run_verify`'s
//! exit chain (which keeps its own short-circuiting, first-match-wins behaviour and distinct
//! per-condition message, unchanged from before this stage) and `output::verification`'s
//! `--format json` emitter (which reports every condition currently true, not only the first, since
//! a CI job reading structured output benefits from the complete picture a single terse exit message
//! cannot carry). Removing an entry here removes it from both at once, by construction -- there is
//! no second list to forget.
//!
//! **Not exhaustive over every predicate `RepositoryVerification` exposes, deliberately.**
//! `has_trailing_partial_wal`, `has_active_wal_metadata_warning`, `has_commit_witness_warning`, and
//! (0.50.0 step 1, A4) `has_current_branch_warning` are excluded on purpose: all four are
//! warning-severity findings, already surfaced as `println!("warning: ...")` lines in
//! `print_verify_report` rather than contributing to its `Err` chain, matching the warning/error
//! severity split `doctor`'s own report already draws (`DoctorSeverity::Warning` vs `Error`). A
//! repository with only these findings verifies cleanly today, and this declaration does not
//! change that.

use prikk_store::RepositoryVerification;

/// One condition under which `prikk verify` refuses a repository (exit nonzero, JSON `ok: false`).
pub(crate) struct VerdictCondition {
    /// Stable, kebab-case identifier -- the JSON key naming this condition when it is true. An
    /// external interface once stage 5 ships, the same footing `VerificationStage::label()` is on:
    /// renaming one is a breaking change to any tool that reads `--format json`.
    pub(crate) id: &'static str,
    /// The exact sentence `prikk verify`'s exit chain has always used for this condition,
    /// unchanged by this stage -- carried into the JSON verbatim rather than re-derived, so a
    /// human reading either form sees the identical claim.
    pub(crate) message: &'static str,
    /// Whether this condition is currently true of `report`.
    pub(crate) check: fn(&RepositoryVerification) -> bool,
    /// RFC 136 §10.3b.1: whether this condition, when true, keeps the provisional-worktree marker set.
    /// A condition about objects, the WAL, refs or block state blocks clearing, because it leaves open
    /// whether replay produces the state a snapshot claimed. Each row says why it is marked as it is.
    pub(crate) blocks_provisional_clear: bool,
}

/// Declared in exit-chain order: `main.rs::run_verify` reports the *first* true condition (its
/// existing short-circuiting behaviour, unchanged), so this order is load-bearing for which single
/// message a human sees on the command line, even though `--format json` reports every true
/// condition regardless of position.
pub(crate) const VERDICT_CONDITIONS: &[VerdictCondition] = &[
    VerdictCondition {
        id: "stage-failure",
        message: "repository verification did not complete every stage; see stage outcomes above",
        check: RepositoryVerification::has_stage_failure,
        // A stage that did not complete may be the one that replays blocks.
        blocks_provisional_clear: true,
    },
    VerdictCondition {
        id: "item-failure",
        message: "repository verification found at least one failed object, block, or ref; see \
                   item outcomes above",
        check: RepositoryVerification::has_item_failure,
        // A failed object, block or ref: objects, block state, refs.
        blocks_provisional_clear: true,
    },
    VerdictCondition {
        id: "active-wal-metadata-integrity",
        message: "repository has active-WAL metadata integrity issues",
        check: RepositoryVerification::has_active_wal_metadata_integrity_issue,
        // The WAL.
        blocks_provisional_clear: true,
    },
    VerdictCondition {
        id: "commit-witness-integrity",
        message: "a queued commit you were told had succeeded disagrees with the WAL in a way \
                   the WAL's own sound prefix cannot explain",
        check: RepositoryVerification::has_commit_witness_integrity_issue,
        // The WAL: an acknowledged commit that the witness names is no longer sound, substituted, or
        // unexplainable without a durable owner.
        blocks_provisional_clear: true,
    },
    VerdictCondition {
        id: "commit-witness-substituted-earlier-record",
        message: "the active session's acknowledgment history disagrees with the WAL's own \
                   running hash -- a record before the last acknowledged one was substituted for \
                   a different one",
        check: RepositoryVerification::has_commit_witness_substituted_earlier_record,
        // The WAL: a substituted record, the same footing as `commit-witness-integrity` above.
        blocks_provisional_clear: true,
    },
    VerdictCondition {
        id: "blocking-ref-publication",
        message: "repository has interrupted or divergent ref publication state",
        check: RepositoryVerification::has_blocking_ref_publication_issues,
        // Refs: an interrupted or divergent publication leaves which tip was replayed open.
        blocks_provisional_clear: true,
    },
    VerdictCondition {
        id: "publication-trust",
        message: "repository has publication-trust issues",
        check: RepositoryVerification::has_publication_trust_issues,
        // Ruled (RFC 136 §10.3b.1): who signed says nothing about whether replay equals the snapshot.
        blocks_provisional_clear: false,
    },
    VerdictCondition {
        id: "commit-index-divergence",
        message: "commit-index cache disagrees with the worktree for at least one path",
        check: RepositoryVerification::has_commit_index_divergence,
        // A worktree cache compared with the worktree, not history. A worktree just written from a
        // snapshot can disagree with it by construction, so counting it would keep the marker forever.
        blocks_provisional_clear: false,
    },
    VerdictCondition {
        id: "lifecycle-cache-divergence",
        message: "lifecycle-state cache disagrees with an independent replay",
        check: RepositoryVerification::has_lifecycle_cache_divergence,
        // Ruled at 2a's review (RFC 136 2b §0): not counted. The DC-64 cache is rebuildable and never
        // authoritative, a divergence is a cache fault, and verify's own replay decides block state.
        // Counting it would keep the marker set for a reason unrelated to the snapshot, with a
        // recovery no user would find.
        blocks_provisional_clear: false,
    },
    VerdictCondition {
        id: "active-wal-ordering",
        message: "active WAL contains an out-of-order or duplicate queued patch sequence",
        check: RepositoryVerification::has_active_wal_ordering_issue,
        // The WAL.
        blocks_provisional_clear: true,
    },
    VerdictCondition {
        id: "merge-baseline-divergence",
        message: "a merge block's recorded baseline is not a common ancestor of its parents",
        check: RepositoryVerification::has_merge_baseline_divergence,
        // Block state: a merge block's recorded baseline.
        blocks_provisional_clear: true,
    },
];

/// The first true condition, in declared order -- `main.rs::run_verify`'s exit chain reduces to
/// this one call, preserving its exact prior short-circuiting behaviour and message.
pub(crate) fn first_true_condition(
    report: &RepositoryVerification,
) -> Option<&'static VerdictCondition> {
    VERDICT_CONDITIONS
        .iter()
        .find(|condition| (condition.check)(report))
}

/// The codes of the publication-trust findings that say **what a key signed** (0.69.0 Series 1d, F1): an object signed by a key that is not adopted or was removed
/// (`PRIKK-TRUST-PUBLICATION-UNTRUSTED`, which includes an object with no maintainer signature), signed by a retired key after its point
/// (`PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`), or carrying a signature that does not verify against the key it names (`PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`).
/// Each depends on one object's envelope and the trust set, and on nothing the chain's soundness, the anchor, the marker or the refs rest on. **Every other code in the class
/// (`PRIKK-TRUST-CHAIN-BROKEN`, `-TRANSITION-INVALID`, `-CHAIN-NEWER`, `-POLICY-INVALID`) is about the chain or the policy itself and keeps blocking.**
const WHAT_A_KEY_SIGNED: [&str; 4] = [
    "PRIKK-TRUST-PUBLICATION-UNTRUSTED",
    "PRIKK-TRUST-SIGNED-AFTER-RETIREMENT",
    "PRIKK-TRUST-RETIREMENT-POINT-NOT-HELD",
    "PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE",
];

/// Whether `report`'s publication-trust findings are all findings of what keys signed (and there is at least one).
pub(crate) fn only_what_keys_signed_is_reported(report: &RepositoryVerification) -> bool {
    report.has_publication_trust_issues()
        && all_are_what_a_key_signed(
            report
                .publication_trust_issues
                .iter()
                .map(|issue| issue.code),
        )
}

/// The class split, by code: true when every code says what a key signed.
fn all_are_what_a_key_signed<'a>(mut codes: impl Iterator<Item = &'a str>) -> bool {
    codes.all(|code| WHAT_A_KEY_SIGNED.contains(&code))
}

/// **The verdict of `format upgrade --to 11`** (0.69.0 Series 1d, F1): [`first_true_condition`], except that `publication-trust` does not block when every finding in it is
/// one of what a key signed. A step whose only effect is to let trust be removed (the marker that admits a move of a retired key's point earlier) must not wait on a
/// finding about what keys signed, because such a finding is what the move answers. Every other condition keeps blocking.
pub(crate) fn first_true_condition_for_eleven(
    report: &RepositoryVerification,
) -> Option<&'static VerdictCondition> {
    let class_is_signing_only = only_what_keys_signed_is_reported(report);
    VERDICT_CONDITIONS.iter().find(|condition| {
        (condition.check)(report) && !(class_is_signing_only && condition.id == "publication-trust")
    })
}

/// Every currently-true condition that keeps the provisional-worktree marker set (RFC 136 §10.3b.1).
pub(crate) fn provisional_clear_blockers(
    report: &RepositoryVerification,
) -> Vec<&'static VerdictCondition> {
    VERDICT_CONDITIONS
        .iter()
        .filter(|condition| condition.blocks_provisional_clear && (condition.check)(report))
        .collect()
}

/// Every currently-true condition, in declared order -- what `--format json` reports, since a
/// structured consumer benefits from the complete picture a single terse exit message cannot carry.
pub(crate) fn all_true_conditions(
    report: &RepositoryVerification,
) -> Vec<&'static VerdictCondition> {
    VERDICT_CONDITIONS
        .iter()
        .filter(|condition| (condition.check)(report))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::all_are_what_a_key_signed;

    /// **Only findings of what a key signed are left out of `--to 11`'s verdict:** one finding of the chain or the policy in the class keeps it blocking.
    #[test]
    fn only_findings_of_what_a_key_signed_are_left_out() {
        let signing = [
            "PRIKK-TRUST-PUBLICATION-UNTRUSTED",
            "PRIKK-TRUST-SIGNED-AFTER-RETIREMENT",
            "PRIKK-TRUST-RETIREMENT-POINT-NOT-HELD",
            "PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE",
        ];
        assert!(all_are_what_a_key_signed(signing.into_iter()));
        for other in [
            "PRIKK-TRUST-CHAIN-BROKEN",
            "PRIKK-TRUST-TRANSITION-INVALID",
            "PRIKK-TRUST-CHAIN-NEWER",
            "PRIKK-TRUST-POLICY-INVALID",
        ] {
            let mixed = signing.into_iter().chain([other]);
            assert!(!all_are_what_a_key_signed(mixed), "{other} keeps blocking");
        }
    }
}

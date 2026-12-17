use super::MergeEvidenceDisplay;

/// Public display view for a read-only merge plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergePlanDisplay {
    /// Underlying evidence display used as the diagnostic source.
    pub evidence: MergeEvidenceDisplay,
    /// DC-25 plan status.
    pub status: &'static str,
    /// Short non-mutating action text.
    pub action: &'static str,
}

/// One row of the table that turns what the text prints into what `merge-plan --format json` prints (0.60.0 J-4a; RFC 174 §4.5): the evidence outcome the text names
/// (`evidence outcome:`), the plan status the text names (`status:`), the action sentence the text names (`action:`), and for each a **closed kebab id**. **The one
/// table**: the plan status and the action are read from it, so the text and the JSON cannot disagree, and the page's mapping table is this one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct MergePlanRow {
    /// The evidence outcome as the text prints it (`Confluent`).
    pub outcome_text: &'static str,
    /// …and its JSON id (`confluent`).
    pub outcome_id: &'static str,
    /// The plan status as the text prints it (`ConfluentSubset`).
    pub status_text: &'static str,
    /// …and its JSON id (`confluent-subset`).
    pub status_id: &'static str,
    /// The action id (`review-then-merge`): closed.
    pub action_id: &'static str,
    /// The action sentence the text prints, and `action_message` carries (prikk's own words; not promised in its wording).
    pub action_text: &'static str,
}

/// The action sentence of a confluent plan whose right side holds no patch since the baseline (0.69.0 Series 1b T3): a `merge` of it has nothing to adopt and refuses.
pub const NOTHING_TO_ADOPT_ACTION: &str = "nothing to merge: the right side holds no patch the left lacks since the baseline, so a merge of it into the left has nothing to adopt";

/// The row an outcome the table does not name reads as (what the plan status has always done): `EvidenceFailure`, and the last row of [`MERGE_PLAN_ROWS`].
const EVIDENCE_FAILURE_ROW: MergePlanRow = MergePlanRow {
    outcome_text: "EvidenceFailure",
    outcome_id: "evidence-failure",
    status_text: "BlockedEvidenceFailure",
    status_id: "blocked-evidence-failure",
    action_id: "repair-evidence",
    action_text: "repair or verify repository evidence before planning",
};

/// Every row, in the order the page lists them. **The fallback row is the last** (`EvidenceFailure`): an outcome the table does not name reads as it always did.
pub const MERGE_PLAN_ROWS: [MergePlanRow; 8] = [
    MergePlanRow {
        outcome_text: "Confluent",
        outcome_id: "confluent",
        status_text: "ConfluentSubset",
        status_id: "confluent-subset",
        action_id: "review-then-merge",
        action_text: "review the evidence, then run 'prikk merge' to execute",
    },
    MergePlanRow {
        outcome_text: "Conflict",
        outcome_id: "conflict",
        status_text: "BlockedConflict",
        status_id: "blocked-conflict",
        action_id: "inspect-conflict",
        action_text: "inspect evidence; conflict resolution is not implemented",
    },
    MergePlanRow {
        outcome_text: "OrderedDependency",
        outcome_id: "ordered-dependency",
        status_text: "BlockedOrderedDependency",
        status_id: "blocked-ordered-dependency",
        action_id: "inspect-ordering",
        action_text: "inspect ordering evidence; execution ordering policy is not implemented",
    },
    MergePlanRow {
        outcome_text: "Unsupported",
        outcome_id: "unsupported",
        status_text: "BlockedUnsupported",
        status_id: "blocked-unsupported",
        action_id: "inspect-unsupported",
        action_text: "inspect unsupported operation evidence",
    },
    MergePlanRow {
        outcome_text: "Deferred",
        outcome_id: "deferred",
        status_text: "BlockedDeferred",
        status_id: "blocked-deferred",
        action_id: "inspect-deferred",
        action_text: "inspect deferred design evidence",
    },
    MergePlanRow {
        outcome_text: "NotConfluent",
        outcome_id: "not-confluent",
        status_text: "BlockedNotConfluent",
        status_id: "blocked-not-confluent",
        action_id: "inspect-mismatch",
        action_text: "inspect replay/final-state mismatch evidence",
    },
    MergePlanRow {
        outcome_text: "InvalidCandidate",
        outcome_id: "invalid-candidate",
        status_text: "BlockedInvalidCandidate",
        status_id: "blocked-invalid-candidate",
        action_id: "select-valid-candidates",
        action_text: "select valid sealed candidates before planning",
    },
    EVIDENCE_FAILURE_ROW,
];

/// The row for an evidence outcome the text names; the fallback row for a name the table does not know (what the plan status has always done).
fn row_for_outcome(outcome: &str) -> &'static MergePlanRow {
    MERGE_PLAN_ROWS
        .iter()
        .find(|row| row.outcome_text == outcome)
        .unwrap_or(&EVIDENCE_FAILURE_ROW)
}

impl MergePlanDisplay {
    pub(crate) fn from_evidence(evidence: MergeEvidenceDisplay) -> Self {
        let row = row_for_outcome(evidence.outcome);
        // 0.69.0 Series 1b T3: a plan that is confluent because the right side holds nothing since the baseline sent the reader to a `merge` that refuses (*no patches to
        // adopt since baseline*). The row's id is the same; the sentence says what is true.
        let action = if evidence.is_confluent() && evidence.right_adopts_nothing {
            NOTHING_TO_ADOPT_ACTION
        } else {
            row.action_text
        };
        Self {
            evidence,
            status: row.status_text,
            action,
        }
    }

    /// The row this plan's evidence outcome is in (0.60.0 J-4a).
    #[must_use]
    pub fn row(&self) -> &'static MergePlanRow {
        row_for_outcome(self.evidence.outcome)
    }

    /// Number of report items displayed by this view.
    pub fn displayed_item_count(&self) -> usize {
        self.evidence.displayed_item_count()
    }

    /// Number of report items in the full evidence report.
    pub fn total_item_count(&self) -> usize {
        self.evidence.total_item_count()
    }
}

/// The JSON id of an evidence outcome the text names (an item's `outcome` is one too); `None` for a name that is no outcome.
#[must_use]
pub fn merge_outcome_id(outcome_text: &str) -> Option<&'static str> {
    MERGE_PLAN_ROWS
        .iter()
        .find(|row| row.outcome_text == outcome_text)
        .map(|row| row.outcome_id)
}

/// The JSON id of an operation kind the text names (`CreateFile` → `create-file`, the spelling `show` uses); `None` for a name that is no kind.
#[must_use]
pub fn merge_operation_kind_id(kind_text: &str) -> Option<&'static str> {
    Some(match kind_text {
        "CreateFile" => "create-file",
        "DeleteNode" => "delete-node",
        "EditText" => "edit-text",
        "ReplaceBinary" => "replace-binary",
        "RenamePath" => "rename-path",
        "ChangePerm" => "change-perm",
        "CreateSymlink" => "create-symlink",
        _ => return None,
    })
}

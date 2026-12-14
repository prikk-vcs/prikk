//! **`doctor` names the one harmful pair** (0.68.0 Series 1e): an id that was **retired or removed** whose public key is **still adopted as another id**. The retirement or
//! the removal does not take effect, because the key still seals, and what it signs still counts, as the other id.
//!
//! A key adopted under two ids that are both adopted harms nothing and gets no line here (`prikk trust maintainer list` marks it). The finder is
//! [`crate::trust_chain::key_pairs::ended_but_signing`], the one the verbs' words ask; this reads the derived trust set once and says what it found. A warning: nothing is damaged,
//! and `verify` stays as it was. Where the trust set cannot be read, no line is added: the other findings name that.

use super::{DoctorIssue, ENDED_KEY_STILL_ADOPTED_CODE, advice};
use crate::foundation::layout::RepositoryLayout;
use crate::trust_chain::derive::derive_trust_set;
use crate::trust_chain::key_pairs::{EndedButSigning, HeldAs, ended_but_signing};

fn issue_of(found: &EndedButSigning) -> DoctorIssue {
    let ended = &found.ended;
    let ids = found.adopted_as.ids_in_words();
    let (how, ending) = match found.how {
        HeldAs::Retired { seq } => (format!("retired by transition {seq}"), "retirement"),
        HeldAs::Removed | HeldAs::Adopted => ("removed".to_string(), "removal"),
    };
    let with_remove = matches!(found.how, HeldAs::Removed);
    DoctorIssue::warning_with(
        ENDED_KEY_STILL_ADOPTED_CODE,
        format!(
            "the key of {ended} was {how}, and it is still adopted as {ids}: the {ending} of {ended} ends only that id, and the key still seals, and what it signs counts, as {ids}"
        ),
        advice::stop_the_key_that_still_seals(format!(
            "to stop it: {}",
            found.adopted_as.way_to_stop(with_remove)
        )),
    )
}

/// Add a line for each such id.
pub(super) fn push_ended_key_still_adopted_issues(
    layout: &RepositoryLayout,
    issues: &mut Vec<DoctorIssue>,
) {
    let Ok(derived) = derive_trust_set(layout) else {
        return;
    };
    issues.extend(ended_but_signing(&derived).iter().map(issue_of));
}

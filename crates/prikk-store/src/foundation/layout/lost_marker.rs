//! A `FORMAT` marker that is absent or empty, and the one sentence every command prints for it (0.59.0 step K4).
//!
//! Two states look alike from the marker and differ in everything else (`init_set.rs`): an `init` that did not finish (`.prikk` holds only what a
//! killed `init` leaves: `prikk init` finishes it) and a repository that lost its marker (the format number is gone: `prikk format upgrade` verifies
//! it and writes format 9, 10 where the chain's anchor is there, or 11 where the chain holds a move-earlier record, or a sound copy is restored). Before K4 the first was `required root-relative file is absent: FORMAT`, the empty marker a
//! killed `init` could leave was `holds "", which is not a format number`, and neither named a command.

use std::path::Path;

use prikk_error::{PrikkError, Result};

use super::RepositoryLayout;
use crate::foundation::fsutil::{MutationRoot, read_file_if_exists, read_file_range_if_exists};

/// The sound-copy sequence, in full: the way out of every state no command repairs in place. Defined here, in the foundation layer, because the layout's
/// own refusal names it and a layer below `refs` cannot read `refs`; `refs::SOUND_COPY` and `way_out::SOUND_COPY` are this value.
pub(crate) const SOUND_COPY: &str = "restore a sound copy of the sealed history: `prikk setup <new-dir>`, then, in \
<new-dir>, `prikk archive verify <backup>` and `prikk archive import <backup> --adopt` (or `prikk bundle \
import --input <bundle>` for one branch); the key that sealed the history must be adopted in <new-dir> \
(`archive verify` reports it). Only sealed history travels in a backup: a commit still waiting for a \
`prikk seal` is made again there";

/// **The way out of a damaged queue, which a bundle makes whole first** (0.73.0): where the queue of an active session is damaged, no command repairs it in place, and the sealed history is not affected.
/// `prikk bundle export --ref <branch>` reads the sealed history and works there (it is the one backup a damaged queue leaves a person who made none), so it is named before the new repository.
/// The files of the worktree are untouched, and work that was queued and never sealed is committed again from them.
pub(crate) fn queue_sound_copy() -> String {
    format!(
        "make a bundle of each branch here first, while the sealed history reads (`prikk bundle export --ref <branch> --output <file>`; `prikk branch list` names the branches), then {SOUND_COPY}. \
         The files of the worktree are untouched"
    )
}

/// What `.prikk/FORMAT` holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MarkerState {
    /// There is no file.
    Absent,
    /// The file holds no byte.
    Empty,
    /// The file holds a well-formed marker: a format, or a number this binary does not read (**a newer prikk's repository: never touched**).
    Written,
    /// The file holds bytes that are no well-formed marker (`x`, ` 8`, `8\r`, or `8` without its newline): **a lost marker whose number is not known** (0.61.0
    /// release prep P4). `prikk format upgrade` restores it as it restores an absent or an empty one.
    Damaged,
    /// A well-formed marker for format 6, 7 or 8 **beside a chain, witness or anchor that holds something** (0.64.0, A1): no format below 9 writes there, so the marker does
    /// not match the repository. A lost marker: read as the number it holds, it would adopt a key the chain removed.
    Contradicted,
}

impl MarkerState {
    pub(crate) const fn is_lost(self) -> bool {
        matches!(
            self,
            Self::Absent | Self::Empty | Self::Damaged | Self::Contradicted
        )
    }

    const fn words(self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Empty => "empty",
            Self::Written => "written",
            Self::Damaged => "damaged",
            Self::Contradicted => "contradicted",
        }
    }
}

/// What the marker's bytes (`None`: no file) say about whether it is lost.
pub(super) fn state_of(bytes: Option<&[u8]>) -> MarkerState {
    match bytes {
        None => MarkerState::Absent,
        Some([]) => MarkerState::Empty,
        Some(bytes) if super::format_marker::is_damaged(bytes) => MarkerState::Damaged,
        Some(_) => MarkerState::Written,
    }
}

/// Whether the marker's bytes name a format below 9, which has no trust chain.
fn is_below_the_chain(marker: &[u8]) -> bool {
    matches!(
        marker,
        super::FORMAT_6_VERSION | super::FORMAT_7_VERSION | super::FORMAT_8_VERSION
    )
}

/// Which of the chain, its witness and its anchor hold at least one byte. **Any byte counts,** a record that does not read included: nothing below format 9 writes these
/// files, and a damaged first record must not let the marker be believed.
fn trust_files_holding_something(root: &MutationRoot) -> Result<Vec<&'static str>> {
    let mut held = Vec::new();
    for relative in super::trust_paths::TRUST_RECORD_FILES {
        if read_file_range_if_exists(root, Path::new(relative), 0, 1)?
            .is_some_and(|bytes| !bytes.is_empty())
        {
            held.push(relative);
        }
    }
    Ok(held)
}

/// **The marker's bytes and what they say, judged against the repository** (0.64.0, A1): the one question every reader of the marker's number asks. The trust files are
/// read only below format 9. The marker is read again after them: a `format upgrade` and then a trust change running meanwhile write the marker first and the record after,
/// so a contradiction is reported only for a marker that did not move.
pub(super) fn read_marker(root: &MutationRoot) -> Result<(Option<Vec<u8>>, MarkerState)> {
    let mut bytes = read_file_if_exists(root, Path::new("FORMAT"))?;
    loop {
        let state = state_of(bytes.as_deref());
        if state != MarkerState::Written
            || !bytes.as_deref().is_some_and(is_below_the_chain)
            || trust_files_holding_something(root)?.is_empty()
        {
            return Ok((bytes, state));
        }
        let again = read_file_if_exists(root, Path::new("FORMAT"))?;
        if again == bytes {
            return Ok((bytes, MarkerState::Contradicted));
        }
        bytes = again;
    }
}

/// Read what the marker holds, one byte at most (a regular file only: a directory or link where it should be is read as written, and refused by the
/// format read as it always was).
pub(super) fn marker_state(root: &MutationRoot) -> Result<MarkerState> {
    Ok(
        match read_file_range_if_exists(root, Path::new("FORMAT"), 0, 1)? {
            None => MarkerState::Absent,
            Some(bytes) if bytes.is_empty() => MarkerState::Empty,
            // Present: read it whole (a marker is a few bytes) to say whether it is well-formed. A directory or link where it should be is refused here, as the
            // format read always refused it.
            Some(_) => read_marker(root)?.1,
        },
    )
}

impl RepositoryLayout {
    /// [`Self::lost_marker_refusal`] as **`init`** words it (0.60.0 J-1c2). `init` that finds no marker over a state that is not a killed `init`'s cannot tell
    /// a repository that lost its marker from one **another `init` is making right now** (that `init` has created names and not yet renamed its marker into
    /// place), so the sentence gives both branches, each true in its own state, and then today's way out unchanged. No other command's sentence changes:
    /// no `init` is in question there.
    ///
    /// **The killed-`init` sentence too** (0.64.0 Series 2f I0). `init` asks for a refusal only after finding the state **not** a killed `init`'s, and the
    /// sentence is chosen by looking again. Where the second look finds a killed `init`'s state, another `init` was writing between the two: told alone that
    /// an `init` did not finish, its loser was told that while one was running.
    pub(crate) fn lost_marker_refusal_for_init(&self, state: MarkerState) -> Result<PrikkError> {
        if matches!(state, MarkerState::Damaged | MarkerState::Contradicted) {
            // No `init` writes a damaged marker (it renames a whole one into place), so there is no other `init` to wait for.
            return self.lost_marker_refusal(state);
        }
        let both = |message: String| {
            format!(
                "if another `prikk init` is creating this repository now, run `prikk init` again when it has finished; if none is, {message}"
            )
        };
        Ok(match self.lost_marker_refusal(state)? {
            PrikkError::Integrity(message) => PrikkError::Integrity(both(message)),
            PrikkError::Precondition(message) => PrikkError::Precondition(both(message)),
            other => other,
        })
    }

    /// The refusal for a lost marker: the sentence of the state `.prikk` is in. Every command that opens a layout prints it.
    pub(crate) fn lost_marker_refusal(&self, state: MarkerState) -> Result<PrikkError> {
        let words = state.words();
        if state == MarkerState::Contradicted {
            let held = read_file_if_exists(self.repository_mutation_root(), Path::new("FORMAT"))?
                .unwrap_or_default();
            let files: Vec<String> =
                trust_files_holding_something(self.repository_mutation_root())?
                    .iter()
                    .map(|file| format!("`.prikk/{file}`"))
                    .collect();
            return Ok(super::format_marker::contradicted_marker_error(
                &held, &files,
            ));
        }
        if state == MarkerState::Damaged && !self.holds_only_a_killed_inits_state()? {
            let held = read_file_if_exists(self.repository_mutation_root(), Path::new("FORMAT"))?
                .unwrap_or_default();
            return Ok(super::format_marker::damaged_marker_error(&held));
        }
        Ok(if self.holds_only_a_killed_inits_state()? {
            PrikkError::Precondition(format!(
                "the format marker .prikk/FORMAT is {words}: an `init` did not finish here: `prikk init` finishes it"
            ))
        } else {
            PrikkError::Integrity(format!(
                "the format marker is lost (.prikk/FORMAT is {words}): \
                 `prikk format upgrade` verifies the repository and writes format 9, format 10 where the chain's anchor (`.prikk/anchor/trust.container`) is there, format 11 where the chain holds a record that moves a retired key's point earlier, or format 12 where it holds a retirement of an AUTHOR key; or {SOUND_COPY}"
            ))
        })
    }
}

impl RepositoryLayout {
    /// This layout standing for `format` instead of the one it opened as: for **`prikk format upgrade` over a lost marker** (0.69.0 Series 5, D3), which opens as format 9 and must
    /// judge a chain that holds a record only format 11 reads (a retired key's point moved earlier) as format 11, where it would read that record as damage. The marker is not
    /// touched; `marker_is_lost` stays as it was, so nothing else reads the marker as written.
    #[must_use]
    pub(crate) fn standing_for(&self, format: super::RepositoryFormat) -> Self {
        let mut standing = self.clone();
        standing.format = format;
        standing
    }
}

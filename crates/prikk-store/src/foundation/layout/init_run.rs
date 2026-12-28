//! `RepositoryLayout::init` and `init_at_format` (split out of `layout.rs`, which the 1,200-line limit holds; 0.62.0 Series 1).
//!
//! **`init` makes format 10 and keeps an existing repository's own format. `init_at_format` makes the asked one**, 8, 9 or 10 (the two previous formats and this prikk's: planeter's
//! delivery replaces a live repository by a fresh stage and wants it at the live repository's format, so that an older prikk can still open it). **Asked a format, `init`
//! over an existing repository of another is refused before it writes anything**; the same format is the no-op `init` over a repository always was.

use std::path::{Path, PathBuf};

use prikk_error::{PrikkError, RefusalKind, Result};

use super::format_marker::{marker_number, unsupported_format_marker};
use super::{
    CURRENT_FORMAT_VERSION, FORMAT_6_VERSION, FORMAT_7_VERSION, FORMAT_8_VERSION, FORMAT_9_VERSION,
    FORMAT_11_VERSION, FORMAT_12_VERSION, REPO_DIR, RepositoryFormat, RepositoryLayout,
    create_empty_file_once, init_set, lost_marker, refuse_a_prikk_that_is_not_a_directory,
};
use crate::foundation::fsutil::{
    MutationRoot, ensure_directory_required, read_file_if_exists, read_file_range_if_exists,
    write_file_atomically,
};

/// The refusal id of `init --repository-format N` over a repository of another format.
pub(crate) const REPOSITORY_FORMAT_MISMATCH: &str = "repository-format-mismatch";

/// The refusal for an asked format that is not the repository's: it says what the repository is, and the one way on that exists.
fn format_mismatch(root: &Path, held: &[u8], asked: &[u8]) -> PrikkError {
    // Both markers are ones `open` reads (the held one passed the check before the creation loop; the asked one is in `INIT_MARKERS`), so the 0 is never printed.
    let (held, asked) = (
        marker_number(held).unwrap_or(0),
        marker_number(asked).unwrap_or(0),
    );
    // From format 10 (and from 11, which `init` cannot ask for): no command moves a repository to an older format, and `format upgrade` moves nothing from 11 to 10 (0.69.0 Series 5, D4).
    let way = if held >= 10 {
        "no command moves a repository to an older format".to_string()
    } else if asked == 10 {
        "`prikk format upgrade` moves it to format 10 (prikk 0.62.0 and earlier cannot open format 10)".to_string()
    } else {
        format!(
            "`prikk format upgrade` moves a format-{held} repository to format 10, and no command moves one to format {asked}"
        )
    };
    PrikkError::Refusal {
        kind: RefusalKind::Named {
            id: REPOSITORY_FORMAT_MISMATCH,
        },
        message: format!(
            "the repository at {} is format {held}, and `init --repository-format {asked}` does not change a repository's format: {way}. Nothing was written",
            root.join(REPO_DIR).display()
        ),
    }
}

impl RepositoryLayout {
    /// Initialize a repository layout on disk: **format 10**; an existing repository keeps its own format.
    pub fn init(root: impl Into<PathBuf>) -> Result<Self> {
        Self::init_asking(root.into(), None)
    }

    /// Initialize a repository layout on disk **at the asked format**, 8, 9 or 10. Over an existing repository of the same format it is the no-op `init` always was; over
    /// one of another format it refuses (`repository-format-mismatch`), writing nothing.
    ///
    /// # Errors
    /// [`PrikkError::Precondition`] for any format but 8, 9 and 10 (6 and 7 are not offered: every prikk that reads them reads 8); the refusal above; `init`'s own errors.
    pub fn init_at_format(root: impl Into<PathBuf>, format: u32) -> Result<Self> {
        let Some(marker) = init_set::init_marker_for(format) else {
            return Err(PrikkError::Precondition(format!(
                "`init` makes format 8, 9 or 10, and {format} is none of them"
            )));
        };
        Self::init_asking(root.into(), Some(marker))
    }

    fn init_asking(root: PathBuf, asked: Option<&'static [u8]>) -> Result<Self> {
        let prikk_dir = root.join(REPO_DIR);
        refuse_a_prikk_that_is_not_a_directory(&prikk_dir)?;
        let worktree_mutation = MutationRoot::open(&root)?
            .observing_modes()
            .with_writer_token(crate::lock_holder::writer_token());
        let repository_mutation = worktree_mutation
            .ensure_root(Path::new(REPO_DIR))?
            .with_writer_token(crate::lock_holder::writer_token());
        let state = lost_marker::marker_state(&repository_mutation)?;
        let existing = if state.is_lost() {
            None
        } else {
            read_file_if_exists(&repository_mutation, Path::new("FORMAT"))?
        };
        if let Some(version) = &existing {
            if version.as_slice() != CURRENT_FORMAT_VERSION
                && version.as_slice() != FORMAT_12_VERSION
                && version.as_slice() != FORMAT_11_VERSION
                && version.as_slice() != FORMAT_9_VERSION
                && version.as_slice() != FORMAT_8_VERSION
                && version.as_slice() != FORMAT_7_VERSION
                && version.as_slice() != FORMAT_6_VERSION
            {
                // RFC 102 Stage 3, design-v1.md §12.1: this refusal inherited the format-2 -> 3 bump;
                // Stage 4 carried it forward for format-3 -> 4, Stage 5 did the same for format-4 ->
                // 5, and Stage 6 does it again for format-5 -> 6 (design-v1.md §15.6). Audited, not
                // just the constant swapped: unlike `read_repository_format`'s own rejection (reached
                // via `open`), this fires only on a redundant `init` against an already-initialized
                // repository of some other format, so it stays terse and points at `open` (any other
                // command) for the detailed migration message rather than duplicating it here.
                // 0.71.0 round 1 fix 1.5: **a well-formed number this prikk does not read is `unsupported-repository-format`** (a newer prikk's repository, never touched), as every other command says; *damaged* is a
                // claim this does not know. Anything that is not a number is still the refusal below, which says it is none of the formats it reads.
                if matches!(
                    unsupported_format_marker(version),
                    PrikkError::UnsupportedRepositoryFormat(_)
                ) {
                    return Err(unsupported_format_marker(version));
                }
                return Err(PrikkError::Integrity(
                    "refusing to initialize an existing Prikk repository that is none of formats 6, \
                     7, 8, 9, 10, 11 and 12 (open it with any other command for a detailed unsupported-format \
                     message)"
                        .to_string(),
                ));
            }
        }
        // 0.62.0 Series 1: **asked a format, `init` over an existing repository of another is refused before anything is written** (before the creation loop below: it
        // creates any entry that is missing, so a refusal after it would have written). The same format is the no-op it always was; no flag keeps the repository's own.
        if let (Some(held), Some(asked)) = (&existing, asked) {
            if held.as_slice() != asked {
                return Err(format_mismatch(&root, held, asked));
            }
        }
        // An existing repository keeps its own format — re-running `init` never upgrades one (RFC 156
        // §5b: the upgrade is explicit). A new one is created at the asked format (8, 9 or 10), and at 10 when none is asked.
        let format = if existing.as_deref() == Some(FORMAT_6_VERSION) {
            RepositoryFormat::CurrentV6
        } else if existing.as_deref() == Some(FORMAT_7_VERSION) {
            RepositoryFormat::V7
        } else if existing.as_deref() == Some(FORMAT_8_VERSION)
            || (existing.is_none() && asked == Some(FORMAT_8_VERSION))
        {
            RepositoryFormat::V8
        } else if existing.as_deref() == Some(FORMAT_9_VERSION)
            || (existing.is_none() && asked == Some(FORMAT_9_VERSION))
        {
            RepositoryFormat::V9
        } else if existing.as_deref() == Some(FORMAT_12_VERSION) {
            RepositoryFormat::V12
        } else if existing.as_deref() == Some(FORMAT_11_VERSION) {
            RepositoryFormat::V11
        } else {
            RepositoryFormat::V10
        };
        let layout = Self {
            root,
            prikk_dir,
            worktree_mutation,
            repository_mutation,
            format,
            marker_lost: false,
        };
        // 0.59.0 step K4: `init` never labels a repository it did not make. An absent or empty marker over anything but what a killed `init` leaves is
        // a repository whose format number is lost, and `prikk format upgrade` is the verb that proves it and writes the marker. Nothing is written first.
        if state.is_lost() && !layout.holds_only_a_killed_inits_state()? {
            return Err(layout.lost_marker_refusal_for_init(state)?);
        }
        // Every name `init` creates is one entry of `init_entries`, in the order it is created (`init_set.rs`): that list is also what the question above
        // reads, so the two cannot drift. Each is created once and never clobbered: a missing file and an idempotent re-`init` on an already-initialized
        // repository must not overwrite either (RFC 102 Stage 1). Every file is allocated here and nowhere else (RFC 102 Stage 3 acceptance criterion 1;
        // Stage 4's ref-log and pointer-index containers; Stage 6's compaction targets; DC-53's author-key container: a repository initialized before any
        // of them simply has no such file and reads it as empty). The current-branch pointer is `heads/main` (RFC 151 §2.1), only when absent: a
        // re-`init` never moves a branch someone switched to.
        for entry in layout.init_entries()? {
            match entry {
                init_set::InitEntry::Directory(dir) => {
                    ensure_directory_required(layout.repository_mutation_root(), &dir)?;
                }
                init_set::InitEntry::File { path, bytes: [] } => {
                    create_empty_file_once(&layout, &layout.prikk_dir.join(path))?;
                }
                init_set::InitEntry::File { path, bytes } => {
                    // 0.63.0 Series 3 D2: **written whole**, through a temporary file and a rename, as the marker is (K4): create-then-write left an EMPTY pointer when a kill
                    // fell between the two, which `verify` and `doctor` pass and `commit` refuses, and no command cleared. A kill now leaves no file or the whole file (and
                    // at most a `current-branch.tmp.*`, which the killed-`init` question accepts). **A pointer that is there is never touched, with one exception:** an EMPTY
                    // one, in a repository that holds nothing but what `init` makes (and the worktree record the CLI's `init` makes after it), is a killed `init`'s (0.62.0
                    // and earlier left it, and a rerun then said it had finished), and is completed. **Keys adopted does not matter** (D2.3 B): `prikk setup` says "setup finishes it", and a
                    // repository with a key, no published ref, nothing queued and no switch marker holds no history. Anything else, a branch someone switched to included, is left as it is.
                    let held =
                        read_file_range_if_exists(layout.repository_mutation_root(), &path, 0, 1)?;
                    let is_empty = held.as_ref().is_some_and(Vec::is_empty);
                    if held.is_none() || (is_empty && layout.holds_no_history_yet()?) {
                        write_file_atomically(layout.repository_mutation_root(), &path, bytes)?;
                    }
                }
            }
        }
        // RFC 102 Stage 5, design-v1.md §14.2: written last, once every container/marker/WAL name above is confirmed present. `FORMAT`'s presence is what
        // certifies `init` completed: written first, a crash between it and the containers left a repository that read as a valid, empty one with every
        // container absent, and nothing detected it. Written last, an interrupted `init` leaves it absent, a re-`init` re-enters this body, and every
        // creation above is idempotent.
        //
        // 0.59.0 step K4: through a temporary file and a rename, not `create_exclusive` (create, then write). A kill between the create and the write
        // left an EMPTY marker, which every command refused and none could clear (`real_kill_sweep`, ordinal 221 of 228). Now a kill leaves the old marker
        // (none) or the new, and at most a `FORMAT.tmp.*` that the question above accepts. **Nothing else writes the marker while this runs:** no other
        // command opens a repository whose marker is lost (`new` refuses), `prikk format upgrade` writes it only over a POPULATED repository and `init`
        // only over an unpopulated one, and a second `init` writes the same two bytes through its own temporary, so a rename over an `init`'s rename is
        // the same file. The rename replaces the empty marker of a killed pre-0.59.0 `init`.
        if lost_marker::marker_state(layout.repository_mutation_root())?.is_lost() {
            write_file_atomically(
                layout.repository_mutation_root(),
                Path::new("FORMAT"),
                asked.unwrap_or(CURRENT_FORMAT_VERSION),
            )?;
        }
        Ok(layout)
    }
}

#[cfg(test)]
#[path = "init_run/tests.rs"]
mod tests;

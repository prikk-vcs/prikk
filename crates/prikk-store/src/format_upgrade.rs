//! `prikk format upgrade`: move a format-6, 7, 8 or 9 repository to the current format, 10, in place
//! (RFC 156 §5b; RFC 114 §5.2a; 0.57.0 Unicode repository paths; 0.61.0 the trust chain; 0.63.0 the trust anchor).
//!
//! Format 7 is format 6 plus "an id may hold several records; the last is authoritative"; format 8 is
//! format 7 plus "a repository path may be non-ASCII"; format 9 is format 8 plus "a trust change is a
//! record appended to `trust/transitions.container`". Nothing stored differs between them, so the
//! upgrade **carries everything by moving nothing**: it proves the repository verifies, then changes
//! the one-line `FORMAT` marker, in one step from any older format. **It writes the chain's anchor (`anchor/trust.container`), the chain's witness when there is none, the marker
//! and, through the verification it runs, the replay-verified cache (`cache/replay-verified-blocks.v1`); it writes no chain record and creates no chain container** (RFC 172 §6:
//! the chain begins with the first trust change after it; §11.3: the anchor is made from the chain the derivation accepted, **before** the marker, so that no format-10 marker
//! is ever written over a repository without one). It is explicit and never automatic, idempotent on format 10, and has no inverse — there is no downgrade.
//!
//! **The lock.** `ActiveLock`, held from reading the marker through writing it: every writer that can
//! store objects under this repository's author or maintainer keys — `commit`, `seal`, `merge`,
//! `sync accept`/`seal`, `bundle import`, `rollback-draft` — takes it, so none runs between the
//! verification and the marker change. Writers that take only ref locks (`branch create`, `tag create`)
//! write nothing a format-6 repository could not already hold, so they cannot invalidate what was
//! verified.

use std::path::{Path, PathBuf};

use prikk_error::{PrikkError, Result};

use crate::foundation::fsutil::{overwrite_in_place_required, write_file_atomically};
use crate::foundation::layout::{
    CURRENT_FORMAT_VERSION, DEFAULT_ACTIVE_NAME, FORMAT_9_VERSION, FORMAT_11_VERSION,
    FORMAT_12_VERSION, LockableContainer, RepositoryFormat, RepositoryLayout, SOUND_COPY,
};
use crate::lock::{ActiveLock, acquire_container_locks};
use crate::trust_chain::anchor::{anchor_file_exists, level_a_far_behind_anchor};
use crate::trust_chain::container::damaged_chain_error;
use crate::trust_chain::witness::{absent_detail as witness_absent_detail, witness_file_exists};
use crate::verify::{RepositoryVerification, verify_repository};

/// What a lost-marker restore wrote in the chain's anchor when it brought it level (0.64.0): the whole records the anchor held before and holds now.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnchorLevelled {
    /// The whole records the anchor held.
    pub from: usize,
    /// The whole records it holds now: the chain's length.
    pub to: usize,
}

/// How far `prikk format upgrade` moves a repository. **Format 11 is entered on demand and never by habit** (the owner's ruling, 2026-12-16): a plain upgrade stops at 10, which every
/// prikk from 0.63.0 reads, and `--to 11` moves a repository to the format that can record a retired key's point moved earlier (and that a prikk older than 0.69.0 refuses at open).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatTarget {
    /// Format 10, the format `init` makes.
    Current,
    /// Format 11 (`--to 11`).
    Eleven,
    /// Format 12 (`--to 12`, 0.72.0): the format that can retire an AUTHOR key (and that a prikk older than 0.72.0 refuses at open).
    Twelve,
}

impl FormatTarget {
    const fn format(self) -> RepositoryFormat {
        match self {
            Self::Current => RepositoryFormat::V10,
            Self::Eleven => RepositoryFormat::V11,
            Self::Twelve => RepositoryFormat::V12,
        }
    }

    const fn marker(self) -> &'static [u8] {
        match self {
            Self::Current => CURRENT_FORMAT_VERSION,
            Self::Eleven => FORMAT_11_VERSION,
            Self::Twelve => FORMAT_12_VERSION,
        }
    }
}

/// What `prikk format upgrade` did.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatUpgradeOutcome {
    /// The repository was already at the current format; nothing was written.
    AlreadyCurrent {
        /// The format it is at.
        format: u32,
    },
    /// The marker was lost (absent, empty or damaged) on a populated repository, and is written again: the repository verified, and it is format 11 now where the chain holds a record that moves a retired key's point earlier (0.69.0), format 10 where the
    /// chain's anchor (`anchor/trust.container`) is there, 9 where it is not (0.63.0). The number it held is not known, so none is claimed (0.59.0 step K4).
    MarkerRestored {
        /// The format it is at now.
        to: u32,
        /// What the restore wrote in the chain's anchor (0.64.0): `Some` where the anchor was more than one record behind the chain and was brought level, `None` where
        /// the restore did not write the anchor.
        anchor: Option<AnchorLevelled>,
    },
    /// **`--to 11` over a lost marker (0.69.0 Series 5b, F1):** the marker was restored (as `restored_to`: 10 where the chain's anchor is there, 9 where it is not) and the repository then
    /// moved to `to` in the same run.
    MarkerRestoredThenUpgraded {
        /// The format the restore wrote.
        restored_to: u32,
        /// What the restore wrote in the chain's anchor, as in [`FormatUpgradeOutcome::MarkerRestored`].
        anchor: Option<AnchorLevelled>,
        /// The format it is at now.
        to: u32,
        /// As in [`FormatUpgradeOutcome::Upgraded`]: the move to `to` made the log of work taken back in this run.
        wrote_unaccepted_log: bool,
    },
    /// The marker was changed.
    Upgraded {
        /// The format it was at.
        from: u32,
        /// The format it is at now.
        to: u32,
        /// **0.72.0: a move to 12 made `.prikk/unaccepted.container` in this run** (the empty log of work taken back). `false` for every other move, and for a move to 12 that found the
        /// empty log of a stopped upgrade already there (it did not make it).
        wrote_unaccepted_log: bool,
    },
}

/// Upgrade `layout`'s repository to the current format (10), from 6, 7, 8 or 9.
///
/// `verdict` decides whether the verification passed. It is the caller's, not a second definition here:
/// the CLI passes `prikk verify`'s own blocking-condition declaration, so an upgrade passes exactly when
/// `prikk verify` would exit 0. It returns the reason a failing verification fails.
///
/// Refuses, writing nothing, when the lock is held, the marker is not 6, 7, 8, 9 or 10, or the verification
/// does not pass.
pub fn upgrade_repository_format(
    layout: &RepositoryLayout,
    verdict: impl FnOnce(&RepositoryVerification) -> std::result::Result<(), String>,
) -> Result<FormatUpgradeOutcome> {
    // One verdict for every path: a lost marker over a chain that holds a format-11 record is judged by the verdict for 11 (D3), and a caller of this entry gave only the one.
    let verdict = std::cell::RefCell::new(Some(verdict));
    let once = |report: &RepositoryVerification| {
        verdict
            .borrow_mut()
            .take()
            .map_or(Ok(()), |verdict| verdict(report))
    };
    upgrade_repository_format_to(layout, FormatTarget::Current, once, once)
}

/// [`upgrade_repository_format`] to the asked target: **`--to 11` moves a repository of format 6 to 10 (and a format-10 one) to format 11**, by the same steps (the repository
/// must verify; the anchor is seeded where there is none; the marker is written last). Format 11 is never left.
///
/// **`verdict_for_eleven` (0.69.0 Series 1d, F1) is the verdict for the move to 11** (`verdict` stays the one for 10 and for a lost marker's restore): a step whose only effect is to let
/// trust be removed does not wait on findings about what keys signed, because such a finding cannot make a move unsafe. The caller declares which conditions it does not wait on;
/// the chain's own checks (the derivation, the held anchor, the seeding) are not the caller's and stay.
///
/// # Errors
/// As [`upgrade_repository_format`].
pub fn upgrade_repository_format_to(
    layout: &RepositoryLayout,
    target: FormatTarget,
    verdict: impl FnOnce(&RepositoryVerification) -> std::result::Result<(), String>,
    verdict_for_eleven: impl FnOnce(&RepositoryVerification) -> std::result::Result<(), String>,
) -> Result<FormatUpgradeOutcome> {
    let _lock = ActiveLock::acquire_for_write(layout, DEFAULT_ACTIVE_NAME)?;
    // The marker as it is now, under the lock — not as it was when `layout` was opened.
    let current = RepositoryLayout::open_allowing_lost_marker(layout.root().to_path_buf())?;
    if current.marker_is_lost() {
        // **`--to 11` over a lost marker ends at 11** (0.69.0 Series 5b, F1): the restore is right (a chain without a move-earlier record holds the same bytes in 10 and in 11), but the
        // command was asked for 11, so it goes on in the same run, under the same lock, and the outcome says both. The verdict for 11 is shared: the restore uses it only where the chain
        // already is format 11 (then there is nothing to go on to), and the move uses it otherwise.
        let for_eleven = std::cell::RefCell::new(Some(verdict_for_eleven));
        let shared = |report: &RepositoryVerification| {
            for_eleven
                .borrow_mut()
                .take()
                .map_or(Ok(()), |verdict| verdict(report))
        };
        let restored = restore_lost_marker(&current, verdict, shared)?;
        let FormatUpgradeOutcome::MarkerRestored { to, anchor } = restored else {
            return Ok(restored);
        };
        if target == FormatTarget::Current || to >= target.format().number() {
            return Ok(restored);
        }
        let reopened = RepositoryLayout::open(layout.root().to_path_buf())?;
        let moved = move_a_marked_repository(
            &reopened,
            target,
            |_: &RepositoryVerification| Ok(()),
            |report: &RepositoryVerification| {
                for_eleven
                    .borrow_mut()
                    .take()
                    .map_or(Ok(()), |verdict| verdict(report))
            },
        )?;
        return Ok(match moved {
            FormatUpgradeOutcome::Upgraded {
                from,
                to: moved_to,
                wrote_unaccepted_log,
            } => FormatUpgradeOutcome::MarkerRestoredThenUpgraded {
                restored_to: from,
                anchor,
                to: moved_to,
                wrote_unaccepted_log,
            },
            other => other,
        });
    }
    move_a_marked_repository(&current, target, verdict, verdict_for_eleven)
}

/// The move of a repository whose marker is there (the body of [`upgrade_repository_format_to`] after its lost-marker branch), under the caller's active lock.
fn move_a_marked_repository(
    current: &RepositoryLayout,
    target: FormatTarget,
    verdict: impl FnOnce(&RepositoryVerification) -> std::result::Result<(), String>,
    verdict_for_eleven: impl FnOnce(&RepositoryVerification) -> std::result::Result<(), String>,
) -> Result<FormatUpgradeOutcome> {
    let from = match current.format() {
        // A format never goes down: 12 is 11 and more, so `--to 11` and a plain upgrade of a format-12 repository are *already current*; `--to 12` of 11 moves.
        RepositoryFormat::V12 => {
            return Ok(FormatUpgradeOutcome::AlreadyCurrent {
                format: RepositoryFormat::V12.number(),
            });
        }
        RepositoryFormat::V11 if target != FormatTarget::Twelve => {
            return Ok(FormatUpgradeOutcome::AlreadyCurrent {
                format: RepositoryFormat::V11.number(),
            });
        }
        RepositoryFormat::V10 if target == FormatTarget::Current => {
            return Ok(FormatUpgradeOutcome::AlreadyCurrent {
                format: RepositoryFormat::V10.number(),
            });
        }
        older @ (RepositoryFormat::CurrentV6
        | RepositoryFormat::V7
        | RepositoryFormat::V8
        | RepositoryFormat::V9
        | RepositoryFormat::V10
        | RepositoryFormat::V11) => older.number(),
    };

    // **Before anything is written** (0.63.0 Series 2b, review F1): an anchor file already there is held to the chain, because the seeding below replaces it whole.
    hold_an_existing_anchor_to_the_chain(current)?;

    let mut report = verify_repository(current)?;
    // **0.73.0: no move of the marker counts a log that contradicts it.** The move to 12 is its way out; a move to 9, 10 or 11 is what the marker's own damage names (`prikk format upgrade`), and
    // refusing it over the log would send a person round in a circle. Whatever the log holds, it is kept as it is, and the command says what comes next (`unaccepted_log_way_out_in`).
    leave_out_the_log_of_work_taken_back(&mut report);
    let judged = if target != FormatTarget::Current {
        verdict_for_eleven(&report)
    } else {
        verdict(&report)
    };
    judged.map_err(|reason| {
        PrikkError::Precondition(format!(
            "refusing to upgrade the repository format: verification did not pass ({reason}); run \
             `prikk verify`, fix what it reports, then upgrade -- nothing was changed"
        ))
    })?;

    // **The anchor first, the marker last** (RFC 172 §11.3): a kill before the anchor's rename leaves the repository as it was, format 9 or below; after it and before the
    // marker, a format-9 repository that holds an anchor file (which 0.62.0 ignores: measured), and the run again completes it.
    seed_the_anchor(current)?;

    // **0.72.0: the log of work taken back is made empty before the marker moves to 12**, so that at 12 a missing log is damage and never an empty one. A kill between the log and the
    // marker leaves a sound repository of the old format with an empty file beside it, which every command (and an older prikk) reads past; the run again finishes the move.
    let wrote_unaccepted_log = if target == FormatTarget::Twelve {
        crate::unaccepted_log::create_empty_if_absent(current)?
    } else {
        false
    };

    #[cfg(test)]
    if let Some(change) = BEFORE_MARKER_WRITE.with(|slot| slot.borrow_mut().take()) {
        change();
    }

    // RFC 168 §3.3: the marker is overwritten in place and flushed, never renamed, so a later format-10 write cannot outlive a marker that reverts. **From 6, 7, 8 or 9 to 10 it is
    // not one byte any more** (`10\n` over `9\n`): one three-byte write at offset 0, which the file grows into (two bytes to three). **A process killed around it leaves the old
    // marker or the new**, because one `write` call is not interrupted part way. **A power cut may leave `10` without its newline** (the data persisted, the file's new size did not):
    // that reads as a damaged marker, and the lost-marker path above restores it as 10, the anchor being there already (after holding it to the chain, review F1); the store test
    // `a_marker_that_reads_10_without_its_newline_is_restored_as_10` holds that sequence. The ruling (in place, not renamed) stands.
    overwrite_in_place_required(
        current.repository_mutation_root(),
        Path::new("FORMAT"),
        0,
        target.marker(),
    )?;
    let upgraded = RepositoryLayout::open(current.root().to_path_buf())?;
    if upgraded.format() != target.format() {
        return Err(PrikkError::Integrity(format!(
            "the format marker was written but reads format {} afterwards",
            upgraded.format().number()
        )));
    }
    Ok(FormatUpgradeOutcome::Upgraded {
        from,
        to: target.format().number(),
        wrote_unaccepted_log,
    })
}

/// **The verification an upgrade to 12 or a restore of the marker judges does not count the log of work taken back** (0.73.0): a log that holds a byte under a marker below 12 is the finding
/// this very command answers, and a log that is damaged at 12 has a way out of its own (`doctor --unaccept-all`), which a restore of the marker must not wait on (no other command clears a lost
/// marker). Nothing else of the report changes, and the log's bytes are never touched.
fn leave_out_the_log_of_work_taken_back(report: &mut RepositoryVerification) {
    for row in &mut report.appended_file_tails {
        if row.label == "unaccepted log" {
            row.interior_damage = None;
        }
    }
}

/// **What is still to be done about the log of work taken back after an upgrade to 12 or a restore of the marker at 12**, in a sentence, or `None` where the log reads sound (0.73.0). The upgrade keeps
/// the log as it is, so a torn end or damage is still there; its own way out is named here, and never "move it aside" (that brings the work taken back here back).
///
/// # Errors
/// The repository does not open.
pub fn unaccepted_log_way_out_in(root: std::path::PathBuf) -> Result<Option<String>> {
    let layout = RepositoryLayout::open(root)?;
    Ok(crate::unaccepted_log::way_out_after_the_upgrade(&layout))
}

/// **What proves format 12 to a lost marker** (0.73.0), so that the sentence of a restore names the reason it used: `(the log of work taken back is there, the chain holds a record that retires an
/// AUTHOR key)`. Both read whatever the marker says, as the restore does.
///
/// # Errors
/// The repository does not open, or a file does not read.
pub fn format_twelve_proofs_in(root: std::path::PathBuf) -> Result<(bool, bool)> {
    let layout = RepositoryLayout::open(root)?;
    Ok((
        crate::unaccepted_log::file_exists(&layout)?,
        crate::trust_chain::chain_holds_author_retirement(&layout)?,
    ))
}

/// The check of [`crate::trust_chain::anchor::require_held_anchor_is_a_prefix_of_the_chain`], under the trust policy container's lock (the writers' second lock), in both of the
/// upgrade's paths and before either writes: the 9 -> 10 upgrade and the lost-marker restore. The lock is released before the verification and taken again by the seeding.
///
/// **Between this check and the seeding, only a writer outside prikk can make the anchor stop being a prefix of the chain (or the chain stop extending it).** Every prikk writer
/// appends to the chain (and the anchor follows), `doctor --repair-tails` cuts only a torn tail, and no lock stops a writer outside prikk, which the seeding's own derivation then
/// meets as any other damage (Series 2b review, ruling 3).
fn hold_an_existing_anchor_to_the_chain(current: &RepositoryLayout) -> Result<()> {
    let _trust_policy_lock = acquire_container_locks(current, &[LockableContainer::TrustPolicy])?;
    crate::trust_chain::anchor::require_held_anchor_is_a_prefix_of_the_chain(current)
}

/// **The anchor an upgrade to format 10 writes** (RFC 172 §11.3), under the writers' two locks (`ActiveLock`, held by the caller, and the trust policy container's): the adopted
/// set is derived first, so a broken chain or witness is refused here and an anchor is never made from one; the witness is completed if the chain is one ahead (a killed trust
/// writer's); the witness is made, empty, if there is none (formats 6, 7 and 8 have none); and the anchor is written whole from the witness's records, **replacing any anchor file
/// already there** (a format-9 repository may hold one from a killed upgrade, after which 0.62.0 may have appended). From 6, 7 and 8 there is no chain, so the anchor is empty.
fn seed_the_anchor(current: &RepositoryLayout) -> Result<()> {
    let _trust_policy_lock = acquire_container_locks(current, &[LockableContainer::TrustPolicy])?;
    crate::trust_chain::derive::derive_trust_set(current)?;
    if current.format().has_trust_chain() {
        crate::trust_chain::witness::complete_witness_before_append(current)?;
    }
    crate::trust_chain::witness::ensure_witness_exists(current)?;
    let witness = crate::trust_chain::witness::replay_witness(current)?;
    crate::trust_chain::anchor::write_anchor_whole(current, &witness.items)
}

/// `prikk format upgrade` over a marker that is absent, empty or damaged on a **populated** repository (0.59.0 step K4; an unpopulated `.prikk` is an `init` that did
/// not finish, and opening it refuses naming `prikk init`). The earlier number is lost, so none is claimed: the repository must verify, and the marker is written as
///
/// - **format 11 where the chain holds a record that moves a retired key's point earlier** (0.69.0, D3): only format 11 holds it, so the chain proves the format, and the body
///   checks this first, judging the repository as 11 and by the verdict for the move to 11;
/// - **format 10 where the chain's anchor is there**, whatever it holds (0.63.0). Writing 9 over it would stop the anchor being read: the anchor is held to the chain at 10
///   only, so a lost marker and then this command would have turned it off, and an older copy of `trust/` restored after would adopt a removed key again without a word;
/// - **format 9 where there is none**, which holds everything formats 6, 7 and 8 hold. A format-10 repository that lost its anchor as well reads this way, and nothing here
///   can tell: the command says so.
///
/// Before 10 is written the repository is held to what format 10 asks beyond 9: the anchor is a prefix of the chain, the witness is there, and an anchor more than one record
/// behind the chain (an upgrade stopped after the anchor's rename, then an older writer) is brought level. Written through a temporary file and a rename, because there is no
/// marker to overwrite: a kill leaves the marker lost as it was, or the new one, never a part of it.
fn restore_lost_marker(
    current: &RepositoryLayout,
    verdict: impl FnOnce(&RepositoryVerification) -> std::result::Result<(), String>,
    verdict_for_eleven: impl FnOnce(&RepositoryVerification) -> std::result::Result<(), String>,
) -> Result<FormatUpgradeOutcome> {
    let anchored = anchor_file_exists(current)?;
    // **A chain that holds a record only format 11 reads (a retired key's point moved earlier) is format 11, whatever the lost marker held** (0.69.0 Series 5, D3): the chain proves it. A
    // lost marker opens as format 9, where that record reads as damage, so the repository is **judged as format 11** from here on, and by the verdict for the move to 11: the state a
    // move leaves often holds findings of what keys signed after the new point, and a restore that waited on them could never run (no other command clears a lost marker).
    // 0.72.0: **the log of work taken back is made only for format 12** (`format upgrade --to 12` makes it before the marker moves), so its file proves 12 as a retirement record does:
    // a restore that wrote 10 over it would read a log that was never meant to be ignored, and bring back work that was taken back.
    let holds_twelve = anchored
        && (crate::unaccepted_log::file_exists(current)?
            || crate::trust_chain::chain_holds_author_retirement(current)?);
    let holds_eleven =
        holds_twelve || (anchored && crate::trust_chain::chain_holds_move_earlier(current)?);
    let judged_as = if holds_twelve {
        // A chain that holds a record that retires an AUTHOR key is format 12's alone (0.72.0), as a move-earlier record is 11's: the chain proves the format.
        current.standing_for(RepositoryFormat::V12)
    } else if holds_eleven {
        current.standing_for(RepositoryFormat::V11)
    } else {
        current.clone()
    };
    let current = &judged_as;

    // **Before anything is written** (review F1): the lost marker is one `prikk`-named command from a format-10 repository whose anchor had caught a loss; the way out must not
    // erase it, nor stop reading it.
    hold_an_existing_anchor_to_the_chain(current)?;
    if anchored && !witness_file_exists(current)? {
        return Err(damaged_chain_error(&witness_absent_detail()));
    }

    let mut report = verify_repository(current)?;
    // **0.73.0: the restore does not count the log of work taken back either**: it writes the marker whatever the log holds, and the upgrade says the log's own way out where one is needed.
    leave_out_the_log_of_work_taken_back(&mut report);
    let judged = if holds_eleven {
        verdict_for_eleven(&report)
    } else {
        verdict(&report)
    };
    judged.map_err(|reason| {
        PrikkError::Precondition(format!(
            "refusing to restore the format marker: verification did not pass ({reason}), and `prikk verify` cannot run without the marker; nothing was changed; {SOUND_COPY}"
        ))
    })?;

    let mut anchor = None;
    if anchored {
        let _trust_policy_lock =
            acquire_container_locks(current, &[LockableContainer::TrustPolicy])?;
        crate::trust_chain::derive::derive_trust_set(current)?;
        anchor = level_a_far_behind_anchor(current)?.map(|(from, to)| AnchorLevelled { from, to });
    }

    #[cfg(test)]
    if let Some(change) = BEFORE_MARKER_WRITE.with(|slot| slot.borrow_mut().take()) {
        change();
    }

    // A chain that holds a record only format 11 reads (a retired key's point moved earlier) is format 11, **whatever the lost marker held**: written as 10 it would read that record
    // as damage, and it must be held to the anchor, which a repository with such a record always has.
    let (marker, format) = if holds_twelve {
        (FORMAT_12_VERSION, RepositoryFormat::V12)
    } else if holds_eleven {
        (FORMAT_11_VERSION, RepositoryFormat::V11)
    } else if anchored {
        (CURRENT_FORMAT_VERSION, RepositoryFormat::V10)
    } else {
        (FORMAT_9_VERSION, RepositoryFormat::V9)
    };
    write_file_atomically(
        current.repository_mutation_root(),
        Path::new("FORMAT"),
        marker,
    )?;
    let restored = RepositoryLayout::open(current.root().to_path_buf())?;
    if restored.format() != format {
        return Err(PrikkError::Integrity(format!(
            "the format marker was written but reads format {} afterwards",
            restored.format().number()
        )));
    }
    Ok(FormatUpgradeOutcome::MarkerRestored {
        to: format.number(),
        anchor,
    })
}

/// `prikk format upgrade [path]`: open `root` (a populated repository with a lost marker included) and upgrade it.
///
/// # Errors
///
/// As [`upgrade_repository_format`]; an unpopulated `.prikk` with no marker refuses, naming `prikk init`.
pub fn upgrade_repository_format_in(
    root: impl Into<PathBuf>,
    verdict: impl FnOnce(&RepositoryVerification) -> std::result::Result<(), String>,
) -> Result<FormatUpgradeOutcome> {
    let layout = RepositoryLayout::open_allowing_lost_marker(root)?;
    upgrade_repository_format(&layout, verdict)
}

/// [`upgrade_repository_format_in`] to the asked target.
///
/// # Errors
///
/// As [`upgrade_repository_format_to`].
pub fn upgrade_repository_format_in_to(
    root: impl Into<PathBuf>,
    target: FormatTarget,
    verdict: impl FnOnce(&RepositoryVerification) -> std::result::Result<(), String>,
    verdict_for_eleven: impl FnOnce(&RepositoryVerification) -> std::result::Result<(), String>,
) -> Result<FormatUpgradeOutcome> {
    let layout = RepositoryLayout::open_allowing_lost_marker(root)?;
    upgrade_repository_format_to(&layout, target, verdict, verdict_for_eleven)
}

#[cfg(test)]
thread_local! {
    static BEFORE_MARKER_WRITE: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

/// Test seam, unreachable from production: run `change` once, after verification passes and before the
/// marker is written — while the upgrade holds its lock.
#[cfg(test)]
pub(crate) fn before_marker_write_for_test(change: impl FnOnce() + 'static) {
    BEFORE_MARKER_WRITE.with(|slot| *slot.borrow_mut() = Some(Box::new(change)));
}

#[cfg(test)]
mod tests;

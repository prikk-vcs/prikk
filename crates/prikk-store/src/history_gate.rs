//! 0.66.0: **nothing is built on history this repository no longer trusts.** One question, asked by every write that carries history
//! forward, before its first write: `seal`, `sync seal`, both sides of `merge`, `branch create --from`, `tag create`, `sync adopt-tag`,
//! and the adopting imports. `branch reopen` asks the same function ([`judge`](self::judge)) over the whole history.
//!
//! What was judged clean is kept ([`cache`]), so a later write judges only what is new. The cache is keyed by the trust tip and this
//! binary's version: **after a change of trusted keys, or an upgrade, the next write judges the whole history again** and says so.

mod ancestry;
mod cache;
mod judge;
pub(crate) mod verifier;

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use prikk_error::{PrikkError, RefusalKind, Result};
use prikk_object::ObjectId;

#[cfg(test)]
pub(crate) use ancestry::walked_block_reads_for_test;
pub(crate) use ancestry::{
    block_reaches, closes_its_branch, mainline_or_sole_parent, read_block_envelope, walk_ancestors,
};
pub use judge::{Behind, Building, HistoryTrustFinding, ensure_history_trusted};
pub(crate) use verifier::PublicationTrustVerifier;
pub use verifier::{ClosedBranchSetAside, ReceivedUnadopted};

use crate::foundation::layout::{DEFAULT_ACTIVE_NAME, RepositoryLayout};
use crate::lock::ActiveLock;
use crate::object_store::ObjectReader;

/// The `refusal-v1` id of every refusal to build on history this repository does not trust.
pub const HISTORY_NOT_TRUSTED_REFUSAL: &str = "history-not-trusted";

static NOTICE_PRINTER: OnceLock<fn(&str)> = OnceLock::new();
static NOTICE_SAID: AtomicBool = AtomicBool::new(false);

/// Where the one line about a whole judgement goes (the CLI: standard error). Unset, it goes nowhere.
pub fn set_history_notice_printer(printer: fn(&str)) {
    let _ = NOTICE_PRINTER.set(printer);
}

fn say_once(miss: cache::Miss) {
    let Some(printer) = NOTICE_PRINTER.get() else {
        return;
    };
    if NOTICE_SAID.swap(true, Ordering::Relaxed) {
        return;
    }
    let cause = match miss {
        cache::Miss::TrustChanged => "the trusted keys changed since the last judgement",
        cache::Miss::Upgraded => "prikk was upgraded since the last judgement",
        cache::Miss::Absent => "no earlier judgement is kept here",
        cache::Miss::Damaged => "the kept judgement is damaged: a miss, rebuilt on the next write",
    };
    printer(&format!(
        "note: judging the whole history this write builds on ({cause}); the time grows with the number of blocks and with the number of key retirements"
    ));
}

/// A history that was judged clean, waiting for the write to be published. **Dropped, it keeps nothing**: only [`Self::published`] and
/// [`Self::published_unlocked`] write the cache, and a writer calls them only after its own publication succeeded.
#[must_use = "call `published` after the publication, or the judgement is made again next time"]
pub struct Judged {
    trust_tip: Option<[u8; 32]>,
    fresh: Vec<ObjectId>,
}

impl Judged {
    /// The write was published: keep what was judged, and the `new` RefStates and Blocks it published, which the trusted signer made over
    /// what was judged. The caller holds the active lock.
    pub fn published(&self, layout: &RepositoryLayout, _held: &ActiveLock, new: &[ObjectId]) {
        let Some(trust_tip) = self.trust_tip else {
            return;
        };
        let mut ids = self.fresh.clone();
        ids.extend_from_slice(new);
        cache::keep(layout, &trust_tip, &ids);
    }

    /// [`Self::published`] for an importer deep under its own locks: it holds the active lock for the whole import, and shows its
    /// container locks in witness.
    pub(crate) fn published_by_an_import(
        &self,
        layout: &RepositoryLayout,
        _held: &crate::lock::ContainerLockGuard,
    ) {
        if let Some(trust_tip) = self.trust_tip {
            cache::keep(layout, &trust_tip, &self.fresh);
        }
    }

    /// [`Self::published`] for a writer that holds no active lock (a tag): it takes the lock **only if it is free, in one try**, and keeps
    /// nothing otherwise. It never waits and never says a word: the tag is already published, a judgement that is not kept costs one
    /// judgement later, and a writer that is running must not cost this command a wait or a "giving up". A journal of an archive import
    /// that is present keeps nothing too.
    pub fn published_unlocked(&self, layout: &RepositoryLayout, new: &[ObjectId]) {
        if let Ok(Some(held)) = ActiveLock::acquire_if_free(layout, DEFAULT_ACTIVE_NAME) {
            self.published(layout, &held, new);
        }
    }
}

/// Judge delivered history an import is about to adopt. `Ok(Err((index, finding)))` names the first of `histories` that is not trusted.
///
/// # Errors
/// A record behind one of them cannot be read or decoded.
pub(crate) fn judge_delivered(
    layout: &RepositoryLayout,
    object_store: &impl ObjectReader,
    histories: &[Behind],
) -> Result<std::result::Result<Judged, (usize, HistoryTrustFinding)>> {
    // An import judges what was just delivered, which nothing could have kept: no notice.
    judge_all(layout, object_store, histories, false)
}

fn judge_all(
    layout: &RepositoryLayout,
    object_store: &impl ObjectReader,
    histories: &[Behind],
    tell: bool,
) -> Result<std::result::Result<Judged, (usize, HistoryTrustFinding)>> {
    // **One derivation** (0.66.0 candidate fix 3, F1): the key a clean judgement is kept under and the policy it is judged with come from the
    // same trust set, so what is kept under a key was judged under that key's policy. A trust set that cannot be derived keeps nothing, and the
    // judgement itself says what is wrong with it.
    let trust = verifier::OneDerivation::derive(layout);
    // A judgement of **delivered** history (`tell` is false: the objects are not stored yet) walks each retired key's point over the delivery and the repository
    // together, which `object_store` is here: a walk over the repository alone ends at every block the delivery has not stored (0.70.0 Series 4b-fix).
    if !tell {
        trust.walk_retired_over(object_store);
    }
    #[cfg(feature = "test-support")]
    crate::foundation::test_hooks::pause_for_test("PRIKK_TEST_PAUSE_AFTER_TRUST_DERIVED");
    let trust_tip = trust.trust_tip;
    let mut kept = trust_tip.map(|tip| cache::Kept::open(layout, &tip));
    if let (true, Some(miss)) = (
        tell && !histories.is_empty(),
        kept.as_ref().and_then(|kept| kept.miss),
    ) {
        say_once(miss);
    }
    let mut fresh: std::collections::BTreeSet<ObjectId> = std::collections::BTreeSet::new();
    for (index, behind) in histories.iter().enumerate() {
        let judged = judge::judge(
            layout,
            object_store,
            *behind,
            &mut |id| {
                fresh.contains(&id) || kept.as_mut().is_some_and(|kept| kept.holds(layout, id))
            },
            &trust,
        )?;
        match judged {
            Ok(clean) => fresh.extend(clean.fresh),
            Err(finding) => return Ok(Err((index, finding))),
        }
    }
    Ok(Ok(Judged {
        trust_tip,
        fresh: fresh.into_iter().collect(),
    }))
}

/// The refusal of a write that would build on `building`: `action` is what was asked for.
#[must_use]
pub fn history_refusal(
    action: &str,
    building: Building<'_>,
    finding: &HistoryTrustFinding,
) -> PrikkError {
    PrikkError::Refusal {
        kind: RefusalKind::Named {
            id: HISTORY_NOT_TRUSTED_REFUSAL,
        },
        message: finding.sentence(
            &format!("cannot {action}: the history of {building} holds records this repository does not trust"),
            "",
            building,
            "run the command again",
        ),
    }
}

/// `seal`'s refusal with the one step more its way out needs: a branch cannot be left while work is queued on it, and `seal` was how the
/// queue was emptied.
#[must_use]
pub fn with_queued_work_way_out(error: PrikkError) -> PrikkError {
    match error {
        PrikkError::Refusal {
            kind:
                kind @ RefusalKind::Named {
                    id: HISTORY_NOT_TRUSTED_REFUSAL,
                },
            message,
        } => PrikkError::Refusal {
            kind,
            message: format!(
                "{message}. To take the queued work to a new branch, first take it back with `prikk uncommit <patch-id>`, newest first \
                 (`prikk status --format json` lists them); your files stay, and `prikk branch switch` then works"
            ),
        },
        other => other,
    }
}

/// Judge every history a write is about to build on, refusing with [`history_refusal`]. Each comes with what it is, for the words.
///
/// # Errors
/// [`history_refusal`], or a read that failed.
pub fn ensure_may_build_on(
    layout: &RepositoryLayout,
    object_store: &impl ObjectReader,
    action: &str,
    histories: &[(Behind, Building<'_>)],
) -> Result<Judged> {
    let behind: Vec<Behind> = histories.iter().map(|(behind, _)| *behind).collect();
    judge_all(layout, object_store, &behind, true)?.map_err(|(index, finding)| {
        match histories.get(index) {
            Some((_, building)) => history_refusal(action, *building, &finding),
            None => PrikkError::Integrity("a judged history is not among those asked".to_string()),
        }
    })
}

/// Why an adopting import kept a history under `received` instead: the reason its report carries.
#[must_use]
pub(crate) fn not_adopted_reason(finding: &HistoryTrustFinding, received: &str) -> String {
    finding.sentence(
        "its history holds records this repository does not trust",
        &format!(", so it is kept as {received}"),
        Building::Received(received),
        "run the import again with --adopt",
    )
}

/// `doctor`'s note for the cache: a damaged file, something that is not a file at its path, or `None`. `verify` does not read the cache.
pub(crate) enum CacheNote {
    /// A damaged file: `doctor --rebuild-caches` removes it.
    Damaged(String),
    /// Something prikk did not write: `doctor --rebuild-caches` refuses it, and a person moves it.
    NotAFile(String),
    /// Something prikk could not inspect (0.67.0 fix round 1 F2): `doctor --rebuild-caches` refuses it, and removes nothing.
    NotInspected(String),
}

/// `doctor`'s note for the cache, or `None`.
#[must_use]
pub(crate) fn damaged_cache_note(layout: &RepositoryLayout) -> Option<CacheNote> {
    match cache::on_disk(layout) {
        cache::OnDisk::Absent | cache::OnDisk::Whole => None,
        cache::OnDisk::Damaged => Some(CacheNote::Damaged(
            "the trusted-history cache (.prikk/cache/trusted-history.v1) is damaged: it stops nothing and grants nothing, and verify does not read it"
                .to_string(),
        )),
        cache::OnDisk::NotAFile(kind) => Some(CacheNote::NotAFile(format!(
            "the trusted-history cache's path (.prikk/cache/trusted-history.v1) holds {kind}, not the file prikk keeps there: it stops nothing and grants nothing, and verify does not read it; while it is there, no write keeps what it judged"
        ))),
        cache::OnDisk::NotInspected(why) => Some(CacheNote::NotInspected(format!(
            "the trusted-history cache's path (.prikk/cache/trusted-history.v1) could not be inspected ({why}): prikk does not know what is there, so `prikk doctor --rebuild-caches` refuses it and removes nothing; it stops nothing and grants nothing, and verify does not read it"
        ))),
    }
}

/// **`doctor --rebuild-caches`' part for the trusted-history cache** (0.67.0 C1): whether the file is damaged, and, unless `plan_only`, the
/// damaged file removed. The next write judges the history once and keeps it again. The caller of a run holds the active lock.
///
/// # Errors
/// [`prikk_error::PrikkError::Precondition`] for something at the path that is not a file (prikk does not remove what it did not write), in a plan
/// and a run alike; the removal's own error.
pub(crate) fn rebuild_history_cache(layout: &RepositoryLayout, plan_only: bool) -> Result<bool> {
    match cache::on_disk(layout) {
        cache::OnDisk::Absent | cache::OnDisk::Whole => Ok(false),
        cache::OnDisk::Damaged => {
            if !plan_only {
                cache::remove(layout)?;
            }
            Ok(true)
        }
        cache::OnDisk::NotAFile(kind) => Err(prikk_error::PrikkError::Precondition(format!(
            ".prikk/cache/trusted-history.v1 is {kind}, not the file prikk keeps there, and prikk does not remove what it did not write: move it out of \
             the way, then run this again; nothing was written"
        ))),
        // 0.67.0 fix round 1 F2.
        cache::OnDisk::NotInspected(why) => Err(prikk_error::PrikkError::Precondition(format!(
            ".prikk/cache/trusted-history.v1 could not be inspected ({why}), and prikk does not remove what it cannot tell is its own: make \
             .prikk/cache and the file in it readable to prikk, then run this again; nothing was removed or written"
        ))),
    }
}

/// Count what `prikk doctor --rebuild-caches` would read (here, not in `commit_boundary`, because the trusted-history cache is this module's:
/// 0.67.0 C1, RFC 149), against `ref_name`'s baseline: the commit-index's
/// worktree files and the lifecycle-state cache's lineage blocks. Takes no lock and writes nothing.
///
/// # Errors
/// An unreadable baseline, worktree or active WAL.
pub fn plan_caches_rebuild(
    layout: &RepositoryLayout,
    ref_name: &str,
) -> Result<crate::CachesRebuildReport> {
    crate::commit_boundary::worktree_patch::rebuild_caches_for(
        layout,
        ref_name,
        true,
        || rebuild_history_cache(layout, true),
        || Ok(()),
    )
}

/// Rebuild every derived cache that has a divergence check: `.prikk/cache/commit-index.v2` from the
/// worktree (every file `commit` would scan, read once) and `.prikk/cache/lifecycle-state.v1` from a full
/// replay of `ref_name`'s lineage from scratch; and (0.67.0 C1) remove `.prikk/cache/trusted-history.v1` when it is damaged, so that
/// the next write judges the history once and keeps it again. One lock, the one `commit` takes, so a `commit` running
/// meanwhile fails with `lock conflict` instead of racing it. Caches: no recovery-log entry.
///
/// # Errors
/// A lock conflict, an unreadable baseline, worktree, lineage or active WAL, a failed write, or something at the trusted-history cache's
/// path that is not a file (refused, and never removed: prikk does not remove what it did not write).
pub fn rebuild_caches(
    layout: &RepositoryLayout,
    ref_name: &str,
) -> Result<crate::CachesRebuildReport> {
    crate::commit_boundary::worktree_patch::rebuild_caches_for(
        layout,
        ref_name,
        false,
        || rebuild_history_cache(layout, true),
        || rebuild_history_cache(layout, false).map(|_| ()),
    )
}

//! Active-session commit helpers.
//!
//! This module is the narrow boundary between higher-level commit construction and the
//! durable active WAL. It owns lock acquisition for the default active session and appends only
//! already-constructed, signed patch envelopes. It also owns the local ref-name metadata that makes a
//! non-empty active WAL unambiguously belong to one target ref.
//!
//! RFC 102 Stage 5, design-v1.md §14.5/§14.6: the ref-name metadata file is pre-allocated at `init`
//! (`layout.rs`) and never removed again -- "cleared" now means truncated to empty, "set" means
//! truncated-then-appended, both `atomic_replace`-free. `write_active_ref_metadata` truncates
//! internally rather than trusting caller discipline: it is `pub` API, and a bare append would let a
//! second call silently concatenate two ref names into one file rather than replacing it.

use prikk_error::{PrikkError, Result};
use prikk_object::ObjectEnvelope;

use crate::foundation::fsutil::{
    append_file_required, read_file_if_exists, truncate_file_empty_required,
};
use crate::foundation::layout::{DEFAULT_ACTIVE_NAME, RepositoryLayout};
use crate::lock::ActiveLock;
use crate::refs::{ensure_no_incomplete_publication, validate_local_branch_ref};
use crate::wal::Wal;

/// Result of appending a patch envelope to the active session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveCommitResult {
    /// WAL sequence assigned to the appended patch envelope.
    pub wal_sequence: u64,
}

/// Active-WAL ref metadata read result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveRefMetadata {
    /// Metadata file is absent.
    Missing,
    /// Metadata file contains a valid canonical local branch ref.
    Valid(String),
    /// Metadata file exists but is malformed or not a valid local branch ref.
    Invalid(String),
}

/// Default active-session handle.
#[derive(Debug, Clone)]
pub struct ActiveSession {
    layout: RepositoryLayout,
}

impl ActiveSession {
    /// Create an active-session handle for a repository layout.
    #[must_use]
    pub fn new(layout: RepositoryLayout) -> Self {
        Self { layout }
    }

    /// Append one signed patch envelope while holding the active-session lock. `active_patch_limit`
    /// is DC-57's hard block (NFR-PERF-02): once the active WAL already holds this many patches, no
    /// more may be appended — see `node_authoring.rs::author_inner`'s identical check, the one other
    /// authoring path this definition must also hold for.
    pub fn append_patch(
        &self,
        envelope: &ObjectEnvelope,
        active_patch_limit: usize,
    ) -> Result<ActiveCommitResult> {
        self.layout.require_current_format()?;
        let _lock = ActiveLock::acquire_for_write(&self.layout, DEFAULT_ACTIVE_NAME)?;
        ensure_no_incomplete_publication(&self.layout)?;
        // 0.66.0 (Q3): as `commit`: over a damaged trust chain nothing is queued.
        crate::trust_chain::derive::ensure_trust_chain_sound(&self.layout)?;
        let wal = Wal::for_layout(&self.layout, DEFAULT_ACTIVE_NAME);
        let replay = wal.replay()?;
        // RFC 166 round 2 §0: the commit-witness classification speaks first, before the older
        // tail/damage checks below -- see `node_authoring.rs::author_inner`'s identical fix, which
        // this mirrors exactly, including the single fresh ownership read reused by the empty-queue
        // branch further down.
        let owning_ref_now = read_active_ref_metadata_for(&self.layout, DEFAULT_ACTIVE_NAME)?;
        {
            let witness =
                crate::commit_boundary::witness::read_witness(&self.layout, DEFAULT_ACTIVE_NAME)?;
            let verdict = crate::commit_boundary::classification::classify(
                &self.layout,
                &replay,
                &owning_ref_now,
                &witness,
            )?;
            if let Some(reason) = crate::commit_boundary::classification::write_refusal_reason(
                &verdict,
                Some(
                    crate::commit_boundary::classification::RestoreRefusalContext {
                        layout: &self.layout,
                        witness: &witness,
                        queued_count: replay.records.len(),
                    },
                ),
            ) {
                return Err(PrikkError::Integrity(reason));
            }
        }
        if replay.trailing_partial_bytes != 0 {
            return Err(PrikkError::Integrity(format!(
                "active WAL has {} trailing partial bytes; run doctor before appending",
                replay.trailing_partial_bytes
            )));
        }
        // RFC 102 Stage 2: `replay.records` below (the active-patch-limit count, and the
        // empty-vs-non-empty branch) silently omits a damaged record rather than erroring now.
        if replay.has_item_failure() {
            return Err(PrikkError::Integrity(
                "active WAL has a damaged record; run doctor before appending".to_string(),
            ));
        }
        if crate::commit_boundary::worktree_patch::active_patch_limit_exceeded(
            replay.records.len(),
            active_patch_limit,
        ) {
            // RFC 132 part 2: a full active-patch queue is a caller precondition, not a lock --
            // nothing is held and no other writer is racing this one; waiting does not help, only
            // sealing does.
            return Err(PrikkError::Precondition(format!(
                "active WAL has {} queued patches, at or above the configured limit \
                 ({active_patch_limit}); run doctor or seal before appending again",
                replay.records.len()
            )));
        }
        if replay.records.is_empty() {
            prepare_empty_active_ref_for_append(&self.layout, "heads/main")?;
        } else {
            // DC-66: a non-empty active WAL now queues rather than refusing outright; ownership must
            // still be unambiguous — see `node_authoring.rs::author_inner`'s identical guard change.
            require_active_ref_for_non_empty_wal(&self.layout, "heads/main")?;
        }
        let wal_sequence = crate::commit_boundary::witness::append_patch_and_witness(
            &self.layout,
            DEFAULT_ACTIVE_NAME,
            "heads/main",
            envelope,
        )?;
        Ok(ActiveCommitResult { wal_sequence })
    }
}

/// Read active-WAL ref metadata for `name`, without mutating it.
///
/// RFC 108 increment 3c: generalized from the `default`-only `read_active_ref_metadata`, the same
/// wrapper shape increment 1 used for `default_active_dir`/`default_queue_wal_path` -- a new
/// parameterized function, with the existing zero-argument one reimplemented in terms of it, so
/// every one of `read_active_ref_metadata`'s own callers needs no edit. `pub(crate)` for now: the
/// only caller that needs a non-default name is `doctor.rs`'s own per-active-session reporting,
/// inside this crate; nothing outside it constructs a second active session yet either.
pub(crate) fn read_active_ref_metadata_for(
    layout: &RepositoryLayout,
    name: impl AsRef<std::path::Path>,
) -> Result<ActiveRefMetadata> {
    let relative = layout.repository_relative(&layout.active_ref_name_path(name))?;
    let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative)? else {
        return Ok(ActiveRefMetadata::Missing);
    };
    // RFC 102 Stage 5, design-v1.md §14.6: the file is pre-allocated at `init` and never removed, so
    // "no active session" is now represented by empty content as well as (pre-migration) absence --
    // both read as `Missing`. Empty content can only be the cleared state; a real ref name is never
    // zero bytes (`validate_local_branch_ref` rejects an empty string).
    if bytes.is_empty() {
        return Ok(ActiveRefMetadata::Missing);
    }
    let text = match std::str::from_utf8(&bytes) {
        Ok(text) => text,
        Err(err) => {
            return Ok(ActiveRefMetadata::Invalid(format!(
                "active ref metadata is not UTF-8: {err}"
            )));
        }
    };
    match validate_local_branch_ref(text) {
        Ok(canonical) => Ok(ActiveRefMetadata::Valid(canonical)),
        Err(err) => Ok(ActiveRefMetadata::Invalid(err.to_string())),
    }
}

/// Read active-WAL ref metadata without mutating it.
pub fn read_active_ref_metadata(layout: &RepositoryLayout) -> Result<ActiveRefMetadata> {
    read_active_ref_metadata_for(layout, DEFAULT_ACTIVE_NAME)
}

/// Write active-WAL ref metadata, replacing whatever was there before. `pub` API, so the
/// replace-semantics contract is enforced structurally rather than by caller discipline (design-v1.md
/// §14.6's condition): truncates to empty, then appends the canonical ref name, so a second call can
/// never concatenate two names into one file the way a bare append would.
///
/// **`default`-only, deliberately, unlike the read side (RFC 108 increment 3c).** Generalizing the
/// read path had a real, named caller waiting (`doctor.rs`'s per-active reporting); generalizing this
/// write path does not -- nothing appends to or seals a non-default active's WAL yet, so a
/// parameterized writer here would be dead surface the day it landed (this project's own
/// dead-surface-consolidation history is why that is worth avoiding, not merely untidy). **What would
/// justify generalizing it**: a caller that actually appends to or clears a non-default active's WAL
/// -- RFC 108 increment 3d (per-active repair) is the first candidate, and it is the one to
/// generalize this alongside, not before.
pub fn write_active_ref_metadata(layout: &RepositoryLayout, ref_name: &str) -> Result<String> {
    layout.require_current_format()?;
    let canonical = validate_local_branch_ref(ref_name)?;
    let relative = layout.repository_relative(&layout.default_active_ref_name_path())?;
    truncate_file_empty_required(layout.repository_mutation_root(), &relative)?;
    append_file_required(
        layout.repository_mutation_root(),
        &relative,
        canonical.as_bytes(),
    )?;
    Ok(canonical)
}

/// Clear active-WAL ref metadata and fsync the active-session directory. Returns whether there was
/// non-empty content to clear (the pre-migration "did a file exist to remove" contract, now answered
/// by content rather than presence -- the file itself is permanent from `init` onward).
///
/// **`default`-only, for the same reason `write_active_ref_metadata` above is** -- no caller clears a
/// non-default active's metadata yet.
pub fn remove_active_ref_metadata(layout: &RepositoryLayout) -> Result<bool> {
    layout.require_current_format()?;
    remove_active_ref_metadata_authorized(layout)
}

fn remove_active_ref_metadata_authorized(layout: &RepositoryLayout) -> Result<bool> {
    let relative = layout.repository_relative(&layout.default_active_ref_name_path())?;
    let had_content = !read_file_if_exists(layout.repository_mutation_root(), &relative)?
        .unwrap_or_default()
        .is_empty();
    truncate_file_empty_required(layout.repository_mutation_root(), &relative)?;
    Ok(had_content)
}

/// Drain a fully published active WAL and remove its ownership metadata under the active lock.
pub fn finish_active_publication_cleanup(
    layout: &RepositoryLayout,
    active_lock: &ActiveLock,
) -> Result<()> {
    layout.require_current_format()?;
    active_lock.require_layout(layout)?;
    // RFC 166 D2: today's order -- the WAL first, then the witness, then `ref-name` -- is the safe
    // one (the design round's own failpoint sweep found the alternative leaves a non-empty WAL with
    // no durable owner, §1.6's own shape reached a second way).
    Wal::for_layout(layout, DEFAULT_ACTIVE_NAME).truncate_empty()?;
    crate::commit_boundary::witness::clear_witness(layout, DEFAULT_ACTIVE_NAME)?;
    remove_active_ref_metadata_authorized(layout)?;
    Ok(())
}

/// Prepare active ref metadata for the first WAL append.
///
/// Caller must hold the active-session lock and must call this only after replay has proven that the
/// active WAL has no records and no trailing partial bytes.
///
/// RFC 102 Stage 5, design-v1.md §14.6: no longer branches on the metadata's prior state --
/// `write_active_ref_metadata` truncates before it appends, so any stale `Valid`/`Invalid` debris left
/// over from a fully-drained-but-uncleared session is replaced unconditionally, the same as the
/// `Missing` case. The pre-clear-then-write two-step this function used to perform is now internal to
/// `write_active_ref_metadata` itself; the crash window between clear and write moved, it did not grow.
pub(crate) fn prepare_empty_active_ref_for_append(
    layout: &RepositoryLayout,
    ref_name: &str,
) -> Result<String> {
    write_active_ref_metadata(layout, ref_name)
}

/// Who owns the active WAL for a non-empty session, the read-only question
/// [`require_active_ref_for_non_empty_wal`] asserts an answer to (RFC 132 part 1). **A value, not
/// a `Result`**: "owned by a different ref" is a legitimate answer to an ownership question, not a
/// failure. Returning it as `Err(PrikkError::Precondition(_))` forced `prikk branch close` to
/// un-file the answer by variant (`Err(PrikkError::Precondition(_)) => {}`) -- a match broad
/// enough that any *other* `Precondition` reaching that same call site would have been silently
/// treated the same way, the exact defect this part exists to close before part 2 adds six more
/// `Precondition` sites elsewhere in the crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveRefOwnership {
    /// The active WAL is owned by the ref that was asked about.
    Owned,
    /// The active WAL is owned by a different ref, named here.
    OwnedByOther(String),
}

/// Answer which ref owns the active WAL for a non-empty session. Missing or malformed active-ref
/// metadata is still a hard error here, not an ownership answer -- an active WAL that has records
/// but cannot say whose they are is an integrity condition regardless of which ref asked.
pub fn active_ref_ownership(
    layout: &RepositoryLayout,
    ref_name: &str,
) -> Result<ActiveRefOwnership> {
    let expected = validate_local_branch_ref(ref_name)?;
    match read_active_ref_metadata(layout)? {
        ActiveRefMetadata::Valid(actual) if actual == expected => Ok(ActiveRefOwnership::Owned),
        ActiveRefMetadata::Valid(actual) => Ok(ActiveRefOwnership::OwnedByOther(actual)),
        ActiveRefMetadata::Missing => Err(PrikkError::Integrity(
            "active WAL has records but active ref metadata is missing".to_string(),
        )),
        ActiveRefMetadata::Invalid(reason) => Err(PrikkError::Integrity(format!(
            "active WAL has records but active ref metadata is malformed: {reason}"
        ))),
    }
}

/// R4 (0.56.0 step W3, `0.56.0-step-3w1-design-review-v1.md`): refuse when the active WAL already
/// holds queued, unsealed work **owned by `ref_name`** -- the exact ref a producer is about to
/// move. The queued patches were authored against the ref's *old* state; folding them onto a state
/// the producer is about to move underneath them is not something this check makes safe, so the
/// producer must not move the ref at all while they are still queued -- `seal` first, which drains
/// the queue, then the producer may proceed.
///
/// Shared by every producer that moves a ref without itself draining the active WAL first
/// (`execute_merge`, `try_adopt_local_ref`, `branch create --from`) -- not a copy of the same check
/// at each site. The two other members of W3's five-producer list, `seal_from_accepted_claim` and
/// `append_rollback_draft`, already refuse on *any* non-empty active WAL regardless of which ref
/// owns it (`seal_from_accepted.rs`'s own "sealing from an accepted claim requires an empty active
/// WAL", `rollback/draft.rs`'s own "rollback-draft requires an empty active WAL") -- a strictly
/// stronger condition that already implies this one, so they do not call this function.
///
/// `verb` is the complete present-participle phrase naming the action and its own target ref,
/// already assembled by the caller (e.g. `"merging heads/feature into heads/main"`, `"adopting
/// heads/main"`, `"creating heads/main"`) -- never just a bare verb, so this function does not
/// have to guess how `ref_name` fits into the caller's own sentence a second time.
pub fn refuse_if_active_queue_owns_ref(
    layout: &RepositoryLayout,
    ref_name: &str,
    verb: &str,
) -> Result<()> {
    let replay = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME).replay()?;
    if replay.records.is_empty() {
        return Ok(());
    }
    if let ActiveRefOwnership::Owned = active_ref_ownership(layout, ref_name)? {
        return Err(PrikkError::Precondition(format!(
            "the active WAL holds unsealed work for {ref_name}; seal it (`prikk seal \
             --allow-no-audit --ref {ref_name}`) before {verb}"
        )));
    }
    Ok(())
}

/// Validate active ref metadata for a non-empty active WAL -- the assertion form of
/// [`active_ref_ownership`], written in terms of it rather than re-deriving the same comparison,
/// for the two callers (`ActiveSession::append_patch`, `node_authoring::author_inner`) that want a
/// plain `?` refusal and use the returned ref name for nothing but confirming it matched.
pub fn require_active_ref_for_non_empty_wal(
    layout: &RepositoryLayout,
    ref_name: &str,
) -> Result<String> {
    match active_ref_ownership(layout, ref_name)? {
        ActiveRefOwnership::Owned => Ok(ref_name.to_string()),
        // RFC 132's Precondition variant: this is an ownership mismatch, not a lock -- nothing is
        // held and no other process is racing this one, so `LockConflict`'s "another writer may be
        // active" was never true here.
        ActiveRefOwnership::OwnedByOther(actual) => Err(PrikkError::Precondition(
            owner_mismatch_sentence(layout, &actual, ref_name),
        )),
    }
}

/// `active WAL is owned by <owner>; requested ref <ref>` and the two ways out, measured (0.59.0 step G2a): **`prikk uncommit <newest id>`
/// first** -- it takes the newest commit back and leaves the files, and the next commit onto `<ref>` then authors them (exit 0 from this
/// state) -- and **`prikk seal --allow-no-audit --ref <owner>`**, which publishes the queue to `<owner>` (exit 0; the worktree then reads
/// as `<owner>`'s, so a commit onto `<ref>` needs the worktree brought to `<ref>` first, which it says itself). While a switch or checkout is
/// marked interrupted `uncommit` refuses, so only the seal is named. The opening words are what they always were.
fn owner_mismatch_sentence(layout: &RepositoryLayout, owner: &str, ref_name: &str) -> String {
    let opening = format!("active WAL is owned by {owner}; requested ref {ref_name}");
    let newest = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME)
        .replay()
        .ok()
        .and_then(|replay| {
            replay
                .records
                .last()
                .map(|record| record.envelope.object_id())
        });
    let marked = crate::worktree_marker::worktree_is_dirty(layout).unwrap_or(true);
    match (newest, marked) {
        (Some(newest), false) => format!(
            "{opening}: `prikk uncommit {newest}` takes the newest commit back and leaves your files (the next commit onto \
             {ref_name} then authors them), or `prikk seal --allow-no-audit --ref {owner}` publishes them to {owner}"
        ),
        _ => format!(
            "{opening}: `prikk seal --allow-no-audit --ref {owner}` publishes them to {owner}"
        ),
    }
}

// Repository mutation is implemented on Linux, macOS and Windows (`platform-support.md`); tests that
// need a Linux-only, Unix-only or directory-sync mechanism carry their own narrower gate.
#[cfg(test)]
mod tests;

/// **The way past a local branch that does not exist** (`branch_switch`'s `missing_target_sentence`, 0.63.0 Series 3b E1 and Series 3c G2; moved
/// here in 0.67.0 Series 3 A5 so `commit --ref <target>`, whose layer may not call `branch_switch`, names the same way): the sentence, and whether
/// its way is a `branch create` of `target` that a switch to it follows. `commit` names that switch after it, and only then; every other way (a
/// queue to seal, a pointer to mend, nothing to create from) stands alone. `from` is the current branch as the caller read it, `None` where it
/// could not; `unresolved` is the way out of that pointer, which only the switch's own module names.
pub(crate) fn missing_branch_way(
    layout: &RepositoryLayout,
    target: &str,
    from: Option<&str>,
    unresolved: impl FnOnce() -> String,
) -> Result<(String, bool)> {
    let replay =
        crate::wal::Wal::for_layout(layout, crate::foundation::layout::DEFAULT_ACTIVE_NAME)
            .replay()?;
    let owner = if replay.records.is_empty() {
        None
    } else {
        match active_ref_ownership(layout, target) {
            Ok(ActiveRefOwnership::Owned) => Some(target.to_string()),
            Ok(ActiveRefOwnership::OwnedByOther(owner)) => Some(owner),
            Err(_) => None,
        }
    };
    let nothing_published = crate::refs::RefStore::new(layout.clone())
        .list_ref_pointers()?
        .is_empty();
    Ok(match owner {
        Some(owner) if owner == target => (
            format!(
                "{target} has queued commits and no published history yet; run `prikk seal --allow-no-audit --ref {target}` to publish it, then `prikk branch switch {target}`"
            ),
            false,
        ),
        Some(owner) if nothing_published => (
            format!(
                "{target} does not exist, and nothing is published to create it from; the queued commits belong to {owner}: run `prikk seal --allow-no-audit --ref {owner}`, then `prikk branch switch {owner}`"
            ),
            false,
        ),
        _ => match from {
            None => (
                format!(
                    "{target} does not exist, and {}: {}",
                    // 0.66.0 W5b: a closed current branch is named as closed (`status` says so), not as unresolvable; every other reason keeps its words.
                    match crate::refs::closed_current_branch(layout) {
                        Ok(Some(closed)) => format!("the current branch {closed} is closed"),
                        _ => "the current branch cannot be resolved".to_string(),
                    },
                    unresolved()
                ),
                false,
            ),
            Some(_) if nothing_published => (
                format!("{target} does not exist, and nothing is published to create it from"),
                false,
            ),
            Some(current) if crate::is_unpublished_local_branch(layout, current)? => (
                format!(
                    "{target} does not exist, and the current branch {current} has no published history to create it from; run `prikk branch create {target} --from heads/<name>` first, naming a published branch"
                ),
                true,
            ),
            Some(_) => (
                format!("{target} does not exist; run `prikk branch create {target}` first"),
                true,
            ),
        },
    })
}

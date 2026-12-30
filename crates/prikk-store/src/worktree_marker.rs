//! Unclean-shutdown worktree marker (RFC 102 Stage 1, closing RFC 101's T12).
//!
//! Worktree materialization always creates new file names, and Windows offers no primitive that
//! makes a new name durable. A crash between writing a file's content and that name becoming durable
//! leaves the name gone. The danger is not the lost file -- it is recoverable from sealed history --
//! it is the inference commit-authoring draws from its absence: a baseline path missing from the
//! worktree is signed as a user deletion (`worktree_patch/node_authoring.rs`'s deletion-inference
//! loop), which a materialization crash can trigger for a file the user never touched.
//!
//! This marker converts that silent signed-data-loss risk into a detected condition. It is a fixed
//! name created once at `init` (`RepositoryLayout::init`), never later, so its own creation carries
//! no new-name-durability risk of its own -- `init` is idempotent and retry-safe. Set dirty by
//! appending a sentinel record before a materialization call's first worktree write; cleared by
//! truncating to empty after the call's last worktree write durably completes. **Never written with
//! `atomic_replace`**: RFC 102 §3's correction established that `atomic_replace` renames a temp file
//! onto the destination unconditionally, even when the destination already exists -- a new-name event
//! whose Windows durability is DC-87 §3.4's still-open question, exactly the gap this marker exists to
//! close. `durable_append`/`durable_truncate_to_empty` update the file's existing bytes in place, with
//! no rename at all.
//!
//! **Ordering is what makes this sound, not the primitive alone.** A crash before the dirty-set means
//! no worktree write happened yet -- nothing to falsely infer. A crash during the clear leaves the
//! marker dirty, which is the safe direction: a spurious refusal on the next commit attempt, never a
//! missed dirty state (append/truncate fails toward "still has bytes," never toward a corrupted
//! intermediate value).
//!
//! **The record against the clear** (0.63.0 Series 3e F10). The marker says the worktree is not what the record describes; so a writer writes the record of what
//! it put there **and then** clears the marker. Every writer, from the code:
//!
//! | writer | marks | order at the end |
//! |---|---|---|
//! | `checkout --patch-materialize` (`patch_checkout`) | `Checkout(ref)` | record, clear |
//! | `checkout --patch-materialize-delete` (`patch_checkout`) | `CheckoutDelete(ref)` | record, clear |
//! | `checkout --snapshot-materialize` (`worktree`) | `Checkout(ref)` (and the provisional marker) | record, clear |
//! | `merge`, `branch create --from`, `sync seal`, `archive`/`bundle import --adopt` (`worktree_materialize::materialize_after_publish`) | `Switch(current)`, before they publish | record, clear |
//! | `branch switch` (`branch_switch`) | `Switch(target)` | pointer, **clear, record** |
//!
//! **The switch is the one exception.** A kill between its clear and its record is finished by running it again (0.63.0 Series 3d H1), and its no-op path's rule
//! (Series 3c G1) rests on that order: over a switch marker, a record that is not behind means nothing was written. **G1 is not affected by the other writers'
//! order:** it reads only a `Switch` marker over an *unpublished* target, and a producer publishes before it materializes; the checkouts mark `Checkout`.
//!
//! **Only the run that finishes a marker clears it** (0.63.0 Series 3f). Every writer above calls
//! [`refuse_a_run_that_would_not_finish_the_marker`] before its first write. A run finishes a marker that names the ref it writes, with one
//! exception: **a stopped run that removes files is not finished by a checkout that removes nothing** (`--patch-materialize`,
//! `--snapshot-materialize`), which would clear the marker over the files it had not removed yet, and the next `commit` records them. Such a run is
//! a switch, or `--patch-materialize-delete` (0.64.0 Series 2c A1). A marker with no target line, or a torn one, names nothing and refuses nothing.
//!
//! A repository initialized before this marker existed has no marker file. Treated as clean (never
//! dirty) rather than an error -- this project's standing direction is that migration for existing
//! repositories is not required, and a missing marker is not evidence of an unclean shutdown.

use prikk_error::{PrikkError, Result};
use prikk_object::ObjectId;

use crate::DEFAULT_ACTIVE_NAME;
use crate::foundation::fsutil::{
    append_file_required, create_new_file_required, read_file_if_exists,
    truncate_file_empty_required,
};
use crate::foundation::layout::RepositoryLayout;
use crate::lock::ActiveLock;

/// Fixed sentinel appended on each dirty-set. Content is never parsed -- only "the file has any
/// bytes" is meaningful -- but a recognizable magic makes the file self-explanatory to inspection.
const DIRTY_SENTINEL: &[u8] = b"PRIKK-WORKTREE-DIRTY\n";

/// Which operation a set marker records, and its ref (RFC 168 §3.3: the marker names what it covers, so a refusal can name the
/// exact command that finishes it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MarkedTarget {
    /// `branch switch` to `ref_name`.
    Switch(String),
    /// `checkout` (`--patch-materialize` or a snapshot checkout) of `ref_name`.
    Checkout(String),
    /// `checkout --patch-materialize-delete` of `ref_name` (0.64.0 Series 2c A1): finished only by a run that removes files.
    CheckoutDelete(String),
}

impl MarkedTarget {
    /// The exact command that finishes the interrupted operation.
    fn command(&self) -> String {
        match self {
            Self::Switch(ref_name) => format!("prikk branch switch {ref_name}"),
            Self::Checkout(ref_name) => {
                format!("prikk checkout --patch-materialize --ref {ref_name}")
            }
            Self::CheckoutDelete(ref_name) => {
                format!("prikk checkout --patch-materialize-delete --ref {ref_name}")
            }
        }
    }

    /// The ref the stopped run was writing.
    fn ref_name(&self) -> &str {
        match self {
            Self::Switch(ref_name) | Self::Checkout(ref_name) | Self::CheckoutDelete(ref_name) => {
                ref_name
            }
        }
    }

    /// What was interrupted, in words.
    fn describe(&self) -> String {
        match self {
            Self::Switch(ref_name) => format!("a branch switch to {ref_name} was interrupted"),
            Self::Checkout(ref_name) | Self::CheckoutDelete(ref_name) => {
                format!("a checkout of {ref_name} was interrupted")
            }
        }
    }
}

/// The marker's target line: `target switch <ref>\n` or `target checkout <ref>\n`, after the sentinel (RFC 168 §3.3). A line
/// without its newline is ignored, so a torn append of it leaves the refusal's fallback text.
///
/// A `--patch-materialize-delete` run writes `target checkout <ref>\n` and **then** `target checkout-delete <ref>\n` (0.64.0 Series 2c A1):
/// the last line a binary knows wins, so 0.63.0 reads the first and says what it said. A third word on the first line would have made 0.63.0
/// name `--ref <ref> delete`.
const TARGET_PREFIX: &str = "target ";

/// Mark the worktree dirty, naming what the marker covers. Must be called before the first worktree write of a materialization
/// call, and its success must be confirmed before that write begins. The sentinel and the target line go in one append.
pub(crate) fn mark_worktree_dirty(layout: &RepositoryLayout, target: &MarkedTarget) -> Result<()> {
    let relative = layout.repository_relative(&layout.worktree_unclean_shutdown_marker_path())?;
    let verbs: &[&str] = match target {
        MarkedTarget::Switch(_) => &["switch"],
        MarkedTarget::Checkout(_) => &["checkout"],
        MarkedTarget::CheckoutDelete(_) => &["checkout", "checkout-delete"],
    };
    let mut record = DIRTY_SENTINEL.to_vec();
    for verb in verbs {
        record
            .extend_from_slice(format!("{TARGET_PREFIX}{verb} {}\n", target.ref_name()).as_bytes());
    }
    append_file_required(layout.repository_mutation_root(), &relative, &record)
}

/// The target the marker names, from its last complete target line. `None` when the marker is clear, has no target line, or
/// its only target line is torn.
pub(crate) fn interrupted_target(layout: &RepositoryLayout) -> Result<Option<MarkedTarget>> {
    let relative = layout.repository_relative(&layout.worktree_unclean_shutdown_marker_path())?;
    let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), &relative)? else {
        return Ok(None);
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut target = None;
    for line in text.split_inclusive('\n') {
        let Some(body) = line.strip_suffix('\n') else {
            continue;
        };
        let Some(rest) = body.strip_prefix(TARGET_PREFIX) else {
            continue;
        };
        if let Some((verb, ref_name)) = rest.split_once(' ') {
            // A run of a tag can never be finished: 0.63.0 to 0.72.0 set the marker before they refused one.
            if ref_name.starts_with("tags/") {
                target = None;
                continue;
            }
            target = match verb {
                "switch" => Some(MarkedTarget::Switch(ref_name.to_string())),
                "checkout" => Some(MarkedTarget::Checkout(ref_name.to_string())),
                "checkout-delete" => Some(MarkedTarget::CheckoutDelete(ref_name.to_string())),
                _ => target,
            };
        }
    }
    Ok(target)
}

/// Refuse, before a worktree writer's first write, where the marker names a stopped run that this one does not finish (the module doc's
/// rule). `to` is the ref this run writes; `removes_files` is whether it removes the files its target lacks.
pub(crate) fn refuse_a_run_that_would_not_finish_the_marker(
    layout: &RepositoryLayout,
    to: &str,
    removes_files: bool,
) -> Result<()> {
    let Some(marked) = interrupted_target(layout)? else {
        return Ok(());
    };
    let finishes = match &marked {
        MarkedTarget::Switch(of) | MarkedTarget::CheckoutDelete(of) => of == to && removes_files,
        MarkedTarget::Checkout(of) => of == to,
    };
    if finishes {
        return Ok(());
    }
    Err(finish_it_first(&marked))
}

/// Refuse, before any write, a command that would close or move `ref_name` while a stopped run of it is not finished (0.63.0 Series 3f K3):
/// `branch close` and `rollback-draft` of that ref, and `merge` and `sync seal` onto a ref this worktree is not on (into the current
/// branch those two finish its stopped run). After a close the marker's switch refuses;
/// after a move the finishing run no longer knows the files the stopped run wrote, and the next `commit` records them. `seal` and `ref complete`
/// are not refused: they publish only what was already queued or written, which the stopped run did not touch, and the finishing run works
/// after them.
///
/// # Errors
///
/// A set marker names `ref_name`, or the marker cannot be read.
pub fn refuse_while_a_stopped_run_names(layout: &RepositoryLayout, ref_name: &str) -> Result<()> {
    match interrupted_target(layout)? {
        Some(marked) if marked.ref_name() == ref_name => Err(finish_it_first(&marked)),
        _ => Ok(()),
    }
}

fn finish_it_first(marked: &MarkedTarget) -> PrikkError {
    let stopped = match marked {
        MarkedTarget::Switch(of) => format!("a switch of {of}"),
        MarkedTarget::Checkout(of) | MarkedTarget::CheckoutDelete(of) => {
            format!("a checkout of {of}")
        }
    };
    PrikkError::Precondition(format!(
        "{stopped} stopped part-way; run `{}` to finish it first, then run this command again",
        marked.command()
    ))
}

/// The route a refusal over a set marker names (RFC 168 §3.3): the exact command when the marker names its target, otherwise
/// the general route the marker has always named.
pub(crate) fn dirty_marker_route(layout: &RepositoryLayout) -> Result<String> {
    Ok(match interrupted_target(layout)? {
        Some(target) => format!(
            "run `{}` to finish it ({})",
            target.command(),
            target.describe()
        ),
        None => DIRTY_MARKER_ROUTE.to_string(),
    })
}

/// The ref the stopped run was writing, where the marker names its target (0.70.0 fix 5: the refusal over a set marker says which state to put a changed file back from).
pub(crate) fn interrupted_ref_name(layout: &RepositoryLayout) -> Result<Option<String>> {
    Ok(interrupted_target(layout)?.map(|target| target.ref_name().to_string()))
}

/// The command that finishes the stopped run, where the marker names its target: what `commit` names, and so what `status` and `doctor` name too
/// (0.63.0 Series 3f). `None` while the marker is clear, or where it has no target line or a torn one.
///
/// # Errors
///
/// The marker cannot be read.
pub fn interrupted_materialization_command(layout: &RepositoryLayout) -> Result<Option<String>> {
    Ok(interrupted_target(layout)?.map(|target| target.command()))
}

/// How a refusal over the current-branch pointer ends where it is raised below the layer that can say which way out applies. The CLI's
/// refusals put the way out in its place ([`crate::with_current_branch_way_out`]).
pub(crate) const ASK_DOCTOR: &str = "`prikk doctor` names the way out";

/// The refusal text for a malformed current-branch pointer (`display` is the pointer's path, as a user edits it). Under a set
/// switch marker that names its target, RFC 168 §3.3 names the exact command that finishes the switch; otherwise the general
/// wording. A marker that cannot be read leaves the general wording: the pointer is malformed either way, and the marker's own
/// read error surfaces wherever the marker is read.
pub(crate) fn malformed_pointer_message(
    layout: &RepositoryLayout,
    display: &str,
    detail: &str,
) -> String {
    let fix = match interrupted_sentence(layout) {
        Ok(Some(sentence)) => sentence,
        // 0.63.0 Series 3b E2: this layer sits below the switch, so it cannot ask which way out applies; `prikk doctor` can, and the CLI's refusal adds it.
        _ => format!(
            "it must hold one local branch ref name followed by a newline, such as heads/main ({ASK_DOCTOR})"
        ),
    };
    format!("{display} is malformed ({detail}); {fix}")
}

/// The sentence a torn pointer names under a set marker that has a target: "a branch switch to heads/other was interrupted; run
/// `prikk branch switch heads/other` to finish it.", or `None` when the marker names no target.
pub(crate) fn interrupted_sentence(layout: &RepositoryLayout) -> Result<Option<String>> {
    Ok(interrupted_target(layout)?.map(|target| {
        format!(
            "{}; run `{}` to finish it.",
            target.describe(),
            target.command()
        )
    }))
}

/// Clear the worktree-dirty marker. Must be called only after every worktree write of the
/// materialization call it brackets has durably completed.
pub(crate) fn clear_worktree_dirty(layout: &RepositoryLayout) -> Result<()> {
    let relative = layout.repository_relative(&layout.worktree_unclean_shutdown_marker_path())?;
    truncate_file_empty_required(layout.repository_mutation_root(), &relative)
}

/// The way out of a set dirty marker **that names no target** (no target line, or a torn one); a marker that names one has one way out,
/// [`dirty_marker_route`]'s (0.63.0 Series 3f). The store never reads the current-branch pointer (RFC 151 §2.1), so the branch is named
/// by `prikk status`, not here.
pub(crate) const DIRTY_MARKER_ROUTE: &str = "run `prikk checkout --patch-materialize --ref <the current \
     branch>` or `prikk branch switch <the current branch>` (`prikk status` names the current branch); \
     either one writes the branch's files again and clears this";

/// Whether a checkout or branch switch stopped part-way: the dirty marker (RFC 102) is set. After the
/// checkout-refusal round only a crash or a change during the checkout sets it. For `status`.
pub fn worktree_materialization_interrupted(layout: &RepositoryLayout) -> Result<bool> {
    worktree_is_dirty(layout)
}

/// Return true when the worktree marker is dirty -- a prior materialization call did not complete,
/// and commit-authoring must not infer deletion from worktree absence until the worktree is
/// re-verified against its baseline. A missing marker file (a repository initialized before this
/// marker existed) reads as clean, not dirty -- see the module doc.
pub(crate) fn worktree_is_dirty(layout: &RepositoryLayout) -> Result<bool> {
    let relative = layout.repository_relative(&layout.worktree_unclean_shutdown_marker_path())?;
    let bytes = read_file_if_exists(layout.repository_mutation_root(), &relative)?;
    Ok(bytes.is_some_and(|bytes| !bytes.is_empty()))
}

// ---- The provisional-worktree marker and the derivation gate (RFC 136 §10.3b.1-3) ---------------------
//
// `checkout --snapshot-materialize` writes a worktree from a snapshot, which proves only that it matches
// its block's signed state root, never that replaying history produces it (RFC 136 §6). Until `prikk
// verify` has replayed the repository, that worktree must not become history: `commit` would sign its
// difference from true replay as the user's own patch. The marker records that state; the gate refuses
// every command that would derive history from it; only `verify` clears it.
//
// **Append-only while set.** Each materialization appends one record and nothing rewrites a record, so a
// crash can never leave the marker half-cleared: the file is empty (clear) or holds at least one whole
// or partial record (set). The last whole record names the most recent materialization.

/// The first field of every marker record.
const PROVISIONAL_RECORD_MAGIC: &str = "PRIKK-PROVISIONAL-WORKTREE-v1";

/// What the provisional-worktree marker names: the ref and the snapshot block the worktree was
/// materialized from. `"<unreadable marker>"` in both fields when the marker is set but its last record
/// does not parse; the marker still counts as set.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvisionalWorktree {
    /// The ref `checkout --snapshot-materialize` read.
    pub ref_name: String,
    /// The snapshot's block id.
    pub block_id: String,
}

/// What [`clear_provisional_marker_if_unchanged`] did.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProvisionalClearOutcome {
    /// The marker still held the bytes `verify` read before verifying, and is now empty.
    Cleared,
    /// A materialization appended to the marker while `verify` ran; the marker is kept.
    ChangedDuringVerify,
    /// The marker was already clear.
    NotSet,
}

/// Set the provisional marker for a worktree about to be written from `block_id`'s snapshot on
/// `ref_name`. Must be called, and succeed, before the first worktree write, under the active lock.
pub(crate) fn mark_worktree_provisional(
    layout: &RepositoryLayout,
    ref_name: &str,
    block_id: ObjectId,
) -> Result<()> {
    let relative = layout.repository_relative(&layout.provisional_worktree_marker_path())?;
    let root = layout.repository_mutation_root();
    // A repository initialized before this marker existed has no file: create it, empty, first.
    if read_file_if_exists(root, &relative)?.is_none() {
        create_new_file_required(root, &relative, &[])?;
    }
    let record = format!("{PROVISIONAL_RECORD_MAGIC} {ref_name} {block_id}\n");
    append_file_required(root, &relative, record.as_bytes())
}

/// The marker's bytes when it is set, `None` when it is clear or absent. `verify` reads this before
/// verifying, to compare against at the end.
pub fn provisional_marker_bytes(layout: &RepositoryLayout) -> Result<Option<Vec<u8>>> {
    let relative = layout.repository_relative(&layout.provisional_worktree_marker_path())?;
    let bytes = read_file_if_exists(layout.repository_mutation_root(), &relative)?;
    Ok(bytes.filter(|bytes| !bytes.is_empty()))
}

/// What the marker names, when it is set.
pub fn provisional_worktree(layout: &RepositoryLayout) -> Result<Option<ProvisionalWorktree>> {
    let Some(bytes) = provisional_marker_bytes(layout)? else {
        return Ok(None);
    };
    let text = String::from_utf8_lossy(&bytes);
    let named =
        text.lines().rev().find_map(
            |line| match line.split(' ').collect::<Vec<_>>().as_slice() {
                [PROVISIONAL_RECORD_MAGIC, ref_name, block_id] => {
                    Some(((*ref_name).to_string(), (*block_id).to_string()))
                }
                _ => None,
            },
        );
    let (ref_name, block_id) = named.unwrap_or_else(|| {
        (
            "<unreadable marker>".to_string(),
            "<unreadable marker>".to_string(),
        )
    });
    Ok(Some(ProvisionalWorktree { ref_name, block_id }))
}

/// **The derivation gate** (RFC 136 §10.3b.3): the one check every command that turns worktree
/// content into history calls before any write. `Precondition` while the marker is set, naming the ref,
/// the block and the route.
pub fn ensure_worktree_replay_verified(layout: &RepositoryLayout) -> Result<()> {
    match provisional_worktree(layout)? {
        None => Ok(()),
        Some(provisional) => Err(PrikkError::Precondition(format!(
            "the worktree was materialized from the snapshot of Block {} on {} and is not \
             replay-verified; run `prikk verify` to replay the repository and clear this",
            provisional.block_id, provisional.ref_name
        ))),
    }
}

/// Clear the marker if it still holds `observed`, the bytes `verify` read before verifying (RFC 136
/// §10.3b.1). Compare-and-remove under the active lock, which `checkout --snapshot-materialize` holds
/// while it appends: a materialization that ran during `verify` changed the bytes and keeps its marker,
/// and one cannot append between this comparison and the truncation.
pub fn clear_provisional_marker_if_unchanged(
    layout: &RepositoryLayout,
    observed: &[u8],
) -> Result<ProvisionalClearOutcome> {
    let _lock = ActiveLock::acquire_for_write(layout, DEFAULT_ACTIVE_NAME)?;
    let Some(current) = provisional_marker_bytes(layout)? else {
        return Ok(ProvisionalClearOutcome::NotSet);
    };
    if current != observed {
        return Ok(ProvisionalClearOutcome::ChangedDuringVerify);
    }
    let relative = layout.repository_relative(&layout.provisional_worktree_marker_path())?;
    truncate_file_empty_required(layout.repository_mutation_root(), &relative)?;
    Ok(ProvisionalClearOutcome::Cleared)
}

// Repository mutation is implemented on Linux, macOS and Windows (`platform-support.md`); tests that
// need a Linux-only, Unix-only or directory-sync mechanism carry their own narrower gate.
#[cfg(test)]
mod tests;

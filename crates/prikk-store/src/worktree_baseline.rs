//! The worktree's recorded baseline (0.56.0 step W2, R1/R2).
//!
//! **The gap this closes:** `worktree-status`'s "missing" check and `commit`'s own deletion-inference
//! loop both read "is this baseline file on disk" against a baseline derived *live*, every call, from
//! whatever the ref currently resolves to (`patch_replay::resolve_folded_worktree_baseline`). That
//! cannot tell a file the user **deliberately deleted** (commit must author `delete-file`) from a file
//! this worktree **never held**, because some other command moved the ref without touching the
//! worktree at all (`merge --into`, `archive import --adopt`, `sync seal --claim`, `branch create
//! --from` onto the unborn current branch -- W3's producers) or because `commit --ref <other>` authored
//! against a baseline the worktree was never written from. Both read as "missing" either way. So this
//! module records one new fact: **the state this worktree was last actually materialized to match.**
//!
//! **The identity (R1).** `{ref_name, baseline: Option<ObjectId>, wal_sequence: u64}` --
//! `baseline` is the sealed tip block this worktree's files were last written from (`None` for an
//! unpublished/genesis ref), and `wal_sequence` is the active WAL's sequence number up to which this
//! worktree's content already reflects the queued (unsealed) fold -- `0` when no queued patch is
//! folded in. This is exactly what `commit` already knows the instant it appends a patch (the sequence
//! `append_patch`/`append_patch_and_witness` just returned) and what `seal` already knows the instant
//! it publishes a new block and drains the WAL (the new block id, sequence back to `0`) -- recording it
//! costs no replay, no re-derivation, just writing down what the caller already just did.
//!
//! **Storage.** One record, replaced in place on every write -- never `atomic_replace`, for the exact
//! reason `worktree_marker.rs`'s own module doc gives: that primitive renames a temp file onto the
//! destination unconditionally, a new-name event whose Windows durability is still an open question.
//! `foundation::fsutil::rewrite_in_place_or_create_required` (RFC 168 §3.3, RFC 166 D1 -- already the
//! writer of the current-branch pointer and the active-ref-name metadata) truncates the existing file
//! and appends the new record's bytes, both durable, no rename at all; an absent file (a repository
//! from before this file existed, or before this round) is created exclusively, the one new-name case,
//! and only ever happens once. Unlike `worktree_marker.rs`'s two markers, this record must be
//! *replaced*, not appended to -- there is exactly one current baseline, never a history of them -- so
//! the append-only "latest well-formed record wins" idiom those two markers use does not fit here;
//! `rewrite_in_place_or_create_required` is the primitive this project already built for "replace the
//! one current record" (the current-branch pointer is exactly that shape), and reusing it here is more
//! directly on point than the append-only idiom would be.
//!
//! **Crash posture.** A crash mid-write of `rewrite_in_place_or_create_required` can only ever leave the
//! file durably empty (the truncate is itself fully durable before the append begins) or durably holding
//! the one complete new record -- never a torn one. An empty or absent file reads as [`None`] from
//! [`read_worktree_baseline`], which [`compare_worktree_baseline`] treats as [`WorktreeBaselineComparison::NoRecord`]
//! -- "treated as matching its current ref," today's assumption (R1), preserved for a repository that
//! predates this file or one an older binary wrote to without knowing about it. The record is written
//! after every worktree write of the call it brackets, **and before the worktree-dirty marker is
//! cleared, except by `branch switch`** (0.63.0 Series 3e F10; the table is in `worktree_marker`). A
//! stale record is **not** by itself a safe state: a `commit` onto a branch the old record does not
//! differ from sees no mismatch and records the written files, so the marker has to cover the record.
//!
//! **Not a format change.** This is worktree-local operational state, exactly like the unclean-shutdown
//! and provisional-worktree markers beside it -- never part of any versioned object schema, and never
//! read by anything that decides trust. `verify`/`doctor` do not scan `.prikk/` for unrecognized files
//! (confirmed by reading both: each reads specific known paths by name, never a directory listing of
//! `.prikk/` itself), so a repository from before this file existed is simply invisible to them, exactly
//! as it was before this round; this round adds no new `doctor`/`verify` check over it, matching the
//! ruling's own "probably ignore it" expectation -- a stale record is cleared by the ordinary resync, not
//! something `doctor` needs to repair.
//!
//! **0.57.0 step 1c amends that for one state:** a record that is *absent or ignored* leaves the commit
//! guard off, and `branch switch <the current branch>` used to be a no-op there, so no command could turn
//! it back on. It now writes the record when the worktree is clean against the branch
//! (`branch_switch::plan_worktree_record_restore`), and `doctor` warns -- only when that command would
//! restore the record, by the same predicate. `verify` still does not look at the file.
//!
//! **0.63.0 Series 3d amends it for a second:** an old record under files that already are the current branch's, which a `branch switch`
//! of 0.63.0 or earlier stopped before its record leaves (since 0.64.0 Series 2d S2 the record is written before the marker clear). `doctor` warns, `commit` and the clean checks name the switch to the current branch, and that
//! switch writes the record ([`branch_over_record`] is the one question they all ask).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use prikk_error::Result;
use prikk_object::{NodeKind, ObjectId, ObjectType};

use crate::blob_access::ensure_blob_matches_node_kind;
use crate::file_mode::{RecordedFile, mode_differs, observed_file_mode};
use crate::foundation::fsutil::{
    EntryKind, MutationRoot, inspect_entry, read_file_if_exists, read_file_required,
    rewrite_in_place_or_create_required,
};
use crate::foundation::layout::RepositoryLayout;
use crate::lock::ActiveLock;
use crate::node::node_lifecycle::NodeContent;
use crate::object_store::{FileObjectStore, ObjectReadSnapshot, ObjectReader};
use crate::patch_replay::{
    ReplayManifest, WorktreeBaseline, recorded_baseline::state_at_recorded_baseline_with_own_cache,
    resolve_worktree_baseline, states_now_and_at_record,
};
use crate::refs::validate_local_branch_ref;
use crate::wal::{Wal, WalReplay};
use crate::{ActiveRefOwnership, DEFAULT_ACTIVE_NAME, active_ref_ownership};

/// The first (and only meaningful) field of the record: not parsed for content, just a recognizable
/// magic so the file is self-explanatory to inspection, on the same idiom as `worktree_marker.rs`'s
/// own sentinels.
///
/// **v2 (0.56.0 step W2c):** a fifth field, the queued-fold digest, was added -- see
/// [`queued_fold_digest`]'s own doc for why `wal_sequence` alone could not stay the comparison key.
/// Bumped rather than kept at v1 with a differing field count so an old (v1, four-field) record is
/// unambiguously *not* matched by the five-field parse below and reads as [`None`] (R1's own
/// migration rule: "no record" is always the safe direction) -- never silently misparsed.
const RECORD_MAGIC: &str = "PRIKK-WORKTREE-BASELINE-v2";

/// Domain-separated digest over the active WAL's queued patch ids, **in their actual WAL order**
/// (0.56.0 step W2c) -- never sorted. This is deliberately a different, much simpler primitive than
/// [`crate::patch_set_digest::PatchSetDigest`] (confirmed by reading that module's own doc before
/// reusing anything from it, as the ruling asked): `PatchSetDigest` answers "are two repositories'
/// own *reachable, sealed* patch sets the same," sorted and deduplicated so that two independently
/// constructed sets compare equal regardless of discovery order -- a cross-repository identity
/// question. This one answers "does this worktree's own queued, *unsealed* fold still match what it
/// was last recorded against," a single-repository, order-sensitive question: an identical commit
/// retried after a crash reuses the same patch id in the same position (the WAL's own append-dedup
/// logic, per W2's report), so the digest is unchanged on retry, but a `doctor` repair that removes
/// one specific queued patch (`discard_damaged_commits`, `truncate_trailing_partial`) changes every
/// later position too, so the digest changes -- exactly the signal `wal_sequence` alone could not
/// give (a raw count cannot tell "retried the same commit" from "lost a queued patch" apart from
/// "gained a new one"). The WAL itself can never reorder its own already-written records (confirmed
/// by reading `wal.rs`: a strictly append-only file, read back in file order; every repair removes a
/// suffix or a damaged record and leaves everything else in place, never reorders) -- order is
/// preserved here only because it is cheap and exactly matches the WAL's own on-disk order, not
/// because a reordering is a real, independently-occurring case this needs to detect.
pub(crate) fn queued_fold_digest(queued_patch_ids: &[ObjectId]) -> [u8; 32] {
    const DOMAIN: &[u8] = b"PRIKK-WORKTREE-QUEUED-FOLD-DIGEST-v1";
    let mut preimage = Vec::with_capacity(DOMAIN.len() + 8 + queued_patch_ids.len() * 32);
    preimage.extend_from_slice(DOMAIN);
    preimage.extend_from_slice(&(queued_patch_ids.len() as u64).to_be_bytes());
    for patch_id in queued_patch_ids {
        preimage.extend_from_slice(patch_id.as_bytes());
    }
    prikk_hash::sha256(&preimage)
}

/// The queued-fold digest of an empty queue -- "no queue folded," computed through the same
/// function as every other case rather than a separately hand-maintained constant, so it can never
/// drift from what an empty slice actually hashes to.
pub(crate) fn empty_queued_fold_digest() -> [u8; 32] {
    queued_fold_digest(&[])
}

/// Render a 32-byte digest as lowercase hex for the on-disk record -- **deliberately not**
/// `ObjectId`'s own hex round-trip (`PatchSetDigest`'s own doc gives the same reason: this is "a
/// comparison value, not a storable object," and reusing `ObjectId`'s type, not merely its hex
/// codec, would blur that this digest is never a content-addressed object anyone reads from the
/// object store). `prikk_hash::to_hex` already does exactly this encoding; only decoding needs a
/// small local routine, since `prikk_hash` has no matching `from_hex`.
fn digest_to_hex(digest: &[u8; 32]) -> String {
    prikk_hash::to_hex(digest)
}

/// The inverse of [`digest_to_hex`]. `None` on anything malformed -- treated by the caller exactly
/// like a torn or absent record (R1's migration rule).
fn digest_from_hex(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 {
        return None;
    }
    let mut out = [0_u8; 32];
    let bytes = text.as_bytes();
    for (slot, pair) in out.iter_mut().zip(bytes.chunks_exact(2)) {
        let (Some(&high_byte), Some(&low_byte)) = (pair.first(), pair.get(1)) else {
            return None;
        };
        let high = hex_nibble(high_byte)?;
        let low = hex_nibble(low_byte)?;
        *slot = (high << 4) | low;
    }
    Some(out)
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

/// `baseline`'s on-disk spelling for a genesis (unpublished) ref -- never a valid [`ObjectId`] hex
/// string, so it cannot collide with a real block id.
const GENESIS_MARKER: &str = "-";

/// The one record's path, relative to `.prikk` -- flat, beside `worktree.marker`/`worktree.provisional`
/// (`layout.rs`'s own siblings), not a method on `RepositoryLayout`: this file is a plain, fixed name
/// under `.prikk`, needing no join against the repository root the way a worktree-content path would,
/// so a local constant here is exactly as clear and keeps `layout.rs` under this project's own
/// file-size gate.
fn baseline_record_path() -> &'static std::path::Path {
    std::path::Path::new("worktree.baseline")
}

/// What this worktree was last made to match, or what it currently, live, folds to -- the same shape
/// either way (R1): a ref name, the sealed baseline block (`None` for genesis), the active WAL
/// sequence number folded on top (`0` for none), and (0.56.0 step W2c) a content-identity digest
/// over the exact queued patch ids folded on top, in WAL order -- see [`queued_fold_digest`]'s own
/// doc for why this, not `wal_sequence`, is what the comparison actually keys on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorktreeBaselineIdentity {
    /// Canonical local branch ref name.
    pub(crate) ref_name: String,
    /// Sealed tip block this identity's content starts from; `None` for an unpublished ref.
    pub(crate) baseline: Option<ObjectId>,
    /// Active WAL sequence number folded on top of `baseline`; `0` when none is. Kept for messages
    /// (and for callers that still want a human count) -- **not** part of what makes two identities
    /// "the same" (see [`compare_worktree_baseline_with_live`]'s own doc).
    pub(crate) wal_sequence: u64,
    /// Content-identity digest over the queued patch ids folded on top of `baseline`, in their
    /// actual WAL order; the digest of an empty slice when none are. **This** is what
    /// [`compare_worktree_baseline_with_live`] compares, never `wal_sequence`.
    pub(crate) queued_fold: [u8; 32],
}

/// Where the worktree stands on the paths where `branch` and its record differ (0.63.0 Series 3d H1). It is what the advice asks
/// before it names a commit (see [`past_a_stale_record`]).
#[derive(Debug, Default)]
pub(crate) struct BranchOverRecord {
    /// The paths holding `branch`'s state where the record holds another.
    at_branch: BTreeSet<String>,
    /// Whether any of the differing paths still holds a file the record has. An absence is not one: a user's deletion is not the record.
    any_at_record: bool,
}

impl BranchOverRecord {
    /// Whether the worktree may hold what a prikk command wrote from `branch` over the record: some differing path holds `branch`'s state.
    pub(crate) fn any(&self) -> bool {
        !self.at_branch.is_empty()
    }

    /// Whether `path` is one of those.
    pub(crate) fn holds(&self, path: &str) -> bool {
        self.at_branch.contains(path)
    }

    /// No differing path still holds the record's file and at least one holds `branch`'s state: what a switch to `branch` leaves when it is
    /// stopped after its writes and before its record. A path the user edited since holds neither, and does not change the answer.
    pub(crate) fn whole(&self) -> bool {
        self.any() && !self.any_at_record
    }
}

/// [`BranchOverRecord`] for `branch` over `recorded`, read from the worktree. Writes nothing, so `doctor` may ask.
pub(crate) fn branch_over_record(
    layout: &RepositoryLayout,
    branch: &str,
    recorded: &WorktreeBaselineIdentity,
    active_replay: &WalReplay,
) -> Result<BranchOverRecord> {
    let (now, then) = states_now_and_at_record(
        layout,
        &ObjectReadSnapshot::open(layout)?,
        branch,
        recorded.baseline,
        recorded.wal_sequence,
        active_replay,
    )?;
    let (now, then) = (path_states(&now), path_states(&then));
    let root = layout.worktree_mutation_root();
    let mut over = BranchOverRecord::default();
    for path in now.keys().chain(then.keys()).collect::<BTreeSet<_>>() {
        let (at_branch, at_record) = (now.get(path), then.get(path));
        if at_branch == at_record {
            continue;
        }
        if disk_holds(root, path, at_branch)? {
            over.at_branch.insert(path.clone());
        } else if at_record.is_some() && disk_holds(root, path, at_record)? {
            over.any_at_record = true;
        }
    }
    Ok(over)
}

type PathState = (ObjectId, NodeKind, u32);

fn path_states(
    state: &crate::node::node_lifecycle::NodeLifecycleState,
) -> BTreeMap<String, PathState> {
    state
        .live_nodes()
        .filter_map(|(_, node)| match &node.content {
            NodeContent::File { blob_id, mode } => {
                Some((node.path.as_str().to_string(), (*blob_id, node.kind, *mode)))
            }
            _ => None,
        })
        .collect()
}

/// Whether the worktree holds `state` at `path`: absent for `None`, else a regular file with those bytes and, where the platform
/// has one, a mode `commit` would record as that one (0.64.0 Series 2h; it compared the permission bits exactly).
fn disk_holds(root: &MutationRoot, path: &str, state: Option<&PathState>) -> Result<bool> {
    let relative = Path::new(path);
    Ok(match (inspect_entry(root, relative)?, state) {
        (None, None) => true,
        (Some(EntryKind::Regular), Some((blob, kind, mode))) => {
            ensure_blob_matches_node_kind(&read_file_required(root, relative)?, *blob, *kind)
                .is_ok()
                && !mode_differs(observed_file_mode(root, relative)?, *mode)
        }
        _ => false,
    })
}

/// Whether the record says that nothing was written to this worktree: unborn, with nothing queued. Over a branch with history it is what
/// `init` of 0.56.0 through 0.63.0 left, and says nothing about whose the worktree's files are.
pub(crate) fn says_nothing_was_written(recorded: &WorktreeBaselineIdentity) -> bool {
    recorded.baseline.is_none() && recorded.wal_sequence == 0
}

/// **When an unborn record reads as missing** (0.64.0 Series 2g): it names `current`, the current branch, `current` has history, and the run
/// is leaving it for `target`, another ref. Such a record says nothing about what the worktree holds, so what is left is `current`'s own state.
/// A run to `current` itself (the self-switch, a checkout of it) reads the record as it is: that is how a command stopped before its first
/// worktree write, whose record is true, is finished.
pub(crate) fn unborn_record_reads_as_missing(
    layout: &RepositoryLayout,
    current: &str,
    target: &str,
) -> Result<bool> {
    if current == target {
        return Ok(false);
    }
    let Some(recorded) = read_worktree_baseline(layout)? else {
        return Ok(false);
    };
    Ok(says_nothing_was_written(&recorded)
        && recorded.ref_name == current
        && !crate::is_unpublished_local_branch(layout, current)?)
}

/// The sentence for a worktree that already holds `branch` where its record describes another state: the switch to `branch` writes the
/// record, and nothing here is the user's to commit. Over an unborn record the record names no state to be "still of" (0.64.0 Series 2f W4).
pub(crate) fn switch_to_write_the_record_first(
    branch: &str,
    recorded: &WorktreeBaselineIdentity,
) -> String {
    if says_nothing_was_written(recorded) {
        return format!(
            "this worktree's record says nothing was written here, but {branch} has history and the worktree holds files of it"
        );
    }
    format!(
        "this worktree holds {branch}'s files and its record is still of {}",
        recorded.ref_name
    )
}

/// A path as one argument of a command printed in a sentence (0.59.0 step G2c): bare when it needs no quoting, else quoted so the command **types as
/// printed** -- single quotes (an embedded `'` as `'\\''`) for a POSIX shell, double quotes on Windows, where a path cannot hold one.
#[must_use]
pub(crate) fn command_arg(path: &str) -> String {
    let safe = !path.is_empty()
        && path.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '_' | '.' | '/' | ':' | '@' | '%' | '+' | '=' | ',' | '-')
        });
    if safe {
        path.to_string()
    } else if cfg!(windows) {
        format!("\"{path}\"")
    } else {
        format!("'{}'", path.replace('\'', "'\\''"))
    }
}

/// **The way past a stale record when the worktree holds a change of the user's** (0.59.0 step G2b). After `commit --ref <x>` and a `seal` the record names
/// `<x>`'s sealed state; a commit onto the current branch then refuses as stale and names the switch, and the switch refuses as dirty and says
/// "commit it, or restore those files" -- "commit it" being what refused. Two ways out exist, both measured end to end (`circle.sh`): **restore the file
/// the record holds** (`prikk cat --path <p> --ref <the record's block> --output <p> --force`, after the user keeps a copy of their change), switch, put
/// the change back, commit; or **commit it where the worktree was last written** (`prikk commit --ref <x>`, then `seal --ref <x>`), after which the switch
/// goes through (the change then lives on `<x>`). `None` when the record holds a queued fold or no block: the block `cat` reads would not be what the
/// worktree was written from.
///
/// **The invariant, for every piece of advice (0.63.0 Series 3d):** no refusal's advice leads to a commit that records, as the
/// user's change, content a prikk command wrote to the worktree. A commit where the worktree was last written takes the whole
/// worktree's difference from there, so it is offered (`commit_there`) only where no path differing between the record and the
/// branch holds the branch's state: [`branch_over_record`] answers, and a read that fails grants nothing.
pub(crate) fn past_a_stale_record(
    recorded: &WorktreeBaselineIdentity,
    path: &str,
    commit_there: bool,
) -> Option<String> {
    let block = recorded.baseline?;
    if recorded.wal_sequence != 0 {
        return None;
    }
    let ref_name = &recorded.ref_name;
    let quoted = command_arg(path);
    let restore = format!(
        "keep a copy of your change, restore the file with `prikk cat --path {quoted} --ref {block} --output {quoted} --force`, run \
         the switch, then put your change back"
    );
    Some(if commit_there {
        format!(
            "this worktree was last written from {ref_name}, so a commit onto this branch refuses until it is brought up to date, and for your change to {path} \
             that needs a clean file: {restore}; or commit it where the worktree was last written, `prikk commit --ref {ref_name}`, then `prikk seal \
             --allow-no-audit --ref {ref_name}`"
        )
    } else {
        format!(
            "this worktree's record is still of {ref_name}; for your change to {path}: {restore}"
        )
    })
}

/// Replace the worktree's recorded baseline (R1). Called last by every command that makes the
/// worktree match a state, or moves a ref to a state the worktree already matches: `setup`/`init`,
/// `branch switch`, the `checkout` writes, `commit` (the queued fold just advanced), and `seal` (the
/// fold just sealed, WAL back to empty). `pub`, not `pub(crate)`: `seal` lives in `prikk-cli`
/// (`crates/prikk-cli/src/seal.rs`), not this crate, and is the one external caller.
///
/// `queued_patch_ids` (0.56.0 step W2c) is the exact, ordered set of patch ids this worktree's
/// content was just made to reflect on top of `baseline` -- an empty slice for "nothing queued is
/// folded in" (every call site that previously passed `wal_sequence: 0` for that same reason now
/// passes `&[]` here too; `wal_sequence` itself is unchanged and still means the same thing for
/// messages). The digest is computed here, once, from whatever ordered list the caller already had
/// in scope -- never re-derived by re-reading the WAL.
pub fn record_worktree_baseline(
    layout: &RepositoryLayout,
    ref_name: &str,
    baseline: Option<ObjectId>,
    wal_sequence: u64,
    queued_patch_ids: &[ObjectId],
) -> Result<()> {
    let canonical = validate_local_branch_ref(ref_name)?;
    write_worktree_baseline_identity(
        &WorktreeBaselineIdentity {
            ref_name: canonical,
            baseline,
            wal_sequence,
            queued_fold: queued_fold_digest(queued_patch_ids),
        },
        layout,
    )
}

/// **Every path the repository tracks around a materialization** (0.63.0 Series 3e): the target's (`manifest`), the worktree's record's, and `old`'s where the writer
/// has the files it is replacing. A materializer removes a leftover temporary only outside this set. `None` -- remove nothing -- when it cannot be known: the record
/// does not read or resolve, or there is neither a record nor `old`.
pub(crate) fn paths_held_around(
    layout: &RepositoryLayout,
    manifest: &ReplayManifest,
    old: Option<&BTreeMap<String, RecordedFile>>,
) -> Option<BTreeSet<String>> {
    let mut held = match paths_at_recorded_baseline(layout).ok()? {
        Some(held) => held,
        None if old.is_some() => BTreeSet::new(),
        None => return None,
    };
    held.extend(
        manifest
            .files
            .iter()
            .map(|entry| entry.path.as_str().to_string()),
    );
    held.extend(old.into_iter().flat_map(BTreeMap::keys).cloned());
    Some(held)
}

/// The paths of the state at the worktree's recorded baseline; `None` when there is no record.
fn paths_at_recorded_baseline(layout: &RepositoryLayout) -> Result<Option<BTreeSet<String>>> {
    let Some(recorded) = read_worktree_baseline(layout)? else {
        return Ok(None);
    };
    let replay = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME).replay()?;
    let state = state_at_recorded_baseline_with_own_cache(
        layout,
        &ObjectReadSnapshot::open(layout)?,
        recorded.baseline,
        recorded.wal_sequence,
        &replay,
    )?;
    Ok(Some(path_states(&state).into_keys().collect()))
}

/// **The paths whose leftover temporaries the doctor verb lists** (0.71.0 Series 3e): what the **current branch** (`current_branch`, which the caller resolved: the store does not read the
/// pointer) tracks, its sealed state with its queue folded on top as `commit` authors against, and what the worktree's **recorded baseline** names. Either may be unreadable (a
/// damaged record, a branch that does not resolve, no branch given); the other is used, and `None` is returned only when neither can be read, so the verb lists nothing rather than guessing.
pub(crate) fn paths_tracked_for_temporaries(
    layout: &RepositoryLayout,
    current_branch: Option<&str>,
) -> Option<BTreeSet<String>> {
    let at_record = paths_at_recorded_baseline(layout).ok().flatten();
    let at_branch = || -> Result<BTreeSet<String>> {
        let branch = current_branch.ok_or_else(|| {
            prikk_error::PrikkError::Precondition("no current branch is known".to_string())
        })?;
        let replay = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME).replay()?;
        let folded = crate::patch_replay::resolve_folded_worktree_baseline_without_cache_write(
            layout,
            &ObjectReadSnapshot::open(layout)?,
            branch,
            &replay,
            &mut crate::lifecycle_cache::replay::TextCache::new(),
        )?;
        Ok(path_states(&folded.state).into_keys().collect())
    };
    match (at_record, at_branch().ok()) {
        (None, None) => None,
        (record, branch) => Some(
            record
                .into_iter()
                .flatten()
                .chain(branch.into_iter().flatten())
                .collect(),
        ),
    }
}

/// Write `identity` as the worktree's one record, in place. The single writer of the file's bytes:
/// [`record_worktree_baseline`] (from what a caller just did) and `branch switch <the current
/// branch>` restoring an absent or ignored record (0.57.0 step 1c, from the live identity) both end here.
pub(crate) fn write_worktree_baseline_identity(
    identity: &WorktreeBaselineIdentity,
    layout: &RepositoryLayout,
) -> Result<()> {
    rewrite_in_place_or_create_required(
        layout.repository_mutation_root(),
        baseline_record_path(),
        &encode_record(identity),
    )
}

/// The record's one line, as bytes: the single encoding both [`write_worktree_baseline_identity`] and a caller that must save the
/// bytes first (`prikk uncommit`'s recovery entry) use, so what is saved is what is written.
pub(crate) fn encode_record(identity: &WorktreeBaselineIdentity) -> Vec<u8> {
    let baseline_field = identity
        .baseline
        .map_or_else(|| GENESIS_MARKER.to_string(), |id| id.to_string());
    format!(
        "{RECORD_MAGIC} {} {baseline_field} {} {}\n",
        identity.ref_name,
        identity.wal_sequence,
        digest_to_hex(&identity.queued_fold)
    )
    .into_bytes()
}

/// What taking the newest queued patch out of the queue does to the worktree's record (0.57.0 step 3, S5b).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RecordRewrite {
    /// No record exists (a repository from before 0.56.0): there is nothing to bring up to date.
    NoRecord,
    /// The record is not the queue as it stood before the removal -- it was already behind the ref, or it names another ref -- so
    /// it is left exactly as it is: this verb does not paper over a state it did not make.
    NotThisQueue,
    /// The record equals the queue as it stood: rewritten to the queue as it will stand.
    Rewrite(WorktreeBaselineIdentity),
}

/// Decide the record's fate. `before` is the queued patch ids as they stand now, `after` as they will stand; `after_last_seq` the
/// WAL sequence of the newest patch that stays (`0` for none). `queue_ref` is the queue's owner when one is recorded: a record that
/// names a different ref is not this queue's. The record is rewritten **only** when its fold equals `before`'s -- the same fact a
/// re-run uses to tell that an earlier, interrupted run had not yet reached it.
pub(crate) fn plan_record_rewrite(
    layout: &RepositoryLayout,
    queue_ref: Option<&str>,
    before: &[ObjectId],
    after: &[ObjectId],
    after_last_seq: u64,
) -> Result<RecordRewrite> {
    let Some(recorded) = read_worktree_baseline(layout)? else {
        return Ok(RecordRewrite::NoRecord);
    };
    if recorded.queued_fold != queued_fold_digest(before)
        || queue_ref.is_some_and(|owner| owner != recorded.ref_name)
    {
        return Ok(RecordRewrite::NotThisQueue);
    }
    Ok(RecordRewrite::Rewrite(WorktreeBaselineIdentity {
        wal_sequence: after_last_seq,
        queued_fold: queued_fold_digest(after),
        ..recorded
    }))
}

/// Read the worktree's recorded baseline. `None` when the file is absent or empty (no record has ever
/// been written -- a pre-0.56.0 repository, or one last written by a binary that did not know about
/// this file) **or** when its one record does not parse (treated the same, conservatively: migration
/// safety, not a new failure mode -- the write ordering in this module's own doc means a torn record
/// cannot occur in practice, so this tolerance exists for forward compatibility, not a known crash
/// window).
pub(crate) fn read_worktree_baseline(
    layout: &RepositoryLayout,
) -> Result<Option<WorktreeBaselineIdentity>> {
    let relative = baseline_record_path();
    let Some(bytes) = read_file_if_exists(layout.repository_mutation_root(), relative)? else {
        return Ok(None);
    };
    if bytes.is_empty() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&bytes);
    let Some(line) = text.lines().next() else {
        return Ok(None);
    };
    let fields: Vec<&str> = line.split(' ').collect();
    let [
        magic,
        ref_name,
        baseline_field,
        wal_sequence_field,
        queued_fold_field,
    ] = fields.as_slice()
    else {
        // Deliberately also catches a pre-W2c, four-field `v1` record: migration safety, R1's own
        // "no record" fallback, never a misparse (the magic string itself was bumped to `v2` too,
        // so this arm is reached on field count alone even if a future format reused the same
        // number of fields by coincidence).
        return Ok(None);
    };
    if *magic != RECORD_MAGIC {
        return Ok(None);
    }
    let Ok(canonical) = validate_local_branch_ref(ref_name) else {
        return Ok(None);
    };
    let baseline = if *baseline_field == GENESIS_MARKER {
        Some(None)
    } else {
        baseline_field.parse::<ObjectId>().ok().map(Some)
    };
    let wal_sequence = wal_sequence_field.parse::<u64>().ok();
    let queued_fold = digest_from_hex(queued_fold_field);
    match (baseline, wal_sequence, queued_fold) {
        (Some(baseline), Some(wal_sequence), Some(queued_fold)) => {
            Ok(Some(WorktreeBaselineIdentity {
                ref_name: canonical,
                baseline,
                wal_sequence,
                queued_fold,
            }))
        }
        _ => Ok(None),
    }
}

/// Establish the worktree's baseline record for a freshly initialized repository (`init`/`setup`,
/// R1): a genesis record for `heads/main`, the current branch `RepositoryLayout::init` itself
/// establishes (RFC 151 §2.1). A no-op when a record already exists -- `init`/`setup` on an
/// already-initialized repository must not clobber a record a later `commit`/`seal`/`branch
/// switch`/checkout has since advanced, the same "only when absent" rule `init`'s own current-branch
/// pointer write follows.
///
/// **And a no-op where the repository holds anything** (0.64.0 Series 2e I2): the record asserts that the worktree holds what it
/// names, and `init` checks no such thing over a published ref or a queued commit. Written there, an unborn `heads/main` record made
/// the next `branch switch` leave `main`'s files, which the next `commit` then recorded. A missing record is read from the ref instead.
///
/// Called from the CLI (`run_init`, `run_setup`), not from
/// `foundation::layout::RepositoryLayout::init` itself: `foundation` is this crate's base layer, and
/// this module already depends on it (`fsutil`, `layout`) -- calling back into it from inside
/// `foundation` would be the cycle the boundary-check gate exists to catch.
pub fn record_initial_worktree_baseline(layout: &RepositoryLayout) -> Result<()> {
    // Writing nothing needs no lock: at worst the record stays missing, which no command reads as an assertion.
    if read_worktree_baseline(layout)?.is_some() || holds_anything(layout) {
        return Ok(());
    }
    // 0.64.0 Series 2d I1: every other writer of the record holds the active lock. So does this one, and it looks again under it: a
    // `branch switch` that wrote the record meanwhile keeps it, and so does a ref or a queued commit made meanwhile.
    let _lock = ActiveLock::acquire_for_write(layout, DEFAULT_ACTIVE_NAME)?;
    if read_worktree_baseline(layout)?.is_some() || holds_anything(layout) {
        return Ok(());
    }
    record_worktree_baseline(layout, "heads/main", None, 0, &[])
}

/// Whether a ref is published or anything is queued. A store or a queue that does not read counts as holding something: the answer
/// decides only whether `init` asserts that the worktree is empty.
fn holds_anything(layout: &RepositoryLayout) -> bool {
    let published = crate::refs::ref_log_summary::something_is_published(layout).unwrap_or(true);
    let queued = Wal::for_layout(layout, DEFAULT_ACTIVE_NAME)
        .replay()
        .map_or(true, |replay| {
            !replay.records.is_empty()
                || replay.trailing_partial_bytes != 0
                || replay.has_item_failure()
        });
    published || queued
}

/// `ref_name`'s live identity, right now (R2): the sealed baseline it currently resolves to, plus the
/// active WAL's sequence number and (0.56.0 step W2c) the content-identity digest over its queued
/// patch ids, in WAL order, if it owns `ref_name` and is non-empty, else `0`/the empty digest.
/// `active_replay` is a parameter, not read here, so a caller that already decoded the active WAL
/// this call (every one of this function's three callers does) is not made to decode it a second
/// time -- the same reasoning `resolve_folded_worktree_baseline`'s own doc comment gives for taking
/// it as a parameter.
pub(crate) fn live_baseline_identity(
    layout: &RepositoryLayout,
    ref_name: &str,
    active_replay: &WalReplay,
) -> Result<WorktreeBaselineIdentity> {
    let canonical = validate_local_branch_ref(ref_name)?;
    let baseline = match resolve_worktree_baseline(layout, &canonical)? {
        WorktreeBaseline::Published { baseline_block, .. } => Some(baseline_block),
        WorktreeBaseline::Genesis => None,
    };
    let (wal_sequence, queued_fold) = if active_replay.records.is_empty() {
        (0, empty_queued_fold_digest())
    } else {
        match active_ref_ownership(layout, &canonical)? {
            ActiveRefOwnership::Owned => {
                let wal_sequence = active_replay.records.last().map_or(0, |record| record.seq);
                let ids: Vec<ObjectId> = active_replay
                    .records
                    .iter()
                    .map(|record| record.envelope.object_id())
                    .collect();
                (wal_sequence, queued_fold_digest(&ids))
            }
            ActiveRefOwnership::OwnedByOther(_) => (0, empty_queued_fold_digest()),
        }
    };
    Ok(WorktreeBaselineIdentity {
        ref_name: canonical,
        baseline,
        wal_sequence,
        queued_fold,
    })
}

/// [`compare_worktree_baseline`]'s answer -- **the one shared predicate** (R2): "the worktree's
/// recorded state, compared with the ref's state," consumed by `commit`'s guard, both directions of
/// `branch switch`, and `worktree-status` -- not four independently-written comparisons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WorktreeBaselineComparison {
    /// No record exists. Treated exactly like `Current` by every caller (R1's migration-safety rule) --
    /// kept as its own variant only so a caller that wants to say so (`worktree-status`) can.
    NoRecord,
    /// The recorded and live baseline blocks are the same content, whatever ref either names.
    Current,
    /// The record is stale: its baseline block is not the one `ref_name` resolves to now. Carries
    /// both for the caller's own message -- including each one's `ref_name`, which a caller may use
    /// for its own secondary purposes (which sentence to print; whether the record even claims to
    /// describe the ref being asked about) even though ref identity plays no part in `Current` vs
    /// `Behind` itself (see [`compare_worktree_baseline_with_live`]'s own doc for why).
    Behind {
        /// What this worktree was last recorded as matching.
        recorded: WorktreeBaselineIdentity,
        /// What `ref_name` resolves to right now. Boxed (0.56.0 step W2c, `clippy::
        /// large_enum_variant`, found growing this identity by a 32-byte digest): no call site
        /// reads this field today (every destructure is `Behind { recorded, .. }`), so boxing it
        /// costs one allocation on the cold, already-refusing/resyncing path and nothing on the
        /// common `NoRecord`/`Current` ones, rather than shrinking the identity itself or the
        /// digest it carries.
        live: Box<WorktreeBaselineIdentity>,
    },
}

/// Whether the worktree's recorded baseline already matches `ref_name`'s state **as it stands
/// right now** -- `Current` or `NoRecord` (R1's "treated as matching" rule, the same one every
/// other caller of `WorktreeBaselineComparison` already applies), never `Behind` (0.56.0 step
/// W2e). `pub`, not `pub(crate)`: `seal` lives in `prikk-cli`
/// (`crates/prikk-cli/src/seal.rs`), not this crate, and is the one external caller -- the same
/// shape [`record_worktree_baseline`] beside it already has.
///
/// **Why `seal` needs this, stated once here rather than at each call site.** Before this round,
/// `seal` wrote the worktree-baseline record unconditionally to match the newly sealed tip,
/// whether or not the worktree's own files actually reflected what was just sealed. That is
/// correct for every *ordinary* commit (the worktree's own files are always what `commit`
/// packaged, since `commit` authors from whatever is on disk), but `rollback-draft
/// --append-inverse` queues a patch straight onto the active WAL **without ever touching the
/// worktree** -- so after sealing its queued inverse, an unconditional record write would claim
/// the worktree now matches a tip it was never actually written to match. The next self-switch
/// would then read that lie as `Current` (trivially: both the record and the live ref were just
/// written by the same `seal`) and silently no-op instead of resyncing, even though
/// `worktree-status` independently still correctly flags the worktree as dirty -- `seal` draining
/// the queue is not supposed to also assert something about files it never wrote.
///
/// `seal` calls this once, before draining the active WAL, passing exactly the WAL it is about to
/// drain (`active_replay` in `compare_worktree_baseline`'s own sense: the sealed tip `ref_name`
/// resolves to right now, plus this exact queue folded on top) -- precisely "the fold being
/// sealed," before any write moves it. Only when this reads `true` does `seal` advance the record
/// to the new tip, exactly as it always did; otherwise it leaves the record exactly where it was,
/// so the *next* comparison correctly reads `Behind` against the (now empty, post-seal) active
/// WAL and resyncs through the ordinary, verified-anchor `branch switch` path.
pub fn worktree_baseline_matches_fold_being_sealed(
    layout: &RepositoryLayout,
    ref_name: &str,
    active_replay: &WalReplay,
) -> Result<bool> {
    Ok(matches!(
        compare_worktree_baseline(layout, ref_name, active_replay)?,
        WorktreeBaselineComparison::Current | WorktreeBaselineComparison::NoRecord
    ))
}

/// Compare the worktree's recorded baseline against `ref_name`'s live state (R2).
pub(crate) fn compare_worktree_baseline(
    layout: &RepositoryLayout,
    ref_name: &str,
    active_replay: &WalReplay,
) -> Result<WorktreeBaselineComparison> {
    let live = live_baseline_identity(layout, ref_name, active_replay)?;
    compare_worktree_baseline_with_live(layout, live)
}

/// [`compare_worktree_baseline`], for a caller that already has `ref_name`'s live identity in hand
/// from work it did anyway (0.56.0 step W2, measured need: `worktree_status` already calls
/// `resolve_folded_worktree_baseline`, which itself calls `resolve_worktree_baseline` internally --
/// re-deriving the live baseline a second, independent time through [`live_baseline_identity`] read
/// the object/pointer index an avoidable extra time, enough to trip `store_size_independence`'s own
/// ref-count ceiling. The comparison logic itself -- the one predicate R2 asks for -- lives here,
/// exactly once; [`compare_worktree_baseline`] above is the convenience wrapper for every caller that
/// has not already resolved the live side.
pub(crate) fn compare_worktree_baseline_with_live(
    layout: &RepositoryLayout,
    live: WorktreeBaselineIdentity,
) -> Result<WorktreeBaselineComparison> {
    let Some(recorded) = read_worktree_baseline(layout)? else {
        return Ok(WorktreeBaselineComparison::NoRecord);
    };
    // Deliberately `baseline` **and, as of 0.56.0 step W2c, `queued_fold`** -- never `ref_name`,
    // and never the raw `wal_sequence` number (all three found by testing against the real suite,
    // not assumed up front).
    //
    // **`queued_fold`, added this round:** `baseline` alone cannot see a producer that moves only
    // the *queued* fold without touching the sealed block at all (`rollback-draft
    // --append-inverse`, confirmed by reading `rollback/draft.rs`: it appends a signed inverse
    // patch directly to the active WAL and never calls `record_worktree_baseline`). Before this
    // round, such a move read as `Current` even though the worktree's physical files no longer
    // matched the ref's real, folded state -- a found risk from W2b's own round, closed here. The
    // comparison is over the queued patch ids' own content identity, in WAL order (see
    // [`queued_fold_digest`]'s own doc), never the raw `wal_sequence` count: an identical commit
    // retried after a crash reuses the same patch id, so the digest is unchanged even though two
    // independent `wal_sequence` readings taken before and after the crash could plausibly differ
    // by implementation accident; a `doctor` repair that removes one specific queued patch changes
    // the digest (correctly: the fold really did move), which a raw count alone could not
    // distinguish from "gained one" without inspecting identity, defeating the point of a count.
    //
    // **Not `ref_name`:** the ruling's own words for the commit guard are explicit that state, not
    // name, is what governs -- "even if it named the same ref, that ref's current state has to match
    // what was recorded," which only reads one way round if a *different* ref whose current state
    // happens to match is equally fine. Measured directly: `branch create heads/topic --from
    // heads/main` (an ordinary new sibling branch, not the current one -- ouside this round's five
    // hazard cases entirely) leaves `heads/topic` at exactly `heads/main`'s own block, byte for byte,
    // until something actually changes it; a worktree recorded against `heads/main` committing onto
    // `heads/topic` immediately after is not a hazard -- nothing the new state added is missing from
    // this worktree, because there is nothing new yet. Requiring `ref_name` equality too refused that
    // real, pre-existing CLI test (`dc61_branch_closure::corruption_detection_for_pointer_loss_is_
    // unchanged_by_dc61`) outright. Every one of this round's five required hazard cases is still
    // caught by `baseline` alone: each one changes the *sealed content* a ref resolves to (a merge, an
    // adopt, a sealed claim, a freshly-created block with real content, or a genuinely different
    // sealed branch) -- `ref_name` was never load-bearing for detecting any of them, only for phrasing
    // the refusal afterward (kept for that, in `Behind`'s own fields).
    //
    // **Not `wal_sequence`:** every one of the five hazard cases moves `baseline` itself, never only
    // `wal_sequence` alone, so comparing it too catches nothing `baseline` does not already catch --
    // while actively breaking two legitimate shapes it cannot tell apart from a hazard: (1) a crash
    // between `commit`'s own WAL append and its own record-write (not bracketed by any lock-spanning
    // marker the way `branch switch`'s writes are) leaves the record naming *fewer* queued patches
    // than the WAL durably holds; retrying the identical commit (the WAL layer's own append-dedup
    // already makes that safe) must still succeed, not be refused by this guard over a record that
    // merely has not caught up to its own writer's last attempt. (2) a doctor repair verb that
    // discards or truncates damaged WAL records (`discard_damaged_commits`,
    // `Wal::truncate_trailing_partial`) legitimately *reduces* the live queue below what the record
    // last named, with the ref and sealed baseline both untouched -- not a hazard, and not one of
    // this round's required write sites either (repair is doctor's own territory, RFC 166 D5).
    //
    // `ref_name` and the raw `wal_sequence` both stay in the stored/live identity (R1's own
    // recommendation, and genuinely informative in every message this module renders) -- they are
    // just not part of what makes two identities "the same" for the refusal/resync decision itself.
    if recorded.baseline == live.baseline && recorded.queued_fold == live.queued_fold {
        Ok(WorktreeBaselineComparison::Current)
    } else {
        // 0.56.0 P3b: a record that parses but names a Block this repository does not hold is
        // damaged derived state (a flipped hex digit still parses), exactly like one that does not
        // parse: it reads as no record, so no caller goes on to load a Block that is not there and
        // fail with an integrity error about objects that are intact. Checked only here, on the
        // `Behind` path, where the recorded Block is about to be loaded by the caller: `Current`
        // means the record names the very Block the live ref resolved to, so it is held, and the
        // common path pays nothing.
        if !recorded_baseline_block_is_held(&FileObjectStore::new(layout.clone()), &recorded)? {
            return Ok(WorktreeBaselineComparison::NoRecord);
        }
        Ok(WorktreeBaselineComparison::Behind {
            recorded,
            live: Box::new(live),
        })
    }
}

/// Whether the Block `recorded` names is held by this repository (a genesis record names none and
/// is always "held"). `false` only for a Block that is absent from the object store; a Block that is
/// present but damaged is still an error from the read, never a silent "no record" (damage to the
/// repository's own objects is not what this tolerates).
pub(crate) fn recorded_baseline_block_is_held(
    object_store: &impl ObjectReader,
    recorded: &WorktreeBaselineIdentity,
) -> Result<bool> {
    let Some(block_id) = recorded.baseline else {
        return Ok(true);
    };
    Ok(object_store
        .read_typed(block_id, ObjectType::Block)?
        .is_some())
}

/// Render an identity's state in words, for a refusal or status message: "Block <id>", "Block <id>
/// with N queued patch(es) folded on top", or "an unpublished (unborn) state" (with the same queued
/// suffix when `wal_sequence` is non-zero).
pub(crate) fn describe_identity(baseline: Option<ObjectId>, wal_sequence: u64) -> String {
    let base = match baseline {
        Some(block) => format!("Block {block}"),
        None => "an unpublished (unborn) state".to_string(),
    };
    if wal_sequence == 0 {
        base
    } else {
        format!("{base} with {wal_sequence} queued patch(es) folded on top")
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use crate::RepositoryLayout;
    use crate::test_gates::test_support::unique_temp_dir;

    fn block(byte: u8) -> ObjectId {
        ObjectId::from_bytes([byte; 32])
    }

    #[test]
    fn absent_record_reads_as_none() {
        let root = unique_temp_dir("worktree-baseline-absent");
        let layout = RepositoryLayout::init(root.clone()).expect("init");
        assert_eq!(read_worktree_baseline(&layout).expect("read"), None);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn genesis_record_round_trips() {
        let root = unique_temp_dir("worktree-baseline-genesis");
        let layout = RepositoryLayout::init(root.clone()).expect("init");
        record_worktree_baseline(&layout, "heads/main", None, 0, &[]).expect("record");
        let recorded = read_worktree_baseline(&layout)
            .expect("read")
            .expect("some");
        assert_eq!(recorded.ref_name, "heads/main");
        assert_eq!(recorded.baseline, None);
        assert_eq!(recorded.wal_sequence, 0);
        assert_eq!(recorded.queued_fold, empty_queued_fold_digest());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn published_record_round_trips_and_replaces_in_place() {
        let root = unique_temp_dir("worktree-baseline-published");
        let layout = RepositoryLayout::init(root.clone()).expect("init");
        record_worktree_baseline(&layout, "heads/main", Some(block(1)), 0, &[]).expect("record");
        let queued = [block(9), block(10)];
        record_worktree_baseline(&layout, "heads/main", Some(block(2)), 3, &queued)
            .expect("record again");
        let recorded = read_worktree_baseline(&layout)
            .expect("read")
            .expect("some");
        assert_eq!(recorded.baseline, Some(block(2)));
        assert_eq!(recorded.wal_sequence, 3);
        assert_eq!(recorded.queued_fold, queued_fold_digest(&queued));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn queued_fold_digest_is_order_sensitive_and_differs_from_a_subset() {
        let a = block(1);
        let b = block(2);
        // Order matters -- a reorder (impossible in practice, per this function's own doc, but
        // checked anyway since nothing about the hash itself would otherwise guarantee it).
        assert_ne!(queued_fold_digest(&[a, b]), queued_fold_digest(&[b, a]));
        // A `doctor` repair that removes one specific queued patch must change the digest, not
        // just shrink a count -- this is the whole reason `wal_sequence` alone was insufficient.
        assert_ne!(queued_fold_digest(&[a, b]), queued_fold_digest(&[a]));
        assert_ne!(queued_fold_digest(&[a, b]), queued_fold_digest(&[b]));
        assert_eq!(queued_fold_digest(&[]), empty_queued_fold_digest());
    }

    #[test]
    fn digest_hex_round_trips() {
        let digest = queued_fold_digest(&[block(7)]);
        assert_eq!(digest_from_hex(&digest_to_hex(&digest)), Some(digest));
        assert_eq!(digest_from_hex("not-hex"), None);
        assert_eq!(digest_from_hex(""), None);
    }

    #[test]
    fn describe_identity_renders_each_shape() {
        assert_eq!(describe_identity(None, 0), "an unpublished (unborn) state");
        assert_eq!(
            describe_identity(None, 2),
            "an unpublished (unborn) state with 2 queued patch(es) folded on top"
        );
        let id = block(3);
        assert_eq!(describe_identity(Some(id), 0), format!("Block {id}"));
        assert_eq!(
            describe_identity(Some(id), 1),
            format!("Block {id} with 1 queued patch(es) folded on top")
        );
    }
}

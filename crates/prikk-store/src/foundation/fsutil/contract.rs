//! The filesystem durability contract (DC-76): what prikk-store requires of a filesystem to
//! mutate a repository safely, stated as guarantees rather than primitives.
//!
//! **Why a trait, not prose.** A markdown description of "what we need" can drift from what the
//! code actually does, silently, the moment either changes without the other. A trait is checked
//! by the compiler: every mutation path in `anchored.rs` calls through [`DurabilityContract`], so
//! there is exactly one place that can state — and one place a future platform's implementation
//! must satisfy — what durability prikk-store depends on. `Linux` and, as of DC-81, `Macos` are the
//! real implementors (`super::anchored::LinuxDurability`, `super::anchored::MacosDurability`);
//! DC-82 added `NoDurability` (`super::anchored::none::NoDurability`) as the implementor for every
//! platform with neither — "unsupported" is a third implementor, not a `target_os` arm at each of
//! `anchored.rs`'s call sites.
//!
//! **Guarantee, not syscall — the whole point.** [`atomic_replace`](DurabilityContract::atomic_replace)
//! says "replace this file's content atomically, durably" — never "write a temp file and call
//! `renameat`". A method named after a primitive would already be platform-specific before a
//! second platform exists.
//!
//! [`durable_directory_entry`](DurabilityContract::durable_directory_entry) was originally the
//! worked example this contract was built around, and it was itself the one method that missed the
//! bar: it read "once this returns, every mutation made under `relative` since the last durability
//! point survives a crash" — a directory-scoped **batching** guarantee, shaped after `fsync` on a
//! directory fd rather than after any real caller's need. **DC-88 traced every caller in the
//! codebase and found none that wanted batching** — every other method above already bundles its
//! own transition-scoped directory sync as an integral part of *its own* guarantee (see each
//! method's doc comment), and this method's two real callers (`worktree.rs`'s checkout
//! materialization, confirming one file's presence is durable even when a call wrote nothing) only
//! ever wanted that narrower, single-entry confirmation. The method is restated accordingly: it
//! still resolves to `fsync` on the containing directory's fd on Linux, and (per DC-76 addendum-1,
//! confirmed against `rustix` 1.1.4's own source) `fcntl(fd, F_FULLFSYNC)`
//! (`rustix::fs::fcntl_fullfsync`) on macOS instead — `fsync` alone does not give the same guarantee
//! there, and stating the method as "fsync" would already have been wrong, before macOS was ever
//! implemented — but what it *promises* is now the requirement its callers actually rely on, not the
//! primitive that happens to satisfy it on POSIX.
//!
//! ## Cross-cutting invariants — properties every method must hold, not separate methods
//!
//! These are not enumerated as trait methods because every operation below needs all of them
//! simultaneously; stating them once here, and testing them once per operation in the conformance
//! suite (`super::tests::conformance`), is more precise than restating "...and refuses symlinks"
//! on every doc comment.
//!
//! - **G1 — root-anchored resolution.** Every path this contract accepts is resolved relative to
//!   the [`MutationRoot`] that authorized it, one path component at a time, with no-follow on
//!   every component including the last. A symlink swapped in anywhere along the path — not only
//!   at the final component — must not let a mutation escape the root.
//! - **G6 — regular-file validation.** Any operation that opens an *existing* final entry
//!   confirms it is a regular file before mutating it. A device, FIFO, or symlink that raced into
//!   the resolved path is refused, not silently operated on.
//! - **G7 — non-blocking opens.** No operation may block indefinitely because a FIFO or device was
//!   substituted at the resolved path.
//! - **G8 — concurrent-process-safe directory creation.** Two processes racing to create the same
//!   directory component must both succeed; the loser observes and validates what the winner
//!   created rather than erroring.
//!
//! ## Guarantee-to-method map
//!
//! | Guarantee | Method |
//! |---|---|
//! | G2 (atomic content replacement) | [`atomic_replace`](DurabilityContract::atomic_replace) |
//! | G3 (durable-after-return) | every method below returns only once its effect is durable; [`durable_directory_entry`](DurabilityContract::durable_directory_entry) confirms one entry's presence directly, without relying on any other method's write having happened in the same call |
//! | G4 (exclusive creation) | [`create_exclusive`](DurabilityContract::create_exclusive) |
//! | G9 (mode-bit isolation) | [`set_permission_bits`](DurabilityContract::set_permission_bits) |
//!
//! G5 (race-safe no-clobber publication) retired in DC-98: its only method, `publish_immutable`,
//! had zero production callers left after RFC 102 Stage 3's container cutover, and the ruling that
//! kept it (design-v1.md §12.3) named its own discharge condition -- Stages 4-5 shipping and showing
//! no loose-file use remained -- which DC-98's RFC confirmed met.

use std::path::Path;

use prikk_error::Result;

use super::anchored::MutationRoot;

/// What prikk-store requires of a filesystem to mutate a repository durably and safely. See the
/// module documentation for the cross-cutting invariants (G1, G6, G7, G8) every method upholds and
/// the guarantee-to-method map. `root` names the authority every path is resolved against; `relative`
/// is always relative to it, never absolute.
///
/// Deliberately **not** gated to any specific `target_os`: the whole point of this contract is a
/// platform-neutral statement of what the store requires, and a trait that vanishes on the
/// platforms it exists to enable would defeat that (DC-76 addendum-2 B1). The B1 repair's
/// `#[allow(dead_code)]` — needed because off Linux and macOS nothing implemented this trait — no
/// longer applies as of DC-82: `NoDurability` (`super::anchored::none::NoDurability`) is the
/// implementor for every platform without a real one, so the trait is used unconditionally now,
/// exactly the outcome the B1 repair's own doc comment predicted ("expected to stop applying the
/// moment a third platform implements this trait").
pub(crate) trait DurabilityContract {
    /// Replace `relative`'s content atomically and durably: a reader never observes a partial
    /// write, and a crash mid-replace leaves either the complete previous content or the complete
    /// new content, never a mix.
    fn atomic_replace(&self, root: &MutationRoot, relative: &Path, bytes: &[u8]) -> Result<()>;

    /// Durably append `bytes` to an existing regular file. RFC 102 Stage 5, design-v1.md §14.3/§14.5:
    /// requires the file to already exist -- does not create it, unlike this trait's other two
    /// "existing" methods' shared name might suggest before this note. This doc was stale from
    /// `d8f5240` until Stage 5 round 3 caught it; see that commit for why creating on append is unsafe.
    fn durable_append(&self, root: &MutationRoot, relative: &Path, bytes: &[u8]) -> Result<()> {
        self.durable_append_reporting_offset(root, relative, bytes)
            .map(|_| ())
    }

    /// [`Self::durable_append`], and **the file's length immediately before the append, read from the very descriptor the record is
    /// appended to** (`fstat` on that open file; no second open and no read of the file's content). This is what an object container's
    /// index entry records as its offset (RFC 102, the append-length round): the offset used to be the length of the whole container
    /// *read into memory* for the purpose, which made every object append read everything the store held. Every property of
    /// `durable_append` is unchanged -- the final component is never followed through a symlink, a non-regular file is refused, a
    /// missing file is refused, and a torn tail counts in the length -- because it is the same open, validated the same way.
    /// The caller holds the object-store lock, so nothing else appends between the `fstat` and the write.
    fn durable_append_reporting_offset(
        &self,
        root: &MutationRoot,
        relative: &Path,
        bytes: &[u8],
    ) -> Result<u64>;

    /// [`Self::durable_append_reporting_offset`] of `head` followed by `body`, **appended as one write without copying the two into
    /// one buffer** (0.59.0 P5b1a): `writev` on the `O_APPEND` descriptor on Linux and macOS. Every property of the single-buffer
    /// append is unchanged -- the same open and validation, the same length read from the descriptor, the same failpoints, one file
    /// sync -- and the bytes that reach the file are exactly `head` then `body`. **The default is the single buffer**: a platform
    /// without the vectored append (Windows) concatenates the two and appends them as it always did.
    fn durable_append_pair_reporting_offset(
        &self,
        root: &MutationRoot,
        relative: &Path,
        head: &[u8],
        body: &[u8],
    ) -> Result<u64> {
        let bytes = [head, body].concat();
        self.durable_append_reporting_offset(root, relative, &bytes)
    }

    /// 0.71.0 Series 3b: [`Self::durable_append_pair_reporting_offset`] **without its wait**: `head` then `body` appended in one write, the length before the append returned, and
    /// nothing made durable. The caller owes the wait: [`Self::sync_appended_file`] on this file **before** anything that names the record is written. The open and its validation are
    /// the durable append's (an existing regular file, no symlink followed). **The default is the durable append**: a platform without the override waits here, which is the stronger
    /// order (every record durable at once), and its [`Self::sync_appended_file`] then has nothing left to wait for.
    fn append_pair_reporting_offset_without_sync(
        &self,
        root: &MutationRoot,
        relative: &Path,
        head: &[u8],
        body: &[u8],
    ) -> Result<u64> {
        self.durable_append_pair_reporting_offset(root, relative, head, body)
    }

    /// 0.71.0 Series 3b: the one wait for every [`Self::append_pair_reporting_offset_without_sync`] made to `relative` since its last wait: **when it returns, every byte appended to
    /// the file before the call is durable.** It assumes nothing about the order in which those bytes reached the disk before it. The default is no wait, which is right for the
    /// default of the append (it waited).
    fn sync_appended_file(&self, _root: &MutationRoot, _relative: &Path) -> Result<()> {
        Ok(())
    }

    /// Append `bytes` to an existing regular file **and sync nothing** (0.66.0), for a derived file whose loss or torn tail reads as a
    /// miss: a cache. The open and its validation are `durable_append`'s. The default is `durable_append`: a platform without the
    /// override pays the sync.
    fn append_without_sync(
        &self,
        root: &MutationRoot,
        relative: &Path,
        bytes: &[u8],
    ) -> Result<()> {
        self.durable_append(root, relative, bytes)
    }

    /// Durably truncate an existing regular file to `len`.
    fn durable_truncate(&self, root: &MutationRoot, relative: &Path, len: u64) -> Result<()>;

    /// Durably overwrite `bytes.len()` bytes of an existing regular file, starting at `offset`, **in place**: no rename and no
    /// new name (RFC 168 §3.3). The length is unchanged; a caller that needs a new length truncates after the overwrite.
    fn durable_overwrite(
        &self,
        root: &MutationRoot,
        relative: &Path,
        offset: u64,
        bytes: &[u8],
    ) -> Result<()>;

    /// Durably truncate an existing regular file to empty. RFC 102 Stage 5, design-v1.md §14.8:
    /// requires the file (and its parent directory) to already exist -- does not create either, the
    /// same discipline `durable_append` follows and `durable_truncate` already did.
    fn durable_truncate_to_empty(&self, root: &MutationRoot, relative: &Path) -> Result<()>;

    /// Create `relative` **exclusively** — refuses if any entry already exists there — write
    /// `bytes`, and durably publish it. No code path through this method can silently overwrite
    /// existing content.
    fn create_exclusive(
        &self,
        root: &MutationRoot,
        relative: &Path,
        bytes: &[u8],
    ) -> std::io::Result<()>;

    /// [`Self::create_exclusive`] **for a lock file** (0.59.0 P5b3a, ruled P5b2a): the exclusive create, the body written and **the file synced, but no
    /// directory sync.** What a lock needs from the disk is a body that names its holder if the name survives a power loss; the *name's* durability
    /// is not needed (an absent lock after a power loss is a state an error exit already leaves, and the exclusion between live processes is the
    /// create itself, in the page cache). The default is [`Self::create_exclusive`]: a platform whose create never synced a directory (Windows) is
    /// already this.
    fn create_exclusive_without_directory_sync(
        &self,
        root: &MutationRoot,
        relative: &Path,
        bytes: &[u8],
    ) -> std::io::Result<()> {
        self.create_exclusive(root, relative, bytes)
    }

    /// [`Self::remove_if_present`] **for a lock file** (0.59.0 P5b3a): the unlink and **no sync at all**. A removal that does not persist leaves a stale
    /// lock with its whole body, which `unlock --yes` clears; it is the state a `kill -9` just before the removal already leaves. The default is
    /// [`Self::remove_if_present`]: Windows' removal never synced.
    fn remove_if_present_without_sync(&self, root: &MutationRoot, relative: &Path) -> Result<bool> {
        self.remove_if_present(root, relative)
    }

    /// Set `relative`'s permission bits on an existing regular file, accepting a "recorded mode"
    /// that carries file-type bits (e.g. `0o100_755`, matching a sealed `CreateFile`/`ChangePerm`
    /// operation's own `mode` field) without letting them influence what gets applied. **Not
    /// independently testable on Linux**: `fchmod`'s mode argument already ignores non-permission
    /// bits at the kernel level (confirmed by a reverted negative control — masking `mode & 0o7777`
    /// out of `LinuxDurability::set_permission_bits` before applying it produces byte-identical
    /// results to leaving the file-type bits in), so this masking is deliberate, defensive input
    /// handling for a reader's clarity, not a guarantee whose omission is Linux-observable. Left in
    /// the contract because a future platform's `fchmod`-equivalent may not be as forgiving.
    fn set_permission_bits(&self, root: &MutationRoot, relative: &Path, mode: u32) -> Result<()>;

    /// Durably remove `relative` if present; returns whether an entry was actually removed. Absence
    /// is not an error — the durability guarantee (the parent directory entry's removal, or its
    /// confirmed prior absence, is synced) holds either way.
    fn remove_if_present(&self, root: &MutationRoot, relative: &Path) -> Result<bool>;

    /// Durably remove `relative`, an **empty directory**, if present (0.59.0 step G2e); returns whether one was removed. Absence is not an error. A
    /// directory that holds anything is an error and is left as it was: this never removes a tree, and never follows a symbolic link (a link is not
    /// a directory to it). The parent's removal of the entry is synced.
    fn remove_empty_directory_if_present(
        &self,
        root: &MutationRoot,
        relative: &Path,
    ) -> Result<bool>;

    /// Ensure a relative directory tree exists, durably, tolerating a concurrent creator (G8).
    fn ensure_directory(&self, root: &MutationRoot, relative: &Path) -> Result<()>;

    /// Durably confirm that `relative` — an existing regular file — is recorded in its containing
    /// directory: once this returns, `relative`'s presence survives a crash, even when this call
    /// itself wrote nothing (DC-88; see the module doc for why this is stated as a single-entry
    /// confirmation rather than the directory-scoped batching guarantee it originally read as).
    /// `relative` names the **entry to confirm**, not the directory to sync — an implementor
    /// resolves and syncs `relative`'s parent internally.
    fn durable_directory_entry(&self, root: &MutationRoot, relative: &Path) -> Result<()>;
}

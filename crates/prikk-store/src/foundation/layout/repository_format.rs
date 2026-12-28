//! The repository format the authoritative `.prikk/FORMAT` marker selects, and what each format admits (moved out of `layout.rs`, 0.72.0).

/// Repository format selected by the authoritative `.prikk/FORMAT` marker.
///
/// RFC 103 retired format 1; RFC 102 Stage 3 retired format 2 the same way, RFC 102 Stage 4 did the
/// same again for format 3, RFC 102 Stage 5 did it once more for format 4, and RFC 102 Stage 6 does it
/// again for format 5 -- rejected at open (`read_repository_format`), not merely unsupported for
/// mutation, no variant naming it here. **This bump was sought and decided by the owner explicitly**
/// (design-v1.md §14.7, 2026-08-15) and Stage 6 follows the same precedent (design-v1.md §15.6):
/// Stage 6 Step 1 adds a B slot and a generation log for each of the three compacting containers, new
/// names `durable_append`'s strictness makes unsafe to leave undetected in an older repository. The
/// single remaining variant is kept as an enum rather than collapsed away, per design-v1.md §12.1's
/// own note: `require_current_format`'s disk re-read is a real runtime check (RFC 103 Increment B was
/// abandoned specifically because of it), so the enum's *shape* still carries meaning and is not free
/// to simplify away.
///
/// **"Format 2"/"format 3"/"format 4"/"format 5"/"format 6" here name the on-disk repository layout**
/// (loose objects/refs vs. RFC 102's containers) **-- a different axis from DC-40's "format-2" wire
/// schema** (`block_state.rs`, `state_root.rs`, `format.rs`'s Block/Patch shape and Merkle rules),
/// which no RFC 102 stage touches and which keeps its own "format-2" name regardless of what this
/// enum's current variant is called (design §8: "format-2's rejection of the ahead-log state" is
/// explicitly unchanged).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepositoryFormat {
    /// Format 6: RFC 102 Stage 6 Step 1's generation-aware index containers (ref pointer index,
    /// received-ref index, trust policy container), layered on every prior stage's container work,
    /// still writable under the unchanged DC-40 schema and state-root rules. **One record per object
    /// id.** (The name predates format 7; it is format 6, and is still read and written.)
    CurrentV6,
    /// Format 7 (RFC 156 §5b): format 6 plus **"an id may hold several records; the last is
    /// authoritative"**. Nothing else differs, so every format-6 repository is already a valid format-7
    /// repository, and `prikk format upgrade` changes only the marker. Older binaries refuse it at open.
    V7,
    /// Format 8 (0.57.0, Unicode repository paths): format 7 plus **"a repository path may be non-ASCII"**.
    /// Nothing stored differs, so every format-7 repository is already a valid format-8 repository, and
    /// `prikk format upgrade` changes only the marker. Its job is to cut off older binaries cleanly: one
    /// of them meeting such a path reads damage or silently admits it (measured, 0.55.0), where a
    /// marker they do not know is refused at open, uniformly, before any command's own logic runs.
    /// New repositories were created at format 8 until 0.60.0; an ASCII-only repository never needed to move.
    V8,
    /// Format 9 (0.61.0, the trust chain, RFC 172 §3A): format 8 plus **"every change to the adopted keys is a record appended to `trust/transitions.container`"**.
    /// Nothing stored differs at the upgrade, so `prikk format upgrade` changes only the marker (the chain begins with the first transition after it), and an older
    /// prikk, which would trust a removed key from the root epoch alone, refuses the repository at open. **An artifact's declared format stays 8** (the chain never
    /// travels, RFC 172 §8 item 2). Still read and written; a repository is created at it only by `init --repository-format 9`.
    V9,
    /// Format 10 (0.63.0, the trust anchor, RFC 172 §11): format 9 plus **"every chain append is followed by an append to `anchor/trust.container`, outside `trust/`, and a chain
    /// the anchor does not match, or an absent anchor, is `PRIKK-TRUST-CHAIN-BROKEN`"**. `prikk format upgrade` derives the adopted set first, then writes the anchor from the
    /// witness and the marker last. A prikk older than 0.63.0 would append to the chain without the anchor, so it refuses the repository at open. **An artifact's declared format
    /// stays 8**: the anchor, like the chain, never travels. New repositories are created at format 10.
    V10,
    /// Format 11 (0.69.0): format 10 plus **"the chain may hold a record that moves an already retired key's point earlier"** (`TransitionAction::MovePointEarlier`, tag 5). Nothing
    /// else differs. It exists to cut off older binaries cleanly: a prikk older than 0.69.0 reads such a record as damage and advises restoring a copy from before it, which
    /// would bring the wider point back, where a marker it does not know is refused at open (`unsupported format version: 11`). **Entered only on demand** by `prikk format upgrade
    /// --to 11` (a repository that never moves a point never needs it, and `init` still makes 10), and never left.
    V11,
    /// Format 12 (0.72.0): format 11 plus **an AUTHOR key can be retired here** (`TransitionAction::RetireAuthor`, tag 6) and **accepted work can be taken back** (`prikk sync unaccept`). A
    /// prikk older than 0.72.0 reads neither, so it is refused at open (`unsupported format version: 12`). **Entered only on demand** by `prikk format upgrade --to 12`; `init` still makes 10.
    V12,
}

impl RepositoryFormat {
    /// The number the `FORMAT` marker holds.
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Self::CurrentV6 => 6,
            Self::V7 => 7,
            Self::V8 => 8,
            Self::V9 => 9,
            Self::V10 => 10,
            Self::V11 => 11,
            Self::V12 => 12,
        }
    }

    /// Whether this format permits several records for one object id (RFC 156 §5b).
    #[must_use]
    pub const fn holds_several_records_per_id(self) -> bool {
        self.number() >= 7
    }

    /// Whether a repository path may be non-ASCII to **author** in this format (0.57.0). Authoring is
    /// where the format matters: a format-6 or format-7 repository refuses, naming `prikk format
    /// upgrade`, because writing such a path there would hand older binaries history they misread.
    #[must_use]
    pub const fn admits_non_ascii_paths(self) -> bool {
        self.number() >= 8
    }

    /// Whether a trust change is a chain record (0.61.0): format 9 and 10; a format-6, 7 or 8 repository writes the snapshot it always did and never reads a chain.
    #[must_use]
    pub const fn has_trust_chain(self) -> bool {
        self.number() >= 9
    }

    /// Whether the chain has an anchor (0.63.0, RFC 172 §11): format 10 only. At 9 and below the anchor is not written; one a format-9 repository holds is read as a prefix (0.64.0).
    #[must_use]
    pub const fn has_trust_anchor(self) -> bool {
        self.number() >= 10
    }

    /// Whether the chain may hold a record that moves a retired key's point earlier (0.69.0): format 11 and 12 (12 is 11 and more).
    #[must_use]
    pub const fn admits_move_earlier(self) -> bool {
        self.number() >= 11
    }

    /// Whether the chain may hold a record that retires an AUTHOR key, and whether accepted work can be taken back (0.72.0): format 12 only.
    #[must_use]
    pub const fn admits_author_retirement(self) -> bool {
        matches!(self, Self::V12)
    }

    /// Whether the repository has **the log of work taken back** (`prikk sync unaccept`, `.prikk/unaccepted.container`): format 12 only. `format upgrade --to 12` makes it empty
    /// **before** it moves the marker, so at 12 a missing log is damage.
    #[must_use]
    pub const fn has_unaccepted_log(self) -> bool {
        matches!(self, Self::V12)
    }
}

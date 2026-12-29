# Durability and Crash Recovery

What prikk makes durable, in what order, and what each crash leaves for the next command. For related concepts, see the [repository
layout and authority](./repository-layout.md) reference, the [data model](./data-model.md), and the [trust and threat
model](./trust-threat-model.md); the `verify` and `doctor` catalog is in [integrity and recovery
diagnostics](./integrity-recovery.md). Release-transaction durability, artifact identity, and evidence limits are documented separately in
[release, versioning, and compatibility](./release-compatibility.md).

## Core Caveats

- Prikk is early implementation software and is not a production Git replacement.
- Durability and recovery claims are supported by unit and integration tests and a real-kill sweep on Linux, not by a crash-matrix or
  fuzzing campaign ([which test holds which crash point](../contributing/crash-tests.md#crash-tests)).
- Repository mutation requires anchored relative no-follow path resolution, strict regular file sync, and the required install primitives,
  which prikk has on Linux, macOS and Windows. Windows' anchoring is not handle-scoped between path components the way Linux's and macOS's
  is; [platform support](./platform-support.md) gives that gap, the guarantee-by-guarantee table, and which commands a filesystem without
  those capabilities still runs.
- The ref pointer is a mutable convenience pointer (an entry in a shared, append-only container, not a file of its own), not a root of
  trust.
- `doctor` repairs are opt-in and narrow; they do not synthesize missing objects, signatures, trust policy, or key material.
- A lock left behind by a crash is cleared by an operator with `prikk unlock`; prikk never steals or expires a lock on its own, and
  `prikk doctor` names every held lock. A lock file's body is synced, its directory entry and its removal are not ([what a power loss
  can leave, and why that is safe](./concurrency-locking.md#what-a-lock-is-and-what-a-power-loss-leaves)). The lock and compare-and-swap
  boundary is in [concurrency and locking](./concurrency-locking.md).

## Commit Persistence Boundary

A successful `commit` appends an exact signed Patch envelope to the active WAL. The WAL append path rejects non-Patch envelopes and
unsigned Patch envelopes, writes a checksummed record, and required-syncs the WAL file. Any required file sync failure returns an
operation failure while retaining written state for replay.

That is the active-session persistence boundary. It does not mean the Patch is sealed into a Block, a RefState has been published, a ref
pointer moved, or the active WAL has been drained. Sealed history is created later by `seal`.

## WAL Replay and Tail Handling

WAL replay reads valid records from the start of the file. Each complete record carries magic, version, sequence, body length, checksum,
and the encoded signed envelope bytes.

Incomplete trailing bytes are reported separately as trailing partial bytes. **For the WAL, the tail is everything after the last sound
record, when no sound record follows it, whatever its shape** (RFC 162 rule 3): a genuine interrupted-append prefix, zeros, garbage, or a
last record whose header parses but whose own checksum does not match. If a sound frame (magic, a valid header, a body that passes its
checksum) starts anywhere in the remainder, the frame at that offset is not a tail; it is **interior damage**, reported as a failed record
at its offset, and the sound records after it are still read. **The only question that decides tail from damage is whether a sound record
follows the fault**, not the fault's own shape: a sound record anywhere behind it is always damage, and nothing behind it is always a
tail. A true tail is the only case `doctor --repair-wal-tail` truncates. Deciding by position rather than shape loses nothing, because a
repair keeps every byte it removes (below), including a record that was in fact a real write, torn in a way the file cannot tell apart
from a crash.

**The scan for a sound record has a work budget** (RFC 167): the bytes it hashes are at most 8 times the file's own size, shared across
every candidate it checks and every ordinary record check in the same read. Without it, a file packed with fake frame headers, each
claiming a body that reaches the end of the file, would cost time proportional to the square of its size. Once the budget runs out the
scan stops and the file is damage, not a tail: ambiguity always resolves to damage. The same bound (`SCAN_BUDGET_MULTIPLE`, `foundation/frame_resync.rs`)
applies to every other file with the identical scan: the object containers, the ref log, the pointer index, the received index, the trust keys, the
trust policy, the author keys, the generation logs, the trust chain, its witness, its anchor, the log of work taken back (format 12) and
the recovery log.

**An acknowledged commit is never removed as a tail.** A record whose own bytes are all present but whose checksum fails (bit rot, a
partial write the storage layer reordered) is, by the position rule, indistinguishable from a crash-torn prefix once nothing sound follows
it. So each commit also writes a small local witness: the ref name, the sequence number, patch id and frame hash of the last record it
acknowledges, a running hash over every acknowledged frame (it shows that a record before the last one was substituted), and the ref's
tip at that time, checked against the WAL independently of the WAL's own content. A never-acknowledged crash tail is still removed as a tail; an *acknowledged*
record that is now damaged or missing refuses instead (`verify` exits 1; `commit`, `seal` and `rollback-draft` refuse, naming it), and
`prikk doctor --discard-damaged-commits [--plan-only]` is its way out. The removed bytes are saved to the recovery log first, as
`--repair-wal-tail` saves them, and the witness is then rewritten to cover the sound prefix that remains.

**A repair keeps every byte it removes.** Before `--repair-wal-tail` truncates, it appends exactly the bytes it will remove to the recovery
log (`.prikk/recovery/log`, durably, under the same lock), and only then truncates; its output names the entry. `prikk doctor
--recovery-list` shows the entries by run, and `prikk doctor --recovery-restore <run id>` undoes the run, under the conditions in
[Initialized Layout](./repository-layout.md#initialized-layout) (the file is unchanged since the repair, its prefix is unchanged, and the files that give the bytes
their meaning are unchanged). The entry holds the raw WAL bytes, so a record removed by mistake can also be read from it: the removed region
starts at the recorded offset of the old WAL, with the same framing. If saving fails, nothing is truncated. The file is never authority:
`verify` reads it only to report its own state, which never changes `verify`'s exit status. Once the log is not needed, `prikk doctor
--recovery-clear` empties it in place (`--plan-only` previews this).

**What counts as a tail is not one rule for every framed file** (RFC 162, RFC 164):

- **The WAL and the pointer index** end at their last sound record (the position rule above), because the pointer index leads the log by
  design and gets the same repair as the WAL.
- **The object index** is a pure cache: a damaged tail or interior record there is never refused. A writer rebuilds it from the
  containers before appending; a reader falls back to scanning them.
- **The object containers** are classified by connectivity, not by position: an unparseable frame is a harmless remnant unless something
  still committed (a sealed block's state, a queued patch, a ref tip) needs the object it might have held.
- **The ref log** keeps its own positive rule: it truncates only a suffix that is a prefix of the record it expected to write next
  (`incomplete_tail_matches` and `truncate_incomplete_tail`, `refs/container.rs`). Two repairs reach it: `ref complete` for a tail that
  belongs to one ref's own pending publication, and `--repair-tails` for a tail no ref's pointer leads (the module documentation of
  `doctor/repair_tails.rs`).
- **The rest** (the received, author-key and trust-key indexes, the trust-policy container, the generation logs, the trust chain, its
  witness and its anchor, and the log of work taken back in format 12) use the position rule: the tail is everything after the last sound record, when no sound record follows. A
  *complete* record whose checksum or envelope fails is damage even when it is last ([below](#a-write-never-buries-a-crash-state-rfc-163)),
  and is refused, not truncated.

**Every repair that removes or rewrites repository state saves it first** (temporary files and caches hold nothing that is not
elsewhere, so `--remove-stale-temps` and `--rebuild-caches` save nothing): the WAL repair, `--repair-pointer-index-tail`, `--repair-tails` for
every file it truncates, `--rebuild-pointer-index`, `--discard-damaged-commits`, `--restore-queue-target`, `--remove-ref-candidates`,
`--cancel-import` and `--unaccept-all` (it keeps the damaged log of work taken back); `--repair-index` saves the ids it cannot re-derive, when there are any. **The one exception is a ref-log tail that
belongs to one ref's own pending completion**, truncated directly with no recovery entry as part of `prikk ref complete <ref>`'s own write
(`seal`'s retry is one instance of the same mechanism). A tail no pointer leads goes through `--repair-tails` instead, which saves it.

**The recovery log is written in place, so its saves do not depend on a rename.** A save is an append to an existing name, flushed, like
every other in-place write of repository state (RFC 168 §3.3). `init` creates the file; a repository an older release made gets it at its
first write ([what older releases left](release-compatibility.md#what-older-releases-left)). Nothing is ever truncated without the save
call returning success first, so on a running system a repair never drops bytes silently on any platform.

**What is written in place, and what is replaced whole** (RFC 168 §3.3, §3.4). State that cannot be rebuilt and that a writer changes is
rewritten in place and flushed, never renamed: the `FORMAT` marker (one write at offset 0: `10\n` over `9\n`, which the file grows into, and `11\n` or `12\n` over a marker of two digits, which it does not), the commit witness (overwritten from its first
byte, then its length set, never truncated first), the rename declarations, and a recovery restore (`overwrite_in_place_required`); the
current-branch pointer, `ref-name` and the worktree record (truncated, then written, `rewrite_in_place_or_create_required`). A torn write of
any of them is refused or rebuilt, never read as cleared. A file written whole for the first time, or one prikk can rebuild, is replaced
through a temporary file and a rename (`write_file_atomically`): the caches (the commit index, the replay-verified blocks, the lifecycle
cache, the trusted-history cache, the object index), `init`'s `FORMAT` and current-branch pointer, `branch switch`'s current-branch pointer when the current branch is unborn
(`write_current_branch_whole`), a lost `FORMAT` marker `format
upgrade` restores, the trust anchor's first write, and the trust-import journal; worktree files have their own (`write_worktree_file_atomically`). The callers of these functions are
the complete list. One consequence to know: a crash-torn append of a blob **whose content is itself a prikk container file** leaves a
partial frame with a sound frame in its payload; by the rule that is damage, and `doctor --repair-index` indexes the embedded frame as an
object. That object is content-addressed and nothing references it, so it changes no state root and no signed output.

**An import's waits (0.71.0).** `bundle import`, `archive import` and `sync accept` wait once on each object container a chunk of up to 4 MiB or 4,000 objects touched and once on the object index, where each object had two waits (its record and its
index entry): a 10,000-commit plain import on a disk went from 245 s to 1 s, and its files are the same bytes. A process killed or a machine that loses power mid-chunk keeps any subset of what the chunk wrote, in each file independently, as a prefix of the
bytes or as a prefix followed by zeros to the length written; the states are the ones above (present and unindexed, torn, or zeros nothing names), and the same import again finishes them. **A chunk whose wait failed is not retried.** If the wait on a container, or the append to the index, fails (an `EIO`), that import stops and does not try the same chunk again: on Linux a second `fsync` after a reported failure returns 0 for pages that never reached the disk, so the index would name them. The chunk's records stay in their containers, unnamed, as a stopped import leaves them, and the same import run again finishes it.

**An interrupted append in an object container is not damage unless something still needs it.** A container record is made durable before
its index entry is appended, so a frame that fails to parse (a genuine prefix, not a complete-but-invalid record) is what a crash between
the two leaves. **The object index is never the witness of this** (it is a pure cache): `verify` checks connectivity instead. Every object
a sealed Block's state, a queued Patch in any active session's WAL, or a ref tip references must exist and read. An unparseable frame is
reported as *possibly holding* a missing object, and named as one, only while connectivity reports something of that container's own type
still missing; otherwise it is a harmless remnant. `verify` and `doctor` report it as a warning (`interrupted appends: N`,
`PRIKK-DOCTOR-OBJECT-INTERRUPTED-APPEND`) naming the offset, and exit 0 unless connectivity itself fails, which fails `doctor` too; every
later object is still scanned and read. A frame an index entry names, that the containers cannot produce, stays a failed item. The active
WAL has no such case (an append refuses past a tail, so an interior partial frame is always damage), and the ref log keeps a failed item
for it, because nothing at the reader names a ref-log record.

**The same question for a complete object that names a missing reference** (RFC 164 Rule E): a sound Block whose own `parent_block_ids`,
`patch_ids` or `snapshot_blob_ref` names an object that does not exist. `verify` and `doctor` compute, fresh on every run, every object id
reachable from committed state (a ref, a received pointer, a queued patch, or a sealed block reached from them: a ref's RefState reaches
its target Block or Tag and its prior RefState lineage; a Tag reaches its target Block; a Block reaches its parents, patches, snapshot blob
and merge lineage). A Block with a dangling reference is damage only if it is reachable this way; otherwise it is an **unreferenced
remnant**, a warning naming the object and what it lacks, and `verify` exits `0` over it. No command removes a remnant. A remnant made
reachable afterward (a new branch created over it, say) is damage on the very next run, since reachability is never cached. **Only a
Block's own three reference fields get this treatment.** A `RefState`'s and a `Tag`'s references are existence-checked only where a ref
reaches them: a ref tip's target (a Block, or a Tag and then its Block) must exist when `verify` reads the ref (`ensure_ref_target_valid`,
`refs/verify/scan.rs`), and a received tip's previous RefState must exist (`verify_received_ref_state`, `verify.rs`). A RefState or Tag no
ref tip points at is not checked; a `RecognitionClaim`'s references are never existence-checked, by design (a claim never confers trust).

## Active Ref Metadata

The active WAL is paired with active ref metadata that records which local branch ref owns the non-empty WAL. A non-empty active WAL with
missing or malformed active ref metadata is an active-session integrity issue. Seal refuses that state rather than guessing which ref
should receive the WAL records. The same issue is raised when the metadata is present and well-formed but disagrees with the session's
own commit witness: a session cannot have two owners, so the two are checked against each other. Either shape refuses with the same text,
naming `prikk doctor --restore-queue-target --ref <ref> [--not-current-branch] [--plan-only]` (RFC 166 D5, as amended by §14) as the
way out: the ref always comes from the caller, never from the witness, and the previous metadata bytes are saved to the recovery log before
the file is rewritten in place (truncate, then write). The WAL here is already non-empty, so a tear between the truncate and the write can
leave the file empty; the saved bytes undo it, by `--recovery-restore <run id>`.

**Which branch the verb accepts** (RFC 166 §14). A Patch names neither its own ref nor its own base, so nothing in the queue says where it
belongs. With a readable commit record, `<ref>` must equal the record's own ref; without one, `<ref>` must be the caller's own current
branch (the resolver `commit` uses for its default) unless `--not-current-branch` is given, and the same flag is required when the current
branch cannot be resolved at all. A restored owner is final for the verb: a second restore refuses, as for any healthy session.

**The residual, accepted by the owner.** A queue made with an explicit `commit --ref X` (or `rollback-draft` on `X`) while the caller's
current branch was `Y` can be restored to `Y` without `--not-current-branch`, if the caller does not recognize their own commits in the
plan (which names each one's message and paths) and skips `--plan-only`. This reaches only a queue with no readable commit record: a
readable one already pins `<ref>` to itself.

An empty active WAL with leftover active ref metadata is local debris. Verification and doctor report that distinction so empty-WAL
cleanup is not confused with sealed-history corruption.

## Seal Publication Flow

`seal --allow-no-audit` publishes the active WAL through the repository storage layers in a fixed order:

1. Acquire the active lock.
2. Replay the active WAL and reject trailing partial bytes.
3. Reject an empty active WAL, or clean empty-WAL metadata debris where the command path permits it.
4. Require active ref metadata to match the requested local branch ref.
5. Verify the configured MAINTAINER signer against the repository-local trust policy.
6. Persist the signed Patch envelopes from the WAL into the object store.
7. Create a signed Block envelope.
8. Create a signed RefState envelope.
9. Construct the deterministic signed RefUpdate.
10. Append and required-sync the new pointer entry to the shared pointer-index container: the publication commit point. An append-only
    entry has no candidate value to stage first.
11. Append and required-sync exactly one signed RefUpdate record to the shared log container.
12. Confirm pointer/log agreement, then drain the active WAL and remove active ref metadata.

These steps leave out what `seal` also does. **Before its first write it refuses** while another ref's publication is incomplete, over
acknowledged damage the commit witness names, over any damaged WAL record (not only a trailing partial one), on a closed branch, and
when the history it would build on is history this repository no longer trusts. **After step 12** it writes the worktree's record
(`worktree.baseline`) to name the new Block, when the record matched the queue that was sealed.

The implementation is designed so interruption recovery lands on a checkable previous ref state or a checkable new published state. That
statement is bounded by the evidence in [which test holds which crash point](../contributing/crash-tests.md#crash-tests) below, and by what
[platform support](./platform-support.md) says each durability guarantee is on Windows.

If the active WAL's Patch IDs already match the current published tip, seal reconstructs the expected no-clock RefUpdate and finishes any
exact one-record pointer lead before cleanup. An existing complete matching record is not duplicated. If the already-published
transition cannot be checked exactly, seal fails closed.

## Required Filesystem Boundaries

Authoritative directories are traversed through anchored no-follow handles on the supported mutation paths. Missing directories are
created one component at a time, and each new name is established by syncing its parent before descent. Retry also re-syncs the parent of
an observed component instead of treating presence as proof of earlier durability.

Reads, metadata checks, and directory listings that authorize a mutation use the same retained root as the mutation. Replacing the visible
worktree or `.prikk` path therefore cannot redirect a check-then-mutate workflow to a different tree. Append retries classify an exact
retained complete record without duplicating it and re-sync the file and parent; required removal re-syncs its retained parent even when
the final entry is already absent.

The atomic replace (above) is a unique same-directory exclusive temporary, a complete file sync, an atomic replace rename, and a required
parent sync (`atomic_replace`, `foundation/fsutil/anchored/linux.rs`, and its macOS and Windows counterparts). An error after the rename
leaves the final name in place and returns failure for verification or retry; it does not blindly roll back visible state.

Object publication is an append to the object's type container, not the install of a file (the record is made durable before its index
entry; see *An interrupted append in an object container* above). A write of an id the repository already holds is a no-op when the stored
envelope is byte-identical to the candidate, a merge of signatures outside format 6 (RFC 156), and a refusal when the payload differs, or
when the signatures differ in a format-6 repository. No object temporary file exists. **The temporary files that do exist are the atomic
replace's** (`<file>.tmp.<pid>.<writer token>.<random>` beside the file it replaces): `verify` counts the ones whose writer is gone, and
`doctor --remove-stale-temps` removes them. A worktree write that is stopped leaves the same shape beside the worktree file it was to replace (0.71.0: with the writer token; 0.63.0 through 0.70.0 wrote none): the verb removes one whose writer is proved gone on this machine, and lists one it cannot judge without ever removing it.

Worktree writes and removals use separately named strict operations. Their errors propagate and may leave partial worktree effects, but
the worktree does not become repository authority. Lock removal from a guard destructor is explicitly best-effort, because destruction
cannot return an error.

## Ref Pointer and Ref Log Recovery

Ref publication uses a signed RefState object, a signed inline RefUpdate log record, and a mutable ref pointer entry in a shared,
append-only container. The pointer is useful for fast lookup, but it is not trusted by itself.

The ref store validates branch ref names, holds a ref-specific lock, rechecks the expected current RefState ID, then durably appends the
new pointer entry (the publication commit point) before appending the committed log record. An append-only entry has no candidate value
to stage first, so there is no separate write-then-promote step: the append either lands durably or it does not.

Verification jointly classifies pointer and log state. A pointer leading the log by exactly one expected transition is an interrupted
publication and makes `verify` fail. If the final log frame is structurally incomplete (a genuine tail, never a complete damaged record),
the completion path below may truncate and sync only the container's own trailing incomplete suffix before the append; a torn tail
belonging to one ref never enters any other ref's filtered record sequence, so it cannot block a different ref's publish or repair. Fully
framed checksum-invalid or malformed records are never truncation-safe: `--repair-tails` refuses on them.

Pointer/log agreement with the matching active WAL and metadata still retained is incomplete cleanup, not a healthy repository state.
Verification returns non-zero and unrelated mutation stays blocked until the completion path below revalidates the transition, appends
nothing new, and removes active state.

### `prikk ref complete <ref>` (RFC 165 R4)

The general completion verb; `seal`'s retry is one instance of the same mechanism. Every condition is evaluated before any write, in order:
(a) the leading `RefState` verifies under the current trust policy, signed by an adopted maintainer key (**any** adopted key, not only the
one that started the publication); (b) it chains: its ref name, its previous state equal to the log's own tip, the next sequence; (c) its
target exists, with the kind the ref requires; (d) for a publication that consumed the active WAL (`seal`, `sync seal`), the retained WAL
evidence still matches; (e) there is no complete damage anywhere in the ref log or the pointer index. Any one failing refuses, writing
nothing.

`--plan-only` prints the ref, the leading `RefState` id, its signer key id, its target and kind, the log tip it chains to, the sequence,
the completing key, and any partial tail it would remove: the same plan a real run prints before writing, from the same computation.

**The write:** one signed ref-log record, by the completing key, through the write path ordinary publication's completion uses.

### `prikk doctor --rebuild-pointer-index` (RFC 165 R5)

The way out when the *pointer index*, not the ref log, is damaged or untrustworthy: a complete damaged pointer-index record, or a stale
pointer reading behind the log (commonly because the damaged record is the ref's own newest one, so the damage-tolerant reader falls back
to an older, sound entry). It re-derives every ref's state from the ref log directly, structurally and **never trust-filtered**: no
signature is re-checked for a record already durable in the log; only a *current* lead re-enters trust, by the `ref complete` rule above.

**It refuses, writing nothing**, if the ref log itself has damage or a tail (the rebuild's source must be sound first), if the pointer
index's own container or its generation log has a tail (both named `--repair-tails`), or if **any** lead anywhere in the repository is
completable: completing it is the correct fix, and a rebuild would otherwise drop an authorized transition. A lead that fails the `ref
complete` rule is **dropped** and named, unless it fails only by depth: more than one transition ahead while every `RefState` in it still
verifies and chains back to the log. Dropping that would discard every one of those transitions, so it is **refused** instead, naming the
ref and the depth, with the way back (restore the ref log from a copy, then run the rebuild again). A merely stale pointer (behind the log)
is **restored**, a distinct outcome from either: nothing authorized is discarded.

`--plan-only` prints, per ref, its state before and after, and every dropped lead or restored ref: the plan a real run writes from.

**The write:** truncates the ref-pointer index's other slot, writes the rebuilt records, then switches the generation log to it, atomically,
as `compact` does for the same container; the old slot survives until the next compaction. **Only when some ref's state would change:**
when the pointer index already matches the log for every ref, a real run writes neither a new slot nor a new generation record, and prints
`pointer index already matches the log; nothing written`.

**The way back:** before switching away from the live slot, a real run saves a full copy of it, the rebuilt slot's earlier bytes, and the
generation log's bytes before and after, to the recovery log under one run; `prikk doctor --recovery-restore <id>` undoes the switch byte
for byte, rewriting both slots and appending a generation record naming the old slot live again. A restore refuses, and writes nothing, if
anything since has changed what it would overwrite, most notably an ordinary write landing in the rebuilt slot (a new branch, a
publication): its saved hash, checked at restore time, is what catches that.

## A Write Never Buries a Crash State (RFC 163)

**Before an append, the writer confirms under its lock that the file ends at its last sound record. If it does not, it refuses before
appending to that file**, naming the file, the byte offset where the sound content ends, how many bytes follow, and the way out. Without
this, an append behind a torn tail would turn an accepted crash state into permanent damage. For the trust-key and trust-policy containers
together, the received index, and every generation log, this is also a whole-operation guarantee: the command writes nothing at all when
it refuses (for the received index, only `bundle import` makes the check; see its bullet below). For the pointer index and the author-key container it is narrower: only the guarded file itself is left untouched (each bullet
below says what else the command may already have written, and why that is harmless).

**Readers and repairs use the same position rule** (RFC 164 Rule A). A tail is a record whose header or body is incomplete, or bytes that
are not a record header at all (no magic, or an unknown version), when nothing sound follows: a torn prefix, zeros, or garbage all count,
and readers tolerate it. `verify` and `doctor` report a tail (a warning, naming the file, the offset, the byte count and the repair) and
interior damage (a sound record following bad bytes) separately. `prikk doctor --repair-tails` truncates every tail across every file
`prikk doctor --repair-tails --plan-only` lists ([listed here](integrity-recovery.md#doctor-repair-boundary)) in one run, saving what it removes first, and refuses before
touching anything if any covered file has interior damage.

**A complete record is never a tail, even when it is last** (RFC 164 §9). A crash can only interrupt a write, so everything a crash leaves
is *incomplete*; a complete record was fully written, and a failing checksum on it is corruption after the fact. For files whose last record
carries a decision (the trust policy's latest snapshot, a generation log's live slot, the pointer index's newest pointer), removing it
would silently re-assert the *previous* decision: a single flipped byte in the trust policy's newest snapshot, then a repair, would re-trust
a key that snapshot had just removed. So a complete record whose checksum or envelope fails is damage, even when last: `verify` fails and
names it; `--repair-tails` and `--repair-pointer-index-tail` refuse and change nothing; readers fail closed on it as on any interior damage,
never resolving to an older, undamaged state. **The cost, accepted knowingly:** a single corrupted byte in the last complete record of one
of these files stops the commands that read that file (for the pointer index's generation log, nearly every command). The way out is
`prikk doctor --rebuild-pointer-index` for the pointer index ([above](#ref-pointer-and-ref-log-recovery)), or restoring the file from a
copy. **The WAL is deliberately not part of this**: removing its damaged last record loses a queued commit, which is saved to the recovery
log and disclosed (a loss of work in progress, not a rollback of committed trust or ref state), and the commit witness tells a crash from
later damage there, so an acknowledged record is never removed as a tail.

**The checksum decides whether a record is complete, not its header** (RFC 164 §9.2). Any one of the header's magic, version and length
fields can itself be the corrupted byte. At a tail candidate, the checksum is recomputed with the format's own real magic and version
constants (never the stored, possibly corrupted bytes at that offset) over two candidates: the body the stored length claims, and the body
that runs to the end of the file (catching a corrupted length field). A match either way means the record is complete, whatever its header
says; only corruption of the checksum or the body itself still resolves as a tail when nothing sound follows. One shared helper
(`frame_resync::complete_by_checksum`) is called by the decoders of the trust keys, the trust policy, the author keys, the received index,
the three generation logs, the pointer index and the ref log, and by their write-side tail scans, before any of those header fields is
trusted. The trust chain's frames (the chain, its witness, its anchor and the log of work taken back) call it too. A
store-level test per decoder of the first list flips every single byte offset of one complete record and asserts none of them decodes to a tail. **What this
does not catch:** corruption spanning more than one field of the last record at once (a zeroed sector, say) can still read as a tail; the
rule resolves one field's corruption against an otherwise intact record. The WAL keeps its own rule here too.

**A publishing command checks the pointer index before it writes its own content objects** (RFC 164 Rule D). `seal`, `tag create`,
`merge` and `sync seal` each run the pointer index's tail and damage check at the top of the command, before writing their Patch and Block
objects, so a refusal there leaves nothing behind; the same check runs again at the compare-and-swap step before the RefState write.
`branch create` writes no content object before that step, so its one check is already the first. A new author's first commit runs the
author-key container's check at the top of `author_worktree_patch`, before the commit's blob, object-index, commit-index and lifecycle-cache
writes, and again before the WAL append. In every case, the retry after the repair reuses whatever was already durably written rather than
writing it again.

**It refuses only when that write would actually append.** An operation that turns out to be a no-op for one of these files (re-adding a
maintainer key already adopted under the same public key, removing one that was never adopted, a commit by an author whose key material
is already recorded) appends nothing and is unaffected by a tail on that file. The check still runs and reads what the operation already
reads; only the refusal is conditioned on an append.

**The guarded files, and the way out:**

- **The pointer index.** `seal`, `tag create` (and `sync adopt-tag`), `merge`, `sync seal` and `branch create` refuse over its tail,
  naming `prikk doctor --repair-tails` (`--repair-pointer-index-tail` truncates the same tail alone). A
  refusal over the tail precedes every content-object write these commands make, so the retry starts clean.
- **Trust keys and trust policy, together.** `trust maintainer add` and `remove` (and the other trust writers) decide both containers'
  tails before either is appended to, so the whole operation writes nothing when it refuses, whichever container's tail caused it. The way
  out: `prikk doctor --repair-tails`, then the command again.
- **The received index.** `bundle import` (never `sync accept`, which does not touch the received namespace) refuses **before its first
  write**, before even the bundle's own objects are written, in the pre-write phase where a refused import writes nothing at all. It also
  refuses on a damaged entry, not only a torn tail, so it never appends behind damage `verify` has already reported. The way out for a
  tail: `prikk doctor --repair-tails`, then the import again; interior damage gives no truncation advice. `received remove` also refuses over
  a tail in the received index or its generation log, before it writes (`--plan-only` is unaffected). **`archive import` makes no such
  check, with or without `--adopt`, when it lands a received ref:** over a tail it appends behind it, exits `0`, and `verify` then reports
  a damaged entry that `--repair-tails` refuses to cut. `commit` and `seal` go on; `archive export` refuses.
- **The ref log.** `bundle import --adopt` and `archive import --adopt` make no such check either, when they adopt a new branch or advance
  one. Over a torn ref log they append behind the tail and exit `0`; `verify` then fails with a damaged ref log record, `--repair-tails`
  refuses to cut it, and `commit` and `seal` refuse in that repository for good. `archive export` there exits `0` and writes an archive
  that `archive verify` and `archive import` refuse: it is no backup. **Before an adopting import, or any `archive import`, run
  `prikk verify`; if it warns of an incomplete tail, run `prikk doctor --repair-tails` first.** If it has happened, no history is lost: make
  a bundle of each branch with `prikk bundle export --ref <branch>` and adopt each in a new repository with `prikk bundle import --adopt`.
  Do not use an archive of the damaged repository.
- **The trust chain, its witness and its anchor.** A trust change completes the witness and the anchor behind the chain before it appends
  to the chain, and refuses, writing nothing, over a tail in any of the three, naming `prikk doctor --repair-tails`.
- **The log of work taken back (format 12).** `sync unaccept` and `sync accept` refuse behind a tail in it, naming
  `prikk doctor --repair-tails`, rather than append.
- **The author-key container.** A commit by an author key id not yet recorded refuses at the top of `author_worktree_patch`, before it
  writes anything, and again immediately before the WAL append; a commit by an already-recorded author key id reaches only the second
  check. The way out: `prikk doctor --repair-tails`, then the commit again.
- **The generation log, at each of the three compacting containers** (the pointer index, the received index, the trust policy container).
  `compact` refuses before its first write (before the retired slot is truncated), and only when it would write: a `--plan-only` preview
  writes nothing and is unaffected. The way out: `prikk doctor --repair-tails`, then `compact` again.

**Where each check reads from.** No new whole read was added where an existing one carries the answer: the pointer index's guard rides the
replay that `ensure_current_matches`'s compare-and-swap check already performs; the trust-key and trust-policy guards ride the replay
`add_trusted_maintainer` and `remove_trusted_maintainer` perform to compute the current key ids; the author-key guard rides
`check_author_key_conflict`'s replay; the generation-log guard rides `resolve_live_slot`'s. Only the received index's guard is a read of
its own, in `bundle import`'s pre-write phase, because `write_received_pointer` reads nothing before appending (there is no
compare-and-swap to enforce). It grows with every import that records a pointer, not only with the number of distinct remote refs
(`compact` reclaims stale entries). Measured on a release build (the 0.48.0 CHANGELOG entry, in `changelog/0.40-0.49.md`), a tail-only walk (no entry decoded) against a full decode: 1,000 entries
(159 KB), 182 µs against 256 µs; 10,000 entries (1.6 MB), 1.65 ms against 2.01 ms. Both are linear in the file's size, since telling a
sound record from damage means checksumming every byte.

**Not covered, on purpose.** The object index is rebuilt by a writer before it appends, rather than refused. The object containers keep
their connectivity classification, and `verify` and `doctor` print an aggregate tail count per persisted object type ("trailing partial
\<type\> container bytes", 0 for a clean container); that is reporting only, and no repair truncates an object container. The ref log keeps
its own positive truncation rule (above); an interrupted publication of one ref blocks every other publication until it is finished
(`ensure_no_incomplete_publication`, `refs.rs`), and `prikk ref complete <ref>` finishes it ([above](#ref-pointer-and-ref-log-recovery)).

## Doctor Repair Boundary

`doctor --repair-wal-tail` acquires the active lock and truncates incomplete trailing active-WAL bytes after an under-lock publication
guard and verification have accepted the preceding WAL prefix. `doctor --repair-index` rebuilds the object index from the containers under
the object-store lock; the index is a pure cache, touched by no other repair. `doctor --repair-pointer-index-tail` truncates an incomplete
trailing pointer-index record under the pointer-index lock, mirroring `--repair-wal-tail`. **`doctor --repair-tails`** truncates every
tail across every file `prikk doctor --repair-tails --plan-only` lists, in one run: the active lock first (covering the WAL, the trust
keys, the author keys and the log of work taken back, none of which has a container lock of its own), then the pointer-index, ref-log,
received-index and trust-policy container locks together (the pointer-index, received-index and trust-policy locks each also cover that
container's generation log, and the trust-policy lock, with the active lock, covers the trust chain, its witness and its anchor), reusing `--repair-wal-tail`'s and `--repair-pointer-index-tail`'s own repair functions for the WAL and the
pointer index. It reads every covered file once, before touching any: if any has interior damage, it refuses, naming every such file, and
truncates nothing anywhere. Otherwise each file with a tail is truncated under its own lock, saving the removed bytes to the recovery log
first; a file with no tail is reported clean. It cannot be combined with another repair flag (``--repair-tails cannot be combined with
another repair flag -- it already covers the WAL and pointer-index tails; run it alone``, exit 2).

**No repair removes a sound record.** The tail repairs truncate only what a true torn tail covers (and, by the two rules above, a complete
record is never a tail), `--repair-index` and `--rebuild-caches` rebuild only caches, and `--discard-damaged-commits`,
`--restore-queue-target`, `--rebuild-pointer-index`, `--remove-ref-candidates`, `--cancel-import` and `--unaccept-all` act only on what
their own plans name; on anything else each refuses and changes nothing. Doctor diagnoses ref-publication states but does not sign, promote, or reconstruct ref
authority. Its only append is to the recovery log, made before a repair removes or rewrites bytes.

The [integrity and recovery diagnostics](./integrity-recovery.md#doctor-repair-boundary) reference owns the full list of switches and the
diagnostic catalog.

**`doctor --unaccept-all`** is the way out of a log of work taken back (format 12) that is missing or damaged inside. It keeps the
damaged file in the recovery log and replaces the log whole with one in which every held claim that names a patch no block holds is taken
back, so nothing that was taken back returns by itself; accepted work you still wanted is no longer pending either, and an artifact that
carries it brings it back. It refuses over a log that reads sound (`prikk sync unaccept` takes work back) and over an incomplete tail
(`--repair-tails`), and `--plan-only` lists the claims and patches and writes nothing.

**`--repair-wal-tail` is the one repair gated on the whole-repository verification result.** It refuses, writing nothing, while a
repository-wide error exists (a divergence of the commit index is not one) or a ref publication is incomplete, and it skips an active
session that has an error of its own. Every other repair checks its own preconditions and writes nothing when they fail: `--repair-tails` refuses on interior damage in any covered file,
`--rebuild-pointer-index` refuses on ref-log damage or a tail or any completable lead, and `--discard-damaged-commits` and
`--restore-queue-target` refuse on their own plan conditions; those three act on the very errors `verify` reports for their own rows.
Repairs do not trust keys, repair signatures, repair checksum mismatches, rebuild missing objects, recover missing key material, or clear
unsafe active sessions.

## Stale Locks and Manual Repair

A lock left by a process that died while holding it is cleared by an operator, with `prikk unlock`; prikk never steals or expires a lock,
because clearing a lock whose process is still running would let two writers hold the same container. `prikk doctor` names every held lock
(`PRIKK-DOCTOR-HELD-LOCK`, information that does not change its exit code), and the `lock conflict` error for a holder that is gone names
`prikk unlock`. What `prikk unlock` lists and when it refuses are in [concurrency and
locking](./concurrency-locking.md#stale-locks-and-manual-cleanup).

## What This Page Does Not Claim

There is no crash-matrix campaign and no fuzzing campaign for WAL or ref-log recovery (the proptest decoder tests in
`crates/prikk-store/src/test_gates/framed_decoder_fuzz.rs` are a fuzz target, not that campaign; a fuzzing campaign for the streaming
decoders is an unscheduled ROADMAP candidate). Nothing here validates particular macOS or Windows filesystems beyond what [platform
support](./platform-support.md) states. No command repairs a complete damaged ref-log record (a copy is the way out), recovers a missing
object, or removes stored objects. For backup and restore, see [Backup and
Restore](../guide/backup-restore.md).

## Claim-to-Source Anchors

| Claim | Source anchors |
|---|---|
| Commit persistence appends exact signed Patch envelopes to the active WAL and required-syncs the WAL file. | [`wal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/wal.rs), [DC-37](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-37-REQUIRED-FILESYSTEM-DURABILITY.md) |
| WAL replay reports incomplete trailing bytes separately from complete-record checksum failures. | [`wal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/wal.rs), [PR-004](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/PR-004-WAL-HANDOFF.md), [PR-006](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/PR-006-VERIFY-HANDOFF.md) |
| WAL-tail repair truncates only what follows the last sound record when nothing sound follows it; a damaged record with sound records behind it refuses rather than truncating past it, and it refuses rather than remove a record the active session's commit witness names as acknowledged. | [`wal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/wal.rs), [`doctor.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor.rs), [`commit_boundary/classification.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/commit_boundary/classification.rs), [PR-012](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/PR-012-DOCTOR-REPAIR-HANDOFF.md), [RFC 166](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/166-a-queued-commit-has-a-witness.md) |
| `--discard-damaged-commits` removes an acknowledged commit the active WAL no longer holds soundly, or declares it lost, saving the removed bytes first, all-or-nothing, the same way `--repair-wal-tail` does; `--restore-queue-target --ref <ref> [--not-current-branch]` gives an owned queue its owner back by rewriting the active ref metadata in place, after saving its previous bytes to `recovery/log`, with the ref always supplied by the caller, never read from the witness, and accepted only when a readable commit record agrees or (absent one) it is the caller's own current branch or `--not-current-branch` is given (RFC 166 §14). Both are `--plan-only`-previewable and refuse, writing nothing, over every row they do not act on. | [`doctor/discard_damaged_commits.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor/discard_damaged_commits.rs), [`doctor/restore_queue_target.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor/restore_queue_target.rs), [RFC 166 D5/§14](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/166-a-queued-commit-has-a-witness.md) |
| Non-empty active WALs require valid active-ref ownership metadata; empty-WAL metadata debris is separate local debris. | [`verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/verify.rs), [`doctor.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor.rs), [DC-15](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-15-ACTIVE-SESSION-INTEGRITY-HARDENING.md) |
| Seal rejects trailing partial WAL bytes, missing/malformed active ref metadata, and mismatched active ref ownership before publication. | [`seal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/seal.rs), [DC-15](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-15-ACTIVE-SESSION-INTEGRITY-HARDENING.md) |
| Seal persists WAL Patches, creates signed Block and RefState objects, durably appends the pointer commit point, appends exactly one signed RefUpdate, confirms agreement, then drains active state. | [`seal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/seal.rs), [`refs/publication.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/publication.rs), [DC-38](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-38-REF-PUBLICATION-CRASH-RECOVERY.md) |
| Seal verifies the configured MAINTAINER signer against repository-local trust before publication. | [`seal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/seal.rs), [`trust.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/trust.rs), [DC-11](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-11-MAINTAINER-TRUST-STORE.md) |
| Ref publication uses ref-specific locking, compare-and-swap checks, signed RefState/RefUpdate envelopes, pointer-first commit, and an idempotent exact log append. | [`refs/publication.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/publication.rs), [`refs/pointer_index.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/pointer_index.rs), [`refs/container.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/container.rs), [DC-38](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-38-REF-PUBLICATION-CRASH-RECOVERY.md) |
| An object write appends to its type's container, durable before its index entry; a write of an id the repository holds is a no-op when the stored envelope is byte-identical, a signature merge outside format 6, and a refusal when the payload differs. No writer creates an object temporary file. | [`object_store.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/object_store.rs), [`foundation/index.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/foundation/index.rs), [DC-36](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-36-EXISTING-OBJECT-PUBLICATION-INTEGRITY.md) |
| Doctor's `--repair-main-ref` input is recognized but always refused and performs no repair; `prikk doctor` itself signs nothing and appends to no repository container; its only append is the recovery log (`recovery/log`), before a repair removes or rewrites bytes. | [`doctor.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor.rs), [DC-38](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-38-REF-PUBLICATION-CRASH-RECOVERY.md) |
| Interrupted ref publication completion (`prikk ref complete <ref>`) requires an adopted maintainer signer — any adopted key, not only the one that started the publication — and, only for a WAL-consuming publication (`seal`, `sync seal`), matching retained WAL evidence. | [`ref_completion.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/ref_completion.rs), [`seal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/seal.rs), [RFC 165](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/165-ref-publication-one-read-a-log-that-speaks-and-a-way-out.md) |
| The ref-pointer index rebuild (`prikk doctor --rebuild-pointer-index`) re-derives it from the ref log alone, structural and never trust-filtered; it signs nothing. | [`pointer_rebuild.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/pointer_rebuild.rs), [RFC 165](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/165-ref-publication-one-read-a-log-that-speaks-and-a-way-out.md) |
| Doctor's repairs are opt-in and narrow. | [`doctor.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor.rs), [PR-011](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/PR-011-DOCTOR-HANDOFF.md), [PR-012](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/PR-012-DOCTOR-REPAIR-HANDOFF.md), [PR-013](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/PR-013-REF-RECOVERY-HANDOFF.md) |
| Ref pointers are mutable, not roots of trust. | [`refs.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs.rs), [`refs/pointer_index.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/pointer_index.rs), [data model](./data-model.md) |
| Durability/platform claims remain limited by current test evidence and gates exercised on Linux, macOS, and Windows. | [DC-24 baseline recap](https://github.com/prikk-vcs/prikk/blob/main/rfcs/handoffs/DC-24-data-model-trust-threat-docs/baseline-recap.md), [DC-24](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-24-DATA-MODEL-TRUST-THREAT-DOCS.md), [DC-28](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-28-DURABILITY-CRASH-RECOVERY-REFERENCE.md) |

## Provenance

This reference follows the DC-26 documentation-home model: current-state references live in the
published mdBook, not under `rfcs/fdds/`. Its required-sync and ref-publication sections rest on the
DC-37 and DC-38 implementations.

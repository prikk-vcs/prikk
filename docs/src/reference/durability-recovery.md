# Durability and Crash Recovery

What prikk makes durable, in what order, and what each crash leaves for the next command. For related concepts, see the [repository
layout and authority](./repository-layout.md) reference, the [data model](./data-model.md), and the [trust and threat
model](./trust-threat-model.md); the `verify` and `doctor` catalog is in [integrity and recovery
diagnostics](./integrity-recovery.md). Release-transaction durability, artifact identity, and evidence limits are documented separately in
[release, versioning, and compatibility](./release-compatibility.md).

## Core Caveats

- Prikk is early implementation software and is not a production Git replacement.
- Durability and recovery claims are supported by unit and integration tests and a real-kill sweep on Linux, not by a crash-matrix or
  fuzzing campaign ([which test holds which crash point](#which-test-holds-which-crash-point)).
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
statement is bounded by the evidence in [which test holds which crash point](#which-test-holds-which-crash-point) below, and by what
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

## Which Test Holds Which Crash Point

This is **not a crash matrix**. For each crash point this page states a behaviour for, it names one test that holds it, the kind of
test it is, and the platforms that run it. A crash point no test holds is listed as such, below the table. The test names are
checked by `release-policy reference-check`: **the gate checks that each cited test exists and where it runs, not that it still
asserts the property.** A name is a place to look, not a proof; what a test proves is the paragraph on its kind, and a reader's own
reading of the test.

<!-- assurance-table:begin -->
| Crash point | Test (file) | Kind | Runs on | Note |
|---|---|---|---|---|
| WAL append: required sync fails; record retained for replay | `wal_file_sync_failure_retains_replayable_record` (`crates/prikk-store/src/wal/tests.rs`) | failpoint | Linux, macOS, Windows |  |
| WAL append: write fails, retry | `existing_wal_append_write_failure_is_retryable` (`crates/prikk-store/src/wal/tests.rs`) | failpoint | Linux, macOS, Windows |  |
| `commit` killed at every write ordinal | `m6_commit_kill_sweep_recovers_at_every_write_ordinal` (`crates/prikk-store/src/commit_boundary/witness/tests.rs`) | failpoint | Linux, macOS, Windows |  |
| WAL torn tail (zeros/garbage/prefix) repaired | `m3_wal_tails_at_every_size_the_review_measured_all_repair_to_a_working_repository` (`crates/prikk-cli/tests/verify_and_doctor/rfc162_recovery_matrix.rs`) | byte-state | Linux, macOS, Windows |  |
| WAL: sound record behind the fault is interior damage, repair refuses | `a_torn_frame_whose_payload_holds_a_sound_frame_is_damage_and_the_repair_refuses` (`crates/prikk-cli/tests/verify_and_doctor/torn_tail_is_one_frame.rs`) | byte-state | Linux, macOS, Windows |  |
| WAL: hostile scan resolves to damage within the work budget | `budgeted_scan_is_linear_and_resolves_to_damage` (`crates/prikk-store/src/test_gates/runaway_guards.rs`) | byte-state | Linux, macOS, Windows |  |
| `--repair-wal-tail` saves the removed bytes first | `a_repair_saves_exactly_the_torn_bytes_it_removes` (`crates/prikk-store/src/wal/tests.rs`) | byte-state | Linux, macOS, Windows |  |
| `--repair-wal-tail`: failure between save and truncate | `a_failure_between_the_save_and_the_truncation_leaves_the_wal_and_a_complete_recovery_file` (`crates/prikk-store/src/wal/tests.rs`) | failpoint | Linux, macOS, Windows |  |
| `--recovery-restore` undoes a WAL repair | `a_wal_repair_restores_byte_for_byte_from_the_log` (`crates/prikk-store/src/wal/tests.rs`) | byte-state | Linux, macOS, Windows |  |
| Acknowledged record damaged/lost (commit witness) | `row4_acknowledged_damage` (`crates/prikk-store/src/commit_boundary/classification/tests.rs`) | byte-state | Linux, macOS, Windows |  |
| `--discard-damaged-commits`: crash saving the recovery file | `a_crash_saving_the_recovery_file_leaves_the_wal_and_witness_untouched` (`crates/prikk-store/src/doctor/discard_damaged_commits/tests.rs`) | failpoint | Linux, macOS, Windows |  |
| `--discard-damaged-commits`: crash between truncate and witness rewrite | `a_crash_between_truncation_and_the_witness_rewrite_is_read_as_acknowledged_loss_and_finished` (`crates/prikk-store/src/doctor/discard_damaged_commits/tests.rs`) | failpoint | Linux, macOS, Windows |  |
| Witness in-place write torn at its truncate | `a_witness_clear_torn_at_its_truncate_still_reads_as_its_record_never_as_cleared` (`crates/prikk-store/src/commit_boundary/witness/tests.rs`) | failpoint | Linux, macOS, Windows |  |
| Non-empty WAL, active ref metadata missing | `non_empty_wal_missing_active_ref_metadata_fails_closed` (`crates/prikk-store/src/commit_boundary/worktree_patch/tests.rs`) | byte-state | Linux, macOS, Windows |  |
| Empty WAL with leftover metadata (debris) | `doctor_reports_empty_active_metadata_debris_as_information` (`crates/prikk-store/src/doctor/tests.rs`) | byte-state | Linux, macOS, Windows |  |
| `ref-name`/active metadata write and removal failures | `active_metadata_write_and_removal_failures_pin_retained_state` (`crates/prikk-store/src/commit_boundary/active/tests.rs`) | failpoint | Linux, macOS |  |
| Seal: object finalization fails before the pointer append | `object_finalization_failures_precede_pointer_and_log_mutation` (`crates/prikk-store/src/refs/tests/publication_recovery/failpoints.rs`) | failpoint | Linux, macOS, Windows |  |
| Seal: pointer appended, log not (completed by `seal` again) | `seal_finishes_pointer_leading_log_once` (`crates/prikk-cli/tests/commit_and_seal/seal_recovery.rs`) | byte-state | Linux, macOS, Windows |  |
| Pointer lead with a partial log tail truncated, then completed | `pointer_lead_with_partial_tail_is_truncated_then_completed` (`crates/prikk-store/src/refs/tests/publication_recovery.rs`) | failpoint | Linux, macOS, Windows |  |
| Log appended, WAL retained (incomplete cleanup) | `seal_cleans_matching_retained_active_state_without_append` (`crates/prikk-cli/tests/commit_and_seal/seal_recovery.rs`) | byte-state | Linux, macOS, Windows |  |
| Every persisted publication state: retry and exact post-state | `every_state_has_explicit_production_retry_and_exact_post_state` (`crates/prikk-store/src/refs/tests/publication_recovery/state_matrix.rs`) | byte-state | Linux, macOS, Windows |  |
| `tag create` killed with the pointer lead written | `verify_and_doctor_see_the_difference_between_in_flight_and_interrupted` (`crates/prikk-cli/tests/commit_and_seal/f2_publication_in_flight.rs`) | real-kill | Linux, macOS |  |
| `ref complete`: refuses on each unmet condition, writes nothing | `failpoints_at_every_write_ordinal_then_a_second_call_finishes_it` (`crates/prikk-store/src/ref_completion/tests/k4_failpoints_and_race.rs`) | failpoint | Linux, macOS, Windows |  |
| Ref log: torn tail repaired / complete damaged record refused | `fully_framed_checksum_failure_is_never_truncated` (`crates/prikk-store/src/refs/tests/publication_recovery.rs`) | byte-state | Linux, macOS, Windows |  |
| Pointer index: tail repaired, saves bytes | `truncate_pointer_index_trailing_partial_truncates_a_torn_tail_and_saves_the_bytes` (`crates/prikk-store/src/refs/pointer_index/tests.rs`) | byte-state | Linux, macOS, Windows |  |
| `--rebuild-pointer-index`: every write ordinal reads old or new | `failpoints_at_every_write_ordinal_read_as_old_or_new_never_a_mix` (`crates/prikk-store/src/pointer_rebuild/tests/k4_failpoints_and_race.rs`) | failpoint | Linux, macOS, Windows |  |
| `sync seal` row 1 (before the first claim's first write) | `crash_row1_before_the_first_claims_first_write` (`crates/prikk-cli/tests/sync_and_exchange/s2a_sync_seal_corpus.rs`) | real-kill | Linux, macOS |  |
| `sync seal` row 2 (between claims) | `crash_row2_between_claims` (`crates/prikk-cli/tests/sync_and_exchange/s2a_sync_seal_corpus.rs`) | real-kill | Linux, macOS |  |
| `sync seal` row 3 (a block written, not published) | `crash_row3_a_block_written_and_not_published` (`crates/prikk-cli/tests/sync_and_exchange/s2a_sync_seal_corpus.rs`) | real-kill | Linux, macOS |  |
| `sync seal` row 4 (a claim published, next not started) | `crash_row4_a_claim_published_the_next_not_started` (`crates/prikk-cli/tests/sync_and_exchange/s2a_sync_seal_corpus.rs`) | real-kill | Linux, macOS |  |
| `sync seal` row 5 (all published, worktree not materialized) | `crash_row5_every_claim_published_the_worktree_not_materialized` (`crates/prikk-cli/tests/sync_and_exchange/s2a_sync_seal_corpus.rs`) | real-kill | Linux, macOS |  |
| Rule D: `seal` refuses on a pointer-index fault before any write | `seal_refuses_on_every_pointer_index_fault_before_any_write` (`crates/prikk-cli/tests/verify_and_doctor/rfc164_rule_d_refuse_before_first_write.rs`) | byte-state | Linux, macOS, Windows |  |
| Object container: interrupted append is a warning, later objects scanned | `an_interrupted_append_that_nothing_names_is_a_warning_and_every_later_object_is_scanned` (`crates/prikk-cli/tests/verify_and_doctor/interrupted_append.rs`) | byte-state | Linux, macOS, Windows |  |
| Object write: sync failure retains and classifies | `object_write_sync_failure_retains_and_classifies` (`crates/prikk-store/src/foundation/fsutil/caller_tests/sync_matrix.rs`) | failpoint | Linux, macOS |  |
| Object index: torn append, next write rebuilds | `m2_a_torn_index_append_then_a_write_no_longer_refuses_everything` (`crates/prikk-cli/tests/verify_and_doctor/rfc162_recovery_matrix.rs`) | byte-state | Linux, macOS, Windows |  |
| Object index: crash during `--repair-index` leaves the old index | `a_crash_during_index_repair_leaves_the_previous_index_intact` (`crates/prikk-store/src/object_store/tests.rs`) | failpoint | Linux, macOS, Windows |  |
| Cache atomic replace: sync/rename failure keeps the old file | `failed_mutable_rename_keeps_previous_authoritative_state` (`crates/prikk-store/src/foundation/fsutil/tests.rs`) | failpoint | Linux, macOS |  |
| Lifecycle cache/commit index: `commit` killed at every write ordinal | `a_cold_anchored_commit_kill_sweep_recovers_at_every_write_ordinal` (`crates/prikk-store/src/lifecycle_cache/incremental/tests/baseline.rs`) | failpoint | Linux, macOS, Windows |  |
| Verified-blocks record: damaged file reads empty | `a_damaged_or_foreign_record_reads_empty` (`crates/prikk-store/src/verified_blocks/tests.rs`) | byte-state | Linux, macOS, Windows |  |
| Current-branch pointer: switch torn between truncate and append | `a_switch_interrupted_between_the_pointer_truncate_and_append_leaves_a_torn_pointer_and_the_named_switch_completes_it` (`crates/prikk-store/src/branch_switch/tests.rs`) | failpoint | Linux, macOS, Windows |  |
| `FORMAT` marker write torn | `a_format_marker_write_torn_before_its_byte_leaves_the_marker_at_six` (`crates/prikk-store/src/format_upgrade/tests.rs`) | failpoint | Linux, macOS, Windows |  |
| Switch marker: crash at clear leaves it dirty | `crash_during_clear_leaves_the_marker_dirty_not_clean` (`crates/prikk-store/src/worktree_marker/tests.rs`) | failpoint | Linux, macOS, Windows |  |
| Publish then materialize crash recovered by `branch switch` | `a_crash_between_publish_and_materialize_recovers_via_branch_switch` (`crates/prikk-store/src/worktree_materialize/tests.rs`) | failpoint | Linux, macOS, Windows |  |
| Torn tail at each guarded file: a writer refuses, writes nothing (pointer index) | `pointer_index_a_write_refuses_on_an_unclean_tail_then_the_repair_lets_it_through` (`crates/prikk-cli/tests/verify_and_doctor/rfc163_write_never_buries_a_crash_state.rs`) | byte-state | Linux, macOS, Windows |  |
| `--repair-tails`: interior damage in one file refuses, truncates nothing | `interior_damage_on_one_file_refuses_and_touches_nothing` (`crates/prikk-store/src/doctor/repair_tails/tests.rs`) | byte-state | Linux, macOS, Windows |  |
| `compact`: slot-switch failpoint | `a_crash_while_truncating_the_retired_slot_leaves_the_previous_generation_authoritative` (`crates/prikk-store/src/compact/tests.rs`) | failpoint | Linux, macOS |  |
| `bundle import` killed mid-import | `a_real_sigkill_mid_write_loop_leaves_a_clean_repository_and_stale_locks_until_unlock` (`crates/prikk-cli/tests/archive_and_bundle/bundle_import_real_kill.rs`) | real-kill | Linux, macOS |  |
| Archive import killed mid-objects: resume, or cancel restores every container | `killed_mid_objects_resumes_cleanly_and_a_separate_cancel_restores_every_container` (`crates/prikk-store/src/archive/import/tests.rs`) | failpoint | Linux, macOS, Windows |  |
| Archive import killed (real SIGKILL) mid-objects, recovered through `doctor` and `unlock` | `a_real_sigkill_mid_objects_is_recovered_through_doctor_and_unlock` (`crates/prikk-cli/tests/rfc155_part_ib2_real_kill.rs`) | real-kill | Linux, macOS |  |
| `sync accept`: failpoint between passes | `a_write_error_exits_1_and_a_rerun_finishes_from_the_state_it_left` (`crates/prikk-cli/tests/sync_and_exchange/p3b_streaming_accept.rs`) | failpoint | Linux, macOS, Windows |  |
| Lock left by a crashed holder: verdict by liveness | `an_exited_but_unreaped_child_does_not_appear_running` (`crates/prikk-store/src/lock_holder/tests.rs`) | unit | Linux, macOS |  |
| A lock's create and release make no directory sync | `a_lock_acquired_and_released_makes_no_directory_sync` (`crates/prikk-store/src/lock/tests.rs`) | failpoint | Linux, macOS |  |
| A lock costs one file sync (its body) and no directory sync of its own | `a_lock_costs_one_file_sync_and_no_directory_sync_of_its_own` (`crates/prikk-store/src/foundation/fsutil/caller_tests/sync_count.rs`) | unit | Linux, macOS |  |
| A lock whose body sync fails is retained until `prikk unlock` | `failed_lock_file_sync_retains_stale_lock` (`crates/prikk-store/src/lock/tests.rs`) | failpoint | Linux, macOS, Windows |  |
| A writer waits for a lock whose holder appears to be running and goes on when it finishes | `a_holder_that_finishes_is_waited_out` (`crates/prikk-store/src/lock/wait_tests.rs`) | unit | Linux, macOS, Windows |  |
| A wait that meets a holder that never ends is refused at the bound | `a_holder_that_never_ends_is_refused_at_the_bound` (`crates/prikk-store/src/lock/wait_tests.rs`) | unit | Linux, macOS, Windows |  |
| A holder that does not appear to be running is never waited for | `a_stale_holder_is_never_waited_on` (`crates/prikk-store/src/lock/wait_tests.rs`) | unit | Linux, macOS, Windows |  |
| A lock this process holds is never waited for | `a_lock_another_thread_of_this_process_holds_is_never_waited_on` (`crates/prikk-store/src/lock/wait_tests.rs`) | unit | Linux, macOS, Windows |  |
| A wait goes up the lock order only, so two waiters cannot wait for each other | `the_rank_rule_breaks_the_active_and_leaf_cycle_across_two_processes` (`crates/prikk-store/src/lock/wait_tests.rs`) | unit | Linux, macOS, Windows |  |
| Every lock kind is in the held record the rank rule reads | `every_lock_kind_registers_and_unregisters` (`crates/prikk-store/src/lock/wait_tests.rs`) | unit | Linux, macOS, Windows |  |
| A writer waits for a publication in flight and goes on when it finishes | `a_writer_waits_for_a_publication_in_flight_and_goes_on_when_it_finishes` (`crates/prikk-store/src/refs/tests/no_refs_times_log_precondition.rs`) | unit | Linux, macOS, Windows |  |
| A pointer lead whose holder's liveness is unknown reads as interrupted, with its reason | `an_unknown_holder_is_interrupted_and_says_why` (`crates/prikk-store/src/refs/in_flight/tests.rs`) | unit | Linux, macOS, Windows | [os-varies] |
| `commit` killed (SIGKILL) at every mutating syscall, then recovered | `commit` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `seal` killed at every mutating syscall, then recovered | `seal` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `seal` of the 65th block (a checkpoint: a ref's first Block and every 64th after it) killed at every mutating syscall | `seal_checkpoint` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `sync seal` of a 3-claim batch killed at every mutating syscall | `sync_seal_batch` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `sync seal` of a 3-claim batch onto 62 sealed blocks, whose third Block (the 65th) is a checkpoint, killed at every mutating syscall | `sync_seal_checkpoint` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| A `seal` killed between its pointer and its ref-log record (the pointer one transition ahead, the queue sealed into it): `verify`, `doctor`, the writers' refusals and `status` name `prikk seal --allow-no-audit` first, and it ends in `verify` 0 | `every_surface_names_the_seal_first_and_it_ends_in_verify_0` (`crates/prikk-cli/tests/real_kill_sweep/g3.rs`) | real-kill | Linux (x86_64) | the ordinal is found by running every one; x86_64 only (the driver reads `orig_rax`) |
| `uncommit` killed at every mutating syscall; the next `commit` goes through | `uncommit` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `--repair-wal-tail` killed at every mutating syscall | `repair_wal_tail` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `--repair-tails` killed at every mutating syscall | `repair_tails` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `--repair-pointer-index-tail` killed at every mutating syscall | `repair_pointer_index_tail` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `init` killed at every mutating syscall; `init` run again finishes (the format marker is written last, through a temporary and a rename, so a kill leaves it absent, never empty) | `init` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `setup` killed at every mutating syscall (the repository, then the key-id and seed of each role, then the adoption); `setup` again finishes, or names the files to remove (a kill between a key's `.key-id` and its seed leaves the `.key-id`, which a person removes before `setup` again: prikk never deletes a key file), or the one command that adopts the keys; no key file is ever part-written (a temporary and a no-replace rename) | `setup` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`); test keys, in a temporary `HOME` |
| `key generate --out` killed at every mutating syscall; no key file is ever part-written, and the file the refusal names is the one to remove | `key_generate` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`); test keys, in a temporary `HOME` |
| `format upgrade` of a format-7 repository killed at every mutating syscall (the marker is overwritten in place, one write at offset 0) | `format_upgrade` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `format upgrade` of a format-6 repository killed at every mutating syscall: no kill leaves a trust record under the old number | `format_upgrade_from_6` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `format upgrade` of a format-8 repository killed at every mutating syscall: no kill leaves a trust record under the old number | `format_upgrade_from_8` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `format upgrade` over a lost marker killed at every mutating syscall (the marker is written through a temporary and a rename; a killed run's lock is cleared by `unlock`) | `format_upgrade_lost_marker` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `format upgrade` over a lost marker where the chain is two records ahead of its anchor, killed at every mutating syscall (the anchor, then the marker, each through a temporary and a rename) | `format_upgrade_lost_marker_behind_anchor` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `--repair-index` killed at every mutating syscall | `repair_index` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `tag create` killed at every mutating syscall | `tag_create` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `branch create` killed at every mutating syscall | `branch_create` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `--remove-ref-candidates` killed at every mutating syscall | `remove_ref_candidates` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `--recovery-restore` of a `Cut` run killed at every mutating syscall | `recovery_restore_cut` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `--recovery-restore` of a `Remove` run killed at every mutating syscall (the created-and-not-written file) | `recovery_restore_remove` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `--recovery-clear` killed at every mutating syscall | `recovery_clear` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `--rebuild-pointer-index` killed at every mutating syscall | `rebuild_pointer_index` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `--rebuild-caches` killed at every mutating syscall | `rebuild_caches` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `ref complete` killed at every mutating syscall | `ref_complete` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `--discard-damaged-commits` killed at every mutating syscall | `discard_damaged_commits` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `--restore-queue-target` killed at every mutating syscall | `restore_queue_target` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `--cancel-import` killed at every mutating syscall | `cancel_import` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `--cancel-import` of a published tip, with its files written, killed at every mutating syscall | `cancel_import_of_a_published_tip` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `compact --pointer-index` killed at every mutating syscall | `compact_pointer_index` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `compact --received-index` killed at every mutating syscall | `compact_received_index` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `compact --trust-policy` killed at every mutating syscall | `compact_trust_policy` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `--recovery-restore` of an `uncommit` run (a `Replace` of the witness and the worktree's record) killed at every mutating syscall | `recovery_restore_of_uncommit` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `--recovery-restore` of a `--discard-damaged-commits` run (a `Replace` of the witness) killed at every mutating syscall | `recovery_restore_of_discard` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `--recovery-restore` of a `--rebuild-pointer-index` run over a shortened slot (a `Replace` whose saved bytes are not a prefix of the new) killed at every mutating syscall | `recovery_restore_of_rebuild_shortened_slot` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `--recovery-restore` of a `--restore-queue-target` run (a `Replace` of `ref-name`) killed at every mutating syscall | `recovery_restore_of_restore_queue_target` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `branch switch` refused by a queue that holds a path (the W2 refusal takes a lock and rewrites a cache): killed at every mutating syscall | `switch_refused_w2` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `merge --into` refused by a queue that holds a path (W3): killed at every mutating syscall | `w3_merge_refusal` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `archive import --adopt` refused by a queue that holds a path (W3): killed at every mutating syscall | `w3_archive_adopt_refusal` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `bundle import --adopt` refused by a queue that holds a path (W3): killed at every mutating syscall | `w3_bundle_adopt_refusal` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `branch create` of the current branch refused by a queue that holds a path (W3): killed at every mutating syscall | `w3_branch_create_refusal` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `branch switch` between two published branches (the target adds a file) killed at every mutating syscall; after each kill a plain `commit` records nothing | `switch_to_a_branch_with_more` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `branch switch` between two published branches (the target deletes a file) killed at every mutating syscall; after each kill a plain `commit` records nothing | `switch_to_a_branch_with_less` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `branch switch <the current branch>` (no published history) over a record left behind, which deletes files, killed at every mutating syscall; the same switch again finishes | `self_switch_from_a_record_behind` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `checkout --patch-materialize` (a file added, a file's mode changed) killed at every mutating syscall; a set marker names the command that finishes, and no `commit` records what it wrote | `checkout_patch_materialize` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `checkout --patch-materialize-delete` (a file added, a file deleted) killed at every mutating syscall; the same two checks | `checkout_patch_materialize_delete` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `checkout --snapshot-materialize` (a file added, a file's mode changed) killed at every mutating syscall; the same two checks | `checkout_snapshot_materialize` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `merge` into the published current branch killed at every mutating syscall; the same two checks | `merge_onto_the_current_branch` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `bundle import` killed at every mutating syscall; the same import again ends with `verify` and `doctor` clean and the bundle's history received | `bundle_import` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `archive import` killed at every mutating syscall; the same import again ends with `verify` and `doctor` clean and the archive's history received | `archive_import` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `sync accept` killed at every mutating syscall; the same command again ends with `verify` and `doctor` clean and the claims file written | `sync_accept` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `branch reopen` of a closed branch killed at every mutating syscall; the same command again, or `ref complete`, ends with the branch open and `verify` 0 | `branch_reopen` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `init --repository-format 8` killed at every mutating syscall; a kill leaves the marker absent or whole, and `init` again with the same flag leaves a format-8 repository that verifies | `init_at_format_8` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `init --repository-format 9` killed at every mutating syscall; a kill leaves the marker absent or whole, and `init` again with the same flag leaves a format-9 repository that verifies | `init_at_format_9` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `init --repository-format 10` killed at every mutating syscall; a kill leaves the marker absent or whole, and `init` again with the same flag leaves a format-10 repository that verifies | `init_at_format_10` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `format upgrade --to 12` of a format-10 repository killed at every mutating syscall (the marker is overwritten in place): a kill leaves the marker at 10 or 12, and the command again leaves 12 and `verify` 0 | `format_upgrade_to_12` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `trust maintainer add` killed at every mutating syscall (one append to the trust chain); a tail a kill leaves is named by the writer's refusal and cut by `--repair-tails`, and the repository verifies and holds the key | `trust_maintainer_add` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `trust maintainer remove` killed at every mutating syscall (one append to the trust chain); the repository verifies and no longer adopts the key | `trust_maintainer_remove` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `trust maintainer retire` killed at every mutating syscall (one append to the trust chain); the repository verifies and the key is retired | `trust_maintainer_retire` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `trust maintainer retire --at` of a key already retired, killed at every mutating syscall (the move of its point earlier: one append to the trust chain) | `trust_maintainer_move_earlier` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `trust maintainer rotate` killed at every mutating syscall (one append to the trust chain); the repository verifies, the new key is adopted and the old one is not | `trust_maintainer_rotate` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `trust author retire` killed at every mutating syscall (one append to the trust chain, format 12); the repository verifies and the key is retired once | `trust_author_retire` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `trust apply` killed at every mutating syscall (one append of a statement's signed record); the repository verifies and holds the key | `trust_apply` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `trust import` killed at every mutating syscall (several writes: a kill leaves a prefix of the source's trust record); the same command completes it, the repository verifies and its trust tip is the source's | `trust_import` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `sync unaccept` killed at every mutating syscall (one record of the log of work taken back); the work ends taken back once and the repository verifies | `sync_unaccept` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `sync accept` of an artifact that brings taken-back work back, killed at every mutating syscall; every claim ends pending and the repository verifies | `sync_accept_again` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `doctor --unaccept-all` over a log of work taken back that is damaged inside, killed at every mutating syscall (the damaged file is saved, then the log is replaced whole); the repository verifies and nothing accepted is pending | `doctor_unaccept_all` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `bundle import --adopt` into a repository whose current branch has no history, killed at every mutating syscall; where a kill leaves the switch marker set, the command `commit` names is run first and works, the adoption again leaves the tree a clean run leaves, and `commit` works | `bundle_adopt_onto_the_unborn_current_branch` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `bundle import --adopt` of a bundle with the sender's ref-log records onto the current branch, on a receiver with no maintainer key, killed at every mutating syscall; the same import again ends complete (`verify` 0, the branch at the delivered tip, the files written) | `bundle_advance_of_the_current_branch_on_a_keyless_receiver` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `bundle import --adopt`, the same, onto a branch that is not the current one (the publication alone) | `bundle_advance_of_another_branch_on_a_keyless_receiver` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `bundle import --adopt` killed at every mutating syscall, then only the same import again: every file of the tip is in the worktree, `verify` 0, no marker is left and a commit works (receiver with no maintainer key, first adoption of the branch) | `bundle_import_again_writes_the_files_keyless_first_adoption` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| The same, for a receiver with no maintainer key, advancing a branch it holds | `bundle_import_again_writes_the_files_keyless_advance` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| The same, for a receiver with its own key, first adoption of the branch | `bundle_import_again_writes_the_files_own_key_first_adoption` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| The same, for a receiver with its own key, advancing a branch it holds | `bundle_import_again_writes_the_files_own_key_advance` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| The same, for a delivery that edits a file, deletes one and creates one, on a receiver with no maintainer key | `bundle_import_again_finishes_a_delivery_that_edits_deletes_and_creates_keyless` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| The same, for a delivery that edits a file, deletes one and creates one, on a receiver with its own key | `bundle_import_again_finishes_a_delivery_that_edits_deletes_and_creates_own_key` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `bundle import --adopt` killed at every mutating syscall; a file the user changed afterwards is kept by the same import again, and after a complete import a changed file is left alone | `bundle_import_again_keeps_a_changed_file_and_leaves_a_clean_import_alone` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `bundle import --adopt` killed at every mutating syscall; each way the printed sentence names works for the kind of file it is named for (a file the new state holds, changed or moved aside, and one it does not hold), and ends with the delivery's files and `verify` 0 | `bundle_import_again_the_ways_its_sentence_names_work_for_each_kind_of_file` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `bundle import --adopt` killed where the pointer was published and its record was not; the same import says it finished the interrupted publication, with the sender's records, and writes the files | `bundle_import_again_says_it_finished_an_interrupted_publication` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `archive import --adopt` into a repository with no maintainer key, killed at every mutating syscall; where the pointer is left ahead of the log, `verify` names `archive import --adopt` and the same import again ends as a clean adoption does | `archive_adopt_into_a_new_repository_cut_inside_its_publication_is_finished_by_the_same_import` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
<!-- assurance-table:end -->

**What each kind proves, and what it does not.**

- **real-kill**: a `prikk` process is killed or aborted at a chosen point, and a second process reads and recovers. It proves the
  recovery reads the state a killed process of this binary leaves on this filesystem, locks included. It does not prove a state the
  chosen point does not reach, and it does not prove what the operating system does after a power cut: a killed process's written
  bytes still reach the disk, a power cut can lose them.
  **The `Linux (x86_64)` rows are one test each, in `real_kill_sweep.rs`, and run a sweep:** the command is traced under `ptrace` and killed
  with `SIGKILL` at **every mutating syscall it issues**, one ordinal at a time, each on a fresh copy of a prepared repository; then the locks
  are cleared (`unlock --yes`, and `--force` only where `--yes` refused for an incomplete lock body), the command is run again (and the command
  its refusal names, which must exit 0), and `verify` and the writer's own check must hold. **Its three limits:** it kills a process **at a
  syscall boundary**, so it does not tear a write inside one syscall (a kill inside a `write` of more than a page, which the direct restore
  tests build by hand); it is **not power loss** (the page cache survives a `SIGKILL`, so what `fsync` costs cannot change which states are
  reached, and the failpoint rows hold fsync order); and it counts the syscalls in a **closed table** (an unclassified syscall fails the test, by
  number and name) for **x86_64 Linux only** (aarch64 is a second register path, not built). A writer that creates a task fails the test.
  **Every verb of the CLI is in an inventory** (`real_kill_sweep/inventory.rs`, checked against `prikk --help`): swept, or named with the
  reason it is not.
- **failpoint**: an error is injected at a named write or sync, counted by ordinal (a sweep tries every ordinal). It proves the
  recovery from the state the code would leave at that point. It does not prove the list of points is complete (a write with no
  failpoint is not tried), and it does not stop the process or lose any bytes: the injected error returns.
- **byte-state**: the test writes the torn, damaged or leftover bytes by hand, then runs the command. It proves the command's
  behaviour on exactly those bytes. It does not prove the code can leave them, or that no other shape exists.
- **unit**: a recovery or classification function is called on a built input. It proves the function's decision for that input. It
  does not prove the command calls it, or calls it at the right moment.

**Where each test runs.** The column is derived by the gate, not typed in from memory: a test's platforms are the operating systems
on which CI runs a whole, unfiltered `cargo test --workspace` (read from `.github/workflows/ci.yml`: Linux, macOS and Windows, the
Linux job twice, on the stable and the minimum toolchain) intersected with the `cfg` of the test and of every module and file above
it. A change that makes the gate unable to read this (a filter on a suite step, a matrix, an unknown `cfg`) fails it rather than
narrowing the column. **No real-kill test runs on Windows**: every one is `cfg(unix)` or Linux-only, as are the fsutil failpoint matrices; on
Windows the evidence for a crash point is a failpoint or a hand-built state. `[os-varies]` in the note column marks a test that
branches on the operating system *while it runs* (`cfg!`): it is built and run everywhere, but may assert less on some, which the
column cannot show. The gate sees the test's own body only, not the helpers it calls.

**Crash points no test holds**, so that the table is not read as wider than it is; none is a defect found by running anything:

- **Verbs not killed for real.** The real-kill sweep (`Linux (x86_64)` rows) covers the verbs its inventory marks as swept
  (`real_kill_sweep/inventory.rs`, checked against `prikk --help`); every other verb is named there with the reason it is not, and the
  sweep kills a process: it does not lose power, and it does not tear a write inside one syscall.
- **Windows.** No real-kill test runs on Windows (the sweep is `Linux (x86_64)`, the other real-kill rows `cfg(unix)`), and a power loss
  that loses the recovery log's first-created name on Windows, in a repository an older release made, is not injectable.
- **The rest:** a failure *saving* the recovery log during `--repair-wal-tail`; the archive import journal read by `verify`, and a torn
  or damaged journal; a crash during the atomic replace of the replay-verified blocks record, the commit index or the lifecycle cache on
  its own; `compact --plan-only` over a tail; a temporary file an atomic replace left (`doctor --remove-stale-temps`).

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

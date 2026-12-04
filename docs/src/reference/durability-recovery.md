# Durability and Crash Recovery

This page is the authoritative current-state reference for Prikk's local persistence and
crash-recovery model. It describes the current implementation behavior without adding storage,
verification, doctor, or command semantics.

For related concepts, see the [repository layout and authority](./repository-layout.md) reference, the
[data model](./data-model.md), the [trust and threat model](./trust-threat-model.md), and the command
guides for `verify` and `doctor` through the
[integrity and recovery diagnostics](./integrity-recovery.md) reference.
Release-transaction durability, artifact identity, and evidence limits are documented separately in
[release, versioning, and compatibility](./release-compatibility.md).

## Core Caveats

- Prikk is early implementation software and is not a production Git replacement.
- Durability and recovery claims are supported by current unit and integration tests, not by a
  completed crash-matrix or fuzzing campaign.
- Repository mutation currently requires Linux, macOS, or Windows (DC-87 Stage 2) anchored relative
  no-follow path resolution, strict regular file sync, and the required install primitives — with one
  stated exception: Windows' anchoring is not handle-scoped between path components the way
  Linux/macOS's is, so it does not close the same inter-component race (see
  [platform support](./platform-support.md) for the exact gap and the full guarantee-by-guarantee
  table). Filesystems without any of those proved capabilities remain read-only/diagnostic targets —
  see [platform support](./platform-support.md) for exactly which commands that covers and how it is
  CI-verified.
- `.prikk/` is not a stable repository format and there is no stable migration policy yet.
- The ref pointer is a mutable convenience pointer (an entry in a shared, append-only container, not a
  file of its own), not a root of trust.
- `doctor` repairs are opt-in and narrow; they do not synthesize missing objects, signatures, trust
  policy, or key material.
- A lock left behind by a crash is cleared by an operator with `prikk unlock`; prikk never steals or
  expires a lock on its own, and `prikk doctor` names every held lock. A lock file's body is synced, its directory entry and its removal are not (what a power loss can leave, and why that is safe: [what a lock is](./concurrency-locking.md#what-a-lock-is-and-what-a-power-loss-leaves)). The lock/CAS boundary is covered
  by the [concurrency and locking](./concurrency-locking.md) reference.

## Commit Persistence Boundary

A successful `commit` appends an exact signed Patch envelope to the active WAL. The WAL append path
rejects non-Patch envelopes and unsigned Patch envelopes, writes a checksummed record, and
required-syncs the WAL file. Any required file sync failure returns an operation failure while
retaining written state for replay.

That is the active-session persistence boundary. It does not mean the Patch is sealed into a Block, a
RefState has been published, a ref pointer moved, or the active WAL has been drained. Sealed history is
created later by `seal`.

## WAL Replay and Tail Handling

WAL replay reads valid records from the start of the file. Each complete record carries magic,
version, sequence, body length, checksum, and the encoded signed envelope bytes.

Incomplete trailing bytes are reported separately as trailing partial bytes. **For the WAL, the tail is
everything after the last sound record, when no sound record follows it — whatever its shape** (RFC 162
rule 3): a genuine interrupted-append prefix, zeros, garbage, or a last record whose header parses but
whose own checksum does not match. If a sound frame (magic, a valid header, a body that passes its
checksum) starts anywhere in the remainder, the frame at that offset is not a tail; it is **interior
damage**, reported as a failed record at its offset, and the sound records after it are still read. **The
only question that decides tail from damage is whether a sound record follows the fault** — not the
fault's own shape, and not whether it merely looks parseable: a sound record anywhere behind it is always
damage, and nothing behind it is always a tail, including a last record whose own checksum fails (above).
A true tail is the only case `doctor --repair-wal-tail` truncates. (Before 0.48.0 the tail was the narrower, shape-defined case only —
a structurally incomplete frame, too few bytes for its own header or claimed body. A complete-but-invalid
last record — a checksum mismatch, an unsupported version, a malformed envelope — was refused as damage
even with nothing sound behind it, the same as interior damage still is. RFC 162 rule 3 widened the tail
from a question of shape to a question of position: not "does this parse as a legitimate partial frame"
but "is this the last thing in the file, with no sound record after it." Widening loses nothing, because a
repair keeps every byte it removes, below — including, now, a record that was in fact a real write, torn
in a way this file cannot tell apart from a crash.)

**Fixed in 0.49.0 (RFC 167, M5): checking "does a sound record follow the fault" used to cost time
proportional to the square of the file's size on a file packed with fake frame headers, each claiming a
body reaching exactly to the end of the file** — every one of them had to be fully read and checksummed
before the scan could rule it out, and on this shape nearly every candidate claims nearly the whole
remaining file. 0.49.0 gives the scan a work budget (bytes hashed, at most 8x the file's own size, shared
across every candidate it checks and every ordinary record check in the same read); once the budget runs
out the scan stops and the file is damage, not a tail — ambiguity always resolves to damage, so a scan
that cannot finish is treated exactly as a sound frame it did find would be, never as if it had found
none. The same mechanism and bound apply to five other files with the identical scan: object containers,
trust policy, the received index, the ref log container, and the pointer index.

**Fixed in 0.49.0 (N6): a damaged last record used to read as a tail, and the repair could remove one the
user was told had succeeded.** A record whose own bytes are all present but whose checksum fails (bit rot, a
partial write the storage layer itself reordered, and similar) is, by rule 3, indistinguishable from a
genuine crash-torn prefix once nothing sound follows it, so before 0.49.0 `verify` exited 0 and
`doctor --repair-wal-tail` truncated it either way, even when it had already been acknowledged. 0.49.0
writes a small local witness with each commit — the count, Patch id and frame hash of the last record it
acknowledges, checked against the WAL independently of the WAL's own content — so the two cases are told
apart: a genuine, never-acknowledged crash tail is still removed exactly as before; an *acknowledged* record
that is now damaged or missing refuses instead (`verify` exits 1; `commit`/`seal`/`rollback-draft` refuse,
naming it), and `prikk doctor --discard-damaged-commits [--plan-only]` (RFC 166 D5) is its own way out — the
removed bytes are still saved to the recovery log (`recovery/log`), exactly as `--repair-wal-tail` saves them, before the
witness is rewritten to cover the resulting sound prefix.

**A repair keeps every byte it removes.** A record whose only fault is a damaged length, with nothing sound behind it, is
indistinguishable from an interrupted append, so `--repair-wal-tail` truncates it. Before it does, it appends exactly the bytes it will remove to
the recovery log (`recovery/log`, durably, under the same lock), and only then truncates; its output names the entry. `prikk doctor --recovery-list`
shows the entries by run, and `prikk doctor --recovery-restore <run id>` undoes the run, under the conditions in
[Recovery log](./repository-layout.md) (the file is unchanged since the repair, its prefix is unchanged, and the files that give the bytes their meaning are unchanged). The
entry holds the raw WAL bytes, so a record that was removed by mistake can also be read from it: the removed region starts at the recorded offset of the
old WAL, with the same framing. If saving the file fails, nothing is truncated. The file is never authority: `verify` reads it only to print one
line about its damaged regions, and that line never changes its exit status (`main.rs:964`). Once the log is not
needed, `prikk doctor --recovery-clear` empties it in place (`--plan-only` previews this). It also means a repair can be wrong about what it removed without anything being lost, torn tail or damage.
**What counts as a tail is not one rule for every framed file** (RFC 162):

- **The WAL and the pointer index** end at their last sound record — the position rule above — because the
  pointer index leads the log by design and gets the same repair as the WAL.
- **The object index** is a pure cache (rule 1): a damaged tail or interior record there is never refused.
  A writer rebuilds it from the containers before appending; a reader falls back to scanning them.
- **The object containers** are classified by connectivity, not by position (rule 2, above): an unparseable
  frame is a harmless remnant unless something still committed — a sealed block's state, a queued patch, a
  ref tip — still needs the object it might have held.
- **The ref log** keeps its own positive rule (RFC 164 Rule A): it truncates only a suffix that is a prefix of
  the record it expected to write next (`refs/container.rs:917-947`). A torn tail is a prefix of one
  well-formed frame, and nothing else. Two repairs reach it: `ref complete` (RFC 165 R4) for a tail belonging to
  one ref's own pending publication, and `--repair-tails` (RFC 165 R5) for a tail that no ref's pointer leads (`doctor/repair_tails.rs:10-14`).
- **The rest** — the received, author-key and trust-key indexes, the trust-policy container, and the
  generation files — use RFC 164 Rule A's position rule: the tail is everything after the last sound record,
  when no sound record follows, whatever its shape. A complete record whose checksum or envelope fails is damage,
  even when last (RFC 164 §9, §9.2), and is refused, not truncated.

**The WAL repair, the pointer index's own `--repair-pointer-index-tail`** (mirroring the WAL exactly),
**the object index's own rebuild** (its lost ids, when it cannot re-derive an entry), **and
`--repair-tails`'s own coverage of every file it truncates** all write a recovery file. **The one
exception: a ref-log tail attributable to one ref's own pending completion**, truncated directly with
no recovery file, as part of `prikk ref complete <ref>`'s own write (RFC 165 R4 — `seal`'s own DC-38
retry is one instance of the same mechanism, not a separate path). A lead-*free* tail (RFC 165 R5's
own M4) goes through `--repair-tails` instead, saving what it removes like every other file it covers.

**The recovery log is written in place, so its saves do not depend on a rename.** A save is an append to an existing
name, flushed, like every other in-place write of repository state (RFC 168 §3.3). The one exception is the log's first
appearance in a repository created before 0.49.0: it is a new name, and on Windows a power loss in the same boot can lose it
(RFC 168 §6, residual (b)): a power loss in that boot can keep the truncate and lose the entry. Nothing is ever truncated without the save call returning success first, so on a running system a repair still never
*drops* bytes silently on any platform. "A repair keeps every byte it removes" holds as written on Linux and macOS.

**What is written in place (RFC 168 §3.3).** The current-branch pointer (truncated, then appended, under the switch marker; `init`, and the switch that completes an unresolvable pointer for the unborn default, write it **whole**, through a temporary file and a rename, so a kill leaves no file or the whole file — 0.63.0, after 0.42.0 to 0.62.0's `init` could leave an empty one), the
`FORMAT` marker (a one-byte overwrite), the commit witness (overwritten from its first byte, then its length set, never truncated
first), and `ref-name` (truncated, then appended). A torn write of any of them is refused or rebuilt, never read as cleared. The
four caches keep their replace, and worktree files keep theirs (RFC 168 §3.4, residual (a)).
One consequence to know: a crash-torn append of a blob **whose content is itself a prikk container file** leaves a partial frame with a sound frame in
its payload; by the rule that is damage, and `doctor --repair-index` indexes the embedded frame as an object. That object is content-addressed and
nothing references it, so it changes no state root and no signed output.

**An interrupted append in an object container is not damage unless something still needs it.** A container record is made durable before its index
entry is appended, so a frame that fails to parse (a genuine prefix, not a complete-but-invalid record) is what a crash between the two leaves.
**The object index is never the witness of this** (it is a pure cache; see above) — `verify` checks connectivity instead: every object a sealed
Block's state, a queued Patch in any active session's WAL, or a ref tip references must exist and read. An unparseable frame is reported as
*possibly holding* a missing object, and named as one, only while connectivity reports something of that container's own type still missing;
otherwise it is a harmless remnant. `verify` and `doctor` report it as a warning (`interrupted appends: N`, `PRIKK-DOCTOR-OBJECT-INTERRUPTED-APPEND`)
naming the offset, and exit 0 unless connectivity itself fails — which fails `doctor` too, not only `verify`; every later object is still scanned
and read. A frame an index entry names, that the containers cannot actually produce, stays a failed item. The active WAL has no such case (an
append refuses past a tail, so an interior partial frame is always damage), and the ref log keeps a failed item for it today, because nothing at
the reader names a ref-log record.

**RFC 164 round 2 Rule E (0.49.0) generalizes the same damage-vs-remnant question to a complete, decodable object that itself names a missing
reference** — not an unparseable frame (the case above), but a fully sound Block whose own `parent_block_ids`, `patch_ids`, or `snapshot_blob_ref`
names an object that does not exist. Before this round that was always a hard failure, regardless of whether anything still needed the Block making
the claim. Now: `verify`/`doctor` compute, fresh on every run, every object id reachable from committed state (a ref, a received pointer, a queued
patch, or a sealed block reached from them — the same connectivity roots the paragraph above already uses, walked further: a ref's RefState reaches
its own target Block or Tag and its prior RefState lineage; a Tag reaches its target Block; a Block reaches its own parents, patches, snapshot blob,
and merge lineage). A Block with a dangling reference is damage, exactly as before, only if the Block itself is reachable this way; otherwise it is an
**unreferenced remnant** — a warning naming the object and what it lacks ("re-run the import if you still have the bundle; otherwise it is harmless"),
and `verify` exits `0` over it, same as the frame-level case above. No command removes a remnant in 0.49.0. A remnant made reachable afterward (a new
branch created over it, say) is reclassified as damage on the very next run, since reachability is never cached. **Scope, this round**: only a Block's
own three reference fields get this treatment — `RefState`'s and `Tag`'s reference fields are existence-checked only where a ref reaches them: a ref tip's
target (a Block, or a Tag and then its Block) must exist when `verify` reads the ref (`refs/verify/scan.rs:180`,
via `ensure_ref_target_valid`, `refs/verify/scan.rs:443`), and a received tip's previous RefState must exist
(`verify.rs:1951`). A RefState or Tag that no ref tip points at is not checked, independent of
Rule E, and extending that is separate, larger scope this round does not cover; `RecognitionClaim`'s own references stay untouched by design (never
trust-conferring, never existence-checked).

## Active Ref Metadata

The active WAL is paired with active ref metadata that records which local branch ref owns the
non-empty WAL. A non-empty active WAL with missing or malformed active ref metadata is an
active-session integrity issue. Seal refuses that state rather than guessing which ref should receive
the WAL records. Since RFC 166 (0.49.0), the same issue is also raised when the metadata is present and
well-formed but disagrees with the session's own commit witness (D6) — a session cannot have two
owners, so the two are checked against each other, not only the metadata's own shape. Either shape
refuses with the same text, naming `prikk doctor --restore-queue-target --ref <ref>
[--not-current-branch] [--plan-only]` (RFC 166 D5, as amended by §14) as the way out: the ref always
comes from the caller, never from the witness, and the previous metadata bytes are saved to `recovery/log` before the
file is rewritten in place (truncate, then append; RFC 168 A1). The WAL here is already non-empty, so a tear between
the truncate and the append can leave the file empty; the saved bytes are what undo it, by `--recovery-restore <run id>`.

**Which branch the verb will accept (RFC 166 §14, 2026-10-05).** D5's original condition —
refuse unless the queue "validates against `<ref>`'s current tip by the same check `seal` makes" —
turned out not to exist: `seal` checks no such thing (a Patch names neither its own ref nor its own
base), so a queue built on one branch could be silently attached to, and then published onto, a
completely different one. §14 replaces it: with a readable commit record, `<ref>` must equal the
record's own ref, unchanged; without one, `<ref>` must be the caller's own current branch (the same
resolver `commit` uses for its default) unless `--not-current-branch` is given, and the same flag is
required when the current branch cannot be resolved at all. A restored owner is final for the verb —
a second restore refuses, the same as any healthy session.

**Residual, accepted by the owner.** A queue made with an explicit `commit --ref X` (or
`rollback-draft` on `X`) while the caller's current branch was `Y` can still be restored to `Y`
without `--not-current-branch`, if the caller does not recognize their own commits in the plan (which
names each one's own message and paths) and skips `--plan-only`. This reaches only a queue with no
readable commit record — a readable one already pins `<ref>` to itself — and is no worse than the
0.20.0-0.48.0 hand-edit this verb replaces.

An empty active WAL with leftover active ref metadata is local debris. Verification and doctor report
that distinction so empty-WAL cleanup does not get confused with sealed-history corruption.

## Seal Publication Flow

`seal --allow-no-audit` publishes the active WAL through the repository storage layers in a fixed
order:

1. Acquire the active lock.
2. Replay the active WAL and reject trailing partial bytes.
3. Reject an empty active WAL, or clean empty-WAL metadata debris where the command path permits it.
4. Require active ref metadata to match the requested local branch ref.
5. Verify the configured MAINTAINER signer against the repository-local trust policy.
6. Persist the signed Patch envelopes from the WAL into the object store.
7. Create a signed Block envelope.
8. Create a signed RefState envelope.
9. Construct the deterministic signed RefUpdate.
10. Append and required-sync the new pointer entry to the shared pointer-index container — the
    publication commit point. An append-only entry has no candidate value to stage first.
11. Append and required-sync exactly one signed RefUpdate record to the shared log container.
12. Confirm pointer/log agreement, then drain the active WAL and remove active ref metadata.

The implementation is designed so interruption recovery lands on a checkable previous ref state or a
checkable new published state. That statement is bounded by the current evidence: unit/integration
tests, no completed crash-matrix or fuzzing campaign, and gates exercised on Linux, macOS, and Windows
(the `macOS mutation test suite` and `Windows mutation test suite` CI jobs run the suite that compiles
there natively on `macos-latest`/`windows-latest`; their per-platform test counts are refilled from the
candidate's CI run and are not stated here) — with the caveat
that DC-76's negative controls (eight remain; G5 retired in DC-98) are demonstrated on Windows for six of them:
G1, G2, G3, G4, G8, and G9 (as a documented no-op). G3 and G8 use the same failpoint injection mechanism as
Linux/macOS, wired into `foundation/fsutil/anchored/windows.rs` by DC-98 (`failpoints.rs` is compiled for Windows).
G6 and G7 have no Windows analogue at all. See
[platform support](./platform-support.md) for the per-guarantee table.

If the active WAL's Patch IDs already match the current published tip, seal reconstructs the expected
no-clock RefUpdate and finishes any exact one-record pointer lead before cleanup. An existing complete
matching record is not duplicated. If the already-published transition cannot be checked exactly,
seal fails closed.

## Required Filesystem Boundaries

Authoritative directories are traversed through anchored no-follow handles on the supported Linux and
macOS mutation paths. Missing directories are created one component at a time, and each new name is
established by syncing its parent before descent. Retry also re-syncs the parent of an observed
component instead of treating presence as proof of earlier durability.

Reads, metadata checks, and directory listings that authorize a mutation use the same retained root
as the mutation. Replacing the visible worktree or `.prikk` path therefore cannot redirect a
check-then-mutate workflow to a different tree. Append retries classify an exact retained complete
record without duplicating it and re-sync the file and parent; required removal re-syncs its retained
parent even when the final entry is already absent.

State that cannot be rebuilt is written in place and flushed, not renamed (RFC 168 §3.3; the list is in
*What is written in place* above). The write sites are `overwrite_in_place_required` callers: `FORMAT`
(`format_upgrade.rs:83`), the commit witness (`commit_boundary/witness.rs:214`), and a recovery restore
(`recovery_log/restore.rs:336`). Only the four caches (commit index, verified blocks, lifecycle cache, object
index) and worktree files still use the atomic replace (`write_file_atomically`, `write_worktree_file_atomically`):
a unique same-directory exclusive temp, complete file sync, atomic replace rename, and required parent sync
(`foundation/fsutil/anchored/linux.rs:30`). An error after rename leaves the final name in place and returns
failure for verification or retry; it does not blindly roll back visible state.

Object publication is an append to the object's type container, not the install of a file (the record is made durable before its
index entry, see *An interrupted append in an object container* above). A write of an id the repository already holds is a no-op
when the stored envelope is byte-identical to the candidate, a merge of signatures outside format 6 (RFC 156), and a refusal when the
payload differs, or when the signatures differ in a format-6 repository. No object temp file exists in the current layout.
Since 0.61.0 `verify` and `doctor` no longer name a leftover `.pobj.tmp.` file under an object-type directory (the `object temp warnings` count and
`PRIKK-DOCTOR-OBJECT-TEMP-DEBRIS` are retired: a diagnostic kept from the retired loose-file layout, which nothing creates). **The temporary files that do exist are the atomic
replace's** (`<file>.tmp.<pid>.<writer token>.<random>` beside `FORMAT`, the caches and the object index): `verify` counts the ones whose writer is gone and
`doctor --remove-stale-temps` removes them (see the command reference). (Until 0.58.0 this paragraph described a no-clobber temp-and-install operation that was retired in DC-98.)

Worktree writes and removals use separately named strict operations. Their errors propagate and may
leave partial worktree effects, but the worktree does not become repository authority. Lock removal
from a guard destructor remains explicitly best-effort because destruction cannot return an error.

## Ref Pointer and Ref Log Recovery

Ref publication uses a signed RefState object, a signed inline RefUpdate log record, and a mutable ref
pointer entry in a shared, append-only container. The pointer is useful for fast lookup, but it is not
trusted by itself.

The ref store validates branch ref names, holds a ref-specific lock, rechecks the expected current
RefState ID, then durably appends the new pointer entry — the publication commit point — before
appending the committed log record. An append-only entry has no candidate value to stage first, so
there is no separate write-then-promote step and no candidate-cleanup diagnostic anymore: the append
either lands durably or it does not.

Verification jointly classifies pointer and log state. A pointer leading the log by exactly one
expected transition is an interrupted publication and makes `verify` fail. If the final log frame is
structurally incomplete (a genuine tail, never a complete damaged record), the completion path below
may truncate and sync only the container's own trailing incomplete suffix before the append; a torn
tail belonging to one ref never enters any other ref's own filtered record sequence, so it cannot
block a different ref's own publish or repair. Fully framed checksum-invalid or malformed records are
never truncation-safe — `--repair-tails` refuses outright on them (RFC 164 §9.2).

Pointer/log agreement with the matching active WAL and metadata still retained is incomplete cleanup,
not a healthy repository state. Verification returns non-zero and unrelated mutation remains blocked
until the completion path below revalidates the transition, appends nothing new, and removes active
state.

### `prikk ref complete <ref>` (RFC 165 R4)

The general completion verb — `seal`'s own DC-38 retry is now one instance of the same mechanism,
not a separate path. Every condition evaluated before any write, in order: (a) the leading `RefState`
verifies under the current trust policy, signed by an adopted maintainer key — **any** adopted key,
not only the one that started the publication; (b) it chains — its ref name, its previous state equal
to the log's own tip, the next sequence; (c) its target exists, with the kind the ref requires; (d)
for a publication that consumed the active WAL (`seal`, `sync seal`), the retained WAL evidence still
matches; (e) no complete damage anywhere in the ref log or the pointer index. Any one failing refuses,
writing nothing.

**K1:** `--plan-only` prints the ref, the leading `RefState` id, its signer key id, its target and
kind, the log tip it chains to, the sequence, the completing key, and any partial tail it would
remove — the identical plan a real run prints before writing, both from the same one computation.

**The write:** one signed ref-log record, by the completing key, through the exact same write path
`publish_locked`'s own completion branch already uses — never a new code path for the append itself.

### `prikk doctor --rebuild-pointer-index` (RFC 165 R5)

The way out when the *pointer index* — not the ref log — is what is damaged or untrustworthy: a
complete damaged pointer-index record, or a stale pointer reading behind the log (the common cause of
the latter: the damaged record is the ref's own *newest* one, so the damage-tolerant reader falls back
to an older, already-sound entry). Re-derives every ref's own state from the ref log directly,
structural and **never trust-filtered** — no signature is re-checked for a record already durable in
the log, only a *current* lead re-enters trust (the same R4 rule above, reused, not re-derived).

**It refuses, writing nothing**, if the ref log itself has damage or a tail (repair that first — the
rebuild's own source of truth must be trustworthy before anything is derived from it), if the *pointer
index's own container* has a tail (0.50.0 step 1 A6 item 5: named `--repair-tails` the identical way the
generation log's own tail already was, since `0db67cc4` — before this round the plan proceeded over it
and the torn slot was abandoned, unsaved, on the next write), if the generation log itself has a tail, or
if **any** lead anywhere in the repository is completable: completing it is the correct fix, and a
rebuild would otherwise drop an authorized transition, the one outcome this verb must never produce. A lead that
fails R4's rule is **dropped** and named — unless it fails only by depth, more than one transition
ahead while every `RefState` in it still verifies and chains soundly back to the log: dropping that
would discard every one of those transitions, not only the first, so it is **refused** instead,
naming the ref and the depth, with the way back (restore the ref log from a copy, then run the
rebuild again). A merely stale pointer (behind the log) is **restored**, a distinct outcome from
either — nothing authorized is discarded restoring one.

**K1:** `--plan-only` prints, per ref, its state before and after, and every dropped lead or restored
ref — the identical plan a real run writes from.

**The write:** truncates the ref-pointer index's other slot, writes the rebuilt records, then switches
the generation log to it — atomic, as `compact` already does for the same container; the old slot
survives until the next compaction. **Only when every ref's state would actually change** (0.50.0 step
1 A6 item 5): when the pointer index already matches the log for every ref, a real run writes neither a
new slot nor a new generation record, and says so ("pointer index already matches the log; nothing
written") — before this round it wrote a new generation unconditionally, even over an already-healthy
index.

**The way back:** before flipping away from the live slot, a real run
saves a full copy of it, the rebuilt slot's own pre-rebuild bytes, and the generation log's own
before/after bytes, to the recovery log under one run -- `prikk doctor --recovery-restore <id>` undoes
the switch byte for byte, rewriting both slots and re-appending a generation record naming the old
slot live again. A restore refuses, and writes nothing, if anything since has changed what it would
overwrite — most notably an ordinary write landing in the rebuilt slot (a new branch, a publication):
its own saved hash, checked fresh at restore time, is what catches that, not a second file's state.

## A Write Never Buries a Crash State (RFC 163)

**The rule, at six files: before an append, the writer confirms under its lock that the file ends at
its last sound record. If it does not, it refuses before appending to that file**, naming the file, the
byte offset where the sound content ends, how many bytes follow, and the way out. For four of the six
(the trust-key and trust-policy containers together, the received index, and every generation log) this
is also a whole-operation guarantee: the command writes nothing at all when it refuses. For the other two
(the pointer index and the author-key container) it is narrower: only the guarded file itself is left
untouched — see each bullet below for what else the command may already have written, and why that is
harmless. Before this round, a torn
tail that `verify` already accepted as harmless (the pointer index, under RFC 162 rule 3 above) or said
nothing about at all (the other five, still under the pre-0.48.0 shape rule, N2) was invisible to the
*next ordinary write* at these files: the write appended behind it, blind, and turned an accepted crash
state into permanent damage — `verify` failing for good, and on some of these files a `seal` or `commit`
refused too.

**RFC 164 Rule A (0.49.0) extends the same tail-by-position rule to all six of these files' own read
and repair paths, not only the write-side refusal above.** Before this: a torn *prefix* at these files
already read as a repairable-looking tail, but 100 or more zero or random bytes at the same position
read as *damage* under their own pre-0.49.0 shape rule -- readers refused ("\<container\> has a damaged
entry"), and no repair verb existed for any of the six (or the three generation logs, listed together
with them below). Now: a tail is a record whose header or body is incomplete, or bytes that are not a
record header at all (no magic, or an unknown version), when nothing sound follows -- a torn prefix,
zeros, or garbage all count, the same rule RFC 162 rule 3 already gave the WAL and the pointer index --
and readers tolerate it. `verify`/`doctor` report a tail (a warning, naming the file, the offset, the
byte count, and the repair) and interior damage (a sound record following bad bytes) separately, and
`prikk doctor --repair-tails` truncates every tail across all eleven covered files (the seven RFC 164 Rule A files, the WAL, the pointer
index, the ref log, and, since 0.61.0, the trust chain) in one run, saving what it removes first, refusing
before touching anything if any covered file has interior damage -- see "Doctor Repair Boundary" below
for the full mechanism. The bullets immediately following describe the write-side refusal RFC 163
already gave each file, which RFC 164 does not change.

**RFC 164 §9 (Addendum 1, 0.49.0): a complete record is never a tail, even when it is last.** Rule A's
first accepted text said "whatever its shape," which let a *complete* record (its own header valid,
its whole claimed body present) whose checksum or envelope fails be truncated as if it were a crash's
torn remnant. It is not one: a crash can only interrupt a write, so everything a crash leaves is
*incomplete*; a complete record was fully written, and a failing checksum on it is corruption *after*
the fact. For files whose last record carries a decision -- the trust policy's latest snapshot, a
generation log's live slot, the pointer index's newest pointer -- silently removing it re-asserts the
*previous* decision: measured on a real build, a single flipped byte in the trust policy's newest
snapshot, followed by the pre-§9 repair, silently re-trusted a key that snapshot had just revoked, with
`verify` exiting 0 throughout. §9 corrects this for the seven Rule-A files and the pointer index (the
WAL keeps RFC 162 rule 3 exactly as it was -- see below): a complete record whose checksum or envelope
fails is damage, even when last. `verify` fails and names it; `--repair-tails` and
`--repair-pointer-index-tail` refuse and change nothing; readers fail closed on it exactly as they do
on any other interior damage, never silently resolving to an older, undamaged state. The cost, accepted
knowingly: a single corrupted byte in the last complete record of one of these files now stops the
commands that read that file (for the pointer index's own generation log, that is nearly every
command), where before it was quietly repaired into a rollback. The way out is `prikk doctor --rebuild-pointer-index`
(RFC 165 R5; see *Ref Pointer and Ref Log Recovery* above), which re-derives the pointer index from the ref log and
refuses while the ref log itself is damaged or has a tail, or while any lead is completable. Restoring the file
from a copy is the other way out. **The WAL is
deliberately not part of this correction**: removing its own damaged last record loses a queued commit,
which is saved to `recovery/log` (under `.prikk/`) and disclosed (N6) -- a loss of work in progress, not a rollback of
already-committed trust or ref state. The commit witness (N6, above) tells a genuine crash apart from later damage
there, so an acknowledged record is never removed as a tail.

**RFC 164 §9.2 (Addendum 2, 0.49.0): the checksum decides whether a record is complete, not its header.**
§9 decided completeness from the header's own magic, version, and length fields -- but any one of those
three can itself be the single corrupted byte a complete write left behind, no more a crash's own
signature than a flipped body byte is. A flipped **header** field read as a tail under §9's own rule, and
every reader rolled back to the state before the last record *before any repair even ran* -- measured on
a release build: a single flipped magic, version, or length byte in the trust policy's last snapshot, or
in the pointer index's or its generation log's, and `trust maintainer check`/`branch list` showed the
previous state immediately, with no `--repair-tails` involved at all. Corrected: at a tail candidate, the
checksum is recomputed with the format's own real magic and version constants -- never the stored,
possibly-corrupted bytes at that offset -- over two candidates: the body the stored length claims, and
the body that runs to the end of the file (catching a corrupted length field itself). A match either way
means the record is complete, whatever its header says; only genuine corruption of the checksum or body
itself still resolves as a tail when nothing sound follows. One shared helper
(`frame_resync::complete_by_checksum`), called by all six decoders (trust keys, trust policy, author
keys, the received index, the three generation logs, the pointer index) and their write-side tail scans
alike, before any of those three header fields is trusted. **Verified exhaustively, not sampled**: a
store-level test per decoder flips every single byte offset of one complete record (decode only, cheap)
and asserts none of them decodes to a tail; on a release build, flipping every offset of a real last
record across the trust policy, the pointer index, and its generation log (263 offsets total) produced
zero rollbacks, before or after the repair, in every case. **Still open:** corruption spanning more than
one field of the last record at once (a zeroed sector, say) can still read as a tail -- this rule
resolves a single field's own corruption against an otherwise-intact record, not multiple fields
corrupted together; a per-record witness (format 8) is what would tell that shape apart reliably, and is
not yet built. The WAL is untouched by §9.2 too, for the same reason §9 leaves it alone.

**RFC 164 Rule D (0.49.0): a publishing command's own content object is now written only after the
pointer index's own tail/damage check, not before.** Before this round, the pointer-index bullet below
described a real gap: `seal`, `tag create`, `merge`, and `sync seal` each wrote their own new Patch and
Block objects first, and only reached the pointer index's own compare-and-swap check -- the same read
that now also checks the tail -- immediately before the RefState object that publication itself writes.
A refusal there left the Patch and Block already durably written, unreferenced by anything until the
pointer index moved; harmless (nothing references them, `verify` exits 0), but unnecessary work repeated
on every retry until the tail is repaired. Each of these four commands now calls the same tail/damage
check once more, at the very top of the command, before that earlier content write -- `branch create`
needed no change, since it writes no content object of its own before reaching the pointer index at all
(see below). The author-key container gets the same treatment for a new author's first commit: the
check that used to run immediately before the WAL append now also runs at the top of
`author_worktree_patch`, before the commit's blob, object-index, commit-index, and lifecycle-cache
writes. In every case, the retry after `prikk doctor --repair-pointer-index-tail`/`--repair-tails` still
reuses whatever was already durably written rather than writing it again -- that half of each bullet
below is unchanged; what moved is only how much gets written before the file's own tail is ever checked.

**Refuses only when that write would actually append.** An operation that turns out to be a no-op for
one of these files — re-adding a maintainer key already adopted under the same public key, removing one
that was never adopted, a commit by an author whose key material this repository already recorded —
appends nothing, and is unaffected by a tail on the file it would otherwise have written to. The check
still runs, and still reads what the operation already reads; it is the *refusal* that is conditioned on
whether an append is actually about to happen, not the read.

**The six files, and the way out:**

- **The pointer index.** `seal`, `tag create` (and `sync adopt-tag`), `merge`, and `sync seal` each call
  the pointer index's own tail/damage check at the very start of the command (RFC 164 Rule D, 0.49.0) —
  before writing their own Patch or Block objects — naming `prikk doctor --repair-pointer-index-tail` on
  an unclean tail; the repair already exists (RFC 162). The same check still runs again, redundantly and
  harmlessly, at the compare-and-swap step every publication performs immediately before its own RefState
  write. `branch create` writes no content object of its own before that compare-and-swap step, so for it
  this one check was already both the first and the only content write in the command — it carries no
  separate early call. **This is a claim about the pointer index file only, not about the whole
  command**: a refusal over the tail itself now precedes every content-object write these commands make,
  so a retry after `prikk doctor --repair-pointer-index-tail` starts clean rather than reusing objects a
  refused attempt left behind.
- **Trust keys and trust policy, together.** `trust maintainer add`/`remove` refuse the same way,
  **entirely before either container's first write** — a fix in this same round, after review: the first
  shape checked and appended to the trust-key container, then checked the trust-policy container, so a
  torn *policy* tail alone (the key container clean) left the key recorded but the policy refused, a
  half-applied write. Both containers' tails are now decided before either is appended to, so the whole
  operation writes nothing at all when it refuses, whichever container's tail caused it (RFC 163 §2
  Addendum 2). **The way out (0.49.0): `prikk doctor --repair-tails`**, then retry `trust maintainer
  add`/`remove`.
- **The received index.** `bundle import` (never `sync accept`, which does not touch the received
  namespace) refuses the same way, **entirely before its first write** — before even the bundle's own
  objects are written, the same pre-write phase the author-key check already ran in (0.44.0,
  GHSA-px5q-233r-6hq5: a refused import must write nothing at all). **Also refuses on a damaged entry, not
  only a torn tail** (external review 016, N9, fixed the same round the guard's tail-only walk was added):
  before the fix, the same walk resynced silently past 100 or more zero or random bytes and appended
  behind them, burying damage `verify` had already reported — the one guarded writer where that held,
  since the four sibling files below already refuse through a lookup that fails on any damaged entry.
  **The way out for a tail (0.49.0): `prikk doctor --repair-tails`**, then retry the import; genuine
  interior damage (a sound record follows the bad bytes) still gives no truncation advice, the same as
  the sibling files' own damaged-entry case below.
- **The author-key container.** A commit by an author key id not yet recorded now refuses on this check
  at the very start of `author_worktree_patch` (RFC 164 Rule D, 0.49.0), before the commit writes its own
  new blob content, an object-index entry, or updates the commit-index and lifecycle caches. The same
  check still runs again, redundantly and harmlessly, immediately before the WAL append that would queue
  the commit — exactly where it ran before this round, and where a commit by an already-recorded author
  key id still only ever reaches (see "Refuses only when that write would actually append" above). **The
  way out (0.49.0): `prikk doctor --repair-tails`**, then retry the commit.
- **The generation log, at each of the three compacting containers** (the pointer index, the received
  index, the trust policy container). `compact` refuses the same way, **before its first write** — before
  the retired slot is truncated, not only before the generation record itself — and only in `--execute`
  mode: a `--plan-only` preview writes nothing and is unaffected by a tail on a log it will never write
  behind. **The way out (0.49.0): `prikk doctor --repair-tails`**, then retry `compact`.

**Where each check reads from.** No new whole read was added where an existing one could carry the
answer: the pointer index's guard rides the same replay `ensure_current_matches`'s own compare-and-swap
check already performs; the trust-key and trust-policy guards ride the same replay
`add_trusted_maintainer`/`remove_trusted_maintainer` already perform to compute the current key id list
and look up the key being added; the author-key guard rides the same replay
`check_author_key_conflict` already performs; the generation-log guard rides the same replay
`resolve_live_slot` already performs to pick the live slot. Only the received index's guard is a new read, moved to
`bundle import`'s own pre-write phase: `write_received_pointer` reads nothing before appending today
(there is no CAS to enforce), so there was no existing read to build the check on. It grows with every
import that records a pointer, not only with the number of distinct remote refs (`compact` is what
reclaims stale entries) — measured on a release build at 1,000 and 10,000 entries, a lean tail-only walk
(no entry decoded, no allocation per record) against a full decode: 1,000 entries (159 KB), 182 µs
against 256 µs; 10,000 entries (1.6 MB), 1.65 ms against 2.01 ms. Both are still linear in the file's own
size — checksumming every byte is unavoidable for telling a sound record from damage — so this is a
bounded saving, not a change of complexity class; at these sizes the absolute cost is small either way.

**Not covered, on purpose.** The object index keeps RFC 162 rule 1 (a writer rebuilds it before
appending, rather than refusing). The object containers keep rule 2's connectivity classification, but
now also report an aggregate tail count per persisted object type (RFC 164 Addendum 1, N7:
`verify`/`doctor` print "trailing partial \<type\> container bytes" for each of the seven persisted
object types, 0 for a clean container) — reporting only, no repair; a frame that does not parse is
still classified as before (a warning if its own checksum never verified, connectivity-checked damage
otherwise), unchanged. The ref log keeps its own positive truncation rule (it truncates only a suffix
that is a prefix of the record it expected to write next) — **the ref log was not in this round's
scope**. Its own interrupted publications (N3: a crash inside `branch create`/`tag create` leaving its ref-log
record torn, and a later `seal` of a *different* ref appending behind it) are settled by RFC 165: R3 makes every
publication refuse while another is incomplete (`refs.rs:212`, `ensure_no_incomplete_publication`), and R4's
`prikk ref complete <ref>` finishes the interrupted one (`main.rs:301`; see *Ref Pointer and Ref Log Recovery*
above).

## Doctor Repair Boundary

`doctor --repair-wal-tail` acquires the active lock and truncates incomplete trailing active-WAL bytes
after an under-lock publication guard and verification have accepted the preceding WAL prefix.
`doctor --repair-index` rebuilds the object index from the containers under the object-store lock — the
index is a pure cache, never touched by any other repair. `doctor --repair-pointer-index-tail` truncates
an incomplete trailing pointer-index record under the pointer-index lock, mirroring `--repair-wal-tail`
exactly. **`doctor --repair-tails` (RFC 164 Rule C, 0.49.0)** truncates every tail across all ten
covered files (the WAL, the pointer index, the seven RFC 164 Rule A files, and the ref log) in one run: `ActiveLock`
first (covering the WAL, trust keys, and author keys, none of which has its own dedicated container
lock), then the pointer-index, received-index, and trust-policy container locks together (each also
covering its own generation log) — reusing `--repair-wal-tail`'s and `--repair-pointer-index-tail`'s
own repair functions for the WAL and the pointer index, unchanged. It reads all ten files once, before
touching any of them: if any one has interior damage, it refuses immediately, naming every such file,
and truncates nothing anywhere. Otherwise each file with a tail is truncated under its own lock, saving
the removed bytes to `recovery/log` (under `.prikk/`) first; a file with no tail is reported clean. It is
mutually exclusive with every other repair flag in one invocation (`args.rs:544-556`).
**None of the seven repair flags that change repository state ever removes a sound record**: the tail repairs
truncate only what a true torn tail covers, `--repair-index` rebuilds only the cache, and
`--discard-damaged-commits`, `--restore-queue-target` and `--rebuild-pointer-index` act only on the rows their own
plans name; on genuine damage each refuses and changes nothing. **This held exactly to the letter of "whatever its shape" until RFC 164 §9** (Addendum 1,
0.49.0): a complete record whose checksum failed used to satisfy "whatever its shape" too, and both
`--repair-tails` and `--repair-pointer-index-tail` would truncate it -- removing a record that was, in
fact, sound in every way except its own checksum, and rolling back the decision it carried. §9 closed
that for a corrupted body byte; **§9.2 (Addendum 2) closed the matching gap for a corrupted header
field** -- a flipped magic, version, or length byte rolled readers back *before either repair verb even
ran*, so completeness is now decided by the checksum (above), not by the header. Doctor diagnoses
ref-publication states but does not sign, promote, or reconstruct ref authority. Its only append is to the
recovery log (`recovery/log`), made before a repair removes or rewrites bytes (`doctor/repair_tails.rs:300-301`,
`doctor/restore_queue_target.rs:29`).

The [integrity and recovery diagnostics](./integrity-recovery.md) reference owns the full diagnostic
catalog: verification checks, `DoctorIssue` codes, severities, and diagnostic interpretation. This
page intentionally does not duplicate that catalog.

Repairs are not gated on the whole-repository verification result, and a repository-wide error does not by itself
stop one. Each repair checks its own preconditions and writes nothing when they fail: `--repair-tails` refuses on
interior damage in any covered file, `--rebuild-pointer-index` refuses on ref-log damage or a tail or any
completable lead, and `--discard-damaged-commits` and `--restore-queue-target` refuse on their own plan conditions.
Those three act on the very errors `verify` reports for their own rows. Repairs also do not auto-trust keys, repair signatures, repair checksum mismatches, rebuild missing objects,
recover missing key material, or clear unsafe active sessions.

## Stale Locks and Manual Repair

`active.lock` is acquired with exclusive file creation. If a process dies while holding it, the file
can remain, and clearing it is the operator's decision, made with `prikk unlock`. A bare `prikk unlock`
lists every held lock with its recorded process id and an advisory check of whether that process still
appears to be running; `prikk unlock --lock <path>` clears one lock after a typed `yes`, or with
`--yes`. A lock whose holder appears to be running is marked "do not clear", and one whose liveness is unknown is
refused too (0.58.0), unless `--force`; only "does not appear to be running" is cleared on `--yes`, and that answer only
advises, so prikk does not decide for the operator. `prikk doctor` names every held lock too
(`PRIKK-DOCTOR-HELD-LOCK`, informational; it does not change `doctor`'s exit code), and the
`lock conflict` error names `prikk unlock`. DC-28 does not define lock stealing, lock expiry, or
automatic stale-lock repair, and they remain deliberately absent: clearing a lock whose process is
still running would let two writers hold the same container. The current lock and compare-and-swap
behavior is covered by the [concurrency and locking](./concurrency-locking.md#stale-locks-and-manual-cleanup)
reference.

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
| A lock's create and release make no directory sync (0.59.0) | `a_lock_acquired_and_released_makes_no_directory_sync` (`crates/prikk-store/src/lock/tests.rs`) | failpoint | Linux, macOS |  |
| A lock costs one file sync (its body) and no directory sync of its own (0.59.0) | `a_lock_costs_one_file_sync_and_no_directory_sync_of_its_own` (`crates/prikk-store/src/foundation/fsutil/caller_tests/sync_count.rs`) | unit | Linux, macOS |  |
| A lock whose body sync fails is retained until `prikk unlock` | `failed_lock_file_sync_retains_stale_lock` (`crates/prikk-store/src/lock/tests.rs`) | failpoint | Linux, macOS, Windows |  |
| A writer waits for a lock whose holder appears to be running and goes on when it finishes (0.59.0) | `a_holder_that_finishes_is_waited_out` (`crates/prikk-store/src/lock/wait_tests.rs`) | unit | Linux, macOS, Windows |  |
| A wait that meets a holder that never ends is refused at the bound (0.59.0) | `a_holder_that_never_ends_is_refused_at_the_bound` (`crates/prikk-store/src/lock/wait_tests.rs`) | unit | Linux, macOS, Windows |  |
| A holder that does not appear to be running is never waited for (0.59.0) | `a_stale_holder_is_never_waited_on` (`crates/prikk-store/src/lock/wait_tests.rs`) | unit | Linux, macOS, Windows |  |
| A lock this process holds is never waited for (0.59.0) | `a_lock_another_thread_of_this_process_holds_is_never_waited_on` (`crates/prikk-store/src/lock/wait_tests.rs`) | unit | Linux, macOS, Windows |  |
| A wait goes up the lock order only, so two waiters cannot wait for each other (0.59.0) | `the_rank_rule_breaks_the_active_and_leaf_cycle_across_two_processes` (`crates/prikk-store/src/lock/wait_tests.rs`) | unit | Linux, macOS, Windows |  |
| Every lock kind is in the held record the rank rule reads (0.59.0) | `every_lock_kind_registers_and_unregisters` (`crates/prikk-store/src/lock/wait_tests.rs`) | unit | Linux, macOS, Windows |  |
| A writer waits for a publication in flight and goes on when it finishes (0.59.0) | `a_writer_waits_for_a_publication_in_flight_and_goes_on_when_it_finishes` (`crates/prikk-store/src/refs/tests/no_refs_times_log_precondition.rs`) | unit | Linux, macOS, Windows |  |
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
| `format upgrade` of a format-7 repository killed at every mutating syscall (the marker's one byte is overwritten in place) | `format_upgrade` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `format upgrade` of a format-6 repository killed at every mutating syscall: no kill leaves a trust record under the old number (0.64.0) | `format_upgrade_from_6` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
| `format upgrade` of a format-8 repository killed at every mutating syscall: no kill leaves a trust record under the old number (0.64.0) | `format_upgrade_from_8` (`crates/prikk-cli/tests/real_kill_sweep.rs`) | real-kill | Linux (x86_64) | every ordinal, at syscall entry; x86_64 only (the driver reads `orig_rax`) |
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

**Crash points no test holds**, so that this table is not read as wider than it is (each is a candidate in the ROADMAP, not a
defect found by running anything):

- **Since 0.59.0, `commit`, `seal`, `uncommit`, `tag create`, `branch create`, `ref complete`, `compact` and every repair verb of
  `doctor` have a real kill at every mutating syscall (Linux x86_64 only: the `Linux (x86_64)` rows).** Not killed for real: the verbs
  the inventory (`real_kill_sweep/inventory.rs`) names with a reason (among them `sync accept`, `bundle` and `archive` end to end
  beyond the rows above, `branch switch`'s publishing path, `checkout`, `trust`, `rollback-draft`, `mv`, `received`,
  `config`); **`setup` and `key generate --out` were found unsound by the sweep and are fixed (0.59.0 step K6):** a kill left a part-written seed or key-id file in the user's key directory, which refused every later `commit`, `seal` and `setup`; each key file is now published whole by a no-replace rename, and a torn one an earlier release left is named with the files to remove. **`init` was found unsound at one ordinal and is fixed (0.59.0 step K4):** a kill between creating `.prikk/FORMAT` and writing
  the format number left an empty marker every command refused and none cleared; the marker is now written last through a temporary and a
  rename, a kill leaves it absent, and the sentence for an absent or empty marker names `prikk init` or `prikk format upgrade`. The sweep kills a process: it does not lose power, and it does not tear a write inside one syscall.
- **No real-kill test runs on Windows** (the sweep is `Linux (x86_64)`, the older real-kill rows `cfg(unix)`), and a power loss that loses the recovery log's first-creation name on Windows is not
  injectable (the residual stated above).
- A failure *saving* the recovery
  log during `--repair-wal-tail`; a kill or failpoint on the received-pointer append and on `bundle import --adopt`'s publish; the
  archive import journal read by `verify`, and a torn or damaged journal; a crash during the atomic replace of the verified-blocks
  record, the commit index or the lifecycle cache on its own; `sync accept` killed for real; `compact` killed for real and
  `compact --plan-only` over a tail; a temporary file an atomic replace left (`doctor --remove-stale-temps`).

## Deferred Work

Still deferred: the broad crash-matrix campaign, a fuzzing campaign for WAL/ref-log recovery (the
proptest decoder property tests in `crates/prikk-store/src/test_gates/framed_decoder_fuzz.rs` are a first fuzz
target, not that campaign), macOS and Windows filesystem validation, broad active-session
recovery, ref-log repair beyond `ref complete` and `--repair-tails` (a complete damaged ref-log record still needs
a copy, RFC 165), missing-object recovery, object quarantine or garbage collection, multi-ref backup export,
a rehearsed repository-format-migration restore, stable repository-format migration, and
production-readiness claims. Single-ref backup/restore tooling is no longer deferred —
`prikk bundle export`/`verify`/`import`, see [Backup and Restore](../guide/backup-restore.md).

## Claim-to-Source Anchors

| Claim | Source anchors |
|---|---|
| Commit persistence appends exact signed Patch envelopes to the active WAL and required-syncs the WAL file. | [`wal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/wal.rs), [DC-37](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-37-REQUIRED-FILESYSTEM-DURABILITY.md) |
| WAL replay reports incomplete trailing bytes separately from complete-record checksum failures. | [`wal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/wal.rs), [PR-004](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/PR-004-WAL-HANDOFF.md), [PR-006](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/PR-006-VERIFY-HANDOFF.md) |
| WAL-tail repair truncates only a trailing prefix of the last frame, preserving every complete, sound record behind it; a damaged record with sound records behind it refuses rather than truncating past it (unchanged since RFC 162), and since RFC 166 it also refuses rather than remove a record the active session's own commit witness already names as acknowledged. | [`wal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/wal.rs), [`doctor.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor.rs), [`commit_boundary/classification.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/commit_boundary/classification.rs), [PR-012](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/PR-012-DOCTOR-REPAIR-HANDOFF.md), [RFC 166](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/166-a-queued-commit-has-a-witness.md) |
| `--discard-damaged-commits` removes an acknowledged commit the active WAL no longer holds soundly, or declares it lost, saving the removed bytes first, all-or-nothing, the same way `--repair-wal-tail` does; `--restore-queue-target --ref <ref> [--not-current-branch]` gives an owned queue its owner back by rewriting the active ref metadata in place, after saving its previous bytes to `recovery/log`, with the ref always supplied by the caller, never read from the witness, and accepted only when a readable commit record agrees or (absent one) it is the caller's own current branch or `--not-current-branch` is given (RFC 166 §14). Both are `--plan-only`-previewable and refuse, writing nothing, over every row they do not act on. | [`doctor/discard_damaged_commits.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor/discard_damaged_commits.rs), [`doctor/restore_queue_target.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor/restore_queue_target.rs), [RFC 166 D5/§14](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/166-a-queued-commit-has-a-witness.md) |
| Non-empty active WALs require valid active-ref ownership metadata; empty-WAL metadata debris is separate local debris. | [`verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/verify.rs), [`doctor.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor.rs), [DC-15](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-15-ACTIVE-SESSION-INTEGRITY-HARDENING.md) |
| Seal rejects trailing partial WAL bytes, missing/malformed active ref metadata, and mismatched active ref ownership before publication. | [`seal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/seal.rs), [DC-15](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-15-ACTIVE-SESSION-INTEGRITY-HARDENING.md) |
| Seal persists WAL Patches, creates signed Block and RefState objects, durably appends the pointer commit point, appends exactly one signed RefUpdate, confirms agreement, then drains active state. | [`seal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/seal.rs), [`refs/publication.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/publication.rs), [DC-38](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-38-REF-PUBLICATION-CRASH-RECOVERY.md) |
| Seal verifies the configured MAINTAINER signer against repository-local trust before publication. | [`seal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/seal.rs), [`trust.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/trust.rs), [DC-11](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-11-MAINTAINER-TRUST-STORE.md) |
| Ref publication uses ref-specific locking, compare-and-swap checks, signed RefState/RefUpdate envelopes, pointer-first commit, and an idempotent exact log append. | [`refs/publication.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/publication.rs), [`refs/pointer_index.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/pointer_index.rs), [`refs/container.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/container.rs), [DC-38](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-38-REF-PUBLICATION-CRASH-RECOVERY.md) |
| An object write appends to its type's container, durable before its index entry; a write of an id the repository holds is a no-op when the stored envelope is byte-identical, a signature merge outside format 6, and a refusal when the payload differs. The no-clobber temp-and-install operation this row used to describe was retired in DC-98, and no current writer creates an object temp file. | [`object_store.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/object_store.rs), [`foundation/index.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/foundation/index.rs), [DC-36](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-36-EXISTING-OBJECT-PUBLICATION-INTEGRITY.md) |
| Doctor's `--repair-main-ref` input is recognized but always refused and performs no repair; `prikk doctor` itself signs nothing and appends to no repository container; its only append is the recovery log (`recovery/log`), before a repair removes or rewrites bytes. | [`doctor.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor.rs), [DC-38](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-38-REF-PUBLICATION-CRASH-RECOVERY.md) |
| Interrupted ref publication completion (`prikk ref complete <ref>`) requires an adopted maintainer signer — any adopted key, not only the one that started the publication — and, only for a WAL-consuming publication (`seal`, `sync seal`), matching retained WAL evidence. | [`ref_completion.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/ref_completion.rs), [`seal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/seal.rs), [RFC 165](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/165-ref-publication-one-read-a-log-that-speaks-and-a-way-out.md) |
| The ref-pointer index rebuild (`prikk doctor --rebuild-pointer-index`) re-derives it from the ref log alone, structural and never trust-filtered; it signs nothing. | [`pointer_rebuild.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/pointer_rebuild.rs), [RFC 165](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/165-ref-publication-one-read-a-log-that-speaks-and-a-way-out.md) |
| Doctor began as read-only diagnostics, and current mutating repairs remain opt-in and narrow. | [`doctor.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor.rs), [PR-011](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/PR-011-DOCTOR-HANDOFF.md), [PR-012](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/PR-012-DOCTOR-REPAIR-HANDOFF.md), [PR-013](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/PR-013-REF-RECOVERY-HANDOFF.md) |
| Ref pointers are mutable, not roots of trust. | [`refs.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs.rs), [`refs/pointer_index.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/pointer_index.rs), [data model](./data-model.md) |
| Durability/platform claims remain limited by current test evidence and gates exercised on Linux, macOS, and Windows. | [DC-24 baseline recap](https://github.com/prikk-vcs/prikk/blob/main/rfcs/handoffs/DC-24-data-model-trust-threat-docs/baseline-recap.md), [DC-24](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-24-DATA-MODEL-TRUST-THREAT-DOCS.md), [DC-28](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-28-DURABILITY-CRASH-RECOVERY-REFERENCE.md) |

## Provenance

This reference follows the DC-26 documentation-home model: current-state references live in the
published mdBook, not under `rfcs/fdds/`. Its required-sync and ref-publication sections were last
updated for the DC-37 and DC-38 implementations, reviewed as part of the combined 0.18.0 release.

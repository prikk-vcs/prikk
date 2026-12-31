# Durability

What prikk makes durable, in what order, and what each crash leaves for the next command. The files are in [Repository Layout](./repository-layout.md), the objects in [Data Model](./data-model.md), and the `verify` and `doctor` findings in [Integrity](./integrity-recovery.md). The locks are in [Locking](./concurrency-locking.md#what-a-lock-is-and-what-a-power-loss-leaves), and what holds on each operating system is in [Platforms](./platform-support.md). What an older release left in a repository is in [Release and Compatibility](./release-compatibility.md#what-older-releases-left).

## Commit Persistence Boundary

A successful `commit` appends the signed patch envelope, exactly as signed, to the active WAL. The append rejects an envelope that is not a patch or is not signed, writes a checksummed record, and syncs the WAL file. A failed sync is an operation failure, and what was written stays for replay.

That is the boundary of the active session. It does not mean that the patch is sealed into a block, a ref state is published, a ref pointer has moved or the WAL is drained: `seal` does those later.

## WAL Replay and Tail Handling

Replay reads sound records from the start of the file. A record holds magic, version, sequence, body length, checksum and the encoded signed envelope. Bytes after the last sound record are reported separately, as trailing partial bytes.

**For the WAL, the tail is everything after the last sound record, when no sound record follows it, whatever its shape:** an interrupted append, zeros, garbage, or a last record whose header parses and whose checksum does not match. If a sound frame (magic, a valid header, a body that passes its checksum) starts anywhere in the remainder, the fault is **interior damage**. It is reported as a failed record at its offset, and the sound records after it are still read.

Only that question decides tail from damage: a sound record behind the fault makes it damage, and none makes it a tail. A true tail is the only case `doctor --repair-wal-tail` truncates. Deciding by position loses nothing, because a repair keeps every byte it removes.

**The scan for a sound record has a work budget:** the bytes it hashes are at most 8 times the file's size, shared by every candidate and every ordinary record check in the same read. Without it, a file packed with fake frame headers, each claiming a body that reaches the end of the file, would cost time proportional to the square of its size. When the budget runs out the file is damage, not a tail: ambiguity resolves to damage. The same bound holds for every other framed file.

### An acknowledged commit is never removed as a tail

A record whose bytes are all present but whose checksum fails (bit rot, a write the storage layer reordered) cannot be told from a crash-torn prefix once nothing sound follows it. So each commit also writes a small local witness: the ref name, the sequence number, the patch id and frame hash of the last record it acknowledges, a running hash over every acknowledged frame (it shows that an earlier record was substituted), and the ref's tip at that time. It is checked against the WAL independently of the WAL's own content.

A never-acknowledged crash tail is removed as a tail. An *acknowledged* record that is damaged or missing refuses instead: `verify` exits `1`, and `commit`, `seal` and `rollback-draft` refuse and name it. `prikk doctor --discard-damaged-commits [--plan-only]` is the way out. It saves the removed bytes to the recovery log first, as `--repair-wal-tail` does, and rewrites the witness to cover the sound prefix that remains.

### What counts as a tail in each file

The rule is not the same for every framed file.

| file | what counts as a tail |
|---|---|
| the WAL and the pointer index | Everything after the last sound record, when no sound record follows (the position rule above). The pointer index leads the log by design, so it gets the same repair as the WAL. |
| the object index | None. It is a pure cache: a damaged tail or record there is never refused. A writer rebuilds it from the containers before it appends, and a reader falls back to scanning them. |
| the object containers | Classified by connectivity, not by position. An unparseable frame is a harmless remnant unless something committed (a sealed block's state, a queued patch, a ref tip) needs the object it might have held. |
| the ref log | **The end of the ref log is one end, whoever left it.** A command that publishes a ref refuses, before it writes, over an incomplete end that no pointer of this ref explains, naming `--repair-tails`, which truncates a tail by position where no pointer leads the log. Where this ref's own pointer leads the log (a publication that stopped), the publication saves what follows the last sound record in the recovery log, cuts it, and writes the whole record: so do `ref complete`, `seal`'s retry and every command that publishes. |
| the received index, the author keys, the trust keys, the trust policy, the generation logs, the trust chain with its witness and anchor, and the log of work taken back | The position rule. A *complete* record whose checksum or envelope fails is damage even when it is last ([below](#a-write-never-buries-a-crash-state)), and is refused, not truncated. |

## A repair keeps every byte it removes

Before `--repair-wal-tail` truncates, it appends exactly the bytes it will remove to the recovery log (`.prikk/recovery/log`, durably, under the same lock), and only then truncates; its output names the entry. If saving fails, nothing is truncated. The entry holds the raw WAL bytes, so a record removed by mistake can be read from it: the removed region starts at the recorded offset of the old WAL, with the same framing.

`prikk doctor --recovery-list` shows the entries by run, `--recovery-restore <run id>` undoes a run, and `--recovery-clear` empties the log; the conditions of a restore are in [Repository Layout](./repository-layout.md#the-recovery-log). The log is never authority: `verify` reads it only to report its own state, which never changes `verify`'s exit status.

**Every repair that removes or rewrites repository state saves it first.** The list of repairs is in [Commands: Check and repair](./commands/repair.md#the-repairs-doctor-can-make). Two save nothing, because temporary files and caches hold nothing that is not elsewhere: `--remove-stale-temps` and `--rebuild-caches`. `--repair-index` saves the ids it cannot re-derive, when there are any.

**The one exception is the end of the ref log behind a pointer that leads it.** A publication of that ref (`prikk ref complete <ref>`, `seal`'s retry, the stopped command run again) cuts it as part of its own write, after saving the bytes in the recovery log (`prikk doctor --recovery-list` shows them), and writes the record whole. An end behind no such pointer goes through `--repair-tails`, which saves it too.

**The recovery log is written in place,** so its saves do not depend on a rename: a save is an append to an existing name, flushed. `init` creates the file, and a repository an older release made gets it at its first write. Nothing is truncated before the save has returned success, so on a running system a repair never drops bytes silently on any platform.

## What is written in place, and what is replaced whole

**In place, flushed, never renamed:** state that cannot be rebuilt and that a writer changes.

- The `FORMAT` marker, in one write at offset 0: `10\n` over `9\n` (the file grows), and `11\n` or `12\n` over a marker of two digits (it does not).
- The commit witness, overwritten from its first byte and then given its length, never truncated first.
- The rename declarations, and a recovery restore.
- The current-branch pointer, `ref-name` and the worktree record, which are truncated and then written.

A torn write of any of them is refused or rebuilt, never read as cleared.

**Whole, through a temporary file and a rename:** a file written whole for the first time, or one that prikk can rebuild.

- The caches: the commit index, the replay-verified blocks, the lifecycle cache, the trusted-history cache and the object index.
- The log of work taken back, when `doctor --unaccept-all` writes it: it saves the damaged file in the recovery log first, then replaces the log whole.
- `init`'s `FORMAT` and current-branch pointer, `branch switch`'s current-branch pointer when the current branch is unborn, and a lost `FORMAT` marker that `format upgrade` restores.
- The trust anchor's first write, and the trust-import journal.

Worktree files have their own whole-file write.

One consequence: a crash-torn append of a blob whose content is itself a prikk container file leaves a partial frame with a sound frame in its payload. By the rule that is damage, and `doctor --repair-index` indexes the embedded frame as an object. That object is content-addressed and nothing references it, so it changes no state root and no signed output.

## What a crash in the middle of an import leaves

`bundle import`, `archive import` and `sync accept` wait for the disk once on each object container that a chunk touched (a chunk is up to 4 MiB or 4,000 objects), and once on the object index. A killed process or a power loss in the middle of a chunk keeps any subset of what the chunk wrote, in each file independently: a prefix of the bytes, or a prefix followed by zeros to the length written. The states are the ones in this page (present and unindexed, torn, or zeros nothing names), and the same import again finishes them.

**A chunk whose wait failed is not retried.** If the wait on a container, or the append to the index, fails (`EIO`), the import stops. On Linux a second `fsync` after a reported failure returns 0 for pages that never reached the disk, so the index would name them. The chunk's records stay in their containers, unnamed, as a stopped import leaves them, and the same import run again finishes it.

## What an interrupted object append leaves

**An interrupted append in an object container is not damage unless something still needs it.** A container record is made durable before its index entry is appended, so a frame that fails to parse (a genuine prefix, not a complete but invalid record) is what a crash between the two leaves. The object index is never the witness of this, because it is a pure cache. `verify` checks connectivity instead: every object that a sealed block's state, a queued patch in any active session's WAL, or a ref tip references must exist and read.

An unparseable frame is reported as *possibly holding* a missing object only while connectivity reports something of that container's own type still missing. Otherwise it is a harmless remnant. `verify` and `doctor` report it as a warning (`interrupted appends: N`, `PRIKK-DOCTOR-OBJECT-INTERRUPTED-APPEND`) that names the offset, and exit `0` unless connectivity itself fails, which fails `doctor` too. Every later object is still scanned and read. A frame that an index entry names and the containers cannot produce stays a failed item.

The active WAL has no such case: an append refuses past a tail, so an interior partial frame is always damage. The ref log keeps a failed item for it.

**A complete object can name a missing reference.** On every run `verify` and `doctor` compute every object id reachable from committed state: a ref's `RefState` reaches its target block or tag and its earlier `RefState` lineage, a tag reaches its target block, and a block reaches its parents, patches, snapshot blob and merge lineage. A block whose own `parent_block_ids`, `patch_ids` or `snapshot_blob_ref` names an object that does not exist is damage only if it is reachable this way. Otherwise it is an **unreferenced remnant**: a warning that names the object and what it lacks, and `verify` exits `0` over it. No command removes a remnant. One that is made reachable afterwards (a new branch created over it, say) is damage on the very next run, because reachability is never cached.

**Only a block's own three reference fields get this treatment.** A `RefState`'s and a tag's references are checked only where a ref reaches them: a ref tip's target must exist when `verify` reads the ref, and a received tip's previous `RefState` must exist. A `RefState` or tag that no ref tip points at is not checked, and a `RecognitionClaim`'s references never are, by design: a claim never confers trust.

## Active Ref Metadata

The active WAL is paired with active ref metadata that records which local branch ref owns a non-empty WAL. A non-empty WAL with missing or malformed metadata is an active-session integrity issue, and so is metadata that is well-formed but disagrees with the session's own commit witness: a session cannot have two owners. `seal` refuses either shape rather than guess which ref should receive the records.

Both refuse with the same text, which names `prikk doctor --restore-queue-target --ref <ref> [--not-current-branch] [--plan-only]`. The ref always comes from the caller, never from the witness. The previous metadata bytes are saved to the recovery log before the file is rewritten in place (truncate, then write). A tear between the truncate and the write can leave the file empty; `--recovery-restore <run id>` undoes it.

**Which branch the verb accepts.** A patch names neither its own ref nor its own base, so nothing in the queue says where it belongs. With a readable commit record, `<ref>` must equal the record's own ref. Without one, `<ref>` must be the caller's own current branch unless `--not-current-branch` is given, and the same flag is required when the current branch cannot be resolved at all. A restored owner is final for the verb: a second restore refuses, as for any healthy session.

**What the verb cannot rule out.** A queue made with `commit --ref X` (or `rollback-draft` on `X`) while the current branch was `Y` can be restored to `Y` without `--not-current-branch`, if the caller skips `--plan-only` or does not recognize their own commits in it (it names each one's message and paths). This reaches only a queue with no readable commit record.

An empty active WAL with leftover active ref metadata is local debris. `verify` and `doctor` report it as that, so that cleaning it is not confused with sealed-history corruption.

## Seal Publication Flow

`seal --allow-no-audit` publishes the active WAL through the repository storage layers in a fixed order:

1. Acquire the active lock.
2. Replay the active WAL and reject trailing partial bytes.
3. Reject an empty active WAL, or clean empty-WAL metadata debris where the command path permits it.
4. Require active ref metadata to match the requested local branch ref.
5. Verify the configured maintainer signer against the repository's trust policy.
6. Persist the signed patch envelopes from the WAL into the object store.
7. Create a signed block envelope.
8. Create a signed `RefState` envelope.
9. Construct the deterministic signed `RefUpdate`.
10. Append and sync the new pointer entry in the shared pointer-index container: the publication commit point. An append-only entry has no candidate value to stage first.
11. Append and sync exactly one signed `RefUpdate` record to the shared log container.
12. Confirm pointer and log agree, then drain the active WAL and remove the active ref metadata.

Before its first write `seal` also refuses while another ref's publication is incomplete, over acknowledged damage the commit witness names, over any damaged WAL record (not only a trailing partial one), on a closed branch, and when the history it would build on is history this repository does not trust. After the last step it writes the worktree's record (`worktree.baseline`) to name the new block, when the record matched the queue that was sealed.

An interruption lands on a checkable previous ref state or a checkable new published state. That statement is bounded by the tests in [Crash Tests](../contributing/crash-tests.md#crash-tests) and by what [Platforms](./platform-support.md) says each guarantee is on Windows.

If the active WAL's patch ids already match the current published tip, `seal` reconstructs the expected no-clock `RefUpdate` and finishes any exact one-record pointer lead before cleanup. An existing complete matching record is not duplicated. If the already published transition cannot be checked exactly, `seal` fails closed.

## Required Filesystem Boundaries

Authoritative directories are traversed through anchored no-follow handles on the supported mutation paths. Missing directories are created one component at a time, and each new name is established by syncing its parent before descent. A retry syncs the parent of an observed component again instead of treating its presence as proof of earlier durability.

Reads, metadata checks and directory listings that authorize a mutation use the same retained root as the mutation, so replacing the visible worktree or `.prikk` path cannot redirect a check-then-mutate workflow to a different tree. An append retry recognizes an exact retained complete record without duplicating it. A required removal syncs its retained parent again even when the final entry is already absent.

The whole-file replace is a unique same-directory exclusive temporary, a complete file sync, an atomic rename and a required parent sync. An error after the rename leaves the final name in place and returns failure for verification or retry; it does not roll back visible state.

Object publication is an append to the object's type container, not the install of a file. A write of an id the repository already holds is a no-op when the stored envelope is byte-identical. Where the payload is the same and the signatures differ, it merges the signatures, except in a format 6 repository, where it refuses. A differing payload is refused. No object temporary file exists.

**The temporary files that do exist are the atomic replace's:** `<file>.tmp.<pid>.<writer token>.<random>`, beside the file it replaces. `verify` counts the ones whose writer is gone, and `doctor --remove-stale-temps` removes them. A worktree write that is stopped leaves the same shape beside the worktree file it was to replace: the verb removes one whose writer is proved gone on this machine, and lists one it cannot judge without ever removing it.

A failed worktree write may leave partial worktree effects, but the worktree never becomes repository authority. A lock removed from a guard's destructor is removed best-effort, because a destructor cannot return an error.

## Ref Pointer and Ref Log Recovery

Ref publication uses a signed `RefState` object, a signed inline `RefUpdate` log record, and a mutable ref pointer entry in a shared, append-only container. The pointer is useful for fast lookup, and it is not trusted by itself.

The ref store validates branch ref names, holds a ref-specific lock, rechecks the expected current `RefState` id, then durably appends the new pointer entry (the publication commit point) before it appends the committed log record. An append-only entry has no candidate value to stage first, so there is no write-then-promote step: the append either lands durably or it does not.

`verify` classifies pointer and log together. A pointer that leads the log by exactly one expected transition is an interrupted publication, and `verify` fails. If the final log frame is structurally incomplete (a genuine tail, never a complete damaged record), the completion path below may truncate and sync the container's own trailing incomplete suffix before the append. A torn tail that belongs to one ref never enters another ref's filtered record sequence, so it cannot block a different ref's publish or repair. A fully framed record whose checksum is invalid, or that is malformed, is never truncation-safe: `--repair-tails` refuses on it.

Pointer and log that agree, with the matching active WAL and metadata still retained, are incomplete cleanup, not a healthy state. `verify` returns non-zero and unrelated mutation stays blocked until the completion path below revalidates the transition, appends nothing new, and removes the active state.

### `prikk ref complete <ref>`

This is the general completion verb; `seal`'s retry is one instance of the same mechanism. Every condition is evaluated before any write, in this order, and any one failing refuses and writes nothing:

1. The leading `RefState` verifies under the current trust policy, signed by an adopted maintainer key: **any** adopted key, not only the one that started the publication.
2. It chains: its ref name, its previous state equal to the log's own tip, the next sequence.
3. Its target exists, with the kind the ref requires.
4. For a publication that consumed the active WAL (`seal`, `sync seal`), the retained WAL evidence still matches.
5. There is no complete damage anywhere in the ref log or the pointer index.

**The write** is one signed ref-log record, by the completing key, through the write path that ordinary publication's completion uses. `--plan-only` prints the same plan a real run prints before it writes, from the same computation. The plan, its fields and the refusals are in [Commands: Branches and tags](./commands/branches.md#what-ref-does).

**What `ref complete` does with an incomplete end.** Whatever follows the last sound record is cut, whatever its length and bytes (a prefix of the record, zeros, another ref's leftover), after it was saved in the recovery log; the plan says how many bytes (`partial tail to remove`). Only an end whose frames are damaged **inside** the log stays, and `ref complete` refuses it ([the damaged record](../guide/troubleshooting.md#error-integrity-error-the-ref-log-has-a-damaged-record-at-byte-offset-n-detail-this-is-not-an-incomplete-publication-and-no-seal-retry-resolves-it-and-no-repair-removes-a-damaged-record-from-the-middle-of-the-log-)). `ref complete` and `--repair-tails` are not the same repair, and `verify` names the one that works where it stands.

### `prikk doctor --rebuild-pointer-index`

This is the way out when the *pointer index*, not the ref log, is damaged or untrustworthy: a complete damaged pointer-index record, or a stale pointer that reads behind the log (commonly because the damaged record is the ref's own newest, so the reader falls back to an older sound entry). A damaged record that is no ref's newest is damage too: the index is not sound, and the rebuild leaves the record out. It re-derives every ref's state from the ref log directly, structurally and **never trust-filtered**: no signature is checked again for a record already durable in the log. Only a *current* lead re-enters trust, by the `ref complete` rules above.

**It refuses, writing nothing,** if the ref log itself has damage or a tail (the source must be sound first), if the pointer index's own container or its generation log has a tail (both name `--repair-tails`), or if **any** lead anywhere in the repository is completable: completing it is the correct fix, and a rebuild would otherwise drop an authorized transition.

A lead that fails the `ref complete` rules is **dropped** and named. The exception is a lead that fails only by depth: more than one transition ahead while every `RefState` in it still verifies and chains back to the log. Dropping it would discard every one of those transitions, so it is **refused**, naming the ref and the depth, with the way back (restore the ref log from a copy, then run the rebuild again). A merely stale pointer (behind the log) is **restored**, which is a distinct outcome: nothing authorized is discarded.

`--plan-only` prints, per ref, its state before and after, every dropped lead or restored ref, and every damaged record it would leave out, with the byte offset.

**The write** truncates the pointer index's other slot, writes the rebuilt records, then switches the generation log to it atomically, as `compact` does for the same container; the old slot survives until the next compaction. It writes when some ref's state would change or when the live slot holds a damaged record. Only a sound index that matches the log for every ref makes a real run write neither a new slot nor a new generation record, and print `pointer index already matches the log; nothing written`.

**The way back.** Before it switches away from the live slot, a real run saves a full copy of it, the rebuilt slot's earlier bytes, and the generation log's bytes before and after, to the recovery log under one run. `prikk doctor --recovery-restore <id>` undoes the switch byte for byte, rewriting both slots and appending a generation record that names the old slot live again. A restore refuses, and writes nothing, if anything has changed what it would overwrite, most notably an ordinary write in the rebuilt slot (a new branch, a publication).

## A Write Never Buries a Crash State

**Before an append, the writer confirms under its lock that the file ends at its last sound record. If it does not, it refuses before appending to that file,** and names the file, the byte offset where the sound content ends, how many bytes follow, and the way out. Without this, an append behind a torn tail would turn an accepted crash state into permanent damage.

For the trust-key and trust-policy containers together, the received index and every generation log, this is also a whole-operation guarantee: the command writes nothing at all when it refuses (for the received index, only `bundle import` makes the check). For the pointer index and the author-key container it is narrower: only the guarded file itself is left untouched, and the table below says what else the command may already have written.

**A complete record is never a tail, even when it is last.** A crash can only interrupt a write, so everything a crash leaves is *incomplete*. A complete record was fully written, and a failing checksum on it is corruption after the fact. In files whose last record carries a decision (the trust policy's latest snapshot, a generation log's live slot, the pointer index's newest pointer), removing it would silently re-assert the *previous* decision: a flipped byte in the trust policy's newest snapshot, then a repair, would re-trust a key that snapshot had just removed.

So a complete record whose checksum or envelope fails is damage, even when it is last. `verify` fails and names it; `--repair-tails` and `--repair-pointer-index-tail` refuse and change nothing; readers fail closed on it as on any interior damage, and never resolve to an older, undamaged state.

**The cost, accepted knowingly:** a single corrupted byte in the last complete record of one of these files stops the commands that read that file (for the pointer index's generation log, nearly every command). The way out is [`prikk doctor --rebuild-pointer-index`](#prikk-doctor---rebuild-pointer-index) for the pointer index, or restoring the file from a copy.

**The WAL is deliberately not part of this.** Removing its damaged last record loses a queued commit, which is saved to the recovery log and disclosed: a loss of work in progress, not a rollback of committed trust or ref state. The commit witness tells a crash from later damage there, so an acknowledged record is never removed as a tail.

**The checksum decides whether a record is complete, not its header.** Any one of the header's magic, version and length fields can itself be the corrupted byte. At a tail candidate the checksum is computed with the format's own magic and version (never the stored bytes) over two candidate bodies: the one the stored length claims, and the one that runs to the end of the file. A match either way means the record is complete, whatever its header says. Only corruption of the checksum or the body itself still resolves as a tail when nothing sound follows. The files that use this rule are the ones in [the table of tails](#what-counts-as-a-tail-in-each-file) except the WAL, the object index and the object containers. **What it does not catch:** corruption that spans more than one field of the last record at once (a zeroed sector, say) can still read as a tail.

**A publishing command checks the pointer index before it writes its own content objects.** `seal`, `tag create`, `merge` and `sync seal` run the check at the top, before they write their patch and block objects, so a refusal leaves nothing behind, and again at the compare-and-swap step before the `RefState` write. `branch create` writes no content object before that step. A new author's first commit runs the author-key container's check before any of its writes, and again before the WAL append. The retry after the repair reuses what was already durably written.

**It refuses only when the write would actually append.** An operation that turns out to be a no-op for one of these files (adding a maintainer key already adopted under the same public key, removing one that was never adopted, a commit by an author whose key material is already recorded) appends nothing and is unaffected by a tail on that file.

### The guarded files, and the way out

A refusal over a tail names `prikk doctor --repair-tails`: run it, then the command again. Where a ref's own publication stopped, the refusal names `prikk ref complete <ref>` instead, and `verify` does the same: it names no command that refuses where it stands.

| file | refused before it writes by | what else to know |
|---|---|---|
| the pointer index | `seal`, `tag create`, `sync adopt-tag`, `merge`, `sync seal`, `branch create`, `compact --pointer-index`, and `bundle import --adopt` and `archive import --adopt` (the archive import is cut back) | `--repair-pointer-index-tail` truncates the same tail alone. The refusal precedes every content-object write these commands make, so the retry starts clean. |
| the trust keys and the trust policy, together (format 8 and below) | `trust maintainer add` and `remove`, and the other trust writers | Both containers' tails are decided before either is appended to, so the whole operation writes nothing, whichever container's tail caused the refusal. |
| the trust chain, its witness and its anchor (the chain from format 9, the anchor from format 10) | a trust change | The witness and the anchor are completed behind the chain before it is appended to. A tail in any of the three refuses, and nothing is written. |
| the log of work taken back | `sync accept`, `sync unaccept` and `doctor --unaccept-all` | `sync pending` reads the complete records and notes it; `sync seal` and `archive export` refuse, naming `--repair-tails`; `verify` warns, exit `0`. |
| the author-key container | a commit by an author key id not yet recorded | It refuses at the top of the commit, before anything is written, and again before the WAL append. A commit by a recorded key reaches only the second check. |
| the generation logs of the pointer index, the received index and the trust policy | `compact` of that container | It refuses before its first write (before the retired slot is truncated), and only where it would write: `--plan-only` writes nothing and is unaffected. |
| the received index | `bundle import`, `received remove` and `compact --received-index` | See below. |
| the ref log | `seal`, `branch create`, `tag create` and the other commands that publish a ref, `sync seal`, and `bundle import --adopt` and `archive import --adopt` | See below. |

**The received index.** `bundle import` (never `sync accept`, which does not touch the received namespace) refuses before its first write, before even the bundle's own objects are written, so a refused import writes nothing at all. Its check is a read of the whole index, linear in the file's size. It also refuses over a damaged entry, not only a torn tail, so it never appends behind damage that `verify` has reported. The way out for a tail is `--repair-tails`, then the import again; interior damage gives no truncation advice. `received remove` refuses over a tail in the received index or its generation log, before it writes (`--plan-only` is unaffected).

**`archive import` checks the received index before its first write** (before the import's journal is begun), and with `--adopt` asks the ref log, for each branch it will move, the question a publication asks. A refused import writes nothing. Its later appends to the received index are made under the lock the check was made under, so the whole index is read once for the import, not once for each ref it lands. Any other writer of the received index makes the check itself, in the append.

**The ref log.** A command that writes a record to the ref log asks, before its first write, whether the log ends at its last sound record. If it does not: where this ref's pointer leads the log, the end is that publication's own leftover and is saved and cut; **anywhere else the command refuses**, naming `prikk doctor --repair-tails`, and writes nothing. `bundle import --adopt` and `archive import --adopt` ask this for each branch they will move, before they write the first object, so a refusal leaves the repository as it was; `bundle preview --adopt` says *adoption-refused* with the same sentence. `archive export` refuses a ref log with a damaged record **inside** it (no archive of it can be imported) and names the way: a bundle of each branch, adopted in a new repository.

**A repository that an older prikk left with damage inside the ref log.** Up to 0.72.0 an import or `ref complete` could write behind an incomplete end that was not its own, and leave a damaged record that `--repair-tails` refuses: no history is lost, and [Troubleshooting](../guide/troubleshooting.md#after-a-command-that-writes-a-branch-was-stopped) takes each branch to a new repository. Do not use an archive of such a repository: since 0.73.0 `archive export` refuses it; earlier, it could exit `0` and write an archive that `archive verify` and `archive import` refuse.

**Not covered, on purpose.** A writer rebuilds the object index before it appends, rather than refusing. `verify` and `doctor` print an aggregate tail count per object type (*trailing partial \<type\> container bytes*, 0 for a clean container); that is reporting only, and no repair truncates an object container. An interrupted publication of one ref blocks every other publication until it is finished ([above](#prikk-ref-complete-ref)).

## Doctor Repair Boundary

The switches, with what each repairs and refuses, are in [Commands: Check and repair](./commands/repair.md#the-repairs-doctor-can-make), and the boundary of the `doctor` repairs is in [Integrity](./integrity-recovery.md#doctor-repair-boundary). What the mechanics add:

**`doctor --repair-tails`** truncates every tail in every file that `prikk doctor --repair-tails --plan-only` lists, in one run. It reads every covered file once, before it touches any. If any has interior damage, or any ref's pointer leads its log, it refuses, names every such file, and truncates nothing anywhere. Otherwise each file with a tail is truncated under its own lock, saving the removed bytes to the recovery log first; a file with no tail is reported clean. It reuses `--repair-wal-tail`'s and `--repair-pointer-index-tail`'s own repair for the WAL and the pointer index. It cannot be combined with another repair flag (*--repair-tails cannot be combined with another repair flag -- it already covers the WAL and pointer-index tails; run it alone*, exit `2`).

The locks it takes, the active lock first:

| lock | covers |
|---|---|
| the active lock | the WAL, the trust keys, the author keys and the log of work taken back, none of which has a container lock of its own |
| the pointer-index, received-index and trust-policy container locks, together | the pointer index, the received index and the trust policy, each with its own generation log |
| the trust-policy lock, with the active lock | the trust chain, its witness and its anchor |
| the ref-log container lock | the ref log |

The single-file repairs take their own: `--repair-wal-tail` the active lock, after an under-lock publication guard and a verification that accepted the WAL prefix before the tail; `--repair-pointer-index-tail` the pointer-index lock; `--repair-index` the object-store lock, because it is a writer to the index and touches no container.

**No repair removes a sound record.** The tail repairs truncate only what a true torn tail covers, and a complete record is never a tail. `--repair-index` and `--rebuild-caches` rebuild only caches. `--discard-damaged-commits`, `--restore-queue-target`, `--rebuild-pointer-index`, `--remove-ref-candidates`, `--cancel-import` and `--unaccept-all` act only on what their own plans name, and on anything else each refuses and changes nothing. `doctor` diagnoses ref-publication states and does not sign, promote or reconstruct ref authority. Its only append is to the recovery log, made before a repair removes or rewrites bytes.

**`--repair-wal-tail` is the one repair gated on the whole-repository verification result.** It refuses, writing nothing, while a repository-wide error exists (a divergence of the commit index is not one) or a ref publication is incomplete, and it skips an active session that has an error of its own. Every other repair checks its own preconditions and writes nothing when they fail. No repair trusts keys, repairs signatures or checksum mismatches, rebuilds missing objects, recovers missing key material, or clears unsafe active sessions.

**`doctor --unaccept-all`** is the way out of a log of work taken back that is missing or damaged inside, and it keeps the damaged file in the recovery log. What it does and refuses is in [Integrity](./integrity-recovery.md#doctor-repair-boundary).

## Stale Locks and Manual Repair

A lock left by a process that died is cleared by an operator, with `prikk unlock`; prikk never steals or expires a lock. What `prikk unlock` lists, when it refuses, and what `prikk doctor` says of a held lock are in [Locking](./concurrency-locking.md#stale-locks-and-manual-cleanup).

## What This Page Does Not Claim

There is no crash-matrix campaign and no fuzzing campaign for WAL or ref-log recovery. The evidence is unit and integration tests and a real-kill sweep on Linux: [Crash Tests](../contributing/crash-tests.md#crash-tests) says which test holds which crash point. Nothing here validates particular macOS or Windows filesystems beyond what [Platforms](./platform-support.md) states. No command repairs a complete damaged ref-log record (a copy is the way out), recovers a missing object, or removes stored objects. For backup and restore, see [Backup and Restore](../guide/backup-restore.md).

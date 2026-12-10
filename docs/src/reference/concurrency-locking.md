# Concurrency and Locking

This page is the authoritative current-state reference for Prikk's local concurrency and locking
model. It explains what the current lock files protect, how active-session and ref publication writes
are serialized, how ref compare-and-swap checks fail, and where stale-lock recovery remains manual.

For physical paths and authority boundaries, see [repository layout and authority](./repository-layout.md).
For local persistence and crash-recovery behavior, see
[durability and crash recovery](./durability-recovery.md). For verification and doctor diagnostics,
see [integrity and recovery diagnostics](./integrity-recovery.md). For trust and signing boundaries,
see the [trust and threat model](./trust-threat-model.md) and the
[security and signing setup](../guide/security-setup.md) guide.

## Core Caveats

- Prikk is early implementation software and is not a production Git replacement.
- Current locks are local lock files. They are not distributed locks, remote coordination, hosted-forge
  locks, or filesystem leases.
- There is no global repository lock today.
- Lock conflicts and stale-baseline ref publication conflicts both surface as `LockConflict`, but they
  have different causes and operator responses.
- Stale lock cleanup after a crash is manual today, through `prikk unlock` — not automatic, not a
  doctor repair. `prikk unlock --lock` refuses a holder that appears running unless `--force`; every
  other answer is advisory only. There is no lock expiry or automatic lock stealing. A writer that
  finds a lock held by a process that **appears to be running** waits for it, for at most
  5 seconds by default ([below](#waiting-for-a-holder-that-is-running)); it never waits for any other
  holder.
- The active-session model uses one default active WAL and active ref metadata. It is not a
  multi-active-session model.
- Durability and recovery claims are supported by current unit and integration tests, not by a
  completed crash-matrix or fuzzing campaign.
- Repository *mutation* is exercised by project gates on Linux, macOS, and Windows (DC-87
  Stage 2). Windows' anchoring guarantee is weaker than Linux/macOS in one stated way — see
  [platform support](./platform-support.md) for the exact gap and which of the eight remaining
  durability guarantees (G5 retired in DC-98) are held, weaker, or documented no-ops there.
  Read-only commands are CI-gated on macOS and Windows too — see
  [platform support](./platform-support.md).
- `.prikk/` is not a stable repository format and there is no stable migration policy yet.

## Lock Files and Scope

Prikk currently uses six lock types: the active-session lock, one per-ref lock, and four
container locks (RFC 102 Stage 6 Step 2) — one per compacting container plus the ref log:

```text
active/default/active.lock
refs/locks/<ref-name-storage-key>.lock
refs/containers/pointer-index.lock
refs/containers/log.lock
refs/containers/received-index.lock
trust/policy.lock
```

There is no temporary-candidate mechanism: ref publication writes into a shared, append-only pointer
container directly, and an append-only record has no candidate value to stage before becoming durable.

The lock primitive is the same for every lock kind above. The store creates the lock file with
exclusive file creation. If the file already exists, acquisition fails with `LockConflict`. When
acquisition succeeds, the file body records the current process id, lock kind, and a note that stale
lock stealing is not implemented — see [Stale Locks and Manual Cleanup](#stale-locks-and-manual-cleanup)
below for what that note no longer fully describes. **The lock file's body is synced before acquisition
succeeds (0.59.0), and nothing else is:** neither the directory that holds the lock (the name) nor the
removal at release. A post-create sync failure returns failure and deliberately retains the lock as an
actionable stale-lock state.

Lock release is best-effort file removal when the lock guard is dropped, **with no sync**. If a process exits
normally, that usually removes the lock. If a process dies while holding the lock, the file can remain and later
commands fail closed instead of guessing whether the repository is safe to mutate.

### What a lock is, and what a power loss leaves

**The exclusion between running commands is the exclusive create, in the operating system's own directory,
and it needs no disk.** A lock matters only while its holder runs; after a power loss no holder is alive, so
what the disk kept of a lock cannot let two writers in. Nothing reads a lock left behind as evidence that an
operation was interrupted: every recovery decision is made from the data (torn tails, pointer leads, the
import journal, the markers) and is the same with the lock present or absent. A lock is read for four
things only: to refuse (`LockConflict`), by `prikk unlock`, by `prikk doctor`'s held-lock finding, and by
the in-flight judge, which treats only a holder that *appears to be running* as in flight (a missing lock, a
dead holder and a holder that cannot be judged are all "interrupted").

So the lock file's directory entry and its removal are not made durable, and a power loss can leave exactly
these, each of which a killed process already leaves and each of which ends in a command you can type:

| after a power loss | `prikk unlock` says | the way out |
|---|---|---|
| no lock file (its name did not reach the disk) | no locks held | none needed |
| a lock with its whole body (a lock the holder never removed, or whose removal did not reach the disk) | does not appear to be running: the machine has restarted since the lock was taken | `prikk unlock --lock <path> --yes` |
| a lock with an empty or short body (the body did not reach the disk) | unknown: the lock body is incomplete | `prikk unlock --lock <path> --force`, after confirming no prikk process is running |

The body is synced, so that a lock whose name did reach the disk keeps its whole body in the common case and
`--yes` is the way out. The directory entry's reaching the disk with the file's sync is the behaviour of the
journalling file systems prikk is run on (ext4, XFS, btrfs); nothing depends on it, because the first row is a
state too.

**On a shared drive** (a repository on a network file system, whose locks other machines also hold), the
exclusion relies on the file server's own exclusive create and on its own namespace durability: whether a
created or removed *name* survives the server's crash is the server protocol's commit, not a directory
`fsync` made by a client, and a client's `fsync` of the lock file is what reaches the server's stable
storage. This is reasoned from the protocols, not measured, and it is where the lock was before 0.59.0: a lock
from another machine is read as *unknown*, never as running or as not running from here.

The container locks are acquired by whichever operation is touching that container — the writer
(ref publication, trust add/remove, bundle import, and any object append) or `prikk compact`/`prikk
compact --plan-only` — and held for that operation's whole critical section, never just the final
write. Multi-container
operations (ref publication touches the pointer-index and ref-log locks together; trust add touches
only the policy lock, since the key container is not lockable) acquire their whole set through one
internal helper that sorts it into a single fixed order first, so no call site can express an inverted
acquisition order.

These lock files are local synchronization state. They are not history, trust evidence, publication
evidence, or object identity.

## Active Session Locking

The default active session stores pending Patch envelopes before seal:

```text
active/default/queue.wal
active/default/ref-name
active/default/active.lock
```

The active lock protects writes to this active-session state. Current command paths acquire
`active.lock` before mutating or sealing the default active WAL:

- worktree patch authoring holds the active lock across the active-WAL emptiness/ref-owner guard, patch
  authoring boundary, and final WAL append;
- rollback-draft append acquires the active lock before appending rollback-draft state;
- the active-session append helper acquires the active lock before appending a signed Patch envelope;
- doctor WAL-tail repair acquires the active lock before its final publication guard and holds it
  through verification, truncation, and the post-repair report;
- seal acquires the active lock before replaying the WAL, checking active ref metadata, publishing the
  ref, and draining active state after successful publication;
- `checkout --patch-materialize`, `checkout --patch-materialize-delete` and `checkout --snapshot-materialize`
  hold it from before they read what they will write, the current branch where `--ref` is not given included, until the run ends (0.64.0);
- `mv` holds it from before it looks at its two paths until the move is declared (0.64.0);
- `branch close` takes it before its checks, then the ref's lock (0.64.0);
- `branch switch`, `uncommit` and the commands that write the worktree after publishing take it too.

**Every command that writes the worktree takes this one lock** (0.64.0). A second one waits for it and
then judges the worktree and the refs as the first left them, or is refused. Through 0.63.0 a patch
checkout took no lock and `mv` renamed before it took one: a `commit` running beside a
`--patch-materialize-delete` of another branch recorded that branch's files and deletions as yours.
**What a command decides from the current branch, it reads under this lock** (0.64.0): `commit`, `seal`, `rollback-draft`, `merge`,
`sync seal`, `branch create`, `branch switch` (the branch it is leaving), a writing checkout, and `bundle import` and `archive import`
with `--adopt`. A `branch switch` beside one of them runs before or after it. Through 0.63.0 `commit`, `seal`, `rollback-draft`,
`merge`, `branch switch` and the two imports read it first: see the CHANGELOG.

**`tag create` takes none of this** (measured on 0.64.0 and on this build): it reads no current branch (`--target`
is required), writes no worktree, and takes the ref's lock, not the active lock. So it neither waits for a `branch switch` nor refuses beside one:
measured with a switch held inside its lock, `tag create` ended at once with exit 0 where `commit` beside the same switch refused on the active lock.

**After it has published, `tag create` and `sync adopt-tag` try the active lock once, to keep their history judgement** (0.66.0): they take it **only if it is free, without waiting**, so the next writer need not judge the history again. If it is taken, by anything, they keep nothing, wait for nothing and print nothing: the tag is made and the command ends at once with exit 0, and the cost is one judgement later. They hold it for a few milliseconds, measured on the release build, 15 runs each: about 4 ms in a repository of three blocks, and 6 to 8 ms (at most 20 ms) at 10,000 blocks. A writer that meets the lock in that moment is in the ordinary case of a lock whose holder is running: it waits (5 s by default) and goes on, or, with `PRIKK_LOCK_WAIT_SECONDS=0`, is refused on the active lock.

**`branch reopen` takes none of it either** (0.65.0): it reads no current branch, writes no worktree, queues nothing, and takes only the ref's lock. Measured on 0.65.0 with a `branch switch` held inside its lock (a delay on each of its worktree writes, with the switch still running when the other commands ended): `commit` beside it refused on the active lock, and `branch reopen` and `tag create` each ended at once with exit 0.

`init` and `setup` take it too, where they find no worktree record and the repository holds nothing (no published ref, nothing queued):
under it they look again, and write one only if it is still missing (0.64.0). Where the record is there, or the repository holds
something, they take no lock and write no record. A run killed while it held the lock leaves it, and `init` and `setup` then name
`prikk unlock`.

The active WAL is paired with active ref metadata. A non-empty active WAL must have valid metadata
identifying the local branch ref that owns those pending records. Missing, malformed, or mismatched
metadata fails closed; seal does not guess the publication target.

Current worktree authoring queues commits on the default active WAL. Each `commit` appends one Patch and
its witness under the active lock, and a second `commit` before `seal` queues behind the first for the
same ref, up to the `PRIKK_ACTIVE_PATCH_LIMIT` bound. A commit for a different ref is refused while the
queue is non-empty (`crates/prikk-store/src/commit_boundary/active.rs:118-131`, `:301-314`).

## Ref Publication Locking and CAS

Ref publication uses a ref-specific lock and repeated expected-current checks. These are related but
distinct mechanisms:

- the per-ref lock serializes Prikk publications and signer-backed completion for the same ref;
- the expected-current checks reject stale-baseline publication when the caller's expected previous
  RefState no longer matches the current pointer.

A lock conflict such as `active lock already exists` or `ref lock already exists` means another process
may still be holding a local lock, or a stale lock file may remain after a crash. A conflict such as
`ref CAS mismatch` means the ref's current pointer did not match the publication's expected previous
RefState. That is not fixed by deleting a lock file; the caller must re-read the current ref state and
rebuild or retry the publication from the new baseline.

Current ref publication is scoped to one ref:

1. Validate the publication inputs.
2. Acquire `refs/locks/<ref-name-storage-key>.lock`.
3. Persist the signed RefState object into its container.
4. Validate pointer/log state, including the empty state required for unborn-ref creation.
5. Check the current ref pointer against `expected_previous_ref_state_id`.
6. Append and required-sync the new pointer entry to the shared pointer-index container — the
   publication commit point. An append-only record has no candidate value to stage first, so this one
   durable append is both the check-then-write step and the promotion step the pre-container design
   needed two for.
7. Append and required-sync exactly one signed RefUpdate record to the shared log container.
8. Confirm pointer/log agreement before active state is removed.

Those checks prevent silent overwrite when the on-disk ref pointer has moved away from the caller's
expected baseline. They are not a global repository transaction, a distributed consensus protocol, or a
proof that every crash point has been exhaustively tested.

Seal takes `active.lock` first and then enters ref publication, which acquires the ref lock. Current
code does not acquire those locks in the reverse order.

## Interrupted Publication Locking

The pointer-index append is the publication commit point. If interruption leaves the pointer exactly
one transition ahead of the log, the publication is finished by `seal`'s retry or by `prikk ref complete <ref>`
(RFC 165 R4). Both take the active lock and the same ref-specific lock, check the completing key against
the local maintainer trust policy, revalidate the retained WAL, RefState, Block, sequence, and old/new
ids, then append the exact deterministic RefUpdate. `ref complete` does not need the original signer. A
structurally incomplete final log frame may be truncated only by those paths after the complete prefix
verifies. A publishing command (`seal`, `branch create`, `branch close`, `tag create`) also refuses before it
appends when the ref log has an incomplete tail, unless the tail is its own ref's interrupted publication
(`ensure_may_publish`, `crates/prikk-store/src/refs.rs:337-343`); `commit` does not check the ref log, so a
torn tail does not block a commit, but it blocks every publish except the pending retry of the ref that
leads, until it is repaired.

Doctor diagnoses interrupted publication but does not sign, append, promote, or reconstruct a
missing pointer. `--repair-main-ref` is a recognized input for this and performs no repair — it is
always refused, regardless of repository state.

## Container Locking and Compaction

Four of the five container locks concern compaction. The ref-pointer index, the ref log, the
received-ref index, and the trust policy container each have their own lock, held for the whole
critical section by whichever operation is touching that container: an ordinary writer (ref publication, trust add/remove, bundle import) or
`prikk compact`/`prikk compact --plan-only`. This excludes a compaction run and an ordinary write from
interleaving; it is not about protecting the container's *content* the way CAS protects a ref's
baseline, but about protecting *which physical slot* is currently authoritative while it is being
read, written, or switched. For what a container lock actually protects against and how compaction
itself works, see [repository layout — Compaction](./repository-layout.md#compaction).

The fifth, the object-store lock, is not a compaction target and is described in its own section
below; it is a leaf taken and released around a single object append.

Ref publication acquires the ref-pointer-index and ref-log container locks together, in that order, in
addition to (not instead of) the per-ref lock above. Trust add/remove acquires the trust-policy
container lock in addition to `active.lock`. Bundle import acquires only the received-ref-index
container lock — it previously acquired no lock at all for this write, which is what surfaced the
container-locking work in the first place.

## The Object Store Lock

Every object append — a Patch from `commit`, a Block from `seal` or `merge`, a Tag from
`tag create`, a RefState from any ref publication, the objects `bundle import` and `sync accept`
bring in — goes through one function, `append_object_under_lock` (`object_store.rs`), which holds the
`ObjectStore` container lock across the whole append. That span is the point: the container's length
is read, the record is appended, and the index entry recording that offset is appended, all inside
one exclusive region.

**Why the whole span and not just the write.** The container is opened `O_APPEND`, so the kernel
already makes two concurrent appends land intact and in some order — the *bytes* were never the
problem. What raced was `offset`: derived from the container length *before* the append, and written
into the index *after* it. Two writers reading the same length both recorded the same offset, and one
index entry then pointed at the other's record. The container stayed well-formed while the index
became wrong, which is why the symptom was `index entry for <id> resolves to an envelope with
computed id <other>` and a failing `verify`, not a torn file.

This was reachable by anyone running two ordinary commands at once: `commit` held `ActiveLock`, while
`merge`, `tag create` and `sync build` held nothing at all, so nothing serialized them against each
other. Twelve concurrent `prikk tag create` in one repository reproduced it readily.

**The lock is a leaf.** Nothing is acquired while it is held, which is what makes it safe to take
inside a call that `publish_ref` already makes while holding a `RefLock` and the ref container locks.
The nesting is one-directional and no inversion is expressible, so the fixed order above gains one
line rather than a new pairwise rule:

> The object-store lock is never held while acquiring any other lock.

**It is refused, not shared, like every other lock here, and that is a visible change.** Two commands that
both append objects at the same moment no longer both proceed: the second waits for the first if the
first appears to be running ([below](#waiting-for-a-holder-that-is-running)), and otherwise gets
`lock conflict` and does nothing. Before, they both usually succeeded — and sometimes left the index
wrong instead. A refusal you can see and retry replaces a corruption you cannot. (Through 0.58.0 the
second was refused at once, always.)

On Windows a lock file that another writer has just released can be impossible to open for a moment
while its removal finishes, and the system answers that with "access denied" instead of "already
exists". A denied create of a lock file is therefore retried for a short time (about 100 ms at most),
so the outcome is the same as everywhere else: the writer gets the lock, or gets `lock conflict`. A
denial that persists while no lock file is there is a real permission problem and is reported as
itself, naming the file.

**A failed acquisition leaves the lock file behind.** If the lock file's own creation fails partway —
a sync error, a full disk — the file can remain while the acquisition reports failure, and every
later object write meets `lock conflict` until an operator clears it with `prikk unlock`. This is the
same deliberate posture described below for every other lock: prikk does not decide on its own that a
lock is stale. It reaches the object-write path for the first time here, so it is worth knowing that
a transient I/O error during a `commit` can require `prikk unlock` before the next one.

## Directories Held While a Lock Is Held

While a command holds any lock (`ActiveLock`, a `RefLock`, a container lock), the directories its writes pass through under
`.prikk` (`containers`, `containers/blob`, `active/default`, `refs`, …) are opened once, with every component no-follow, and
their parents synced once, at the first write; every later write reuses the open directory (Linux and macOS; a Windows write
retains no directory and has no directory sync). The table lasts from the command's first lock to its last release and is empty
otherwise.

**A held directory can outlive its path.** Another process that renames a held directory away, replaces it with an empty one or with
a symlink, or removes it, would leave the command writing into a directory the repository no longer names. So **before the first
write that makes the command's work visible, the command checks every held directory against its path**, walked again no-follow from
the repository root: the same device and inode, or a refusal. The four places that check are the ones that publish: a ref publication
(`seal`, `sync seal`, `merge`, `branch`/`tag` creation, `bundle import --adopt`, `archive import`), a received pointer (`bundle import`,
`archive import`), the queue append of `commit`, and the claims and tags of `sync accept` (what `sync pending` lists; the
write order is unchanged, patches and blobs, then author key material, then claims and tags last). It is one check per publish, not per object, and it refuses with nothing
published:

```text
error: precondition not met: the directory <path> was moved or replaced while this command ran, so nothing was published; run the command again, and `prikk verify` to see what it left behind
```

What the command had already written into the moved directory goes with that directory: the objects are not in the repository any
more, and the object index still names them, so `prikk verify` reports the damage (for a container renamed, replaced by an empty directory or removed: `index names
container … which does not exist`; for one replaced by a symlink: `stage objects: failed: … Not a directory`) rather than counting
them as unreached. That damage is the move's, not the command's. **The repository root itself is not
compared with its path:** a command keeps writing to the directory it opened even if `.prikk` is renamed, by design. See
[the refusal's entry](../guide/troubleshooting.md#error-precondition-not-met-the-directory-path-was-moved-or-replaced-while-this-command-ran-so-nothing-was-published).

## The Object Index a Command Keeps

While a command holds any lock (the hold above), it also keeps the object index it decoded, so the next snapshot does not read the whole file again (Linux and macOS; on Windows every snapshot reads it whole, because `std` has no file identity there). Each snapshot and each write decision first looks at the index file: the same file (device and inode) at the length the copy decoded costs one `stat` and a re-read of the last record, which must be the record the copy ended with; a longer file is read from where the copy ends; anything else is read whole, as it always was: a different file (`prikk doctor --repair-index` and a writer's own rebuild install the index by rename), a shorter one, a last record that has changed, or a tail that is damaged or ends in a torn record, which takes the path a fresh read always took (a reader scans the containers and writes nothing, a writer repairs the index under its lock before it appends). Another process appending between two of a command's lookups (a `sync build` stores its claims under the object-store lock alone) is therefore seen at the next one. The copy is dropped with the last lock released.

**The ref pointer index is kept the same way** (0.58.0 S5), by the same hold. Its extra step is the live slot: every use resolves the slot from the generation log first (`prikk compact` and `doctor --rebuild-pointer-index` switch slots under the pointer-index lock alone, with no active lock, so they can run between two publications of one command), and a different slot is read whole. `tag create` and `sync adopt-tag` publish under the container locks without the active lock too, so a different ref's publication can land between two of a command's publications; it is read as a tail at the next use. **The ref log is kept too** (0.58.0 S5): it has no second slot, so its file is `log-a`, and a torn or damaged tail is never kept, so every publication-recovery path (`PointerLeading`, `Complete`, a partial-tail repair, `ref complete`) runs on a whole read, as it did. **What is kept of it is a summary per ref, not the decoded records** (0.59.0 P5a2): for each ref its newest record's ids and envelope, how many records it has, whether its chain is sound to the tip (every record names the ref, chains to the one before, carries `update_seq == position + 1` and `created_at == 0`), and whether any record carries `created_at != 0`; those are exactly the facts the publication precondition and the classification of a publication ask of the log, so a use under a hold decodes only what was appended. **It fails closed:** a use that meets any doubt (nothing kept, another file, a changed last record, a damaged or torn tail, a payload that does not decode, a chain that is not sound, a record that names another ref than its header) reads and walks the whole log as it always did, with the refusal text it always had.

**The replay-verified record is kept, and a `sync seal` batch writes it once** (0.58.0 S6). `cache/replay-verified-blocks.v1` is the set of Blocks this repository confirmed by replay; it is a cache, never authoritative, and a Block's entry lets a later derivation anchor on it. A command that holds a lock keeps the set it read (the file is replaced whole by every write, so a new file identity or size is a re-read), and a `sync seal` batch keeps the ids it confirms in memory, where every later claim's derivation sees them, and writes the record **once**, merged with the record as it is then, when the batch ends. Absence is always safe: a kill before that write leaves the record without those ids and a later run replays instead of anchoring; and an id is only ever one this process confirmed or one the file already held. Two processes rewriting the record can lose each other's ids (the same safe direction), never add one.

**What this does not see.** A second writer that truncates the index below the length the copy decoded, regrows it past that length, and puts a record byte for byte equal to the copy's last record at that offset, while the records before it differ. The append protocol does not produce it (offsets are container offsets), and a full checksum of the prefix would read the whole index again.

## A Publication in Flight

A ref publication writes the ref's pointer, then its log record, while holding the ref's lock (and the pointer-index and log container locks). Between the two writes the pointer leads the log, and a reader that takes no lock cannot tell that from a crash. The write-path precondition (`commit`, `seal`, `sync seal`, `merge`, `branch`, `tag create` and the rest), `prikk ref complete`, `verify` and `doctor` therefore ask **the ref's lock**: the lead is read, then the lock's holder is judged with the same judge `prikk unlock` uses, then the lead is read again. A lead that is gone on the second read is no lead (the publication finished in between). A holder that **appears to be running** is a publication in flight: the command refuses before any write with `another command is publishing <ref> (pid N, from its lock); run this command again when it finishes`, and `verify`/`doctor` report information, not a finding. Anything else keeps the interrupted-publication answer, with what the judge said about a lock still on disk. It does not wait (every lock here fails fast), and it takes no lock and writes nothing: one small read of the ref's lock file when a lead is found.

**The order a reader reads in (0.59.0).** A publication makes three stores durable in a fixed order: the `RefState` object, then the ref's pointer, then its log record. A reader that takes no lock therefore reads them **in the reverse order: the ref log, then the pointer index, then the object index.** Each read is then at least as new as the one before it: a log record that the reader saw has its pointer in the pointer read that follows, and a pointer it saw names an object that is in the object index it opens after. A publication that lands in the middle of a read shows as a pointer one step ahead of the log, which is the lead above and is judged the same way; it can no longer show as a log record without a pointer, or as a pointer whose object the reader cannot see. `verify` and `doctor` take this view once at the start of a run, and every stage judges that one moment (a publication that starts after it is not in the run, and the next run sees it whole). The write-path precondition, the commit's baseline, and the refusal that names `prikk ref complete` read in the same order. A log record whose pointer the first pointer read did not see is read again before it is judged, and a lead that was running when the command looked is named as in flight (`another command is publishing <ref> …`), not as interrupted. An object handle a command opened before it read a pointer is a point in time; where the command opens its own handle it now opens it after the pointer, and where a caller opened it first, an id the pointer named is looked up once more in a view taken after the pointer read before it is called missing (a hit costs nothing, and none of this takes a lock). **The queue and the active lock.** A `commit` writes the active session's ref-name metadata, then the WAL record, then the witness; a `seal`'s drain empties the WAL, clears the witness, then removes the metadata. No reading order is right for both, so `verify` and `doctor` read the three together until a read leaves them unchanged, and a queue that still holds a settled publication (a `seal` between its publish and its drain) is asked of the active lock: a holder that appears to be running is a publication in flight (`another command is publishing <ref> (pid N, from its lock); run this command again when it finishes`, and the existing `PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT` finding), anything else is the interrupted-seal answer. A lead is judged by its RefState id: a lead that changes between two reads is a publisher running. Genuine damage, a missing object, a torn tail and an interrupted publication are reported exactly as before.

**A trust change in flight (0.67.0).** A trust change (`trust maintainer add`, `remove`, `retire`, `rotate`) holds the active lock and the trust-policy lock and appends to the chain, then its witness, then its anchor. A command that reads the trust set takes no lock and reads the three in the same order, so one that read the chain before a change and the witness or the anchor after it finds them a record ahead: the shape of a chain file that was cut. **A chain defect is therefore reported only when two reads in a row give the same defect, with at most three reads**; where the reads agree on no defect, the answer is the last read's. A change in flight has arrived by the next read; a chain that is cut is still cut, and is reported in the same words. Nothing is locked and nothing is repaired. Up to 0.66.0, `verify`, `doctor`, `log`, `tag create` and the `trust maintainer` readers could print `PRIKK-TRUST-CHAIN-BROKEN` on a sound repository beside a trust change. `trust maintainer list` derives the set once, so its keys and its chain are of one state.

**What is made permanent by a writer stepping onto an interrupted publication** (the reason the block is repository-wide): not the lead itself — another ref's publication leaves a pure lead completable — but a **torn ref-log tail**: an append for any ref lands behind it and turns it into interior damage that `prikk ref complete` can no longer remove. That half is Rule D's tail check, and it is unchanged.

## Waiting for a Holder That Is Running

*0.59.0.* Every lock is taken by an exclusive create, and a create that found the name taken used to
refuse at once. A **writer** now waits for it, for a bounded time, when — and only when — the process that
took it **appears to be running** (the same judge `prikk unlock` uses; see
[what the three liveness words mean](#what-the-three-liveness-words-mean)). Waiting writes nothing: no
file, no state, nothing for a kill to leave. A waiter that is killed while it waits leaves the locks it
already held, as it always did.

- **What is waited for.** A lock whose holder appears to be running, and a ref publication in flight
  (the pointer ahead of the log, a holder that appears to be running; see
  [A Publication in Flight](#a-publication-in-flight)), which the writers' precondition re-reads until
  the publication ends.
- **What is never waited for.** A holder that does **not** appear to be running (gone, its pid reused,
  the machine restarted), one that **cannot be judged** (another pid namespace, another machine, an
  older prikk's body), a body that stays incomplete, or a lock file that cannot be read, for more than 250 ms (on Windows a lock its holder is releasing keeps its name for a moment and cannot be opened, so a read that fails is looked at again for the same 250 ms as a body being written), a lock this process
  already holds, and any lock the rule below leaves out. Each is refused at once with the same sentence
  as before, naming `prikk unlock`. A holder that was running when the wait began and is gone when it
  ends is refused at that moment, not at the bound.
- **The bound: 5 seconds a stop**, one lock or one in-flight publication at a time, set by the
  environment variable `PRIKK_LOCK_WAIT_SECONDS` (whole seconds, 0 to 300). `0` is the old behaviour,
  refusing at once; **300** (five minutes) is the longest. **A value that is not a whole number of seconds
  from 0 to 300 never makes prikk wait** (`off`, `false`, `0.5`, `-1`, an empty value, `301`): a stop
  that meets a holder that appears to be running refuses at once, with today's sentence and a suffix
  that names the variable and the value, for example `(not waited: PRIKK_LOCK_WAIT_SECONDS must be a
  whole number of seconds from 0 to 300, got "0.5")`. The variable is read only when a wait would begin,
  so a stray value costs a command that meets no holder nothing. There is no flag.
- **What is printed.** Nothing to stdout. After one second of waiting, **one line to stderr**:
  `waiting for the active lock held by pid 1234 (it appears to be running); giving up after 5 s
  (PRIKK_LOCK_WAIT_SECONDS sets this)` (or, for a publication, `waiting for another command to finish
  publishing tags/t1 (pid 1234, from its lock); giving up after 5 s (PRIKK_LOCK_WAIT_SECONDS sets this)`).
  The line names the variable because that is where a user meets the wait. When the wait ends in a refusal the sentence has a suffix:
  `(waited 5 s: pid 1234 still appears to be running)`. **Since 0.63.0 the sentence for a holder that appears to be running says to wait** (`… -- its holder, pid 1234, appears to be running: wait for that process to finish, then run the command again`) **and does not name `prikk unlock`, which refuses such a holder;** a lock whose holder is gone, or was never judged (the wait is off), still says `run \`prikk unlock\` to list held locks, or \`prikk unlock --lock <path>\` to clear one once the process that held it is confirmed gone`, with the lock's own path. Held for all nine lock kinds (the active lock, a ref lock, the five containers' locks). Exit codes, finding ids and stdout do not
  change.
- **Who never waits.** `verify`, `status`, `doctor` (including its repair verbs), `unlock` and `compact`
  refuse at once, as they always did: a command that reports or repairs says what it finds.
- **Why two waiters cannot wait for each other.** The locks have one fixed order: the active lock, then
  the ref lock, then the container locks in `LockableContainer`'s order (pointer index, ref log,
  received index, trust policy), the object store last. **A command waits only for a lock that ranks
  after every lock it already holds**, read from a record of what it holds that `lock.rs` keeps (every
  acquisition and every release goes through it). Every wait then goes up the order, so there is no
  cycle. The rule is needed, not decorative: `archive import` takes its container locks *and then* the
  active lock, the one place the order is inverted, so a `sync seal` (the active lock, wanting the
  object store) and an import (the object store, wanting the active lock) would otherwise wait for each
  other until the bound. With the rule the import's wait for the active lock is refused at once, as
  before, and the `sync seal` gets the object store when the import lets go. A command that holds
  nothing waits for anything.
- **A script that chains commands** against a long-running holder now waits up to 5 seconds before the
  same refusal. Set `PRIKK_LOCK_WAIT_SECONDS=0` for the old behaviour.

## Stale Locks and Manual Cleanup

If a process dies while holding any lock — `active.lock`, a ref lock, or one of the five container
locks — the lock file can remain. Current Prikk does not steal stale locks, expire them, or use doctor
to clear them, and this is deliberate, not merely unimplemented: automatically clearing a lock whose
process turns out to still be running would let two writers hold the same container simultaneously,
the exact race locking exists to prevent.

`prikk doctor` names every held lock too (`PRIKK-DOCTOR-HELD-LOCK`, informational severity — a held
lock does not change `doctor`'s exit code), with the same path, kind, recorded pid and advisory
liveness `prikk unlock`'s own listing reports, and its `lock conflict` error names `prikk unlock`
directly. A crash during `bundle import`, which writes no interrupted-import journal (unlike
`archive import`), is visible to `doctor` this way too. `doctor` does not clear anything: the cleanup
path is `prikk unlock` alone.

`prikk unlock` is the supported recovery path. A bare invocation lists every currently held lock, its
recorded process id and start time, and a best-effort advisory on whether the process that took the
lock is still running. `prikk unlock --lock <path>` clears one specific lock, after printing its
details, and requires typing `yes` at an interactive prompt unless `--yes` is passed for scripting.

**A holder that appears running, and a holder whose liveness is unknown, are refused** (exit 1, a precondition: for
*appears running* it names the pid and the start time, for *unknown* the reason the check gave), whatever `--yes`
or a typed `yes` says; only `--force` clears them, without asking, at the risk of corrupting what that process is
writing. `--yes` and `--force` are two flags with two meanings (they were synonyms before 0.57.0): `--yes`, and a
typed `yes` (one answer given two ways), clear a lock only when its holder *does not appear to be running*;
`--force` clears the lock whatever the holder is. Before 0.58.0, `--yes` also cleared an *unknown* holder; external
review 050 found it clearing the lock of a live, frozen holder in another PID namespace, in a time namespace with an
offset, and where the machine identity differed (a container, a sandbox, a shared drive each produce *unknown*
every time). A lock written by 0.56.0 or earlier is *unknown* too, so it needs `--force`. The tool never decides a lock is stale on
its own; it reports what it can check and lets the operator supply the fact it cannot. The three words are
defined next.

### What the three liveness words mean

This is the one place the words are defined; the `prikk unlock` listing and `prikk doctor` print the
same words, with the reason beside them.

A lock records, beside its pid, who took it: the holder's **start time**, the **machine's identity**, and,
on Linux, the **boot id**, the holder's **PID namespace** and its **time namespace** (what each platform
records is in the table below). The check asks whether *the process that took the lock* is still the one
running, not whether some process has that number. A pid, a start time and a boot id are each only
meaningful on the machine and in the namespaces they were read in, so "does not appear to be running" is
said only of a lock known to come from this machine.

- **appears running** — the pid is alive, **and** its start time equals
  the recorded one, **and** (Linux) the boot id, the PID namespace and the time namespace equal the
  recorded ones. It needs no machine identity: a start time equal to the microsecond cannot coincide across
  machines. This is the only answer `prikk unlock` refuses on; treat the lock as held.
- **does not appear to be running** — of a lock known to come from this machine: the pid is gone, or it
  is alive with a different start time (the number was reused by another process), or the boot id
  differs (this machine restarted since). Not proof the lock is safe to clear: confirm that no prikk
  process is writing the repository first.
- **unknown** — the check cannot be made, and the listing says why: the lock was written by an older
  prikk (0.56.0 and earlier record no start time), its body is incomplete (still being written, or
  damaged: its pid is never read; **a body that is empty or cut short is what a writer leaves when it is killed while creating
  its lock**, and the listing says `unknown: the lock body is incomplete: still being written, or damaged`: `--yes` refuses it, and `--force`
  clears it once you have confirmed that no prikk process is using the repository), it was taken in another PID or time namespace, on another operating
  system, or **on another machine** (a repository on a shared drive holds other machines' locks, and a
  lock whose machine identity differs from this one's is never read as running or as not running from here), a field of the
  record is missing or cannot be read (including a machine identity that cannot be compared), or the
  operating system would not say whether the pid exists.

| Platform | The holder record | What decides "appears running" |
|---|---|---|
| Linux | pid, start time (`/proc/<pid>/stat`, field 22, clock ticks since boot), boot id (`/proc/sys/kernel/random/boot_id`), PID namespace (`/proc/self/ns/pid`), time namespace (`/proc/self/ns/time`, when the kernel has it), machine identity (`/etc/machine-id`, else D-Bus's `/var/lib/dbus/machine-id`) | pid alive and not a zombie whose threads are all gone, start time equal, boot id equal (which already establishes the same machine), PID namespace equal, time namespace equal (absent on both sides counts as equal; on one side only is unknown). A differing boot id is "restarted" only when the machine identity is present and equal on both sides; otherwise unknown |
| macOS | pid, start time (`proc_pidinfo`, microseconds since the epoch), machine identity (`gethostuuid`) | pid alive and not a zombie, start time equal (no machine identity needed); *gone* and *reused* need the identity present and equal, else unknown. No boot time is recorded: it moves when the clock is stepped, and an absolute start time already cannot repeat across a restart |
| Windows | pid, start time (`GetProcessTimes`, the creation `FILETIME`), machine identity (`MachineGuid`, `HKLM\SOFTWARE\Microsoft\Cryptography`) | process exists and has not exited, start time equal (no machine identity needed); *gone* and *reused* need the identity present and equal, else unknown |
| Other | pid only; nothing can be checked | always unknown |

Why those facts: since Linux 5.6, `/proc/<pid>/stat` field 22 is reported with the *reader's* time-namespace
boot-time offset added, so a live holder in another time namespace reads a different start time (measured:
156423 inside a namespace made with `--boottime 1000`, 56423 from outside), and is reported unknown, not
"reused". A thread-group leader whose main thread has exited while other threads run shows state `Z` but is
a live process, so a zombie is gone only when it has no other thread. The machine identity is read once per
process; hostnames are not used, even as a fallback, because they repeat. An image cloned without
regenerating `/etc/machine-id` shares an identity with its original; systemd documents that as a
misconfiguration, and it matters here only for a repository shared between the clones.

A lock file is created before its body is complete, and the body starts with a version line and ends
with an end line, so a listing that catches a lock being written, or cut, reads it as *incomplete*
(unknown), does not read its pid, and so never mistakes a half-written `pid=12` for process 12. A lock taken by 0.56.0 lists as
unknown, "written by an older prikk", until it is cleared or its holder finishes.

The check can still be wrong in a rare direction: a holder that appears running may in fact be hung,
and a process in a PID or time namespace this check cannot see is reported unknown, never absent. A
negative or unknown result is *not* evidence the lock is safe to clear.

Manual cleanup remains an operator decision, now made through a supported command rather than deleting
the file directly. It is only safe after confirming that no Prikk process is still writing the
repository. If the active WAL is non-empty, preserve the repository state and use `verify` / `doctor`
diagnostics before deciding whether clearing any lock is appropriate. Do not clear a lock to work
around a `ref CAS mismatch`; that error means the publication baseline is stale, not that a lock file
is blocking progress.

## Concurrent Operations Supported Today

The current model is conservative:

- one writer can hold the default active-session lock;
- one writer can hold the lock for a specific ref;
- different ref locks are separate files, so current storage code does not serialize all refs through a
  single global lock — but ref publication to *any* ref also acquires the shared ref-pointer-index and
  ref-log container locks, so two publications to different refs still serialize against each other on
  those, even though their per-ref locks differ;
- one writer or one `prikk compact` run can hold each of the four compaction-related container
  locks;
- the object-store lock serializes two commands that both write objects against each other: the
  second waits for the first for a few seconds when the first appears to be running, and is refused
  with `lock conflict` when it does not or the wait runs out; it is never queued behind a holder that
  is not running. A command that writes many objects in
  one call (`commit`, `bundle import`, `sync accept`) holds it once across that whole write, not
  once per object — a concurrent writer meets the refusal for that whole span rather than only in
  the gaps between objects;
- the default active WAL still serializes public command flows that author then seal active state;
- read-only verification, doctor analysis, history inspection, checkout planning, merge evidence,
  merge planning, `bundle verify`, and `bundle preview` do not create these lock files, though they
  still read mutable repository state.

**A lock keeps prikk's own writers apart, and nothing else.** An editor, a build or a shell that changes
the worktree while a checkout or switch runs is not held by it: a file edited between the command's
check of it and its write or delete can be overwritten or removed.

This does not mean Prikk supports multi-user concurrent repository mutation, branch transactions,
remote synchronization, or race-free behavior under arbitrary concurrent filesystem modification.

## Deferred and Not Promised

Still deferred: multi-active sessions, distributed locking, remote sync, hosted-forge lock semantics,
branch transactions, lock expiry, **automatic** stale-lock recovery, broad active-session recovery,
complete crash-matrix testing, filesystem fault injection, fuzzing for WAL/ref-log recovery, macOS and
Windows filesystem validation, stable repository-format migration, multi-ref backup export, a
rehearsed repository-format-migration restore, and production-readiness claims. Single-ref
backup/restore tooling is no longer deferred — `prikk bundle export`/`verify`/`import`, see
[Backup and Restore](../guide/backup-restore.md). A best-effort, advisory PID check now exists
(`prikk unlock`, see
[Stale Locks and Manual Cleanup](#stale-locks-and-manual-cleanup) above) — what remains deferred is
*automatic* recovery, not the check itself; the tool still requires an explicit operator decision for
every lock it clears.

## Claim-to-Source Anchors

| Claim | Source anchors |
|---|---|
| Active and ref locks use exclusive anchored file creation, required-sync the lock file (not its directory), retain a stale lock on acquisition-sync failure, and attempt best-effort removal on drop, with no sync. | [`lock.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/lock.rs), [DC-37](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-37-REQUIRED-FILESYSTEM-DURABILITY.md) |
| Existing lock files fail closed as `LockConflict`, and current locks have no stale-lock stealing. | [`lock.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/lock.rs), [durability and crash recovery](./durability-recovery.md) |
| Active-session append holds `active.lock` before appending to the active WAL. | [`active.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/commit_boundary/active.rs), [`wal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/wal.rs) |
| Worktree patch authoring holds `active.lock` across the active-WAL guard and final WAL append, enforcing the current seal-before-second-commit behavior. | [`node_authoring.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/commit_boundary/worktree_patch/node_authoring.rs), [DC-15](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-15-ACTIVE-SESSION-INTEGRITY-HARDENING.md) |
| Rollback-draft append acquires `active.lock` before appending rollback-draft state. | [`rollback_draft.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/rollback/draft.rs), [DC-10](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-10-ROLLBACK-DRAFT-SIGNING.md) |
| Seal acquires `active.lock`, validates active ref metadata, publishes through the ref store, then drains active state after successful publication. | [`seal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/seal.rs), [`refs.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs.rs), [durability and crash recovery](./durability-recovery.md) |
| Non-empty active WALs require valid active ref metadata; missing or malformed metadata is an integrity issue. | [`active.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/commit_boundary/active.rs), [`verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/verify.rs), [integrity and recovery diagnostics](./integrity-recovery.md) |
| Ref publication uses a per-ref lock, expected-current checks, signed RefState persistence, a durable pointer-index append as the commit point, then exactly one signed RefUpdate append to the shared log container. | [`refs/publication.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/publication.rs), [`refs/pointer_index.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/pointer_index.rs), [`refs/container.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/container.rs), [DC-38](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-38-REF-PUBLICATION-CRASH-RECOVERY.md) |
| Ref CAS mismatch returns `LockConflict` and is distinct from an existing lock-file conflict. | [`refs.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs.rs), [`lock.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/lock.rs) |
| Unborn ref publication is allowed only when the pointer is absent and the ref log is empty with no trailing partial bytes. | [`refs.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs.rs), [`seal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/seal.rs), [DC-13](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-13-NONDEFAULT-REF-GENESIS.md) |
| Doctor's `--repair-main-ref` input is recognized but always refused and performs no repair; exact interrupted publication completion is done by `seal`'s retry or by `prikk ref complete` under the active and ref locks. | [`seal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/seal.rs), [`doctor.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor.rs), [DC-38](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-38-REF-PUBLICATION-CRASH-RECOVERY.md) |
| Doctor repairs are opt-in and do not clear unsafe active sessions or define stale-lock cleanup. | [`doctor.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor.rs), [integrity and recovery diagnostics](./integrity-recovery.md), [DC-29](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-29-VERIFY-DOCTOR-INTEGRITY-RECOVERY-REFERENCE.md) |
| Four container locks (ref-pointer index, ref log, received-ref index, trust policy) are acquired by writers and `prikk compact` alike, sorted into one fixed order by a single acquisition helper before any lock is taken. | [`lock.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/lock.rs), [`compact.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/compact.rs) |
| `prikk unlock` lists every held lock with an advisory (not authoritative) liveness check of the process that took it (pid and start time; Linux also boot id and PID namespace), and clears one named lock only after explicit confirmation or `--yes`; a holder that appears running is refused unless `--force`. | [`unlock.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/unlock.rs), [`prikk-cli/src/unlock.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/unlock.rs) |
| Repository path and durability claims for *mutation* remain limited by current test evidence and gates exercised on Linux, macOS, and Windows (DC-87 Stage 2); read-only commands are CI-gated cross-platform as of DC-71. | [durability and crash recovery](./durability-recovery.md), [path and worktree safety](./path-safety.md), [platform support](./platform-support.md), [DC-28](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-28-DURABILITY-CRASH-RECOVERY-REFERENCE.md), [DC-32](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-32-PATH-WORKTREE-SAFETY-REFERENCE.md) |

## Provenance

This reference implements DC-33 as a documentation-only extension of the DC-24 current-state
reference series. It adds no code, schema, CLI behavior, lock behavior, commit behavior, seal behavior,
verification behavior, doctor behavior, trust behavior, repository behavior, release semantics, or
repository-format stability guarantee.

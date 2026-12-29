# Concurrency and Locking

What prikk's lock files protect, how active-session and ref publication writes are serialized, how ref compare-and-swap checks fail, and
how a lock left behind is cleared. For physical paths and authority boundaries, see [repository layout and
authority](./repository-layout.md); for persistence and crash recovery, [durability and crash recovery](./durability-recovery.md); for
verification and doctor diagnostics, [integrity and recovery diagnostics](./integrity-recovery.md); for trust and signing, the [trust and
threat model](./trust-threat-model.md) and the [security and signing setup](../guide/security-setup.md) guide.

## Core Caveats

- Prikk is early implementation software and is not a production Git replacement.
- Locks are local lock files. They are not distributed locks, remote coordination, hosted-forge locks, or filesystem leases.
- There is no global repository lock.
- Lock conflicts and stale-baseline ref publication conflicts both print as `lock conflict:` (the second names `ref CAS mismatch`),
  but they have different causes and operator responses.
- A lock left behind after a crash is cleared by an operator, through `prikk unlock`: not automatically, and not by a doctor repair.
  `prikk unlock --lock` refuses a holder that appears to be running, or whose liveness is unknown, unless `--force`. There is no lock
  expiry or automatic lock stealing. A writer that finds a lock held by a process that **appears to be running** waits for it, for at
  most 5 seconds by default ([below](#waiting-for-a-holder-that-is-running)); it never waits for any other holder.
- Commands queue on one default active session (a WAL and its ref metadata); there is no multi-session model.
- Durability and recovery claims are supported by unit and integration tests and a real-kill sweep on Linux, not by a crash-matrix or
  fuzzing campaign ([durability](./durability-recovery.md#which-test-holds-which-crash-point)).
- Repository mutation is exercised by project gates on Linux, macOS and Windows. Windows' anchoring guarantee is weaker than Linux's and
  macOS's in one stated way; [platform support](./platform-support.md) gives the gap, which durability guarantees are held, weaker, or
  no-ops there, and how read-only commands are gated.
- `.prikk/` is not a stable repository format, and there is no stable migration policy.

## Lock Files and Scope

Prikk has seven lock files: the active-session lock, one lock per ref, and five container locks:

```text
active/default/active.lock
refs/locks/<ref-name-storage-key>.lock
refs/containers/pointer-index.lock
refs/containers/log.lock
refs/containers/received-index.lock
trust/policy.lock
containers/objects.lock
```

There is no temporary-candidate mechanism: ref publication writes into a shared, append-only pointer container directly, and an
append-only record has no candidate value to stage before becoming durable.

The lock primitive is the same for every lock above. The store creates the lock file with exclusive file creation. If the file already
exists, acquisition waits or fails with `lock conflict` ([below](#waiting-for-a-holder-that-is-running)). When acquisition succeeds, the
file body records who took it, between a version line and an end line:

```text
prikk-lock-v2
pid=<pid>
kind=active
os=linux
start=<start time>
boot=<boot id>
pidns=pid:[<inode>]
timens=time:[<inode>]
machine=<machine id>
end-of-lock-v2
```

(what each platform records is in the table [below](#what-the-three-liveness-words-mean)). **The lock file's body is synced before
acquisition succeeds, and nothing else is:** neither the directory that holds the lock (the name) nor the removal at release. A
post-create sync failure returns failure and deliberately retains the lock as an actionable stale-lock state.

Lock release is best-effort file removal when the lock guard is dropped, **with no sync**. If a process exits normally, that usually
removes the lock. If a process dies while holding the lock, the file can remain, and later commands fail closed instead of guessing
whether the repository is safe to mutate.

### What a lock is, and what a power loss leaves

**The exclusion between running commands is the exclusive create, in the operating system's own directory, and it needs no disk.** A
lock matters only while its holder runs; after a power loss no holder is alive, so what the disk kept of a lock cannot let two writers in.
Nothing reads a lock left behind as evidence that an operation was interrupted: every recovery decision is made from the data (torn tails,
pointer leads, the import journal, the markers) and is the same with the lock present or absent. A lock is read for four things only: to
refuse (`lock conflict`), by `prikk unlock`, by `prikk doctor`'s held-lock finding, and by the in-flight judge, which treats only a holder
that *appears to be running* as in flight (a missing lock, a dead holder and a holder that cannot be judged are all "interrupted").

So the lock file's directory entry and its removal are not made durable, and a power loss can leave exactly these, each of which a killed
process already leaves and each of which ends in a command you can type:

| after a power loss | `prikk unlock` says | the way out |
|---|---|---|
| no lock file (its name did not reach the disk) | no locks currently held | none needed |
| a lock with its whole body (a lock the holder never removed, or whose removal did not reach the disk) | does not appear to be running: the machine has restarted since the lock was taken | `prikk unlock --lock <path> --yes` |
| a lock with an empty or short body (the body did not reach the disk) | `kind: unknown`, and `unknown: the lock body is incomplete` | `prikk unlock --lock <path> --force`, after confirming no prikk process is running |

The body is synced, so that a lock whose name did reach the disk keeps its whole body in the common case and `--yes` is the way out. The
directory entry's reaching the disk with the file's sync is the behaviour of the journalling file systems prikk is run on (ext4, XFS,
btrfs); nothing depends on it, because the first row is a state too.

**On a shared drive** (a repository on a network file system, whose locks other machines also hold), the exclusion relies on the file
server's own exclusive create and on its own namespace durability: whether a created or removed *name* survives the server's crash is the
server protocol's commit, not a directory `fsync` made by a client, and a client's `fsync` of the lock file is what reaches the server's
stable storage. This is reasoned from the protocols, not measured. A lock from another machine is read as *unknown*, never as running or as
not running from here.

The container locks are acquired by whichever operation is touching that container (an ordinary writer, or `prikk compact` and `prikk
compact --plan-only`) and held for that operation's whole critical section, never just the final write. An operation that needs several
container locks (ref publication takes the pointer-index and ref-log locks together) acquires its whole set through one internal helper
that sorts it into a single fixed order first, so no call site can express an inverted acquisition order.

These lock files are local synchronization state. They are not history, trust evidence, publication evidence, or object identity.

## Active Session Locking

The default active session stores pending Patch envelopes before seal. `queue.wal` holds them, `ref-name` names the ref that owns them,
`witness` is the commit witness (one record, for the newest commit the queue acknowledged), and `declarations` holds the moves declared
with `prikk mv`. `active.lock` is there while the lock is held:

```text
active/default/queue.wal
active/default/ref-name
active/default/witness
active/default/declarations
active/default/active.lock
```

The active lock protects writes to this active-session state:

- worktree patch authoring holds it across the active-WAL emptiness and ref-owner guard, the patch authoring boundary, and the final WAL
  append;
- rollback-draft append acquires it before appending rollback-draft state;
- the active-session append helper acquires it before appending a signed Patch envelope;
- doctor WAL-tail repair acquires it before its final publication guard and holds it through verification, truncation, and the
  post-repair report;
- seal acquires it before replaying the WAL, checking active ref metadata, publishing the ref, and draining active state after a
  successful publication;
- `checkout --patch-materialize`, `checkout --patch-materialize-delete` and `checkout --snapshot-materialize` hold it from before they read
  what they will write, the current branch where `--ref` is not given included, until the run ends;
- `mv` holds it from before it looks at its two paths until the move is declared;
- `branch close` takes it before its checks, then the ref's lock;
- `branch switch`, `uncommit`, `merge`, `sync seal` and the other commands that write the worktree after publishing take it too;
- `sync accept`, `sync unaccept`, `format upgrade`, `bundle import` and `archive import` take it from before their first write to the end
  of the run;
- these `doctor` repairs take it: `--repair-wal-tail`, `--repair-tails`, `--discard-damaged-commits`, `--restore-queue-target`,
  `--remove-ref-candidates`, `--remove-stale-temps`, `--unaccept-all`, and `--rebuild-caches` without `--plan-only`;
- `verify` takes it only to clear the provisional-worktree marker, after a run that replay-verified the worktree;
- a trust change (`trust maintainer add`, `remove`, `retire`, `rotate`, `trust author retire`, `trust apply`, `trust import`) takes it,
  then the trust-policy lock.

**Every command that writes the worktree takes this one lock.** A second one waits for it and then judges the worktree and the refs as the
first left them, or is refused. **What a command decides from the current branch, it reads under this lock:** `commit`, `seal`,
`rollback-draft`, `merge`, `sync seal`, `branch create`, `branch switch` (the branch it is leaving), a writing checkout, and `bundle
import` and `archive import` with `--adopt`. A `branch switch` beside one of them runs before or after it.

**`tag create` takes none of this:** it reads no current branch (`--target` is required), writes no worktree, and takes the ref's lock,
not the active lock. So it neither waits for a `branch switch` nor refuses beside one: measured with a switch held inside its lock, `tag
create` ended at once with exit 0 where `commit` beside the same switch refused on the active lock.

**After it has published, `tag create` and `sync adopt-tag` try the active lock once, to keep their history judgement:** they take it
**only if it is free, without waiting**, so the next writer need not judge the history again. If it is taken, by anything, they keep
nothing, wait for nothing and print nothing: the tag is made and the command ends at once with exit 0, and the cost is one judgement later.
They hold it only for the one write that keeps the judgement (`history_gate.rs`, `published_unlocked`). A writer that meets the lock in that moment is in the ordinary case of a lock whose holder is running: it
waits (5 s by default) and goes on, or, with `PRIKK_LOCK_WAIT_SECONDS=0`, is refused on the active lock.

**`branch reopen` takes none of it either:** it reads no current branch, writes no worktree, queues nothing, and takes only the ref's
lock. Measured with a `branch switch` held inside its lock (a delay on each of its worktree writes, with the switch still running when the
other commands ended): `commit` beside it refused on the active lock, and `branch reopen` and `tag create` each ended at once with exit 0.

`init` and `setup` take it too, where they find no worktree record and the repository holds nothing (no published ref, nothing queued):
under it they look again, and write one only if it is still missing. Where the record is there, or the repository holds something, they
take no lock and write no record. A run killed while it held the lock leaves it, and `init` and `setup` then name `prikk unlock`.

The active WAL is paired with active ref metadata. A non-empty active WAL must have valid metadata identifying the local branch ref that
owns those pending records. Missing, malformed, or mismatched metadata fails closed; seal does not guess the publication target.

Each `commit` appends one Patch and its witness under the active lock, and a second `commit` before `seal` queues behind the first for the
same ref, up to the `PRIKK_ACTIVE_PATCH_LIMIT` bound. A commit for a different ref is refused while the queue is not empty
(`require_active_ref_for_non_empty_wal`, `commit_boundary/active.rs`), naming both ways on:

```text
error: precondition not met: active WAL is owned by heads/main; requested ref heads/other: `prikk uncommit <patch-id>` takes the newest commit back and leaves your files (the next commit onto heads/other then authors them), or `prikk seal --allow-no-audit --ref heads/main` publishes them to heads/main
```

## Ref Publication Locking and CAS

Ref publication uses a ref-specific lock and repeated expected-current checks. These are related but distinct mechanisms:

- the per-ref lock serializes prikk's publications and signer-backed completion for the same ref;
- the expected-current checks reject stale-baseline publication when the caller's expected previous RefState no longer matches the current
  pointer.

A lock conflict such as `active lock already exists` or `ref lock already exists` means another process may still be holding a local lock,
or a lock file may remain after a crash. A conflict such as `ref CAS mismatch` means the ref's current pointer did not match the
publication's expected previous RefState. That is not fixed by deleting a lock file; the caller must re-read the current ref state and
rebuild or retry the publication from the new baseline.

Ref publication is scoped to one ref:

1. Validate the publication inputs.
2. Acquire `refs/locks/<ref-name-storage-key>.lock`.
3. Persist the signed RefState object into its container.
4. Validate pointer/log state, including the empty state required for unborn-ref creation.
5. Check the current ref pointer against `expected_previous_ref_state_id`.
6. Append and required-sync the new pointer entry to the shared pointer-index container: the publication commit point. An append-only
   record has no candidate value to stage first, so this one durable append is both the check-then-write step and the promotion step.
7. Append and required-sync exactly one signed RefUpdate record to the shared log container.
8. Confirm pointer/log agreement before active state is removed.

Those checks prevent silent overwrite when the on-disk ref pointer has moved away from the caller's expected baseline. They are not a
global repository transaction, a distributed consensus protocol, or a proof that every crash point has been tested.

Seal takes `active.lock` first and then enters ref publication, which acquires the ref lock. No code acquires those two locks in the
reverse order.

## Interrupted Publication Locking

The pointer-index append is the publication commit point. If interruption leaves the pointer exactly one transition ahead of the log, the
publication is finished by `seal`'s retry or by `prikk ref complete <ref>`. Both take the active lock and the same ref-specific lock, check
the completing key against the local maintainer trust policy, revalidate the retained WAL, RefState, Block, sequence, and old and new ids,
then append the exact deterministic RefUpdate. `ref complete` does not need the original signer. A structurally incomplete final log frame
may be truncated only by those paths after the complete prefix verifies. A publishing command (`seal`, `merge`, `branch create`,
`branch close`, `branch reopen`, `tag create`, `sync adopt-tag`) also refuses before it appends when the ref log has an incomplete tail,
unless the tail is its own ref's interrupted publication; `commit` does not check the ref log, so a torn tail does not block a commit, but it blocks
every publish except the pending retry of the ref that leads, until it is repaired.

Doctor diagnoses interrupted publication but does not sign, append, promote, or reconstruct a missing pointer. `--repair-main-ref` is a
recognized input that performs no repair: it is always refused, regardless of repository state.

## Container Locking and Compaction

Three of the five container locks concern compaction: the ref-pointer index, the received-ref index, and the trust policy container each
have two slots and a generation log, and their lock is held for the whole critical section by whichever operation touches the container:
an ordinary writer, or `prikk compact` and `prikk compact --plan-only` (which take only the lock of the container they compact). This keeps
a compaction run and an ordinary write from interleaving: it protects *which physical slot* is authoritative while it is read, written, or
switched, not the container's content the way CAS protects a ref's baseline. For how compaction works, see [repository layout:
Compaction](./repository-layout.md#compaction).

The ref log has one slot and is never compacted; its lock is held by ref publication. The object-store lock is described in its own
section below; it ranks last, and is taken around one object append or held across a command's many writes.

Ref publication acquires the ref-pointer-index and ref-log container locks together, in that order, in addition to (not instead of) the
per-ref lock above. A trust change acquires the trust-policy container lock in addition to `active.lock`.

These commands hold container locks for the whole run, and not for one write. `bundle import` holds `active.lock`, the received-ref-index
lock and the object-store lock from before its first write to its last, and with `--adopt` the ref-pointer-index and ref-log locks too.
`archive import` holds the object-store, ref-pointer-index, ref-log and received-ref-index locks, and then takes `active.lock`.
`archive export` holds all five container locks.

## The Object Store Lock

Every object append holds the `ObjectStore` container lock across the whole append. That span is the point: the container's length is
read, the record is appended, and the index entry recording that offset is appended, all inside one exclusive region. The hold has one
of two lengths. A command that appends one object at a time takes the lock for each append and releases it after (a Block from `seal`
or `merge`, a Tag from `tag create`, a RefState from a ref publication). A command that writes many objects in one call (`commit`, for
the file contents it stores, `bundle import`, `archive import`, `sync accept`) takes it once, before its first write, and holds it to
its last.

**Why the whole span and not just the write.** The container is opened `O_APPEND`, so the kernel already makes two concurrent appends land
intact and in some order: the *bytes* are never the problem. What would race is the offset, derived from the container length *before* the
append and written into the index *after* it. Two writers reading the same length would both record the same offset, and one index entry
would then point at the other's record: the container well-formed, the index wrong, `verify` failing with `index entry for <id> resolves to
an envelope with computed id <other>` (`prikk doctor --repair-index` rebuilds it; see [integrity and recovery
diagnostics](./integrity-recovery.md#--repair-index)).

**The lock ranks last, and one append is a leaf.** A single append acquires nothing while it holds the lock, which makes it safe to take
inside a ref publication, which already holds the ref's lock and the ref container locks. The nesting is one-directional and no inversion
is expressible, so the fixed order gains one line rather than a new pairwise rule:

> A single append holds the object-store lock while acquiring no other lock.

The commands that hold the lock across many writes are not leaves. A ref publication inside `bundle import --adopt` or `archive import`
takes the ref's lock while the object-store lock is held, and `archive import` takes `active.lock` after its container locks, the one
place the order is inverted ([why that cannot make two commands wait for each other](#waiting-for-a-holder-that-is-running)).

**It is refused, not shared, like every other lock here.** Two commands that both append objects at the same moment do not both proceed:
the second waits for the first if the first appears to be running ([below](#waiting-for-a-holder-that-is-running)), and otherwise gets
`lock conflict` and does nothing. A refusal you can see and retry, rather than an index left wrong.

On Windows a lock file that another writer has just released can be impossible to open for a moment while its removal finishes, and the
system answers that with "access denied" instead of "already exists". A denied create of a lock file is therefore retried for a short time
(about 100 ms at most), so the outcome is the same as everywhere else: the writer gets the lock, or gets `lock conflict`. A denial that
persists while no lock file is there is a real permission problem and is reported as itself, naming the file.

**A failed acquisition leaves the lock file behind.** If the lock file's own creation fails partway (a sync error, a full disk), the file
can remain while the acquisition reports failure, and every later object write meets `lock conflict` until an operator clears it with
`prikk unlock`: prikk does not decide on its own that a lock is stale. So a transient I/O error during a `commit` can require `prikk unlock`
before the next one.

## Directories Held While a Lock Is Held

While a command holds any lock (`ActiveLock`, a `RefLock`, a container lock), the directories its writes pass through under `.prikk`
(`containers`, `containers/blob`, `active/default`, `refs`, …) are opened once, with every component no-follow, and their parents synced
once, at the first write; every later write reuses the open directory (Linux and macOS; a Windows write retains no directory and has no
directory sync). The table lasts from the command's first lock to its last release and is empty otherwise.

**A held directory can outlive its path.** Another process that renames a held directory away, replaces it with an empty one or with a
symlink, or removes it, would leave the command writing into a directory the repository no longer names. So **before the first write that
makes the command's work visible, the command checks every held directory against its path**, walked again no-follow from the repository
root: the same device and inode, or a refusal. The four places that check are the ones that publish: a ref publication (`seal`, `sync
seal`, `merge`, `branch`/`tag` creation, `bundle import --adopt`, `archive import`), a received pointer (`bundle import`, `archive
import`), the queue append of `commit`, and the claims and tags of `sync accept` (what `sync pending` lists; the write order is patches and
blobs, then author key material, then claims and tags last). It is one check per publish, not per object, and it refuses with nothing
published:

```text
error: precondition not met: the directory <path> was moved or replaced while this command ran, so nothing was published; run the command again, and `prikk verify` to see what it left behind
```

What the command had already written into the moved directory goes with that directory: the objects are not in the repository any more,
and the object index still names them, so `prikk verify` reports the damage (for a container renamed, replaced by an empty directory or
removed: `index names container … which does not exist`; for one replaced by a symlink: `stage objects: failed: … Not a directory`) rather
than counting them as unreached. That damage is the move's, not the command's. **The repository root itself is not compared with its
path:** a command keeps writing to the directory it opened even if `.prikk` is renamed, by design. See [the refusal's
entry](../guide/troubleshooting.md#error-precondition-not-met-the-directory-path-was-moved-or-replaced-while-this-command-ran-so-nothing-was-published).

## The Object Index a Command Keeps

While a command holds any lock (the hold above), it also keeps the object index it decoded, so the next snapshot does not read the whole
file again (Linux and macOS; on Windows every snapshot reads it whole, because `std` has no file identity there). Each snapshot and each
write decision first looks at the index file: the same file (device and inode) at the length the copy decoded costs one `stat` and a
re-read of the last record, which must be the record the copy ended with; a longer file is read from where the copy ends; anything else is
read whole: a different file (`prikk doctor --repair-index` and a writer's own rebuild install the index by rename), a shorter one, a last
record that has changed, or a tail that is damaged or ends in a torn record, which takes the path a fresh read takes (a reader scans the
containers and writes nothing, a writer repairs the index under its lock before it appends). Another process appending between two of a
command's lookups (a `sync build` stores its claims under the object-store lock alone) is therefore seen at the next one. The copy is
dropped with the last lock released.

**An adopting import reads the index once (0.72.0; Linux and macOS).** `bundle import --adopt` and `archive import --adopt` used to ask, before each state's pointer write, *is the previous state closed?* (the backstop that keeps a closed branch closed whatever writer made the successor), and read the previous RefState through a store that decoded the whole object index for that one lookup: a delivery of N states did it N times, of an index that grows with N (0.65.0 to 0.71.0). They now take the copy kept above for the whole delivery. The question is asked as before, of the same RefState, with the same refusal, and nothing is written differently (the mutating system calls of every form, first adoption, advance, a merge, a tag, a retired key, for a receiver with its own key and for one with none, are the same list on 0.71.0 and now). **Measured** (`strace`d bundles of 200, 400 and 800 commits, 0.22, 0.46 and 0.92 MB): bytes read 22.8, 85.6 and 331.4 MB on 0.71.0, 2.5, 4.9 and 9.7 MB now (four times for each doubling, then twice); a bundle of 2,400 commits adopted into a tmpfs repository took 5.0 s on 0.71.0 and 1.2 s now (median of 3), an archive 5.0 s and 1.4 s. **On a disk the time is still long** (2,400 commits: 37.7 s and 33.1 s for a bundle, 49.0 s and 31.8 s for an archive): about three `fsync`s for each state, linear in the delivery and unchanged. **On Windows nothing changes** (`std` has no file identity there: each open decodes the whole index, and a long adoption still reads it once for each state; a ROADMAP row). `commit` and `seal` also read the index again for each command (a `seal` one time less than before); that cost grows with the history and is not changed here.

**The ref pointer index is kept the same way**, by the same hold. Its extra step is the live slot: every use resolves the slot from the
generation log first (`prikk compact` and `doctor --rebuild-pointer-index` switch slots under the pointer-index lock alone, with no active
lock, so they can run between two publications of one command), and a different slot is read whole. `tag create` and `sync adopt-tag`
publish under the container locks without the active lock too, so a different ref's publication can land between two of a command's
publications; it is read as a tail at the next use. **The ref log is kept too:** it has no second slot, so its file is `log-a`, and a torn
or damaged tail is never kept, so every publication-recovery path (`PointerLeading`, `Complete`, a partial-tail repair, `ref complete`)
runs on a whole read. **What is kept of it is a summary per ref, not the decoded records:** for each ref its newest record's ids and
envelope, how many records it has, whether its chain is sound to the tip (every record names the ref, chains to the one before, carries
`update_seq == position + 1` and `created_at == 0`), and whether any record carries `created_at != 0`; those are exactly the facts the
publication precondition and the classification of a publication ask of the log, so a use under a hold decodes only what was appended.
**It fails closed:** a use that meets any doubt (nothing kept, another file, a changed last record, a damaged or torn tail, a payload that
does not decode, a chain that is not sound, a record that names another ref than its header) reads and walks the whole log, with the
refusal text a whole read gives.

**The replay-verified record is kept, and a `sync seal` batch writes it once.** `cache/replay-verified-blocks.v1` is the set of Blocks
this repository confirmed by replay; it is a cache, never authoritative, and a Block's entry lets a later derivation anchor on it. A command
that holds a lock keeps the set it read (the file is replaced whole by every write, so a new file identity or size is a re-read), and a
`sync seal` batch keeps the ids it confirms in memory, where every later claim's derivation sees them, and writes the record **once**,
merged with the record as it is then, when the batch ends. Absence is always safe: a kill before that write leaves the record without those
ids and a later run replays instead of anchoring; and an id is only ever one this process confirmed or one the file already held. Two
processes rewriting the record can lose each other's ids (the same safe direction), never add one.

**What this does not see.** A second writer that truncates the index below the length the copy decoded, regrows it past that length, and
puts a record byte for byte equal to the copy's last record at that offset, while the records before it differ. The append protocol does
not produce it (offsets are container offsets), and a full checksum of the prefix would read the whole index again.

## A Publication in Flight

A ref publication writes the ref's pointer, then its log record, while holding the ref's lock (and the pointer-index and log container
locks). Between the two writes the pointer leads the log, and a reader that takes no lock cannot tell that from a crash. The write-path
precondition (`commit`, `seal`, `sync seal`, `merge`, `branch`, `tag create` and the rest), `prikk ref complete`, `verify` and `doctor`
therefore ask **the ref's lock**: the lead is read, then the lock's holder is judged with the same judge `prikk unlock` uses, then the lead
is read again. A lead that is gone on the second read is no lead (the publication finished in between). A holder that **appears to be
running** is a publication in flight: the command refuses before any write with `another command is publishing <ref> (pid N, from its
lock); run this command again when it finishes`, and `verify` and `doctor` report information, not a finding. Anything else keeps the
interrupted-publication answer, with what the judge said about a lock still on disk. It takes no lock and writes nothing: one small read of
the ref's lock file when a lead is found.

**The order a reader reads in.** A publication makes three stores durable in a fixed order: the `RefState` object, then the ref's pointer,
then its log record. A reader that takes no lock therefore reads them **in the reverse order: the ref log, then the pointer index, then the
object index.** Each read is then at least as new as the one before it: a log record that the reader saw has its pointer in the pointer
read that follows, and a pointer it saw names an object that is in the object index it opens after. A publication that lands in the middle
of a read shows as a pointer one step ahead of the log, which is the lead above and is judged the same way; it cannot show as a log record
without a pointer, or as a pointer whose object the reader cannot see. `verify` and `doctor` take this view once at the start of a run, and
every stage judges that one moment (a publication that starts after it is not in the run, and the next run sees it whole). The write-path
precondition, the commit's baseline, and the refusal that names `prikk ref complete` read in the same order. A log record whose pointer the
first pointer read did not see is read again before it is judged, and a lead that was running when the command looked is named as in
flight, not as interrupted. An object handle a command opened before it read a pointer is a point in time; where the command opens its own
handle it opens it after the pointer, and where a caller opened it first, an id the pointer named is looked up once more in a view taken
after the pointer read before it is called missing (a hit costs nothing, and none of this takes a lock).

**The queue and the active lock.** A `commit` writes the active session's ref-name metadata, then the WAL record, then the witness; a
`seal`'s drain empties the WAL, clears the witness, then removes the metadata. No reading order is right for both, so `verify` and `doctor`
read the three together until a read leaves them unchanged, and a queue that still holds a settled publication (a `seal` between its
publish and its drain) is asked of the active lock: a holder that appears to be running is a publication in flight (the same sentence, and
the `PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT` finding), anything else is the interrupted-seal answer. A lead is judged by its RefState id: a
lead that changes between two reads is a publisher running. Genuine damage, a missing object, a torn tail and an interrupted publication
are reported as they always are.

**A trust change in flight.** A trust change (`trust maintainer add`, `remove`, `retire`, `rotate`) holds the active lock and the
trust-policy lock and appends to the chain, then its witness, then its anchor. A command that reads the trust set takes no lock and reads
the three in the same order, so one that read the chain before a change and the witness or the anchor after it finds them a record ahead:
the shape of a chain file that was cut. **A chain defect is therefore reported only when two reads in a row give the same defect, with at
most three reads**; where the reads agree on no defect, the answer is the last read's. A change in flight has arrived by the next read; a
chain that is cut is still cut, and is reported in the same words. Nothing is locked and nothing is repaired. `trust maintainer list`
derives the set once, so its keys and its chain are of one state.

**What is made permanent by a writer stepping onto an interrupted publication** (the reason the block is repository-wide): not the lead
itself (another ref's publication leaves a pure lead completable) but a **torn ref-log tail**: an append for any ref lands behind it and
turns it into interior damage that `prikk ref complete` can no longer remove. That half is the tail check in [a write never buries a crash
state](durability-recovery.md#a-write-never-buries-a-crash-state-rfc-163).

## Waiting for a Holder That Is Running

Every lock is taken by an exclusive create. A **writer** that finds the name taken waits for it, for a bounded time, when (and only when)
the process that took it **appears to be running** (the judge `prikk unlock` uses; see [what the three liveness words
mean](#what-the-three-liveness-words-mean)). Waiting writes nothing: no file, no state, nothing for a kill to leave. A waiter that is killed
while it waits leaves the locks it already held.

- **What is waited for.** A lock whose holder appears to be running, and a ref publication in flight (the pointer ahead of the log, a
  holder that appears to be running; see [A Publication in Flight](#a-publication-in-flight)), which the writers' precondition re-reads
  until the publication ends.
- **What is never waited for.** A holder that does **not** appear to be running (gone, its pid reused, the machine restarted), one that
  **cannot be judged** (another pid namespace, another machine, an older prikk's body), a body that stays incomplete or a lock file that
  cannot be read for more than 250 ms (on Windows a lock its holder is releasing keeps its name for a moment and cannot be opened, so a
  read that fails is looked at again for the same 250 ms as a body being written), a lock this process already holds, and any lock the
  rule below leaves out. Each is refused at once, naming `prikk unlock`. A holder that was running when the wait began and is gone when it
  ends is refused at that moment, not at the bound.
- **The bound: 5 seconds a stop**, one lock or one in-flight publication at a time, set by the environment variable
  `PRIKK_LOCK_WAIT_SECONDS` (whole seconds, 0 to 300). `0` refuses at once; **300** (five minutes) is the longest. **A value that is not a
  whole number of seconds from 0 to 300 never makes prikk wait** (`off`, `false`, `0.5`, `-1`, an empty value, `301`): a stop that meets
  a holder that appears to be running refuses at once, with a suffix that names the variable and the value, for example `(not waited:
  PRIKK_LOCK_WAIT_SECONDS must be a whole number of seconds from 0 to 300, got "0.5")`. The variable is read only when a wait would begin,
  so a stray value costs a command that meets no holder nothing. There is no flag.
- **What is printed.** Nothing to stdout. After one second of waiting, **one line to stderr**: `waiting for the active lock held by pid
  1234 (it appears to be running); giving up after 5 s (PRIKK_LOCK_WAIT_SECONDS sets this)` (or, for a publication, `waiting for another
  command to finish publishing tags/t1 (pid 1234, from its lock); giving up after 5 s (PRIKK_LOCK_WAIT_SECONDS sets this)`). When the wait
  ends in a refusal, the sentence for a holder that appears to be running says to wait, and does not name `prikk unlock`, which refuses
  such a holder:

  ```text
  error: lock conflict: active lock already exists: <path> -- its holder, pid 1234, appears to be running: wait for that process to finish, then run the command again (waited 5 s: pid 1234 still appears to be running)
  ```

  A lock whose holder is gone, or was never judged (the wait is off), says ``run `prikk unlock` to list held locks, or `prikk unlock
  --lock <path>` to clear one once the process that held it is confirmed gone``, with the lock's own path. The same holds for every lock
  kind; exit codes, finding ids and stdout are the same whether or not a command waited.
- **Who never waits.** `verify`, `status`, `worktree-status`, `doctor` (including its repair verbs), `unlock` and `compact` refuse at once: a command that
  reports or repairs says what it finds.
- **Why two waiters cannot wait for each other.** The locks have one fixed order: the active lock, then the ref lock, then the container
  locks in `LockableContainer`'s order (pointer index, ref log, received index, trust policy), the object store last. **A command waits
  only for a lock that ranks after every lock it already holds**, read from a record of what it holds that `lock.rs` keeps (every
  acquisition and every release goes through it). Every wait then goes up the order, so there is no cycle. The rule is needed: `archive
  import` takes its container locks *and then* the active lock, the one place the order is inverted, so a `sync seal` (the active lock,
  wanting the object store) and an import (the object store, wanting the active lock) would otherwise wait for each other until the bound.
  With the rule the import's wait for the active lock is refused at once, and the `sync seal` gets the object store when the import lets
  go. A command that holds nothing waits for anything.
- **A script that chains commands** against a long-running holder waits up to 5 seconds before the refusal. Set
  `PRIKK_LOCK_WAIT_SECONDS=0` to refuse at once.

## Stale Locks and Manual Cleanup

If a process dies while holding any lock (`active.lock`, a ref lock, or one of the five container locks), the lock file can remain. Prikk
does not steal stale locks, expire them, or use doctor to clear them, deliberately: clearing a lock whose process turns out to still be
running would let two writers hold the same container, the race locking exists to prevent.

`prikk doctor` names every held lock (`PRIKK-DOCTOR-HELD-LOCK`, information: a held lock does not change `doctor`'s exit code), with the
same path, kind, recorded pid and liveness `prikk unlock`'s listing reports, and recommends `prikk unlock`. A crash during `bundle import`,
which writes no interrupted-import journal (unlike `archive import`), is visible to `doctor` this way too. `doctor` does not clear
anything: the cleanup path is `prikk unlock` alone.

`prikk unlock` lists every held lock: its path, kind, recorded process id and start time, and the liveness of the process that took it,
followed by a note that the liveness is advisory. `prikk unlock --lock <path>` clears one lock, after printing its details, and asks for a
typed `yes` unless `--yes` is passed for scripting.

**`prikk unlock --pid <pid>` clears every lock one stopped process left** (0.72.0): a killed `bundle import --adopt` leaves five or six, one recorded pid, each with its own long path. The listing prints the exact command when one holder left more than one (*5 of these were left by one process (recorded pid 90024): `prikk unlock --pid 90024` …*). It lists the locks it will clear, asks once (a typed `yes`, or `--yes`), and each lock is read again as it is removed: it is cleared only if it still records the same pid **and** start time and its holder still reads *does not appear to be running*; a lock taken again by a new process since stays, and the command exits `1` and says which. **It is not a wider `--force`.** If any lock of that pid *appears running* or is *unknown*, or the locks record more than one start time (a pid used again), **nothing is cleared** and the refusal names the lock; `--pid` takes `--yes` and nothing else: `--lock`, `--force` and `--format` are refused, with exit 2 (*unlock --pid clears every lock one stopped process left; it takes --yes, and not --lock, --force or --format …*). *Does not appear to be running* is not proof it is safe to clear: confirm it yourself, as for one lock. `prikk unlock --format json` (`unlock-listing-v1`) is unchanged.

**A holder that appears running, and a holder whose liveness is unknown, are refused** (exit 1, a precondition: for *appears running* it
names the pid and the start time, for *unknown* the reason the check gave), whatever `--yes` or a typed `yes` says; only `--force` clears
them, without asking, at the risk of corrupting what that process is writing:

```text
error: precondition not met: the process that took <path> appears running (pid 1234, start time 39243) -- refusing to clear its lock. --yes does not clear a lock whose holder appears running. --force clears it anyway, at the risk of corrupting what that process is writing. …
```

`--yes` and `--force` are two flags with two meanings: `--yes`, and a typed `yes` (one answer given two ways), clear a lock only when its
holder *does not appear to be running*; `--force` clears the lock whatever the holder is. A container, a sandbox and a shared drive each
produce *unknown* every time, which is why `--yes` does not clear it. A lock an older prikk wrote is *unknown* too ([what older releases
left](release-compatibility.md#what-older-releases-left)), so it needs `--force`. The tool never decides a lock is stale on its own; it
reports what it can check and lets the operator supply the fact it cannot. The three words are defined next.

### What the three liveness words mean

This is the one place the words are defined; the `prikk unlock` listing and `prikk doctor` print the same words, with the reason beside
them, and `prikk unlock` links here.

A lock records, beside its pid, who took it: the holder's **start time**, the **machine's identity**, and, on Linux, the **boot id**, the
holder's **PID namespace** and its **time namespace** (what each platform records is in the table below). The check asks whether *the
process that took the lock* is still the one running, not whether some process has that number. A pid, a start time and a boot id are each
only meaningful on the machine and in the namespaces they were read in, so "does not appear to be running" is said only of a lock known to
come from this machine.

- **appears running**: the pid is alive, **and** its start time equals the recorded one, **and** (Linux) the boot id, the PID namespace
  and the time namespace equal the recorded ones. It needs no machine identity: a start time equal to the microsecond cannot coincide
  across machines. Treat the lock as held.
- **does not appear to be running**: of a lock known to come from this machine, the pid is gone, or it is alive with a different start
  time (the number was reused by another process), or the boot id differs (this machine restarted since). Not proof the lock is safe to
  clear: confirm that no prikk process is writing the repository first. This is the only answer `--yes` clears.
- **unknown**: the check cannot be made, and the listing says why: the lock was written by an older prikk that records no start time; its
  body is incomplete (still being written, or damaged: its pid is never read; **a body that is empty or cut short is what a writer leaves
  when it is killed while creating its lock**, and the listing prints `kind: unknown`, `recorded pid: (not read: the lock body is incomplete)` and `liveness: unknown: the lock body is
  incomplete: still being written, or damaged; not proof it is safe to clear`: `--yes` refuses it, and `--force` clears it once you have confirmed that no prikk process is using the repository); it was
  taken in another PID or time namespace, on another operating system, or **on another machine** (a repository on a shared drive holds
  other machines' locks, and a lock whose machine identity differs from this one's is never read as running or as not running from here);
  a field of the record is missing or cannot be read (including a machine identity that cannot be compared); or the operating system would
  not say whether the pid exists.

| Platform | The holder record | What decides "appears running" |
|---|---|---|
| Linux | pid, start time (`/proc/<pid>/stat`, field 22, clock ticks since boot), boot id (`/proc/sys/kernel/random/boot_id`), PID namespace (`/proc/self/ns/pid`), time namespace (`/proc/self/ns/time`, when the kernel has it), machine identity (`/etc/machine-id`, else D-Bus's `/var/lib/dbus/machine-id`) | pid alive and not a zombie whose threads are all gone, start time equal, boot id equal (which already establishes the same machine), PID namespace equal, time namespace equal (absent on both sides counts as equal; on one side only is unknown). A differing boot id is "restarted" only when the machine identity is present and equal on both sides; otherwise unknown |
| macOS | pid, start time (`proc_pidinfo`, microseconds since the epoch), machine identity (`gethostuuid`) | pid alive and not a zombie, start time equal (no machine identity needed); *gone* and *reused* need the identity present and equal, else unknown. No boot time is recorded: it moves when the clock is stepped, and an absolute start time already cannot repeat across a restart |
| Windows | pid, start time (`GetProcessTimes`, the creation `FILETIME`), machine identity (`MachineGuid`, `HKLM\SOFTWARE\Microsoft\Cryptography`) | process exists and has not exited, start time equal (no machine identity needed); *gone* and *reused* need the identity present and equal, else unknown |
| Other | pid only; nothing can be checked | always unknown |

Why those facts: since Linux 5.6, `/proc/<pid>/stat` field 22 is reported with the *reader's* time-namespace boot-time offset added, so a
live holder in another time namespace reads a different start time (measured: 156423 inside a namespace made with `--boottime 1000`, 56423
from outside; the 0.57.0 CHANGELOG entry, in `changelog/0.50-0.59.md`), and is reported unknown, not "reused". A thread-group leader whose main thread has exited while other threads run shows state
`Z` but is a live process, so a zombie is gone only when it has no other thread. The machine identity is read once per process; hostnames
are not used, even as a fallback, because they repeat. An image cloned without regenerating `/etc/machine-id` shares an identity with its
original; systemd documents that as a misconfiguration, and it matters here only for a repository shared between the clones.

A lock file is created before its body is complete, and the body starts with a version line and ends with an end line, so a listing that
catches a lock being written, or cut, reads it as *incomplete* (unknown), does not read its pid, and so never mistakes a half-written
`pid=12` for process 12.

The check can still be wrong in a rare direction: a holder that appears running may in fact be hung, and a process in a PID or time
namespace this check cannot see is reported unknown, never absent. A negative or unknown result is *not* evidence the lock is safe to clear.

Clearing a lock is an operator decision, made through `prikk unlock` rather than by deleting the file. It is only safe after confirming
that no prikk process is still writing the repository. If the active WAL is non-empty, preserve the repository state and use `verify` and
`doctor` before deciding whether clearing any lock is appropriate. Do not clear a lock to work around a `ref CAS mismatch`; that error means
the publication baseline is stale, not that a lock file is blocking progress.

## Concurrent Operations

The model is conservative:

- one writer can hold the default active-session lock;
- one writer can hold the lock for a specific ref;
- different ref locks are separate files, so refs are not serialized through one global lock; but ref publication to *any* ref also
  acquires the shared ref-pointer-index and ref-log container locks, so two publications to different refs still serialize on those;
- one writer or one `prikk compact` run can hold each compacting container's lock;
- the object-store lock serializes two commands that both write objects: the second waits for the first for a few seconds when the first
  appears to be running, and is refused with `lock conflict` when it does not or the wait runs out; it is never queued behind a holder
  that is not running. A command that appends one object holds it for that append. A command that writes many objects in one call
  (`commit`, `bundle import`, `archive import`, `sync accept`) holds it once across that whole write, not once per object, so a
  concurrent writer meets the refusal for that whole span;
- the default active WAL serializes the command flows that author and then seal active state;
- read-only verification, doctor analysis, history inspection, checkout planning, merge evidence, merge planning, `bundle verify` and
  `bundle preview` create none of these lock files, though they read mutable repository state.

**A lock keeps prikk's own writers apart, and nothing else.** An editor, a build or a shell that changes the worktree while a checkout or
switch runs is not held by it: a file edited between the command's check of it and its write or delete can be overwritten or removed.

## What Prikk Does Not Do

Prikk has no multi-session active state, distributed locking, hosted-forge lock semantics, branch transactions, lock expiry, or automatic
stale-lock recovery: every lock it clears is cleared by an explicit operator decision, through `prikk unlock`. It does not support
multi-user concurrent repository mutation, or race-free behaviour under arbitrary concurrent filesystem modification. What is and is not
tested is in [durability and crash recovery](./durability-recovery.md#which-test-holds-which-crash-point); backup and restore are in
[Backup and Restore](../guide/backup-restore.md).

## Claim-to-Source Anchors

| Claim | Source anchors |
|---|---|
| Active and ref locks use exclusive anchored file creation, required-sync the lock file (not its directory), retain a stale lock on acquisition-sync failure, and attempt best-effort removal on drop, with no sync. | [`lock.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/lock.rs), [DC-37](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-37-REQUIRED-FILESYSTEM-DURABILITY.md) |
| Existing lock files fail closed as `lock conflict`, and locks have no stale-lock stealing. | [`lock.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/lock.rs), [durability and crash recovery](./durability-recovery.md) |
| Active-session append holds `active.lock` before appending to the active WAL. | [`active.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/commit_boundary/active.rs), [`wal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/wal.rs) |
| Worktree patch authoring holds `active.lock` across the active-WAL guard and final WAL append; a commit for another ref than the queue's owner is refused. | [`node_authoring.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/commit_boundary/worktree_patch/node_authoring.rs), [DC-15](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-15-ACTIVE-SESSION-INTEGRITY-HARDENING.md) |
| Rollback-draft append acquires `active.lock` before appending rollback-draft state. | [`rollback/draft.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/rollback/draft.rs), [DC-10](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-10-ROLLBACK-DRAFT-SIGNING.md) |
| Seal acquires `active.lock`, validates active ref metadata, publishes through the ref store, then drains active state after successful publication. | [`seal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/seal.rs), [`refs.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs.rs), [durability and crash recovery](./durability-recovery.md) |
| Non-empty active WALs require valid active ref metadata; missing or malformed metadata is an integrity issue. | [`active.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/commit_boundary/active.rs), [`verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/verify.rs), [integrity and recovery diagnostics](./integrity-recovery.md) |
| Ref publication uses a per-ref lock, expected-current checks, signed RefState persistence, a durable pointer-index append as the commit point, then exactly one signed RefUpdate append to the shared log container. | [`refs/publication.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/publication.rs), [`refs/pointer_index.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/pointer_index.rs), [`refs/container.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/container.rs), [DC-38](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-38-REF-PUBLICATION-CRASH-RECOVERY.md) |
| A ref CAS mismatch prints as `lock conflict` and is distinct from an existing lock-file conflict. | [`refs.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs.rs), [`lock.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/lock.rs) |
| Unborn ref publication is allowed only when the pointer is absent and the ref log is empty with no trailing partial bytes. | [`refs.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs.rs), [`seal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/seal.rs), [DC-13](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-13-NONDEFAULT-REF-GENESIS.md) |
| Doctor's `--repair-main-ref` input is recognized but always refused and performs no repair; exact interrupted publication completion is done by `seal`'s retry or by `prikk ref complete` under the active and ref locks. | [`seal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/seal.rs), [`doctor.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor.rs), [DC-38](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-38-REF-PUBLICATION-CRASH-RECOVERY.md) |
| Doctor repairs are opt-in and do not clear unsafe active sessions or define stale-lock cleanup. | [`doctor.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/doctor.rs), [integrity and recovery diagnostics](./integrity-recovery.md), [DC-29](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-29-VERIFY-DOCTOR-INTEGRITY-RECOVERY-REFERENCE.md) |
| The container locks (ref-pointer index, ref log, received-ref index, trust policy, object store) are acquired by writers and `prikk compact` alike, sorted into one fixed order by a single acquisition helper before any lock is taken. | [`lock.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/lock.rs), [`compact.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/compact.rs) |
| `prikk unlock` lists every held lock with an advisory (not authoritative) liveness check of the process that took it (pid, start time and machine identity; Linux also boot id, PID namespace and time namespace), and clears one named lock only after explicit confirmation or `--yes`; a holder that appears running, or whose liveness is unknown, is refused unless `--force`. | [`unlock.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/unlock.rs), [`prikk-cli/src/unlock.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/unlock.rs) |
| Repository path and durability claims for *mutation* remain limited by current test evidence and gates exercised on Linux, macOS, and Windows (DC-87 Stage 2); read-only commands are CI-gated cross-platform (DC-71). | [durability and crash recovery](./durability-recovery.md), [path and worktree safety](./path-safety.md), [platform support](./platform-support.md), [DC-28](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-28-DURABILITY-CRASH-RECOVERY-REFERENCE.md), [DC-32](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-32-PATH-WORKTREE-SAFETY-REFERENCE.md) |

## Provenance

This reference implements DC-33 as a documentation-only extension of the DC-24 current-state
reference series. It adds no code, schema, CLI behavior, lock behavior, commit behavior, seal behavior,
verification behavior, doctor behavior, trust behavior, repository behavior, release semantics, or
repository-format stability guarantee.

# Locking

What the lock files protect, how writes are serialized, how a lock left behind is cleared, and how a publication that was stopped is told from one that is still running. Locks are local lock files. They are not distributed locks, remote coordination, hosted-forge locks or filesystem leases, and there is no global repository lock. The files are laid out in [Repository Layout](./repository-layout.md); what survives a crash is in [Durability](./durability-recovery.md); the `doctor` findings are in [Integrity](./integrity-recovery.md).

## Lock Files and Scope

The active-session lock, one lock for each ref and the container locks are these files under `.prikk/`:

```text
active/default/active.lock
refs/locks/<ref-name-storage-key>.lock
refs/containers/pointer-index.lock
refs/containers/log.lock
refs/containers/received-index.lock
trust/policy.lock
containers/objects.lock
```

Every lock is taken the same way. The store creates the file with exclusive file creation. If the file exists, acquisition waits or fails with `lock conflict` ([below](#waiting-for-a-holder-that-is-running)). When acquisition succeeds, the file body records who took it, between a version line and an end line:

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

What each platform records is in the table [below](#what-the-three-liveness-words-mean). The `kind` is `active`, `ref` or `container:<name>`, for example `container:object-store`.

**The body is synced before acquisition succeeds, and nothing else is:** not the directory that holds the lock (the name), and not the removal at release. Release is a best-effort removal when the command ends, with no sync. A process that dies while holding a lock leaves the file, and later commands fail closed instead of guessing whether the repository is safe to write.

**A failed acquisition leaves the lock file behind.** If the creation fails partway (a sync error, a full disk), the file can remain while the acquisition reports failure. Every later object write then meets `lock conflict` until `prikk unlock` clears it, because prikk does not decide on its own that a lock is stale. A transient I/O error during a `commit` can therefore require `prikk unlock` before the next one.

### What a lock is, and what a power loss leaves

**The exclusion between running commands is the exclusive create, in the operating system's own directory, and it needs no disk.** A lock matters only while its holder runs. After a power loss no holder is alive, so what the disk kept of a lock cannot let two writers in.

Nothing reads a lock left behind as evidence that an operation was interrupted. Every recovery decision is made from the data (torn tails, pointer leads, the import journal, the markers) and is the same with the lock present or absent. A lock is read to refuse (`lock conflict`), by `prikk unlock`, by the held-lock finding of `prikk doctor`, and by the in-flight judge. The judge treats only a holder that *appears to be running* as in flight: a missing lock, a dead holder and a holder that cannot be judged are all "interrupted".

So the directory entry of a lock and its removal are not made durable. A power loss can leave exactly these states, each of which a killed process already leaves and each of which ends in a command you can type:

| after a power loss | `prikk unlock` says | the way out |
|---|---|---|
| no lock file (its name did not reach the disk) | no locks currently held | none needed |
| a lock with its whole body (a lock the holder never removed, or whose removal did not reach the disk) | does not appear to be running: the machine has restarted since the lock was taken | `prikk unlock --lock <path> --yes` |
| a lock with an empty or short body (the body did not reach the disk) | `kind: unknown`, and `unknown: the lock body is incomplete` | `prikk unlock --lock <path> --force`, after confirming no prikk process is running |

The body is synced so that a lock whose name reached the disk keeps its whole body, and `--yes` is the way out. Nothing depends on the directory entry reaching the disk with the file's sync (it does on ext4, XFS and btrfs), because the first row is a state too.

**On a shared drive** (a repository on a network file system, whose locks other machines also hold) the exclusion relies on the file server's own exclusive create and its own namespace durability. Whether a created or removed name survives the server's crash is the server protocol's commit, not a directory `fsync` made by a client. A client's `fsync` of the lock file is what reaches the server's stable storage. This is reasoned from the protocols, not measured. A lock from another machine is read as *unknown*, never as running or as not running from here.

### The lock order

The order is: the active lock, then the ref's lock, then the container locks (pointer index, ref log, received index, trust policy), and the object-store lock last. A command that needs several container locks takes them sorted into this order, so no call site can take them inverted. `seal` takes `active.lock` and then, in ref publication, the ref's lock: no code takes those two in the reverse order.

`archive import` is the one place the order is inverted: it takes its container locks and then `active.lock`. [Why that cannot make two commands wait for each other](#waiting-for-a-holder-that-is-running).

Lock files are local synchronization state. They are not history, trust evidence, publication evidence or object identity.

## Active Session Locking

The active session holds the commits queued before `seal`, in `active/default/`: `queue.wal` is the queue, `ref-name` names the ref that owns it, `witness` is the commit witness (one record, for the newest commit the queue acknowledged), `declarations` holds the moves declared with `prikk mv`, and `active.lock` is there while the lock is held.

The active lock protects writes to this state. These take it:

- `commit`, across the empty-queue and ref-owner check, the authoring of the patch and the final queue append;
- the append of a rollback draft;
- `seal`, from before it replays the queue and checks the active ref metadata, through the publication of the ref, to the draining of the active state afterwards;
- `checkout --patch-materialize`, `checkout --patch-materialize-delete` and `checkout --snapshot-materialize`, from before they read what they will write (the current branch where `--ref` is not given included) until the run ends;
- `mv`, from before it looks at its two paths until the move is declared;
- `branch close`, before its checks, and then the ref's lock;
- `branch create`, `branch switch`, `uncommit`, `merge`, `sync seal` and the other commands that write the worktree after publishing;
- `sync accept`, `sync unaccept`, `format upgrade`, `bundle import` and `archive import`, from before their first write to the end of the run;
- these `doctor` repairs: `--repair-wal-tail`, `--repair-tails`, `--discard-damaged-commits`, `--restore-queue-target`, `--remove-ref-candidates`, `--remove-stale-temps`, `--unaccept-all`, and `--rebuild-caches` without `--plan-only`;
- `verify`, only to clear the provisional-worktree marker, after a run that replay-verified the worktree;
- a trust change (`trust maintainer add`, `remove`, `retire`, `rotate`, `trust author retire`, `trust apply`, `trust import`), and then the trust-policy lock.

**Every command that writes the worktree takes this one lock.** A second one waits and then judges the worktree and the refs as the first left them, or is refused. What a command decides from the current branch, it reads under this lock: `commit`, `seal`, `rollback-draft`, `merge`, `sync seal`, `branch create`, `branch switch` (the branch it is leaving), a writing `checkout`, `bundle import` and `archive import` with `--adopt`, and `received adopt`. A `branch switch` beside one runs before or after it.

**`tag create` and `branch reopen` take no active lock.** They read no current branch, write no worktree and queue nothing, so they take only the ref's lock. With the active lock held by a running command, `commit` waits or is refused on the active lock, and these two end at once with exit `0`.

**After it has published, `tag create` and `sync adopt-tag` try the active lock once, to keep their history judgement.** They take it only if it is free, without waiting, so the next writer need not judge the history again. If it is taken, by anything, they keep nothing, wait for nothing and print nothing: the tag is made, the command ends with exit `0`, and the cost is one judgement later. They hold the lock only for the one write that keeps the judgement. A writer that meets the lock in that moment is in the ordinary case of a lock whose holder is running: it waits (5 s by default) and goes on, or, with `PRIKK_LOCK_WAIT_SECONDS=0`, is refused on the active lock.

`init` and `setup` take the lock where they find no worktree record and the repository holds nothing (no published ref, nothing queued): under it they look again, and write the record only if it is still missing. Where the record is there, or the repository holds something, they take no lock and write no record. A run killed while it held the lock leaves it, and `init` and `setup` then name `prikk unlock`.

A non-empty queue must have valid metadata that names the local branch that owns its records. Missing, malformed or mismatched metadata fails closed: `seal` does not guess the publication target.

A second `commit` before `seal` queues behind the first for the same ref, up to the `PRIKK_ACTIVE_PATCH_LIMIT` bound. A commit for a different ref is refused while the queue is not empty, and the refusal names both ways on:

```text
error: precondition not met: active WAL is owned by heads/main; requested ref heads/other: `prikk uncommit <patch-id>` takes the newest commit back and leaves your files (the next commit onto heads/other then authors them), or `prikk seal --allow-no-audit --ref heads/main` publishes them to heads/main
```

## Ref Publication Locking and CAS

Two mechanisms are related and distinct:

- the per-ref lock serializes prikk's publications and signer-backed completions for the same ref;
- the expected-current check rejects a publication whose expected previous RefState differs from the current pointer.

A conflict that says `active lock already exists` or `ref lock already exists` means another process may hold a local lock, or a lock file remained after a crash. A conflict that says `ref CAS mismatch` means the ref's pointer did not match the expected previous RefState. Both print as `lock conflict:`. Deleting a lock file does not fix the second: re-read the ref, and rebuild or retry the publication from the new baseline.

Ref publication is scoped to one ref:

1. Validate the publication inputs.
2. Take `refs/locks/<ref-name-storage-key>.lock`.
3. Write the signed RefState object into its container.
4. Validate the pointer and log state, including the empty state an unborn ref needs.
5. Check the current pointer against the expected previous RefState.
6. Append, and sync, the new entry in the shared pointer-index container: the publication commit point. An append-only record has no candidate value to stage, so this one durable append is both the check and the promotion.
7. Append, and sync, exactly one signed RefUpdate record in the shared log container.
8. Confirm that pointer and log agree before the active state is removed.

These checks prevent a silent overwrite when the pointer has moved away from the caller's baseline. They are not a global repository transaction, a distributed consensus protocol, or a proof that every crash point has been tested.

## Interrupted Publication Locking

The pointer-index append is the commit point. If an interruption leaves the pointer exactly one transition ahead of the log, the publication is finished by the retry of `seal` or by `prikk ref complete <ref>`. Both take the active lock and the ref's lock, check the completing key against the local maintainer trust policy, revalidate the retained queue, RefState, block, sequence and old and new ids, and then append the exact deterministic RefUpdate. `ref complete` does not need the original signer.

**The end of the ref log is one end, whoever left it.** Where an incomplete end stands behind the pointer that leads (the leftover of this very publication, of any length and with any bytes), these paths save it in the recovery log, cut it and write the whole record. Where it stands behind no pointer of this ref (another ref's stopped write, zeros, a torn tail), every command that publishes refuses before it writes, naming `prikk doctor --repair-tails`, which removes an incomplete end alone and refuses while a pointer leads the log. `verify` and `doctor` name the command that works where they stand: beside a pointer that leads, `ref complete` (or `seal`), never `--repair-tails`.

A command that publishes a ref (`seal`, `sync seal`, `merge`, `branch create`, `branch close`, `branch reopen`, `tag create`, `sync adopt-tag`, and `bundle import --adopt` and `archive import --adopt` for each branch they move) refuses before it appends when the ref log has an incomplete end and no pointer of that ref leads. `commit` does not read the end of the ref log, so an incomplete end alone does not stop a commit. A pointer that leads the log stops `commit` and every publishing command except the retry that finishes it.

`doctor` diagnoses an interrupted publication. It does not sign, append, promote or reconstruct a missing pointer. `--repair-main-ref` is recognized, performs no repair and is always refused: [The repairs `doctor` can make](commands/repair.md#the-repairs-doctor-can-make).

## Container Locking and Compaction

The pointer-index, received-index and trust-policy containers each have two slots and a generation log. Their locks are held for the whole critical section by whichever operation touches the container: an ordinary writer, or `prikk compact` and `prikk compact --plan-only` (which take only the lock of the container they compact). So a compaction run and an ordinary write never interleave. The lock protects *which physical slot* is authoritative while it is read, written or switched. It does not protect the container's content the way the compare-and-swap protects a ref's baseline. How compaction works: [Repository Layout](./repository-layout.md#compaction).

The ref log has one slot and is never compacted; ref publication holds its lock. The object-store lock ranks last ([below](#the-object-store-lock)).

Ref publication takes the pointer-index and ref-log locks together, in that order, as well as the per-ref lock. A trust change takes the trust-policy lock as well as `active.lock`.

These commands hold container locks for their whole run, not for one write:

- `bundle import` holds `active.lock`, the received-index lock and the object-store lock from before its first write to its last, and with `--adopt` the pointer-index and ref-log locks too;
- `archive import` holds the object-store, pointer-index, ref-log and received-index locks, and then takes `active.lock`;
- `archive export` holds every container lock.

## The Object Store Lock

Every object append holds the object-store lock across the whole append: the container's length is read, the record is appended, and the index entry that records its offset is appended, all in one exclusive region. The hold has one of two lengths:

- A command that appends one object at a time takes the lock for each append (a block from `seal` or `merge`, a tag from `tag create`, a RefState from a ref publication).
- A command that writes many objects in one call (`commit`, for the file contents it stores, `bundle import`, `archive import`, `sync accept`) takes the lock once, before its first write, and holds it to its last.

**Why the whole span and not just the write.** What would race is the offset, which is derived from the container length before the append and written into the index after it. Two writers that read the same length would record the same offset, and one index entry would point at the other's record: the container well-formed, the index wrong, and `verify` failing with `index entry for <id> resolves to an envelope with computed id <other>`. `prikk doctor --repair-index` rebuilds the index ([Integrity](./integrity-recovery.md#--repair-index)).

**A single append takes no other lock while it holds this one,** so it is safe inside a ref publication, which already holds the ref's lock and the ref container locks. The commands that hold the lock across many writes are not leaves: a ref publication inside `bundle import --adopt` or `archive import` takes the ref's lock while the object-store lock is held.

**It is refused, not shared, like every other lock here.** Two commands that append objects at the same moment do not both proceed. The second waits for the first if the first appears to be running ([below](#waiting-for-a-holder-that-is-running)), and otherwise gets `lock conflict` and does nothing: a refusal you can see and retry, not an index left wrong.

On Windows a lock file that another writer has just released can be impossible to open for a moment while its removal finishes, and the system answers "access denied" instead of "already exists". A denied create of a lock file is therefore retried for a short time (about 100 ms at most), so the outcome is the same as everywhere else: the writer gets the lock, or gets `lock conflict`. A denial that persists while no lock file is there is a real permission problem and is reported as itself, naming the file.

## Directories Held While a Lock Is Held

While a command holds any lock, the directories its writes pass through under `.prikk` (`containers`, `containers/blob`, `active/default`, `refs`, …) are opened once, with every component no-follow, and their parents are synced once, at the first write. Every later write reuses the open directory (Linux and macOS; a Windows write keeps no directory and has no directory sync). The table lasts from the command's first lock to its last release and is empty otherwise.

**A held directory can outlive its path.** Another process that renames a held directory away, replaces it with an empty one or with a symlink, or removes it, would leave the command writing into a directory the repository does not name. So **before the first write that makes the command's work visible, the command checks every held directory against its path**, walked again no-follow from the repository root: the same device and inode, or a refusal. One check runs for each publish, not for each object, at these places:

- a ref publication (`seal`, `sync seal`, `merge`, `branch` and `tag` creation, `bundle import --adopt`, `archive import`);
- a received pointer (`bundle import`, `archive import`);
- the queue append of `commit`;
- the claims and tags of `sync accept` (what `sync pending` lists; the write order is patches and blobs, then author key material, then claims and tags last).

The command refuses with nothing published:

```text
error: precondition not met: the directory <path> was moved or replaced while this command ran, so nothing was published; run the command again, and `prikk verify` to see what it left behind
```

What the command had already written into the moved directory goes with that directory: the objects are not in the repository any more, and the object index still names them. `prikk verify` reports that damage, which is the move's and not the command's: `index names container … which does not exist` for a container directory renamed, replaced by an empty directory or removed, and `stage objects: failed: … Not a directory` for one replaced by a symlink. **The repository root itself is not compared with its path:** a command keeps writing to the directory it opened even if `.prikk` is renamed, by design. The way out is in [the entry of the refusal](../guide/troubleshooting.md#error-precondition-not-met-the-directory-path-was-moved-or-replaced-while-this-command-ran-so-nothing-was-published).

## The Object Index a Command Keeps

While a command holds any lock, it keeps the object index it decoded, so the next snapshot does not read the whole file again. This holds on Linux and macOS; on Windows every snapshot reads the index whole, because there is no file identity there, and a long adopting import still reads it once for each state.

Each snapshot and each write decision first looks at the index file:

- the same file (device and inode) at the length the copy decoded costs one `stat` and a re-read of the last record, which must be the record the copy ended with;
- a longer file is read from where the copy ends;
- anything else is read whole: a different file (`prikk doctor --repair-index` and a writer's own rebuild install the index by rename), a shorter one, a last record that has changed, or a tail that is damaged or ends in a torn record. That takes the path a fresh read takes: a reader scans the containers and writes nothing, and a writer repairs the index under its lock before it appends.

Another process appending between two lookups of a command (a `sync build` stores its claims under the object-store lock alone) is therefore seen at the next one. The copy is dropped with the last lock released. `bundle import --adopt` and `archive import --adopt` use the one copy for the whole delivery: before each state's pointer write they ask whether the previous state is closed (the backstop that keeps a closed branch closed, whatever writer made the successor), through it.

**The ref pointer index is kept the same way,** by the same hold. Every use first resolves the live slot from the generation log, because `prikk compact` and `prikk doctor --rebuild-pointer-index` switch slots under the pointer-index lock alone, and a different slot is read whole. `tag create` and `sync adopt-tag` publish under the container locks without the active lock, so another ref's publication can land between two publications of one command; it is read as a tail at the next use.

**The ref log is kept as a summary for each ref, not as decoded records, and it fails closed:** a use that meets any doubt (nothing kept, another file, a changed last record, a damaged or torn tail, a payload that does not decode, a chain that is not sound, a record that names another ref than its header) reads and walks the whole log, with the refusal text a whole read gives. A torn or damaged tail is never kept, so every recovery of a publication runs on a whole read.

**The replay-verified record is kept, and a `sync seal` batch writes it once.** `cache/replay-verified-blocks.v1` is the set of blocks this repository confirmed by replay. It is a cache and never authoritative; a block's entry lets a later derivation anchor on it. A command that holds a lock keeps the set it read, and a `sync seal` batch keeps the ids it confirms in memory and writes the record once, merged with the record as it is then, when the batch ends. Absence is always safe: a kill before that write leaves the record without those ids, and a later run replays instead of anchoring. An id is only ever one this process confirmed or one the file already held. Two processes that rewrite the record can lose each other's ids (the same safe direction), never add one.

**What this does not see:** a second writer that truncates the index below the length the copy decoded, regrows it past that length, and puts a record byte for byte equal to the copy's last record at that offset while the records before it differ. The append protocol does not produce that.

## A Publication in Flight

A ref publication writes the ref's pointer, then its log record, while holding the ref's lock (and the pointer-index and ref-log locks). Between the two writes the pointer leads the log, and a reader that takes no lock cannot tell that from a crash. So the write-path precondition (`commit`, `seal`, `sync seal`, `merge`, `branch`, `tag create` and the rest), `prikk ref complete`, `verify` and `doctor` ask **the ref's lock**. They read the lead, judge the lock's holder with the judge `prikk unlock` uses, and read the lead again. A lead that is gone on the second read is no lead: the publication finished in between.

A holder that **appears to be running** is a publication in flight. The write-path precondition refuses before any write:

```text
error: precondition not met: another command is publishing <ref> (pid <pid>, from its lock); run this command again when it finishes
```

`prikk ref complete` refuses with `<ref> is being published by another command right now (pid <pid>, from its lock); run this command again when it finishes`. `verify` and `doctor` report information, not a finding: `PRIKK-VERIFY-REF-PUBLICATION-IN-FLIGHT`. Anything else keeps the interrupted-publication answer, with what the judge said about a lock still on disk. The check takes no lock and writes nothing: it reads the ref's lock file once when it finds a lead.

**The order a reader reads in.** A publication makes three stores durable in a fixed order: the RefState object, then the ref's pointer, then its log record. A reader that takes no lock therefore reads them in the reverse order: **the ref log, then the pointer index, then the object index.** Each read is then at least as new as the one before it. A log record the reader saw has its pointer in the pointer read that follows, and a pointer it saw names an object that is in the object index it opens after.

A publication that lands in the middle of a read shows as a pointer one step ahead of the log, which is the lead above and is judged the same way. It never shows as a log record without a pointer, or as a pointer whose object the reader cannot see. `verify` and `doctor` take this view once at the start of a run, and every stage judges that one moment: a publication that starts after it is not in the run, and the next run sees it whole.

The write-path precondition, the commit's baseline and the refusal that names `prikk ref complete` read in the same order. A log record whose pointer the first pointer read did not see is read again before it is judged. A lead that was running when the command looked is named as in flight, not as interrupted. An id the pointer named is looked up once more in a view taken after the pointer read before it is called missing.

**The queue and the active lock.** A `commit` writes the ref-name metadata, then the queue record, then the witness. The drain of a `seal` empties the queue, clears the witness, then removes the metadata. No reading order is right for both, so `verify` and `doctor` read the three together until a read leaves them unchanged. A queue that still holds a settled publication (a `seal` between its publish and its drain) is asked of the active lock: a holder that appears to be running is a publication in flight (the same sentence and finding), anything else is the interrupted-seal answer. A lead that changes between two reads is a publisher running. Damage, a missing object, a torn tail and an interrupted publication are reported as they always are.

**A trust change in flight.** A trust change (`trust maintainer add`, `remove`, `retire`, `rotate`) holds the active lock and the trust-policy lock, and appends to the chain, then its witness, then its anchor. A command that reads the trust set takes no lock and reads the three in the same order. One that read the chain before a change and the witness or the anchor after it finds them a record ahead, which is the shape of a chain file that was cut.

**A chain defect is therefore reported only when two reads in a row give the same defect, with at most three reads;** where the reads agree on no defect, the answer is the last read's. A change in flight has arrived by the next read; a chain that is cut is still cut, and is reported in the same words. Nothing is locked and nothing is repaired. `trust maintainer list` derives the set once, so its keys and its chain are of one state.

**Why a writer must not step onto an interrupted publication** (the reason the block is repository-wide): not the lead itself, because another ref's publication leaves a pure lead completable, but a torn ref-log tail. An append for any ref lands behind it and turns it into damage inside the log, which no repair cuts. See [Durability](durability-recovery.md#a-write-never-buries-a-crash-state).

## Waiting for a Holder That Is Running

Every lock is taken by an exclusive create. A **writer** that finds the name taken waits for it, for a bounded time, when (and only when) the process that took it **appears to be running**: the judge `prikk unlock` uses ([what the three liveness words mean](#what-the-three-liveness-words-mean)). Waiting writes nothing: no file, no state, nothing for a kill to leave. A waiter that is killed while it waits leaves the locks it already held.

- **What is waited for.** A lock whose holder appears to be running, and a ref publication in flight (the pointer ahead of the log, a holder that appears to be running: [A Publication in Flight](#a-publication-in-flight)), which the writers' precondition re-reads until the publication ends.
- **What is never waited for.** A holder that does **not** appear to be running (gone, its pid reused, the machine restarted), one that **cannot be judged** (another pid namespace, another machine, the body of an older prikk), a body that stays incomplete or a lock file that cannot be read for more than 250 ms, a lock this process already holds, and any lock the rule below leaves out. Each is refused at once, naming `prikk unlock`. A holder that was running when the wait began and is gone when it ends is refused at that moment, not at the bound. (On Windows a lock its holder is releasing cannot be opened for a moment, and is read again for the same 250 ms.)
- **The bound is 5 seconds a stop,** for one lock or one in-flight publication at a time, so a script that chains commands against a long-running holder waits up to 5 seconds before the refusal. The environment variable `PRIKK_LOCK_WAIT_SECONDS` sets it in whole seconds from 0 to 300: `0` refuses at once, and 300 (five minutes) is the longest. There is no flag. The variable is read only when a wait would begin, so a stray value costs a command that meets no holder nothing.
- **A value that is not a whole number of seconds from 0 to 300 never makes prikk wait** (`off`, `false`, `0.5`, `-1`, an empty value, `301`). A stop that meets a holder that appears to be running refuses at once, with a suffix that names the variable and the value: `(not waited: PRIKK_LOCK_WAIT_SECONDS must be a whole number of seconds from 0 to 300, got "0.5")`.
- **What is printed.** Nothing to stdout. After one second of waiting, one line to stderr: `waiting for the active lock held by pid 1234 (it appears to be running); giving up after 5 s (PRIKK_LOCK_WAIT_SECONDS sets this)`. For a publication it is `waiting for another command to finish publishing tags/t1 (pid 1234, from its lock); giving up after 5 s (PRIKK_LOCK_WAIT_SECONDS sets this)`.
- **The refusal after a wait.** For a holder that appears to be running the sentence says to wait, and does not name `prikk unlock`, which refuses such a holder:

  ```text
  error: lock conflict: active lock already exists: <path> -- its holder, pid 1234, appears to be running: wait for that process to finish, then run the command again (waited 5 s: pid 1234 still appears to be running)
  ```

  A lock whose holder is gone, or was never judged (the wait is off), says ``run `prikk unlock` to list held locks, or `prikk unlock --lock <path>` to clear one once the process that held it is confirmed gone``, with the lock's own path. For a publication the refusal ends `(waited 5 s: the other command is still publishing)`. Exit codes, finding ids and stdout are the same whether or not a command waited.
- **Who never waits.** `verify`, `status`, `worktree-status`, `doctor` (its repair verbs too), `unlock` and `compact` refuse at once: a command that reports or repairs says what it finds.
- **Why two waiters cannot wait for each other.** A command waits only for a lock that ranks after every lock it already holds, by the [lock order](#the-lock-order). It reads that from a record of what it holds, which every acquisition and release goes through. Every wait then goes up the order, so there is no cycle. The rule is needed because `archive import` takes its container locks and then the active lock: a `sync seal` (the active lock, wanting the object store) and an import (the object store, wanting the active lock) would otherwise wait for each other until the bound. With the rule the import's wait for the active lock is refused at once, and the `sync seal` gets the object store when the import lets go. A command that holds nothing waits for anything.

## Stale Locks and Manual Cleanup

If a process dies while holding a lock, the lock file can remain. Prikk does not steal stale locks, expire them, or use `doctor` to clear them, deliberately: clearing a lock whose process turns out to still be running would let two writers hold the same container, the race locking exists to prevent.

`prikk doctor` names every held lock (`PRIKK-DOCTOR-HELD-LOCK`, information: a held lock does not change the exit code of `doctor`), with the same path, kind, recorded pid and liveness that `prikk unlock` lists, and recommends `prikk unlock`. A crash during `bundle import` leaves no import journal, and `doctor` shows its locks this way. `doctor` clears nothing: the way is `prikk unlock` alone.

`prikk unlock` lists every held lock and clears nothing. `prikk unlock --lock <path>` clears one lock after a typed `yes`, or at once with `--yes`. `prikk unlock --pid <pid>` clears every lock one stopped process left (a killed `bundle import --adopt` leaves several). The options, what each refuses and the exit codes are in [What `unlock` does](commands/repair.md#what-unlock-does) and [What `unlock` refuses](commands/repair.md#what-unlock-refuses).

`--yes` clears a lock only when its holder *does not appear to be running*; only `--force` clears a holder that appears running or is unknown, at the risk of corrupting what that process is writing. A container, a sandbox and a shared drive each produce *unknown* every time, which is why `--yes` does not clear it. A lock an older prikk wrote is *unknown* too ([what older releases left](release-compatibility.md#what-older-releases-left)), so it needs `--force`. The tool never decides a lock is stale on its own: it reports what it can check and lets the operator supply the fact it cannot. The three words are defined next.

### What the three liveness words mean

This is the one place the words are defined; the `prikk unlock` listing and `prikk doctor` print the same words, with the reason beside them, and `prikk unlock` links here.

A lock records, beside its pid, who took it: the holder's **start time**, the **machine's identity**, and, on Linux, the **boot id**, the holder's **PID namespace** and its **time namespace** (what each platform records is in the table below). The check asks whether *the process that took the lock* is still the one running, not whether some process has that number. A pid, a start time and a boot id are each only meaningful on the machine and in the namespaces they were read in, so "does not appear to be running" is said only of a lock known to come from this machine.

- **appears running**: the pid is alive, **and** its start time equals the recorded one, **and** (Linux) the boot id, the PID namespace and the time namespace equal the recorded ones. It needs no machine identity: a start time equal to the microsecond cannot coincide across machines. Treat the lock as held.
- **does not appear to be running**: of a lock known to come from this machine, the pid is gone, or it is alive with a different start time (the number was reused by another process), or the boot id differs (this machine restarted since). Not proof the lock is safe to clear: confirm that no prikk process is writing the repository first. This is the only answer `--yes` clears.
- **unknown**: the check cannot be made, and the listing says why:
  - the lock was written by an older prikk that records no start time;
  - its body is incomplete (still being written, or damaged: its pid is never read). **A body that is empty or cut short is what a writer leaves when it is killed while creating its lock.** The listing prints `kind: unknown`, `recorded pid: (not read: the lock body is incomplete)` and `liveness: unknown: the lock body is incomplete: still being written, or damaged; not proof it is safe to clear`. `--yes` refuses it, and `--force` clears it once you have confirmed that no prikk process is using the repository;
  - it was taken in another PID or time namespace, on another operating system, or **on another machine** (a repository on a shared drive holds other machines' locks, and a lock whose machine identity differs from this one's is never read as running or as not running from here);
  - a field of the record is missing or cannot be read (including a machine identity that cannot be compared);
  - the operating system would not say whether the pid exists.

| Platform | The holder record | What decides "appears running" |
|---|---|---|
| Linux | pid, start time (`/proc/<pid>/stat`, field 22, clock ticks since boot), boot id (`/proc/sys/kernel/random/boot_id`), PID namespace (`/proc/self/ns/pid`), time namespace (`/proc/self/ns/time`, when the kernel has it), machine identity (`/etc/machine-id`, else D-Bus's `/var/lib/dbus/machine-id`) | pid alive and not a zombie whose threads are all gone, start time equal, boot id equal (which already establishes the same machine), PID namespace equal, time namespace equal (absent on both sides counts as equal; on one side only is unknown). A differing boot id is "restarted" only when the machine identity is present and equal on both sides; otherwise unknown |
| macOS | pid, start time (`proc_pidinfo`, microseconds since the epoch), machine identity (`gethostuuid`) | pid alive and not a zombie, start time equal (no machine identity needed); *gone* and *reused* need the identity present and equal, else unknown. No boot time is recorded: it moves when the clock is stepped, and an absolute start time already cannot repeat across a restart |
| Windows | pid, start time (`GetProcessTimes`, the creation `FILETIME`), machine identity (`MachineGuid`, `HKLM\SOFTWARE\Microsoft\Cryptography`) | process exists and has not exited, start time equal (no machine identity needed); *gone* and *reused* need the identity present and equal, else unknown |
| Other | pid only; nothing can be checked | always unknown |

Why those facts. From Linux 5.6 on, field 22 of `/proc/<pid>/stat` is reported with the *reader's* time-namespace boot-time offset added, so a live holder in another time namespace reads a different start time. It is reported unknown, not "reused". A thread-group leader whose main thread has exited while other threads run shows state `Z` but is a live process, so a zombie is gone only when it has no other thread. The machine identity is read once per process; hostnames are not used, even as a fallback, because they repeat. An image cloned without regenerating `/etc/machine-id` shares an identity with its original. systemd documents that as a misconfiguration, and it matters here only for a repository shared between the clones.

A lock file is created before its body is complete, and the body starts with a version line and ends with an end line, so a listing that catches a lock being written, or cut, reads it as *incomplete* (unknown), does not read its pid, and so never mistakes a half-written `pid=12` for process 12.

The check can still be wrong in a rare direction: a holder that appears running may in fact be hung, and a process in a PID or time namespace this check cannot see is reported unknown, never absent. A negative or unknown result is *not* evidence the lock is safe to clear.

Clearing a lock is an operator decision, made through `prikk unlock` rather than by deleting the file. It is only safe after confirming that no prikk process is still writing the repository. If the queue is not empty, preserve the repository state and use `verify` and `doctor` before deciding whether clearing any lock is appropriate. Do not clear a lock to work around a `ref CAS mismatch`: that error means the publication baseline is stale, not that a lock file is blocking progress.

## Concurrent Operations

The model is conservative:

- one writer can hold the default active-session lock, and one the lock of a given ref;
- different ref locks are separate files, so refs are not serialized through one global lock; but ref publication to *any* ref also takes the shared pointer-index and ref-log locks, so two publications to different refs still serialize on those;
- one writer or one `prikk compact` run can hold each compacting container's lock;
- the object-store lock serializes two commands that both write objects ([The Object Store Lock](#the-object-store-lock));
- read-only verification, doctor analysis, history inspection, checkout planning, merge evidence, merge planning, `bundle verify` and `bundle preview` create none of these lock files, though they read mutable repository state.

**A lock keeps prikk's own writers apart, and nothing else.** An editor, a build or a shell that changes the worktree while a checkout or switch runs is not held by it: a file edited between the command's check of it and its write or delete can be overwritten or removed.

## What Prikk Does Not Do

Prikk has no multi-session active state (commands queue on one default active session), distributed locking, hosted-forge lock semantics, branch transactions, lock expiry or automatic stale-lock recovery. Every lock it clears is cleared by an explicit operator decision, through `prikk unlock`. It does not support multi-user concurrent repository mutation, or race-free behaviour under arbitrary concurrent filesystem modification. What is and is not tested is in [Crash Tests](../contributing/crash-tests.md#crash-tests); backup and restore are in [Backup and Restore](../guide/backup-restore.md).

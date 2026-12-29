# Repository Layout

Everything prikk keeps for a repository is in `.prikk/`, in prikk's own format, which Git cannot read. This page lists the files, what each holds, and which of them are authority. What the objects mean is in the [Data Model](./data-model.md); what survives a crash is in [Durability](./durability-recovery.md); the lock files are in [Locking](./concurrency-locking.md#lock-files-and-scope).

## Initialized Layout

`prikk init` makes the files and directories below. It writes `FORMAT` last, through a temporary file and a rename, so a killed `init` leaves no marker (or a `FORMAT.tmp.*` that open ignores), never an empty one, and `prikk init` finishes it. Every file is empty except `FORMAT` (`10`, the default format), `current-branch` (`heads/main`) and `worktree.baseline`, which `prikk init` and `prikk setup` write after `init`'s own files.

```text
.prikk/
  FORMAT
  current-branch
  worktree.marker
  worktree.provisional
  worktree.baseline
  recovery/
    log
  import/
    journal
  containers/
    patch/{a,b}.container
    block/{a,b}.container
    ref-state/{a,b}.container
    tag/{a,b}.container
    attestation/{a,b}.container
    blob/{a,b}.container
    recognition-claim/{a,b}.container
    index.container
    generations.log
  active/
    default/
      queue.wal
      ref-name
      declarations
      witness
  refs/
    containers/
      log-{a,b}.container
      pointer-index-{a,b}.container
      pointer-index-generation.log
      received-index-{a,b}.container
      received-index-generation.log
    locks/
    tmp/
  trust/
    keys.container
    author-keys.container
    policy-{a,b}.container
    policy-generation.log
    witness.container        (format 10 and later; at format 9, from the first chain record)
    transitions.container    (from the first chain record)
  anchor/
    trust.container          (format 10 and later)
  unaccepted.container       (format 12: the log of work taken back; made by `format upgrade --to 12`, empty until the first `sync unaccept`)
  cache/
```

`init` makes every name above except `trust/transitions.container`, `unaccepted.container` and, in a repository of format 8 or 9, `trust/witness.container` and `anchor/trust.container`. A container is a fixed name allocated empty and filled later, so no per-ref, per-key or per-object file is made after `init`: a new name is not made durable on every platform ([Platforms](platform-support.md)).

A later command creates only these names:

| name | made by |
|---|---|
| `trust/transitions.container` | the first trust-chain record: a [`trust maintainer add`](commands/trust.md#trust-maintainer-add), `remove`, `retire` or `rotate` after the root (the key `prikk setup` adopts is the root and makes no record) |
| `unaccepted.container` | `prikk format upgrade --to 12` |
| `cache/commit-index.v2`, `cache/lifecycle-state.v1`, `cache/replay-verified-blocks.v1`, `cache/trusted-history.v1` | the commands that read or write history: `commit`, `seal`, `verify` and `doctor --rebuild-caches` |
| `config` | [`prikk config set`](commands/start.md#config) |
| `trust/import.journal` | `trust import`, while it runs |
| lock files, and a temporary beside the file it replaces | the command that writes |

A repository an older prikk made may lack `recovery/log`, `import/journal` and the default `witness`; the first write creates them ([what older releases left](release-compatibility.md#what-older-releases-left)).

### The worktree's files

`worktree.marker` is the interrupted marker ([the interrupted marker](commands/record.md#the-interrupted-marker)). `worktree.provisional` is non-empty while a worktree written from a snapshot is not yet verified ([a snapshot worktree is provisional](commands/read.md#a-snapshot-worktree-is-provisional-until-prikk-verify)).

`worktree.baseline` is one record, replaced in place: the ref and sealed tip block the worktree was last made to match, and the queued commits on top of it ([the recorded baseline](commands/record.md#the-recorded-baseline)). It is local state, never part of a versioned object, and `verify` does not check it.

A record that is absent, empty, unreadable or names a block this repository does not hold is ignored. The commands then compare the worktree against the ref's live state, and `commit` cannot tell a branch that moved from your own change. `doctor` warns *PRIKK-DOCTOR-WORKTREE-RECORD-IGNORED*. `prikk branch switch <the current branch>` writes the record again, changes no file, and says so; the next `commit` or `seal` also rewrites it.

### The recovery log

`recovery/log` holds the bytes a repair removed, appended and flushed **before** the repair truncates. A repair is one run, and each file it changes is one entry in it. A run is named in the repair's output, as `recovery/log, run <id>`. An entry records its source file, the offset it was cut at, the removed bytes, a hash of the file before that offset and the identity of the files that give those bytes their meaning. A rewrite in place (the commit witness, `ref-name`, a `--keep-slot` compaction) saves the file's previous bytes whole.

The log lets a repair be wrong about what it removed (a torn tail and a lone damaged record look alike) without losing anything. It is never authority: no classification reads it, and `verify` reports damage in it on its own line (*recovery log: 1 damaged region; a save there cannot be restored …*) without changing its exit status. Only `prikk doctor --recovery-clear` shortens it, and it removes the saved content for good.

[`doctor --recovery-list`, `--recovery-restore` and `--recovery-clear`](commands/repair.md#doctor) read, undo and empty it. A restore undoes a whole run in reverse order, prints its plan first, and writes only when the source is exactly as long as the recorded offset, its bytes before that offset hash to the recorded hash and the files that give the bytes their meaning are unchanged. A step that already holds its result is skipped, so an interrupted restore finishes when run again. Where a later run changed the same file, the restore is refused and names that run (*restore run \<id\> first: a later repair changed \<file\> after this run did, so this run's files are not as it left them*, exit `1`). A `*.bytes` file in `recovery/` is a save of an older prikk: it is listed as an older file, read or deleted by hand, and never restored.

### Directories `init` does not make

`init` does not make `objects/` (with a subdirectory for each object type), `quarantine/`, `refs/by-id/` or `refs/logs/`. Object and ref state is in containers, nothing writes into those names, and open does not check for them. A repository an older prikk made may hold them ([what older releases left](release-compatibility.md#what-older-releases-left)). If `objects/` is there, `verify` reads its tree: a regular file under `objects/<type>/<prefix>/` that is not a `.pobj.tmp.` temporary, or an entry of the wrong kind, fails the `objects` stage, exit `1` (*unexpected loose object file under format-3 (containers own object storage now): \<path\>*).

There is no `gc/` directory, and prikk performs no garbage collection: no object is ever deleted or superseded once written. `cache/` holds rebuildable state: a corrupt or absent cache file is never an error, and every result is the same whether the cache is warm, cold or missing.

### The format marker

`FORMAT` holds the format number and a newline. What a release keeps for ever and what may change with a migration is the [Format Stability Contract](release-compatibility.md#format-stability-contract); the formats and `format upgrade` are in [Repository Format Transitions](release-compatibility.md#repository-format-transitions).

A repository whose marker does not match what the code expects is refused, not opened and left to fail later. A format from 1 to 5 is refused at open (*this repository uses format 5, which prikk no longer supports …*) with no migration path. A number this build does not know is refused too: *unsupported format version: 13; this repository may have been written by a newer prikk (format version 13): upgrade prikk before restoring or changing anything*; for `0`, *unsupported format version: 0*. A marker that is empty or absent is a lost marker: `prikk init` finishes a killed `init`, and `prikk format upgrade` restores the marker of a populated repository.

A marker changed by hand is not checked against the files. `10` changed to `11` is not detected, because the two formats' files hold the same bytes; a prikk that does not know format 11 then refuses the repository. `11` changed to `10` is read as damage where the chain holds a record that moves a retired key's point earlier: `verify` exits `1` with `PRIKK-TRUST-CHAIN-BROKEN` and names the way out, which for a sound chain is `prikk format upgrade`.

## Object Store

**Objects are not stored one file per object.** Every object is a checksum-framed record appended to a shared container of its type, allocated at `init`:

```text
containers/<object-type>/a.container
```

Each type has a paired `b.container`, allocated and permanently unused (an object container has nothing to compact), and one `containers/index.container` maps each object id to the container, slot, offset and length of its record. Objects of these types are stored this way: `patch`, `block`, `ref-state`, `tag`, `attestation`, `blob` and `recognition-claim`. A `RefUpdate` is stored inline in the ref log, not as an object record.

**Reading isolates damage.** A damaged record is named at its byte offset and the scan goes on to the next intact one. A record is authority only when its frame checksum verifies, its envelope decodes and validates, it has the expected type, and its computed content-addressed id matches the id asked for.

**The index is rebuildable.** An object record is made durable before its index entry is appended, so a crash between the two leaves an object present and unindexed, which rebuilding the index from a container scan recovers (`prikk doctor --repair-index`). The reverse order would let a reader see an entry that points at bytes that are not there. `bundle import`, `archive import` and `sync accept` keep the order for a chunk of records at a time ([an import's waits](durability-recovery.md#wal-replay-and-tail-handling)).

**Nothing deletes an object, and nothing is rewritten.** Writing an id that exists with identical bytes does nothing. From format 7 on an id may hold several records, and **the last one is authoritative**: another signer's copy of a stored object (the same type, schema and payload under other signatures) is written as one superseding record that carries the union of both signature sets, and the index's last entry for the id points at it. Every reader resolves an id to that record. The union is decided under the object-store lock against the record as stored at that moment, so two writers merging into one id keep both signature sets. A copy whose payload differs under the same id is corruption and is refused in every format; format 6 holds one record per id and refuses any different copy. Containers only grow.

## Refs and Ref Logs

Pointer and ref-log storage is shared, not per ref: a ref name does not exist until `branch create` or `tag create` makes it, long after `init`, so the pointers and the logs of every ref are interleaved in containers `init` allocated.

```text
refs/containers/pointer-index-{a,b}.container
refs/containers/log-a.container
refs/containers/log-b.container
refs/locks/<ref-name-storage-key>.lock
```

A lock is a file for each ref name in use. The storage key is the hex SHA-256 digest of the ref name's bytes, the same digest that attributes each container entry to its ref.

`pointer-index-{a,b}.container` is an append-only, checksum-framed sequence of pointer entries. An entry records a ref's name, its published `RefState` object id and the SHA-256 key of the name. A ref's pointer is its last matching entry in the live slot: republishing appends. The live slot is named by the container's own generation log ([Compaction](#compaction)). The index serves lookup and recovery and is never trusted alone: `verify` checks a pointer against the `RefState` objects and the ref log.

`received-index-{a,b}.container` has the same shape for **received** refs, the pointers `bundle import` and `archive import` put under `remotes/<name>`. An imported `RefState` keeps the exporter's own ref name, which cannot agree with a locally renamed pointer, so received refs have their own container and key space. Last entry wins, and it is compacted the same way.

`log-a.container` and `log-b.container` hold every ref's `RefUpdate` records in append order; a reader filters one ref's records by the same key. A record carries a signed `RefUpdate` envelope with frame magic, version, length and checksum. A ref log is publication evidence when its record chain, the `RefState` objects, the target blocks, the signatures and the trust checks all hold. Slot `b` is allocated and never used: the ref log is an audit trail and is never compacted, so writes go to slot `a`.

`refs/locks/*.lock` files serialize publication and repair. They are not a root of trust. A publish appends the pointer entry in one step; there is no temporary candidate to stage.

### `refs/tmp/` is still required

`init` allocates `refs/tmp/` and nothing writes into it. **A missing `refs/tmp/` is reported by `doctor` alone**, as an error (`PRIKK-DOCTOR-MISSING-REQUIRED-DIRECTORY`, *required directory is missing: …/refs/tmp*, exit `1`). Recreate it as a fresh `init` lays it out, or restore from a backup; `doctor` does not make it. Every other command works without it: `verify` exits `0`, and `commit` and `seal` neither need nor recreate it.

A file found there is a ref pointer candidate that an older prikk left. `verify` and `doctor` report it as `PRIKK-VERIFY-REF-CANDIDATE-DEBRIS`; [`prikk doctor --remove-ref-candidates`](commands/repair.md#--remove-ref-candidates) removes it, saving it in the recovery log first.

## Active Session

```text
active/default/queue.wal
active/default/ref-name
active/default/declarations
active/default/witness
active/default/active.lock
```

`init` makes every file except `active.lock`, which a command that writes makes and which is not in a bare initialized repository.

- `queue.wal` holds the exact signed patch envelopes queued before `seal`. They are the pending changes `seal` replays and publishes, and are not sealed history until publication succeeds.
- `ref-name` records which local branch owns a non-empty WAL ([Active Ref Metadata](durability-recovery.md#active-ref-metadata)).
- `declarations` holds the rename declarations of `prikk mv`.
- `witness` holds the commit witness ([Durability](durability-recovery.md#commit-persistence-boundary)).
- `active.lock` prevents concurrent writers and is not evidence of history or trust. A lock a crash left behind is listed by `prikk unlock` and `prikk doctor` and cleared with `prikk unlock --lock <path>` ([Stale Locks and Manual Cleanup](concurrency-locking.md#stale-locks-and-manual-cleanup)).

## Trust Store

```text
trust/keys.container
trust/author-keys.container
trust/policy-{a,b}.container
```

All are allocated empty at `init` and appended to later. What each trust command writes is in [Commands: Trust](commands/trust.md); what a trust record proves is in [Trust and Threats](trust-threat-model.md).

- `keys.container` holds one entry for each adopted maintainer key id: the id and its Ed25519 public key. It has no slot pair and is never compacted, so the key that an id was first bound to outlives `trust maintainer remove`.
- `author-keys.container` holds the author key ids this repository has recorded, each with its public key. A record gives the key no authority.
- `policy-{a,b}.container` holds complete policy snapshots in its live slot. Each `add` or `remove` appends the whole adopted-key list, and a reader takes the last complete snapshot. `required = 1` (any one adopted key's signature suffices) is a constant and is not stored.

`seal` checks the maintainer signer against this policy before publication, and `verify` checks publication envelopes against it. The store is authority for the publication-trust checks of this repository only. It is not remote trust, a global identity, a forge policy or a threshold system. In a repository of format 9 to 12 a key is retired or rotated through the trust chain (`trust/transitions.container`, `trust/witness.container`, `anchor/trust.container`).

## Compaction

These containers collect entries that a newer one supersedes: `pointer-index-{a,b}.container`, `received-index-{a,b}.container` and `policy-{a,b}.container`. A ref's pointer is its last matching entry, and a policy snapshot carries the whole adopted-key list, so everything earlier is dead weight.

Each has a generation log beside it (`pointer-index-generation.log`, `received-index-generation.log`, `policy-generation.log`). The log's last complete record names the live slot, `a` or `b`. A reader reads it and never assumes `a`. [`prikk compact`](commands/repair.md#what-compact-does) writes what is current to the other slot, makes it durable, and only then appends the record that names it live, so a stop earlier leaves the old generation authoritative and a repeat is safe. Compaction never runs by itself, and it takes the container's own lock ([Container Locking and Compaction](concurrency-locking.md#container-locking-and-compaction)).

### A generation log with no record

An empty or absent generation log means no compaction ever ran **only while slot `b` holds no data**. Slot `b` is written only together with the record that names it live, so an empty log over a non-empty slot `b` means a compaction (or, for the pointer index, a rebuild) ran and its record was lost. Every reader and writer then **deduces** the live slot from the entries, in both directions. A slot is stale beside the other when it equals, or is a prefix of, a compaction of some earlier prefix of the other's history (a crash before the switch was recorded, or a write cut short). It is also stale when the other starts with a full compaction of it and has taken writes after that. One direction that holds names the live slot. Both holding with the same folded entries means either reading is right.

**Neither direction holding, or both holding with folds that differ, is a state that cannot be decided.** Two honest histories (add a key, compact, remove it; or compact again, add the key back) can leave byte-identical slots with opposite answers on whether a key is trusted, so no rule that reads only the slots is right in both. prikk refuses with its own error, never confused with a damaged record ([the entry in Troubleshooting](../guide/troubleshooting.md#error-ambiguous-generation-log-containers-generation-log-is-lost-and-its-two-slots-fit-two-different-histories-)).

- **The received index and the trust policy:** `prikk compact --received-index|--trust-policy --keep-slot a|b [--plan-only]` prints each slot's entry count and folded state (for the policy, the keys one slot trusts and the other does not) and which slot the content deduces, or that it cannot be decided. Without `--plan-only` it treats your slot as live and compacts it into the other, saving what it overwrites first.
- **The ref pointer index:** `--keep-slot` does not apply. `prikk doctor --rebuild-pointer-index` re-derives the index from the ref log and reads neither slot as live, so it is the way out of both states.
- **A backup of the whole `.prikk/`** is the other way out. For the policy, re-apply every trust change made after the backup.

In a deduced state that is decided, `verify` and `doctor` warn and exit `0`, naming the container, the slot and the command that ends it: *the trust policy container's generation log names no live slot; slot a was deduced from the entries (both slots agree); run `prikk compact --trust-policy` to record it -- …*. For the received index and the policy, that compaction saves the slot it overwrites and the generation log as one recovery run, both before either file is written. For the pointer index, `compact --pointer-index` refuses in the deduced state and names `prikk doctor --rebuild-pointer-index --plan-only`. A restore from the recovery log refuses in a deduced or an undecided state: it is a deliberate writer, and a stale generation log could otherwise pass for unchanged.

**Some containers never compact.** The object containers have nothing to reclaim, because nothing is superseded or deleted ([Object Store](#object-store)). The ref log is an audit trail. Both keep a `b` slot that is allocated and never used. `trust/keys.container` has no slot pair at all.

## Authority Model

| Path | Classification | Meaning |
|---|---|---|
| `FORMAT` | Format gate | Required to open. `10` is what `init` makes (`init --repository-format 8` or `9` make an earlier one); `11` and `12` only by `format upgrade --to 11` and `--to 12`, and are kept as they are. Formats 6 to 9 open as they are until `format upgrade`; 1 to 5 are refused ([The format marker](#the-format-marker)). `prikk format show` prints it. |
| `current-branch` | Local pointer | The branch the worktree is on (`heads/main` after `init`). |
| `config` | Local settings, optional | Written only by `prikk config set` and removed by `unset`; absent means every key takes its default. Never authority for history, and never read from the worktree or from anything imported ([`config`](commands/start.md#config)). |
| `containers/<type>/a.container` | Object authority | One checksum-framed record for each object (format 6), or several of which the last is authoritative (format 7 and later). Authority when the checksum verifies, the envelope validates and the id and type match. |
| `containers/index.container` | Rebuildable index | Locates records; rebuilt from a container scan; not authority. |
| `containers/generations.log` | Allocated, unused | Empty: object containers never compact. |
| `refs/containers/log-a.container` | Publication evidence | Append-only signed `RefUpdate` records of every ref, interleaved; authoritative only with a valid chain, objects, signatures and trust checks. |
| `refs/containers/pointer-index-{a,b}.container`, `received-index-{a,b}.container` | Mutable convenience pointer | Last entry wins, one shape for local refs and one for `remotes/<name>`; a lookup and recovery target, never trusted without `RefState` and ref-log checks. Compacted by `prikk compact`. |
| `*-generation.log` (`pointer-index-`, `received-index-`, `policy-`) | Compaction state | Names the live slot of its container; empty means `a` only while slot `b` holds no data ([Compaction](#compaction)). Not history or trust evidence. |
| `trust/keys.container`, `trust/policy-{a,b}.container` | Trust authority of this repository | The adopted maintainer keys and policy for the `seal` and `verify` trust checks. |
| `trust/author-keys.container` | Recorded author keys | Author key ids with their public keys; confers no authority. |
| `trust/transitions.container`, `trust/witness.container` | The trust chain and its witness | One record for each change to the adopted set (formats 9 to 12), and one witness record beside each chain record ([Trust and Threats](trust-threat-model.md)). |
| `anchor/trust.container` | The chain's anchor (format 10 and later) | A second witness outside `trust/`, so that losing that directory is refused: an absent anchor is `PRIKK-TRUST-CHAIN-BROKEN`. It never travels in a bundle or an archive. |
| `unaccepted.container` | The log of work taken back (format 12) | One record for each [`sync unaccept`](commands/share.md#sync-unaccept), and one or more for each `sync accept` that brings claims back (a stop between two records is safe: the same command again writes the rest); the last record about a claim decides. **An empty file is a log in which nothing was taken back; a missing one, at format 12, is damage and is never read as that.** It holds a fact nothing else records, so a restore of `.prikk/` must carry it. It never travels in a bundle or an archive. When it is damaged inside, `prikk doctor --unaccept-all` replaces it; when it ends in an incomplete record, `prikk doctor --repair-tails` cuts that. |
| `active/default/queue.wal`, `ref-name`, `declarations`, `witness` | Local session state | Not sealed history; `queue.wal` is load-bearing until `seal` ([Active Session](#active-session)). |
| `active/default/active.lock`, `refs/locks/*.lock`, and the container locks (`refs/containers/pointer-index.lock`, `log.lock`, `received-index.lock`, `trust/policy.lock`, `containers/objects.lock`) | Local synchronization | Prevent concurrent writers, and a `compact` beside them. Not history or trust evidence. After a crash, `prikk unlock` ([Locking](concurrency-locking.md)). |
| `worktree.marker`, `worktree.provisional`, `worktree.baseline` | Local worktree state | The interrupted marker, the provisional marker and the recorded baseline ([The worktree's files](#the-worktrees-files)). |
| `recovery/log` | Never authority | The bytes every repair removed, saved before the truncation; listed, restored and cleared by `prikk doctor --recovery-list`, `--recovery-restore` and `--recovery-clear`. Older `recovery/*.bytes` are listed apart. |
| `import/journal` | Never authority | The archive import's journal: empty when no import is in progress. An import writes its plan into it and empties it at its commit point or by `prikk doctor --cancel-import`; it is never made or removed by an import. |
| `cache/` | Rebuildable, not a root | A corrupt or absent cache file is not an error and changes no result. |
| `refs/tmp/` | Allocated, unwritten, required | `doctor` reports its absence as an error; no other command needs it ([above](#refstmp-is-still-required)). |
| `objects/` (and its type subdirectories), `quarantine/`, `refs/by-id/`, `refs/logs/` | Not made by `init` | Authority for nothing, and open does not check them. `objects/` alone is read by `verify` if it is there ([Directories `init` does not make](#directories-init-does-not-make)). |
| `gc/` | Not present | prikk has no garbage collection. |

## Not Provided and Not Stable

`prikk format upgrade` moves a repository of format 6, 7, 8 or 9 to 10 in place, after verification and keeping its history (`--to 11` and `--to 12` go on; see [Repository Format Transitions](release-compatibility.md#repository-format-transitions)). Formats 1 to 5 are not migrated. Copying `.prikk/` data or editing `FORMAT` is not a migration.

Exchange is by files: [Sync](../guide/sync.md), [Merging](../guide/merge.md) and [Backup and Restore](../guide/backup-restore.md) (a bundle carries one ref, an archive the whole repository). [`prikk doctor --rebuild-caches`](commands/repair.md#--rebuild-caches) rebuilds the caches. Not provided: garbage collection, remote trust, hosted forge semantics, remote tracking (prikk has no network code) and full cross-platform filesystem validation ([Platforms](platform-support.md)).

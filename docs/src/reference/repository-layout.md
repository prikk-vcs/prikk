# Repository Layout and Authority

This page is the authoritative current-state reference for Prikk's on-disk repository layout and
storage authority boundaries. It describes the current implementation and is grounded
in the code, released RFCs, and implementation status records listed in the anchor table at the foot of
the page.

For logical object concepts, see the [data model](./data-model.md). For repository path and worktree
write-safety rules, see [path and worktree safety](./path-safety.md). For local persistence and
recovery behavior, see [durability and crash recovery](./durability-recovery.md). For trust and
signature scope, see the [trust and threat model](./trust-threat-model.md). For lock and ref
compare-and-swap behavior, see [concurrency and locking](./concurrency-locking.md).
For format stability, migration limits, and release identity, see
[release, versioning, and compatibility](./release-compatibility.md).

## Core Caveats

- Prikk is early implementation software and is not a production Git replacement.
- `.prikk/` is Prikk's native repository format and is not Git-compatible storage.
- `.prikk/FORMAT` is a format-version gate. What a release keeps for ever, and what may change with a migration, is the [Format Stability Contract](release-compatibility.md#format-stability-contract).
- Ref pointers are mutable entries in a shared container, kept for convenience and recovery, and are not roots of trust.
- Cache-like directories are initialized, but are not roots of trust; `init` makes no
  quarantine directory.
- Durability and recovery claims are supported by current unit and integration tests, not by a
  completed crash-matrix or fuzzing campaign.
- Repository *mutation* is exercised by project gates on Linux, macOS, and Windows (DC-87 Stage 2).
  Windows' anchoring guarantee is weaker than Linux/macOS in one stated way — see
  [platform support](./platform-support.md) for the exact gap and which of the eight live durability
  guarantees (G1–G4 and G6–G9 in `crates/prikk-store/src/foundation/fsutil/contract.rs`; G5 was retired
  in DC-98) are held, weaker, or documented no-ops there. Read-only commands are CI-gated on macOS
  and Windows too — see [platform support](./platform-support.md).
- There is no garbage collection, hosted forge trust or remote tracking
  ([not provided](#not-provided-and-not-stable)); exchange is by files ([sync](../guide/sync.md), [merge](../guide/merge.md)).

## Initialized Layout

A fresh `prikk init` creates the repository directory, the initialized directories below, the format
marker file, and the leaf files the default session and the write state need before their first write:
`worktree.marker`, `worktree.provisional`, `worktree.baseline`, `current-branch` (`heads/main`), `active/default/queue.wal`,
`active/default/ref-name`, `active/default/declarations`, `active/default/witness`, `recovery/log`, `import/journal` (empty), and, at format 10,
`trust/witness.container` and `anchor/trust.container` (both empty)
(`init_entries_for` in `crates/prikk-store/src/foundation/layout/init_set.rs`, and `ensure_write_state` in `foundation/layout.rs`).
The active WAL and active ref metadata are therefore empty when `init` returns. Ref, received-ref, and
trust storage are fixed, named container files allocated by `init` itself, empty until first use —
there is no per-ref, per-received-ref, or per-key-id file or directory created later, since none of
those names exist at `init` time and a per-name file would have to be.

`worktree.baseline` is the worktree's recorded baseline: one record, replaced in place, naming the ref
and sealed tip block the worktree was last made to match, plus the active WAL's queued fold on top (see
[Command Surface](commands.md)). It is worktree-local operational state, like the two markers beside
it, never part of a versioned object. A repository made by an earlier release has no such file or an
empty one; the first `commit`, `seal`, `branch switch` or checkout writes it, and until then the
commands compare the worktree against the ref's live state. The same holds for a record that
is absent, empty or unreadable, or that names a Block this repository does not hold (a damaged copy of
the file can still parse): it is ignored, and the next `commit`, `seal` or `branch switch` rewrites it.
Until then `commit` cannot tell a branch that moved from the user's own change.
`verify` does not check the file. `doctor` warns when it is absent or ignored and `prikk branch switch
<the current branch>` would restore it (the worktree is clean against the branch), and `branch switch`
then writes it and changes no file.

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

`init` creates every file and directory above except `trust/transitions.container`, `unaccepted.container` and, when it makes a repository of format 8 or 9, `trust/witness.container` and `anchor/trust.container`. Each is empty until first use, except `FORMAT` (its version) and
`current-branch` (`heads/main`). **No container, and none of the directories above, is created after `init`** — that is a design
invariant, not an implementation detail, and it is what makes the repository durable on filesystems that
cannot make a new directory entry durable. **The names a later command does create** are `trust/transitions.container` (the first
trust-chain record), the files in `cache/` (`commit-index.v2`, `lifecycle-state.v1`, `replay-verified-blocks.v1`, `trusted-history.v1`), `config`
(`prikk config set`), lock files, `trust/import.journal` (while a `trust import` runs), and temporaries beside the file they replace. (`import/journal`, the archive import's journal, is `init`'s since 0.70.0:
an import writes into it and empties it, and never creates or removes it; it is empty when no import is in progress.) **The write-state files a repository
created before they existed lacks** are `recovery/log`, `import/journal` (0.70.0) and the default `witness`, which the first write
creates exclusively (`ensure_write_state`, `foundation/layout.rs`), and the declarations file, which a write also self-heals
(`foundation/layout/init_set.rs`). `recovery/` is never authority (next paragraph);
`init` creates its log, and a repository an older prikk made without them gets the log and the witness at its first write
([what older releases left](release-compatibility.md#what-older-releases-left)).

`recovery/log` holds the bytes a repair removed, appended and flushed **before** the repair truncates. Each repair is one run, and each file it changes is one entry in that run. Every repair writes
here and nowhere else. Each entry records its source file, the offset it was cut at, the removed bytes, a hash of the file before that offset, and the
identity of the files that give those bytes their meaning. A repair names its run, for example `recovery/log, run 3f9a0c1e8b2d4a57`. A rewrite in place (the commit witness, `ref-name`) keeps the file's previous bytes too, so a run can be undone exactly. It exists so that
a repair can be wrong about what it removed (a torn tail and a lone damaged record look the same) without anything being lost. It is **never
authority**: no classification reads it, and `verify` reports damage in it on its own line without changing its exit status. The log is never truncated
except by `prikk doctor --recovery-clear`, which removes the saved content for good. It is not `quarantine/`, which is retired.

The three commands:

- `prikk doctor --recovery-list` prints the saved entries grouped by the repair run that wrote them: a line per run with its id and entry count, then each entry's source and its label. A `Cut` entry (trailing bytes a repair removed) prints the offset it was cut at and its length; a `Replace` entry (the whole file's own previous bytes, before a repair rewrote it in place — `--keep-slot`'s own saves, and the commit witness/`ref-name` rewrite) prints "replaced, N bytes saved" instead ("cut at 0" would read as a truncation when nothing was removed). It does not judge whether an entry can be restored.
- `prikk doctor --recovery-restore <run id> [--plan-only]` undoes the whole run, in reverse order: it prints its plan first (each step, and its conditions), then writes only when every condition holds. A step that already holds its result is skipped, so an interrupted restore finishes when it is run again. A later run that changed the same files is named, and the restore waits for it.
  It writes only when the source is exactly as long as the recorded offset, its bytes before that offset hash to the recorded hash, and the files that give the
  bytes their meaning are unchanged.
- `prikk doctor --recovery-clear [--plan-only]` lists what it will remove, then empties the log.

Repairs an older prikk saved are in `recovery/` as `*.bytes` files. They are listed as older files, read or deleted by hand, and never restored.

`init` also creates `refs/tmp/`, which is **allocated but never written to**. It is a remnant of a
retired candidate-publication mechanism and not authority for anything; what each command does when it is
missing is [below](#refstmp-is-still-required).

`init` makes none of ten further directories: `objects/` and its six object-type subdirectories, `quarantine/`,
`refs/by-id/` and `refs/logs/`. Object and ref storage is in containers, nothing writes into any of them, and nothing
validates their presence at open; a repository an older prikk made may still have them ([what older releases left](release-compatibility.md#what-older-releases-left)). One dormant diagnostic still reads the
`objects/` tree if present — see [Object Store](#object-store) below.

New repositories contain `10` in `FORMAT`, the default format; the newest format is 12. A repository an older prikk made contains `6`, `7`, `8` or `9`, still opens, and moves
to 10 in place with `prikk format upgrade`. `prikk format upgrade --to 11` moves a repository of format 6 to 10 to **format 11**, which a prikk older than 0.69.0 refuses, and `--to 12` moves a repository of format 6 to 11 to **format 12**, which a prikk older than 0.72.0 refuses;
`init` makes neither (see
[Release Compatibility](release-compatibility.md#repository-format-transitions)). **Formats 1 through 5
are rejected at open**, with an error naming the format found (*this repository uses format 5, which prikk no longer supports*) and saying there is no
supported migration path; a number this build does not know (`0`, `13`, …) is rejected too (*unsupported format version: 13; this repository may have been written by a newer prikk (format version 13): upgrade prikk before restoring or changing anything*; for `0` the error is *unsupported format version: 0*).
The format marker is a gate: a repository whose on-disk shape does not match what the code expects is
refused rather than opened and left to fail later.

A format-10 marker changed to `11` by hand is **not detected**: the two formats' files hold the same bytes, so nothing in the repository tells them apart. From then on a prikk older than 0.69.0 refuses the repository, as it does after `prikk format upgrade --to 11`; and a format-11 marker changed to `10` is read as damage where the chain holds a record that moves a retired key's point earlier (`verify` names it, and the way: move `.prikk/FORMAT` aside and run `prikk format upgrade`, which restores `11`).

`cache/` holds rebuildable, non-authoritative state — a corrupt or absent cache file is never an error,
and any operation's result is identical whether the cache is warm, cold, or missing.

There is no initialized `gc/` directory, and prikk performs no garbage collection: no object is ever
deleted or superseded once written.

## Object Store

**Objects are not stored one-file-per-object.** Every persistent object envelope is a checksum-framed
record appended into a shared, per-type container allocated at `init`:

```text
containers/<object-type>/a.container
```

with a paired `b.container` allocated at `init` and permanently unused — object containers have no data
model to compact against (see [Compaction](#compaction) below) — and one `containers/index.container`
mapping each object id to the container, slot, offset and length where its record lives.

Seven object types are persisted this way — `patch`, `block`, `ref-state`, `tag`, `attestation`, `blob`, `recognition-claim`.
`RefUpdate` is stored inline in ref logs, not as an object record.

**Why containers rather than files.** An object's identity *is* its content hash, so every
one-file-per-object write created a new directory entry. Making a new name durable requires an fsync on
the parent directory, which POSIX provides and Windows does not — there is no documented or undocumented
Windows primitive that makes a new directory entry durable. Appending to a file that already has a name
needs only content durability, which every supported platform provides. Moving objects into fixed,
`init`-allocated containers is what makes prikk's durability guarantee statable as a property rather
than as a list of platforms that happen to pass.

**Reading is isolate-and-continue.** A damaged record is named at its byte offset and the scan continues
to the next intact one, so corruption is confined to the records it actually damaged rather than
failing the whole container. A record is authority only when its frame checksum verifies, its envelope
decodes and validates, it has the expected type, and its computed content-addressed id matches the
requested id.

**The index is rebuildable and off the durability path.** An object record is appended and made durable
*before* its index entry is appended, so a crash between the two leaves an object present but unindexed
— recoverable by rebuilding the index from a container scan. The reverse ordering would let a reader see
a valid index entry pointing at bytes that are not there, so the ordering is load-bearing.

**An import waits once for a chunk of objects, not once for each (0.71.0).** `bundle import`, `archive import` and `sync accept` place a chunk of records in their containers, wait once on each container the chunk
touched, append the chunk's index entries in one write, and wait once on the index; a chunk ends at 4 MiB of records or 4,000 objects, whichever comes first. The ordering above holds for the chunk as it did for one
object: every record is durable before any entry names it, and what the import does after its objects (author keys, the received pointer, an adoption's publication, the claims) begins after the last index wait. A
stopped import leaves the chunk's records present and unindexed, which a resume appends again (the duplicates stay; `verify` does not mind them). A single write (`commit`, `seal`, `tag create`) is unchanged.

**Nothing deletes an object, and nothing is rewritten.** Writing an id that already exists with
identical bytes is a no-op. From format 7 on an id may hold several records, and **the last one is
authoritative**: another signer's copy of a stored object — the same type, schema and payload under other
signatures — is written as one superseding record carrying the union of both signature sets, and the
index's last entry for the id points at it. Every reader resolves an id to that last record, in every
pass. The union is decided under the object-store lock against the record as stored at that moment, so
two writers merging into one id keep both signature sets. A copy whose payload differs under the same id
is corruption and is refused in every format; in format 6, any different copy is refused. Containers
therefore only ever grow.

**`objects/` and its six type subdirectories are a retired one-file-per-object layout**, replaced by the
containers above; nothing in a format-3 repository writes into it, and `init` does not create it. A
repository an older prikk made may still have it on disk — its presence or absence is not
validated at open — and if so, one dormant diagnostic (`scan_loose_file_temp_debris`, kept for
`.pobj.tmp.` debris a format-3 repository cannot produce) still reads it during `verify`.

## Refs and Ref Logs

Ref pointer and ref-log storage is shared, not per-ref: every ref's own pointer entry and log records
live in containers allocated once at `init`, not in a file named for that ref. A ref name does not
exist until `branch create`/`tag create` mints it, well after `init` — a per-ref file could never be
one of `init`'s own fixed names, so pointers and logs for every ref instead interleave inside:

```text
refs/containers/pointer-index-{a,b}.container
refs/containers/log-a.container
refs/containers/log-b.container
refs/locks/<ref-name-storage-key>.lock
```

Locks remain per-ref files, one per ref name actually in use, unaffected by this: the storage key is
the hex SHA-256 digest of the ref name bytes, the same digest used internally to attribute each
container entry to its own ref.

`pointer-index-{a,b}.container` is an append-only, checksum-framed sequence of pointer entries; each
entry records one ref's human-readable name, its published RefState object id, and the SHA-256 key
derived from that name. A ref's current pointer is its *last* matching entry in the *live* slot —
republishing a ref appends a new entry rather than rewriting the old one, and which slot is live is
named by this container's own generation log, not always `a` (see [Compaction](#compaction) below).
It is useful for lookup and recovery, but is not trusted alone: verification checks pointer content
against RefState objects and ref-log evidence.

`received-index-{a,b}.container` holds the same shape of entry for **received** refs — pointers
imported by `prikk bundle import` and `prikk archive import` under the separate `remotes/<name>` namespace,
not in the pointer index: an imported RefState object keeps the origin repository's own embedded ref name, which
could never agree with a locally renamed pointer, so received refs get their own container and key
space rather than a special case in the ordinary one. Last-entry-wins, the same as the ref-pointer
index, and compacted the same way. This index is never consulted by `verify_repository` directly —
every object a received pointer leads to is checked by the ordinary object-store scan regardless of
how it was discovered.

`log-a.container`/`log-b.container` hold every ref's RefUpdate log records, interleaved by append
order; a reader filters to one ref's own subsequence by that same per-record key. Each record carries
a signed RefUpdate envelope inline with frame magic, versioning, length, and checksum. Ref logs are
publication evidence when their record chain, referenced RefState objects, target Blocks, signatures,
and trust policy checks all hold — unchanged in meaning, only in storage shape. Slot `b` is allocated
alongside slot `a` at `init` and permanently unused: the ref log is DC-38/DC-69's audit trail and must
never be compacted, so writes always target slot `a` (see [Compaction](#compaction) below).

`refs/locks/*.lock` files are local synchronization files for ref-specific publication and repair, not
a root of trust. There is no temporary-candidate mechanism: an append-only pointer entry has
no candidate value to stage before becoming durable, so a publish durably appends the pointer entry directly, in one step.

`refs/by-id/` and `refs/logs/` are not initialized directories — nothing reads or writes either, since ref
publication is in containers — and a repository behaves the same with or without them (their presence or absence is not
validated at open; [what older releases left](release-compatibility.md#what-older-releases-left)).

### `refs/tmp/` is still required

`init` allocates `refs/tmp/`, and nothing writes into it: ref publication is in containers. **A missing
`refs/tmp/` is reported by `doctor` alone**, as an error (`PRIKK-DOCTOR-MISSING-REQUIRED-DIRECTORY`, *required directory is
missing: …/refs/tmp*, exit `1`), with the way out: recreate it as a fresh `init` lays it out, or restore from a backup; `doctor`
does not create it. Every other command works without it: repository open does not check it, `verify`'s scan of it for leftover
pointer candidates finds nothing and exits `0`, and `commit` and `seal` neither need nor recreate it.

A file found in `refs/tmp/` (a ref pointer candidate an older prikk left) is reported by `verify` and `doctor` as `PRIKK-VERIFY-REF-CANDIDATE-DEBRIS`.
`prikk doctor --remove-ref-candidates` removes it, saving it in the recovery log first, and `--plan-only` previews that.

## Active Session

The default active-session paths are:

```text
active/default/queue.wal
active/default/ref-name
active/default/declarations
active/default/witness
active/default/active.lock
```

`init` creates the first four, empty. `active.lock` is created by a command that writes and is not a member of a bare initialized repository.

`declarations` holds the rename declarations of `prikk mv`, and `witness` holds the commit witness (see [durability and crash recovery](./durability-recovery.md)).

`queue.wal` stores exact signed Patch envelopes before sealing. WAL records are load-bearing local
session state: they are the pending changes that `seal` replays and publishes, but they are not sealed
history until publication succeeds.

`ref-name` records which local branch ref owns a non-empty active WAL. Missing or malformed active ref
metadata on a non-empty WAL is an integrity issue because seal must not guess the publication target.

`active.lock` is a local synchronization file. It prevents concurrent active-session writers, but it is
not evidence of repository history or trust. A lock left behind by a crash is listed by `prikk unlock`
and `prikk doctor`, and cleared only by an operator with `prikk unlock --lock <path>`; see
[concurrency and locking](./concurrency-locking.md#stale-locks-and-manual-cleanup) for the current
operator boundary.

## Trust Store

The repository-local MAINTAINER trust containers are:

```text
trust/keys.container
trust/policy-{a,b}.container
```

Both are allocated empty at `init`, then appended to by `prikk trust maintainer add`/`remove` — no
name is created after `init`.

`keys.container` holds one append-only entry per adopted key id: the key id and its Ed25519 public key.
It has no slot pair and is never compacted — TOFU history must persist across key removal (see
[Compaction](#compaction) below).

`policy-{a,b}.container` holds a sequence of complete policy snapshots in its *live* slot (named by
this container's own generation log, not always `a`) — each `add` or `remove` appends the *entire*
current adopted-key-id list, not an incremental change; readers take the last complete snapshot, with
`required = 1` meaning any one adopted key's signature suffices (never stored — it is a constant, not
configurable). Seal checks the configured MAINTAINER signer against this repository-local policy
before publication, and verify checks publication envelopes against the same local trust boundary.

This trust store is authority for current publication-trust checks. It is not remote trust, global
identity, hosted forge policy, or a multi-maintainer threshold system; in a format-9 to 12 repository keys are
retired and rotated through the trust chain (`trust maintainer retire`/`rotate`, [commands](commands.md)). Key revocation is
supported (`prikk trust maintainer remove`): a removed key's material is retained internally (so a
different key presented later under the same id is still refused), but it does not count toward the
adopted set or reserves its case-folded id.

## Compaction

Three containers accumulate entries that are superseded the moment a newer one lands:
`pointer-index-{a,b}.container`, `received-index-{a,b}.container`, and `policy-{a,b}.container`. A
ref's or received ref's pointer is only ever its *last* matching entry — everything earlier for the
same key is dead weight from the moment it is superseded — and a trust policy snapshot supersedes every
earlier snapshot outright, since each one already carries the complete adopted-key-id list.

Each of these three containers is paired with its own generation log
(`pointer-index-generation.log`, `received-index-generation.log`, `policy-generation.log`, all under
the same directory as the container they belong to) recording which slot — `a` or `b` — is currently
live. A reader resolves the live slot by reading the last complete record in the generation log, not
by assuming `a`.

**An empty (or absent) generation log is trusted to mean "no compaction has ever run" only while slot
`b` itself holds no data** (019 §5.7, corrected by handoff 165, 020 §3.1).
Slot `b` is never written except alongside the one generation record that names it live
(`compact.rs`, and, for the pointer index only, `prikk doctor --rebuild-pointer-index`'s own
rebuild), so an empty log over a non-empty slot `b` can only mean a compaction (or rebuild) genuinely
happened and its own record of that fact was lost afterward — not that one never happened. Rather
than refuse that state outright, every reader and writer **deduces** the live slot, testing content
in **both** directions: one slot is stale beside the other when either it equals, or is a prefix of,
a compaction of some earlier prefix of the other's own history (a crash before the switch was
recorded, or a write cut short), or the other slot starts with a full compaction of it and simply
kept taking writes after. Whichever one direction holds names the live slot. Both directions holding
and the two slots folding to the same entries means either reading is correct. **Neither direction
holding, or both holding while the folds disagree, means the state is genuinely ambiguous — proven,
not merely undecided:** two equally honest command histories (add a key, compact, remove it; or
compact again, add the key back) can leave byte-identical slot files with opposite answers on
whether a key is trusted, so no rule reading only the slots can be right in both. This refuses with
its own distinct, typed error (`PrikkError::AmbiguousGenerationLog`, never confused with a damaged
record). It names a way out the user can choose, first: for the received index and the
trust policy container, `prikk compact --received-index|--trust-policy --keep-slot a|b
[--plan-only]` prints each slot's own entry count and folded state (for the trust policy, the keys
trusted in one slot and not the other, by name) and which slot content would deduce or that the
state is ambiguous, then — unless `--plan-only` — treats the chosen slot as live and compacts it
into the other, saving what it overwrites first, the identical save-before-write ordering an
ordinary deduced compaction already uses. A whole-`.prikk/` backup (the trust policy text also says
to re-apply every trust change made since) stays the second way out; for the ref pointer index,
`--keep-slot` does not apply at all (its own rebuild never reads either slot as live, so there is
no choice to make) — the rebuild remains its one way out. The earlier, one-
directional version of this rule (Part E4, tested only whether `b` derives from `a`) is what review
020 found wrong: after an even number of compactions, where `a` is actually the newer slot, a
superseded entry left in `b` defeated that one-directional test and answered with the stale slot
anyway. Two still-narrower rules were tried and rejected earlier still: bare membership (Part E2)
lets a repeated value, such as a maintainer revoked and later re-trusted, fool the test into
resolving to the wrong slot; comparing only against the current content of one slot (Part E3) is
wrong once a crash lets that slot keep taking writes afterward. `prikk verify` and `prikk doctor`
warn whenever the state is merely deduced (not ambiguous), naming the container, the deduced slot,
and the exact command to end it. For the received index and the trust policy container, that
command is `prikk compact --received-index`/`--trust-policy`, and that compaction also saves
the slot it is about to overwrite, and the generation log, as one recovery run first — both saves
land *before* either file is written, since a slot's own meaning file (for these two containers) is
its generation log, read while it still holds its own before bytes — restorable byte-identically
until a later write touches either file. **For the ref pointer index, `compact --pointer-index`
instead refuses outright in the deduced state**, naming `prikk doctor --rebuild-pointer-index
--plan-only`, then the rebuild: the rebuild already saves correctly (re-deriving from the ref log,
reading neither slot as live), so there is nothing a compaction's own save would protect that the
rebuild does not already handle, and naming one way out rather than two avoids a second, narrower
save path entirely. A restore from the recovery log refuses outright instead of deducing, in either
the deduced or the ambiguous state: it is a deliberate writer, and a stale meaning file could
otherwise compare unchanged and pass a restore that should not proceed. For the ambiguous state too,
`prikk doctor --rebuild-pointer-index` is the pointer index's own way out, for the identical reason:
it re-derives from the ref log without reading either slot as live, unaffected by the ambiguity.

`prikk compact --pointer-index|--received-index|--trust-policy|--all` reclaims the dead entries for
one or all three: it reads the currently-live slot, keeps only what is still current (the last entry
per key for the two indexes, the last snapshot for the trust policy), writes that reduced set to the
*other* slot, makes it durable, and only then appends a generation record naming the new slot live —
so a crash at any point before that append leaves the previous generation fully authoritative, and
retrying the compaction from scratch is always safe. `prikk compact ... --plan-only` reports what a
real run would reclaim without writing anything. Compaction never runs automatically; nothing else in
Prikk invokes it.

Compacting one of these containers takes the same per-container lock its own writers take (see
[concurrency and locking](./concurrency-locking.md)), so a compaction run and an ordinary write to the
same container cannot interleave, and a real run and a `--plan-only` preview never report stale
numbers against each other.

**Two container families never compact, deliberately — not because rotation is merely pending.**
Object containers (`containers/<type>/{a,b}.container`) have no data model to compact against: nothing
is ever superseded or deleted (see [Object Store](#object-store) above), so there is nothing for a
second slot to reclaim. The ref log (`refs/containers/log-{a,b}.container`) is DC-38/DC-69's audit
trail, which must never be compacted. Both keep their `b` slot allocated at `init` and permanently
unused. The trust key container (`trust/keys.container`) has no slot pair at all — TOFU history must
persist across key removal, so it stays a single append-only file, never compacted.

## Authority Model

| Path or data | Classification | Current meaning |
|---|---|---|
| `.prikk/FORMAT` | Format gate | Required by repository open. `10` is the default format, the one `init` makes (**`init --repository-format 8` or `9` makes an earlier one**, as an older release made it, plus the empty `.prikk/import/journal` that every `init` makes; `prikk format show` prints a repository's). `11` is made only by `prikk format upgrade --to 11`, and `12`, the newest format, only by `--to 12`; both are opened and kept as they are. `init` writes it last, through a temporary file and a rename, so a killed `init` leaves no marker (or a `FORMAT.tmp.*` it ignores), never an empty one; absent or empty, every command names `prikk init` (nothing else is in `.prikk`) or `prikk format upgrade` (a populated repository). Formats `6`, `7`, `8` and `9` still open and are written as they are until `prikk format upgrade` moves them to `10` in place (the chain's anchor and, where there is none, its witness, the marker, and the replay-verified cache its `verify` writes; no downgrade). Formats 1-5 are rejected at open, with no bridge and no in-place migration. |
| `.prikk/config` | Local settings, optional | Written only by `prikk config set` (`unset` removes the file); absent means every key takes its default. One key today, `incoming.max-object-bytes`. Never authority for history and never read from the worktree or from anything imported, so nothing received can set a value in it; `bundle verify`, which opens no repository, does not read it, and an older `prikk` build ignores it. |
| `containers/<type>/a.container` | Content-addressed object authority | One checksum-framed record per object in format 6; from format 7 on an id may hold several, and the last is authoritative. Authority when the frame checksum verifies, the envelope validates, and its computed id/type match the requested object. `objects/` is a retired remnant `init` does not create; authority for nothing. |
| `refs/containers/log-a.container` (`log-b.container` reserved) | Publication evidence | Shared, append-only signed RefUpdate records for every ref, interleaved; authoritative only with valid chain, object, signature, and trust checks. |
| `trust/policy-{a,b}.container` and `trust/keys.container` | Repository-local trust authority | Current local MAINTAINER trust input for seal and verify publication-trust checks. `policy-{a,b}` is compacted by `prikk compact --trust-policy` (the live slot is named by its own generation log); `keys.container` has no slot pair and is never compacted — TOFU history must persist across key removal. |
| `trust/transitions.container`, `trust/witness.container` | The trust chain and its witness | One record per change to the adopted set (format 9 to 12), and one record per chain record beside it. See [the threat model](trust-threat-model.md). |
| `anchor/trust.container` | The chain's anchor (format 10 and later) | A second witness, outside `trust/`, so that losing that directory is refused: from format 10 on, an absent anchor is `PRIKK-TRUST-CHAIN-BROKEN`. It never travels in a bundle or an archive. |
| `unaccepted.container` | The log of work taken back (format 12, 0.72.0) | One record for each `prikk sync unaccept` (the claims taken back; **at most 65,536 claims**, all or nothing: a command over that refuses before it writes) and one or more for each `prikk sync accept` that brings claims back (a stop between two records is safe: the same command run again writes the rest); the last record about a claim decides. **An empty file is a log in which nothing was taken back; a missing one, at format 12, is damage and is never read as that.** It holds a fact nothing else records, so a restore of `.prikk/` must carry it. Its way out when it is damaged inside is `prikk doctor --unaccept-all`; when it ends in an incomplete record, `prikk doctor --repair-tails`. It never travels in a bundle or an archive. |
| `active/default/queue.wal` | Local active-session state | Pending signed Patch envelopes before seal; load-bearing for the active session, not sealed history. |
| `active/default/ref-name` | Local active-session metadata | Identifies which ref owns a non-empty active WAL; not sealed history. |
| `refs/containers/pointer-index-{a,b}.container` | Mutable convenience pointer | Shared, append-only, last-entry-wins RefState pointer for every ref; fast current-state lookup and recovery target; not trusted without RefState/ref-log checks. Compacted by `prikk compact --pointer-index`; the live slot is named by its own generation log, not always `a` — see [Compaction](#compaction). |
| `refs/containers/received-index-{a,b}.container` | Mutable convenience pointer | Same shape as the ref-pointer index, for imported `remotes/<name>` refs (`prikk bundle import`, `prikk archive import`); not consulted by `verify_repository` directly. Compacted by `prikk compact --received-index`. |
| `*-generation.log` (`pointer-index-`, `received-index-`, `policy-`) | Compaction state | Records which slot (`a`/`b`) is currently live for its own container; empty means `a`. Not history or trust evidence — see [Compaction](#compaction). |
| `active/default/active.lock`, `refs/locks/*.lock`, and the five container locks (`pointer-index.lock`, `log.lock`, `received-index.lock`, `policy.lock` and `objects.lock`, under `refs/containers/`, `trust/` or `containers/`) | Local synchronization | Prevent concurrent writers, and (for the container locks) a concurrent `prikk compact` run; not history or trust evidence. Recoverable after a crash via `prikk unlock` — see [concurrency and locking](./concurrency-locking.md). |
| `cache/` | Initialized, rebuildable, non-root | Never authority; a corrupt or absent cache file is not an error and does not change any result. |
| `refs/tmp/` | Initialized, unwritten, required | `init` allocates it and nothing writes into it; `doctor` reports its absence as an error, and no other command needs it ([above](#refstmp-is-still-required)). Not authority for anything. |
| `objects/` (and its six type subdirectories), `quarantine/`, `refs/by-id/`, `refs/logs/` | Retired, not initialized | `init` does not create these; nothing writes into any of them (object and ref state is in containers). Not validated at open, so a repository an older prikk made keeps them harmlessly ([what older releases left](release-compatibility.md#what-older-releases-left)). Not authority for anything. `objects/` alone still has one dormant reader — see [Object Store](#object-store). |
| `recovery/log` | Created by `init` (and at the first write to an older repository), never authority | The bytes every repair removed, one run per repair, appended durably before the truncation. Listed, restored and cleared by `prikk doctor --recovery-list`, `--recovery-restore` and `--recovery-clear`. Older `recovery/*.bytes` files an older prikk saved are listed separately. |
| `import/journal` | Created by `init`, empty (and at the first write to an older repository), never authority | The archive import's journal: empty when no import is in progress; an import writes its plan into this file and empties it at the commit point or by `prikk doctor --cancel-import`, and never removes or creates it. |
| `gc/` | Not present | prikk has no garbage collection, and nothing creates this directory. |

## Not Provided and Not Stable

`prikk format upgrade` moves a format-6, 7, 8 or 9 repository to 10 in place, after verification, keeping its history (`--to 11` goes on to 11 and `--to 12` to 12; see
[Release Compatibility](release-compatibility.md#repository-format-transitions)). Formats 1 through 5 are not migrated: formats 3, 4 and 5 were
never used in a released prikk, format-1 and format-2 support was removed after 0.19.0, and the open error says there is no supported migration
path. Copying
`.prikk/` data or editing `FORMAT` is not migration, and no format is promised to stay.

Exchange is by files: [sync](../guide/sync.md), [merge](../guide/merge.md), and [backup and
restore](../guide/backup-restore.md) (a bundle carries one ref, an archive the whole repository). `prikk doctor --rebuild-caches`
rebuilds the derived caches. Not provided: garbage collection, remote trust, hosted forge semantics, remote
tracking (prikk has no network code), and full cross-platform filesystem validation ([platform support](platform-support.md)).

## Claim-to-Source Anchors

| Claim | Source anchors |
|---|---|
| Repository initialization creates the listed directories and writes `.prikk/FORMAT`. | [`layout.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/foundation/layout.rs), [DC-31](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-31-REPOSITORY-LAYOUT-AUTHORITY-REFERENCE.md) |
| `.prikk/FORMAT` selects format 10 for new repositories; formats 6, 7, 8 and 9 still open and upgrade in place; formats 11 and 12 are made by `format upgrade --to 11` and `--to 12`; formats 1-5 are rejected at open. | [`layout.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/foundation/layout.rs), [DC-40](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-40-STATE-MERKLE-FORMAT-TRANSITION.md) |
| Persistent objects are checksum-framed records appended into per-type containers allocated at `init`. | [`layout.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/foundation/layout.rs), [`object_store.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/object_store.rs) |
| Seven object types have an object container allocated at `init`; `RefUpdate` is inline-only in ref logs. | [`layout.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/foundation/layout.rs), [`object_store.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/object_store.rs), [`refs/container.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/container.rs) |
| Ref storage keys are SHA-256 hex digests of human-readable ref names, shared by the pointer index, the log container, and per-ref lock files. | [`layout.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/foundation/layout.rs), [`refs.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs.rs) |
| The ref-pointer index is a shared, append-only, last-entry-wins container holding every ref's own current-pointer entry (name, RefState id, storage key). | [`refs/pointer_index.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/pointer_index.rs), [`refs.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs.rs), [data model](./data-model.md) |
| The ref-log container is a shared, append-only sequence holding every ref's own signed RefUpdate envelopes, interleaved, with frame magic, checksums, and per-ref replay semantics. | [`refs/container.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs/container.rs), [`refs.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/refs.rs), [durability and crash recovery](./durability-recovery.md) |
| `init` creates the default active WAL (`queue.wal`) and active ref metadata (`ref-name`) empty; their contents are runtime active-session state. | [`active.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/commit_boundary/active.rs), [`wal.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/wal.rs), [durability and crash recovery](./durability-recovery.md) |
| Trust policy and maintainer public-key files are written by the trust command and define current repository-local MAINTAINER trust. | [`trust.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/trust.rs), [`layout.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/foundation/layout.rs), [security and signing setup](../guide/security-setup.md) |
| Verification checks object placement, ref pointer/log consistency, active WAL state, and publication trust within current limits. | [`verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/verify.rs), [integrity and recovery diagnostics](./integrity-recovery.md), [trust and threat model](./trust-threat-model.md) |
| `cache/` is initialized but not a root of trust; `quarantine/` is retired and not initialized, and `gc/` is not an initialized directory. | [`layout.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/foundation/layout.rs), [DC-31](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-31-REPOSITORY-LAYOUT-AUTHORITY-REFERENCE.md) |
| The received-ref index is a shared, append-only, last-entry-wins container for imported `remotes/<name>` pointers, kept apart from the ref-pointer index because an imported RefState's own embedded ref name can never agree with a locally renamed pointer. | [`received.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/received.rs), [`received_index.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/received/received_index.rs) |
| Three containers (ref-pointer index, received-ref index, trust policy) each have a generation log naming which slot is live, defaulting to `a` when empty *and slot `b` itself holds no data* -- an empty log over a non-empty slot `b` deduces the live slot by testing both directions (is either slot a compaction of some earlier point in the other's own history, or did the other take real writes after a full compaction of it; handoff 165), warning (`verify`/`doctor`) rather than refusing when one direction decides it; when neither or both directions hold with disagreeing folds, the state is genuinely ambiguous (proven by command-built cases with byte-identical slots and opposite answers) and refuses with its own typed error, naming `prikk compact --received-index|--trust-policy --keep-slot a|b --plan-only` first, to see both slots and choose, then a whole-`.prikk/` backup; for the pointer index (no `--keep-slot`), the rebuild; a restore refuses outright in either state, being a deliberate writer; `prikk compact` reads the live slot, writes the reduced set to the other slot durably, then appends a generation record naming it live -- for the received index and the trust policy container, when the live slot it read was itself deduced, it first saves the slot it is about to overwrite, and the generation log, as one recovery run, both saves landing before either file is written; for the ref pointer index, `compact --pointer-index` instead refuses outright in the deduced state and names the rebuild, which needs no such save at all; `--plan-only` performs the same read with no write. Object containers and the ref log allocate an unused `b` slot and never compact; the trust key container has no slot pair at all. | [`generation.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/foundation/generation.rs), [`compact.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/compact.rs), [`lock.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/lock.rs) |

## Provenance

This reference implements DC-31 as a documentation-only extension of the DC-24 current-state reference
series. It adds no code, schema, CLI behavior, repository behavior, trust behavior, verification
behavior, repair behavior, or repository-format stability guarantee.

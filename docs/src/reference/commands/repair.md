# Commands: Check and repair

## `verify`

```sh
prikk verify [path] [--stop-on-first-error] [--format json]
```

`verify` checks the whole repository: objects, refs, the queue, and the publication trust of what is sealed. It exits `0` when nothing blocks and `1` when something does.

### What `verify` does

What it checks, and what it does not prove, is in [Integrity](../integrity-recovery.md#verify-scope). For each kind of finding it fails on, it prints a `way out [<finding>]: …` line, the sentence `doctor` gives for the same finding.

`verify` changes no history. It writes one cache, the replay-verified record (`.prikk/cache/replay-verified-blocks.v1`), without taking the writer lock; `verify` rebuilds it when it is lost.

There is no severity in `verify`: `blocking` (for a ref publication) and `verdict.ok` are its decisions.

#### Received history signed by a key this repository has not adopted

This is information, not a failure. `verify` prints, only when there is some, `received history signed by unadopted keys: N`, one `received-unadopted [PRIKK-TRUST-RECEIVED-UNADOPTED]` line for each object and signing key, and the `prikk trust maintainer add` line that adopts the key. `doctor` prints each as an `info`. A report whose only trust findings are these exits `0`.

The rule is one: an object that only `remotes/` refs reach, signed only by unadopted keys. Anything an open local ref reaches stays a failure: a branch or a tag at that block makes its `publication-trust` finding a failure again, and deleting that local ref makes it information again. What only closed branches reach is noted as set aside, in `closed_branch_set_aside[]`. An object with no maintainer signature, or signed by an adopted key whose signature does not verify, is a failure wherever it is reached.

A block or ref state stored more than once (a later record carries the signatures of the earlier, which is how a signature that arrived later is merged in) is judged at its latest record, the one every reader sees. An earlier record that the later one replaced is not a finding, and a bad signature under an adopted key that the earlier record held is still reported, because the later record holds it too.

`archive verify` says *not checked: MAINTAINER key \<id\> is not carried by this archive*; it has no `remotes/` side to classify.

### Options of `verify`

| option | meaning | default |
|---|---|---|
| `path` | the repository | the current directory |
| `--stop-on-first-error` | stop the walk at the first stage that fails; each later stage is reported as not attempted (`halted` in JSON) | every stage runs |
| `--format json` | print `verify-report-v1` | text |

### Output of `verify`

```text
verified repository: …
active sessions: 1 total, 1 covered by sealed-history verification (default only, by construction -- see `prikk doctor` for the rest)
verification stages: 17
stage objects: evaluated
…
stage appended-file-tails: evaluated
object items: 8 scanned, 0 failed
unverifiable author signatures: 0
…
sealed blocks: 2
sealed-block d8b76775ffe09203c88cde164be45ab7ec43f34bf107339ddfce99c182ef6498: ed25519-b1f205c41c0a7e8c
sealed-block 1b33ae1bdbfabffb04fbcadba37d65d63360396d85699c3615e9f08f2bd173dc: ed25519-b1f205c41c0a7e8c
…
```

Exit `0`: the verdict is ok. Exit `1`: it is not. A ref publication still in flight, received history of unadopted keys, a path collision in sealed history and every warning leave the exit at `0`.

`--format json` prints `verify-report-v1`. Its fields, and the closed sets of their values, are in [JSON](../json.md#verify-report-v1). Where a text line has a field, this table says which:

| text | JSON field |
|---|---|
| `object items: N scanned, M failed` | `object_items`, `failed_objects[]` |
| `unverifiable author signatures: N` | `unverifiable_author_signatures` |
| `sealed blocks: N` and a `sealed-block` line each | `block_seals[]` |
| a `publication-trust [code]` line | `publication_trust_issues[]` |
| `received history signed by unadopted keys: N` | `received_unadopted[]` |
| a `way out [<finding>]` line | `ways_out[]` |
| `ref publication issues: N` | `ref_publication_issues[]` |
| a `warning:` line, a `signature-envelope` line | `warning_counts` |
| a `trailing partial … bytes` line that is not `0` | `trailing_partial_bytes[]` |

#### What a few fields mean beyond their rows

- `failed_objects[].class` is `corrupt`, or `outside-version-rule` for a path this version's own rule refuses, which a newer prikk may have written: [not damage](../commands.md#a-path-this-version-does-not-accept).
- `unverifiable_author_signatures` counts the patches whose author key id has no recorded key material. It is not a failure.
- `publication_trust_issues[].outcome` is `unverifiable` (the key is not adopted here), `invalid` (the key is adopted and the signature does not verify: a forgery, or another maintainer using the same key id) or `unsigned` (the object has no maintainer signature at all; its `key_id` is `null`). `bundle preview`'s `sealed_by_signatures` uses the first two, and `sound`; `unsigned` appears only here. An issue about no object (an unreadable trust policy) has `null` object fields.
- `sealed_path_collisions[].blocks` counts tips, not every block that holds the pair. A tip is a reached block that no other block derives its state from: the state `extract`, `checkout` and `branch switch` would write. Renaming one path and sealing again clears the warning for every tip it changes, so that is the number the way out acts on. An earlier block of a branch that has renamed one of the paths is history and is not counted. `block_id` is the first such tip. The warning never fails `verify`.

#### `block_seals`

One entry for each sealed block whose publication trust was checked and that committed state reaches (an unreached block is in `unreached_objects`). A block stored twice is one entry, the latest record's.

- `sealed_by` holds the maintainer key ids the block records, as recorded and never as trusted. It is the same field, from the same function, as `log --format json`'s `sealed_by`, so the two cannot differ, and it reads the same before and after `trust maintainer remove`. *How many of these blocks did key K seal* is a count over `sealed_by`, answerable before a removal and after it.
- `trusted_by` is the one adopted key whose signature verified, or `null`. The `sealed-block` lines of the text are the blocks where it is not `null`.
- The list is whole when `stages` reports `objects` as `evaluated` and `failed_objects` is empty: it then holds every sealed block that committed state reaches. A damaged block is named in `failed_objects` and is not in the list, so a shorter list beside a non-empty `failed_objects` is that damage, not a missing seal.

`log` and `verify` list the block's maintainer signatures. `bundle preview` lists those of the delivered tip's RefState. They are different objects and can differ: when another signer's copy of a stored block arrives, it is merged as one superseding record that carries the union of both signature sets, and the local RefState gains nothing.

## `doctor`

```sh
prikk doctor [path] [--format json]
prikk doctor [path] --repair-wal-tail
prikk doctor [path] --repair-index
prikk doctor [path] --repair-pointer-index-tail
prikk doctor [path] --repair-tails [--plan-only]
prikk doctor [path] --unaccept-all [--plan-only]
prikk doctor [path] --repair-main-ref
prikk doctor [path] --rebuild-pointer-index [--plan-only]
prikk doctor [path] --rebuild-caches [--plan-only]
prikk doctor [path] --remove-ref-candidates [--plan-only]
prikk doctor [path] --remove-stale-temps [--plan-only] [--force]
prikk doctor [path] --discard-damaged-commits [--plan-only]
prikk doctor [path] --restore-queue-target --ref <ref> [--not-current-branch] [--plan-only]
prikk doctor [path] --recovery-list
prikk doctor [path] --recovery-restore <run id> [--plan-only]
prikk doctor [path] --recovery-clear [--plan-only]
prikk doctor [path] --cancel-import <id> [--plan-only]
```

`doctor` runs `verify` and adds to each finding a code, a severity and a recommendation. A repair flag makes one repair, and only when you ask for it.

### What `doctor` does

Plain `doctor` repairs nothing. The issue codes, their severities and what each recommends are in the [Doctor Issue Catalog](../integrity-recovery.md#doctor-issue-catalog); the repair boundary is in [Doctor Repair Boundary](../integrity-recovery.md#doctor-repair-boundary). Each repair that removes or overwrites bytes saves them in the recovery log first, except where a section below says it saves nothing.

Every repair and recovery flag runs alone. Only `--plan-only` (where the flag has a plan), `--force` with `--remove-stale-temps`, and `--ref` and `--not-current-branch` with `--restore-queue-target` go with one. The exception is `--repair-wal-tail`, `--repair-index` and `--repair-pointer-index-tail`, which may be given together.

#### The repairs `doctor` can make

Each row is one flag that changes the repository, or, for `--repair-main-ref`, one that is recognized and always refused. The way each works is in [Doctor Repair Boundary](../integrity-recovery.md#doctor-repair-boundary); the five longest are below the table.

<!-- doctor-repairs:begin -->
| flag | what it repairs | what it refuses |
|---|---|---|
| `--repair-wal-tail` | Truncates an incomplete final record from the WAL of the default session and of each other active session. | A repository-wide error; a session that has its own error is skipped. |
| `--repair-index` | Rebuilds the object index from the containers, under the object-store lock. Container bytes are never touched. | No precondition of its own. It exits `1` when the old index names an id the containers cannot give back; that id is saved in the recovery log. |
| `--repair-pointer-index-tail` | Truncates an incomplete final pointer-index record, saving it first. | A damaged entry: `--rebuild-pointer-index` re-derives the index from the ref log, after `prikk ref complete <ref>` where a pointer lead is completable. |
| `--repair-tails` | Truncates the incomplete final bytes of every file listed [below](#--repair-tails), saving them first. | Interior damage in any of them, the same way with or without `--plan-only`; nothing is truncated anywhere. |
| `--rebuild-pointer-index` | Re-derives the ref pointer index from the ref log; writes when a ref's state changes or the live slot holds a damaged record, and says how many it leaves out. A restore undoes the switch byte for byte. | A completable lead, a damaged ref log, a torn tail in the ref log or its generation log. |
| `--rebuild-caches` | Rebuilds the commit-index and the lifecycle-state cache; removes a damaged trusted-history cache. | Something at the trusted-history path that prikk did not write, or could not inspect. |
| `--remove-ref-candidates` | Removes the files left in `.prikk/refs/tmp`. | A running publisher of a ref a candidate names; a non-file that is not an empty directory. |
| `--remove-stale-temps` | Removes the temporary files an atomic replace left behind, whose writer is judged gone. | A running holder of the active lock (it never waits). Without `--force`, a temporary whose writer cannot be judged stays. |
| `--unaccept-all` | Replaces a log of work taken back that is missing or damaged inside. | A sound log, an incomplete record at the end of the log, a format below 12. |
| `--discard-damaged-commits` | Removes an acknowledged commit the active WAL no longer holds soundly, or declares it lost. | Anything else. |
| `--restore-queue-target --ref <ref>` | Gives a queued commit that has no owner its ref back. The ref always comes from you, never from the witness. | Without a witness, a ref that is not your current branch, unless `--not-current-branch` is given. |
| `--cancel-import <id>` | Cancels an interrupted `archive import`: saves the bytes it appended and cuts every container it touched back to its own starting length. It also removes the stale temporary file of a killed cache write under `.prikk` (a live writer's is kept) and says how many. | An id for which no import is present. |
| `--recovery-restore <run id>` | Undoes one repair run, its steps in reverse order. | A run unless every file still holds what the run left. |
| `--recovery-clear` | Removes every saved entry of the recovery log, permanently. | Nothing of its own. |
| `--repair-main-ref` | Nothing. | Always: `--repair-main-ref has no implemented repair; doctor cannot reconstruct a missing heads/main ref`. |
<!-- doctor-repairs:end -->

#### `--repair-tails`

`doctor --repair-tails [--plan-only]` truncates the incomplete final bytes of every file in the list below, saving them first. `prikk doctor --repair-tails --plan-only` prints one line for each file, in this order, labelled as here (a line reads `nothing to repair` where the file has no incomplete final bytes). It refuses while any ref's pointer leads its log: `prikk ref complete <ref>` completes that publication first, and removes the incomplete end behind the pointer itself ([Troubleshooting](../../guide/troubleshooting.md#after-a-command-that-writes-a-branch-was-stopped)).

<!-- doctor-tail-files:begin -->
- `WAL`: the queue of commits waiting for `seal`.
- `pointer index`: where each ref points.
- `trust keys`: the adopted maintainer keys.
- `trust policy`: the snapshots of the adopted maintainer set.
- `author keys`: the author keys recorded on first sight.
- `received index`: the received refs.
- `pointer index generation log`: which slot of the pointer index is live.
- `received index generation log`: which slot of the received index is live.
- `trust policy generation log`: which slot of the trust policy is live.
- `ref log`: the signed record of every ref publication.
- `trust chain`: the record of trust changes (format 9 and later).
- `trust witness`: one record beside each record of the chain.
- `trust anchor`: a second witness outside `trust/` (format 10 and later).
- `unaccepted log`: the log of work taken back (format 12).
<!-- doctor-tail-files:end -->

The object containers are not in the list: a tail in one is reported, not repaired.

#### `--remove-ref-candidates`

Removes the files left in `.prikk/refs/tmp`, saving each in the recovery log first. They are ref pointer candidates; no version of prikk writes one any more. It refuses at a running publisher of a ref a candidate names (it never waits), and at a non-file in the directory. `--plan-only` prints each file, what it is and its size, and writes nothing; a repeat prints `no ref pointer candidate remains`.

It also removes an empty directory in `refs/tmp` (nothing is saved for it). A directory that holds something, a symbolic link or anything else makes it refuse, naming the entry: prikk never wrote it, so no prikk command removes it. `prikk doctor --recovery-restore <run>` recreates a removed file where nothing is.

#### `--remove-stale-temps`

Removes the temporary files an atomic replace left behind. `commit`, `seal`, `verify`, `init`, `format upgrade` and `doctor --rebuild-caches` write a file whole beside its destination (`<file>.tmp.<pid>.<writer token>.<random>`, in `.prikk/`, `.prikk/cache/` and `.prikk/containers/`) and rename it over the destination; a command killed in between leaves the copy. The destination holds the real bytes, so removing a temporary loses nothing, and the verb saves nothing and writes no recovery-log entry.

A temporary is removed only when its name proves it was made on this machine and the pid in it is not running. The token in the name is a hash of the machine identity and the pid namespace the lock judge reads, never the identity itself. The judgement is made again, under the lock, just before each removal: a pid that is running, a reused one included, keeps the file. `--plan-only` lists what would be removed. `verify` prints one `warning:` line per such file (nothing at zero), and `temp_files.stale` in JSON.

A temporary whose writer cannot be judged (a name with no writer token, [as older releases wrote it](../release-compatibility.md#what-older-releases-left); another machine's; another pid namespace's) is listed as such (`temp_files.unjudgeable`, with its reason) and removed only with `--force`, which is a person's decision, as for `unlock`. A machine may run the verb without `--force`; with it, the verb is not one a machine runs.

The worktree's own leftovers. A worktree write that is stopped (`bundle import --adopt`, `archive import --adopt`, `branch switch`, a checkout) leaves `<file>.tmp.<pid>.<writer token>.<random>` beside the file it was to replace. The verb lists the ones beside a file the current branch tracks or the recorded baseline names, by the file's path in the worktree. It removes one only when its name proves it was made on this machine by a pid that is not running. A worktree temporary whose writer cannot be judged is listed (`kept`, with the reason) and never removed, `--force` included: the worktree's files are yours, so you delete it. Nothing is saved when one is removed: it is a copy of bytes the repository holds.

A name the repository itself tracks is a file, not a leftover. A stopped `branch switch` whose target branch adds a file that neither the current branch nor the baseline names leaves its temporary beside a file nothing tracks yet, which the verb does not list; `worktree-status` and `commit` still name and refuse it, and you delete it. `worktree-status` names an untracked file of that shape: its line says the file is a temporary a stopped write left, and which file it was writing, with the `[refused: …]` that `commit` raises for it.

No prikk command deletes key material: a `setup` or `key generate` that stopped may leave `<seed>.tmp.<pid>.<nanos>` beside a key, which `key status` lists as the user's to remove.

#### `--rebuild-caches`

Rebuilds every derived cache that has a divergence check, and removes a damaged trusted-history cache. The two it rebuilds are `.prikk/cache/commit-index.v2` and `.prikk/cache/lifecycle-state.v1`. Both only save `commit` work and hold no history, so the verb writes no recovery-log entry. It names each cache and the count it read:

- the commit-index is rebuilt from the worktree: every file `commit` would scan is read once (the current branch's baseline decides each file's kind) and a correct index is written. A file written too recently to trust, changed while being read, or holding content `commit` refuses is read but left out;
- the lifecycle-state cache is rebuilt by a full replay of the current branch's lineage from scratch, never an incremental step and never the old cache, and written with its step count reset. It prints how many blocks it replayed and how many nodes it wrote. A branch with no published history has nothing to cache; the verb says so and leaves the file alone;
- the trusted-history cache (`.prikk/cache/trusted-history.v1`) is removed when `doctor` would note it damaged, and the verb says so (`trusted-history cache: damaged; removed: …`; `--plan-only` says `would be removed`). The next write judges the history once and keeps it again. It is not rebuilt here: the judgement belongs to a write.

Something at the trusted-history path that prikk did not write (a directory, a symbolic link) refuses the verb, plan and run alike, before anything is written, and is never removed. So does an entry prikk could not inspect (its kind, or the file, could not be read: permissions): *… could not be inspected (…), and prikk does not remove what it cannot tell is its own: …; nothing was removed or written*.

A run takes the active lock `commit` takes, so a `commit` running meanwhile fails with `lock conflict` instead of racing it. `--plan-only` takes no lock, counts what it would read (files; blocks) and writes nothing. `verify` and `doctor` name the verb when they find either divergence. A commit-index entry `commit` would trust fails both; one it reads again is a warning in both. For the lifecycle cache they say *before your next commit*, because `commit` trusts that cache for an incremental step (a full replay replaces it only at a fixed interval), so a divergent one can make the next commits wrong. `doctor`'s severity stays a warning, so no repair is blocked.

#### `--unaccept-all`

`doctor --unaccept-all [--plan-only]` (format 12) is the way out of a log of work taken back that is missing or damaged inside. A log that is missing at format 12 is damage, never *nothing was taken back*. Every command that must know what was taken back (`sync pending`, `sync seal --claim`, `sync accept`, `sync unaccept`, `archive export`) refuses over it, naming this command. `verify` runs every other stage, names the log and exits `1`. `show` goes on and says it is not known whether an accepted patch is still accepted. `commit`, `seal`, `log` and `bundle` do not read the log.

`--plan-only` lists the claims and patches and writes nothing. The run sets the damaged file aside (kept, and named) and writes a new log in one replacement that takes back every held claim that names a patch no block holds (one such patch is enough). It says what that costs: *accepted work that you still wanted is no longer pending either. Accept an artifact that carries it again to have it back.*

It refuses over a log that is sound, naming `prikk sync unaccept`. It refuses over an incomplete record at the end of the log, naming `prikk doctor --repair-tails`: that removes the incomplete bytes, saving them first, and loses nothing that was taken back. Below format 12 there is no log, and it says so.

### Options of `doctor`

The repair flags are in [the table above](#the-repairs-doctor-can-make). The others:

| option | meaning | default |
|---|---|---|
| `path` | the repository | the current directory |
| `--format json` | print `doctor-report-v1`; plain `doctor` only | text |
| `--plan-only` | print what a repair would do and write nothing; accepted with `--rebuild-pointer-index`, `--rebuild-caches`, `--remove-ref-candidates`, `--remove-stale-temps`, `--unaccept-all`, `--discard-damaged-commits`, `--restore-queue-target`, `--repair-tails`, `--recovery-restore`, `--recovery-clear` and `--cancel-import` | the repair runs |
| `--force` | with `--remove-stale-temps`: also remove a temporary whose writer cannot be judged | off |
| `--ref <ref>` | with `--restore-queue-target`: the ref to give back | none; required there |
| `--not-current-branch` | with `--restore-queue-target`: allow a ref that is not your current branch | off |
| `--recovery-list` | list the saved entries, grouped by the repair run that wrote them; writes nothing | none |

### What `doctor` refuses

| the line says | exit | way out |
|---|---|---|
| ``doctor --format json is for plain `doctor`; …`` (with a repair or recovery flag) | `2` | Leave out the flag: the output of a repair stays text. |
| `… cannot be combined with another repair flag -- …` | `2` | Run each repair alone. |
| `doctor --force is only accepted with --remove-stale-temps` | `2` | Leave out `--force`. |
| `--plan-only is only accepted alongside …`, `--plan-only is not accepted with --recovery-list` | `2` | `--recovery-restore <id> --plan-only` says whether an entry can be restored. |
| `--restore-queue-target requires --ref <ref>`; `--ref` or `--not-current-branch` without it | `2` | Give the flags together. |
| `lock conflict:` at a running holder of the lock a repair needs | `1` | Repairs never wait; run it again when the holder is done. |
| what a repair refuses | `1` | The table above, and the section of that repair. |

### Output of `doctor`

The text is the `verify` report ([above](#output-of-verify)), then one block for each issue with its severity, code, message and recommendation, then a summary:

```text
doctor repository: …
verified repository: …
…
info [PRIKK-DOCTOR-VERIFY-OK]: repository structural verification scan completed
  recommendation: review the remaining diagnostics before deciding whether action is required
issue summary: errors=0, warnings=0, info=1
```

The exit code is `1` when `doctor` reports an error, and `0` otherwise. A repair run prints what it did or, with `--plan-only`, what it would do, and ends with `plan only -- nothing written`:

```text
doctor repository: …
WAL: nothing to repair
pointer index: nothing to repair
…
unaccepted log: nothing to repair
plan only -- nothing written
```

`--format json` prints `doctor-report-v1`: the whole `verify-report-v1` under `verify`, `issues[]` with a typed `repair`, and `summary`. The fields, the closed sets and the repairs a machine may run are in [JSON](../json.md#doctor-report-v1). The output of a repair or recovery mode stays text.

## `unlock`

```sh
prikk unlock [--format json]
prikk unlock --pid <pid> [--yes]
prikk unlock --lock <path> [--yes] [--force]
```

`unlock` lists the locks a repository holds and clears a stale one. It never decides on its own that a lock is stale: you confirm that the holder is gone.

### What `unlock` does

With no option it lists every held lock and clears nothing: the path, the kind, the recorded pid and start time, and the liveness of the process that took the lock. Liveness is advisory: *does not appear to be running* and *unknown* are not proof it is safe to clear a lock. The three words are defined at [What the three liveness words mean](../concurrency-locking.md#what-the-three-liveness-words-mean). It opens a repository whose format marker is lost, because a `format upgrade` that was killed leaves its lock there.

`--lock <path>` prints one lock and clears it after a typed `yes`, or at once with `--yes`. `--yes`, and a typed `yes`, clear a lock only when its holder *does not appear to be running*. A holder that *appears running*, and one whose liveness is *unknown*, are refused whatever either says, before anything is asked. Only `--force` clears those, without asking, at the risk of corrupting what that process is writing.

`--pid <pid>` clears every lock one stopped process left: a killed `bundle import --adopt` leaves five or six, with one recorded pid. When the listing sees such a group it prints the command (*5 of these were left by one process (recorded pid 90024): `prikk unlock --pid 90024` …*). The command lists the locks it will clear, asks once (a typed `yes`, or `--yes`), and reads each lock again as it removes it. A lock is cleared only if it still records the same pid and start time and its holder still reads *does not appear to be running*. A lock that a new process has taken again stays, and the command exits `1` and says which.

`--pid` is not a wider `--force`. If any lock of that pid *appears running* or is *unknown*, or the locks record more than one start time (a pid used again), nothing is cleared, and the refusal names the lock.

### Options of `unlock`

| option | meaning | default |
|---|---|---|
| `--format json` | print the listing as `unlock-listing-v1`; the listing only | text |
| `--lock <path>` | clear one lock, by the path the listing prints | list |
| `--pid <pid>` | clear every lock that records this pid | list |
| `--yes` | do not ask; clears only a holder that does not appear to be running | ask |
| `--force` | with `--lock`: clear a lock whose holder appears running or is unknown, without asking | off |

### What `unlock` refuses

| the line says | exit | way out |
|---|---|---|
| `precondition not met: the process that took <path> appears running (pid …, start time …) -- refusing to clear its lock. --yes does not clear a lock whose holder appears running. …` | `1` | Wait for the holder, or confirm it is gone and use `--force`. |
| `precondition not met: whether the process that took <path> is still running cannot be established (<reason>) -- refusing to clear its lock. …` | `1` | Confirm that no prikk process is using the repository, then `--force`. |
| `precondition not met: … refusing to clear any lock of pid <pid>; nothing was cleared. …` (`--pid`, a lock that appears running or is unknown) | `1` | Clear one lock at a time with `--lock <path> --force`, after you confirm. |
| `precondition not met: the locks that record pid <pid> record more than one start time …` | `1` | Clear each by `--lock <path>` after confirming its holder is gone. |
| `no held lock at <path> …`, `no held lock records pid <pid> …` | `1` | Run `prikk unlock` to list what is held. |
| `lock not cleared: confirmation was not given`, `locks not cleared: confirmation was not given` (no `yes`, or no terminal) | `1` | Type `yes`, or pass `--yes`. |
| `<n> of <m> lock(s) were not cleared …` (`--pid`; a lock changed hands) | `1` | Run `prikk unlock` to list what is held now. |
| `unlock --format json is the listing; --lock, --yes and --force clear a lock and stay text` | `2` | Leave out the flag. |
| `unlock --pid clears every lock one stopped process left; it takes --yes, and not --lock, --force or --format …` | `2` | Leave out the flag. |
| `unlock --pid takes the recorded pid the listing shows (a number), not …`, an unknown option | `2` | Fix the call. |

### Output of `unlock`

```text
/path/to/repo/.prikk/active/default/active.lock
  kind: active
  recorded pid: 999999
  recorded start: 12345
  liveness: does not appear to be running: no process has the recorded pid; not proof it is safe to clear

liveness is advisory only: …
```

A lock that is cleared prints `cleared: <path>`. With nothing held, the line is `no locks currently held`.

`--format json` prints `unlock-listing-v1`, the listing only. The fields, the closed sets and the rule for `path` are in [JSON](../json.md#unlock-listing-v1).

## `compact`

```sh
prikk compact --pointer-index|--received-index|--trust-policy|--all [--plan-only]
prikk compact --trust-policy|--received-index --keep-slot a|b [--plan-only]
```

`compact` drops the stale records of the three containers that keep two slots. It never runs by itself.

### What `compact` does

The ref pointer index, the received index and the trust policy container each collect entries that a newer one supersedes. A real run reads the live slot, keeps only what is current (the last entry for each key in the two indexes, the last snapshot in the trust policy), writes that to the other slot, makes it durable, and only then appends the generation record that names the new slot live. A stop before that record leaves the earlier slot authoritative, so a repeat is safe. The slot pairs and generation logs are in [Repository Layout](../repository-layout.md#compaction).

A run holds only the lock of the container it compacts ([Locking](../concurrency-locking.md#container-locking-and-compaction)). With `--all`, the three are done in the order pointer index, received index, trust policy, and every one is checked before any is compacted. `--plan-only` writes nothing.

`--keep-slot a|b` is for a generation log that is lost and whose two slots fit two different histories: prikk then refuses to choose, and `verify` and `doctor` name this command. It prints each slot's entry count and folded state, which slot the content deduces, or that it is ambiguous; then, unless `--plan-only`, it treats your slot as live and compacts it into the other, saving what it overwrites and the generation log first, as one recovery run.

### Options of `compact`

| option | meaning | default |
|---|---|---|
| `--pointer-index` | compact the ref pointer index | none |
| `--received-index` | compact the received index | none |
| `--trust-policy` | compact the trust policy container | none |
| `--all` | the three above | none |
| `--plan-only` | report what a run would reclaim and write nothing | the run writes |
| `--keep-slot a\|b` | choose the slot to keep as live when the generation log is lost; one of `--trust-policy` or `--received-index` | none |

### What `compact` refuses

| the line says | exit | way out |
|---|---|---|
| `compact requires a target: …` | `2` | Give a target flag. |
| `compact --all cannot be combined with another target flag`, `duplicate <flag> flag` | `2` | Give `--all` alone, or each target once. |
| `compact --keep-slot requires exactly one container -- --trust-policy or --received-index` | `2` | Name one container. |
| ``compact --keep-slot does not apply to --pointer-index; run `prikk doctor --rebuild-pointer-index --plan-only` instead …`` | `2` | The ref log decides, not either slot: `doctor --rebuild-pointer-index`. |
| `compact --keep-slot expects a or b, not <x>` | `2` | Give `a` or `b`. |
| ``precondition not met: the generation log names slot <x>; `--keep-slot` is only for a lost log -- run plain `prikk compact --<container>` `` | `1` | Run it without `--keep-slot`. |
| a torn tail or damage in a container the run would write | `1` | `prikk doctor --repair-tails`, then `compact` again. A `--plan-only` run is not refused. |
| `--pointer-index` where the generation log names no live slot and the slot was deduced | `1` | `prikk doctor --rebuild-pointer-index --plan-only`, then the rebuild. |
| `lock conflict:` | `1` | `compact` never waits: run it again when the holder is done. |

### Output of `compact`

```text
pointer-index: 1 would reclaim (2 -> 1 live records)
received-index: 0 would reclaim (0 -> 0 live records)
trust-policy: 0 would reclaim (1 -> 1 live records)
```

A real run says `reclaimed` where this says `would reclaim`. `--keep-slot` prints the two slots, the slot prikk deduced (or *ambiguous: prikk will not choose*) and `kept slot a's state: compacted into slot b, which is now live (<n> record(s)); slot b's previous bytes and the generation log were saved first (run <id>)`. There is no JSON form.

## `format`

```sh
prikk format upgrade [path] [--to 11|12]
prikk format show [path] [--format json]
```

`format show` prints a repository's format and writes nothing. `format upgrade` moves a repository to a newer format: explicit, verified, in place and one way. Which release made which format, and what each adds, is in [Repository Format Transitions](../release-compatibility.md#repository-format-transitions).

### What `format upgrade` does

A repository may be of any format from 6 to 12. A plain `prikk format upgrade` moves a repository of 6, 7, 8 or 9 to 10, the default format `init` makes (`init --repository-format 8` or `9` makes an earlier one: [`init`](start.md#init)). `--to 11` moves a repository of 6 to 10 to format 11, and `--to 12` one of 6 to 11 to format 12. A plain `format upgrade` stops at 10, and nothing else moves a repository to 11 or 12: `init` and `setup` make 10 and keep an 11 or a 12 they find. On a repository already at or above the target it says `repository format: already <n>; nothing changed` and exits `0`.

The upgrade takes the writer lock, runs the same verification as `prikk verify`, and refuses, changing nothing, unless `verify` would exit `0`. It then writes, in this order:

1. it derives the trust set first, so a broken chain or witness is refused and no anchor is ever made from one;
2. it completes the chain's witness if a killed trust writer left the chain one record ahead, and makes it, empty, where there is none (formats 6, 7 and 8 have none, and a format-9 repository has none until its first trust change);
3. it writes the anchor, `.prikk/anchor/trust.container`, whole through a temporary file and a rename, replacing any anchor file already there;
4. only then does it overwrite the `.prikk/FORMAT` marker in place and flush it. There is no rename: the marker is one digit and a newline before the upgrade to 10, and `10` and a newline after, so it is one three-byte write at offset 0.

A kill before the anchor's rename leaves the repository as it was. A kill after it and before the marker leaves a format-9 repository that holds an anchor file, and running the upgrade again completes it. Nothing else stored is rewritten: the upgrade writes the anchor, the witness where there is none, the marker, and the replay-verified cache its `verify` writes (`.prikk/cache/replay-verified-blocks.v1`, which `verify` rebuilds). It writes no chain record, not even the chain's container: the first trust change creates it. It is idempotent at format 10, never runs by itself and has no inverse.

An older prikk that does not know the new format refuses the repository at open, with `unsupported format version: <n>`, and says nothing else ([which releases](../release-compatibility.md#repository-format-transitions)); the repository is not damaged, and the way on is to upgrade prikk. The note the upgrade prints says so.

#### `--to 11`

Format 11 can hold a record that moves a retired key's point earlier (`trust maintainer retire --key-id K --at …` of a key that is retired already). A record that is not there changes nothing, so a repository stays readable by the same reader until the first move is written, but the marker says 11. The upgrade is one more three-byte write of the marker.

Over a lost or damaged marker, `--to 11` restores the marker and goes on to 11 in the same run, and prints both. A plain `format upgrade` stops at the restore.

`--to 11` runs the same verification as the upgrade to 10, except that it does not wait for findings of *what keys signed*: `PRIKK-TRUST-PUBLICATION-UNTRUSTED`, `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT` and `PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`. A key retired at a point it signed after leaves `verify` at `1`, and the move that contains the theft further needs this upgrade, so it must not be refused for that finding. Its line then says *upgraded from N to 11; `prikk verify` still reports findings of what keys signed: the move you need is now possible*, so an exit `0` does not read as all well.

Every other blocking condition keeps refusing `--to 11`, and nothing is written: the chain's own findings (a record that does not link or verify, a record kind this prikk does not know, an invalid policy), a lost or damaged marker (the restore's verification is the strict one), an anchor that disagrees with the chain, an interrupted ref publication, and any failure in objects, refs, the WAL or a stage. A plain upgrade to 10 waits for every finding.

#### `--to 12`

Format 12 can hold the record that retires an author key (`prikk trust author retire`) and the log of work taken back (`.prikk/unaccepted.container`, made empty before the marker moves; `prikk sync unaccept`). A record or a file that is not there changes nothing, but the marker says 12 (a log that holds a byte under a marker below 12 is a contradiction, which `prikk verify` names and `prikk format upgrade --to 12` ends, whatever the log holds), and every older prikk refuses the repository at open. There is no way back: the two commands that need format 12 say so when they refuse, the help line says so, and the upgrade says so when it is done.

`--to 12` runs `verify`'s check first, as the other upgrades do. When it is done it names what it wrote: the marker; the empty log (only where this run made it: the empty file of an upgrade that stopped is not named); the replay-verified cache; and, from a format below 10, the chain's anchor and witness (the witness only where there is none). It also names what format 12 brings, `prikk trust author retire --key-id <id>` and `prikk sync unaccept <patch-id>...`. Over a lost marker, `format upgrade` restores 12 where the log of work taken back is there or the chain holds a retirement of an author key, and says so. An upgrade that stopped between the log and the marker left a working repository of the format it had, with an empty log in it, and `format upgrade --to 12` finishes it.

**The log of work taken back is kept as it is, whatever it holds** (0.73.0): no format upgrade and no restore of a marker refuses over it, moves it or empties it. Where it still needs something when the marker is written, the last line is a `note:` naming its own way out: `prikk doctor --repair-tails` for an incomplete end (after which the last `sync unaccept` or `sync accept` may not have been done, and `prikk sync pending` shows what is pending) and `prikk doctor --unaccept-all` for damage inside. A log that holds a byte under a marker below 12 is a contradiction until then: `verify` exits `1`, and `sync pending`, `sync seal` and `archive export` refuse.

Over a lost or damaged marker a plain `format upgrade` restores the marker from what the repository holds, and says which format it chose and why: [what the restore reads](../release-compatibility.md#what-the-restore-reads).

### What `format show` does

`prikk format show [path]` opens the repository as every reader does and reads the marker. It runs no `verify`, takes no lock and writes nothing, so it is cheap enough to run before every delivery. It refuses what every reader refuses, with the same ids: a lost or damaged marker (naming `prikk format upgrade`), a number this prikk does not read, no repository.

### Options of `format`

| option | meaning | default |
|---|---|---|
| `path` | the repository | the current directory |
| `--to 11\|12` | with `upgrade`: the format to move to | 10 |
| `--format json` | with `show`: print `format-show-v1` | text |

### What `format` refuses

| the line says | exit | way out |
|---|---|---|
| ``precondition not met: refusing to upgrade the repository format: verification did not pass (<condition>); run `prikk verify`, fix what it reports, then upgrade -- nothing was changed`` | `1` | Fix what `prikk verify` reports. |
| `precondition not met:` and *no prikk repository at \<path\>* | `1` | Run it in a repository. |
| `integrity error: the format marker is lost (.prikk/FORMAT is empty): …` (`format show` and every other command) | `1` | `prikk format upgrade`. |
| `format upgrade --to takes 11 (…) or 12 (…), not "<x>"; …`, `duplicate --to flag`, `format upgrade accepts at most one path`, an unknown option | `2` | Fix the call. |
| `format requires a subcommand: …` | `2` | Give `upgrade` or `show`. |
| `format show --format does not support "<x>"` | `2` | Give `json`. |

### Output of `format`

```text
$ prikk format upgrade
repository format: upgraded from 8 to 10
note: it wrote the chain's anchor (.prikk/anchor/trust.container), the chain's witness when the repository had none, the marker and, through the verification it ran, the replay-verified cache (.prikk/cache/replay-verified-blocks.v1), and nothing else; prikk 0.62.0 and earlier refuse a format-10 repository at open, and there is no downgrade
$ prikk format show
repository format: 12
```

`--format json` of `show` prints `format-show-v1`: `{"schema_version": "format-show-v1", "format": 12, "current": 10}`. `current` is the default format, the one `init` makes (10), and not the newest format this prikk reads (12): a `format` of 11 or 12 above it is a repository this prikk reads.

See also [Release and Compatibility](../release-compatibility.md).

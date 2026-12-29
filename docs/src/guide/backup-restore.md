# Backup and Restore

`prikk bundle export`/`verify`/`import` back up and restore one ref; `prikk archive export` copies the whole
repository ([below](#a-bundle-is-one-ref)). This page is the recovery procedure: make a backup, check it later
without touching anything, and restore it — plus, just as important, what that restore does and does not
establish about the history you get back. See [Security and Signing Setup](security-setup.md) for the keys
`prikk setup` makes and the `trust maintainer add` step uses.

Work through this page with throwaway content first.

## Set up a repository to back up

If you have already worked through [the tutorial](tutorial.md), any sealed repository will do: skip to
[Make a backup](#make-a-backup). Otherwise:

```sh
prikk setup source-repo
cd source-repo
echo "hello prikk" > readme.txt
prikk commit -m "genesis"
prikk seal --allow-no-audit
```

```
initialized Prikk repository at source-repo/.prikk
trusted maintainer key: ed25519-…
adopted maintainer keys: 1
...
recorded worktree patch in active WAL
baseline ref: heads/main
patch id: ...
WAL sequence: 1
operations: 1
referenced blobs: 1
...
  create-file readme.txt
...
sealed active WAL into block
patches: 1
block id: ...
heads/main RefState: ...
...
```

`setup` makes your keys in the key directory the first time, and reuses them after that (it says which).

## Make a backup

A backup is one ref's sealed closure — the ref's own `RefState` plus every object reachable from
its target block back to genesis:

Run this from inside `source-repo`, writing the backup one level up so it survives independently
of the repository it came from:

```sh
prikk bundle export --ref heads/main --output ../backup.bundle
```

```
exported heads/main
tip block: ...
objects: 5
author key material: 1 included (continuity only, not a trust decision)
repository format: 8
tool version: ...
note: this bundle contains one ref's closure only -- other refs in the source repository, if any, are not included, and this bundle makes no claim about them
wrote ../backup.bundle
```

Running this again refuses rather than silently replacing the file:

```sh
prikk bundle export --ref heads/main --output ../backup.bundle
```

```
error: refusing to overwrite existing file at ../backup.bundle (pass --force to overwrite it intentionally)
```

Pass `--force` when overwriting is actually what you want.

## Only sealed history is backed up — this is the limit that costs the most

**`commit` records a patch in the active write-ahead log; only `seal` publishes it onto a ref.**
`bundle export` walks the ref's own published block ancestry — the active WAL is not part of that
walk. If you commit and do not seal before exporting, that commit is not in the bundle, and nothing
about the export command tells you so.

This is not a hypothetical. Still inside `source-repo`, commit again without sealing:

```sh
echo "not yet sealed" > notes.txt
prikk commit -m "notes, not yet sealed"
prikk bundle export --ref heads/main --output ../backup-after-unsealed-commit.bundle
```

```
exported heads/main
tip block: ...
objects: 5
```

**The tip block and object count are identical to the first export.** The second commit is not an
error, not a warning, and not present — the bundle is byte-for-byte a backup of the state before
that commit ever happened. Before exporting, check whether anything is queued:

```sh
prikk status
```

```
...
active WAL records: 1
trailing partial WAL bytes: 0
heads/main RefState: ...
queued patches: 1 targeting heads/main
  470f84b6 notes, not yet sealed  (1 operation)
...
```

`queued patches: 1` is the tell (since 0.71.0 each queued commit is listed under it: its short id, the first line of its message and how many operations it holds; `prikk status --format json` lists all of them). Seal first, then export — now `backup.bundle` covers both
generations:

```sh
prikk seal --allow-no-audit
prikk bundle export --ref heads/main --output ../backup.bundle --force
```

```
sealed active WAL into block
patches: 1
block id: ...
heads/main RefState: ...
...
exported heads/main
tip block: ...
objects: 9
author key material: 1 included (continuity only, not a trust decision)
repository format: 8
tool version: ...
note: this bundle contains one ref's closure only -- other refs in the source repository, if any, are not included, and this bundle makes no claim about them
wrote ../backup.bundle
```

`objects: 9` now (two RefStates, two blocks, two patches, two blobs, and the snapshot the first block carries as a checkpoint) — `--force` was necessary
because `../backup.bundle` already existed from the first export. (`repository format: 8` is what a bundle
declares for a repository of format 8, 9, 10, 11 or 12: the trust chain that formats 9 to 12 add does not travel in a bundle.)

**`archive export` is not silent about queued work.** It refuses and writes nothing, and names each session that holds some (the first line is ``error: precondition not met: export refuses: at least one active session holds queued, unsealed commits, which live only in that session's own WAL and would be silently lost from the archive -- run `prikk seal` for each named session first, then export again:``). Only `bundle export` says nothing.

## A bundle is one ref

`bundle export` takes exactly one `--ref`. A repository with several branches needs a bundle per
branch — nothing collects them for you, and the manifest's own printed note above says so in every
bundle you make, not only here.

For every ref, every object, and the trust material in one file, see
[The Archive Format](../reference/archive-format.md) instead: `prikk archive export <file>` carries
the history the repository reaches: every object a branch, a tag, a received ref, accepted work not yet sealed or the trust chain reaches, and not what nothing reaches (`prikk verify` lists those objects as `unreached`, and the export says how many it left out). **After a restore, an id of removed history reads nothing:** `prikk show <id>` refuses with `no object <id> in the object store or the active WAL; …`. Take a copy of `.prikk/` if you want what an archive leaves out. `prikk archive verify <file>` reads one back and checks structure, reference closure and every
signature against the archive's own carried key material, reporting *internally consistent*, never
*trusted*; it needs no repository and writes nothing (run inside a repository, it also says whether each
carried maintainer key is already adopted there, not adopted, or conflicting with an adopted key). A
signature by a key the archive does not carry (for instance, a received branch the source repository itself
never trusted) is named, not refused on: trust is always the receiving repository's own decision, never the
archive's. `prikk archive import <file>
[--adopt]` lands every ref the archive carries into a fresh (or existing) repository: by default
under `remotes/<ref>`, the same received-pointer shape `bundle import` already produces, or as a
real local branch under `--adopt`, when it is absent locally, signed by a key this repository has
adopted (`trust maintainer add`), and verified — every other ref still lands under `remotes/`, with
the reason named. **A tag is adopted the same way** (0.69.0): as a local tag, when its RefState and its Tag
object are signed by an adopted key and the history of the block it names passes the judgement a
branch's history does; a tag that does not pass lands under `remotes/tags/`, and the report names it and says
why. **A tag this repository already holds at the same block is *already here* (0.70.0), and so is a branch that is at the archive's tip or ahead of it** (its history already holds every state the archive's does): the report says so and writes nothing for it, where 0.69.0 kept the archive's copy as `remotes/<name>` and named a `prikk merge` that refuses (*no patches to adopt*); `bundle import --adopt` has said the same since 0.57.0 for a branch. A branch that is behind the archive, or has diverged, still lands under `remotes/` as before; a local tag at *another* block is not moved, and the archive's tag lands under `remotes/tags/` as before. A tag never makes the import refuse. (0.66.0 to 0.68.0 refused an archive that held a tag under
`--adopt`, with *RefState … is not a branch's* and nothing kept; 0.51.0 to 0.65.0 adopted it, and said *a local branch*.)

**An archive of a repository that lost a content its history needs** (a blob container cut short, say) is still an archive, and may be somebody's only backup. `archive verify` finds it
internally consistent, as before, names (0.72.0) the blob that is not in it, what needs it, and the way out (`missing content: blob <id> is needed by patch <id> …`, ten lines at most and then one that counts the rest; in JSON,
`missing_content[]`), and **exits `1`** (and `"ok": false`) with a last line saying to keep any older backup: a script that keeps the newest archive that verifies must not delete the last sound one on its account. `archive import` of it **succeeds**, says the same on stderr, and `prikk verify` of the receiving repository then fails (`snapshot of Block … names Blob … for
<path>, which is missing`) until a sound copy of the history is imported over it (`prikk archive import <a sound archive>`), after which `prikk verify` must exit `0`. `archive import --adopt`
refuses such a history before the first write, as 0.71.0 does. The old content a file delete names is not a hole and is not listed.

**An archive an older release wrote** may hold a shape this one refuses: see
[what older releases left](../reference/release-compatibility.md#what-older-releases-left), and run `archive verify`
on it before relying on it.

**A repository that holds an object over 256 MiB cannot be archived**, even when nothing reaches the object.
`archive export` refuses before it writes anything. What refuses, and the way that works, is in
[What an archive leaves out, and how to get a store without a taken-back commit](#what-an-archive-leaves-out-and-how-to-get-a-store-without-a-taken-back-commit).

**If the archive's own exported local ref and one of its own carried received pointers would land
at the same `remotes/<ref>` name** — because the source repository itself once `bundle import`ed
something for that same ref — the exporter's own ref wins the name; the colliding received pointer
is not landed, and the import's own report names it and the `RefState` it would have landed (its
objects are still imported either way). A successful `--adopt` lands the exporter's own ref as a
real local branch instead, so there is no collision at all in that case.

An adopting import also replays the adopted branch's history once after it publishes, checking that each Block's recorded state root is what its patches produce, and records what it confirmed in the same record `prikk verify` writes; that is why the next `commit` or `extract` does not replay the whole history, and it costs one more read of the content at import time. If a Block does not replay, the import still succeeds and prints one line naming the Block and `prikk verify`. A history landed under `remotes/` is not replayed and records nothing; `prikk verify` records it.

**If the archive file changes while `archive import` is reading it** (a file on a share that another program writes, a restore running beside it), the import does not write what it did not check. Everything it reads after its check is tied to what the check read; a change is refused, naming the section (*the archive changed while it was being imported: its patch container is not what the check read … nothing was kept of this import*), exit `1`, and the import cuts itself back before it exits: the repository is as it was, nothing is left for `doctor` to name, and the next command works. The cut-back saves the bytes it cuts to the recovery log first, as `doctor --cancel-import` does. A change in a section the import had already read to its end is not seen, and cannot matter: what was written is what was checked. Run the import again on a file that is no longer changing. A **retried** import that is refused this way, after an earlier run was killed with the branch already published, cuts that branch away **and removes the files the earlier run wrote**, as `doctor --cancel-import` does, and says so. If you changed one of those files since, it does not cut: it says the import is still unfinished and names both ways on (run the same import again, or `--cancel-import`, which keeps the file you changed).

**If `archive import` is killed or lost partway through**, `prikk doctor` names it
(`PRIKK-DOCTOR-INTERRUPTED-IMPORT`) and its id, with two ways out: run the same import again (it
resumes from wherever it stopped, including a branch it had published only part of the way: it takes that branch as its own and publishes the rest), or `prikk doctor --cancel-import <id>` to restore the repository
to what it was before the import ever started: it unpublishes the branches the import published and
removes the files it wrote into the worktree, if you have not changed them. A file you changed since
is kept and named (it is an untracked file then), and so is a file that was there before the import
with the archive's own bytes; `--plan-only` lists what it would remove and what it would keep. If the process was killed outright — a real
`SIGKILL`, a lost machine, not a command that returned an error on its own — its lock files are
still on disk (nothing steals a lock automatically: see [Stale Locks and Manual Cleanup](../reference/concurrency-locking.md#stale-locks-and-manual-cleanup)), and `doctor`'s
own message says so, naming `prikk unlock` *first*, ahead of resume or cancel. The sequence is
always the same order: `prikk doctor` to see what is true, `prikk unlock --lock <path>` for each
lock it (or `prikk unlock` on its own) lists, if any are present, and only then the same import
again, or `--cancel-import`.

What the two ways out do, and say:
- **A resumed import that refuses** after it had published and written (a file changed under it, or a landing that would be refused) cuts the branch and its files back and says so (*the import had published and written before, and the cut removed it*). Where you changed one of the files it wrote, it does **not** cut: *the import was not cut back, and it is still unfinished*, exit `1`, the journal stays, and while it does `branch switch` refuses too. The ways on: `prikk doctor --cancel-import <id>` (it keeps what you changed and names it); or put each changed file back as the import wrote it and run the same import again (it resumes); or move the changed files aside and run the same import again, which cuts the import back (exit `1`, nothing kept), and then once more, which imports.
- **A resumed `--adopt` import of a branch left part-way published** ends *adopted as a local branch*, with the rest of the chain published, the files written and the switch marker cleared (0.67.0 and 0.68.0 said *heads/main: landed as remotes/heads/main (not adopted -- a local branch heads/main already exists …)* and landed the whole history as `remotes/…`).
- **Both ways out remove the stale temporary file of a killed cache write** under `.prikk` (its writer judged gone; a live or unjudgeable writer's is kept) and say how many.
- **An import that starts while a `--cancel-import` of the same journal runs** writes nothing and exits `1`: *the import journal changed while this import was starting … run the same import again*.
- **An import journal is version 3**, and 0.68.0 and before cannot read it: finish or cancel with the prikk that began it, or upgrade. This prikk reads version 3, and also versions 1 and 2, and says what a version 1 or 2 journal cannot tell it (which files were there before the import).

## What an archive leaves out, and how to get a store without a taken-back commit

`prikk uncommit` takes a commit back out of the queue, and `prikk received remove` forgets a received ref, but **the content they leave behind stays in this repository's store, and no command removes it**: `prikk show <id>`, `prikk tree` and `prikk extract` read any object the store holds, by its id. Since 0.71.0 `prikk archive export` **leaves out** what nothing reaches (the objects `prikk verify` lists as unreached), says how many (`left out: 9 object(s) that nothing reaches (…)`; `left_out` in `--format json`), and carries accepted work that is not yet sealed (`prikk sync pending` lists it). So **an archive is a copy without the taken-back content, and a copy of `.prikk/` is not.** If a commit held a password, change the password: a copy of the directory, an older backup and a bundle made before it was taken back keep it.

The way to a **store without** it is an archive, imported into a new repository. Walked on a repository whose commit holding a marker was taken back (`marker files` is `grep -rl <marker> .prikk | wc -l`):

```text
old$ prikk trust export ../record                      # what the new repository must trust
old$ prikk archive export ../backup.archive            # prints: left out: 1 object(s) that nothing reaches (blob 1)
new$ prikk init
new$ prikk trust import ../record
new$ prikk archive import ../backup.archive --adopt
new$ prikk verify                                      # exit 0
                                                       # marker files: old 1, new 0
```

The archive does not carry the history of the trust chain; `prikk trust export` and `prikk trust import` give the new repository the keys it needs. Do the same with a new directory and not over the old repository. When the export prints `not filtered: …`, the repository's reached history could not be walked, or a file it relies on lost something (the line says what): nothing was left out, and content that was taken back may be in that archive. A `note:` line means the archive was filtered and the export could not tell whether a received branch was lost from a file that only appends; read it before you rely on the archive for that branch.

**An object over the bound stops `archive export`, even when nothing reaches it.** The bound is 256 MiB of an object's encoded size: a file's content plus 69 bytes, so a file a little under 256 MiB is over it (`archive import` and `bundle import` refuse the same objects when they read one back). `archive export` checks every object in the store and not only what a branch reaches. A commit taken back with `prikk uncommit` leaves its file in the store (`prikk verify` exits `0` and lists it as unreached), and the export still refuses:

```text
error: precondition not met: export refuses: the blob container holds a record (position 2) declaring more than the per-object bound of 268435456 bytes -- `archive import` would refuse it too; this repository cannot be archived as is
```

`bundle export --ref <branch>` refuses only for a branch that reaches such an object (`error: an object declares 268435469 bytes, over the per-object bound of 268435456 bytes`), and it writes nothing then. So the way to a store without the object is a bundle of the branch, adopted in a new repository, and that store can be archived. Make one bundle for each branch you keep (a bundle is one ref: [above](#a-bundle-is-one-ref)):

```text
old$ prikk bundle export --ref heads/main --output ../backup.bundle
new$ prikk init
new$ prikk trust maintainer add --key-id <id> --public-key <hex>   # the key that sealed the branch
new$ prikk bundle import --input ../backup.bundle --adopt
new$ prikk verify                                                  # exit 0
```

If the new repository has no maintainer key of its own, make the bundle with `--with-ref-log` ([Following One Branch From a Shared Place](shared-branch.md)). When a branch itself reaches an object over the bound, neither an archive nor a bundle carries it: a copy of this repository's `.prikk/` directory is the backup.

**A restored repository answers nothing for an id of removed history.** After a restore from an archive `prikk show <id>` refuses with `no object <id> in the object store or the active WAL; …`, as it should: the id is not part of the history the archive carries.

## Work taken back, and a retired key (repository format 12)

*(0.72.0.)* Three facts of a format-12 repository that a restore must not undo or lose:

- **Work taken back with `prikk sync unaccept` is not in an archive made afterwards** (`archive export` leaves the claims, and the patches and blobs only they reach, out, and says `left out: N claim(s) of work taken back`). An archive made **before** still holds it. Imported into a **new** repository, that older archive brings the work back as pending, because the new repository's log knows nothing of it; imported into the repository that took it back, a claim taken back stays so (`archive import` never brings a claim back; only `prikk sync accept` of an artifact that carries it does: the same one, or a later one from the same branch). So **if work was taken back because it must not return, do not restore from an archive made before**, and keep the artifact if you may want it.
- **A copy of `.prikk/` must carry `.prikk/unaccepted.container`.** At format 12 a missing log is damage and is never read as *nothing was taken back*: `prikk sync pending`, `sync accept`, `sync unaccept`, `sync seal --claim` and `archive export` refuse over it and `verify` exits `1`; `prikk doctor --unaccept-all --plan-only` says what the way out would do (it takes back every accepted claim whose patches no block holds), and [Troubleshooting](troubleshooting.md#sync-and-bundles) walks it.
- **A retired AUTHOR key is a fact of the repository that retired it, not of the archive.** `archive export` carries pending work under a retired key and says so (`retired key: N of those pending patch(es) are under the retired author key …`); a repository made from that archive calls the work `sound` unless it is given the trust record first: `prikk trust export <file>` in the old repository, `prikk trust import <file>` in the new one, before `prikk archive import`. The record of a retirement needs format 12, so the walk is `prikk init`, `prikk format upgrade --to 12`, `prikk trust import <file>`, `prikk archive import <archive> --adopt` (run: the patch then reads `retired`, and `sound` where the record was not imported); `trust import` into a format-10 repository refuses and names the upgrade, and a prikk older than 0.72.0 cannot read the record at all (*not a trust-record file: a chain record is not exactly one sound frame*; nothing is written).

## Check a backup later, without restoring it

`bundle verify` reads a bundle file and reports whether it is structurally sound and internally
consistent. It needs no repository and writes nothing — safe to run against a backup sitting on a
shelf, from any directory. Leave `source-repo` first, to show it really does not need one:

```sh
cd ..
prikk bundle verify --input backup.bundle
```

```
bundle verifies: heads/main
RefState: ...
tip block: ...
objects: 9
author key material: 1 present (continuity only, not a trust decision)
ref-log records: none carried
repository format: 8
tool version: ...
note: this bundle contains one ref's closure only -- other refs in the source repository, if any, are not included, and this bundle makes no claim about them
note: this checks structural and internal consistency only -- no signature is cryptographically verified (a standalone bundle carries no trust material to check one against), and this bundle's own author-key section is recorded here, never independently verified, the same as at import. A verified bundle is not yet a trusted one -- import it and run `prikk verify` for that.
```

A script reads the same answer with `--format json` (`bundle-verify-v1`): `ref_name`, `ref_state_id`, `tip_block_id`, `object_count`, `author_key_count`, `ref_log_record_count`, `ref_state_count`, `manifest` (`null` for a bundle that predates the manifest section; otherwise `repository_format`, `tool_version` and `scope`) and `note`. **It verifies structure only, as the text says: no signature is checked, so a `bundle-verify-v1` document means the file is intact, never that its history is trusted.** A file that is not a valid bundle is a `refusal-v1` with the id `input-undecodable`, and exit 1. Fields: the [JSON reference](../reference/json.md#bundle-verify-v1).

## Restore

Restoring means importing into a repository and then checking the result — import alone is
deliberately not enough to trust what arrived.

```sh
mkdir restored-repo && cd restored-repo
prikk init
prikk bundle import --input ../backup.bundle
```

```
initialized Prikk repository at /path/to/restored-repo/.prikk
received remotes/heads/main
RefState: ...
objects: 9
new objects: 9
author key material: 1 recorded (continuity only, not a trust decision)
class: no-local-history
note: no local ref was created or advanced, and no MAINTAINER key was trusted; this repository now holds the received history at remotes/heads/main, which `prikk log --ref remotes/heads/main` and `prikk show` read; `prikk verify` exits 1 while no maintainer key is adopted here, and once one is, reports this history as not verified until `prikk trust maintainer add --key-id <id> --public-key <hex>` trusts the sealing key
```

**Restoring into a repository that already holds some of the history** stores nothing twice. An object
it already holds under the same signatures is counted but not written; the same object under an
additional signature — a copy another maintainer sealed — merges into the stored one in a format-7-or-later
repository, reported as `objects gaining signatures: N`, and is refused in a format-6 one (see
[Sync](sync.md)).

**Before an `archive import`, or a `bundle import --adopt`, into a repository that has had a crash, run `prikk verify`.** If it warns of an
incomplete tail, run `prikk doctor --repair-tails` first. An `archive import` that lands a received ref appends behind a torn tail of the
received index, and an adopting import that adopts a branch or advances one appends behind a torn tail of the ref log. The import exits `0`
and `verify` then fails: the tail has become damage that `--repair-tails` refuses to cut, and with the ref log, `commit` and `seal` refuse
in that repository for good. If it has happened, no history is lost. Make a bundle of each branch with `prikk bundle export --ref <branch>`
and adopt each in a new repository with `prikk bundle import --adopt`. **Do not use an archive of the damaged repository**: `archive export`
there can exit `0` and write an archive that `archive verify` and `archive import` refuse. Which files are guarded, and which imports check
them, is in [Durability](../reference/durability-recovery.md#a-write-never-buries-a-crash-state-rfc-163).

**A bundle that would take a received pointer backward or sideways is refused.** `bundle import` (and
`archive import`) compare the delivery with the received pointer they would replace, and print the
result as `class:` — `no-local-history`, `already-at-tip`, `fast-forward`, `rollback` (older than what
is held), `diverged` (both sides moved) or `does-not-connect` (no shared history). The last three are
refused when a pointer already exists, before anything is written (``error: precondition not met: bundle
import: this delivery classifies as `rollback` against remotes/heads/main's current pointer -- refusing
rather than silently rewriting received history; pass --allow-non-fast-forward to accept a delivery
that does not simply extend the pointer it would replace. That pointer holds work the local branch does not (a pointer
whose blocks the branch holds is replaced without a flag): merge it first``). Restoring an older backup over a newer copy therefore
needs `--allow-non-fast-forward`, given on purpose. `--format json` prints the same facts.

**Import records material; it does not create trust.** The imported history lands as
`remotes/heads/main`, not `heads/main` — no local ref moved, and the maintainer key that sealed it
is not trusted here. Trust it explicitly. `prikk key status --role maintainer`, run where the key is (in
`source-repo`, for this page), prints its `key id:` (the key id is the first word after it; the rest names the key file) and `public key:`; adopt that key here:

```sh
prikk trust maintainer add --key-id <key id> --public-key <public key>
```

```
trusted maintainer key: ed25519-…
adopted maintainer keys: 1
```

Now confirm the restore:

```sh
prikk verify
```

```
verified repository: /path/to/restored-repo/.prikk
...
object items: 9 scanned, 0 failed
...
publication trust issues: 0
sealed blocks: 2
sealed-block ...: ed25519-…
sealed-block ...: ed25519-…
...
received refs: 1, 0 failed
received-ref remotes/heads/main: ...
```

`verify` is the same command, unmodified, that checks any locally-authored repository — the bundle
format adds no separate verification path. A restored copy is only as checked as this command says
it is; import's own report is not a substitute for running it.

**What a restore gives, and what it does not.** Measured on the binary, in a fresh repository after
`bundle import`:

- **It gives verifiable history at `remotes/heads/main`.** `prikk log --ref remotes/heads/main` lists the
  received blocks, `prikk show <block>` reads their patches and content, and `prikk verify` checks
  every object and names the key that sealed each block. In a repository made by `prikk init`, which has
  no maintainer key adopted at all, `verify` exits 1 (`PRIKK-TRUST-POLICY-INVALID`: no maintainer key is
  adopted); in one made by `prikk setup`, which adopted your own key, history signed by a key not adopted
  here is reported (`PRIKK-TRUST-RECEIVED-UNADOPTED`) and `verify` exits 0. After `trust maintainer add` for
  the sealing key, it passes either way.
- **It does not give a working branch.** `prikk branch create heads/main --from remotes/heads/main` and
  `prikk checkout --patch-plan` or `--patch-materialize --ref remotes/heads/main` refuse (`remotes/heads/main
  is a received ref, and this command does not accept received refs`), so no worktree is written. The
  refusal names what does read a received ref (`log`, `tree`, `cat`, `diff`, `extract`, `merge-evidence`,
  `merge-plan` and `bundle preview`), and, since `heads/main` does not exist here, the `--adopt` import below
  as the way to make it a local branch.
- **It cannot be passed on.** `prikk bundle export --ref remotes/heads/main` refuses, so a restored copy
  is not itself a backup source.

A `bundle import` restore is therefore an intact, checkable copy of the history, not a repository you
continue working in that way, **unless you ask for `prikk bundle import --input <file> --adopt`**: with
the sealing key adopted here, and your own maintainer key adopted too, a delivered `heads/*` branch becomes a real
local branch (you sign a `RefUpdate` over each RefState the bundle carried; no `remotes/` pointer is written; the
current branch is materialized), under the conditions `archive import --adopt` holds. **Since 0.70.0 it also advances a branch you already have**, when the delivery extends it, and a bundle made with `--with-ref-log` is published with the sender's own records, so a repository with no key of its own can follow a branch: [Following One Branch From a Shared Place](shared-branch.md). When it cannot be adopted the
bundle still lands under `remotes/`, and the output says why in a sentence you can type. The whole repository in one file, with `archive import --adopt` as the same landing step, is [above](#a-bundle-is-one-ref).

## What this proves, stated precisely

- **Corruption is detectable.** Every object's id is a hash of its own bytes, and `bundle verify`
  confirms every reference inside the bundle resolves to an object whose recomputed id matches.
  Content addressing works the same way a downloaded release's checksum does: it proves the bytes
  are intact and internally consistent, not who produced them.
- **A deletion carries the content it removed.** A bundle includes the file content each deleted node
  held, so a receiver can **read** that deletion in full — `prikk show` renders the content rather than
  `<unavailable blob …>`. Where nothing stored that content — a text file whose edits only ever travelled
  as spans — the exporter derives it by replaying the history and carries the result, checked against the
  id the deletion names.
  **Rolling that deletion back is a separate matter:** `rollback-preview` and `inverse-plan` work on a
  published local ref, and an imported history lands at `remotes/…`, so both refuse there
  (`remotes/heads/main is a received ref, and this command does not accept received refs`). The content is
  present for when the history is local.
- **`bundle verify` answers "is this file intact" without a repository or a restore.** Nothing is
  written; nothing needs to exist first.
- **`verify_repository` after import is what turns a restored copy into a checked one** — the same
  structural and authorship checks any repository gets, run against what was actually written.

## What this does not prove

- **No signature is cryptographically checked offline.** A standalone bundle file carries no trust
  material to check a signature against — `bundle verify` checks structure only. Authenticity is
  checked after import, by `verify`.
- **Authorship is trust-on-first-use, not identity.** See
  [Trust and Threat Model § Trust Roots and Roles](../reference/trust-threat-model.md#trust-roots-and-roles)
  for exactly what that does and does not establish — it is not restated here, so the two cannot
  drift apart.
- **A restored repository has no maintainer trust policy until you give it one.** `bundle import`
  adopts no key; `prikk verify` reports publication-trust issues until `trust maintainer add` is
  run for the key that sealed the history you received.
- **This is not release authority.** Releases of `prikk` itself are signed separately
  ([Release, Versioning, and Compatibility § How prikk releases](../reference/release-compatibility.md#how-prikk-releases)).
  Trusting a maintainer key here says nothing about who built the `prikk` binary you are running.

## Limits

- **One ref per bundle.** Multi-ref export does not exist; back up each branch you care about
  separately.
- **`bundle import`, `bundle preview` and `bundle verify` each refuse a bundle over a size bound
  before reading it**, and refuse any one object inside it over a separate bound you can set
  (equal to the total by default, so it only bites once you lower it) — see [Size bounds on incoming artifacts](../reference/commands/share.md#size-bounds-on-incoming-artifacts)
  for the defaults, the refusal wording, and how to raise or lower either one.

## Claim-to-Source Anchors

| Claim | Source anchors |
|---|---|
| A bundle carries one ref's own `RefState` plus every object reachable from its target block back to genesis; the active WAL is not part of that walk. | [`bundle.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/bundle.rs), [`worktree_patch.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/commit_boundary/worktree_patch.rs) |
| `bundle export` refuses an existing destination unless `--force` is passed, and writes atomically. | [`bundle.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/bundle.rs), [`durable_output.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/durable_output.rs) |
| The `PBNDL003` manifest states repository format, tool version, and that the bundle's scope is a single ref. | [`bundle.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/bundle.rs), [Release, Versioning, and Compatibility](../reference/release-compatibility.md) |
| `bundle verify` checks structure, framing, and closure resolution with no repository and no write; it performs no cryptographic signature check. | [`bundle.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/bundle.rs) |
| `bundle import` records objects and author-key material and creates a `remotes/<ref>` received pointer; by default it advances no local ref and adopts no maintainer key; with `--adopt` a branch signed throughout by an already-adopted key becomes a local branch published under your own maintainer key, and still no key is adopted. | [`bundle.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/bundle.rs) |
| `verify_repository`, unmodified, is what checks a restored repository — the bundle format adds no separate verification path. | [`bundle.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/bundle.rs), [`verify.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/verify.rs) |
| AUTHOR key material transported in a bundle is trust-on-first-use; it proves continuity of authorship, not identity. | [Trust and Threat Model](../reference/trust-threat-model.md) |
| Multi-ref export does not exist. | [`bundle.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/bundle.rs), [rfcs/done/DC-44-MIGRATION-BACKUP-RESTORE-EVIDENCE.md](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-44-MIGRATION-BACKUP-RESTORE-EVIDENCE.md) |

## Provenance

This guide implements DC-44's last design goal (`bundle-manifest-handoff-v1.md`'s own follow-up,
`backup-restore-page-handoff-v1.md`). It is documentation-only and does not change CLI behavior,
bundle format, signing, trust, or repository state.

---

**This page's backup and restore sequence is exercised by an automated test**
(`crates/prikk-cli/tests/installers_and_help/dc44_backup_restore_page.rs`), which runs it, in order, against the
compiled binary — with fixed test keys in place of `prikk setup` and the `key status` step — and asserts on the
output lines quoted here, including the `--force` refusal and the unsealed-commit demonstration. A change to the
CLI that alters any of them fails that test, not just this page.

# Backup and Restore

A **bundle** is one branch's sealed history in one file (`prikk bundle export`, `verify` and `import`). An **archive** is the whole repository in one file (`prikk archive export`, `verify` and `import`). This page is the recovery procedure: make a backup, check it later without touching anything, restore it, and know what a restore does and does not establish about the history you get back. The options and refusals of the commands are in [Commands: Share with others](../reference/commands/share.md). The keys that `prikk setup` makes and the `trust maintainer add` step uses are in [Security and Signing](security-setup.md).

Work through this page with throwaway content first.

## Set up a repository to back up

If you have worked through [the tutorial](tutorial.md), any sealed repository will do: skip to [Make a backup](#make-a-backup). Otherwise:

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
…
recorded worktree patch in active WAL
baseline ref: heads/main
patch id: <id>
WAL sequence: 1
operations: 1
referenced blobs: 1
…
  create-file readme.txt
sealed active WAL into block
patches: 1
block id: <id>
heads/main RefState: <id>
```

`setup` makes your keys in the key directory the first time, and reuses them after that (it says which).

## Make a backup

A backup is one branch's sealed closure: the ref's own `RefState` and every object reachable from its tip block back to the first block. Run this from inside `source-repo`, and write the file one level up, so that it survives independently of the repository it came from:

```sh
prikk bundle export --ref heads/main --output ../backup.bundle
```

```
exported heads/main
tip block: <id>
objects: 5
author key material: 1 included (continuity only, not a trust decision)
repository format: 8
tool version: <version>
note: this bundle contains one ref's closure only -- other refs in the source repository, if any, are not included, and this bundle makes no claim about them
wrote ../backup.bundle
```

(A repository of format 8 or later declares 8 in a bundle: [the declared format](../reference/commands/share.md#the-declared-format).) Running the command again refuses rather than replacing the file:

```sh
prikk bundle export --ref heads/main --output ../backup.bundle
```

```
error: refusing to overwrite existing file at ../backup.bundle (pass --force to overwrite it intentionally)
```

Pass `--force` when overwriting is what you want.

## Only sealed history is backed up

**`commit` records a patch in the active write-ahead log; only `seal` publishes it onto a ref.** `bundle export` walks the ref's published blocks, and the active log is not part of that walk. A commit that is not sealed is not in the bundle, and the export does not tell you so.

To see it, still inside `source-repo`, commit again without sealing:

```sh
echo "not yet sealed" > notes.txt
prikk commit -m "notes, not yet sealed"
prikk bundle export --ref heads/main --output ../backup-after-unsealed-commit.bundle
```

```
exported heads/main
tip block: <id>
objects: 5
…
```

**The tip block and the object count are the same as in the first export.** The second commit is not an error, not a warning and not in the file: the bundle is, byte for byte, a backup of the state before that commit. Before you export, look for queued work:

```sh
prikk status
```

```
…
active WAL records: 1
trailing partial WAL bytes: 0
heads/main RefState: <id>
…
queued patches: 1 targeting heads/main
  <short id> notes, not yet sealed  (1 operation)
```

`queued patches: 1` is the tell. Each queued commit is listed under it with its short id, the first line of its message and the number of operations it holds; `prikk status --format json` lists all of them. Seal first, then export, and `backup.bundle` covers both commits:

```sh
prikk seal --allow-no-audit
prikk bundle export --ref heads/main --output ../backup.bundle --force
```

```
sealed active WAL into block
patches: 1
block id: <id>
heads/main RefState: <id>
exported heads/main
tip block: <id>
objects: 9
author key material: 1 included (continuity only, not a trust decision)
repository format: 8
tool version: <version>
note: this bundle contains one ref's closure only -- other refs in the source repository, if any, are not included, and this bundle makes no claim about them
wrote ../backup.bundle
```

`objects: 9` is two `RefState`s, two blocks, two patches, two blobs and the snapshot the first block carries as a checkpoint. `--force` was needed because `../backup.bundle` already existed.

`archive export` is not silent about queued work: it refuses, writes nothing and names each session that holds some ([what `archive` refuses](../reference/commands/share.md#what-archive-refuses)). Only `bundle export` says nothing.

## A bundle is one ref

`bundle export` takes one `--ref`. A repository with several branches needs a bundle for each; nothing collects them, and the note in every bundle says so. For every ref in one file, use an archive.

## An archive is the whole repository

`prikk archive export <file>` carries what the repository reaches: every object that a branch, a tag, a received ref, accepted work not yet sealed or the trust chain reaches. It leaves out what nothing reaches, and says how many objects ([what `archive export` does](../reference/commands/share.md#archive-export); what that means for a taken-back commit is [below](#what-an-archive-leaves-out-and-how-to-get-a-store-without-a-taken-back-commit)).

- **`prikk archive verify <file>`** reads an archive back and checks its structure, its reference closure and every signature against the keys the archive itself carries. It reports *internally consistent*, never *trusted*, needs no repository and writes nothing. Run inside a repository, it also says whether each carried maintainer key is adopted there, not adopted, or in conflict with an adopted key. A signature by a key the archive does not carry (a received branch the source never trusted, say) is named and not refused: trust is the receiving repository's decision.
- **`prikk archive import <file>`** lands every ref the archive carries, by default under `remotes/<ref>`, as `bundle import` does. With `--adopt` a branch or a tag becomes a local one when it is absent here, signed by a key this repository has adopted, and verified. Every other ref lands under `remotes/` with the reason named.
- **A tag is adopted the same way:** when its `RefState` and its tag object are signed by an adopted key and the history of its block passes the judgement a branch's does. A tag that does not pass lands under `remotes/tags/`, and the report says why. A tag never makes the import refuse.
- **A tag this repository holds at the same block is *already here*, and so is a branch that is at the archive's tip or ahead of it.** The report says so and writes nothing for it. A branch that is behind or has diverged lands under `remotes/`; a local tag at another block is not moved, and the archive's tag lands under `remotes/tags/`.
- **If the archive's exported local ref and one of its carried received pointers would land at the same `remotes/<ref>` name,** the exporter's own ref wins, and the report names the pointer that did not land (its objects are imported either way). Under `--adopt` there is no collision.

An adopting import also replays the adopted branch once after it publishes. It checks that each block's recorded state root is what its patches produce, and it records what it confirmed where `prikk verify` records it. That is why the next `commit` or `extract` does not replay the whole history; it costs one more read of the content at import time. If a block does not replay, the import still succeeds and prints one line naming the block and `prikk verify`. A history that lands under `remotes/` is not replayed, and `prikk verify` records it.

**An archive of a repository that lost content its history needs** (a blob container cut short, say) is still an archive, and may be the only backup. `archive verify` finds it internally consistent, and names the blob that is missing, what needs it and the way out:

```
missing content: blob <id> is needed by patch <id>, and is not in this archive
```

It prints at most ten such lines and then one that counts the rest (JSON: `missing_content[]`), and it **exits `1`** (`"ok": false`), with a last line that says to keep any older backup, so that a script that keeps the newest archive that verifies does not delete the last sound one. `archive import` of it **succeeds** and says the same on stderr; `prikk verify` in the receiving repository then fails until a sound copy of the history is imported over it (`prikk archive import <a sound archive>`), after which it exits `0`. `archive import --adopt` refuses such a history before the first write ([what `archive` refuses](../reference/commands/share.md#what-archive-refuses)). The content that a deleted file held is not missing and is not listed.

**An archive an older release wrote** may hold a shape this release refuses: see [what older releases left](../reference/release-compatibility.md#what-older-releases-left), and run `archive verify` on it before you rely on it.

### If the archive changes while it is imported

If the archive file changes while `archive import` reads it (a file on a share that another program writes), the import does not write what it did not check. It refuses (*the archive changed while it was being imported: its patch container is not what the check read … nothing was kept of this import*), exits `1`, and cuts itself back before it exits: the repository is as it was, and the next command works. The cut saves the bytes it cuts to the recovery log first, as `doctor --cancel-import` does. A change in a section the import had already read to its end is not seen and cannot matter: what was written is what was checked. Run the import again on a file that is no longer changing.

### If `archive import` is stopped

`prikk doctor` names a killed or lost import (`PRIKK-DOCTOR-INTERRUPTED-IMPORT`) and its id. **Cancel it first:** `prikk doctor --cancel-import <id>` puts the repository back to what it was before the import, and then you run the same import again. The same import run again without cancelling resumes, but after a stop that left an incomplete end in the ref log it can exit `0` and leave a log that `commit` refuses to write behind ([the entry in Troubleshooting](troubleshooting.md#after-a-command-that-writes-a-branch-was-stopped)). `--plan-only` says first what the cancel would remove and what it would keep: a file you changed since the import wrote it is kept and named, and so is a file that was there before the import with the archive's own bytes.

If the process was killed outright, its lock files are still on disk, because nothing steals a lock ([Stale Locks and Manual Cleanup](../reference/concurrency-locking.md#stale-locks-and-manual-cleanup)). The order is always: `prikk doctor` to see what is true; `prikk unlock --lock <path>` for each lock it lists, if any (or `prikk unlock` alone); only then `--cancel-import <id>`, and after it the same import again.

What the two ways out do, and say:

- **A resumed import that refuses** after it had published and written (a file changed under it, or a landing that would be refused) cuts the branch and its files back and says so (*the import had published and written before, and the cut removed it*). Where you changed one of the files it wrote, it does not cut: it says *the import was not cut back, and it is still unfinished*, exits `1`, keeps the journal, and `branch switch` refuses too. The ways on are in [Troubleshooting](troubleshooting.md#locks-and-crashes).
- **A resumed `--adopt` import of a branch left part-way published** takes that branch as its own, publishes the rest of the chain, writes the files, clears the switch marker and ends *adopted as a local branch*.
- **Both ways out remove the stale temporary file of a killed cache write** under `.prikk` (a live or unjudgeable writer's is kept), and say how many.
- **An import that starts while a `--cancel-import` of the same journal runs** writes nothing and exits `1`: *the import journal changed while this import was starting … run the same import again*.

## What an archive leaves out, and how to get a store without a taken-back commit

`prikk uncommit` takes a commit back out of the queue, and `prikk received remove` forgets a received ref, but **the content they leave behind stays in this repository's store, and no command removes it**: `prikk show <id>`, `prikk tree` and `prikk extract` read any object the store holds, by its id. `prikk archive export` leaves out what nothing reaches (the objects `prikk verify` lists as unreached), says how many (`left out: 9 object(s) that nothing reaches (…)`; `left_out` in `--format json`), and carries accepted work that is not yet sealed (`prikk sync pending` lists it). So **an archive is a copy without the taken-back content, and a copy of `.prikk/` is not.** If a commit held a password, change the password: a copy of the directory, an older backup and a bundle made before the commit was taken back keep it.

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

The archive does not carry the history of the trust chain; `prikk trust export` and `prikk trust import` give the new repository the keys it needs. Do this with a new directory, and not over the old repository. When the export prints `not filtered: …`, the reached history could not be walked, or a file it relies on lost something (the line says what): nothing was left out, and content that was taken back may be in that archive. A `note:` line means the archive was filtered and the export could not tell whether a received branch was lost from a file that only appends; read it before you rely on the archive for that branch.

**An object over the bound stops `archive export`, even when nothing reaches it.** The bound is 256 MiB of an object's encoded size: a file's content plus 69 bytes, so a file a little under 256 MiB is over it. `archive export` checks every object in the store, and a commit taken back with `prikk uncommit` leaves its file there (`prikk verify` lists it as unreached). `archive import` and `bundle import` refuse the same objects. The refusal is in [what `archive` refuses](../reference/commands/share.md#what-archive-refuses).

`bundle export --ref <branch>` refuses only for a branch that reaches such an object, and it writes nothing then. So the way to a store without the object is a bundle of each branch you keep, adopted in a new repository, and that store can be archived:

```text
old$ prikk bundle export --ref heads/main --output ../backup.bundle
new$ prikk init
new$ prikk trust maintainer add --key-id <id> --public-key <hex>   # the key that sealed the branch
new$ prikk bundle import --input ../backup.bundle --adopt
new$ prikk verify                                                  # exit 0
```

If the new repository has no maintainer key of its own, make the bundle with `--with-ref-log` ([Following a Shared Branch](shared-branch.md)). When a branch itself reaches an object over the bound, neither an archive nor a bundle carries it: a copy of this repository's `.prikk/` directory is the backup.

**A restored repository answers nothing for an id of removed history.** After a restore from an archive, `prikk show <id>` refuses with `no object <id> in the object store or the active WAL; …`, as it should: the id is not part of the history the archive carries.

## Work taken back, and a retired key

Three facts of a format-12 repository that a restore must not undo or lose:

- **Work taken back with `prikk sync unaccept` is not in an archive made afterwards** (`archive export` says `left out: N claim(s) of work taken back`). An archive made **before** still holds it. Imported into a **new** repository, that older archive brings the work back as pending, because the new repository's log knows nothing of it. Imported into the repository that took it back, a claim taken back stays so. So **if work was taken back because it must not return, do not restore from an archive made before**, and keep the artifact if you may want the work ([`sync unaccept`](../reference/commands/share.md#sync-unaccept)).
- **A copy of `.prikk/` must carry `.prikk/unaccepted.container`.** At format 12 a missing log is damage, and is never read as *nothing was taken back*: `prikk sync pending`, `sync unaccept` and `archive export` refuse over it, and `prikk verify` exits `1`. `prikk doctor --unaccept-all --plan-only` says what the way out does: it takes back every accepted claim whose patches no block holds ([`--unaccept-all`](../reference/commands/repair.md#--unaccept-all); [Troubleshooting](troubleshooting.md#sync-and-bundles) walks it).
- **A retired author key is a fact of the repository that retired it, not of the archive.** `archive export` carries pending work under a retired key and says so, and a repository made from that archive calls the work `sound` unless it was given the trust record first ([what a retirement says and does not do](../reference/trust-threat-model.md#retiring-an-author-key-and-work-taken-back-format-12)). The record of a retirement needs format 12, so the walk is `prikk init`, `prikk format upgrade --to 12`, `prikk trust import <file>`, `prikk archive import <archive> --adopt`, after `prikk trust export <file>` in the old repository. `trust import` of a record that retires a key into a format-10 repository refuses, names the upgrade and writes nothing.

## Check a backup later, without restoring it

`bundle verify` reads a bundle file and checks its structure, and that every object's content has the id it is named by. It needs no repository and writes nothing, so it is safe to run against a backup on a shelf, from any directory. **It does not check a signature**, so a clean result is not proof that the bundle restores. Leave `source-repo` first, to show it needs none:

```sh
cd ..
prikk bundle verify --input backup.bundle
```

```
bundle verifies: heads/main
RefState: <id>
tip block: <id>
objects: 9
author key material: 1 present (continuity only, not a trust decision)
ref-log records: none carried
repository format: 8
tool version: <version>
note: this bundle contains one ref's closure only -- other refs in the source repository, if any, are not included, and this bundle makes no claim about them
note: this checks structural and internal consistency only -- no signature is cryptographically verified (a standalone bundle carries no trust material to check one against), and this bundle's own author-key section is recorded here, never independently verified, the same as at import. A verified bundle is not yet a trusted one -- import it and run `prikk verify` for that.
```

**A clean `bundle verify` does not mean the file is whole.** The signatures, and what stands beside them, are covered by no object id. A change of one bit in a signature passes `bundle verify`; an adopting import refuses it or does not adopt it. To check a bundle whole, run `prikk bundle preview --input <file>` in a repository that has adopted the sealing key. It writes nothing. It **exits `0` also where it says *would refuse***, so read its lines, not its exit code ([`bundle preview`](../reference/commands/share.md#bundle-preview)). The same command is the look to take before you import a bundle from somebody you do not know. For an archive, `prikk archive verify <file>` checks every signature against the keys the archive carries and refuses a changed signature. A file that is not a valid bundle is refused with exit `1`. `--format json` prints `bundle-verify-v1` ([JSON reference](../reference/json.md#bundle-verify-v1)); a file that is not a bundle is a `refusal-v1` with the id `input-undecodable`. `bundle import`, `bundle preview` and `bundle verify` each refuse a bundle over a size bound before reading it, and any one object over a separate bound ([Size bounds on incoming artifacts](../reference/commands/share.md#size-bounds-on-incoming-artifacts)).

## Restore

Restoring means importing into a repository and then checking the result. Import alone is deliberately not enough to trust what arrived.

```sh
mkdir restored-repo && cd restored-repo
prikk init
prikk bundle import --input ../backup.bundle
```

```
initialized Prikk repository at /path/to/restored-repo/.prikk
received remotes/heads/main
RefState: <id>
objects: 9
new objects: 9
author key material: 1 recorded (continuity only, not a trust decision)
class: no-local-history
note: no local ref was created or advanced, and no MAINTAINER key was trusted; this repository now holds the received history at remotes/heads/main, which `prikk log --ref remotes/heads/main` and `prikk show` read; `prikk verify` exits 1 while no maintainer key is adopted here, and once one is, reports this history as not verified until `prikk trust maintainer add --key-id <id> --public-key <hex>` trusts the sealing key
```

**Restoring into a repository that already holds some of the history** stores nothing twice. An object it holds under the same signatures is counted and not written. The same object under another signature (a copy another maintainer sealed) merges into the stored one in a repository of format 7 or later, reported as `objects gaining signatures: N`, and is refused in one of format 6 ([Sync](sync.md)).

**Restoring an older backup over a newer copy is refused.** `bundle import` and `archive import` print a `class:` for the delivery; `rollback`, `diverged` and `does-not-connect` over an existing received pointer are refused before anything is written, and `--allow-non-fast-forward`, given on purpose, accepts them ([the classes](../reference/commands/share.md#the-class-of-a-delivery)).

**Before an `archive import`, or a `bundle import --adopt`, into a repository that has had a crash, clear any stale lock and run `prikk verify`.** If it names only `prikk doctor --repair-tails`, run that first. An `archive import` that lands a received ref appends behind a torn tail of the received index, and an adopting import behind a torn tail of the ref log. The import then exits `0` and `verify` fails: the tail has become damage that `--repair-tails` refuses to cut, and with the ref log, `commit` and `seal` refuse in that repository for good. If `verify` names `--repair-tails` together with `prikk ref complete` or `prikk seal`, run none of them: `--repair-tails` refuses, and the others can write behind the leftover and report success, with the same result. What `verify` names after a stopped command is in [Troubleshooting](troubleshooting.md#after-a-command-that-writes-a-branch-was-stopped).

If it has happened, no history is lost. Make a bundle of each branch with `prikk bundle export --ref <branch>` and adopt each in a new repository with `prikk bundle import --adopt`. **Do not use an archive of the damaged repository:** `archive export` there can exit `0` and write an archive that `archive verify` and `archive import` refuse. Which files are guarded, and which imports check them, is in [Durability](../reference/durability-recovery.md#a-write-never-buries-a-crash-state-rfc-163).

**Import records material; it does not create trust.** The history lands as `remotes/heads/main`, and the maintainer key that sealed it is not trusted here. Trust it explicitly. `prikk key status --role maintainer`, run where the key is (in `source-repo`, for this page), prints `key id:` (the first word after it is the key id) and `public key:`. Adopt that key here:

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
…
object items: 9 scanned, 0 failed
…
publication trust issues: 0
sealed blocks: 2
sealed-block <id>: ed25519-…
sealed-block <id>: ed25519-…
…
received refs: 1, 0 failed
received-ref remotes/heads/main: <id>
```

`verify` is the command that checks any repository; the bundle format adds no separate path. A restored copy is only as checked as `verify` says it is. The report of the import is not a substitute.

**What a restore gives, and what it does not.** In a fresh repository, after `bundle import`:

- **It gives verifiable history at `remotes/heads/main`.** `prikk log --ref remotes/heads/main` lists the received blocks, `prikk show <block>` reads their patches and content, and `prikk verify` checks every object and names the key that sealed each block. In a repository made by `prikk init`, which has no maintainer key adopted, `verify` exits `1` (`PRIKK-TRUST-POLICY-INVALID`). In one made by `prikk setup`, which adopted your own key, history signed by a key not adopted here is reported (`PRIKK-TRUST-RECEIVED-UNADOPTED`) and `verify` exits `0`. After `trust maintainer add` for the sealing key it passes either way.
- **It does not give a working branch.** `prikk branch create heads/main --from remotes/heads/main` and `prikk checkout --patch-plan` or `--patch-materialize --ref remotes/heads/main` refuse (*remotes/heads/main is a received ref, and this command does not accept received refs*), so no worktree is written. The refusal names what does read a received ref (`log`, `tree`, `cat`, `diff`, `extract`, `merge-evidence`, `merge-plan` and `bundle preview`) and, since `heads/main` does not exist here, the `--adopt` import as the way to make it a local branch.
- **It cannot be passed on.** `prikk bundle export --ref remotes/heads/main` refuses, so a restored copy is not itself a backup source.

A plain `bundle import` is therefore an intact, checkable copy of the history, not a repository you work in. **For a repository you work in, use `prikk bundle import --input <file> --adopt`.** With the sealing key adopted here, and your own maintainer key adopted too, a delivered `heads/*` branch becomes a local branch: you sign a `RefUpdate` over each `RefState` the bundle carried, no `remotes/` pointer is written, and the current branch is materialized ([`bundle import --adopt`](../reference/commands/share.md#bundle-import---adopt)).

`--adopt` also advances a branch you already have when the delivery extends it. A bundle made with `--with-ref-log` is published with the sender's own records, so a repository with no key of its own can follow a branch ([Following a Shared Branch](shared-branch.md)). When a delivery cannot be adopted it still lands under `remotes/`, and the output says why in a sentence you can type. The whole repository in one file, with `archive import --adopt` as the same landing step, is [above](#an-archive-is-the-whole-repository).

## What this proves

- **A change to an object is detectable.** Every object's id is a hash of its own bytes, and `bundle verify` confirms that every reference inside the bundle resolves to an object whose recomputed id matches. It does not cover the signatures: a changed signature passes `bundle verify` and is found by `bundle preview` or by the import. Like a downloaded release's checksum, it says nothing of who made the bytes.
- **A deletion carries the content it removed.** A bundle includes the file content each deleted node held, so a receiver can read the deletion in full: `prikk show` renders the content and not `<unavailable blob …>`. Where nothing stored that content (a text file whose edits only travelled as spans), the exporter derives it by replaying the history and checks the result against the id the deletion names. **Rolling the deletion back is a separate matter:** `rollback-preview` and `inverse-plan` work on a published local ref, and an imported history lands at `remotes/…`, so both refuse there. The content is present for when the history is local.

## What this does not prove

- **`bundle verify` checks no signature.** A bundle file carries no trust material to check a signature against. `bundle preview` in a repository that has adopted the sealing key checks them without writing; the import checks them again, and `verify` after it.
- **Authorship is trust-on-first-use, not identity.** [Trust and Threats](../reference/trust-threat-model.md#trust-roots-and-roles) says what that does and does not establish.
- **This is not release authority.** Releases of `prikk` itself are signed separately ([How prikk releases](../reference/release-compatibility.md#how-prikk-releases)). Trusting a maintainer key here says nothing about who built the binary you run.

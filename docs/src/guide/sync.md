# Sync

`prikk sync` moves work between two repositories through files: one writes a file, the other reads it. prikk has no network code. The files travel by whatever the operators have: email, a shared drive, a USB stick. The receiver seals what arrives under its own maintainer key ([Security and Signing](security-setup.md)). Every option and refusal of the subcommands is at [`sync`](../reference/commands/share.md#sync).

| You want to | Use | Page |
|---|---|---|
| copy one branch | `bundle export`, `bundle import` | [Backup and Restore](backup-restore.md) |
| copy every branch and tag | `archive export`, `archive import --adopt` | [Backup and Restore](backup-restore.md#back-up-and-restore-the-whole-repository) |
| follow a branch somebody else publishes | `bundle import --adopt` | [Following a Shared Branch](shared-branch.md) |
| take only what is missing | `sync have`, `build`, `accept`, `seal` | this page |
| work on one branch from two machines | this loop | [More Than One Machine](more-than-one-machine.md) |
| propose work for a maintainer to seal | this loop | [Proposing Work](propose-work.md) |

**Never open someone else's repository with a command that reads your maintainer seed.**

## The loop, as a person actually runs it

Two repositories: A has work that B wants. Every step names the file the previous step made.

```
A: prikk sync summary --output summary.bin
B: prikk sync compare --summary summary.bin
B: prikk sync have <ref> --output have.bin
A: prikk sync build <ref> --have have.bin --output artifact.bin
B: prikk sync accept artifact.bin --claims-out claims.txt
B: prikk sync pending                              # optional, observational
B: prikk sync seal <ref> --claims claims.txt
B: prikk sync tags                                 # optional, observational
B: prikk sync adopt-tag tags/<name>                # per tag, if any arrived
```

- **`summary` and `compare`** are a look before you start. The summary names the `heads/*` refs of A; `compare` prints each as `in-sync`, `differs`, `remote-only` (B lacks it) or `local-only` (A lacks it). Tags and `remotes/*` refs are not in it.
- **`have` and `build`:** B lists the patches it holds for one ref, and A builds an artifact with what that list lacks: the patches, their blobs, one claim for each block, and the tags whose target block lies in the ref's history. When nothing is lacking, `build` writes no file and says `<ref> is already in sync -- no artifact written`. **The artifact holds the content in the clear;** prikk does not encrypt it, so move it over a channel you trust.
- **`accept`** checks and stores everything the artifact carries, and seals and adopts nothing. Beside each claim it prints how the claim's signature reads against B's keys: `Sound (<key>)` where B has adopted A's maintainer key, `Unverifiable (<key> not adopted here …)` where it has not. **`seal` seals either way**, under B's own key, and prints the outcome again.
- **`seal`** turns the accepted patches of the claims in `claims.txt` into sealed blocks on `<ref>`. If `<ref>` is B's current branch, it writes the files too.
- **`tags` and `adopt-tag`:** a tag that came in is only listed. `adopt-tag` makes B's own tag for it, signed by B, once a branch of B holds the same history (`sync tags` says `resolution: Resolved …`; until then it says `NotHeld`, and `adopt-tag` refuses, naming the branch to bring here first); a tag that is adopted stays listed. A `sync accept` never adopts a key, moves a ref or makes a tag by itself: sealing and adopting are separate acts, each signed by B.

The output of each step is at [Output of `sync`](../reference/commands/share.md#output-of-sync).

## Carrying a second branch

`seal` puts the patches of a claim on the tip of the ref you name, so that ref has to hold the history the claim was made on. To carry a branch that forks from one you already hold, create it first, then run the loop for it, so the artifact carries only what the branch adds:

```
B: prikk branch create heads/feature --from heads/main     # before the first sync have for it
B: prikk sync have heads/feature --output have.bin
A: prikk sync build heads/feature --have have.bin --output artifact.bin
B: prikk sync accept artifact.bin --claims-out claims.txt
B: prikk sync seal heads/feature --claims claims.txt
```

A claim whose parent block the ref does not reach is refused before anything is written, and the message names what to run:

```text
error: precondition not met: sync seal heads/other: claim <id> builds on block <id>, which heads/other does not reach (heads/other has no history yet); sealing it here would drop the history it was made on -- refusing, nothing was written. To carry it: run `prikk branch create heads/other --from heads/feature`, then seal again
```

The ways out for each state of the ref are in [What `sync` refuses](../reference/commands/share.md#what-sync-refuses). "Already fully sealed" is judged against the ref you name: a patch that another ref sealed is still work for this one. If the claims file carries the whole chain, root first, the ref is built claim by claim and no `branch create` is needed.

## A stopped `sync seal`

Each claim's seal is complete on its own, so a stop (a crash, a closed terminal) leaves the claims already sealed sealed. Run the same `sync seal` again:

1. If the ref is the current branch, the worktree is marked as interrupted until the batch has written it: `prikk status` prints `interrupted materialization: …`.
2. The dead process leaves its active lock, so the next command meets `lock conflict`. `prikk unlock` lists the lock; `prikk unlock --lock <the path it names> --yes` clears it when its holder is gone.
3. The same `sync seal` then seals what is left, skips what is sealed (`claim <id>: <ref> was already fully sealed -- no-op`) and writes the worktree.

If every claim was already sealed and only the worktree was left behind, the run prints `finishing the interrupted materialization of <ref>: …`, writes the worktree and clears the marker only after the files are written. A file of yours in the way of one of them refuses with the path and `prikk branch switch <ref>`, and leaves everything as it was.

## Taking accepted work back

`sync accept` stores work that you have not sealed. If you do not want it (a lost machine signed it, or it was a mistake), `prikk sync pending` lists it and `prikk sync unaccept <patch-id>...` takes it back. It needs repository format 12 (`prikk format upgrade --to 12`; there is no way back from format 12).

- **It takes back exactly the patches you name, or nothing.** Name too few and it refuses, says which patch is missing and why, and prints the whole command that works as printed.
- **Sealed work is not taken back:** [Undo one sealed change](undoing.md#undo-one-sealed-change) puts its files back; `prikk rollback-draft` undoes the whole branch.
- **It removes nothing from the disk.** The patches stay, and an archive made earlier holds them. A store without them is an archive imported into a new repository: [Backup and Restore](backup-restore.md#what-an-archive-leaves-out-and-how-to-get-a-store-without-a-taken-back-commit).
- **It comes back when you accept an artifact that carries it:** the same one, or a later one from the same branch, which carries the earlier work it builds on. `sync accept` says `accepted again: N claim(s) …`. **To keep it away, do not accept from that branch, and look at `prikk sync pending` before you seal.** `archive import` never brings a claim back.
- **If the log that remembers it is damaged** (`.prikk/unaccepted.container`), or holds a byte under a marker below 12, nothing reads it as *nothing was taken back*: the commands that must know refuse (`sync seal` and `archive export` too where it ends in an incomplete record, and `sync pending` says that the last `sync unaccept` or `sync accept` may not have been done), and [Troubleshooting](troubleshooting.md#sync-and-bundles) has the way out for each state. The way out for a log damaged inside, `prikk doctor --unaccept-all`, takes back every accepted claim that no block holds, work you still wanted included: accept its artifact again to have it back.

Which commands show the work as taken back, and every refusal: [`sync unaccept`](../reference/commands/share.md#sync-unaccept).

## What it does — and does not do

- **prikk does not move the bytes, and does not encrypt them.** Integrity and authenticity are guaranteed (every object is content-addressed and every claim, tag and sealed publication is signed), secrecy is not. The artifact carries only the objects the delta and the ancestry name, and **public** key material for the patches' own authors: never a secret key or seed.
- **A deletion's own content travels too.** The artifact carries the content each deleted node held, so the receiver can replay and roll back the deletion. Where nothing stored it (a text file whose edits only travelled as spans), `sync build` derives it by replaying the history and checks the result against the id the deletion names.
- **The receiver acts under its own key, always.** Accepting never adopts a maintainer key or advances a ref. **Two commands that are not `sync` publish the sender's own signed records:** `prikk archive import --adopt` (for a branch the repository lacks) and `prikk bundle import --adopt` of a bundle made with `--with-ref-log`. Neither adopts a key. They are in [Following a Shared Branch](shared-branch.md).
- **Divergence is reported, not treated as damage.** If an accepted patch does not apply to the receiver's tip, the two histories moved differently: that is ordinary. **Two machines that both worked on one branch and took each other's work with `sync seal` cannot continue with `sync seal`:** the files are equal and the tips are not, so every later `sync seal` between them refuses. [More Than One Machine](more-than-one-machine.md#6-when-both-machines-worked-at-the-same-time) says what to do instead.

### Ids after a seal

An object's id is the hash of its payload, and signatures are not part of the payload. A receiver that seals a claim **onto the parent block the sender sealed it on, in the same grouping,** therefore makes the sender's block id and the sender's `RefState` id; only the signatures differ.

**The ids can differ.** If the receiver's tip holds other work, the claim's block lands on that tip and gets another id, and so does its `RefState`. Sealing the same patches in another grouping gives other ids as well. A tag the sender made and the tag the receiver adopted are different objects that name the same block.

### An interrupted `accept`

`accept` takes its lock before it validates anything and holds it until its last write, so a second writer waits, and meets a lock conflict if the wait runs out. It writes in a fixed order: patches and blobs, then author key material, then claims and tags. Claims and tags are what every other command treats as "accepted", so an `accept` that stops part-way leaves some of the artifact in the store and nothing pointing at it. Run the same `accept` again: what is already written is skipped.

### Memory

`accept` reads the artifact file twice, one object at a time, and never holds it whole. The first pass validates every object and writes nothing. The second writes each one after checking that it is the object the first pass validated; an artifact that changed between the passes is refused before the changed object is written (the entry in [Troubleshooting](troubleshooting.md#sync-and-bundles) says what to do). Memory follows the largest object the artifact carries, plus a small amount for each object; the figures, for one large object and for many small ones, are in [What scale to expect](../reference/current-state.md#what-scale-to-expect). A named pipe cannot be read twice, so it is read once into memory, up to `PRIKK_EXCHANGE_MAX_BYTES`.

### One id, several signers

After the receiver has sealed the sender's patches, importing the sender's bundle of that ref merges: each shared object keeps one stored copy that carries both maintainers' signatures, and the import reports `objects gaining signatures: N`. Every incoming signature must verify, or the whole import or exchange is refused with nothing written. A maintainer signature is kept only if this repository has adopted its key; otherwise it is dropped and named on a `signature not stored:` line. An author signature needs key material under the usual trust-on-first-use rules.

**An object carries at most four counted signatures** when an import or an accept would store it; above that the whole operation refuses and writes nothing. Local commands are never refused. What counts, and what to do: [Trust and Threats](../reference/trust-threat-model.md#what-verify-checks) and [Troubleshooting](troubleshooting.md#sync-and-bundles). A repository of format 6 keeps one signed copy per id, so it refuses a second signature with `existing container record for <id> differs from candidate`, and names `prikk format upgrade`.

## Limits

- **No remote-tracking, no named remotes, no discovery.** Every step names a file; prikk remembers nothing about who you last synced with. Each round starts from nothing.
- **Each exchange costs the length of the history, not the size of the change.** A have-list is 32 bytes for each patch reachable from the ref, sent every time: about 3 MB at 100,000 patches. **100,000 patches is also the most `sync build` reads from a have-list**, and the bound cannot be changed.
- **The summary covers `heads/*` only.** Tags are not in it, but they travel in the artifact and are adopted separately, so a repository can receive and adopt tags that `compare` never mentions.
- **Adopting a tag scans the local blocks,** so its cost follows the length of the branch.
- **An oversized input file, or one object over a bound you can set, is refused before it is read:** [Size bounds on incoming artifacts](../reference/commands/share.md#size-bounds-on-incoming-artifacts).

## Out of scope

Transport, remote-tracking and tag deletion are not built.

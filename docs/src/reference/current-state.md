# Current State

What prikk does, what it does not do, and the limits worth knowing before you rely on it. Things prikk refuses on purpose are in
[Non-Goals](non-goals.md). What changed, release by release, is in the CHANGELOG. What an older release left in a repository is in
[Release Compatibility](release-compatibility.md#what-older-releases-left).

## What prikk does

- **The local core:** it initializes a repository, authors signed patches, seals them into blocks, shows history, verifies integrity,
  diagnoses and repairs the states [Integrity and Recovery](integrity-recovery.md) lists, and checks out a branch or a point.
- **Merge:** it shows the evidence and the plan for two explicit sealed candidates, and executes a merge when the two sides are proven
  confluent. When they are not, it refuses and writes no object, queue record or ref.
- **The same history on every platform:** prikk authors, commits and checks out on Linux, macOS and Windows. CI requires a repository
  authored on Linux, changed on Windows and verified back on Linux to keep byte-identical object ids.
- **Exchange as files:** `sync`, `bundle` and `archive` carry history between repositories as files, which any transport can carry: a
  copy, a shared drive, or a forge such as [planeter](https://github.com/prikk-vcs/planeter). prikk has no network code of its own.
  - A receiving repository judges what it receives by its own adopted keys. Received history is kept under `remotes/` and never adopted
    silently: `bundle import` and `sync accept` move no local ref unless `--adopt` is given.
  - A branch that exists here advances by a signature made here, or, for `bundle import --adopt` of a bundle made with `--with-ref-log`,
    by the sender's own signed records, unchanged, when every new state is signed by a key this repository has already adopted and the
    delivery extends the branch ([Following One Branch From a Shared Place](../guide/shared-branch.md)). `archive import --adopt` only
    creates a branch that is absent here, signed by a key this repository has already adopted.
  - Tags travel separately, and are adopted under the receiver's own key (`sync adopt-tag`).
- **Maintainer keys:** a maintainer key is adopted (`trust maintainer add`), removed, retired from a recorded point, or rotated. A trust
  change can be signed for one repository with no repository open (`trust statement`), and appended without a seed (`trust apply`).
  `trust export` and `trust import` carry a whole trust record to a fresh repository. See [Trust and Threat Model](trust-threat-model.md).
- **Author keys:** each author key a repository sees is recorded on first sight, and `trust author list` shows every one with its public key.
  An author key can be retired in one repository of format 12 (`trust author retire`). No other repository learns of it, and an archive does
  not carry it. prikk has no revocation that reaches other repositories, no rotation and no expiry for author keys
  ([Retiring an AUTHOR Key](trust-threat-model.md#retiring-an-author-key-and-work-taken-back-format-12)).
- **Work taken back:** in a repository of format 12, `sync unaccept` takes accepted work back that is not yet sealed
  ([Sync](../guide/sync.md)).
- **Repository formats:** the default format is 10, the one `init` makes. The newest format is 12, the newest this prikk reads:
  `prikk format upgrade --to 12` makes it, and it is the format of `trust author retire` and `sync unaccept`.
- **The trust chain:** a repository of format 9 or later (9 to 12) records each trust change as a hash-linked transition, and shows the chain and
  its trust tip in `trust maintainer list`. `verify` finds a chain that is broken or carries a signature that does not verify, and names
  a way out. A repository of format 10 to 12 also keeps the chain's anchor, a second witness outside `trust/`, so a chain and witness lost or
  restored together are refused.
- **What `verify` checks of signatures:**
  - author signatures across the repository, as trust-on-first-use continuity: the same author signed as last time, not who that author
    is on first contact;
  - a locally published tag's maintainer signature, against this repository's own trust policy. A received tag that is not adopted is
    exempt: its signature is the sender's, under a key this repository has not adopted.

## What prikk does not do

- **Replace Git in production.** There is no Git object compatibility and no transparent Git interoperability, and the repository format
  may still change (see [Release Compatibility](release-compatibility.md)).
- **Move bytes over a network.** prikk has no network code: there is no network transport, no stored remote address and no discovery. An artifact moves over a channel you choose.
  Confidentiality is a property of the channel you choose, not of prikk. A forge such as planeter does the hosting.
- **Resolve a conflict.** A conflict is detected and refused, never resolved.
  There is no semantic merge.
- **Run plugins or audits, or produce attestations.** `seal` and `merge` require `--allow-no-audit`.
- **Manage keys beyond the maintainer operations and the author-key retirement above.** There is no hardware signing, keychain, passphrase,
  threshold, expiration or remote trust distribution. There is no rule for who may adopt a key.
- **Ignore files by pattern.** `.prikkignore` takes literal path prefixes ([Ignoring Worktree Paths](../guide/ignore.md)). A file sealed into
  history by mistake stays in history.
- **Remove stored objects.** Patches, blobs, blocks and ref states that nothing reaches stay in the containers. `verify` counts them as
  unreached content and exits `0`.
- **Enforce a separation between an automated process's authority and the maintainer's.** The separation is an operating-system boundary
  (another account, machine or container), not a check prikk makes. [An Author Proposes, the Receiving Maintainer
  Seals](../guide/propose-work.md) shows the arrangement end to end.
  - Removing environment variables does not stop a seal: `prikk setup` keeps both seeds in `~/.config/prikk/`, and prikk finds them with
    no variable set.
  - Removing the process's access to `maintainer.seed` does stop it: `seal` refuses (``maintainer signing is required: …``), and `prikk
    key status` reads `usable: false` for the maintainer role.
  - A process that can write the repository can still `key generate` a new key, `trust maintainer add` it (no signature is needed) and
    seal under it. So the authoring process needs a repository of its own, with the receiving one out of its reach.
  - A copy that trusts only the owner's key does not trust such a seal. `bundle import` or `archive import` of that history into it exits
    `0`, and `verify` there exits `0` too, printing `received history signed by unadopted keys: <n>` and, for each object, a
    `received-unadopted [PRIKK-TRUST-RECEIVED-UNADOPTED]` line with the command that adopts the key. A seal that an open branch or a tag of
    the copy reaches is a `verify` failure (`repository has publication-trust issues`, exit `1`). What only closed branches reach is set
    aside.
- **Lock its own trust record.** The trust chain is evidence, not a lock: a chain checked only from its own root vouches for itself, so
  whoever can write `.prikk` can write the chain. The anchor does not catch the whole of `.prikk` restored to one older state.

## Related projects

These are separate projects, released separately; prikk's guarantees cover prikk, not them. Each is described in the words of its own
published README.

- [stikk](https://github.com/prikk-vcs/stikk): "a history browser and workbench for the prikk version control system".
- [planeter](https://github.com/prikk-vcs/planeter): "The forge for the prikk version-control system — the web service that hosts prikk
  repositories and the collaboration around them".
- [brygge](https://github.com/prikk-vcs/brygge): "carries version-control history from one system to another".

## Known limitations

How each state is reported and repaired is in [Durability and Recovery](durability-recovery.md) and [Integrity and
Recovery](integrity-recovery.md). This list is what no command repairs, and what costs more than you might expect.

**Damage and repair:**
- **A tail and damage are told apart by the checksum.** A tail is an incomplete record, or bytes that are not a record header, with
  nothing sound after it. A complete record whose checksum fails is damage, even when it is the last one, whatever its header says.
  - `verify` and `doctor` warn on a tail and fail on damage. `prikk doctor --repair-tails` truncates the tails of every file
    [listed here](integrity-recovery.md#doctor-repair-boundary) in one run, saving what it removes first, and refuses, changing nothing, if any of them has damage.
  - **Damage inside a file has no repair command.** The way out is a sound copy ([Backup and Restore](../guide/backup-restore.md#restore)).
  - **Two imports append behind a torn tail without checking for one.** `archive import` over a torn received index, and `bundle import --adopt`
    or `archive import --adopt` over a torn ref log, exit `0` and leave damage that `--repair-tails` refuses to cut. Run `prikk verify`
    before such an import, and `prikk doctor --repair-tails` if it warns of an incomplete tail. If it has happened, the way out is a bundle of
    each branch adopted in a new repository, not an archive ([Backup and Restore](../guide/backup-restore.md#restore)).
  - **Corruption across several fields of a last record** (a zeroed sector, say, touching the checksum and other fields together) can
    still read as a tail. The checksum rule resolves only one field's corruption against an otherwise intact record.
  - The object containers' short tails are reported (`verify` and `doctor` count trailing partial bytes per object type), and not
    repaired.
  - A scan for the next sound frame reads at most eight times the input. A scan the budget cuts short is damage, and in the queue it has
    no repair command.
- **An interrupted publication is finished by `prikk ref complete <ref>`,** by any adopted maintainer key. Running `sync seal` again
  refuses its own interrupted publication until then, and names `ref complete`. A lead that cannot be completed (an untrusted signer, a
  broken chain, a missing target) is dropped, by name, by `prikk doctor --rebuild-pointer-index`.
- **An object a dangling reference reaches** (an interrupted import or accept by an older prikk leaves one) fails `verify` until the same
  import is run again with the same bundle. Nothing in `doctor` clears it. One that nothing reaches is an unreferenced remnant: a warning,
  and `verify` exits `0`.
- **One damaged blob:** `cat --path` of an intact file at that point succeeds, and so does `tree --prefix` over intact files. Where the
  history cannot supply the damaged file either, `cat` of it, and a `tree` listing that includes it, fail whole. There is no salvage read
  that lists the sound files and names the damaged one.
- **Imported content stays.** Content imported under a key this repository has not adopted is stored, and `verify` reports it as received
  history signed by an unadopted key (information, exit `0`). A local branch or tag that reaches it is a publication-trust failure.
  Replacing the received pointer, or `prikk received remove`, leaves the objects; `verify` counts what nothing reaches as unreached. A copy
  of `.prikk/` taken before the import is the way back.
- **A received ref's chain is checked.** `bundle import` refuses, before any write, a bundle whose ref does not carry, or find here, every
  earlier ref state on its chain and every attestation its ref states require. `verify` reports a received tip whose previous state is
  missing, and an attestation (or its target block) that a ref state requires and the repository does not hold. No command writes a
  required attestation.
- **Windows residuals:** the new-name and rename cases that Windows has no primitive for are listed, each with its way out, in
  [Platform Support](platform-support.md#the-durabilitycontract-methods-on-windows).

**What a command reads:**
- **A cold commit below a checkpoint does not re-read old content.** A state root and a checkpoint's manifest commit to a blob's id, not
  its bytes, so neither `seal` nor a cold `commit` re-reads the content of a blob that no live file names. A commit that edits a damaged
  file as text refuses (it reads the old content); one that replaces, appends to, deletes, renames it, or touches another file, succeeds.
  `verify` reports the damage in every case.
- **The checkpoint record is a cache.** A restore, a fresh clone, or deleting `.prikk/cache/` removes
  `.prikk/cache/replay-verified-blocks.v1`, and a cold commit replays the whole history until the next `prikk verify` or `seal` writes it
  again. `verify` writes it whether or not it exits `0`.
- **A commit reads the queue twice,** so its cost grows with the number of queued commits, on purpose: a damaged queued commit is
  noticed before more work is stacked on it.
- **`sync seal` reads every stored recognition claim** (the whole claim container) to build a batch.
- **`extract --plan-only` costs the same as a real extraction:** it reads every file's content once, to measure it.

**Memory:**
- **A commit holds all new file content at once.** 64 files of 4 MiB each peaked at about 284 MiB. Large objects are not streamed or
  chunked.
- **One large object:** the measured peak was about 5 times the object for `commit`, about 3 times for `bundle import` and `sync
  accept`, and about 2 times for `seal` (one 100 MiB object).
- **`bundle preview`** holds the content of every file the delivery creates, for the length of the comparison.
- **The object index** is held in memory for the length of a write session. Its lookup is constant-time.
- **`extract`** peaks at about twice the largest single file it reads, not the point's total size: an unchanged file streams from its
  blob, and only a text file edited since the anchor is held. A damaged blob anywhere at the point refuses the whole extraction.
- **A file over 256 MiB** (the default per-object bound) cannot be archived or bundled: `archive export` refuses for any such object in
  the store, even when nothing reaches it (after `uncommit`, say), and `bundle export` for any the exported ref reaches. A store without
  an object nothing reaches comes from `bundle export --ref <branch>` and `bundle import --adopt` in a new repository
  ([Backup and Restore](../guide/backup-restore.md#what-an-archive-leaves-out-and-how-to-get-a-store-without-a-taken-back-commit)). Where a branch reaches
  the object, a copy of `.prikk/` is the backup.

## What scale to expect

Scale is a separate question from features: what happens as history gets deep, or the tracked file count gets large.

**How these were measured.** A release build on Linux, on the RFC 139 corpus profile `prikk-self` (a real project's shape; 155 tracked
files at depth 256); depth is the number of sealed blocks. The figures were taken when each mechanism below shipped (the sealing figures
on 0.48.0's release build, as its CHANGELOG entry, in `changelog/0.40-0.49.md`, gives them), not re-measured on every release. They describe shape and order of magnitude, not a guarantee for any
repository.

- **Sealing starts from a checkpoint.** `seal`, `merge` and `sync seal` start from the nearest checkpoint an adopted maintainer signed,
  and fold at most 63 blocks. A ref's first seal, and every 64th after it, writes a checkpoint. Medians of three samples:

  | | time |
  |---|---:|
  | one `seal` at depth 256 (an ordinary block) | 0.07 s |
  | one `seal` at depth 1,024 (an ordinary block) | 0.12 s |
  | the last ordinary block before a checkpoint, depth 1,024 | 0.46 s |
  | the `seal` that writes a checkpoint, depth 1,024 | 1.8 s |
  | `sync seal --claims` of a 64-block catch-up, depth 1,024 | 17.9–18.5 s |
  | cumulative time to build to depth 1,024 (three builds) | 279 s |

  **It is not flat:** at depth 2,048 an ordinary seal averaged 1.7 s over the last 16 blocks, and the build took 1,308 s. The fold and
  the checkpoint write grow with the size of the tree. One `seal` at depth 1,024 peaks at about 30 MiB (53 MiB for a checkpoint
  block), and a 64-block `sync seal` catch-up at 56–57 MiB.
- **Without a usable checkpoint, sealing walks the whole lineage.** A checkpoint no adopted maintainer signed, or one more than 63 blocks
  back, is not used. The full walk costs about 0.64 s per seal at depth 256 and 5.0 s at 1,024, grows roughly quadratically in total,
  and one seal at depth 1,024 peaks at about 1.8 GiB.
- **Checkout is close to linear in depth; `merge-evidence` a little worse; both are cheap at these depths.** From depth 32 to 256:
  `checkout --patch-plan` 36 → 152 ms, `checkout --patch-materialize` 125 → 591 ms, and `merge-evidence` 34 → 455 ms when the two sides
  only add files (69 → 473 ms when each side edits files edited before). Peak memory at depth 256 is about 11 MB for all of them. A
  `commit` that replays the whole history (no cache) took 69 ms at depth 33 and 494 ms at depth 256.
- **A `commit` that can use the cache costs about the same at any depth measured:** 39–44 ms at depth 256 between seals. The cache's
  independent full replay still runs every 64 uses.
- **Commit memory is flat up to about a thousand tracked files, then grows linearly,** at roughly 2 KiB per file: about 12 MiB at 1,000
  files and 140 MiB at 64,000. (Measured on 0.72.0, a release build on Linux: one file of 64,000 files of about 900 bytes changed and
  committed, three runs, 139 to 143 MiB.)
- **`cat` reads the one file it prints, and the few files a block after the point's checkpoint changes, not the whole tree.** `--max-bytes`
  bounds what `cat` writes, not what it holds. (Measured on 0.72.0, a release build on Linux: a 130-block history of 129 files of 1 MiB
  and one of 2 bytes, about 130 MiB. One run of `cat` of the 2-byte file read 1.7 MB from disk (all `read` calls of the process, counted with
  `strace`), where `tree` read 136 MB. Peak memory, three runs each: 11.5 to 11.8 MiB for `cat` of the 2-byte file, 12.0 to 12.8 MiB for
  `cat` of a 1 MiB file and 12.1 to 12.7 MiB for `tree`; one run of `prikk --version` took 11.5 MiB.)
- **What a first commit reads follows the size of the files it adds:** 4,000 files of 20 KB read about 81 MB, and doubling the file count
  doubles it. Adding one small file to a repository with a 256 MiB blob container peaked at 22 MiB, the same as with an 8 MiB one.

Two profiles were measured, at opposite ends of one axis and 46 times apart in breadth, so results are bracketed by two shapes rather than
interpolated across every shape. The sealing figures rest on three builds to depth 1,024 (and three to 2,048); the checkout and
`merge-evidence` figures on five depths (32 to 256), three samples each, so their exponents are direction, not a fitted curve; the
commit-memory figures reach 64,000 files. The machine was shared with other work, so absolute times can move by up to about two times
between runs: ratios within a table are the sturdier reading. All of it was measured on Linux.

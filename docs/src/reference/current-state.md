# Current State

What prikk does, what it does not do, and the limits to know before you rely on it. prikk is an early implementation and not a production replacement for Git. What changed, release by release, is in the CHANGELOG; what is not built yet is in [the open work](https://github.com/prikk-vcs/prikk/blob/main/ROADMAP.md). What an older release left in a repository is in [Release and Compatibility](release-compatibility.md#what-older-releases-left).

## What prikk does

- **The local core:** it initializes a repository, authors signed patches, seals them into blocks, shows history, verifies integrity, diagnoses and repairs the states [Integrity](integrity-recovery.md) lists, and checks out a branch or a point.
- **Merge:** it shows the evidence and the plan for two explicit sealed candidates, and runs a merge when the two sides are proven confluent. Otherwise it refuses and writes no object, queue record or ref.
- **The same history on every platform:** it authors, commits and checks out on Linux, macOS and Windows, with the same object ids ([Platforms](platform-support.md#non-linux-ci-conformance)).
- **Exchange as files:** `sync`, `bundle` and `archive` carry history between repositories as files, which any transport can carry.
  - A receiving repository judges what it receives by its own adopted keys. Received history stays under `remotes/`, and `bundle import` and `sync accept` move no local ref unless `--adopt` is given.
  - `bundle import --adopt` advances a branch that exists here, and `archive import --adopt` creates an absent one, only when every new state is signed by an adopted key ([Following a Shared Branch](../guide/shared-branch.md)).
  - Tags travel separately and are adopted under the receiver's own key (`sync adopt-tag`).
- **Keys:** a maintainer key is adopted, removed, retired from a recorded point, or rotated, and a trust change can be signed beforehand and applied without a seed. An author key can be retired in one repository of format 12 ([what that does and does not do](trust-threat-model.md#retiring-an-author-key-and-work-taken-back)). See [Trust and Threats](trust-threat-model.md).
- **Work taken back:** in a repository of format 12, `sync unaccept` takes accepted work back that is not yet sealed ([Sync](../guide/sync.md)).
- **Repository formats:** the default format is 10, the one `init` makes. The newest format is 12, the newest this prikk reads: `prikk format upgrade --to 12` makes it, and it is the format of `trust author retire` and `sync unaccept`.
- **The trust chain:** a repository of format 9 or later records each trust change as a hash-linked transition, and `verify` finds a broken chain and names a way out ([Trust and Threats](trust-threat-model.md#the-trust-chain)).
- **Signatures `verify` checks:** author signatures as trust-on-first-use continuity, and a locally published tag's maintainer signature ([what `verify` checks](trust-threat-model.md#what-verify-checks)).

## What prikk does not do

- **Replace Git in production.** There is no Git object compatibility and no transparent Git interoperability, and the repository format may still change ([Release and Compatibility](release-compatibility.md)).
- **Move bytes over a network.** prikk has no network code: no transport, no stored remote address, no discovery. An artifact moves over a channel you choose, and confidentiality is that channel's property, not prikk's.
- **Resolve a conflict.** A conflict is detected and refused, never resolved. There is no semantic merge.
- **Run plugins or audits, or produce attestations.** `seal` and `merge` require `--allow-no-audit`.
- **Manage keys beyond the operations above.** There is no hardware signing, keychain, passphrase, threshold, expiration or remote trust distribution, and no rule for who may adopt a key. No revocation of an author key reaches another repository, and there is no rotation and no expiry for author keys.
- **Ignore files by pattern.** `.prikkignore` takes literal path prefixes ([Ignoring Files](../guide/ignore.md)). A file sealed into history by mistake stays in history.
- **Remove stored objects.** Patches, blobs, blocks and ref states that nothing reaches stay in the containers. `verify` counts them as unreached content and exits `0`.
- **Enforce a separation between an automated process's authority and the maintainer's.** The separation is an operating-system boundary (another account, machine or container), not a check prikk makes ([Proposing Work](../guide/propose-work.md#if-the-two-must-share-an-account) shows the arrangement).
  - Removing environment variables does not stop a seal: `prikk setup` keeps both seeds in `~/.config/prikk/`, and prikk finds them with no variable set.
  - Removing the process's access to `maintainer.seed` does: `seal` refuses (*error: maintainer signing is required: …*), and `prikk key status` reads `usable: false` for the maintainer role.
  - A process that can write the repository can still `key generate` a key, `trust maintainer add` it (no signature is needed) and seal under it. The authoring process needs a repository of its own.
  - A copy that trusts only the owner's key does not trust such a seal: `verify` there fails where an open branch or a tag reaches it.
- **Lock its own trust record.** The trust chain is evidence, not a lock: whoever can write `.prikk` can write the chain, because a chain checked from its own root vouches for itself. The anchor does not catch the whole of `.prikk` restored to one older state.

## Related projects

These are separate projects, released separately. prikk's guarantees cover prikk, not them. Each is described in the words of its own README.

- [stikk](https://github.com/prikk-vcs/stikk): "a history browser and workbench for the prikk version control system".
- [planeter](https://github.com/prikk-vcs/planeter): "The forge for the prikk version-control system — the web service that hosts prikk repositories and the collaboration around them".
- [brygge](https://github.com/prikk-vcs/brygge): "carries version-control history from one system to another".

## Known limitations

This list is what no command repairs, and what costs more than you might expect. How each state is reported and repaired is in [Durability](durability-recovery.md) and [Integrity](integrity-recovery.md).

**Damage and repair:**
- **A tail and damage are told apart by the checksum** ([how](durability-recovery.md#a-write-never-buries-a-crash-state)). A tail is an incomplete record, or bytes that are not a record header, with nothing sound after it. A complete record whose checksum fails is damage, even when it is the last one; corruption across several fields of a last record (a zeroed sector, say) can still read as a tail.
  - `verify` and `doctor` warn on a tail and fail on damage. `prikk doctor --repair-tails` truncates the tails of [every file it lists](integrity-recovery.md#doctor-repair-boundary) in one run, saving what it removes first, and refuses, changing nothing, if any of them has damage.
  - **Damage inside a file has no repair command.** The way out is a sound copy ([Backup and Restore](../guide/backup-restore.md#restore)).
  - **Some imports append behind an incomplete end without checking for one.** `bundle import --adopt` and `archive import --adopt` over an incomplete end of the ref log, and `archive import` over one of the received index where it lands one received ref, exit `0` and leave damage that `--repair-tails` refuses to cut. (Where `archive import` lands more than one received ref, it exits `1` and is cut back, and the tail stays repairable.) Run `prikk verify` before such an import, and `prikk doctor --repair-tails` if it warns of an incomplete tail. If it has happened, the way out is a bundle of each branch, adopted in a new repository ([Troubleshooting](../guide/troubleshooting.md#after-a-command-that-writes-a-branch-was-stopped)).
- **An interrupted publication of one ref blocks every other publication** until `prikk ref complete <ref>` finishes it, with any adopted maintainer key ([Durability](durability-recovery.md#ref-pointer-and-ref-log-recovery)). It is not the repair that `--repair-tails` makes, and neither stands for the other.
- **An object a dangling reference reaches** (an interrupted import or accept by an older prikk leaves one) fails `verify` until the same import is run again with the same bundle. Nothing in `doctor` clears it. One that nothing reaches is an unreferenced remnant: a warning, and `verify` exits `0`.
- **One damaged blob:** `cat --path` of an intact file at that point succeeds, and so does `tree --prefix` over intact files. Where the history cannot supply the damaged file either, `cat` of it and a `tree` listing that includes it fail whole. No salvage read lists the sound files and names the damaged one.
- **Imported content stays.** Content imported under a key this repository has not adopted is stored, and `verify` reports it (information, exit `0`). A local branch or tag that reaches it is a publication-trust failure. `prikk received remove` and replacing the received pointer leave the objects. A copy of `.prikk/` taken before the import is the way back.
- **A received ref's chain is checked.** `bundle import` refuses, before any write, a bundle whose ref does not carry or find here every earlier ref state on its chain and every attestation its ref states require. `verify` reports a received tip whose previous state is missing. No command writes a required attestation.
- **Windows residuals:** the new-name and rename cases that Windows has no primitive for are listed, each with its way out, in [Platforms](platform-support.md#the-windows-residuals).

**What a command reads:**
- **A cold commit below a checkpoint does not re-read old content,** because a state root and a checkpoint's manifest commit to a blob's id, not its bytes. A commit that edits a damaged file as text refuses, because it reads the old content. One that replaces, appends to, deletes or renames it, or touches another file, succeeds. `verify` reports the damage in every case.
- **The checkpoint record is a cache.** A restore, a fresh clone, or deleting `.prikk/cache/` removes it, and a cold commit replays the whole history until the next `prikk verify` or `seal` writes it again. `verify` writes it whether or not it exits `0`.
- **A commit reads the queue twice,** so its cost grows with the number of queued commits, on purpose: a damaged queued commit is noticed before more work is stacked on it.
- **`sync seal` reads the whole recognition-claim container** to build a batch, and **`extract --plan-only` reads every file's content once**, as a real extraction does.

**Size:**
- **A file over 256 MiB** (the default per-object bound) cannot be archived or bundled. `archive export` refuses for any such object in the store, even when nothing reaches it (after `uncommit`, say), and `bundle export` for any the exported ref reaches. A store without an object nothing reaches comes from `bundle export --ref <branch>` and `bundle import --adopt` in a new repository ([Backup and Restore](../guide/backup-restore.md#what-an-archive-leaves-out-and-how-to-get-a-store-without-a-taken-back-commit)). Where a branch reaches the object, a copy of `.prikk/` is the backup.
- **Large objects are not streamed or chunked.** The memory that costs is in [What scale to expect](#what-scale-to-expect).

## What scale to expect

Scale is a separate question from features: what happens as history gets deep, the tracked file count gets large, or a delivery grows. Every figure is one machine's, from a release build on Linux, shared with other work: absolute times can move by about two times between runs, so ratios are the sturdier reading.

**Measured on 0.72.0.**

- **`sync accept` memory follows the largest object, plus a cost for each object** ([Sync](../guide/sync.md#memory)). Peak resident memory of `sync accept` into a repository that held one commit, three runs: 23.5 to 23.9 MiB for an artifact of 10,000 patches, each creating one small file (20,100 new objects, 4.5 MB), and 11.5 to 11.7 MiB for one of 400 patches (804 objects, 0.18 MB); `prikk --version` alone peaks at 12 MiB. The difference is about 650 bytes for each object.
- **A first adoption of a long branch** (`bundle import --adopt` of a bundle made with `--with-ref-log`, into a new repository; one small file edited in each state): from 500 to 2,000 states, doubling the states doubles the time. Wall time, median of three runs:

  | states | on tmpfs | on a btrfs disk | peak memory |
  |---:|---:|---:|---:|
  | 500 | 0.28 s | 6.0 s | 13 MiB |
  | 1,000 | 0.57 s | 12.1 s | 18 MiB |
  | 2,000 | 1.11 s | 24.9 s | 26 MiB |

  On the disk each state takes about 12 ms in these runs; tmpfs does not wait for a disk. One run of 9,999 states took 4.9 s on tmpfs (92 MiB) and 218 s on the disk, about 22 ms for each state.
- **Advancing a branch of 10,000 states by one state** (the same import, of a bundle one state longer than the branch the repository holds), three runs each: on tmpfs 0.10 s at 500 states, 0.21 s at 1,000, 0.42 s at 2,000 and 2.05 s at 10,000 (68 MiB); on the disk 2.4 to 2.7 s at 10,000 (63 to 66 MiB).
- **Memory follows the content a command holds.** Peak resident memory of random content, three runs each, the range:

  | what | peak |
  |---|---:|
  | `commit` of 64 files of 4 MiB each | 286.4 to 288.0 MiB |
  | `commit` of one 100 MiB file | 507.9 to 508.7 MiB |
  | `seal` of that commit | 208.3 to 208.8 MiB |
  | `bundle export`, `bundle import --adopt` and `sync accept` of that file | 305.7 to 309.1 MiB |
  | `bundle preview` and `extract` of that file | 207.6 to 208.1 MiB |

  `bundle preview` holds the content of every file the delivery creates, for the length of the comparison. `extract` peaks at about twice the largest single file it reads, not the point's total size: an unchanged file streams from its blob, and only a text file edited since the anchor is held. The object index is held in memory for the length of a write session, and its lookup takes constant time.
- **Commit memory is flat up to about a thousand tracked files, then grows linearly,** at roughly 2 KiB per file: about 12 MiB at 1,000 files and 140 MiB at 64,000. (One file of 64,000 files of about 900 bytes changed and committed, three runs, 139 to 143 MiB.)
- **`cat` reads the one file it prints, and the few files a block after the point's checkpoint changes, not the whole tree.** `--max-bytes` bounds what `cat` writes, not what it holds. (A 130-block history of 129 files of 1 MiB and one of 2 bytes. One run of `cat` of the 2-byte file read 1.7 MB from disk (counted with `strace`), where `tree` read 136 MB. Peak memory, three runs each: 11.5 to 11.8 MiB for `cat` of the 2-byte file, 12.0 to 12.8 for `cat` of a 1 MiB file, 12.1 to 12.7 for `tree`.)

**Measured on older releases, not repeated.** The figures below were taken when each mechanism shipped, on a profile named `prikk-self` that copies a real project's shape (155 tracked files at depth 256; depth is the number of sealed blocks). The sealing figures are from 0.48.0's release build, as its CHANGELOG entry gives them. They describe shape and order of magnitude, not a guarantee for any repository.

- **Sealing starts from a checkpoint.** `seal`, `merge` and `sync seal` start from the nearest checkpoint an adopted maintainer signed and fold at most 63 blocks. A ref's first seal, and every 64th after it, writes a checkpoint. Medians of three samples:

  | | time |
  |---|---:|
  | one `seal` at depth 256 (an ordinary block) | 0.07 s |
  | one `seal` at depth 1,024 (an ordinary block) | 0.12 s |
  | the last ordinary block before a checkpoint, depth 1,024 | 0.46 s |
  | the `seal` that writes a checkpoint, depth 1,024 | 1.8 s |
  | `sync seal --claims` of a 64-block catch-up, depth 1,024 | 17.9–18.5 s |

  **It is not flat:** at depth 2,048 an ordinary seal averaged 1.7 s over the last 16 blocks. The fold and the checkpoint write grow with the size of the tree. One `seal` at depth 1,024 peaks at about 30 MiB (53 MiB for a checkpoint block), and a 64-block `sync seal` catch-up at 56–57 MiB.
- **Without a usable checkpoint, sealing walks the whole lineage.** A checkpoint no adopted maintainer signed, or one more than 63 blocks back, is not used. The full walk costs about 0.64 s per seal at depth 256 and 5.0 s at 1,024, grows roughly quadratically in total, and one seal at depth 1,024 peaks at about 1.8 GiB.
- **Checkout is close to linear in depth, and `merge-evidence` a little worse; both are cheap at these depths.** From depth 32 to 256: `checkout --patch-plan` 36 → 152 ms, `checkout --patch-materialize` 125 → 591 ms, and `merge-evidence` 34 → 455 ms when the two sides only add files (69 → 473 ms when each side edits files edited before). Peak memory at depth 256 is about 11 MB for all of them. A `commit` that replays the whole history (no cache) took 69 ms at depth 33 and 494 ms at depth 256.
- **A `commit` that can use the cache costs about the same at any depth measured:** 39–44 ms at depth 256 between seals. The cache's independent full replay still runs every 64 uses.
- **What a first commit reads follows the size of the files it adds:** 4,000 files of 20 KB read about 81 MB, and doubling the file count doubles it. Adding one small file to a repository with a 256 MiB blob container peaked at 22 MiB, the same as with an 8 MiB one.

Two profiles were measured, at opposite ends of one axis and 46 times apart in breadth, so results are bracketed by two shapes and not interpolated across every shape. The checkout and `merge-evidence` figures rest on five depths (32 to 256), three samples each, so their exponents are direction, not a fitted curve.

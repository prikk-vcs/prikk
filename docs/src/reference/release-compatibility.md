# Release and Compatibility

This page says which formats a prikk release reads, what an older prikk cannot do with a newer repository or delivery, what older releases left in a repository, and how a release is made and checked.

## Core Caveats

- Prikk is pre-1.0 software and not a production Git replacement.
- The library APIs and the text output of the commands may change. What a repository keeps for ever, and what may change with a documented and tested migration, is the [Format Stability Contract](#format-stability-contract). For JSON, see [JSON](json.md#what-a-consumer-may-rely-on).
- There is no support window (only the latest release gets fixes), no LTS line, no date for 1.0 and no promise for the library API.
- The workspace version alone does not identify an official release: a release is its signed tag ([Version Numbers and Release Identity](#version-numbers-and-release-identity)).
- One maintainer makes the releases, under their own signing key. There is no second signer. Each absence is on purpose and named here, so that nobody discovers it after depending on it.

## Compatibility Surfaces

Prikk treats these as separate compatibility surfaces:

- Cargo crate source APIs and feature sets;
- command names, arguments, exit behavior and human-readable output;
- canonical object schemas, signature preimages, ObjectIds and identity domains;
- repository format, on-disk layout, and migration and refusal behavior; and
- source archives and published documentation.

Before 1.0, a minor release may change a documented Cargo or CLI surface when its release notes say so. A change of repository format comes with an accepted design and explicit directional read, write, migration and refusal behavior.

Release notes cannot authorize a silent change of identity. A change to a signature preimage, an ObjectId, a canonical identity schema or a domain needs an accepted design, a new explicit version or domain, refusal or migration behavior, and literal compatibility vectors. Existing identity versions are never reinterpreted.

## Format Stability Contract

The promise, as a user can rely on it:

> Any prikk release can read every object any prior **supported** release wrote, and verifies it to the same conclusion. Storage may require a migration step, which is documented and tested. Object identity and signatures never require one.

Every byte in a repository is in one of two categories, with opposite rules.

**Frozen for ever.** These bear verification and never change once shipped:

- The object-id preimage: the domain `PRIKK-OBJECT-ID-v1`, the type code (u16, big-endian), `schema_version` (u32, big-endian), the payload length (u64, big-endian) and the canonical payload, hashed with SHA-256.
- The canonical encoding of each `(object_type, schema_version)` pair that a shipped release has written.
- The signature preimage, for each signer role.
- The algorithm identifiers themselves (Ed25519, SHA-256), not only the algorithms.
- The patch-set digest preimage: the domain `PRIKK-PATCH-SET-DIGEST-v1`, the count (u64, big-endian), then each patch id, sorted ascending and deduplicated, 32 bytes each, hashed with SHA-256. It is a comparison value, not a stored object or an object id, but identity-bearing all the same: two prikk versions must produce identical bytes over the same patch set, or the comparison of two repositories means nothing across an upgrade.

**May change, with a tested migration.** The repository format version and the on-disk layout; the container framing, the object index and the WAL; the bundle exchange format.

Freezing is not "never add a field." A schema version is part of the object-id preimage, so a new field means a new schema version and new ids for the objects written under it, and no change to objects already written. The obligation is to keep every version ever shipped decodable for ever, hashing exactly as it did the day it was written.

If SHA-256 or Ed25519 is ever broken, a broken algorithm gets a **new** identifier, used by new objects. Every object already written verifies under the identifier it was written with. An existing identifier is never redefined, because that would change what past objects mean.

The obligation covers shipped releases, not every commit. A schema version or format that only ever existed in an unreleased build is owed nothing.

Formats 1 to 5 are not supported under this contract: prikk has never been used in production, so there is nothing to protect there.

## Repository Format Transitions

A new repository is format 10. `prikk init --repository-format 8|9|10` chooses the format ([Commands: Start](commands/start.md#init)). A repository moves up only by `prikk format upgrade`, which is explicit, verified and one way ([Commands: Check and repair](commands/repair.md#what-format-upgrade-does)): a plain upgrade stops at 10, and formats 11 and 12 are made only by `--to 11` and `--to 12`. So a prikk can be rolled back until a repository is upgraded or made at a format that prikk does not know. `prikk format show` prints a repository's format and writes nothing.

An upgrade moves the marker and the files its format adds, and nothing else stored: every repository of format 6 is already a valid format-7 one, every one of 7 a valid 8, and every one of 8 a valid 9 with no chain yet. **Never edit `FORMAT` by hand**: the marker does not change the on-disk shape it describes, and an edit skips the verification the upgrade requires.

A prikk that does not know a format refuses the repository at open, in every command, with `unsupported format version: <n>` as the first words, and writes nothing. The repository is not damaged. The way on is a newer prikk.

| format | what it adds to the one before | refused at open by |
|---|---|---|
| 6 | One container record per object id. A second signer's copy of a stored object is refused, naming the upgrade. | none in this table |
| 7 | Several container records per object id; the last one is authoritative. This is how one object carries several signers. | 0.44.0 and earlier |
| 8 | A repository path may be non-ASCII. Nothing stored differs from 7. | 0.56.0 and earlier |
| 9 | A trust change is a record appended to `trust/transitions.container`. `trust maintainer add` and `remove` record an unsigned transition and never read a seed; the policy and key containers keep the root epoch, and are not rewritten once a chain exists. In a repository of 6, 7 or 8 they write what they always wrote. | 0.60.0 and earlier |
| 10 | The chain's anchor, `.prikk/anchor/trust.container`, outside `trust/`. The one chain append writes it after the chain and the witness. At format 10 the anchor and the witness exist from `init` (empty) or `format upgrade`, and an absent one is a refusal, not an empty one. | 0.62.0 and earlier |
| 11 | One trust record kind, tag 5: it moves a retired key's point earlier (`prikk trust maintainer retire --key-id K --at …` of a key that is retired already). | 0.68.0 and earlier |
| 12 | The record that retires an author key (`prikk trust author retire`) and the log of work taken back (`.prikk/unaccepted.container`, made empty by the upgrade). | 0.71.0 and earlier |

How the anchor and the witness protect the chain is in [Trust and Threats](trust-threat-model.md#the-trust-chain). What format 12 does for a reader is in [Trust and Threats](trust-threat-model.md#retiring-an-author-key-and-work-taken-back) (retiring an author key, and work taken back) and in [Commands: Share with others](commands/share.md#sync-unaccept) (`sync unaccept`).

What an upgrade to each format writes, and what it refuses, is under `format upgrade` ([Commands: Check and repair](commands/repair.md#what-format-upgrade-does)). These points are about older prikk:

- **Format 11 is made on demand and never by itself.** `retire` of a retired key at format 9 or 10 is refused before any write, naming the format ([Troubleshooting](../guide/troubleshooting.md#moving-a-retired-keys-point-earlier-is-refused)). A record kind this prikk does not know is reported as written by a newer prikk (`PRIKK-TRUST-CHAIN-NEWER`), not as damage; a tag-5 record at format 9 or 10 is damage.
- **Format 12 cannot be undone.** `format upgrade --to 12` makes the empty log before it moves the marker. A stop between the two leaves a repository of the format it had, with an empty log that every prikk, an older one too, reads as before. A prikk older than 0.72.0 cannot read a trust record that holds a retirement: its `trust import` of one says *not a trust-record file: a chain record is not exactly one sound frame* and writes nothing ([Trust and Threats](trust-threat-model.md#retiring-an-author-key-and-work-taken-back)).
- **A format 9 to 12 repository's artifacts declare format 8.** [Bundle Format Transitions](#bundle-format-transitions) says what that lets an older prikk receive.

### What the restore reads

Over a lost or damaged marker on a populated repository, and over a marker of 6, 7 or 8 above a trust chain, witness or anchor that holds anything (which every command refuses until then), a plain `prikk format upgrade` restores the marker from what the repository holds and says which format it chose and why. It chooses:

| what the repository holds | format |
|---|---|
| no anchor | 9 |
| the chain's anchor | 10 |
| a chain record that moves a retired key's point earlier | 11 |
| a chain record that retires an author key, or the log of work taken back | 12 |

Only formats 11 and 12 hold those records, so the chain proves the format: the repository is judged as that format, and, as for `--to 11`, findings of what keys signed do not hold the restore back. A format-10 marker with no anchor is a refusal, after which the same verb moves it to 10. A format-10 repository that lost its anchor as well as its marker reads as format 9, and nothing can tell them apart; from then on the anchor does not protect it, until `prikk format upgrade` makes a new anchor from the chain as it is. `init` never labels a repository it did not make.

### Formats before 6

Formats 1 to 5 are rejected at open, each with an error naming the format found. There is no read-only fallback for any superseded format. Each move up to 6 made every older repository unopenable, with no in-place migration. Every later move is crossed in place.

To carry work across one of them, use `prikk bundle export` with a prikk that still opens the old repository, and `prikk bundle import` into a new one.

### Where a prikk suggests the upgrade

Upgrading an ASCII-only repository would cut older binaries off for nothing, so nothing prompts it. For a non-ASCII path, a format-6 or format-7 repository names `prikk format upgrade` in these places only:

- the refusal to author the path: `commit` refuses, and `worktree-status` counts it as `refused paths` in text and as `"authoring": "refused"` in `--format json`;
- the refusal of an artifact (`bundle import`, `bundle preview`, `archive import`, `sync accept`); the first three refuse one that declares format 8, whether or not it holds a non-ASCII path, and write nothing;
- the one warning that `verify` and `doctor` give when such a repository already holds a non-ASCII path.

Each names the path where there is one, the format needed and the command.

### Two releases reading one repository

Releases that open the same format can judge it differently. Neither is wrong about its own rule; a fleet that runs both on one repository sees both answers until every binary is the newer release.

| the repository | the older release | the newer release |
|---|---|---|
| A close over records that a removed or retired key signed, where only closed branches reach them ([Trust and Threats](trust-threat-model.md#what-verify-checks)) | 0.65.0: `verify` exits `1` with publication-trust issues, and so does `doctor` | 0.66.0 and later: `verify` exits `0`, counts the records as set aside on closed branches and lists each as `set-aside [PRIKK-TRUST-CLOSED-BRANCH-SET-ASIDE]`; `doctor` exits `0` |
| A received history that does not replay, which nothing local reaches | 0.70.0: `verify` exits `1`, while the history is held and after `prikk received remove` | 0.71.0 and later: a note, and `verify` exits `0` |
| A first adoption (`bundle import --adopt`, `archive import --adopt`, `merge`) of history that fails `verify` | 0.70.0 adopts it | 0.71.0 and later refuse it |
| The commit index | 0.63.0 and earlier do not read `.prikk/cache/commit-index.v2`; they rebuild their own `commit-index.v1` | `commit` keeps `commit-index.v2` |
| `prikk log` over one repository | 0.72.0 and earlier: lists the chain of the ref's states (`log-report-v1`), which leaves out the blocks between two states: the blocks a branch was made from, and the other side of a merge taken in one delivery | 0.73.0 and later: lists the history behind the ref or the block from the newest block to the root (`log-report-v2`); `log --positions` lists the chain of states, and its JSON is the document 0.72.0 printed, byte for byte |
| A log of work taken back under a format marker below 12 | 0.72.0: `verify` exits `0` and reads it as nothing taken back | 0.73.0 and later: `verify` exits `1` and names `prikk format upgrade --to 12`; commands that must know what was taken back refuse |

**Deliveries.** An archive (plain and with `--adopt`) and a bundle from 0.73.0, from a repository of format 10 or of 12, are imported by every release from 0.60.0 to 0.72.0 with exit `0`, and `verify` reads `0` (measured on the published releases, each into a repository that had adopted the sender's key first); so is the sync artifact of 0.73.0 by 0.72.0. What 0.72.0, 0.71.0 and 0.70.0 send (an archive, a bundle, a bundle made with `--with-ref-log`; plain and with `--adopt`) is imported by 0.73.0 into a repository of 10 and of 12 the same way, and so is their sync artifact. One limit: 0.69.0 and older refuse a bundle made with `--with-ref-log`, with a refusal that reads like damage ([Commands: Share with others](commands/share.md#bundle-export)). A prikk older than 0.72.0 cannot open a repository of format 12 at all.

### What older releases left

Some things an older release made outlive it, and this prikk meets them.

- **A seed with no key-id file.** `prikk setup` and `prikk key generate --out` of 0.44.0 and earlier wrote the seed alone, so it signs under the shared legacy id `author` or `maintainer`. [First Run](../guide/first-run.md#a-seed-with-no-key-id-file) says what that means and how to move to a distinct id.
- **A part-written key file.** `setup` and `key generate --out` of 0.58.0 and earlier created a seed or key-id file and then wrote it, so a kill between the two could leave it empty or part-written in the key directory. This prikk publishes each key file whole, and every reader of a seed refuses a part-written one by name and names both files to remove ([Troubleshooting](../guide/troubleshooting.md#error-path-holds-n-bytes-not-a-whole-seed-64-hex-characters-and-a-newline-as-an-interrupted-setup-or-key-generate-leaves-it-)).
- **A release archive with no licence files.** Archives of 0.56.0 and earlier carry neither `LICENSE` nor `THIRD-PARTY-NOTICES`. The installer says so when it installs one, and installs the binary.
- **A ref log damaged by a stopped write.** `seal` and `ref complete` of 0.60.0 to 0.72.0, `sync seal` of 0.72.0 and an adopting import of 0.71.0 and 0.72.0 could write a record behind an incomplete end of the ref log that was not their own, and report success. `verify` exits `1` on such a repository, with this prikk as with the one that wrote it, and `commit` and `seal` refuse. None of the history is lost, and this prikk does not repair the log: [Troubleshooting](../guide/troubleshooting.md#after-a-command-that-writes-a-branch-was-stopped) takes each branch to a new repository.
- **An interrupted-checkout marker that names a tag.** A `checkout` of a tag by 0.63.0 to 0.72.0 refused at its last write, with the marker set, and `commit` and `branch switch` refused from then on. This prikk reads such a marker as naming nothing: `prikk branch switch <the current branch>` gets the repository out.
- **Temporaries with no writer token.** A file that an atomic replace of 0.60.0 or earlier left has no writer token in its name, so `doctor --remove-stale-temps` lists it as unjudgeable and removes it only with `--force`. A temporary that a stopped worktree write of 0.63.0 through 0.70.0 left is named `<file>.tmp.<pid>.<random>`, beside the file it was to replace; the verb lists it beside a file the branch tracks and does not remove it, `--force` included, because nothing in the name says who wrote it. Delete it yourself. A stopped write of 0.71.0 and later has the token, and the verb removes it once its writer is gone ([Commands: Check and repair](commands/repair.md#--remove-stale-temps)).
- **A temporary committed as a file.** `commit` of 0.62.0 and earlier recorded a `<name>.tmp.<number>.<32 hex digits>` file that a killed write left, as a new file of yours. It is tracked history: delete it and commit, or, while that commit is still queued, `prikk uncommit <patch-id>`.
- **A worktree record that says nothing was written.** `prikk init` of 0.56.0 through 0.63.0, run in a directory whose repository had history, wrote a worktree record saying that no branch had been written there. `commit`, `branch switch` and `checkout` read it as such, and their messages say so. [Troubleshooting](../guide/troubleshooting.md#the-worktree) has the way out under each message.
- **A worktree record behind its branch.** A `branch switch` of 0.63.0 or earlier that stopped after it wrote the files and before it wrote the record leaves no marker. `doctor` warns `PRIKK-DOCTOR-WORKTREE-RECORD-BEHIND` ([Troubleshooting](../guide/troubleshooting.md#prikk-doctor-worktree-record-behind)).
- **A marker left by a cancelled import.** An `archive import --adopt` that a prikk of 0.68.0 or older cancelled leaves the interrupted marker on a current branch that has no published history. `commit`, `status` and `doctor` name `prikk branch switch <the current branch>`; the switch says nothing was published, writes no file and clears the marker ([Commands: Record your work](commands/record.md#the-interrupted-marker)).
- **Files another branch left in the worktree.** Through 0.63.0 a checkout of one branch over another left the first branch's files that the second does not have, and so did a `branch switch` away from a closed current branch, or over a current-branch pointer that was unreadable or named no branch. The next `commit` recorded them as new files of yours. This prikk's checkout refuses and its switch removes them, but neither finds files already left: the worktree's record names what was written, so the left files are files you added, as far as prikk can tell. Read `prikk worktree-status` before the next `commit`. The check rests on the worktree's record; where there is none, or it is behind, it does not hold.
- **Modes recorded on FAT or exFAT.** Through 0.63.0 a `commit` on FAT or exFAT recorded the mode the mount shows: `100755` for every file on exFAT, `100644` on FAT (a script's bit lost). That history is not rewritten. To put it right, copy the repository to a Linux filesystem, `chmod +x` the files that are programs, then `prikk commit` (it records a `change-perm` for each) and `prikk seal`.
- **An archive written by 0.51.0.** `archive export` of 0.51.0, in a repository that had accepted a sync artifact or where a text file was edited, sealed and later deleted, wrote an archive that 0.51.0's own `archive verify` and `archive import` refused. This prikk checks exactly what the store checks, and imports such an archive when its source repository verified clean. 0.51.0 also wrote an object over the 256 MiB bound, which only `archive verify` or `archive import` then refused.
- **A repository with no recovery log.** `init` of 0.48.0 and earlier made no `.prikk/recovery/log`. This prikk creates it at the repository's first write, exclusively. That is a new name, so on Windows a power loss in the same boot can lose it, and with it the entry of a repair made in that boot, while keeping the truncation ([Platforms](platform-support.md#the-windows-residuals); [Durability](durability-recovery.md#wal-replay-and-tail-handling)).
- **A repository with no archive import journal.** `init` of 0.69.0 and earlier made no `.prikk/import/journal`, and each `archive import` removed the empty file the last one left and created another. `init` of this prikk creates it empty; a repository made earlier gets it at its first write command, exclusively (an import is that command when it is the first), and every import then writes into it. That is a new name only once, so on Windows a power loss in the same boot as that creation can lose it, while keeping the objects the import appended ([Platforms](platform-support.md#the-windows-residuals)).
- **An import journal of version 3.** 0.69.0 and later write it. A prikk of 0.68.0 or older cannot read it: `archive import` and `doctor --cancel-import` refuse with *error: integrity error: import journal version 3 is not one this build knows how to read*, and write nothing. Finish or cancel the import with the prikk that began it, or upgrade. This prikk also reads versions 1 and 2.
- **Directories an older `init` made.** `objects/` and its type subdirectories, `quarantine/`, `refs/by-id/` and `refs/logs/` were made by `init` before ref and object storage moved into containers. Nothing writes into them and nothing checks them at open, so they stay harmlessly; one dormant diagnostic still reads `objects/` if it is there ([Repository Layout](repository-layout.md#object-store)).
- **A tag object of 0.22.0 and earlier.** The tag object gained `patch_set_digest` and `patch_count` at schema 1 without a new schema version, so a tag object that 0.22.0 or earlier wrote does not decode here, and a current one does not decode there. It reaches `prikk verify`, not only `prikk tag list`.
- **A lock an older prikk wrote.** A lock written by 0.56.0 or earlier records no start time, so `prikk unlock` and `prikk doctor` list its holder as *unknown*: `--yes` refuses it, and `--force` clears it once you have confirmed that no prikk process is using the repository ([Locking](concurrency-locking.md#what-the-three-liveness-words-mean)).
- **A received signature with a time in it.** An import of 0.66.0 or earlier kept a received signature whatever its `created_at` held, a field the signature does not sign, so a store that received one still holds it. 0.67.0 refused such a delivery, and so refused the archive and the bundle that store made. This prikk writes `0` there when it imports (`bundle import`, `archive import` including the ref log an archive carries, and `sync accept`), and `bundle verify`, `bundle preview` and `archive verify` say nothing of it. It does not rewrite what is stored; such a store restores from its own archive. A 0.67.0 binary still refuses that store's archives, and its bundles of a branch that reaches it (`signature-created-at-not-zero`). Restore the archive with this prikk into a fresh directory, which writes `0`, and the 0.67.0 peer accepts what that makes ([Data Model](data-model.md) says where the field stands).
- **A delivery with a signature that does not verify.** `archive import` (plain and with `--adopt`) and `bundle import` of 0.61.0 to 0.69.0 stored a delivery whose block carried another key's signature under the id of a key the repository had retired, at a point that reaches the block. `prikk verify` then exits `1` and `doctor` reports an error, for each such block and ref-state: `PRIKK-TRUST-PUBLICATION-INVALID-SIGNATURE`, *carries a MAINTAINER signature by retired key \<id\> that does not verify*. No `prikk trust` command changes it. This prikk refuses such a delivery before its first write (`forged-publication-signature`). The way out depends on what reaches the object ([Troubleshooting](../guide/troubleshooting.md#way-out-a-publication-signature-did-not-verify-a-signature-that-does-not-verify-cannot-be-answered-by-a-key--verify-doctor-prikk-trust-publication-invalid-signature)).
- **One key under two ids.** `trust maintainer add`, `rotate --to` and `trust apply` of 0.67.0 and earlier adopted a public key that an id already held under a second id. 0.68.0 refused that, but still took back a removed id after a pair made earlier. This prikk refuses each of them ([Commands: Trust](commands/trust.md)). A repository that already holds such a pair is not changed: `verify` reads it as before, `trust maintainer list` marks each of the two ids, and `doctor` warns `PRIKK-DOCTOR-ENDED-KEY-STILL-ADOPTED` where retiring or removing one id did not stop the key, which still seals under the other ([Troubleshooting](../guide/troubleshooting.md#error-precondition-not-met-maintainer-key-id-id-is-already-adopted-with-a-different-public-key-)).
- **A closed branch opened by sealing onto it.** A prikk of 0.64.0 or older never asks whether a branch is closed, so its `seal` opens a closed branch, and `ref complete` finishes such an interrupted publication as it was written.

## Bundle Format Transitions

The bundle exchange artifact (`prikk bundle export` and `import`) carries its own magic and version, independent of the repository format. `bundle export` always writes `PBNDL003`. It adds a self-describing manifest section after the author-key section, which `PBNDL002` has no room for, so an older client meeting a newer bundle refuses it outright by its own magic check. The manifest names the repository format and the exporting prikk's version, and states that a bundle is one ref's closure only: other refs of the source repository are not included, and the bundle makes no claim about them. `bundle export` and `bundle verify` print it.

**A receiver checks the declared format.** `bundle verify`, `bundle preview` and `bundle import` refuse a number this build does not know. `bundle preview`, `bundle import` and `archive import` refuse an artifact that declares format 8 when the receiving repository is format 6 or 7, naming `prikk format upgrade` and writing nothing.

**An artifact declares its sending repository's format.** Every artifact from a repository of format 8 declares 8, and 0.55.0 and 0.56.0 refuse it: an archive at once, before any write; a bundle, whose declaration those versions ignore, only if it carries a non-ASCII path. A repository of format 9, 10, 11 or 12 declares 8 too. What each adds to format 8 (the chain, its anchor, one trust record kind, the log of work taken back) never travels, so nothing an artifact carries needs more than 8, and a receiver that knows format 8 imports it. No export writes a number above 8, and a receiver refuses one as a number it does not know. A repository of format 10 and one of format 12 import what the other exported.

**The chain never travels.** `bundle export`, `archive export` and `sync` carry no transition, and `import`, `bundle import --adopt`, `sync accept` and `sync seal` never adopt a key, a transition or a retirement from an artifact. An archive from a repository with a chain carries the adopted set the chain derives in its trust sections (one policy snapshot and the key material of every key the repository bound), which `archive verify` reads as the carried, never-adopted keys. One from a repository with no chain carries its containers' bytes.

**`PBNDL001` and `PBNDL002` bundles are accepted on import.** This is read compatibility only: read what an older client wrote, write only the current format. It keeps the migration path above usable, because an old repository can be opened only by an old prikk, and that prikk produces only a `PBNDL001` bundle. A `PBNDL001` bundle decodes like a `PBNDL002` one whose author-key section is empty, which decodes like a `PBNDL003` one whose manifest section is absent. The patches of a `PBNDL001` bundle read `Unverifiable`, as any patch does whose author key material this repository never recorded, and the `verify` report of a `PBNDL001` or `PBNDL002` bundle says that no manifest is present.

## Minimum Supported Rust Version

The workspace's declared minimum Rust version is exactly 1.85.0. The locked product workspace must check, test and build on that toolchain:

```sh
cargo +1.85.0 check --workspace --all-targets --locked
cargo +1.85.0 test --workspace --locked
cargo +1.85.0 build --workspace --locked
```

**MSRV rise policy.** The floor cannot go lower: it is the edition-2024 minimum. It rises only when a dependency or language requirement forces it, never for convenience, and a rise is a minor-version event. The release's `CHANGELOG.md` names, under `### Upgrading`, the dependency or language feature that forced it. A rise whose cause is not recorded is indistinguishable from a rise for convenience, which this policy forbids.

Strict Clippy runs on current stable, because its lint set changes between compiler releases. Current-stable quality gates are separate from minimum-version compatibility.

## Patch Releases

A patch release must not intentionally break a documented surface. An unavoidable correctness or security break uses a minor release, unless a committed emergency exception is accepted before tagging. The exception cannot waive identity versioning.

## Version Numbers and Release Identity

One version covers the whole workspace: the workspace `version` and the internal crate pins carry it together. In v0 a release with any runtime change is a minor bump, and a release that changes no runtime source (installer, metadata, docs) is a patch. Breaking changes happen before 1.0. Each is stated in the CHANGELOG under `### Upgrading`, with the migration in one line, and is why the crates say *"API may change without notice before 1.0"*.

A release is its **signed, annotated tag**. Tags are unprefixed versions such as `0.42.0`, not `v0.42.0`. List them in version order:

```sh
git tag --sort=-v:refname
```

Plain lexical sorting can make older `0.9.x` tags appear newer than `0.17.x` tags. An untagged build is a development build, even when `prikk --version` equals the latest release.

## How prikk releases

A release is a theme delivered, not a date reached. `main` is the next release in progress: every commit on it has passed the local gates ([Development](../contributing/development.md)) and CI. A cut is made on the maintainer's word, in this order.

1. **Preparation.** At the start of the cycle, `cargo update --dry-run --verbose` is read, and what the minimum Rust version allows is applied as the cycle's first commits; an offer that needs a newer Rust is not taken. Before the cut, every `--help` synopsis and description is checked against the binary, the CHANGELOG against the commits after the last tag, and the messages in the documentation against the binary, and the root-export diff, the package footprint and the memory ratio are read. A smoke script that covers every shipped feature runs against any `prikk` binary. Findings are fixed as their own commits.
2. **Review.** Every commit on `main` is reviewed. The local gates run on the exact commit of the cut, and the smoke script runs against a release build of it.
3. **Push, then CI green** on every job, including the Windows and macOS suites, the only place platform code runs. Then the build is rehearsed on the exact commit that will be tagged: dispatching `release-build.yml` (`gh workflow run release-build.yml --ref main`) builds and packages every release target, runs each Linux target's second build, and publishes nothing. Every job must be green, and each Linux artifact's `.build-info.txt` must carry `runner-image:` and `second-build: equal`. The Release workflow calls the same file, so the cut cannot differ from what was rehearsed, and no version number is spent finding out that a build step fails.
4. **Tag.** Annotated, signed with the repository's configured GPG key, verified with `git verify-tag --raw <tag> 2>&1 | grep VALIDSIG`, then pushed. The tag's message has the project name followed by the version as its subject, a blank line, and `Release notes: https://github.com/prikk-vcs/prikk/releases/tag/X.Y.Z`; tags of 0.47.0 and earlier have the bare version. The Release workflow refuses to build unless the commit's most recent CI run on `main` completed successfully, builds the release targets and publishes the assets. **A tag is never moved or re-signed**; a mistake ships as the next patch release.
5. **Verify the artifact.** Download the Linux asset, check its sha256 against the published file, read its build-info (commit and tag), run its `--version`, and run the smoke script against it: what is checked is the bytes users get, not the tree they came from.
6. **Publish on the maintainer's word, per release.** The crates in dependency order, from a detached worktree at the tag, each confirmed on the registry index; then `cargo install prikk --version X --locked` and the smoke script once more against what crates.io serves.
7. **Tell the consumers.** The CHANGELOG is the record. A project that builds on something a release changed hears about it directly, starting from the section's `### Output changes`.

**The Release page carries that version's CHANGELOG section in full**, so the notes are read there and not behind a link to a file that is reorganised over time. The signed tag covers the source at the tagged commit, and the section is part of that commit: verify the tag (as in [Verifying a release](https://github.com/prikk-vcs/prikk/blob/main/SECURITY.md)) and read the same section from the tagged tree (`git show X.Y.Z:CHANGELOG.md`) to compare it with the Release page. The tag does not cover the binaries.

**Rebuilding a Linux binary.** Rebuild as the Release page says, with the `rustc` the build-info names:

```sh
RUSTFLAGS="$(python3 scripts/reproducible_rustflags.py)" cargo build -p prikk --release --target <triple> --locked
```

Compare `sha256sum` of the rebuilt `target/<triple>/release/prikk` with `tar -xzOf prikk-<triple>.tar.gz prikk | sha256sum` (the archive's own bytes carry file times, so the archive's checksum is not the comparison).

The page claims equality only for a target whose `.build-info.txt` records `second-build: equal`: the release job rebuilt it at a second checkout path on the same runner image and failed unless the two values were equal. The bytes also depend on the system's C toolchain, so rebuild on a system with the same `cc`, `ld` and `.comment` lines (the build-info records them as `system-cc:`, `system-ld:` and `binary-comment:`; the system's `ld` is not always the linker that linked the binary). A different hash on a different C toolchain is not a finding. If a pair that the page claims is not equal on the same C toolchain, the sentence is false, and the next patch release says so; the release's notes are not corrected in place.

Each release section leads with what a reader must know, each block only when it has something in it: `### Security` (with the advisory id where one is published) and `### Upgrading` (what to do after upgrading). Then come the `Added`, `Changed`, `Deprecated`, `Removed` and `Fixed` entries, and last `### Output changes`, what a program that reads the CLI will see differently. Each refusal, note and `doctor` finding whose words changed in the cycle is named there.

**The release commit** changes the version and its pins, the lockfile's member versions and the CHANGELOG heading, dated the day it is prepared, and nothing else. The release that opens a block of ten (0.70.0, 0.80.0, …) also moves the finished block from `CHANGELOG.md` into `changelog/0.N0-0.N9.md`, unchanged, in that commit: `CHANGELOG.md` holds one block.

**What blocks a cut, without exception:** any red gate; any commit on `main` that has not been reviewed; CI not green on the release tree; a `--help` text that is false on the shipped binary.

## What protects a release, and what deliberately does not exist

**Protects:** signed tags on a key that one known person holds; checksums and build-info published beside every asset; the release-policy gates on every push in CI; `cargo audit` and the dependencies, each at an event and none by a calendar: a standing local gate when something changes (`--no-fetch`, in [`CONTRIBUTING.md`](https://github.com/prikk-vcs/prikk/blob/main/CONTRIBUTING.md)), `cargo audit` against a freshly fetched advisory database on every release candidate, and GitHub's Dependabot alerts when an advisory is published, because a new advisory can arrive with nobody touching the code; the smoke script run against the artifact, not the tree; publication by a person after the artifact is verified; and never unpublishing. A bad version is superseded by a patch release, and yanked only on the maintainer's word, with a CHANGELOG line saying why.

**Does not exist, on purpose, in v0:** a second signer; a list of release keys (one key signs every tag); a support window; a promise for the library API; publication from CI; `cargo deny` as a configured gate. A checksum on a downloaded binary proves integrity of transport. Whatever you obtain, verify its content with `prikk verify`.

## Release-Policy Checks

Run `cargo run --locked -p prikk-release-policy -- check` from the repository root to execute the release-evidence schema and sequence fixture tables. It asserts date-time formats, rejects unknown schema assertions, fails when computed validity differs from a fixture's expected outcome, and leaves the worktree unchanged. It is one of the gates every candidate runs locally (see [`CONTRIBUTING.md`](https://github.com/prikk-vcs/prikk/blob/main/CONTRIBUTING.md)), and CI's `policy` job runs it with the other release-policy gates on every push.

Every review and release record states the commands actually observed, and what was unavailable or inapplicable. Nothing (`cargo audit`, registry publication, a GitHub Release, Pages) is reported as passed unless it was observed for that exact release.

Design: [RFC 114](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/114-format-stability-contract.md) and [RFC 152](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/152-how-prikk-releases.md)

# Release and Compatibility

This page defines Prikk's current pre-1.0 compatibility and official-release policy. It separates
source versioning, Git release identity, external distribution, and evidence so a release does not need
later housekeeping to become truthful.

For repository format details, see [repository layout and authority](./repository-layout.md). For
identity-bearing objects, see the [data model](./data-model.md). For persistence limits, see
[durability and crash recovery](./durability-recovery.md).

## Core Caveats

- Prikk is pre-1.0 experimental software, not a production Git replacement.
- The library APIs and the text output of the commands may change. What a repository keeps for ever, and what may change with a
  documented and tested migration, is the [Format Stability Contract](#format-stability-contract); for JSON, see
  [What a consumer may rely on](json.md#what-a-consumer-may-rely-on).
- There is no support window, no LTS line and no date for 1.0.
- The workspace version alone does not identify an official release.
- Current release checks are partly manual. `cargo deny` is not a configured gate. **`cargo audit`
  is**: it runs as a standing release gate locally (`--no-fetch`, in [`CONTRIBUTING.md`](https://github.com/prikk-vcs/prikk/blob/main/CONTRIBUTING.md))
  and as a scheduled CI job every Monday against a **freshly fetched** advisory database
  (`.github/workflows/security-audit.yml`), so an advisory that arrives without any code change is
  still caught.
- **Releases are made by one maintainer under their own signing key**, by the procedure in
  [RFC 152](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/152-how-prikk-releases.md) — see [How prikk releases](#how-prikk-releases) below. In v0 there is
  **no second signer, no support window** (only the latest release gets fixes) **and no promise for the
  library API**. Each is absent on
  purpose and named here so nobody discovers it after depending on it.
- **Every release tag is signed by the maintainer key and verified before it is pushed.** A list of release keys is made the day a second maintainer with a release key exists
  ([§ What changes as the project grows](#what-changes-as-the-project-grows)).

## Compatibility Surfaces

Prikk treats these as separate compatibility surfaces:

- Cargo crate source APIs and feature sets;
- command names, arguments, exit behavior, and human-readable output;
- canonical object schemas, signature preimages, ObjectIds, and identity domains;
- repository format, on-disk layout, and migration/refusal behavior; and
- source archives and published documentation.

Before 1.0, a minor release may intentionally change documented Cargo or CLI surfaces when release
notes identify the change. Repository-format changes additionally require an accepted governing RFC
with a new format/schema where applicable and explicit directional read, write, migration, and refusal
behavior.

SemVer and release notes cannot authorize silent identity mutation. A signature preimage, ObjectId,
canonical identity schema, or domain change requires accepted design authority, a new explicit version
or domain, refusal or migration behavior, and literal compatibility vectors. Existing identity
versions are never reinterpreted.

## Format Stability Contract

**RFC 114, answering badge criterion 2** — what minimum must never change for a verification claim
made today to hold in ten years. Stated as a promise a user can rely on:

> Any prikk release can read every object any prior **supported** release wrote, and verifies it to
> the same conclusion. Storage may require a migration step, which is documented and tested. Object
> identity and signatures never require one.

This splits every byte in a repository into two categories, and they have opposite rules.

**Frozen forever — verification-bearing, never changes once shipped:**

- The object-id preimage: `OBJECT_ID_DOMAIN` (`b"PRIKK-OBJECT-ID-v1"`) ‖ type code (u16 BE) ‖
  `schema_version` (u32 BE) ‖ payload length (u64 BE) ‖ canonical payload, hashed SHA-256.
- The canonical encoding of each `(object_type, schema_version)` pair that has ever been written by a
  shipped release.
- The signature preimage, per signer role.
- The algorithm identifiers themselves (Ed25519, SHA-256) — not merely the algorithms.
- The patch-set digest preimage (RFC 115 Stage 1, design-v1.md §5/D4): `PATCH_SET_DIGEST_DOMAIN`
  (`b"PRIKK-PATCH-SET-DIGEST-v1"`) ‖ count (u64 BE) ‖ each patch id, sorted ascending and
  deduplicated, 32 bytes each, hashed SHA-256. Not itself a stored object or an `ObjectId` — a
  comparison value, following `MerkleRoot`'s shape — but identity-bearing all the same: two prikk
  versions must produce identical bytes over the same patch set, or the "are these two repositories
  the same?" comparison it exists for means nothing across an upgrade.

**May change, and must carry a tested migration path:**

- Repository format version and on-disk directory layout.
- Container framing, the object index, the WAL.
- The bundle exchange format.

Freezing is not "never add a field." A schema version lives inside the object-id preimage, so a new
field means a new schema version and new ids for objects written under it — with no change whatsoever
to objects already written under an earlier schema version. The obligation is to keep every version
ever shipped decodable forever, hashing exactly the way it did on the day it was written — not to stop
evolving.

**If SHA-256 or Ed25519 is ever broken:** a broken algorithm gets a **new** algorithm identifier, used
by new objects going forward. Every object already written continues to verify under the identifier it
was written with, unchanged. An existing identifier is never redefined — doing so would retroactively
alter what past objects mean, which is exactly what this contract exists to prevent.

**The obligation covers shipped releases, not every commit.** A schema version or format that only
ever existed in an unreleased build is owed nothing under this contract; what shipped is permanent,
what merely existed in git history is not.

**Formats 1 through 5 are not supported under this contract** (owner decision, RFC 114 §5.3) — prikk
has never been used in production, so there is nothing to protect there. See
[Repository Format Transitions](#repository-format-transitions) below for what that means for each
retired format specifically.

## Repository Format Transitions

New repositories use format **10** and schema-2 Blocks with replay-derived clean-state Merkle roots.
Format 7 is format 6 plus one rule: an object id may hold several container records, and the last one
is authoritative — which is how one object carries several signers. Format 8 is format 7 plus one rule:
**a repository path may be non-ASCII** (0.57.0). Nothing stored differs between 7 and 8, so the format's job
is to cut older binaries off cleanly: a prikk that does not know format 8 refuses the repository at open,
uniformly, with `unsupported format version: 8`, instead of reading a non-ASCII path as damage (0.55.0) or
silently admitting it from an archive. An ASCII-only repository never needs to move.

**Format 9 is format 8 plus one rule: a trust change is a record appended to `trust/transitions.container`** (0.61.0, the trust chain, RFC 172 §3A). In a format-9
repository `prikk trust maintainer add` and `remove` record an **unsigned** transition at the trust tip, with the arguments, exit codes and output they always had, and
they never read a seed; the policy and key containers keep the **root epoch** (the adopted set the chain began from) and are not rewritten once a chain exists. In a
format-6, 7 or 8 repository they write exactly what they always wrote. Nothing stored differs between 8 and 9, so **0.61.0's and 0.62.0's `prikk format upgrade` to 9 wrote the marker, and the replay-verified cache its `verify` writes (`.prikk/cache/replay-verified-blocks.v1`, a cache `verify` rebuilds), and nothing else**: no
record and not even the container, which the first trust change after the upgrade creates (0.63.0's upgrade goes to 10 and writes more, below). The format's job is, as format 8's, to cut older binaries off cleanly: a prikk
that does not know format 9 (**0.60.0 and earlier**) refuses the repository at open, uniformly, with `unsupported format version: 9` (measured on the published 0.60.0),
instead of reading the root epoch and trusting a key that was removed, or refusing one that was added. **New repositories were format 9 from 0.61.0 to 0.62.0 (and are format 10 from 0.63.0, below), unless `prikk init --repository-format 8` (0.62.0) asked for the previous format**, which 0.60.0 opens; an existing one moves only by
`prikk format upgrade`, so a server's prikk can be rolled back until a repository is upgraded or made at a format it does not know. **`prikk format show [path] [--format json]` (0.62.0) prints a repository's format**, read-only, so a server that replaces repositories by fresh stages can make each stage at the live repository's format (`init --repository-format <n>`) and keep the property that the operator, by `prikk format upgrade`, not a write, decides when an older prikk can no longer open it.

**Format 10 is format 9 plus one file: the chain's anchor** (0.63.0, RFC 172 §11). The chain's witness (`trust/witness.container`) is lost with the chain when something restores or copies `trust/` as a unit; **in a format-10 repository a second witness, `.prikk/anchor/trust.container`, outside `trust/`, is written by the one chain append after the chain and the witness**, so that the loss or the cutting of the pair is `PRIKK-TRUST-CHAIN-BROKEN` and not a fallback to the root epoch. At format 10 the anchor and the witness exist from `init` (empty) or `format upgrade`, and **an absent one is a refusal, not an empty one**. Formats 8 and 9 are what 0.62.0 made, byte for byte (measured against the published 0.62.0), and 0.63.0 neither writes nor reads an anchor in them. (0.64.0 reads one that a format-9 repository holds, as a prefix of the chain, and writes none there.) A prikk that does not know format 10 (**0.62.0 and earlier**) refuses the repository at open, uniformly, with `unsupported format version: 10`, instead of writing the chain without the anchor. **`prikk init --repository-format 8|9|10`** chooses what `init` makes (10 without it). For library users, `RepositoryFormat::V10` is a new variant of an enum that is not `#[non_exhaustive]`: an exhaustive `match` over it needs a new arm.

**Format 11 is format 10 plus one trust record kind** (0.69.0): tag 5, which **moves a retired key's point earlier** (`prikk trust maintainer retire --key-id K --at …` of a key that is retired already). **It is made on demand and never by itself:** `prikk format upgrade --to 11` moves a repository of 6, 7, 8, 9 or 10 to 11 (a plain `format upgrade` stops at 10; `init` and `setup` make 10 and keep an 11 they find), and `retire` of a retired key at format 9 or 10 is refused before any write, naming it (what each refusal means and what to run: [Troubleshooting](../guide/troubleshooting.md#moving-a-retired-keys-point-earlier-needs-repository-format-11-and-the-other-refusals-of-a-retired-keys-point-0690)). **A prikk older than 0.69.0 refuses a format-11 repository at open with `unsupported format version: 11`** (measured on the published 0.68.0 and 0.67.0: `verify`, `doctor`, `log`, `trust maintainer list`, `seal`, `format upgrade` and `branch create` all say it, and write nothing); 0.69.0 itself reads 6 to 11. A tag-5 record at format 9 or 10 is damage, so **a lost marker over a chain that holds one is restored as 11** (0.69.0), by `format upgrade` and by `--to 11`: the chain proves the format, the repository is judged as 11, and, as for `--to 11`, findings of what keys signed do not wait it; a record kind this prikk does not know is *written by a newer prikk*, not damage. Artifacts a format-11 repository exports declare 8, as 9 and 10 do. For library users, `RepositoryFormat::V11` is a new variant of an enum that is not `#[non_exhaustive]`.

**Format 12 is format 11 plus the record that retires an AUTHOR key and the log of work taken back** (0.72.0). **It is made on demand and never by itself:** `prikk format upgrade --to 12` moves a repository of format 6 to 11 to format 12 (a plain `format upgrade` stops at 10; `init` and `setup` make 10 and keep a 12 they find). It makes the empty log (`.prikk/unaccepted.container`) **before** it moves the marker, so a stop between the two leaves a working repository of the format it had, with an empty log in it that every command and every older prikk reads as before (run, with published 0.71.0). **Every prikk older than 0.72.0 refuses a format-12 repository at open** (`unsupported format version: 12`; run with 0.70.0 and 0.71.0) and **cannot read a trust record that holds a retirement** (`prikk trust import` of one: *not a trust-record file: a chain record is not exactly one sound frame*, nothing written; run with 0.65.0, 0.68.0, 0.69.0, 0.70.0 and 0.71.0); there is no way back. A lost marker is restored as 12 where the log or a retirement is there. **A format-12 repository's artifacts declare format 8, as a format-9, 10 and 11 repository's do**, and a format-12 repository imports what a format-10 one exported and the other way round (run: `archive import` and `bundle import`, plain and `--adopt`, in both directions).

**What a reader of format 12 does differently** (each cell run on the binary, in a repository of 10 or of 12 where nothing was taken back and no key retired, and in one of 12 where it was):

| command | format 10, or 12 with nothing taken back or retired | format 12 after `sync unaccept`, or after `trust author retire` |
|---|---|---|
| `log` | the history | the same: it does not read the log |
| `show <patch>` | `author <key> (sound)` | `author <key> (retired)` for a patch under a retired AUTHOR key that is on no local branch; `no longer accepted here: …` for a patch taken back; where the log cannot be read, `not known whether it is still accepted here: …` and `show` goes on. `--format json`: `patches[].acceptance_note` |
| `verify` | exit `0` | exit `0`: the patches taken back are unreached, as after `uncommit`, and `retired` prints nothing; over a log damaged inside or missing, every other stage runs, the log is named and the exit is `1` |
| `sync accept` | the counts | the same, and `accepted again: N claim(s) …` when the artifact brings back claims that were taken back (`accepted_again_claims`); over a damaged or missing log it refuses before its first write, naming `prikk doctor --unaccept-all --plan-only` (over an incomplete record at the end of it, `prikk doctor --repair-tails`) |
| `sync pending` | `pending (accepted, unsealed) patches: N` and one id per line | the patches taken back are not listed, and a last line says `taken back here: N patch(es) …` (`taken_back_patches`); a patch under a retired key shows `retired` in `--format json` |
| `sync have` | the have-list | the same |
| `archive export` | what is reached, counted | the claims taken back are not carried, nor the patches and blobs only they reach, and `left out: N claim(s) of work taken back` says how many; pending work under a retired key travels, and the export says so |
| `archive import` | the delivery | the same; into a repository of 12 a claim the log does not know is pending, and a claim that was taken back stays so |
| `bundle export`, `bundle import` | the bundle | the same: neither reads the log (run, plain and `--adopt`, 10 to 12 and 12 to 10; `bundle import --adopt` with no maintainer key refuses in the same words at 10 and at 12) |
| `commit`, `rollback-draft` | sign | refuse to sign with a retired AUTHOR key (`author-key-retired`), before the first write |
| `trust import` of a trust record with a retirement | | by a prikk older than 0.72.0: refused, nothing written (above) |

**A format-9, format-10, format-11 or format-12 repository's artifacts declare format 8.** The chain never travels: `bundle export`, `archive export` and `sync` carry no transition, and `import`,
`bundle import --adopt`, `sync accept` and `sync seal` never adopt a key, a transition or a retirement from an artifact. Nothing else an artifact carries differs, so a
bundle or an archive from a format-9 repository is imported by a 0.60.0 receiver and by a receiver of any format (measured: the published 0.60.0 imports both). **An
archive from a repository with a chain carries the adopted set the chain derives** in its trust sections (one policy snapshot and the key material of every key the
repository bound), which `archive verify` reads as the carried, never-adopted keys; one from a repository with no chain carries its containers' bytes as before.

**Formats 1 through 5 are rejected at open.** Each is refused with an error naming the format found. The
earlier bounded legacy read-only mode for format 1 no longer exists — it was retired when format 1 was,
and there is no read-only fallback for any superseded format.

**Format 6 stays openable, and upgrades in place.** A format-6 repository opens and works as before,
holding one record per id: a second signer's copy of a stored object is refused, naming the upgrade.
`prikk format upgrade` moves it to the default format, 10, in place, in one step from 6, 7, 8 or 9: it takes the writer lock, refuses — changing
nothing — unless `prikk verify` would pass, derives the trust set (a broken chain or witness is refused: no anchor is ever made from one), writes the chain's anchor (and the witness, where there is none), and then overwrites the `FORMAT` marker, in place and flushed (RFC 168 §3.3; no rename; from 9 it is one three-byte write at offset 0).
Nothing else stored is rewritten, because every format-6 repository is already a valid format-7 one, and every format-7 repository
a valid format-8 one, and every format-8 repository a valid format-9 one with no chain yet. (The same verb restores a **lost marker** on a populated repository, a damaged one, and (0.64.0) one of 6, 7 or 8 over a trust chain, witness or anchor that holds anything, which every command refuses until then — the format it should name is not known: as format 12 where the log of work taken back (`.prikk/unaccepted.container`) or a chain record that retires an AUTHOR key is there (only format 12 holds either, so it proves the format), as format 11 where the chain holds a record that moves a retired key's point earlier (0.69.0: only format 11 holds it, so the chain proves the format), as format 10 where the chain's anchor is there (0.63.0), and as format 9 where it is not, a format-10 marker without an anchor being a refusal, after which the same verb moves it to 10: `init` never labels a repository it did not
make. See `commands.md`.) The upgrade is explicit, never automatic, idempotent, and one-way: **prikk 0.62.0 and earlier refuse a
format-10 repository at open**, with `unsupported format version: 10` (measured on the published 0.62.0; 0.60.0 and earlier refuse format 9, 0.56.0 and earlier refuse format 8, and 0.44.0 and earlier format 7), so upgrade only once every prikk that opens the
repository is newer. **For non-ASCII paths, prikk suggests the upgrade in three places only:** the refusal to author a non-ASCII path in a
format-6 or format-7 repository (`commit`, and `worktree-status`: `refused paths: N` in text, `"authoring": "refused"` in `--format json`), the refusal of an artifact that
carries one (`bundle import`, `bundle preview`, `archive import`, `sync accept`), and the one warning `verify` and `doctor` give when such a
repository already holds a non-ASCII path; each names the path, the format needed and the command. Upgrading an ASCII-only repository would cut
older binaries off for nothing, so nothing prompts it.

The format has moved repeatedly and deliberately: 1→2 (state Merkle roots), 2→3 (object containers),
3→4 (ref containers), 4→5 (trust containers, received-ref index, active ref metadata), 5→6 (compaction
slots and generation logs), 6→7 (several records per object id), 7→8 (non-ASCII repository paths), 8→9 (the trust chain), 9→10 (the chain's anchor), 10→11 (the record that moves a retired key's point earlier), 11→12 (the record that retires an AUTHOR key, and the log of work taken back). Prikk is early implementation software.
Bumps up to 6 each made every older repository unopenable,
with no in-place migration; 6→7, 7→8, 8→9, 9→10, 10→11 and 11→12 are crossed in place.

To carry work across one of the earlier transitions, use `prikk bundle export` on a version that still
opens the old repository and `prikk bundle import` into a new one. **Never edit `FORMAT` by hand** —
editing the marker does not change the on-disk shape it describes, and skips the verification
`prikk format upgrade` requires.

### Two releases reading one repository

Releases that open the same format can still judge it differently. **After a close over records a removed or retired key signed**, where only
closed branches reach those records ([Closed branches](trust-threat-model.md#what-verify-checks)): `prikk verify` from 0.66.0 on exits `0`, counts them
(`records set aside on closed branches: 3`) and lists each as `set-aside [PRIKK-TRUST-CLOSED-BRANCH-SET-ASIDE]`, and `doctor` exits `0`; 0.65.0's
`verify` exits `1` on the same repository (`publication trust issues: 3`, `error: repository has publication-trust issues`), and so does its
`doctor`. Neither is wrong about its own rule. A fleet that runs both on one repository sees both answers until every binary is 0.66.0 or
later.

**The commit index.** `commit` keeps `.prikk/cache/commit-index.v2`; 0.63.0 and earlier do not read it: they rebuild their own
`commit-index.v1`.

**0.70.0 and 0.71.0 (no format step, no new artifact version).** *What 0.70.0 does with what 0.71.0 writes:* an archive from 0.71.0 is imported by every
release from 0.60.0 to 0.70.0 with exit `0`, and `verify` and `archive verify` read `0` (run: three archives, a taken-back commit left out, a received
ref removed with its tag, and 130 blocks, each into a repository that had adopted the sender's key first). A bundle from 0.71.0, plain or with `--with-ref-log`, is
read by 0.70.0 the same way, and the reverse holds. An archive from 0.71.0 is smaller where it leaves out what nothing reaches, and says nothing a 0.70.0 reader needs to read.
*Where the two judge one repository differently:* a received history that does not replay and that nothing local reaches is a **note** and `verify` exits `0` in 0.71.0;
0.70.0 exits `1` for it (it fails while the history is held, and goes on failing after `prikk received remove`). A fleet that runs both on one repository sees both answers
until every binary is 0.71.0 or later. A first adoption (`bundle import --adopt`, `archive import --adopt`, `merge`) of history that fails `verify` is refused from 0.71.0;
0.70.0 adopted it.

**0.71.0 and 0.72.0 (one format step, 12, on demand; no new artifact version).** *What 0.71.0 does with what 0.72.0 writes:* a repository of format 12 is refused at open by every
prikk older than 0.72.0, in every command (`unsupported format version: 12`; run on the published 0.71.0). What a format-12 repository **sends** is read as before: an archive (plain
and with `--adopt`), a plain bundle and a bundle made with `--with-ref-log` (imported with `--adopt`), from a repository where work was taken back and an AUTHOR key retired, are imported by 0.71.0 with exit `0`
and `verify` reads `0` (run: three kinds, each into a repository that had adopted the sender's key first), and so is a sync artifact (`sync accept` exit `0`, `verify` `0`). *What 0.72.0
does with what 0.71.0 writes:* the same, the reverse way: an archive (plain and `--adopt`), a bundle (plain, and with `--with-ref-log` and `--adopt`) and a sync artifact built by 0.71.0 are imported or accepted by a repository of 10 and by
one of 12 with exit `0` and `verify` `0` (run). *Where the two judge one thing differently:* nothing a delivery carries. They differ on a repository of format 12 itself, which only a
prikk of 0.72.0 or later opens.

### What older releases left

Some things an older release made outlive it, and the current binary meets them:
- **A seed with no key-id file.** `prikk setup` and `prikk key generate --out` before 0.45.0 wrote the seed alone, so it signs under the
  shared legacy id `author` or `maintainer`; [First Run](../guide/first-run.md#a-seed-with-no-key-id-file) says what that means and how to
  move to a distinct id.
- **A release archive with no licence files.** Archives before 0.57.0 carry neither `LICENSE` nor `THIRD-PARTY-NOTICES`; the installer
  says so when it installs one, and installs the binary.
- **A temporary a stopped worktree write left (0.63.0 through 0.70.0).** Named `<file>.tmp.<pid>.<random>`, with no writer token, beside the file it was to replace. `prikk doctor --remove-stale-temps` lists it (beside a file the branch tracks) and does not remove it, `--force` included, because nothing in the name says who wrote it or whether that writer is gone; delete it yourself. A stopped write of 0.71.0 and later has the token, and the verb removes it once its writer is gone.
- **A worktree record that says nothing was written.** `prikk init` of 0.56.0 through 0.63.0, run in a directory whose repository had
  history, wrote a worktree record saying no branch had been written there. `commit`, `branch switch` and `checkout` read it as such and
  say ``its record says nothing was written here``; [Troubleshooting](../guide/troubleshooting.md#the-worktree) has the way out under
  each message.
- **A worktree record behind its branch.** A `branch switch` of 0.63.0 or earlier stopped after it wrote the files and before it wrote the
  record leaves no marker; `doctor` warns
  [`PRIKK-DOCTOR-WORKTREE-RECORD-BEHIND`](../guide/troubleshooting.md#prikk-doctor-worktree-record-behind).
- **A temporary committed as a file.** Through 0.62.0 `commit` recorded a `<name>.tmp.<number>.<32 hex digits>` file a killed write left as
  a new file of yours. It is tracked history now: delete it and commit, or, while that commit is still queued, `prikk uncommit <patch-id>`.
- **Modes recorded on FAT or exFAT.** Through 0.63.0 a `commit` on FAT or exFAT recorded the mode the mount shows: `100755` for every file
  on exFAT, `100644` on FAT (a script's bit lost). That history is not rewritten. To put it right, copy the repository to a Linux
  filesystem, `chmod +x` the files that are programs, then `prikk commit` (it records a `change-perm` for each) and
  `prikk seal`.
- **An archive written by 0.51.0.** `archive export` of 0.51.0, in a repository that had accepted a sync artifact or where a text file was
  edited, sealed and later deleted, wrote an archive that 0.51.0's own `archive verify` and `archive import` refused. The current binary
  checks exactly what the store checks, and imports such an archive when its source repository verified clean. 0.51.0's `archive export`
  also wrote an object over the 256 MiB bound, which only `archive verify` or `archive import` then refused.
- **Files another branch left in the worktree.** Through 0.63.0 a checkout of one branch over another left the first branch's files that
  the second does not have, and so did a `branch switch` away from a closed current branch, or over a current-branch pointer that was
  unreadable or named no branch: the next `commit` recorded them as new files of yours. The current binary's checkout refuses and its switch
  removes them, but neither finds files already left: the worktree's record names what was written, and the left files are files you added,
  as far as prikk can tell. Read `prikk worktree-status` before the next `commit`. The check rests on the worktree's record: where there is
  none, or it is behind (above), it does not hold.
- **A repository with no recovery log.** `init` before 0.49.0 made no `.prikk/recovery/log`; the current binary creates it at the
  repository's first write, exclusively. That is a new name, so on Windows a power loss in the same boot can lose it, and with it the
  entry of a repair made in that boot, while keeping the truncation ([durability](durability-recovery.md#wal-replay-and-tail-handling)).
- **A repository with no archive import journal.** `init` before 0.70.0 made no `.prikk/import/journal`, and each `archive import` before it removed the empty file the last one left and created another; the current binary's `init` creates it empty, and a repository made earlier gets it at the first write command, exclusively (an import is that command when it is the first), then every import writes into it. That is a new name only once, so on Windows a power loss in the same boot as that creation can lose it, while keeping the objects the import appended ([platform support](platform-support.md), residual (d)).
- **A part-written key file.** Before 0.59.0, `setup` and `key generate --out` created a seed or key-id file and then wrote it, so a kill
  between the two could leave it empty or part-written in the key directory. The current binary publishes each key file whole, and every reader of a seed refuses a part-written one by name:
  ``<path> holds 0 bytes, not a whole seed (64 hex characters and a newline), as an interrupted setup or key generate leaves it; if this
  key never signed anything (a new install), remove …``, naming both files to remove.
- **A temporary file whose writer cannot be judged.** A file an atomic replace of a prikk before 0.61.0 left has no writer token in
  its name, so `doctor --remove-stale-temps` lists it as unjudgeable and removes it only with `--force` ([commands](commands.md)).
- **Directories an older `init` made.** `objects/` and its six type subdirectories, `quarantine/`, `refs/by-id/` and `refs/logs/`
  were allocated by `init` before ref and object storage moved into containers. Nothing writes into them and nothing checks them at
  open, so they stay harmlessly; one dormant diagnostic still reads `objects/` if it is there
  ([repository layout](repository-layout.md#object-store)).
- **A tag written before 0.23.0.** `Tag` gained `patch_set_digest` and `patch_count` at schema 1 without a new schema version, so a
  tag an older release wrote does not decode under the current reader, and a current tag does not decode under that release. It
  reaches `prikk verify`, not only `prikk tag list` (the 0.23.0 CHANGELOG entry, in `changelog/0.20-0.29.md`).
- **A lock an older prikk wrote.** A lock written by 0.56.0 or earlier records no start time, so `prikk unlock` and `prikk doctor` list
  its holder as *unknown*: `--yes` refuses it, and `--force` clears it once you have confirmed no prikk process is using the repository
  ([the three liveness words](concurrency-locking.md#what-the-three-liveness-words-mean)).
- **A received signature with a time in it.** Through 0.66.0 an import kept a received signature whatever its `created_at` held, a
  field the signature does not sign, so a store that received one still holds it. 0.67.0 refused such a delivery, which also refused the
  archive and the bundle that store made. The current binary writes 0 there when it imports (`bundle import`, `archive import`, including
  the ref log an archive carries, and `sync accept`), and `bundle verify`, `bundle preview` and `archive verify` say nothing of it. It does not
  rewrite what is already stored, and it does not need to: such a store restores from its own archive, whichever of 0.66.0, 0.67.0 or
  this release made the archive. **A 0.67.0 binary still refuses that store's archives, and its bundles of a branch that reaches it** (`signature-created-at-not-zero`);
  restore the archive with the current binary into a fresh directory, which writes 0, and the 0.67.0 peer accepts what that makes. No
  command reads or prints the field ([data model](data-model.md)).
- **A closed branch opened by sealing onto it.** A prikk of 0.64.0 or older never asks whether a branch is closed, so its `seal` opens a
  closed branch, and `ref complete` finishes such an interrupted publication as it was written.

## Bundle Format Transitions

The bundle exchange artifact (`prikk bundle export`/`import`) carries its own magic and version,
independent of the repository format above. Bundles are always **exported** as `PBNDL003` (DC-44
increment 3, `bundle-manifest-handoff-v1.md`), which added a self-describing manifest section after
the author-key section — an addition `PBNDL002` has no room for and cannot be extended into
silently, so the bump is fail-closed on the write side: an older client meeting a newer bundle
refuses it outright with its own hardcoded magic check. The manifest names the on-disk repository
format and the exporting tool's own version, and states plainly that a bundle is one ref's closure
only — other refs in the source repository, if any, are not included, and the bundle makes no claim
about them. Both `prikk bundle export` and `prikk bundle verify` print it. **Since 0.57.0 a receiver checks the declared format** (it was
informational before): `bundle verify`, `bundle preview` and `bundle import` refuse a number this build does not know, and `bundle
preview`, `bundle import` and `archive import` refuse an artifact that declares format 8 when the receiving repository is format 6 or 7,
naming `prikk format upgrade` and writing nothing. An artifact declares its sending repository's format, so every artifact from a
format-8 repository declares 8 and is refused by 0.55.0 and 0.56.0 (an archive at once, before any write; a bundle, whose declaration
those versions ignore, only if it carries a non-ASCII path). **A repository of format 9, 10, 11 or 12 declares 8 too**: what each adds to format 8 (the chain, its anchor, one trust record kind, the log of work taken back) never travels, so
nothing an artifact carries needs more than 8, and a receiver that knows format 8 imports it. No export writes a number above 8, and a receiver refuses one as a number it does not
know.

**`PBNDL001` and `PBNDL002` bundles are still accepted on import** (`PBNDL001` acceptance corrected
shortly after the `PBNDL002` bump shipped — `bundle-v1-import-regression-v1.md`; `PBNDL002`
acceptance is this bump's own §3 obligation, verified with real bytes, not a hand-built
approximation). This is read compatibility only, the same asymmetry every repository-format
transition on this page already has: read what an older client wrote, write only the current
format. This is also what keeps the repository-format migration path above actually usable — an old
repository can only be opened by an old prikk build, and that build only ever produces a `PBNDL001`
bundle, so refusing to import one would sever that migration in both directions at once. A
`PBNDL001` bundle decodes exactly like a `PBNDL002` one whose author-key section is empty, which in
turn decodes exactly like a `PBNDL003` one whose manifest section is absent: the Patches a
`PBNDL001` bundle carries read `Unverifiable`, the same outcome DC-53 already defines for any Patch
this repository never recorded AUTHOR key material for, and a `PBNDL001`/`PBNDL002` bundle's own
`verify` report simply states no manifest is present rather than printing absent fields as if they
had been checked.

## Minimum Supported Rust Version

The workspace's declared minimum Rust version is exactly 1.85.0. The locked product workspace must
check, test, and build on that toolchain:

```sh
cargo +1.85.0 check --workspace --all-targets --locked
cargo +1.85.0 test --workspace --locked
cargo +1.85.0 build --workspace --locked
```

**MSRV rise policy.** The floor above cannot go lower — it is the edition-2024 minimum — but it can
rise. It rises only when a dependency or language requirement forces it, never for convenience, and a
rise is a minor-version event: the release's `CHANGELOG.md` names, under `### Upgrading`, the specific
dependency or language feature that forced it. A rise whose cause is not recorded
is indistinguishable from a rise for convenience, which this policy forbids.

Current-stable quality gates are separate from minimum-version compatibility. In particular, strict
Clippy runs on current stable because its lint set changes between compiler releases.

## Patch Releases

A patch release must not intentionally break a documented surface. An unavoidable correctness or
security break uses a minor release unless a committed emergency exception is accepted by maintainer
and architect before tagging. The exception cannot waive identity versioning.

## Version Numbers and Release Identity

One version covers the whole workspace: the workspace `version` and the seven internal crate pins
carry it together. **In v0 a release with any runtime change is a minor bump** (0.41.0 → 0.42.0); **a
release that changes no runtime source** (installer, metadata, docs) **is a patch** (0.27.1, 0.31.1).
Breaking changes happen before 1.0; each is stated in the CHANGELOG under `### Upgrading`, with the
migration in one line, and is why the crates say *"API may change without notice before 1.0"*.

A release is its **signed, annotated tag**. Tags are unprefixed versions such as `0.42.0`, not
`v0.42.0`. List them in version order:

```sh
git tag --sort=-v:refname
```

Plain lexical sorting can incorrectly make older `0.9.x` tags appear newer than `0.17.x` tags. An
untagged build is a development build even when `prikk --version` equals the latest release.

## How prikk releases

A release is **a theme delivered**, not a date reached: the owner authorizes a cut and names its theme,
and `main` is the next release in progress — every commit on it has passed the fifteen local gates and
CI. The procedure ([RFC 152 §3](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/152-how-prikk-releases.md)):

1. **Readiness.** **At the start of the cycle, not at its end,** the dev team runs `cargo update --dry-run --verbose`, reads what it offers (what moves among the shipped crates, with each one's change notes; any crate the lock gains and who brings it; licences; the binary's size before and after), and applies what Rust 1.85 allows as the cycle's first commits, so that every CI run of the cycle stands behind it; an offer that needs a newer Rust is not taken, and the exact pins (`unicode-normalization`, `unicase`) stay. The dev team checks every `--help` synopsis and description against the binary, the
   CHANGELOG against the commits since the last tag (**and the sentences a person reads against the last tag: `python3 -I scripts/changed-sentences.py <last tag> HEAD` prints each refusal, note and `doctor` finding whose words changed, so that every one is named in `### Output changes`**), docs messages against the binary, the root-export
   diff, the package footprint and the memory ratio, and writes a smoke script covering every shipped
   feature that runs against any `prikk` binary. Findings are fixed as their own commits. The release
   commit is exactly three files: the version and its pins, the lockfile's member versions, and the
   CHANGELOG heading dated the day it is prepared. **The release that opens a block of ten (0.70.0, 0.80.0, …) also moves the finished block**
   from `CHANGELOG.md` into `changelog/0.N0-0.N9.md`, unchanged, in that same commit: `CHANGELOG.md` holds one block, and the changelog-history
   gate fails if a second one is there.
2. **Review.** The architect reviews the sweep and the commit, runs the fifteen gates on that exact
   commit, and runs the smoke script against a release build of it.
3. **Push, then CI green** on every job, including the Windows and macOS suites — the only place
   platform code runs. **Then rehearse the build, on the exact commit that will be tagged:** dispatch
   `release-build.yml` (`gh workflow run release-build.yml --ref main`), which builds, packages and runs each
   Linux target's second build (`scripts/second_build_check.py`) for all four targets and publishes nothing. All four jobs
   must be green, and each Linux artifact's `.build-info.txt` must carry `runner-image:` and `second-build: equal`.
   The Release workflow calls the same file, so the cut cannot differ from what was rehearsed; a tag is never
   moved, and no version number is spent finding out that a build step fails.
4. **Tag.** Annotated, GPG-signed with the repository's configured key, verified with `git verify-tag --raw <tag> 2>&1 | grep VALIDSIG`,
   then pushed. From 0.48.0 the tag's message has as its subject the project name followed by the
   version (for 0.48.0: prikk 0.48.0), then a blank line, then the line
   `Release notes: https://github.com/prikk-vcs/prikk/releases/tag/X.Y.Z`.

   The Release workflow refuses to build unless the commit's most recent CI run on `main` completed
   successfully. The Release workflow builds four targets and publishes the assets. **The Release page carries that
   version's CHANGELOG section in full**, so the notes are read there and not behind a link to a file
   that is reorganised over time. The signed tag covers the source at the tagged commit, and
   the section is part of that commit: verify the tag (`git verify-tag --raw X.Y.Z 2>&1 | grep VALIDSIG`, as in [Verifying a release](https://github.com/prikk-vcs/prikk/blob/main/SECURITY.md)) and read the same section from the tagged tree
   (`git show X.Y.Z:CHANGELOG.md`) to compare it with the Release page. The tag does not cover the binaries (see
   [Verifying a release](https://github.com/prikk-vcs/prikk/blob/main/SECURITY.md)). **A tag is never moved or re-signed**; a mistake ships as the next patch
   release. Tags before 0.48.0 keep their bare version message.
5. **Verify the artifact.** Download the Linux asset, check its sha256 against the published file, read
   its build-info (commit and tag), run its `--version`, compare the Release page's notes with the
   tagged CHANGELOG section, and run the smoke script against it: what is
   checked is the bytes users get, not the tree they came from. **Rebuild the Linux binary by the Release page's own sentence**
   (`RUSTFLAGS="$(python3 scripts/reproducible_rustflags.py)" cargo build -p prikk --release --target <triple> --locked`, with the
   `rustc` the build-info names) and compare `sha256sum` of the rebuilt `target/<triple>/release/prikk` with `tar -xzOf prikk-<triple>.tar.gz prikk | sha256sum`
   (the archive's own bytes carry file times, so the archive's checksum is not the comparison). The page claims equality only for a target whose `.build-info.txt` records `second-build: equal`
   (the release job rebuilt it at a second checkout path **on the same runner image** and failed unless the two values were equal, `scripts/second_build_check.py`),
   **and only on that image: the bytes also depend on the system's C toolchain** (0.59.0's `x86_64` asset, linked by GCC 15.2.0, differs from a rebuild with GCC 16.2.1). So
   rebuild on a system with the same `cc`, `ld` and `.comment` (a build-info from 0.61.0 labels the first two as the system's, `system-cc:` and `system-ld:`, and records the binary's own `.comment` lines as `binary-comment:`; the system's `ld` is not always the linker that linked the binary, and `readelf -p .comment prikk` names the compiler and, where it names one, the linker); a different hash on a different C
   toolchain is not a finding. **Do the same for each Linux asset**, including one whose build-info records no rebuild. If a pair the page claims is not equal on the same C toolchain, the sentence on
   the page is false, and the release's notes are not corrected in place: the next patch release says so.
6. **Publish on the owner's word, per release.** The eight crates in dependency order from a detached
   worktree at the tag, each confirmed on the registry index; then `cargo install prikk --version X --locked`
   and the smoke script once more against what crates.io serves.
7. **Tell the consumers.** The CHANGELOG is the record. A project building on something a release
   changed hears about it directly, starting from the section's `### Output changes`.

Each release section leads with what a reader must know, each block only when it has something in it:
`### Security` (with the advisory id where one is published) and `### Upgrading` (what to do after
upgrading). Then come the `Added`, `Changed`, `Deprecated`, `Removed` and `Fixed` entries, and last
`### Output changes`, what a program reading the CLI will see differently ([RFC 161](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/161-release-notes-a-reader-and-a-consumer-can-use.md)).

**What blocks a cut, without exception:** any red gate; any commit on `main` the architect has not
reviewed; CI not green on the release tree; a `--help` text that is false on the shipped binary.

## What protects a release, and what deliberately does not exist

**Protects:** signed tags on a key one known person holds; checksums and build-info published beside
every asset; the release-policy gates on every push in CI, and `cargo audit` against a fresh advisory
database on its own weekly schedule (not per push — a new advisory can arrive with nobody touching the
code, so it needs a schedule of its own, in `security-audit.yml`); the smoke script run against the
artifact, not the tree; publication by a person after the artifact is verified; and never unpublishing
— a bad version is superseded by a patch release, and yanked only on the owner's word with a CHANGELOG
line saying why.

**Does not exist, on purpose, in v0:** a second signer; a support window; a promise for the
library API. A checksum on a downloaded binary proves
integrity of transport. Whatever you obtain, verify its content with `prikk verify`.

## What changes as the project grows

- **A second maintainer with a release key.** On the owner's explicit word, in a commit naming the
  person and the fingerprint, a list of release keys is made then; from then on a release
  tag must be signed by a key in that list, and the release-policy tool checks each tag against it.
- **A first production user.** A support window is stated, `SECURITY.md`'s advisory path is exercised
  once as a drill, and the memory and cost measurements release prep already takes become numbers a
  user can rely on.
- **1.0.** The stability promise arrives in three named layers, each on its own RFC: the object format
  and exchange artifacts first (already versioned by schema), the CLI's JSON schemas second (already
  `-v1` everywhere), the library API last if ever.
- **Publication from CI.** Possible at any time and deliberately not done while one person's word is
  the control that matters most; revisited when a second maintainer exists.

## Release-Policy Checks

Run `cargo run --locked -p prikk-release-policy -- check` from the repository root to execute the
release-evidence schema and sequence fixture tables. It asserts date-time formats, rejects unknown
schema assertions, fails when computed validity differs from a fixture's expected outcome, and leaves
the worktree unchanged. It is one of the fifteen gates every candidate runs locally
(see [`CONTRIBUTING.md`](https://github.com/prikk-vcs/prikk/blob/main/CONTRIBUTING.md)), and CI's `policy` job runs it with the other release-policy gates on every push.

Every review and release record states the commands actually observed, and what was unavailable or
inapplicable. Nothing — `cargo audit`, registry publication, a GitHub Release, Pages — is reported as
passed unless it was observed for that exact release.

## Claim-to-Source Anchors

| Claim | Source anchor |
|---|---|
| Who releases, the procedure, what protects a release, and what grows with the project | [RFC 152](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/152-how-prikk-releases.md) |
| The earlier signer-transaction design and release controls, archived as not applicable to v0 | [DC-35](https://github.com/prikk-vcs/prikk/blob/main/rfcs/archive/DC-35-RELEASE-COMPATIBILITY-STATUS-CORRECTION.md), [DC-43](https://github.com/prikk-vcs/prikk/blob/main/rfcs/archive/DC-43-RELEASE-SECURITY-CONTROLS.md) |
| Identity changes require new explicit version/domain authority | [DC-34](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-34-PUBLICATION-IDENTITY-AUTHORITY.md) |
| Format-1/format-2 compatibility and refusal boundary | [DC-40](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/DC-40-STATE-MERKLE-FORMAT-TRANSITION.md) |
| RFC lifecycle and same-release transition | [RFC-000](https://github.com/prikk-vcs/prikk/blob/main/rfcs/done/000-rfc-lifecycle-policy.md) |
| Released change history | [CHANGELOG](https://github.com/prikk-vcs/prikk/blob/main/CHANGELOG.md) (the current block of ten releases); earlier releases: [`changelog/`](https://github.com/prikk-vcs/prikk/tree/main/changelog) |

## Provenance

The compatibility, format and bundle sections implement RFC 114 and the DC-series format decisions.
The release sections describe RFC 152: they replaced, on 2026-09-13, the DC-35 signer-governance,
release-state, disputed-tag and evidence-snapshot sections written for a maintainer quorum the
project does not have. Nothing here authorizes a signer or claims that any release passed a check it
was not observed passing.

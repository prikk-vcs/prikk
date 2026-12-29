# Data Model

The objects a repository holds, how they are identified, and how refs publish them. `.prikk/` is prikk's own format, not Git-compatible storage. Ref pointers are mutable, for convenience and recovery, and are not roots of trust. Where each file lives is in [Repository Layout](repository-layout.md); how an object changes over time is in [Data Model Lifecycle](data-model-lifecycle.md).

## Object Identity

A prikk object is a typed, versioned envelope. Its id is SHA-256 over a domain-separated preimage: the object type, the schema version, the payload length and the unsigned canonical payload bytes. Signatures are outside that preimage, so adding or sorting signatures does not change an id.

New envelopes and repository writes require a strict signature sequence. An Ed25519 signature is 64 bytes, a duplicate signature tuple is rejected, and signatures are ordered by key-id bytes, signer-role code, algorithm code and signature bytes. Advisory signature timestamps do not affect the order.

`Patch`, `Block`, `RefState`, `Blob`, `Tag` and `RecognitionClaim` objects are persistent: each is a record in the container of its type, `containers/<type>/{a,b}.container` ([layout](repository-layout.md#object-store)). `Tag` objects are produced by `prikk tag create` and `sync adopt-tag`. **No command builds an `Attestation`**: the object type and its container are defined. A `RefUpdate` is stored inline in the ref log, not as a record in an object container. `BlockSummaryCache` and `RecoveryNote` are not roots of trust.

**Admitted schemas:**

| object | schemas |
|---|---|
| `Patch` | 1 to 4 |
| `RefState` | 1 and 2 (schema 2 carries the `closed` field of a branch) |
| `Block` | 2 |
| every other type | 1 |

## Patch and Operation Model

A patch is the unit of logical change that carries identity. Its payload holds one or more ordered operations, optional intent, optional preconditions, an identity-bearing purpose and, from schema 4, an optional commit message. It has no parent patch ids: schema 2 retired them, and what a patch follows is carried by block parentage ([no patch DAG](data-model-lifecycle.md#what-the-model-does-not-currently-record)). The purpose is `Normal` where omitted, or `RollbackDraft`, which is encoded explicitly and survives the move from the queue to a stored object, so that a rollback can be told from other patches.

`commit` authors node-addressed patches from the worktree. The baseline is the replay of the published branch tip, or an empty genesis baseline for an unborn branch. A baseline that holds only a snapshot, with no node identity, is refused.

## Blocks

A block is an immutable sealed unit of history. Its payload holds the sorted parent block ids, the block kind, the patch ids in canonical block order, a state Merkle root and an optional snapshot blob reference.

- `seal` creates a schema-2 Root block with no parent for an unborn ref, and a schema-2 Normal block with one schema-2 parent for a ref with a published tip.
- A Merge block has exactly two parents, a mainline pointer and the merge baseline. `verify` re-derives the baseline and does not trust it.
- Repair and Import blocks are not authorized.

**No block, patch or ref record carries a time.** A signature and a `RefUpdate` have a `created_at` field, every writer sets it to 0, and the ref log refuses any other value at write time. A record says what happened and in what order, never when. The field of a signature is outside what the signature signs, so a received value means nothing: `bundle import`, `archive import` and `sync accept` write 0 and refuse nothing because of it. No command reads or prints the field. Objects already stored are not rewritten ([what older releases left](release-compatibility.md#what-older-releases-left)).

**A path is UTF-8, and may be non-ASCII from format 8.** The state root commits to a path's bytes. A non-ASCII name is recorded only in NFC, never rewritten, and NFC is never asked at decode. Whether two paths collide is a policy of the writers that protect the disk, and is not part of a block's integrity: `verify` re-derives the state root without it. The rules are in [Paths](path-safety.md).

The state root commits to the complete replay-derived set of live nodes, in canonical path order. Each leaf binds the exact path, a nonzero node id, the node kind, the normalized mode, and either the file's blob id or the symlink target as UTF-8. The Merkle reduction promotes an odd last hash unchanged. Patch ids, tombstones, implicit directories, snapshots and caches are not state entries.

`verify` replays every block from empty state or from its one parent. It rejects a root mismatch, missing evidence, an invalid path, mode, kind or content state, and a mix of block schemas in one lineage. A snapshot or a cache is auxiliary data that has been checked, and cannot override replay. `verify` is read-only; what it checks is in [Integrity](integrity-recovery.md#verify-scope), and the diagnostics `doctor` makes from it are in the [catalog](integrity-recovery.md#doctor-issue-catalog).

## Checkpoints and snapshots

A **checkpoint** is a block that carries a snapshot. `seal`, `merge` and `sync seal` write one at a ref's first block and at every 64th block after it; the snapshot reference of every other block is empty.

- **What a snapshot is.** A blob of kind `Snapshot` that holds a manifest: the block's own state, entry for entry, the leaves its state root hashes (path, node id, kind, mode, and the file's content blob id or the symlink target). A text file whose content only ever arrived through `EditText` has no stored content blob, because edits carry spans and not whole files. The checkpoint stores that content as an ordinary text blob first, then the manifest. A bundle carries the manifest and these blobs with the history.
- **What `verify` does with it.** It checks every snapshot: the manifest must decode, recompute to its own block's state root, and name only content blobs that are present. A failure is an integrity finding that names the block. `verify` never replays less because a snapshot exists.
- **A checkpoint changes cost, never output.** Every command gives byte-identical output with or without checkpoints. A snapshot only lets a command start part-way along the chain.

**Who may start from a snapshot.**

- Read-only reports (`checkout --patch-plan`, `--patch-delete-plan`, `bundle preview`) start at the nearest snapshot that passes validation.
- Commands that write the worktree (`checkout --patch-materialize`, `--patch-materialize-delete`, `branch switch`) start only at a snapshot whose block this repository has itself confirmed by replay and an adopted maintainer signed, within 63 blocks of the tip. Otherwise they replay from genesis.
- `seal`, `merge` and `sync seal` derive the state they sign from the same kind of snapshot, under the same rule.
- `commit` (its baseline, on a cold start), `merge-evidence`, `show` and `extract` start from a snapshot too. The admission rule of `seal`, `commit` and `show` is in [What Seal Checks](trust-threat-model.md#what-seal-checks).

Which blocks count as confirmed is kept in `.prikk/cache/replay-verified-blocks.v1`, a cache that is always safe to delete. A worktree written from an unconfirmed snapshot is marked provisional until `prikk verify` ([A snapshot worktree is provisional until `prikk verify`](commands/read.md#a-snapshot-worktree-is-provisional-until-prikk-verify)).

**What a checkpoint costs.** The figures were taken on 0.43.0, when checkpoints were first written, on the `prikk-self` corpus profile of [What scale to expect](current-state.md#what-scale-to-expect), against the same history sealed without checkpoints:

| history depth | checkpoints | repository bytes without | with | checkpoints add | growth over the repository without them |
|---:|---:|---:|---:|---:|---:|
| 64 | 1 | 628,486 | 629,944 | 1,458 | +0.2 % |
| 128 | 2 | 1,621,001 | 1,829,897 | 208,896 | +12.9 % |
| 256 | 4 | 3,069,495 | 4,425,512 | 1,356,017 | +44.2 % |

The last column is what checkpoints add as a share of the same repository sealed without them. As a share of the repository that has them, the same bytes are 11.4 % at depth 128 and 30.6 % at 256.

The manifest is small: 177 bytes at block 1, 12,268 bytes at block 193 with 114 entries, under 2 % of what a checkpoint adds. The rest is the content blobs of text files that only ever arrived as edits. A repository whose files are mostly edited pays close to one full copy of its text content per checkpoint. One whose files are mostly created pays almost nothing, because those blobs are already stored.

## Tags

A tag is a named, signed pointer into history, made by `prikk tag create` or `sync adopt-tag`. Its payload has a **local pointer half** and a **portable identity half**:

- `target_block_id` is the local pointer: a block this repository can resolve. It does not survive a move to another repository, because blocks diverge between repositories even where the history is the same.
- `patch_set_digest` is the digest of `target_block_id`'s own patch closure, computed when the tag is made. Two repositories that hold the same patches compute the same digest, and a tag's portability depends on it.
- `patch_count` is the number of distinct patch ids in that closure. The digest's preimage already covers the count and the sorted ids, so it adds no information: it lets a resolver skip a candidate by size before it hashes. **It is a hint that narrows, never an authority**: a wrong count can skip a right candidate or hash extra ones, and can never give a wrong resolution, because the digest must still match.

The payload also holds `name`, an optional `message`, the no-clock `created_at` of every writer, and `author_key_id`. All fields are admitted at schema 1. A tag written without `patch_set_digest` and `patch_count` does not decode ([what older releases left](release-compatibility.md#what-older-releases-left)).

## Recognition Claims

A `RecognitionClaim` is a signed assertion, by the signer's key, that specific patches were sealed into a specific block, and nothing more. A sender uses it to tell a receiver what a block holds before the receiver holds the block, so the claim is never checked against the objects it names, unlike every other reference in this model. Its payload is minimal: `block_id`; `patch_ids`, the block's own order, verbatim, not sorted or deduplicated, non-empty; and `parent_block_ids`, the block's own parents, verbatim, possibly empty. It has no signer key id (the signature preimage binds it), no timestamp and no project binding. See [Recognition claims and sync relations](data-model-lifecycle.md#recognition-claims-and-sync-relations).

## Refs and Publication

A `RefState` is the content-addressed state of a branch or tag ref. A ref pointer entry sits in one shared append-only container that holds the current pointer of every ref, and stores the current `RefState` id. `RefUpdate` records are signed entries in a shared append-only ref-log container. Each links the old and the new `RefState` id, the target block id and the update sequence, and carries `author_key_id`, the key id of the maintainer who signed the update, and a `created_at` that is always 0.

Publication is guarded by a per-ref lock and a compare-and-swap ([Locking](concurrency-locking.md#ref-publication-locking-and-cas)). `seal` appends the ref pointer as the publication commit point, then appends one signed `RefUpdate`, checks that the pointer and the log agree, and then drains the queue ([Durability](durability-recovery.md#seal-publication-flow)).

## Received Namespace

Imported history (`bundle import`, `archive import`) lands under a **received pointer**, named `remotes/<origin ref name>`, in its own small append-only index, apart from the ordinary pointer container. A received `RefState` keeps its origin's own `ref_name`, because rewriting it would break the object's identity and signature. A pointer declared as `remotes/heads/main` could then never agree with a payload that says `heads/main` under the ordinary container's consistency check, so received refs are stored apart. `sync accept` records no received pointer: it holds the accepted patches as pending claims, which `sync pending` lists until `sync seal` seals them.

**A plain import never advances a local ref.** The one exception is `bundle import --adopt` of a delivery that extends a branch, and only where it is asked for ([Following a Shared Branch](../guide/shared-branch.md)). A received pointer is found by name and does nothing more: turning received history into local history is an ordinary `merge`.

`verify` reads the index in its own `received-refs` stage (each pointer's `RefState`, target and previous state). Every object a received pointer leads to is an ordinary object-store entry, checked like any other by the object scan. So accepting received history adds no new way to trust an object.

## Sync and Exchange Artifacts

Three formats move information between repositories for `sync`. A bundle and an archive are files too ([Backup and Restore](../guide/backup-restore.md), [Archive Format](archive-format.md)). None of the three is a persistent object type or a root of trust. Each is **representational, not frozen**: every object it carries has an identity that is frozen elsewhere, and the artifact has none of its own.

- **`PSYNCSU1`**, the sync summary: one message per repository, with every local `heads/*` ref and its patch-set digest and patch count. It answers "are we the same?" without moving a patch id. `remotes/*` and `tags/*` are left out on purpose.
- **`PSYNCHV1`**, the have-list: one ref, its declared patch-set digest, and the full patch-id list the digest covers. The receiver sends it to the sender, who computes the delta. The digest is always recomputed over the decoded list, never trusted from the file.
- **`PEXCH002`**, the exchange artifact: the patch-level payload, built by `sync build` and consumed by `sync accept`. It has six sections, in this order: the declared patch-set digest; the patch list, in the sender's own application order; every blob a carried patch references; author key material (continuity only, never a trust decision); recognition claims, possibly none; and tags, possibly none (every tag whose target block lies in the ancestry of the synced ref). A carried tag is reported on accept and **never adopted**: adoption is `sync adopt-tag`, a separate act that the receiver signs.

A `PEXCH001` stream, which an older prikk wrote, is refused on read. The artifact is transient data that never becomes repository history, so nothing needs to be kept across the change. The size bounds, and the check of each declared count before its section is read, are in [Size bounds on incoming artifacts](commands/share.md#size-bounds-on-incoming-artifacts).

## Active WAL and Recovery Boundary

The active WAL (the queue) stores the exact signed patch envelopes before sealing. An append needs an envelope with at least one signature, writes a checksummed record, and syncs the file. A replay reads the valid records from the start and reports incomplete trailing bytes apart from checksum failures. What each tail and each damage is, and how it is repaired, is in [Durability](durability-recovery.md).

The queue is the default active session. Each `commit` appends one patch to it and writes the patch's witness to the separate file `active/default/witness`. The queue holds up to the bound `PRIKK_ACTIVE_PATCH_LIMIT`, described in the [FAQ](../guide/faq.md). The active ref metadata records which branch owns a non-empty queue, and a commit for another ref is refused while it is non-empty. Missing or malformed metadata on a non-empty queue is an integrity issue. Stale metadata on an empty queue is local debris.

`doctor`'s repairs are opt-in, one flag each ([the repairs `doctor` can make](commands/repair.md#the-repairs-doctor-can-make)). `doctor` holds no signer, so it does not sign or append a `RefUpdate`. An interrupted ref publication is completed by `prikk ref complete <ref>` or by the retry of `seal`, and each checks the completing key against the local maintainer trust policy.

## What the data model does not hold

No network code and no remote tracking (exchange is by files: [Sync](../guide/sync.md)), no hosted forge trust, no audit or plugin execution, no persisted proof objects, no rollback authorization policy, and no multi-maintainer publication policy. What prikk refuses by design is in [Non-Goals](non-goals.md).

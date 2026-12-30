# Data Model Lifecycle

How the objects relate to one another, and how each moves through its states. The fields of each object are in [Data Model](data-model.md); the crates they live in are in [Architecture](architecture.md).

## The object taxonomy

Every object type is a row of this table. The type code is part of an object's identity, so an object of one type never collides with the id of another type.

<!-- object-taxonomy-table:start -->
| Code | Type | Role | Stored in |
|---|---|---|---|
| `0x01` | **Patch** | An authored change: an ordered list of operations | `containers/patch/` |
| `0x02` | **Block** | A sealed group of patches, linked into lineage | `containers/block/` |
| `0x03` | **RefState** | A ref's state at one point: which block it names | `containers/ref-state/` |
| `0x04` | **RefUpdate** | The event advancing a ref from one state to the next | `refs/containers/` (the ref log) |
| `0x05` | **Tag** | A named, signed pointer into history | `containers/tag/` |
| `0x06` | **Attestation** | A policy/plugin scan result about one block | `containers/attestation/` |
| `0x07` | **Blob** | File content, addressed by hash | `containers/blob/` |
| `0x08` | **BlockSummaryCache** | Rebuildable derived summary — **never a root of trust** | nowhere: defined, and nothing writes one |
| `0x09` | **RecoveryNote** | A signed doctor-repair note; never a `RefUpdate` substitute | nowhere: defined, and nothing writes one (`doctor`'s repair log is `recovery/log`) |
| `0x0B` | **RecognitionClaim** | A signed claim: named patches were sealed into a named block, under the signer's key | `containers/recognition-claim/` |
<!-- object-taxonomy-table:end -->

## How they relate

```mermaid
graph TD
    REF["<b>Ref</b><br/>heads/main"]
    RS["<b>RefState</b><br/>update_seq, closed"]
    RU["<b>RefUpdate</b><br/>old → new, author_key_id"]
    BLK["<b>Block</b><br/>kind, state_merkle_root"]
    PATCH["<b>Patch</b><br/>operations, purpose"]
    BLOB["<b>Blob</b><br/>content"]
    TAG["<b>Tag</b><br/>patch_set_digest, patch_count"]
    ATT["<b>Attestation</b>"]
    RCLAIM["<b>RecognitionClaim</b><br/>patch_ids, parent_block_ids"]

    REF -->|"names current"| RS
    RS -->|"previous_ref_state_id"| RS
    RS -->|"target_object_id"| BLK
    RU -.->|"records the transition"| RS
    BLK -->|"parent_block_ids"| BLK
    BLK -->|"patch_ids"| PATCH
    PATCH -->|"operations reference"| BLOB
    TAG -->|"target_block_id"| BLK
    TAG -.->|"patch_set_digest resolves to"| PATCH
    ATT -->|"target_block_id"| BLK
    RCLAIM -->|"block_id"| BLK
    RCLAIM -.->|"patch_ids (block's own order, verbatim)"| PATCH
```

Some edges deserve comment:

- **`RefState → RefState`** is a backward chain with an update sequence that only grows. Publication is compare-and-swap against the expected previous state.
- **`Patch → Patch` does not exist.** The field `parent_patch_ids` was removed at Patch schema 2: there is no patch DAG, by construction. Merge provenance is carried by block parentage. A patch of schema 1 may carry the field, always empty; an incoming patch with a non-empty one is refused at any schema.
- **`Tag → Patch` is a digest, and resolving it is a search.** A tag's `target_block_id` is the local pointer; `patch_set_digest` is the portable half, the digest of that block's patch closure, the same in every repository that holds the same patches ([Data Model](data-model.md#tags)). A receiver with no matching block searches its local blocks for one whose closure gives the digest, pruning by `patch_count` before it hashes ([below](#recognition-claims-and-sync-relations)).

## Block lineage

A block's `kind` fixes its number of parents, and the shape check enforces it.

| Kind | Parents | Extra required fields | Status |
|---|---|---|---|
| `Root` | 0 | — | In use |
| `Normal` | exactly 1 | — | In use |
| `Merge` | exactly 2 | `mainline_parent_id`, `merge_baseline_block_id` | In use |
| `Repair` | — | — | **Not authorized** — rejected outright |
| `Import` | — | — | **Not authorized** — rejected outright |

```mermaid
gitGraph
    commit id: "Root"
    commit id: "Normal"
    branch topic
    commit id: "topic work"
    checkout main
    commit id: "main work"
    merge topic id: "Merge"
    commit id: "Normal"
```

`parent_block_ids` is stored sorted by object id, so a merge cannot say positionally which parent is the mainline: `mainline_parent_id` names it. `merge_baseline_block_id` records the block the proof started from: the patches both parents hold after it were applied first, once, and the rest of each side was proven against that. `verify` re-derives that it is a common ancestor of both parents and does not trust it.

## Patch and operations

A patch carries an ordered list of operations, with `op_seq` from 1 and no gap. An operation names **what** it changes by a stable identity, never **where** by position. That is why a merge can adopt a patch unchanged, with its bytes and its author's signature intact.

| Operation | Identifies its target by | Authored by prikk |
|---|---|---|
| `CreateFile` | `node_id`, path | Yes |
| `DeleteNode` | `node_id` | Yes |
| `EditText` | `node_id` + `left_anchor_hash` / `right_anchor_hash` | Yes |
| `ReplaceBinary` | `node_id` | Yes |
| `ChangePerm` | `node_id` | Yes |
| `RenamePath` | `node_id` | Yes, only as declared with `prikk mv` (otherwise a move is a delete and a create) |
| `CreateSymlink` | `node_id` | **No**: symlink authoring is out of scope |

`EditText` also carries `presentation_hint_line`, a display hint that is not part of identity and never affects commutation.

**An `EditText` from another producer is replayed under these rules.** Replay finds the span by its old text, the hashes of the text on both sides and its span id; no byte or line offset is part of identity. The span hash is 32 bytes and equals the hash of the old span text. The old and the new span text are well-formed UTF-8. The target is a live text file. How prikk authors one: [Recording Your Work](../guide/recording.md#content-anchored-text-edits).

A patch's `purpose` is `Normal` or `RollbackDraft`. The second survives the move from the queue to an object, so a rollback draft stays classifiable.

## Recognition claims and sync relations

These relations do not fit the graph above. None of them is a block: they are how one repository tells another what it holds, or records what it received.

**Claim → Block.** A `RecognitionClaim` is a signed statement that named patches were sealed into a named block. It is **never checked against that block or those patches when it is decoded**, which is why a claim can be verified with none of them present ([Data Model](data-model.md#recognition-claims)). Its `patch_ids` and `parent_block_ids` are the block's own, verbatim and in the block's order. Order matters, because the receiver applies the patches in that sequence; so a check against a block that is held compares sequences, not sets. A claim that contradicts a held block is a detected lie and is refused by that separate check.

**Tag → patch set digest → the patches.** `target_block_id` does not survive a move between repositories, because blocks diverge by design even where the history is identical. `patch_set_digest` does. A receiver searches its blocks for one whose closure hashes to the digest. The search can end *not held* (no local branch holds that history yet; nothing is damaged) or *ambiguous* (two local candidates match); either refuses the adoption, and prikk never guesses.

**Received objects → `remotes/` → local refs.** History imported with `bundle import` or `archive import` is recorded under a received pointer named `remotes/<origin ref name>`, apart from branch and tag pointers ([Data Model](data-model.md#received-namespace)). A plain import never moves a local ref, and `sync accept` records no pointer: it holds the accepted patches as pending claims until `sync seal`. Received history becomes local history through an ordinary `merge`. Only `--adopt` lets an import write a local branch ([Following a Shared Branch](../guide/shared-branch.md)). `verify` checks each received pointer and the objects it leads to ([Integrity](integrity-recovery.md#verify-scope)).

## Lifecycle: content, from worktree to sealed history

```mermaid
stateDiagram-v2
    [*] --> Worktree
    Worktree --> ActiveWAL: commit (author signs)
    ActiveWAL --> ActiveWAL: further commits queue
    ActiveWAL --> Sealed: seal (maintainer signs)
    Sealed --> Published: publish (compare-and-swap)
    Published --> [*]
```

Sealed history is append-only. Nothing removes or rewrites a sealed object. A rollback is a new patch that inverts an earlier one.

## Lifecycle: a node

A file and its identity have their own state machine.

```mermaid
stateDiagram-v2
    [*] --> Live: CreateFile
    Live --> Live: EditText / ReplaceBinary / ChangePerm
    Live --> Tombstoned: DeleteNode
    Tombstoned --> Live: CreateFile (restoration-equivalent only)
```

The last transition is the constrained one. Once a `node_id` has been seen, creating it again needs **restoration-equivalence** to the node's latest tombstone: a node identity is never reused for different content. Every `node_id` ever seen is kept for this check, so the lifecycle state grows with the whole history, not with the current tree.

## Lifecycle: a ref

```mermaid
stateDiagram-v2
    [*] --> Open: branch create
    Open --> Open: seal + publish (update_seq + 1)
    Open --> Closed: branch close
    Closed --> Open: branch reopen
```

Closing is a published ref state that carries `closed`. It deletes nothing: history and every object stay.

**A closed branch stays closed.** These commands refuse before their first write, in one sentence that names the way back: `seal`, `merge --into`, `sync seal`, `commit` (the current branch or `--ref`), `rollback-draft --append-inverse`, and `branch create` over the closed name. Publication holds the same line: an open successor of a closed ref state that does not keep the target is refused, so no path extends a closed branch without `branch reopen`. These are not refused, because none extends the branch: `branch create --from` and `tag create --target` (they read it), `merge --from`, `uncommit`, `ref complete`, the `--adopt` imports and every reader.

`prikk branch reopen heads/<name>` is the one way back. It publishes an open ref state with the same target, under the ref's lock, and refuses in the cases [`branch` lists](commands/branches.md#a-closed-branch). One of them is a block anywhere in the branch's history that was sealed by a signer the repository has removed: reopening is judged by the rule `seal` uses.

An older prikk does not read `closed`, and its `seal` reopens a closed branch ([what older releases left](release-compatibility.md#what-older-releases-left)).

## Lifecycle: a repository

Before `init` there is no `.prikk/` directory. `init` creates the layout in one pass and writes `FORMAT` **last**; every other required file is created first, each by an idempotent primitive. An interrupted `init` therefore leaves `FORMAT` absent. A second `init` skips the already-initialized refusal, which fires only once `FORMAT` exists, and creates whatever is still missing. That is safe because an interrupted `init` has no history to lose.

Every other command reads `FORMAT` and refuses if it names a format this prikk does not read: formats 6 to 12 are read, 10 is the default that `init` makes, and 1 to 5 are refused ([Release and Compatibility](release-compatibility.md#repository-format-transitions)). `prikk format upgrade` is the one migration verb. Any other marker is refused by every command, `init` included, against an already-initialized directory (with its own, shorter message).

A repository has no decommission stage. Closing exists only for a branch.

`doctor` and `unlock` are not lifecycle stages: they act on whatever state a repository is in. `doctor` has opt-in repairs, each narrow (the list is in [Integrity](integrity-recovery.md#doctor-repair-boundary)); `--repair-main-ref` is recognized, repairs nothing and is always refused. `unlock` reports stale lock files and, on request, clears them.

## Lifecycle: compaction

Appending never removes a record. These containers collect dead records this way: the ref pointer index, the received index and the trust policy container. `prikk compact` is the only operation that reclaims them, and its `--all` does all of them ([`compact`](commands/repair.md#what-compact-does)).

It reads the live slot of a container, keeps the last record for each key, writes that to the retired slot, and only then makes the generation log name the new slot live. The old slot is untouched until the switch is durable. The result is what a reader computes anyway, so `verify` says the same before and after. `--plan-only` reports the record counts and writes nothing. There is no confirmation prompt: nothing is left for one to decide.

Compaction refuses on any known-corrupt record, not only the last. It is stricter than a read because it overwrites the retired slot: dropping a corrupt record there would turn corruption into permanent deletion. The container's lock is held throughout, so `publish`, trust changes and the imports cannot see a half-done state.

It never touches the ref log or any sealed object under `containers/<type>/`.

## What the model does not currently record

Stated here so that it is not inferred from silence.

- **No patch DAG** ([above](#how-they-relate)).
- **A ref's `required_attestation_ids` are cleared by every ordinary seal**, while closing a branch keeps them.
- **`CreateSymlink`** decodes and validates and cannot be authored. `RenamePath` is authored only by `prikk mv`.
- **The merge base is the newest block both branches reach.** `merge`, `merge-plan` and `merge-evidence` find it when `--baseline-block` is left out. For a history with more than one such block, they try each in block id order and use the first the merge is proven from, and the patches both sides hold after it are applied once, as part of the baseline ([Merging](../guide/merge.md)). No other search is made. Proven from none, the merge is refused as `merge-base-ambiguous`, naming no block.
- **`0x0A` was `ProjectGenesis`.** The code is retired and is never reassigned. Why a repository carries no identity: [Trust and Threats](trust-threat-model.md#trust-roots-and-roles).
- **`Attestation` is defined and never constructed.** Nothing populates its container.
- **A tag's deletion and movement do not travel.** `sync` and `bundle` move a tag's creation and its adoption. A tag deleted or repointed here does not reach a repository that already holds it.
- **No command removes a branch or a tag.** The one pointer a command removes is a received one (`prikk received remove`; the objects it named stay). A branch can be closed and cannot be removed. So a tag cannot be cleared to make room for a new one of the same name: `tag create` refuses an existing name (*integrity error: tag tags/v1 already exists*).

# Commands: Read history and files

## `log`

```sh
prikk log [path] [--limit N] [--ref POINT] [--after BLOCK-ID] [--paths] [--format json]
prikk log --positions [path] [--ref REF] [--limit N] [--format json]
```

`prikk log` lists the history behind a point, newest first, and says which blocks are rollback blocks. `prikk log --positions` lists the states a ref held. Both only read.

### What `log` does

`log` starts at the block the point names and goes from each block to its **mainline parent**, down to the root. The mainline parent of a merge is the side the merge was made into; that of any other block is its one parent. This is the walk that `show`, `tree` and the replay of a ref follow, so the list is a function of the tip block alone: two copies of a repository at one block list one history, however each got there. Every patch stands once, under the block whose replay applies it. `log` does not filter by file path or check whether a rollback was authorized.

`--ref` takes a branch, a tag, a received ref (`remotes/…`) or a block id, and lists the history behind it. A tag lists the history behind the block it names. A block id lists the history behind that block; the `ref:` line then says `a block id (the first block below)` and no id is printed above the first `block` line. Without `--ref`, `log` reads the current branch; one with no sealed block yet lists nothing and exits `0`. What a ref or a point may be is at [Refs and points](../commands.md#refs-and-points).

A block is a rollback block when it references at least one patch marked as a rollback patch. A marked patch that does not decode under the supported replay subset, or that holds no inverse operation, is an integrity error: `log` fails with exit `1`.

#### The other side of a merge

The blocks of the side that was merged in are not entries of the list: their patches stand under the merge. A merge's entry names that side, and the command that lists it:

```text
  merged from: 3f0c… (`prikk log --ref 3f0c…` lists it)
```

After a machine takes a merge of its own work ([One tip again](../../guide/more-than-one-machine.md#one-tip-again)), its own blocks are that side: they are no entries of the list any more, `prikk log --ref <id>` lists them and `prikk show <id>` shows one. In JSON, `mainline_parent_id` names the block the list goes on with, and `parent_block_ids` holds every parent.

A block with more than one parent and no mainline among them cannot be walked past. When the walk needs its parent, `log` fails with exit `1` and names the block (`damaged-repository`); it never ends the list there as if it were whole. A `--limit` that stops above such a block lists, and says `truncated`.

#### `--limit` and `truncated`

`log` lists at most `--limit` blocks. `--limit N` reads `N` blocks and one ref state however long the history is. With `--format json`, `truncated` is `true` exactly when the history holds more blocks than were listed. A history of exactly `--limit` blocks is `false`; `--limit 0` on a history with a block is `true`. The text form prints no such line.

#### `--paths`: the paths each block touched

`--paths` adds to each listed block the operations of its patches, as `kind` and `paths` and no content. They are the `kind` and `paths` that `prikk show <block>` prints for the same operations. A tool that indexes a history by path asks once for the whole of it, where it would otherwise ask `show` once per block.

- **One replay serves the whole listing**, not one per block: the first listed block's starting state is derived once, and each next block starts from the state the last one left. [What `show` costs](#what-show-costs) gives a measured comparison.
- **A block with no single starting state has no `operations`.** A block with more than one parent and no mainline has no state before it to resolve against. `show` refuses it too, and its `kind` says why. The key is absent for it, never `null`. Without `--paths`, no block has the key.
- **The operations of the whole list add up to the tree** of the point: the paths the operations leave created are the paths of `prikk tree`.

#### `--after`: only what is new

`prikk log --after <block-id>` lists the blocks after the named one on the list, newest first, up to the point. It does not list the named block. A tool that keeps an index and its head asks for the blocks after the head, puts them in front, and keeps the newest as its head. An index built from the root and one built increment by increment are the same list.

With `--paths`, the walk starts from the named block's state (its nearest checkpoint), not from the root, so an increment costs one derivation of that state and not the length of the history. With `--limit`, the newest of the blocks after the named one are listed, and `truncated` is about that range. A block that is on the other side of a merge, or in no history of the ref, is not on the list: the refusal says so and names the command that lists that side.

#### `--positions`: the states a ref held

`prikk log --positions` lists what `log` listed before 0.73.0: the ref's chain of ref states, from the newest to the oldest, one entry for each state, with the block it named, its `update-seq` and the state before it. It checks that every entry names a block this repository holds. It does not walk the block graph.

It answers another question. The history says what a ref holds; the positions say **where the ref stood**. A ref state names one block, and what lies between the blocks of two states is not looked at, so a ref made from another, or one that took a merge, lists fewer blocks as positions than its history holds, and a block of a merged side that the ref once stood at is a position and no entry of the history. A tool that asks *did this ref ever stand at this block* reads the positions: `prikk trust maintainer retire --at <ref>=<block>` counts from one, and so does a store that decides whether a delivery is a successor of what it holds. A tool that rebuilds a log entry for entry, one for each state, reads them too.

`--positions` takes `--ref`, `--limit` and `--format` only. With `--paths` or `--after` it is a usage error (exit `2`). A block id is not a ref and holds no positions: `log --positions --ref <block-id>` is refused, and `log --ref <block-id>` lists its history. A tag lists its one state; a received ref lists the states of its own chain from its tip.

#### `recognized by`: who first sealed a block

A block that came in through `sync` has a recognition claim in the repository's claim container, signed by the maintainer who recognized it first. `log` prints one `recognized by <key id> (<outcome>)` line for each held claim that recognizes the block, and none for a block no claim recognizes. [`show`](#show) prints the same lines for a block. Each claim of a listed block costs one signature check.

| `outcome` | Meaning |
|---|---|
| `sound` | the key is adopted here and the signature verifies |
| `unverifiable` | the key is not adopted here: not checked, not a failure |
| `invalid` | the signature does not verify against an adopted key, or is absent |

The set of outcomes is open. A claim that carries no maintainer signature prints `<no key>` for the key id. One claim recognizes a block on every honest path; there are several when the container holds more than one claim for the same block (the case `extract --claim` refuses by name).

### Options of `log`

| Option | Meaning | Default |
|---|---|---|
| `path` | the repository to read; not a file | the current directory |
| `--limit N` | list at most `N` blocks (with `--positions`, `N` states) | `20` |
| `--ref POINT` | the point to read: a branch, a tag, a received ref or a block id (with `--positions`, a ref: not a block id) | the current branch |
| `--after BLOCK-ID` | list only the blocks after that block (not for a received ref) | the whole history |
| `--paths` | add the operations of each listed block (a ref this repository published, not a received one) | off |
| `--positions` | list the states the ref held, not its history | off |
| `--format json` | print `log-report-v2` (with `--positions`, `log-report-v1`) | text |

### What `log` refuses

Exit code `1` unless the row says `2`. Under `--format json` an exit `1` refusal prints `refusal-v1` with the id in parentheses ([all the ids](../json.md#refusals-refusal-v1)); an exit `2` prints no JSON. An absent ref, a block the repository does not hold, an id of another kind, no repository, a format or damage: [Refusals of every command that reads a point](../commands.md#refusals-of-every-command-that-reads-a-point). The rows below are `log`'s own.

| What the program prints (first words) | What to do |
|---|---|
| ``<id> is a block id, and a block is not a ref: it has no positions; `prikk log --ref <id>` lists its history`` (`point-not-found`) | Drop `--positions`: a block id lists its history. |
| ``<id> names no block this repository holds; `log --after` takes a block id `prikk log` listed`` (`point-not-found`) | Give a block id that `log` listed. |
| ``object <id> is a patch, not a block; `log --after` takes a block id …`` (`point-not-found`; the sentence names the kind: a patch, a ref-state) | Give a block id. |
| ``block <id> is not in the history of <ref>; to build the index again from the root, run `prikk log --ref <ref> --paths` without --after`` (`not-an-ancestor`) | Run the command the line gives. The block is on another branch. |
| ``block <id> is behind <ref> only through the other side of a merge, so the history `prikk log --ref <ref>` lists does not hold it and there is no range after it; `prikk log --ref <id>` lists that side …`` (`not-an-ancestor`) | Run the command the line gives: it lists that side. |
| `block <id> has <n> parents and names no mainline among them: its history cannot be listed past it` (`damaged-repository`) | The block cannot be walked past; `prikk verify` says more. Use `--limit` to list above it. |
| ``log --paths does not read a received ref (<ref>); `prikk show <block>` gives the paths of one of its blocks`` | Run `show` on one block at a time. |
| ``log --after does not read a received ref (<ref>); `prikk log --ref <ref>` lists it from its tip`` | List the received ref from its tip. |
| ``log --positions lists the states a ref held and takes --ref, --limit and --format only, not --paths; `prikk log --paths` lists the history`` (exit `2`; the same for `--after`) | Drop the flag, or drop `--positions`. |
| `log --after "…" is not a block id (64 lowercase hex characters)`, `log --limit must be a non-negative integer`, `log --ref must not be empty`, `duplicate --limit flag`, `log accepts at most one path`, `unknown log argument: …` (exit `2`) | Fix the command line. |

### Output of `log`

The text starts with the repository, the ref, the current branch and, for a ref, `update-seq:`, which says where the ref stands; and then lists the blocks newest first. A history with no block prints `history: <empty>`. No id stands above the first `block` line. This is the first block of `prikk log --paths`; the `operation` lines come with `--paths` only, and `…` marks what is left out.

```text
…
ref: heads/main
current branch: heads/main
update-seq: 4
block 65e0fb1590492410af7c92d793094ca4b91951f134ead958b7480499f861e9bc
  kind: Normal
  rollback-block: true
  parents: 1
  patches: 1
  rollback-patches: 1
  patch fe417eb0beb30bc97b660fc6eef5ffe55a6db0ef5cd3ff2883af3cbc8497b28c: undo other
  operation fe417eb0beb30bc97b660fc6eef5ffe55a6db0ef5cd3ff2883af3cbc8497b28c: delete-node: other.txt
…
```

| Line | Meaning |
|---|---|
| `update-seq:` | how many updates the ref has had, where it stands now; not printed for a block id |
| `block <id>` | the block the entry names |
| `kind:` | the block kind (`Root`, `Normal` or `Merge`) |
| `rollback-block:`, `rollback-patches:` | whether the block is a rollback block, and how many of its patches are rollback patches |
| `parents:`, `patches:` | how many parents and patches the block has |
| `merged from: <id> (…)` | for a merge: the other side, and the command that lists it |
| `patch <id>: <message>` | one line for each patch |
| `recognized by <key id> (<outcome>)` | one line for each held claim that recognizes the block |
| `operation <patch id>: <kind>: <path>[ -> <path>]` | one line for each operation, with `--paths` only |

`--positions` prints one entry for each state, each with four more lines: `ref-state:` (the state), `update-seq:` (its sequence number; entries are ordered by it, not by date), `required-attestations:` (how many attestations the state requires) and `previous-ref-state:` (the state before it; `<none>` for the first).

```text
…
block 65e0fb1590492410af7c92d793094ca4b91951f134ead958b7480499f861e9bc
  ref-state: a1c24a8b3cb6e4488760bb49fd4c22d509e5409fac483992d81cff183d4256c4
  update-seq: 4
  kind: Normal
  …
  required-attestations: 0
  patch fe417eb0beb30bc97b660fc6eef5ffe55a6db0ef5cd3ff2883af3cbc8497b28c: undo other
  previous-ref-state: e20dd7969a4c4a5e5bd88140cb551691aa290ebbcedc8a4982f42595824bef67
…
```

No line is a time: [no record carries one](../data-model.md#blocks).

A commit message is text another person may have written, so a control character in it is shown as its code point (`\u{1b}`) and is not sent to your terminal. An escape sequence, a carriage return, a C1 control and the bidirectional controls are made visible. Quotes, backslashes, other scripts and emoji are shown as they are, and a message of several lines keeps its lines. `status`, `uncommit --plan-only` and `doctor --restore-queue-target` show messages the same way; `--format json` is unchanged. File content is shown the same way, and only on a terminal: `show`, `diff` and `cat` make a control character in a file visible when standard output is a terminal, while a pipe, a file and `cat --output` get the bytes as they are.

`--format json` prints `log-report-v2`: the same facts for each block, and once for the document where the ref stands (`position`: `ref_state_id`, `update_seq` and `required_attestation_count`, or `null` for a block id and for a branch with no block). The fields are listed at [`log-report-v2`](../json.md#log-report-v2). With `--positions` it prints `log-report-v1`, as 0.72.0 printed it for `log`: the same document, byte for byte. Four fields of the history need a word here.

- **`parent_block_ids`** holds the block's own parents as stored, `[]` for a root block. They are stored sorted by object id, so the order means nothing: a merge has no first parent to read from it ([Block lineage](../data-model-lifecycle.md#block-lineage)). `parent_count` equals the length. `mainline_parent_id` is the one the list goes on with, `null` for a root.
- **`sealed_by`** holds the maintainer key ids that the block's own signatures record, in stored order. It is as recorded, not as trusted: it lists the keys whether or not this repository has adopted them, so it reads the same before and after `prikk trust maintainer remove` of a sealer. A block sealed by two keys lists both. `verify --format json` carries the same list as `block_seals[].sealed_by`. `bundle preview`'s `sealed_by` lists the signatures of the delivered tip's ref state instead, and the two can differ. Which signatures verify against the adopted keys is answered by `prikk verify` and, for a delivery, by `bundle preview`'s `sealed_by_signatures`.
- **`recognized_by`** is an array on every block, `[]` when no claim recognizes it, with the items `{claim_id, signature: {outcome, key_id}}`. It is an array because one block can have several claims.
- **`truncated`** and **`operations`** are the ones described above. `operations` is present only with `--paths`.

## `show`

```sh
prikk show <block-id|patch-id> [--format json]
```

`prikk show` reports what one sealed block or one patch changed: each operation, its kind, the paths it affects and the content it changed. It reads the patch's own record. [`prikk diff`](#diff) compares two points.

### What `show` does

#### What each operation shows

A patch is self-describing: the content is already in it, so nothing is replayed to find what changed. A block's output is the union of its patches, in the block's own canonical order.

| Operation | What `show` prints |
|---|---|
| `create-file` | `path`, `mode`, `content` |
| `delete-node` | `path`, and the `content` of the deleted file or the `target` of the deleted symlink |
| `edit-text` | `path`, the span that was replaced (`old`) and its replacement (`new`) |
| `rename-path` | `old path`, `new path`, and `asserted by (AUTHOR key id)` |
| `change-perm` | `path`, and `mode` as `<old> -> <new>` |
| `replace-binary` | `path`, and `old` and `new` as `<binary blob <id>, <n> bytes>` |
| `create-symlink` | `path`, `target` |

`edit-text` shows its own before and after span and not a unified diff: prikk's edits are content-anchored spans, not line ranges. A binary blob is shown by its object id and size, never its content.

A rename names every author key that signed the patch, because the signer is part of the same answer as the rename. A patch can carry several author signatures (format 7 and later: another signer's copy of the same patch merges in). The text lists them all on its `asserted by (AUTHOR key ids)` line. JSON carries `author_key_ids`, every signer in canonical order (key id bytes), and `author_key_id`, the first of them. A patch with a rename and no author signature fails the command.

#### Which paths need a replay

The operations `edit-text`, `change-perm` and `replace-binary` name a node, not a path, so finding where they apply needs one replay of a state. `show` does that once for each invocation, and there is no flag to skip it. Which state it replays depends on the target:

| Target | Resolves against | Node-addressed paths resolve? |
|---|---|---|
| A patch in a sealed block | that patch's own state: the block's starting state (its parent's, or empty for the first block), folded with the block's own patches in canonical order up to and including that patch | Yes |
| A queued patch id (committed, not sealed) | the sealed tip with the queue folded on top, truncated at that patch: the state `seal` would give that patch | Yes |
| A bare sealed patch id | nothing: a patch id alone carries no block context, and searching for a block that holds it would make the answer depend on what else is sealed | No: reports `unresolved_node_id` |

Where the state has no live node for an operation, the operation's path is reported as unresolved (`<unresolved node …>` in text; `unresolved_node_id` and `reason` in JSON) and every other operation still renders. This happens for one patch that edits a node and then deletes it.

Each patch resolves against the state at that patch, not at the end of its block. If a later patch in the same block renames the path an earlier one edited, or deletes the node, the earlier patch's `edit-text` still names the path it had at the time, never the later name and never `unresolved_node_id`. A patch shows the same paths before and after `seal`: the block form and the queued form apply the same fold.

#### Content that is unavailable

A content reference is an id, not a guarantee. `create-file`, the file preimage of `delete-node` and both sides of `replace-binary` name a blob by its content id. Once a text file has been edited, its earlier identity is not written back to the object store: the content is rebuilt by replay instead. The exception is a checkpoint, which stores the content of every file live at that block ([Checkpoints and snapshots](../data-model.md#checkpoints-and-snapshots)).

If a referenced blob is absent from the object store, that one piece of content is reported as unavailable (`<unavailable blob <id>>` in place of the content; JSON `kind: unavailable` with the blob id). It is a named state, distinct from empty content. Every other operation still renders and the command exits `0`. It is not evidence of damage: the usual cause is a deleted file whose most recent edit left its old identity unbacked, and `show` cannot tell that case from any other blob that never reached the store.

#### The state of a patch

`show --format json` says which state a patch is in, as `state`. A patch has one.

| `state` | Meaning |
|---|---|
| `queued` | committed to this repository's own active WAL, not sealed. The text adds `queued: yes`; JSON has `"queued": true` (`false` for every patch read from the object store) |
| `sealed` | named by a block this repository holds, whether or not any ref still reaches that block |
| `pending` | verified and stored by `sync accept` and named by a held recognition claim, but sealed by no block here |
| `unclaimed` | held, but sealed by no block and named by no claim: the leftover of a crashed or interrupted import, a patch accepted by hand without a claim, or (format 12) a patch whose every claim `sync unaccept` took back |

`state` is the same whichever id names the patch, a block's own id included: a patch that a rollback or `received remove` left unreached by any tip is still `sealed`, because its block is still held. A patch that is queued and sealed at once, in the moment between sealing a block and clearing the queue, reads `sealed`: `show` looks for a real object before the queue.

An id that `prikk status --format json` lists under the queue is looked up in the active WAL when the object store does not hold it. It renders as it will once sealed, with node-addressed paths resolved from the truncated baseline of the table above. An id found in neither place is refused.

For a patch whose every claim `sync unaccept` took back, `acceptance_note` is `taken-back` and the text prints a line that starts `no longer accepted here: …`. Where the log of work taken back cannot be read, `acceptance_note` is `not-known` and the text prints a line that starts `not known whether it is still accepted here: …`; `show` goes on.

#### A pending patch's path

A pending patch's node-addressed operations resolve a real path when a recognition claim that names the patch leads back, through as many further held claims as it takes, to a block this repository already holds, sealed or received. The patches of every link are folded in order onto that block's state, the way a sealed block's patches fold onto its parent's. A claim's declared parent can also be the block that another held, unsealed claim recognizes; the walk is the one `extract --claim` makes. When the chain resolves the path, the patch's `resolved_through_claim_id` names the claim that names the patch itself (the foot of the chain), never a link earlier in it, and the text prints `resolved through claim: <id>`. The signature outcome of that claim is in [`sync pending --format json`](../json.md#sync-pending-v1).

A claim whose maintainer signature is invalid is skipped, at every link the chain passes through. A link whose patches do not fold against its own declared parent is skipped the same way, and its fold failure is named as the reason. In neither case does `show` refuse.

The path stays unresolved when every claim that names the patch fails. `unresolved_node_id` then carries a `reason` that names which case applies. When claims fail for different reasons, the most specific is reported:

| Order | The path stays unresolved because |
|---|---|
| 1 | a claim in the chain has an invalid maintainer signature |
| 2 | a link's patches do not fold against its declared parent |
| 3 | a block in the chain is recognized by two or more held claims, and none or more than one of them is signed by an adopted key (a shared-block collision) |
| 4 | the chain loops back on itself (a cycle) |
| 5 | a link's declared parent is itself only pending: the chain of claims is not realized yet |
| 6 | a link names more than one parent, with no mainline to pick |

The first two are about the failing claim's own soundness. The collision and the cycle are facts about the store. The last two say only where the walk stopped.

A bare sealed patch id shown directly stays unresolved too, and says why: `show` does not search for the block that sealed it, and `prikk log` or `prikk tree` finds it. An `unclaimed` patch has no claim to resolve through, so its node-addressed operations are unresolved with that reason (`this patch is held, but sealed by no Block and named by no held recognition claim -- nothing seals or claims it yet`).

#### What `show` costs

A block's starting state comes from the nearest checkpoint this repository has verified and an adopted maintainer signed, the same rule `seal` uses ([What Seal Checks](../trust-threat-model.md#what-seal-checks)). Every block and patch below the checkpoint is still read once, so `show <block>` grows with the block's height. With no usable checkpoint (a repository whose record is empty, a checkpoint signed by a key not adopted here, a received ref nothing has verified), `show` replays from the first block.

A tool that calls `show` once per block to index a whole history pays the sum, which grows with the square of the length. On a history of 2,000 one-line edits, 2,000 `show` runs took 16 to 17 seconds, and `log --limit 2000 --paths` took 55 to 66 milliseconds (release build, tmpfs). A tool that indexes a history by path uses [`log --paths`](#--paths-the-paths-each-block-touched), and then `log --after <block-id> --paths` for only the blocks after the one it already holds. Keep `show` for one block, or for the content of an operation, which `log --paths` does not carry.

### Options of `show`

| Option | Meaning | Default |
|---|---|---|
| `<block-id\|patch-id>` | the block or patch to report: 64 lowercase hex characters; a queued patch id works | none; one id is required |
| `--format json` | print `show-report-v1` | text |

### What `show` refuses

Exit code `1` unless the row says `2`; the JSON form is as for `log`. `show` exits `0` for every id it resolves, whether or not a path is unresolved or a content reference is unavailable.

| What the program prints (first words) | What to do |
|---|---|
| `show requires <block-id\|patch-id>`, `show accepts exactly one id`, `show id must be a lowercase 64-hex object id …`, `unknown show argument: …`, `show --format does not support "…"` (exit `2`) | Fix the command line. |
| `precondition not met: no object <id> in the object store or the active WAL; …` (`object-not-found`) | The line says where ids are listed: `prikk status --format json` for queued patches, `prikk log` for sealed ones. |
| `unsupported object type: show requires a Block or Patch id; <id> is a <type>` | Give a block or a patch id. |
| `integrity error:` naming the problem: a referenced blob whose hash does not match, whose stored type disagrees, whose payload is malformed, or that is a snapshot blob where file content belongs | The object store reports damage, and `show` does not render it as unavailable. See [Error classes](../commands.md#error-classes). |
| `integrity error:` `… has no AUTHOR signature`: a patch with a `rename-path` and no author signature | See [Error classes](../commands.md#error-classes). |
| `precondition not met:` with a line that says there is no repository at the path | Run `show` inside the repository. |

### Output of `show`

```text
patches: 1

patch 428c9028a4cfb6a2b155e5300ad619250b36a988af969a3d3f9af51710249359
author ed25519-95e8eac034e12a68 (sound), key 95e8eac034e12a68470357486622f646ea0746165d8f3212c072a47b85285c37
  operation 1: edit-text
    path: a.txt
    old:
two
    new:
TWO
```

| Line | Meaning |
|---|---|
| `patches: N` | how many patches the target holds |
| `recognized by <key id> (<outcome>)` | for a block, one line for each held claim that recognizes it, after `patches: N`; none when no claim does, and none for a patch id. [`log`](#recognized-by-who-first-sealed-a-block) describes the claims and the outcomes |
| `patch <id>` | one for each patch |
| `author <key id> (<outcome>), key <64 hex digits>` | the author key id the signature names; where no key is recorded for the id, the line says `key not recorded here`; absent for a patch with no author signature |
| `queued: yes`, `resolved through claim: <id>`, the `acceptance_note` lines | as described above |
| `operation <n>: <kind>` and its lines | as in the table of operations |

The author line is the id the signature names, not a verified author: `sound` means the signature verifies against the key material recorded for the id, and for a patch that arrived in a delivery that material came with it. The outcomes are explained at [the author key a patch names](../json.md#the-author-key-a-patch-names).

`--format json` prints `show-report-v1`, with the same content as the text. The fields are listed at [`show-report-v1`](../json.md#show-report-v1). For a block, a top-level `recognized_by[]` holds `{claim_id, signature: {outcome, key_id}}`, always written and `[]` when no claim does. Each patch carries `state`, `queued` and `acceptance_note`, which say what the table of states says, and `author`, which is `null` for a patch with no author signature.

Comparing two arbitrary points in history is a separate command with its own cost: [`prikk diff`](#diff) replays both points, or one point and the worktree, and shows the difference as unified hunks.

## `diff`

```sh
prikk diff [path] [--from <ref|block-id>] [--to <ref|block-id>] [--path <p>]... [--format json]
```

`prikk diff` shows what changed between two states: two points, or a point and the worktree. It shows content: every text change as unified hunks, the way `diff -u` prints them.

### What `diff` does

A state is a **point** (a ref or a bare block id: see [Refs and points](../commands.md#refs-and-points)) or **the worktree**. Three calls are valid:

| call | left side | right side |
|---|---|---|
| `prikk diff` | the current branch's tip, with its queued commits folded on top | the worktree |
| `prikk diff --from A` | point `A`, exactly | the worktree |
| `prikk diff --from A --to B` | point `A` | point `B` |

A lone `--to` is a usage error: it names a right side and no left one.

#### What each side is

- **A point** is a ref (a received ref, `remotes/…`, too: it is read and not adopted) or a bare block id. `--from heads/main --to <block-id>` and `--from <block-id> --to <block-id>` are both fine, and a ref and the block it points at give the same answer.
- **The worktree** is **what `prikk commit` would author**. The report is built from `commit`'s own rules, so it cannot disagree with the commit it predicts: run `prikk commit`, then `prikk diff`, and it is empty again.

What follows from that:

- **A new file is `added`, with its content.** prikk has no index, and `commit` authors every worktree file `.prikkignore` does not exclude, so there is no separate "untracked" list. **A file that [`prikk worktree-status`](record.md#worktree-status) calls *untracked* is an `added` entry in `prikk diff`.**
- **Ignored paths never appear**, as an entry or as anything else. An ignore rule cannot hide a path that is already tracked: a tracked file that a later rule covers still shows its edits ([Ignoring Files](../../guide/ignore.md)).
- **The left side of a bare `diff` is the current branch's tip with its queued commits folded on top**, because that is what `commit` authors against. When commits are queued and not yet sealed, the `from:` line says so: `from: heads/main (block ea5d…, plus 1 queued commit not yet sealed)`. In JSON the left side carries `queued_patches`, the number of commits folded on top. `--from <point>` compares against that point exactly, queue or no queue.
- **A current branch that has never been sealed** has the **empty state** on the left: every file `commit` would author is `added`, the exit code is `0`, and the `from:` line reads `from: heads/main (not published: the empty state)`. The current branch is never absent, published or not, so naming it with `--from` refuses no more than leaving `--from` off does. `--from` naming any *other* ref that does not exist refuses.
- **A queued, unsealed commit is where the two forms part ways**, by the same rule as above. The bare left side folds the queue on top of the empty state, so a queued file reads as already there. `--from heads/main` compares against the empty state *exactly*, so a queued file reads as `added`.
- **It changes no history, and takes no lock, no index and no marker:** `prikk diff` reads. A bare `diff` can write the replay-verified cache file (`.prikk/cache/replay-verified-blocks.v1`), best effort, and nothing else; it is a cache, never authoritative. It works while another process holds the active lock, and while the worktree is provisional (materialized from a snapshot and not yet verified) or an interrupted materialization left its marker, states in which `commit` refuses. It clears neither marker. After an interrupted materialization, a file the interrupted write never created reads as `deleted`, which is what `commit` would have signed; that is why `commit` refuses there.

#### Renames are declared, never guessed

A `renamed` entry exists **only** where history (or a live `prikk mv` on the worktree side) **declares** a rename. Deleting a file and creating another with the same bytes is a `deleted` and an `added`, never a rename: nothing here infers one from similar content. A rename is the same *file* at a new path, so:

- a chain of renames `a → b → c` is **one** `renamed` entry from `a` to `c`, whatever the two points are;
- a file deleted and then created again, at its old path or at another, is a **different** file, so it is never `renamed`: at a new path it is `deleted` plus `added`, at the same path it is `modified`;
- a rename that also changes the content shows its hunks.

With `--from <a point on another branch>`, the worktree side takes node identity from the **current** branch's baseline, so a rename is paired only where the two agree. Across branches, read a `deleted` plus an `added` as "these two paths were not paired here", not as "no rename was declared".

#### Paths `commit` refuses

Some worktree entries `commit` cannot author: a symlink (Unix), a FIFO or socket, a name that is not a safe repository path, a file recorded as text whose content is not valid UTF-8. `prikk diff` **names** each one, once, with the refusal `commit` prints for it, and shows no content. The exit code stays `0`.

```text
unsupported paths: 1
  link: precondition not met: link: worktree symlink authoring is out of scope
```

A tracked file replaced by a symlink is named here and is **not** also reported `deleted`. The rest of the diff is still shown. `unsupported_paths` is **always empty between two points**; only the worktree form fills it.

#### The cost, and the bound on the line diff

**Two points** cost two anchored replays, as [`checkout --patch-plan`](#checkout) does. **The worktree** costs one read of the baseline plus a read of every worktree file, as `worktree-status` does, and materializes the baseline text of the files that changed only. `--path` filters the output; it does not shrink the work.

The line diff finds the **shortest** edit script **within a work bound**: 45,000,000 search steps for one file. A step is one diagonal visited or one line followed inside the search, so the bound counts work, never time, and is the same on every machine. Almost every diff finishes far inside it. Two large files that share many lines in very different orders (a file with its lines reversed, say) can reach it. The search then stops, and the region it had not resolved is shown as **deleted and re-added**. The hunks are larger than the shortest, and they still apply: applying them reproduces the right side byte for byte.

**You are always told.** Every entry in `--format json` has a `minimal` boolean: `true` when its script is the shortest, `false` when the bound engaged. The text output puts a `note: not the shortest edit script` line under that entry's header. The same two inputs give the same output on every run and every machine.

### Options of `diff`

| option | meaning | default |
|---|---|---|
| `path` | The repository to read: a directory, not a file. At most one. | the current directory |
| `--from <ref\|block-id>` | The left side: a point, compared exactly against the worktree, or against `--to`. | with no `--to`: the current branch's tip with its queued commits |
| `--to <ref\|block-id>` | The right side: a point. Needs `--from`. | the worktree |
| `--path <p>` | Show only the entry at this path: an exact repository-relative path, not a prefix. Repeat the flag for more paths. A renamed entry matches by its old or its new path. | every path |
| `--format json` | Print `diff-report-v1` instead of text. | text |

### What `diff` refuses

An absent ref, a block the repository does not hold, an id of another kind, a value that is no point (exit `2`), no repository, a format or damage: [Refusals of every command that reads a point](../commands.md#refusals-of-every-command-that-reads-a-point), with `--from` and `--to` in place of `--ref`. The rows below are `diff`'s own.

| refusal | what the program prints | way out |
|---|---|---|
| a `--path` that is not a repository-relative path (exit `2`) | `diff --path "…" is not a valid repository-relative path (…)` | Give a path relative to the repository root. |
| a lone `--to` (exit `2`) | `diff --to needs --from as well: …` | Add `--from`, or leave `--to` off. |
| a repeated flag, a second `path`, or a `--format` other than `json` (exit `2`) | `duplicate --from flag`, `diff accepts at most one path`, `diff --format does not support "…"` | Give each flag once. |
| an operation replay does not support, anywhere in either history | the whole call fails and nothing is printed | None in `diff`. |
| a blob that is missing or does not recompute | `integrity error`; no entry is shown as unavailable, because a comparison with a hole in it is not a comparison | Run `prikk verify` to find the damage ([Integrity](../integrity-recovery.md)). |
| a live rename declaration that `commit` would refuse (both paths present, say) | `commit`'s own message, and nothing on stdout | The message names the way out. |

The current branch is never absent when it is the worktree's baseline (`--from` alone, or `--from` left off). Named as one side of two points with `--to`, it refuses as an absent ref: `ref <name> does not exist in this repository`.

### Output of `diff`

The text output starts with the repository, the two sides and the number of entries; two states that are the same print `no differences` instead, with exit `0`. Each entry follows, in canonical path order:

```text
diff repository: /path/to/repo/.prikk
from: heads/main (block ea5d…)
to: worktree
entries: 3
renamed docs/old.md -> docs/new.md
added notes.txt
--- /dev/null
+++ b/notes.txt
@@ -0,0 +1 @@
+a new file
modified src/main.rs
--- a/src/main.rs
+++ b/src/main.rs
@@ -1,3 +1,3 @@
 fn main() {
-    let old = 1;
+    let new = 2;
 }
```

#### Statuses

Each differing path has **one** status, in canonical path order (a `renamed` entry stands at its new path). A path that is the same on both sides is not listed.

| Status | Meaning |
|---|---|
| `added` | On the right only. |
| `deleted` | On the left only. |
| `modified` | A text file whose content differs. |
| `renamed` | A **declared** rename: the same file at a different path ([above](#renames-are-declared-never-guessed)). |
| `mode` | Same content, different mode (the executable bit). |
| `binary` | A binary file whose content differs: ids and sizes, never bytes. |
| `symlink` | In the schema, **never produced**: replay applies no symlink operation, so a history holding one fails the call, and a worktree symlink is an unsupported path ([above](#paths-commit-refuses)). |

A mode change shows in the entry line next to the status, for example `renamed docs/old.md -> docs/new.md (mode 100644 -> 100755)`.

#### Hunks, and `patch`

Text changes are unified hunks with **3 lines of context**, headed by the `---`/`+++` lines `patch(1)` reads (`/dev/null` on the side that has no file). A last line without a newline is marked `\ No newline at end of file`, exactly as `diff -u` marks it, and a line ending in `\r\n` is a different line from one ending in `\n`. Applying an entry's hunks to its left content reproduces its right content byte for byte, on Windows as everywhere; `patch` on Unix applies the printed text.

On a terminal, a control character in file content is shown as its code point (`\u{1b}`), as `log` shows one in a message. A pipe or a file gets the bytes as they are.

#### Binary files

A binary entry shows the size of each side and an **id**, and never a byte:

```text
binary src/big.bin (binary: 3000 bytes, id b859… -> 3100 bytes, id f681…)
  read a side with `prikk cat --path <p> --ref <block-id>`:
    prikk cat --path src/big.bin --ref ea5d…
    (the worktree side is the file itself, at src/big.bin)
```

The `prikk cat` line names the **block** a side resolved to, not the name you gave, because a ref may move before you run the command. The worktree side has no block: it is the file itself. **The left side of a bare `diff` with queued, unsealed commits has no block either**: it is the sealed tip *plus* that queue, a state no block names. So no `--ref` line is printed for it, and the text says the side "can be read only after `prikk seal`". For a binary file on the worktree side, the id is the one the file would have once committed. **`content_id` exists for binary files only**, as in [`prikk tree`](#tree): a text file is its own content.

#### `--format json`: `diff-report-v1`

`--format json` prints the same report as `diff-report-v1`. Every field is a row at [`diff-report-v1`](../json.md#diff-report-v1). What is about this command:

- `entries` are in canonical path order. An entry's `path` is the right side's path (the left's for a deletion).
- `from` and `to` of an entry hold the fields of a `tree-listing-v1` entry, written by the same code, without the path. A side is absent where the path is not there.
- `hunks` holds one string per hunk, each starting at its `@@` line and ending in a newline. It is `[]` for a binary, mode-only or content-identical entry.
- `unsupported_paths` is in path order.
- There is no `untracked` list: a new worktree file is an `added` entry.

## `tree`

```sh
prikk tree [path] [--ref <ref|block-id>] [--prefix <p>] [--format json]
```

`prikk tree` lists every file present at a point, in canonical path order (byte order of the path). There are no directory entries: prikk records paths, not directories, so a directory is just the shared leading components of the paths under it.

### What `tree` does

A **point** is a ref (`heads/main`, `tags/v1`, `remotes/heads/main`) or a bare block id: see [Refs and points](../commands.md#refs-and-points). Reading a point adopts nothing and trusts nothing. A received ref (`remotes/…`) lists like any other.

In a fresh repository whose branch has never been sealed, the listing is empty and the exit code is `0`. Naming that same branch with `--ref` answers exactly the same way, because the current branch is never absent, published or not. An explicit `--ref` naming any *other* absent name refuses.

**Cost.** One replay of the point, anchored at its nearest checkpoint, like `checkout --patch-plan`. `tree` **holds one file at a time**. A file's size is in the record that holds its bytes (a binary file's declared size; a text file's is counted), so `tree` reads each file it lists, validates it as every read does, measures it and lets it go. Peak memory is about the largest listed file, not the whole tree: [What scale to expect](../current-state.md#what-scale-to-expect). It still reads every listed file, so a damaged one among them is found by the listing.

### Options of `tree`

| option | meaning | default |
|---|---|---|
| `path` | The repository to read: a directory, not a file. At most one. | the current directory |
| `--ref <ref\|block-id>` | The point to list. | the current branch |
| `--prefix <p>` | Keep the paths at or under `p`, by whole path components: `--prefix src/` (or `src`) lists `src/main.c` and never `srcx/a.txt` or `src.c`. The text header gains a `prefix: <p>` line. A prefix that matches nothing lists no entries, exit `0`. The point's state is whole-tree either way, but a file is read only when it is listed, so a prefix shortens the reads as well as the output; `--prefix` over nothing reads no file. | every path |
| `--format json` | Print `tree-listing-v1` instead of text. | text |

### What `tree` refuses

An absent ref (never the current branch), a block the repository does not hold, an id of another kind, a `--ref` that is no point (exit `2`), no repository, a format or damage: [Refusals of every command that reads a point](../commands.md#refusals-of-every-command-that-reads-a-point). The rows below are `tree`'s own.

| refusal | what the program prints | way out |
|---|---|---|
| a `--prefix` that is not a repository-relative path (exit `2`) | `tree --prefix "…" is not a valid repository-relative path (…)` | Give a path relative to the repository root. |
| a repeated flag, a second `path`, or a `--format` other than `json` (exit `2`) | `duplicate --ref flag`, `tree accepts at most one path`, `tree --format does not support "…"` | Give each flag once. |
| an operation replay does not support, anywhere in the history (a symlink, for one) | the whole call fails and nothing is listed, rather than listing part of the tree | None in `tree`. |
| damage the store reports where the listing needs it | `integrity error`; nothing is listed, no entry is listed as unavailable and no partial listing is printed | Run `prikk verify` to find the damage ([Integrity](../integrity-recovery.md)). |

A damaged checkpoint copy of a file is not a refusal where the history still holds the file: see [When `tree` and `cat` refuse](#what-cat-refuses).

### Output of `tree`

```text
tree repository: /path/to/repo/.prikk
ref: heads/main
target block: ea5d…
entries: 4
  100644 text 4 docs/old.md
  100755 text 18 run.sh
  100644 binary 3000 src/big.bin
  100644 text 31 src/main.rs
```

Each line is the file's mode (octal), its encoding, its exact size in bytes, and its path. With a block id the header reads `block: <id>` instead of `ref: <name>`. In a fresh repository `target block` reads `<not published>`.

- **Encoding.** `text` or `binary`, by the same classification `checkout --patch-plan --format json --content-path` reports. A file is text when it was committed as text.
- **The mode is one number, shown two ways.** The text output prints it octal, as `ls -l` and `git ls-tree` do (`100644`, `100755`); the JSON prints the same number in decimal, as `checkout` reports it (`33188`, `33261`). `100644` octal *is* `33188` decimal; the two forms never disagree:

  | file | text | JSON `mode` |
  |---|---|---|
  | an ordinary file | `100644` | `33188` |
  | an executable | `100755` | `33261` |

  **On Windows, expect `100644` for files committed there.** Windows has no executable bit, so prikk cannot observe one: a file first committed on Windows is recorded `100644`, and committing on Windows never changes a mode that history already records. That is a platform limit, not lost data. History committed on Linux or macOS still carries `100755` for its executables, and `tree` shows every recorded mode on every platform. See [Platforms](../platform-support.md).
- **Size** is exact: a text file's content is reconstructed by replay, and its length is counted, not estimated.

#### `--format json`: `tree-listing-v1`

`--format json` prints `tree-listing-v1`. Every field is a row at [`tree-listing-v1`](../json.md#tree-listing-v1). What is about this command:

- `point` is the point exactly as given; `target_block_id` is the block it resolved to, so a consumer can cache by block. For an unpublished current branch it is `null`, with no entries.
- `mode` is the full file mode, the same number `checkout` reports (`33188` is `100644`, `33261` is `100755`).
- **`content_id` is present only for a binary file**: its stored blob id. A text file never has one, even when a checkpoint happens to store its content, so a listing does not change with checkpoint cadence. Treat it as a cache hint, not as a way to fetch content.

## `cat`

```sh
prikk cat --path <p> [--ref <ref|block-id>] [--output <file> [--force]] [--max-bytes <N>] [--format json]
```

`cat` writes one file's bytes at a point, text or binary, to stdout or to a file. It is the one command whose job is bytes: `diff` never prints binary content, and `checkout --content-path` reports text only inside a plan.

### What `cat` does

```sh
prikk cat --path src/main.rs                      # to stdout
prikk cat --path src/big.bin --output ./big.bin   # to a file
prikk cat --path src/main.rs --ref <block-id>     # at an older block
```

Without `--ref` the point is the tip of the current branch. A point is a ref or a bare block id ([Refs and points](../commands.md#refs-and-points)).

The content is resolved in full before one byte is written. A failure anywhere (an operation replay does not support, damage, a bound) writes nothing at all.

`--max-bytes <N>` refuses content larger than N, names the size and the bound, and writes nothing, not even a partial file. It bounds what is written, not the memory used: [What scale to expect](../current-state.md#what-scale-to-expect).

`--output <file>` refuses an existing file unless you pass `--force` (the rule of `bundle export`), and refuses any path inside `.prikk/`. The write goes to a temporary file beside the destination and is renamed into place, so a failed or interrupted write leaves the destination untouched.

`--output` applies the recorded mode, through the function `extract` uses. A file prikk recorded as executable (0755) is written executable, any other file as 0644, whether the destination is new or replaced with `--force` (the old file's mode is not kept). Those are the only two modes in history prikk accepts, and a setuid, setgid or sticky bit is never taken from content. Where there is no POSIX mode (Windows) nothing is applied and the platform's default holds, as for `extract`. Writing to stdout has no mode.

Binary content never reaches a terminal. With stdout on a terminal, a binary file refuses and names `--output`; nothing is written. History from someone else cannot drive your terminal by being printed. Text goes to a terminal with its control characters made visible (an escape sequence is shown as `\u{1b}`, as `log` shows a message), so a file cannot rewrite your screen. Redirecting or piping stdout is not a terminal, and `--output` is a file, so `prikk cat --path src/big.bin > big.bin` writes the bytes.

With `--format json`, `cat` writes no bytes and no file: `--output` is checked and then ignored.

### Options of `cat`

| option | meaning | default |
|---|---|---|
| `--path <p>` | The file, as a repository-relative path. | required |
| `--ref <ref\|block-id>` | The point to read at. | the tip of the current branch |
| `--output <file>` | Write the bytes to this file instead of stdout. | stdout |
| `--force` | With `--output`, replace an existing file. Without `--output` it does nothing. | refuse an existing file |
| `--max-bytes <N>` | Refuse a file of more than N bytes. | no bound |
| `--format json` | Print the file's metadata (`path-content-v1`), no bytes. | the bytes |

### What `cat` refuses

Exit `1`, unless the row says `2`. Under `--format json` each exit-1 refusal prints one `refusal-v1` document, with the id of the third column ([the document](../json.md#refusal-v1)). The refusals of the point and of the repository (an absent ref, a block the repository does not hold, an id of another kind, no repository, a format, damage, a failed read, a path of a newer `prikk`) are in [Refusals of every command that reads a point](../commands.md#refusals-of-every-command-that-reads-a-point); `tree` refuses the same way. The rows below belong to `cat`: the path, `--max-bytes`, `--output` and a terminal.

| cause | the line starts | JSON `refusal` | way out |
|---|---|---|---|
| The current branch has no published history | `precondition not met: path <p> does not exist at <ref> (<ref> has no published history yet)` | `point-not-found` | Seal first. `tree` answers such a branch with an empty listing, exit `0`. |
| A path that is not a file at the point: it never existed, was deleted by then, or is a directory prefix such as `src` | `precondition not met: path <p> does not exist at <point>` | `path-not-found` | List the files with `tree`. |
| The file is over `--max-bytes` | `precondition not met: <p> is <n> bytes at <point>, above the --max-bytes bound of <N>` | `over-max-bytes` | Raise the bound, or leave it out. |
| `--output` names an existing file | `precondition not met: refusing to overwrite existing file <file>; pass --force to replace it` | `destination-exists` | Pass `--force`, or name a new file. |
| `--output` is inside `.prikk/` | `precondition not met: refusing to write inside the repository's own `.prikk` directory: <file>` | `destination-inside-repository` | Write outside `.prikk/`. |
| Binary content, stdout on a terminal | `precondition not met: <p> is binary, and binary content is not written to a terminal` | none: a text-mode refusal only, since `--format json` never writes bytes | Redirect stdout, or pass `--output <file>`. |
| `--path` (or, for `tree`, `--prefix`) is not a repository-relative path; `--path` is missing; `--max-bytes` is not a number | `cat --path "<value>" is not a valid repository-relative path`, `cat requires --path <p>` | exit `2`, no document | Correct the argument. |
| An operation replay does not support, anywhere in the history | the line names what failed. Nothing is listed or written, and no entry is shown as unavailable | `damaged-repository` | Run `prikk verify`, then `prikk doctor` ([error classes](../commands.md#error-classes)). |
| A failed write of `--output` | `failed to create a temporary file beside the destination at <file>…: <reason>` | none: `--format json` writes no file | Fix what the reason says (a missing directory, a permission) and run it again. |

#### A damaged checkpoint copy of a file

A damaged checkpoint copy of a file is not damage where the history still holds the file. A checkpoint is a shortcut; the history is the record. A read that needs a damaged copy replays the whole history instead and warns: *the snapshot of Block … failed validation (…); this report replayed the whole history instead -- run `prikk verify`*. It fails only where the history cannot supply the file either, as when the damaged blob is one the history's own replay reads.

A read needs a copy when it prints the file (`cat`), lists it (`tree`), or when a block after the checkpoint edits, replaces, renames or deletes it. A read that never needs the damaged file succeeds, without a warning. A checkpoint whose manifest does not validate (a damaged manifest, a blob it names that is not stored, a state root that does not recompute) is used by no read: each replays the whole history and warns. `prikk verify` finds the damage in every case. See [Known limitations](../current-state.md#known-limitations).

### Output of `cat`

The file's bytes, to stdout or to `--output`, and nothing else. `--format json` is `path-content-v1` ([fields](../json.md#path-content-v1)).

#### `--format json`: `path-content-v1`

```json
{
  "schema_version": "path-content-v1",
  "point": "heads/main",
  "target_block_id": "98091f3e…",
  "path": "src/big.bin", "kind": "file", "encoding": "binary", "mode": 33188, "size": 240128, "content_id": "b79a1d59…"
}
```

No bytes. The fields are those of one `tree-listing-v1` entry, computed by the same code, so a consumer can choose between rendering inline and downloading, and show a size, before it fetches anything.

## `extract`

```sh
prikk extract [--ref <ref|block-id>|--claim <claim-id>] <dir> [--allow-full-replay] [--plan-only] [--max-bytes N] [--max-files N] [--format json]
```

`extract` writes every file at a point into a new directory that does not exist yet, with no repository history and no worktree state: the shape `git archive | tar -x` produces. With neither `--ref` nor `--claim` the point is the tip of the current branch. A point is a ref or a bare block id ([Refs and points](../commands.md#refs-and-points)).

### What `extract` does

`<dir>` must not exist. It must also be outside this repository's root, `.prikk/` included. The check compares paths by identity, never by spelling: a relative path, a `..` that lands back inside, a symlinked parent, and on Windows a differently-cased or short-name spelling of the root all refuse, as a plain path inside the worktree does. A sibling directory whose name merely starts with the repository's name is fine. A copy left inside the repository would be picked up as worktree content by the next `commit`.

Each file gets its recorded mode, as `cat --output` gives it ([What `cat` does](#what-cat-does)).

The write is atomic. The files go into a temporary sibling, `<dir>.prikk-extract-tmp`; every file and directory is synced; one no-replace rename then moves the sibling into place. A crash never leaves a target with missing or partial content. A run that fails removes its sibling. A sibling left by a crash refuses the next run by name: `extract` never reuses it and never deletes it.

`extract` anchors only where a writer would: the admitted-snapshot rule that `checkout` uses when it writes the worktree, never the weaker rule that lets `cat` and `tree` read any snapshot that decodes. A `remotes/...` ref under a key this repository has not adopted therefore replays fully from its own genesis. Past 63 blocks with no admitted snapshot in reach, `extract` refuses and names the distance ([refuses](#what-extract-refuses)). `--allow-full-replay` reads the point anyway.

A file whose content has not changed since the anchor streams straight from its stored blob id, also when it was renamed after the anchor (at its new path). Peak memory follows the largest single file, not the point's total size, whether the point is named by `--ref`, by a block id or by `--claim`: [What scale to expect](../current-state.md#what-scale-to-expect) gives the figures. The plan for a `--claim` costs about 1.1 to 1.3 times the plan for a ref or block id (measured); the cost both share is streaming the largest file once.

`--plan-only` reports the point's file count, total bytes, largest file and `provisional`, and writes nothing: no target, no temporary sibling. `<dir>` is still required and is not checked. The refusals about the point and the bounds apply to it as to a real run. It reads every file once, as a real run does ([Known limitations](../current-state.md#known-limitations)).

`--max-bytes` and `--max-files` refuse the whole point, by name, before the first byte is written. To learn the point's size, each file not already resident is read once: the cost a real write already pays. The bound on how far back the nearest admitted snapshot may be is a separate, cheap guard against unbounded history depth. It is checked before a single patch or blob is read, and these flags never relax it.

`--claim <claim-id>` (not with `--ref`) previews a pending recognition claim, the id `sync seal --claim` takes, as if its patches were sealed onto its declared parent, without sealing anything. Use it to see what a claim would produce, its size or its files, before you seal it.

When the claim's declared parent is not a real, reachable block, `extract --claim` walks back through the other held claims. Each link is checked:

- The walk goes back through whichever other held claim recognizes the parent block, until it reaches a block reachable from some branch or received history this repository holds. If it cannot continue, it refuses with `claim-parent-not-sealed`, as for a parent this repository never received.
- A claim that names more than one parent (one built from an ancestor `Merge` block) is refused by name at any position in the chain, not only the one on the command line. No field says which parent is the mainline, so it is refused and not guessed.
- When two or more held claims recognize the block the walk needs, the one signed by a key this repository has adopted is used, and every other candidate is named in the report. With none, or more than one, signed that way, the command refuses. A chain that would revisit a block refuses as a cycle.
- Every link's MAINTAINER signature is checked, the claim named on the command line like the others. One that fails against an adopted key, or that carries no MAINTAINER signature, refuses the whole command. A signature that names a key this repository has not adopted is not a failure and does not refuse by itself.
- A link whose patches do not apply onto the state before it refuses by name, distinct from a damaged repository.
- `--claim` takes the pre-walk bound of `--ref`, extended to the whole chain. The trusted distance from the real block the walk reaches, plus every additional unsealed claim the walk passed through, must not exceed the usual bound. Otherwise the command refuses and names both numbers, unless `--allow-full-replay` is given.

### Options of `extract`

| option | meaning | default |
|---|---|---|
| `<dir>` | The new directory to write. With `--plan-only` it is required and not checked. | required |
| `--ref <ref\|block-id>` | The point to write. | the tip of the current branch |
| `--claim <claim-id>` | A pending recognition claim to write instead of a ref or a block id. Not with `--ref`. | none |
| `--allow-full-replay` | Read a point whose nearest admitted snapshot is too far back, or absent. | refuse it |
| `--plan-only` | Report the size and write nothing. | write |
| `--max-bytes N` | Refuse a point whose files hold more than N bytes in all. | no bound |
| `--max-files N` | Refuse a point of more than N files. | no bound |
| `--format json` | Print `extract-report-v1`, and a `refusal-v1` document for a refusal. | text |

### What `extract` refuses

Exit `1`, unless the row says `2`. Under `--format json` each exit-1 refusal prints one `refusal-v1` document, with the id of the third column ([the document](../json.md#refusal-v1)). The refusals of the point and of the repository (an absent ref, a block the repository does not hold, an id of another kind, no repository, a format, damage, a failed read) are in [Refusals of every command that reads a point](../commands.md#refusals-of-every-command-that-reads-a-point). The rows below belong to `extract`.

| cause | the line starts | JSON `refusal` | way out |
|---|---|---|---|
| `<dir>` exists | `precondition not met: refusing to extract into an existing path:` | `destination-exists` | Name a directory that does not exist. |
| `<dir>` is inside the repository | `precondition not met: refusing to extract into <dir>, inside this repository's own root` | `destination-inside-repository` | Choose a destination outside the repository. |
| A temporary sibling of an earlier run is there | `precondition not met: a temporary sibling from a previous run already exists at` | `temporary-sibling-exists` | Remove it yourself, once you have confirmed that no other run is in progress. |
| The current branch has no published history | `precondition not met: <ref> has no published history yet -- nothing to extract` | `point-not-found` | Seal first. |
| The point has more files than `--max-files` | `precondition not met: this point has <n> files, over --max-files <N>` | `over-max-files` | Raise the bound. |
| The point holds more bytes than `--max-bytes` | `precondition not met: this point holds <n> bytes of content, over --max-bytes <N>` | `over-max-bytes` | Raise the bound. |
| No admitted snapshot within 63 blocks of the point | `precondition not met: no admitted snapshot within 63 blocks of this point; its own history reaches back <n> blocks without one` | `no-checkpoint-in-reach`, with a `reason` | `--allow-full-replay`, or the way of the `reason` (next table). |
| Two paths of the point are one name on a case-insensitive file system | checked before the first byte is written | `case-collision` | `extract` cannot write both. `cat --path <p> --output <file>` writes one path at a time. |
| `--claim` names no claim, or an object that is not a claim | `precondition not met: recognition claim <id> does not exist`, `<id> is not a recognition claim` | `claim-not-found`, `not-a-claim` | Give an id `sync accept` printed, or `sync pending --format json` lists. |
| A link of the chain names more than one parent | `precondition not met: recognition claim <id> declares <n> parents; a merge claim's own mainline parent cannot be named from the claim object alone` | `claim-has-several-parents` | None: `extract` does not guess a mainline. `sync pending --format json` lists such a claim in full. |
| A link's declared parent is neither reachable from a branch or received history here, nor recognized by another held claim | `precondition not met: recognition claim <id> declares parent <id>, which is not in this repository yet` | `claim-parent-not-sealed` | Seal or receive the parent, then run it again. The repository is not damaged. |
| A link's MAINTAINER signature fails against an adopted key, or the claim carries none | `precondition not met: recognition claim <id> does not carry a usable MAINTAINER signature` | `claim-signature-invalid` | The claim in `details` is not extracted. |
| A link's patches do not apply onto the state the chain has built | `integrity error: recognition claim <id> refused: its own patches do not apply cleanly` | `claim-does-not-fold` | The claim is unsound, not this repository. |
| Two or more held claims recognize the block the walk needs, with none or more than one signed by an adopted key | `precondition not met: block <id> is recognized by more than one held recognition claim, with no single trusted candidate to choose` | `claim-chain-shared-block` | `details` names the candidates. The command takes one only when exactly one is signed by an adopted key. |
| The walk would revisit a block | `precondition not met: this claim chain loops back on itself` | `claim-chain-cycle` | None: the claims name each other. |
| A patch in the point, or in a chain link, names a path this version of `prikk` refuses (today: a decode-table character) | the message names the path and says it is outside what this version of `prikk` accepts | `outside-version-rule` (a link of a claim chain with such a path is this, not `claim-does-not-fold`) | Read it with a newer `prikk`: [a path this version does not accept is not damage](../commands.md#a-path-this-version-does-not-accept). A claim can be sound and still carry a patch a newer `prikk` wrote. |
| An empty, absolute, too-long or otherwise ill-formed path in the history | `integrity error: …` | `damaged-repository` | Run `prikk verify`. This path is invalid by the path rule itself, not by this version's. |
| A failure while writing the target (a failed sync or rename of it, say) | `failed to create the temporary sibling directory <dir>.prikk-extract-tmp: <reason>`; a failed sync or rename of the target has its own line | `io-failure` | Fix what the reason says (a missing parent directory, a permission) and run it again. |
| Both `--ref` and `--claim`, no `<dir>`, two directories, `--claim` that is not an object id, a `--max-bytes` or `--max-files` that is not a number | `extract accepts --ref or --claim, not both`, `extract requires an output directory`, `extract accepts at most one output directory`, `--claim "<value>" is not a valid object id` | exit `2`, no document | Correct the command line. |

`no-checkpoint-in-reach` carries a `reason`: the first cause the search for an admitted snapshot met, not necessarily the only one. Fix it and run again; the next refusal names the next cause, if there is one. A received point under a key this repository has not adopted first says `not-recorded`, and after `prikk verify` says `signer-not-adopted`.

| `reason` | meaning | way out |
|---|---|---|
| `not-recorded` | A checkpoint is in reach and `verify` or `seal` never recorded it. | Run `prikk verify` once, or use `--allow-full-replay`. |
| `signer-not-adopted` | A recorded checkpoint in reach was signed by a key this repository has not adopted. | Adopt the key (`prikk trust maintainer add`), or use `--allow-full-replay`. |
| `no-checkpoint` | There is none at all. | `--allow-full-replay`. |

Every other id carries `reason: null`.

### Output of `extract`

```text
extract repository: /path/to/repo/.prikk
ref: heads/main
target block: 6937e5b0…
claim parent block: <none>
output directory: ../ex1
provisional: no -- every file was reached from a checkpoint this repository has itself replay-verified and whose signer it has adopted
files written: 6
total content bytes: 240206
largest file: 240128 bytes
```

The second line is `block: <id>` for a block id and `claim: <id>` for a claim. `--plan-only` prints `plan only: nothing was written` in place of `output directory`, and `files: N` in place of `files written`. `provisional: yes` says no admitted snapshot was in reach and every file was replayed from the start of history: the files match that history, and `prikk verify` checks it and records checkpoints, so a later read near this point replays less.

For a claim the text names the chain, one line per link, root to foot, and says so when a signature names a key this repository has not adopted (`…` stands for lines of the sample above):

```text
claim: ba1f2680…
…
claim parent block: 98091f3e…
chain: 2 link(s), root to foot
  link 1: claim 923f8e7e… (unverifiable)
  link 2: claim ba1f2680… (unverifiable)
unverified: at least one link's MAINTAINER signature names a key this repository has not adopted
…
```

An indented `also recognized by, not used:` line follows a link that has `other_candidates`.

`--format json` is `extract-report-v1` ([fields](../json.md#extract-report-v1)); with `--plan-only` it is the same document with `written: false`. What the page adds to the field rows:

- `point` is the ref name, or the block or claim id, as given.
- `claim_parent_block_id` is the named claim's own declared parent, the block its patches would be sealed onto. It is not `target_block_id`, the block the claim recognizes. It is always present, and `null` unless `point_kind` is `claim`.
- `largest_file_bytes` is always present and is the number of the text line `largest file`. `extract_repository` is the repository's `.prikk`.

`chain` is `[]` for a ref or a block id, which name no claim. For a claim it holds every link the walk used, oldest first, the named claim last. Each entry has `claim_id`, `target_block_id`, `parent_block_ids` and `signature`, the field names of `sync pending`'s `claims[]` entries, and `other_candidates`. An `"invalid"` link never appears: it refuses the whole command first.

`other_candidates` is not empty only on the one link chosen because it was the single adopted-key candidate among two or more held claims that recognize the same block. Each of its entries is `{"claim_id", "signature"}`, a candidate that was named and not used. `chain_signature` is the weakest `outcome` over the links, `sound` only if every link is and otherwise `unverifiable`, and `null` when `chain` is empty, so a tool need not scan the array.

## `checkout`

```sh
prikk checkout --plan-only [path] [--ref <ref|block-id>]
prikk checkout --snapshot-plan [path] [--ref <ref|block-id>]
prikk checkout --snapshot-materialize [path] [--ref REF]
prikk checkout --patch-plan [path] [--ref <ref|block-id>]
prikk checkout --patch-plan --format json --content-path <path> [--ref <ref|block-id>]
prikk checkout --patch-materialize [path] [--ref REF]
prikk checkout --patch-delete-plan [path] [--ref <ref|block-id>]
prikk checkout --patch-materialize-delete [path] [--ref REF]
```

`checkout` plans the files of a ref or a block, and writes them into the worktree. Each mode that writes has a mode that only plans.

### What `checkout` does

`checkout` takes exactly one mode flag. Four modes only read: `--plan-only`, `--snapshot-plan`, `--patch-plan` and `--patch-delete-plan`. Three write the worktree: `--snapshot-materialize`, `--patch-materialize` and `--patch-materialize-delete`. Three matters follow the options: [planning](#planning-with-checkout), [snapshots](#snapshots-in-checkout) and [materializing](#materializing-with-checkout).

**What a reading mode reads.** `--ref` is a ref name or a bare block id, as `log` prints it; the rules for a point are at [Refs and points](../commands.md#refs-and-points). Any block the repository holds resolves, an older block of a branch included, so two blocks of one ref can be read side by side:

```sh
prikk checkout --patch-plan --format json --content-path a.txt --ref <block-id>
```

A tag ref resolves through its tag object to the block that object names: `--ref tags/v1` reads the tagged block, not the branch tip. A block id replays exactly as a ref naming the same block does, from the same checkpoint.

**What a writing mode writes.** A writing mode takes a branch, not a block id: the next `commit` authors against a branch, and a block id names none. **Never give it a tag:** it refuses before it writes anything, naming `prikk extract --ref tags/<name> <new directory>`, which writes the files of a tag beside the repository. It takes the active lock first. Without `--ref` it reads the current branch after it has the lock, so it writes the branch that is current when it writes. It checks every file before it writes the first one ([what `checkout` refuses](#what-checkout-refuses)). For the lock, and for a run that stopped part-way, see [the worktree's record](record.md#the-worktrees-record).

### Options of `checkout`

| option | meaning | default |
|---|---|---|
| `--plan-only` | Read only. Report the target block of the ref and what a checkout of it would need. | one mode flag is required |
| `--snapshot-plan` | Read only. Validate the snapshot of the target block and list its files. | one mode flag is required |
| `--snapshot-materialize` | Write the worktree from the snapshot of the target block. The worktree can be provisional ([snapshots](#a-snapshot-worktree-is-provisional-until-prikk-verify)). | one mode flag is required |
| `--patch-plan` | Read only. Replay the history to the target block and list the files that result. | one mode flag is required |
| `--format json` | With `--patch-plan`: print `patch-plan-content-v1` instead of text. Without `--content-path` it reports metadata only. | text |
| `--content-path <path>` | With `--patch-plan --format json`: a repository-relative path whose content is reported. Repeatable. | none |
| `--patch-materialize` | Write the replay result into the worktree. It never deletes a file. | one mode flag is required |
| `--patch-delete-plan` | Read only. List what `--patch-materialize-delete` would delete. | one mode flag is required |
| `--patch-materialize-delete` | Write the replay result, and delete the files that history deleted. | one mode flag is required |
| `--ref <ref\|block-id>`, `--ref REF` | What to read or write. A reading mode takes a ref name or a block id; a writing mode takes a branch. | the current branch |
| `path` | The directory that holds `.prikk`. | the current directory |

### Planning with `checkout`

A plan changes nothing. `--plan-only` resolves the ref to its block and reports what a checkout of it would need: `materialization:` is `unpublished-ref` (nothing is sealed yet), `no-worktree-changes` (the block has no patch and no snapshot), `requires-snapshot-materialization` (the block carries a snapshot) or `requires-patch-engine`. On a branch that has queued commits and nothing sealed, `--plan-only` prints `ref-state: <not published>`; the other modes refuse it.

`--snapshot-plan` is under [snapshots](#snapshot-checkout-planning). `--patch-delete-plan` is under [materializing](#deletion-the-plan).

#### Supported patch replay planning

`--patch-plan` proves that the sealed history replays into an in-memory manifest of files. It writes nothing. It walks the block chain from oldest to newest, loads any snapshot attached to a block, and applies the operations of each patch in block patch order. Past a `Merge` block it follows the mainline parent: the merge block carries the patches it adopted, so a merged history replays.

These operations replay (the last line of the plan prints them):

- `CreateFile`
- `DeleteNode`
- `EditText`, for deterministic content-anchored spans of any length
- `ReplaceBinary`
- `ChangePerm`
- `RenamePath`, which `commit` authors from a `prikk mv` declaration; the consecutive renames of one patch replay as one batch

These fail the plan:

- A symlink operation. `commit` refuses a symlink outright, so ordinary history holds none; the same history fails `--patch-materialize` and `--patch-materialize-delete` too.
- A chain the walk cannot follow: a block that is not a `Merge` and has several parents, or a `Merge` with no valid mainline parent.

### Snapshots in `checkout`

A block carries a snapshot of its files only if it is a checkpoint. A ref's first block and every 64th block after it are checkpoints.

#### Snapshot checkout planning

`--snapshot-plan` validates the target block, its snapshot blob and the snapshot's manifest paths, and lists the files. It writes nothing. For a block that is not a checkpoint the plan refuses, naming `checkout --patch-plan`, which replays without a snapshot. The path rules are those of [Paths](../path-safety.md#snapshot-manifest-paths): a path that breaks them, a duplicate path and a case-insensitive collision are rejected.

#### Snapshot materialization

`--snapshot-materialize` writes the worktree from a block's snapshot. It writes only validated regular files, each with the mode the snapshot records. It applies no patch algebra and removes no extra file.

Before it writes anything it checks every file, as [a refused checkout writes nothing](#a-refused-checkout-writes-nothing) says: any conflict refuses the whole checkout with every such path named. So a snapshot checkout cannot write outside the worktree. The report says whether the worktree is provisional; the next section is what that means.

#### A snapshot worktree is provisional until `prikk verify`

A snapshot proves only that its files match the state root its block signs. It does not prove that replaying the history before that block produces the same files. Only replay proves that, and only `prikk verify` replays the whole repository. So a worktree written from a snapshot is **provisional**.

- **The marker.** Before its first write, `checkout --snapshot-materialize` records the ref and the snapshot's block in `.prikk/worktree.provisional`. A crash after that point leaves the marker set.
- **The derivation gate.** While the marker is set, every command that would turn the worktree, or the repository's current state, into history refuses as a precondition and names the route. These are `commit`, `mv`, `seal`, `merge`, `sync accept`, `sync seal`, `rollback-draft --append-inverse` and `branch switch`. Reading commands, `checkout --patch-*`, `tag create`, `branch create` and `close`, `trust` and `bundle` stay available.
- **Clearing it.** Run `prikk verify`. The marker clears when verify finds nothing about objects, the WAL, refs or block state. A publication-trust finding alone does not keep it: who signed a block says nothing about whether replay reproduces the snapshot. A materialization that runs while `verify` is running keeps its marker, and verify says so.
- **When no marker is written.** If this repository has already confirmed the block's state by replay and an adopted maintainer signed the block, the snapshot's files are exactly what replay gives. Then `--snapshot-materialize` writes no marker and prints `provisional: no`. Otherwise it prints `provisional: yes` and the marker applies.
- **What confirms a block.** `seal`, `merge` or `sync seal` sealed it, or replayed it as part of its parent history; or `prikk verify` replay-verified it. Receiving a block (`bundle import`, `sync accept`) never confirms it.
- **What adopted means.** A signature by a key in `prikk trust maintainer list` that verifies. A block signed by a key this repository has not adopted is provisional however the record came to list it. If a *recorded* block's manifest fails validation, or its signature does not verify against an adopted key, the command also says so on stderr, naming the block.
- **The record.** Confirmed block ids live in `.prikk/cache/replay-verified-blocks.v1`. It is a cache, never authoritative, and never enough by itself: a damaged, truncated or other-version file reads as empty, deleting it is always safe, and a line written into it by hand makes no snapshot trusted, because a block must also carry a verifying signature by an adopted key. Without it, every snapshot materialization is provisional and every worktree write replays from genesis, until `seal` or `verify` records the blocks again.
- **What `verify` records.** `verify` adds every block its own replay confirmed, whatever else that run found: a run that exits `1` on a publication-trust failure still records what it replayed. So adopting the maintainer key afterward is enough on its own. The adopted-key check is made fresh every time, and no second `verify` run is needed.
- **Moving and restoring.** The record is keyed to the repository's own relative layout, not to an absolute path, so moving the repository's directory leaves it intact. A freshly received or freshly restored repository has never had `seal` or `verify` run against it locally, so the file starts empty. Neither operation clears it.
- **Where it shows.** `prikk status` prints `provisional worktree: materialized from the snapshot of <block> on <ref>; not replay-verified — run prikk verify`. `status --format json` carries `provisional_worktree`. `prikk doctor` lists `PRIKK-DOCTOR-PROVISIONAL-WORKTREE`.

#### Reports that start at a snapshot

`checkout --patch-plan` (text, and `--format json` with `--content-path`), `checkout --patch-delete-plan` and `bundle preview` only read, so they may start at the nearest valid snapshot on the ref's history instead of genesis. Their output is byte-identical either way: the file manifest comes from the snapshot, and everything about history (patch and operation counts, `coverage`, the files history deleted) is still computed over the whole chain. A snapshot that fails validation is never used. The report replays from genesis, prints the same output, exits `0`, and adds one line on stderr naming the block and `prikk verify`.

The writing modes `--patch-materialize`, `--patch-materialize-delete` and `branch switch` start at a snapshot only when its block is in the record above, carries a verifying signature by an adopted maintainer key, is at most 63 blocks back from the tip, and the snapshot passes validation. Otherwise they replay the whole history. A received block's snapshot is never a starting point for a worktree write. The written files are identical either way. The rule for every command that starts at a snapshot is at [Checkpoints and snapshots](../data-model.md#checkpoints-and-snapshots). `rollback-preview` always replays the whole history.

### Materializing with `checkout`

`--patch-materialize` writes the replay result of `--patch-plan` into the worktree, through a conservative materializer that sets modes. A `ChangePerm` writes the mode bit, not only the content. A `RenamePath` writes the node's content at its new path, and a rename in one patch that swaps two files is applied as one step. `--patch-materialize-delete` does the same, and also deletes files ([the deletion plan](#deletion-the-plan)).

`prikk branch switch` ([`branch`](branches.md#branch)) moves the worktree to another branch and removes the files that branch does not have. `--patch-materialize` does not. For the write-safety boundary and its race caveats, see [Paths](../path-safety.md#materialization-safety).

#### Supported patch materialization

What each file meets:

- A file with identical bytes and mode is left unchanged.
- A file with different bytes is refused.
- A file with identical bytes and a different mode has its executable bit corrected in place, where the old mode is one the worktree's record or the current branch holds for that path. Any other difference in the executable bit is your change and is refused.
- **A writer never widens what you narrowed.** A file whose executable bit is already right is not touched. A file that is corrected keeps its other permission bits: `0600` becomes `0700` and `0640` becomes `0750`, because the bit is added only where the class can read the file.
- Symlinked parents, symlink targets, non-file targets and `.prikk/` paths are refused.

What each mode removes:

- `--patch-materialize` never deletes.
- `--patch-materialize-delete` deletes only files that a replayed `DeleteNode` removed, and only under the checks of [the deletion plan](#deletion-the-plan). Untracked files are never deleted.
- Neither mode removes a renamed file's old path.
- Neither mode leaves a file of the worktree's recorded tree that the ref does not have, a renamed file's old path included. It [refuses before its first write](#a-checkout-leaves-no-file-of-another-tree-behind), naming the files and a way on.

#### Deletion: the plan

`--patch-delete-plan` is the plan for `--patch-materialize-delete`; it writes nothing. Prikk deletes only files that the replayed chain removed with a `DeleteNode`. Before removing a file it checks that the file's bytes still match the old blob the operation names, and that its executable bit is the one that precondition names. The plan lists a file that fails either check as `refused:`, counts it under `deletion conflicts`, and exits `1`. Here `a.txt` has other bytes than the deleted file had, and `run.sh` is not executable where the deleted file was:

```text
patch deletion plan repository: …
ref: heads/main
planned deletions: 3
deletable files: 1
already absent files: 0
deletion conflicts: 2
  delete: b.txt
  refused: a.txt — current file bytes do not match delete precondition blob e1ec5924180fe79538a54d3977c69cf469da96958bef952afa99b0ff7d0bbfbf
  refused: run.sh — current file mode does not match delete precondition mode 100755
note: only explicit patch-deleted files are eligible; extra files are never deleted
error: patch deletion plan has unsafe candidates
```

- Untracked files are never deleted, and a file no `DeleteNode` removed stays.
- A modified file, a symlink target and a non-file target are refused.
- The replay applies text edits, renames and mode changes as `--patch-materialize` does, but only a `DeleteNode` makes a file eligible: a renamed file's old path is never deleted.
- A history holding a symlink operation fails the plan.

For the shared boundary, see [Paths](../path-safety.md#deletion-safety).

### What `checkout` refuses

A refusal prints `error: ` and one line; the exit code is `1` unless the table says `2`. An absent ref, a block the repository does not hold, an id of another kind, no repository, a format and damage are in [Refusals of every command that reads a point](../commands.md#refusals-of-every-command-that-reads-a-point); on the current branch, which has never been sealed and has nothing queued, every mode but `--plan-only` says `ref <name> does not exist in this repository`. The rows below are `checkout`'s own. A writing mode refuses before its first write, except in the tag row and the last row.

| the line says | exit | way out |
|---|---|---|
| `checkout requires one mode flag: …`, `checkout accepts only one mode flag`, `checkout accepts at most one path`, `unknown checkout argument: <arg>` | `2` | Give one mode flag, one path, and options this page lists. |
| `checkout --format and --content-path are only meaningful with --patch-plan`, `checkout --content-path requires --format json`, `checkout --format does not support "<value>"`, `checkout --content-path "<path>" is not a valid repository-relative path (…)` | `2` | Use `--format json` and `--content-path` together, with `--patch-plan`. |
| `checkout --ref must not be empty` | `2` | Give a ref name or a block id as `log` prints it. |
| `<name> is a received ref, and this command does not accept received refs` | `1` | See [A received ref](../commands.md#a-received-ref). |
| `checkout --<mode> writes the worktree, which needs a branch: the next commit authors against one, and a block id names no branch` | `1` | A writing mode was given a block id. Give a branch. |
| `invalid name: ref namespace is reserved: tags/<name>` | `1` | A writing mode was given a tag. It can write a file of the tag that was missing, and it leaves the worktree marked as interrupted, so that `commit` refuses until the mark is cleared: see [Troubleshooting](../../guide/troubleshooting.md#error-precondition-not-met-worktree-materialization-was-interrupted-so-the-worktree-is-not-verified-against-its-baseline-and-nothing-can-be-committed-run-command-to-finish-it-). Give a branch, and for a tag use `prikk extract --ref tags/<name> <new directory>`. |
| `<ref> has no sealed block yet (<n> commit queued) — prikk seal publishes it` | `1` | Every mode but `--plan-only`. Run `prikk seal`. |
| `checkout target for <ref> is not a checkpoint, so it carries no snapshot (…)` | `1` | `--snapshot-plan` and `--snapshot-materialize`. Use `prikk checkout --patch-plan --ref <ref>`, which replays without one. |
| `refusing to materialize: …` | `1` | A writing mode would leave or overwrite something. The two sections below say which, and the way out. |
| `refusing checkout deletion because <n> candidate(s) are unsafe: <path> (<why>); nothing was written` | `1` | `--patch-materialize-delete`. Restore or move the files listed, or `chmod` to the mode named, then run it again. |
| `patch deletion plan has unsafe candidates` | `1` | `--patch-delete-plan`, after it printed its plan. Same way out. |
| `<path> changed during the checkout, so the worktree is partly written`, `a checkout of <ref> stopped part-way; run … to finish it first` | `1` | Move the file aside, then run the command the line names. See [the worktree's record](record.md#the-worktrees-record) and [troubleshooting](../../guide/troubleshooting.md). |

A snapshot that is missing or does not match its block's state root is an `integrity error:`. Run `prikk verify`.

#### A checkout leaves no file of another tree behind

Prikk records the tree the worktree was last written with. A writing checkout that would leave on disk a file of that tree which its ref does not have **refuses before its first write**, naming the files: the next `commit` would otherwise record them as yours.

```text
error: precondition not met: refusing to materialize: heads/dev does not have 1 file(s) this worktree was last written with, and this checkout would leave them for a later `commit` to record: notes.txt; run `prikk branch switch heads/dev`, which removes them, or run `prikk checkout --patch-materialize-delete --ref heads/dev`, which removes them, or move them aside and run the checkout again (nothing was written)
```

- `prikk branch switch <ref>` is named for an open local branch: it moves to the branch and removes those files.
- `--patch-materialize-delete` is named where it removes every one of them (history deleted each, and each still has the bytes it deleted).
- Moving the files aside always works.

Where only the **commits queued for that ref** hold the files (the checkout writes the sealed tip), the line is `refusing to materialize: the commits queued for <ref> hold <n> file(s) its sealed tip does not, and this checkout writes the sealed tip: …`. It names `prikk seal --allow-no-audit --ref <ref>` and the same checkout again.

These are not refused: a checkout into an empty worktree, over a worktree already at its ref, or one that restores files you deleted.

Where the worktree has no record, the current branch is what is being left, as `branch switch` reads it: the files asked about are its tip's, with its queued commits, and the line says `this worktree has no record`. `prikk doctor` reports a missing record, where the worktree is clean against its branch, as `PRIKK-DOCTOR-WORKTREE-RECORD-IGNORED` ([Integrity](../integrity-recovery.md#doctor-issue-catalog)). Where the current-branch pointer does not resolve either, there is nothing to compare and the checkout is not held to this. A record that says nothing was written here, over a branch with history (as an older `init` could leave it: see [what older releases left](../release-compatibility.md#what-older-releases-left)), reads the same way for a checkout of another ref.

#### A refused checkout writes nothing

`--patch-materialize`, `--patch-materialize-delete` and `--snapshot-materialize` check every file they would write before writing any. A conflict refuses the whole checkout, every conflicting path is named, no marker is set, and `commit` keeps working.

| the line says, after the path | when |
|---|---|
| `an existing file with different content` | The file is there with other bytes. |
| `an existing file with a different mode` | The bytes are right, and the executable bit is one neither the worktree's record nor the current branch holds. |
| `not a regular file` | A directory or another non-file is at the path. |
| `a symlink` | A symlink is at the path. |
| `a parent directory is a symlink` | A parent of the path is a symlink. |
| `a parent path is not a directory` | A parent of the path is another kind of file. |

```text
error: precondition not met: refusing to materialize: 2 path(s) in the way: dev-only.txt (an existing file with different content), shared.txt (an existing file with different content); move them aside, or commit them on their own branch, and run the checkout again (nothing was written)
```

`--patch-materialize-delete` likewise refuses, naming each file, when a file it would delete has changed, in content or in its executable bit. Two paths of the target that are one name on a case-insensitive file system refuse before any write too: see [Paths](../path-safety.md#core-caveats).

### Output of `checkout`

The text output is one report per mode. A `…` on a line of its own stands for lines an earlier sample on this page shows. Each report starts with a line that names the mode and the repository (`repository: …`) and ends with a `note:` line. `ref:` reads `block: <id>` where `--ref` was a block id, and `--plan-only` then prints `ref-state: <none>`. A report exits `0`, except a deletion plan that lists a `refused:` file, which exits `1`.

`--plan-only` and `--patch-plan` print:

```text
checkout plan repository: …
ref: heads/main
ref-state: 3dc6f637d234c991612daf146edee2d0126593b4cf6f4fa22be2c6913e93a8bb
target block: d7eb9838c4975fab8f1bdd6795bd7c05b9b0c40cfa0cd16c31603836084eda17
block kind: Normal
parents: 1
patches: 1
snapshot blob: <none>
materialization: requires-patch-engine
note: use `prikk checkout --patch-plan` for supported replay planning
```

```text
patch replay plan repository: …
…
blocks replayed: 2
patches replayed: 2
operations applied: 4
result files: 3
result content bytes: 22
  file: a.txt
  file: b.txt
  file: run.sh
note: this replays CreateFile/DeleteNode/EditText/ReplaceBinary/ChangePerm/RenamePath
```

`--snapshot-plan` prints `snapshot checkout plan repository: …`, then the report of `--plan-only`, then `snapshot blob:`, `snapshot files:`, `snapshot content bytes:`, a `  file:` line for each file and a `note:`. `--patch-delete-plan` prints the report in [the deletion plan](#deletion-the-plan).

`--patch-materialize` and `--patch-materialize-delete` print:

```text
patch materialization repository: …
ref: heads/dev
blocks replayed: 2
patches replayed: 2
operations applied: 6
planned files: 3
written files: 3
unchanged files: 0
deleted files: 0
already absent deleted files: 0
deletion conflicts: 0
result content bytes: 6
  file: f.txt
  file: g.txt
  file: h.txt
note: this materializes the supported patch replay result; opt-in deletion removes only explicit patch-deleted files whose current bytes still match the old blob
```

`--snapshot-materialize` prints:

```text
snapshot materialization repository: …
ref: heads/main
provisional: yes -- this snapshot's block is not replay-verified in this repository; run `prikk verify` before committing
planned files: 2
written files: 1
unchanged files: 1
snapshot content bytes: 4
  file: a.txt
  file: b.txt
note: this path writes only snapshot-backed files and never applies patches
```

The `provisional:` line reads `provisional: no -- this snapshot's block is replay-verified in this repository` where no marker is written.

`--patch-plan --format json --content-path` writes one `patch-plan-content-v1` document. Its fields are at [JSON](../json.md#patch-plan-content-v1). No other mode has a JSON form. Under `--patch-plan --format json` a refusal exits `1` and writes one `refusal-v1` document with `command` `checkout`: `point-not-found` for a ref or block that names nothing, `refused` for a branch that has queued commits and nothing sealed. `ref` in the content document holds the value as given, which may be a block id.

#### Content at a point

The replay of `--patch-plan` reconstructs every file's bytes, then discards them once the plan is proven. `--format json` reports those bytes for exactly the paths you name:

```sh
prikk checkout --patch-plan --format json --content-path <repo-relative path> [--ref <ref|block-id>]
```

- `--content-path` is repeatable. There is no whole-tree default: a bare `--format json` reports metadata only, an empty `content` and `not_found` and a populated `coverage`.
- A requested path that never resolved in the replay is listed in `not_found`, and the exit code is `0`.
- An unsupported operation anywhere in the walked chain fails the whole call. It is never folded into a partial answer. A symlink operation fails it exactly as it fails the read-only replay.
- `coverage` is not a completeness promise. It names the operation kinds this replay applied and that the walk was `single-parent`, the same subset [`--patch-plan` supports](#supported-patch-replay-planning). It does not claim that every operation kind in history is covered.
- Binary content is never emitted as bytes: a binary file reports its blob id and its size.

This lets another tool compare two replayed points with its own comparison; [`prikk diff`](read.md#diff) is prikk's own. For one block's or patch's own recorded content, which needs no replay for path-addressed operations, see [`show`](read.md#show).

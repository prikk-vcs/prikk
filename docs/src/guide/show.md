# Show

`prikk show` reports what one sealed block or one patch changed: each operation, its kind, the
path(s) it affects, and the content it changed (RFC 142).

```sh
prikk show <block-id|patch-id> [--format json]
```

A patch is self-describing — the content is already in it. `EditText` carries the exact bytes
replaced and their replacement; `CreateFile`/`DeleteNode` carry (or point to) the file's content;
`RenamePath`/`ChangePerm`/`CreateSymlink` carry everything they need inline. Nothing is replayed to
find *what* changed.

A `RenamePath` also reports the AUTHOR key id that signed the patch asserting it — the signer is
recoverable in the same answer as the rename itself, never a fact a caller has to look up
separately. This is structural, not a rendering choice: `show`'s own read type cannot represent a
rename without it, so a patch whose AUTHOR signature is missing fails the command rather than
rendering a rename with no signer.

Three operation kinds — `EditText`, `ChangePerm`, `ReplaceBinary` — are node-addressed rather than
path-addressed, so finding *where* they apply needs one replay of some lifecycle state — which state
depends on what the target is (below). `show` pays that cost once per invocation, not once per
operation, and there is no flag to skip it: a surface that named a 32-byte node id where a path
belongs would have failed at the one thing it exists to do. If the state a node-addressed operation
resolves against no longer has that node live — **one patch** that edits a node and then deletes it
— the edit's own path reports as unresolved rather than failing the command; every other operation
still renders.

**Which forms resolve a node-addressed path:**

| Target | Resolves against | Node-addressed paths resolve? |
|---|---|---|
| A patch in a sealed block | **that patch's own state**: the block's starting state (its parent's, or empty for the first block), folded with the block's own patches in canonical order **up to and including that patch** | Yes |
| A queued (committed, unsealed) patch id | the folded baseline — the sealed tip with the queue folded on top, **truncated at that patch** — exactly the state a `seal` right now would give it | Yes |
| A bare *sealed* patch id | nothing — a patch id alone carries no block context, and searching for a block that happens to contain it would make the answer depend on what else is sealed | No — reports `unresolved_node_id` |

A block's output is the union of its patches, in the block's own canonical order.

**Cost (0.60.0).** A block's starting state is derived from the nearest checkpoint this repository has verified
and an adopted maintainer signed, at most 63 blocks back — the same rule `seal` uses (see the [trust
model](../reference/trust-threat-model.md)) — instead of replaying the lineage from the first block, and each
container file of the object store is opened once per `show`, not once per object read. What `show` prints is
byte-identical either way.

**`recognized by` (0.60.0).** For a block, `show` prints one `recognized by <key id> (<outcome>)` line for each held recognition claim that recognizes it, after `patches: N`
(none when no claim does), and `--format json` has a top-level `recognized_by[]`, `{claim_id, signature: {outcome, key_id}}`, always written and `[]` when none does. [`prikk log`](history.md)
describes the claims, the outcomes and the cost; a patch id has none.

**What it still costs, to plan by.** `show <block>` still grows with the block's height, because the checks a
checkpoint cannot vouch for remain: every block and patch below the checkpoint is read once (the history fields — which
ids were ever deleted — are not in a checkpoint). Measured on a history of 2,000 one-line edits, release build:

| `show` of the block at height | 0.59.0 | 0.60.0 |
|---|---|---|
| 1 | 2 ms | 2 ms |
| 1,001 | 18 ms | 6 ms |
| 2,000 | 36 ms | 9 ms |

Plan by **about 4 µs per block of height, plus about 2 ms**, for one `show`. With no verified checkpoint — a repository whose record is empty,
a checkpoint signed by a key not adopted here, a received ref nothing has verified yet — `show` replays from the first
block, as before, and costs what it did in 0.59.0. **A tool that calls `show` once per block
to index a whole history pays the sum, which grows with the square of its length:** 2,000 blocks took 12 s in 0.60.0
(41 s in 0.59.0); ten times as many blocks is a hundred times the work. **A tool that indexes a history by path does not call `show` per block:
`prikk log --paths` gives every block's operations (kind and paths, no content) from one replay, and `prikk log --after <block-id> --paths` gives only the
blocks after the one the tool already holds.** Measured on the same 2,000-block history, release build, on tmpfs: `log --limit 2000 --paths` takes 52 to 74 ms
(against 12.5 s for 2,000 `show` runs, one per block, measured the same way), and `log --after <block> --paths` takes **15 to 19 ms for an increment of 1, 10 or
100 blocks** (three samples each; the cost is the one derivation of the named block's state, not the length of the increment). Keep `show` for one block, or for
the content of an operation, which `log --paths` does not carry. [`prikk log`](history.md) says what the flags read and refuse.

**Truncation matters, for a block's own patches too, not only a queue.** Every patch resolves
against the state *at that patch*, not its block's end: if a later patch in the same block renames a
path an earlier one edited, or deletes the node an earlier one edited, the earlier patch's own
`edit-text` still names the path (or node) it had at the time — never the later name, and never
`unresolved_node_id` just because a later patch in the same block went on to delete it. The block
form folds a block's own patches onto its parent's state, and the queued form folds the active
queue onto the sealed tip, through two different drivers — but both apply the same per-operation
fold to resolve a path, so the answer is identical before and after `seal` by construction: sealing
does not change what came before a given patch, only what comes after it.

`show` renders `EditText`'s own before/after span — it does not synthesize a unified diff. prikk's
edits are content-anchored spans, not line ranges, and a line-oriented rendering would assert a
structure the format does not have.

`ReplaceBinary` and any binary-kind blob report their object id and declared size, never content —
nobody has asked to see binary bytes in a terminal.

**A content reference is an id, not a guarantee.** `CreateFile`, `DeleteNode`'s file preimage, and
both sides of `ReplaceBinary` name a blob by content-addressed id — and once a text file has been
edited, its *pre-edit* identity is deliberately never written back to the object store (the content
is reconstructed by replay instead). The exception is a checkpoint — a ref's first sealed block, and every 64th block
after it along its history — which stores the content of every file live at that block, edited or
not, so content that was live at a checkpoint reports normally. If a referenced blob is simply **absent** from the object
store, that one piece of content reports as **unavailable** — a named state carrying the blob id,
distinct from real empty content — rather than failing the command. Every other operation in the
block still renders, and the command still exits `0`. This is not evidence of a damaged repository:
the overwhelmingly common cause is a deleted file whose most recent edit made its old identity
unbacked by design, and `show` cannot tell that specific case apart from any other blob that simply
never made it into the store; a `doctor`-level surface wanting to would need to check independently
whether the node's own history includes an edit since that blob was last live.

**Damage is different, and fails the command.** If the object store reports something more specific
than absence for a referenced blob — a content-hash mismatch, a stored type disagreement, a
malformed payload, or a `SNAPSHOT`-kind blob named where file content belongs — that is the object
store affirmatively reporting a problem, not an ordinary, by-design gap. `show` propagates it: the
command fails (exit `1`) with a message naming the integrity problem, rather than rendering the
affected content as unavailable and exiting `0`. Absence is ambiguous enough to degrade; a reported
error is not.

`show` never fails because there was nothing notable to report: exit `0` covers every case the
target resolves to, whether or not anything is unresolved or an absent content reference reports as
unavailable. A malformed or missing id is a usage error (exit `2`), a well-formed id naming no real
block or patch is a failure (exit `1`), and so is a referenced object the store reports as damaged
rather than merely absent — an unavailable *content reference* never softens any of those, which
stay what they were.

**A queued patch can be shown before it is sealed.** An id `prikk status --format json` lists under
the queue — committed, not yet sealed — is looked up in the active WAL when the object store does not
hold it, and renders exactly as it will once sealed — node-addressed paths resolved, from the folded
baseline truncated at that patch (the table above) — plus a `queued: yes` line in prose and
`"queued": true` on the patch in JSON (`false` for everything read from the object store, block or
sealed patch alike). An id found in neither place is a precondition (exit `1`) that names both places
and where each kind of id is listed; it is not reported as damage.

Three things are easy to conflate, and `show` only ever speaks to the first: `queued` here means
committed to *this* repository's own local active WAL — not yet sealed, and never anything received
from elsewhere; `sync pending` means a patch `sync accept` has already verified and stored from an
exchange artifact and that a recognition claim names, but that no block here seals yet; and
[`log`](history.md) means sealed, permanent history. All three are distinct states a patch passes
through, never the same thing twice. `show --format json` says which one a patch is, as `"state"`:
`"queued"`, `"pending"`, `"sealed"` (named by a block this repository holds, whether or not any ref
still reaches that block), or `"unclaimed"` (held, but sealed by no block and named by no claim, such
as the leftover of a crashed or interrupted import). A pending patch's node-addressed paths resolve through the
claims that name it, back to a block this repository holds; when they cannot, `"unresolved_node_id"`
carries a `"reason"`. See [Command Surface](../reference/commands.md).

**A rename names every signer.** A patch may carry several AUTHOR signatures (format 7 and later: another
signer's copy of the same patch merges in). A rename reports every one: prose lists them all on its
`asserted by` line, and JSON carries `author_key_ids`, every signer in canonical order (key id bytes).
`author_key_id` keeps its meaning — the first signer in that order — so a patch with one signer reports
exactly as before.

`--format json` carries the same content as the prose form, as `show-report-v1`. It settles the
format for `show` and nothing else.

Comparing two arbitrary points in history — not just one block or patch — means reconstructing both
and comparing them, a materially more expensive operation `show`'s own cost model does not cover.
That is a separate command: [`prikk diff`](diff.md) replays both points (or one point and the worktree)
and shows the difference as unified hunks. `show` still answers "what did *this* block or patch change",
from the patch's own record.

## Claim-to-Source Anchors

| Claim | Source anchors |
|---|---|
| Content comes from the patch payload directly; only node-addressed operations need a replay, once per invocation, against that patch's own state -- its block's starting state folded with the block's own patches up to that patch, or (for a queued patch) the folded baseline truncated at that patch. | [`show.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/show.rs), [`patch_replay.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/patch_replay.rs) |
| An unresolved node-addressed operation is reported, not fatal; every other operation still renders. A bare *sealed* patch id resolves nothing; a queued patch id resolves against its own truncated folded baseline. | [`show.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/show.rs) |
| `EditText` renders its own before/after span; `ReplaceBinary` and binary blobs report id and size only, never content. | [`show.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/show.rs), [`output/show.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/output/show.rs) |
| An absent blob reference degrades that one piece of content to a named "unavailable" state rather than failing the command; every other operation still renders and the command still exits `0`. A blob the object store reports as damaged (hash mismatch, type mismatch, malformed payload, or `SNAPSHOT`-kind) propagates instead — the command fails rather than rendering it unavailable. | [`show.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/show.rs), [`object_store.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/object_store.rs) |
| Exit `0` whichever way the target resolves; a malformed or missing id is a usage error, exit `2`; a well-formed but nonexistent target id, or a referenced object the store reports as damaged, is a failure, exit `1`. | [`main.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/main.rs), [`args.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/args.rs) |
| `RenamePath` cannot be rendered without its asserting AUTHOR key id -- the read type has no construction that omits it, and a patch with no AUTHOR signature fails the command. | [`show.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/show.rs), [`author_signing.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/author/author_signing.rs) |

## Provenance

This guide covers RFC 142's `show` command. Comparing two arbitrary points in history, or a point with the
worktree, is RFC 153's [`prikk diff`](diff.md), a separate command with a materially different cost.

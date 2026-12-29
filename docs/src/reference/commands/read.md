# Commands: Read history and files

## `log`

`prikk log` is a read-only view of a ref's sealed history, including which blocks are rollback blocks.

```sh
prikk log [path] [--limit N] [--ref REF] [--after BLOCK-ID] [--paths] [--format json]
```

The command follows the current `RefState` chain from newest to oldest and validates that each entry resolves to a persisted Block object.
`path` is the repository to read (the current directory by default), not a file: `log` does not filter by file path.

`--ref` takes any published ref, not only a branch. A tag ref resolves through its tag object to the
Block that object names — so `prikk log --ref tags/v1` reports the tagged Block, which need not be
the branch tip. `--ref` does not take a bare block id: a block can have more than one parent, so `log`
has no single next entry to follow, and it refuses (``<id> is a block id; `log` does not show history
ending at a block …``, exit `1`) instead of printing an empty history. A value that is neither a ref
name nor a block id is a usage error, exit `2` (`log --ref "…" is neither a ref name (heads/…, tags/… or
remotes/…) nor a block id (64 lowercase hex characters)`). `prikk show`, `tree` and `cat` read a block.

For each entry, the CLI reports:

- the target Block ID;
- RefState ID and update sequence;
- Block kind;
- parent and Patch counts;
- rollback block classification;
- rollback-marked Patch count;
- required attestation count;
- each Patch's id and commit message (**a message is text another person may have written, so a control character in it is shown as its code point, `\u{1b}`, and not sent to your terminal:** an escape sequence, a carriage return, a C1 control and the bidirectional controls are made visible; quotes, backslashes, other scripts and emoji are shown as they are, and a message of several lines keeps its lines. `status`, `uncommit --plan-only` and `doctor --restore-queue-target` show messages the same way; `--format json` is unchanged. **File content is shown the same way, and only on a terminal:** `show`, `diff` and `cat` make a control character in a file visible when standard output is a terminal; a pipe, a file and `cat --output` get the bytes as they are);
- **`recognized by <key id> (<outcome>)`, one line per held recognition claim that recognizes the block** (none when no claim does);
- previous RefState ID.

Nothing in that list is a time ([no record carries one](../data-model.md#blocks)). The entries are ordered by update sequence, not by date.

**`--format json`** (`log-report-v1`) carries the same facts per block, and these two:

- **`parent_block_ids`**: the Block's own parents, as stored (the same field `sync` claims and `extract`
  links call `parent_block_ids`), `[]` for a root block. They are stored **sorted by object id**, so the order
  means nothing: a merge has no "first parent" to read from it, and a consumer must not infer one
  (`mainline_parent_id`, not the order, names the mainline). `parent_count` is kept and equals the length.
- **`sealed_by`**: the MAINTAINER key ids the Block's seal records, in stored order. It is **as recorded, not
  as trusted**: it lists the keys whether or not this repository has adopted them, so it reads the same
  before and after `prikk trust maintainer remove` of a sealer. A block sealed by two keys (a superseding
  record, RFC 156) lists both. `bundle preview`'s `sealed_by` is the same list, built by the same function.
  Which of those signatures verify against this repository's adopted keys is a different question, answered
  by `prikk verify` and, for a delivery, by `bundle preview`'s `sealed_by_signatures`.
  **It lists the Block's own signatures.** `prikk verify --format json`'s `block_seals[].sealed_by` is the
  same list from the same function; `bundle preview`'s `sealed_by` lists the **delivered tip RefState's**
  signatures instead, and the two can differ (another signer's copy of a stored Block merges as a
  superseding record carrying the union, and the local RefState gains nothing).

**`recognized by`: who first sealed a block.** A block that came in through `sync` has a recognition claim in the repository's claim container, signed by the
maintainer who recognized it first. `log` and `show <block>` print one `recognized by <key id> (<outcome>)` line for each held claim that recognizes the block, and
`--format json` has `recognized_by[]` on each block (and on `show`'s document): `{claim_id, signature: {outcome, key_id}}`, the shape `extract`'s `chain[].other_candidates[]`
ships, **always present and empty when no claim recognizes the block**. `outcome` is `sound` (the key is adopted here and the signature verifies), `unverifiable` (the key
is not adopted here: not checked, not a failure) or `invalid` (the signature does not verify against an adopted key, or is absent); the set is open. **One claim on every
honest path; several when the container holds more than one claim for the same block** (the case `extract --claim` refuses by name), which is why the field is an array and
never a single value or `null`. It costs one Ed25519 verification for each claim of a listed block: **a 2,000-block
listing took 39 to 40 ms with no claim container and 99 to 100 ms with a sound claim for every block** (release build, tmpfs, three samples each); a
listing of 20 blocks over the same 2,000 claims took 8 to 9 ms.

**`--limit` and `truncated`.** `log` lists at most `--limit` blocks (20 by default). `--format json` says whether it stopped short: **`truncated` is
`true` exactly when the ref's history holds more blocks than were listed** (a history of exactly `--limit` blocks is `false`; `--limit 0` on any history with a
block is `true`). The text form prints no such line.

**`--paths`: the paths each block touched, from one replay.** `prikk log --paths` adds to each listed block the operations of its patches, as `kind` and
`paths` and **no content**, the same `kind` and `paths` `prikk show <block>` prints for them (a test holds the two equal on a history with every kind of
operation and a merge). In text, one `operation <patch id>: <kind>: <path>[ -> <path>]` line per operation below the block's other lines; in JSON, `blocks[].operations[]`,
`{patch_id, kind, paths}`. A tool that indexes a history by path asks once, for the whole of it, where it would otherwise ask `show` once per block.

- **What it costs.** One replay for the whole listing, not one per block: the first listed block's starting state is derived once, and each next block starts from
  the state the last one left. **Measured on a release build, on tmpfs, over 2,000 blocks of one-line edits: 52 to 74 ms over eleven runs of `log --limit 2000 --paths --format json` (the quiet ones 52 to 55 ms;
  the machine was busy with another build for the slower ones), against 37 ms for the same listing without `--paths`** (a `show` of one block of that history takes 2 to 9 ms, so a tool that asks per block pays that 2,000 times).
- **A block with no single starting state has no `operations`:** a block with more than one parent and no mainline has no state "before it" to resolve against, `show` refuses it
  too, and its `kind` says why. The key is absent for it, never `null`. Without `--paths`, no block has the key.
- **It reads a ref this repository published.** On a received ref (`remotes/…`) it refuses, and names what works there: `prikk show <block>`, per block.

**`--after <block-id>`: only what is new.** `prikk log --after <block-id>` lists the blocks **after** the named one, newest first, up to the ref's tip, and
does not list the named block. A tool that keeps an index and its head asks for the blocks after the head, puts them in front, and keeps the newest as its head. With
`--paths`, the walk starts from the named block's state (its nearest checkpoint), not from the root, so an increment costs what one derivation of that state costs
(14 to 19 ms for 1, 10 or 100 new blocks on the 2,000-block history above) and not the history's length. `truncated` is then about the range after the named block.
A test holds that an index built from the root and one built increment by increment are the same list.

- **A block this repository does not hold, or an object that is not a block** (a patch id, a RefState id; the message says which kind), is refused as `point-not-found`, as in every reader.
- **A block the ref's own listing does not contain** is refused as **`not-an-ancestor`**: a block of another branch, or one that is in the ref's history only as a
  parent of a merge (that is a different answer to "is it in the history", and the message says which). **The message names the way on: `prikk log --ref <ref> --paths`,
  without `--after`, builds the index from the root.** **On a tag ref** (`tags/…`), which names one block and has no range of entries, an ancestor of that block gets the sentence that says so (the id stays `not-an-ancestor`).
- **A received ref** (`remotes/…`) is refused, as it is for `--paths`; the message names `prikk log --ref <ref>`, which lists it from its tip.

A Block is classified as a rollback Block when it references at least one Patch envelope carrying the current development rollback marker and that Patch payload decodes under the supported replay subset.

`log` follows one ref's `RefState` chain. It does not walk the block DAG, filter by file path, or check rollback authorization.

## `show`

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

**Cost.** A block's starting state is derived from the nearest checkpoint this repository has verified
and an adopted maintainer signed, at most 63 blocks back — the same rule `seal` uses (see the [trust
model](../trust-threat-model.md)) — and each container file of the object store is opened once per `show`,
not once per object read.

**`recognized by`.** For a block, `show` prints one `recognized by <key id> (<outcome>)` line for each held recognition claim that recognizes it, after `patches: N`
(none when no claim does), and `--format json` has a top-level `recognized_by[]`, `{claim_id, signature: {outcome, key_id}}`, always written and `[]` when none does. [`prikk log`](read.md#log)
describes the claims, the outcomes and the cost; a patch id has none.

**What it still costs, to plan by.** `show <block>` still grows with the block's height, because the checks a
checkpoint cannot vouch for remain: every block and patch below the checkpoint is read once (the history fields — which
ids were ever deleted — are not in a checkpoint). Measured on a history of 2,000 one-line edits, release build (0.60.0):

| `show` of the block at height | Time |
|---|---|
| 1 | 2 ms |
| 1,001 | 6 ms |
| 2,000 | 9 ms |

Plan by **about 4 µs per block of height, plus about 2 ms**, for one `show`. With no verified checkpoint — a repository whose record is empty,
a checkpoint signed by a key not adopted here, a received ref nothing has verified yet — `show` replays from the first
block, and its cost grows with the height of the history. **A tool that calls `show` once per block
to index a whole history pays the sum, which grows with the square of its length:** 2,000 blocks took 12 s; ten times as
many blocks is a hundred times the work. **A tool that indexes a history by path does not call `show` per block:
`prikk log --paths` gives every block's operations (kind and paths, no content) from one replay, and `prikk log --after <block-id> --paths` gives only the
blocks after the one the tool already holds.** Measured on the same 2,000-block history, release build, on tmpfs: `log --limit 2000 --paths` takes 52 to 74 ms
(against 12.5 s for 2,000 `show` runs, one per block, measured the same way), and `log --after <block> --paths` takes **15 to 19 ms for an increment of 1, 10 or
100 blocks** (three samples each; the cost is the one derivation of the named block's state, not the length of the increment). Keep `show` for one block, or for
the content of an operation, which `log --paths` does not carry. [`prikk log`](read.md#log) says what the flags read and refuse.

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
[`log`](read.md#log) means sealed, permanent history. All three are distinct states a patch passes
through, never the same thing twice. `show --format json` says which one a patch is, as `"state"`:
`"queued"`, `"pending"`, `"sealed"` (named by a block this repository holds, whether or not any ref
still reaches that block), or `"unclaimed"` (held, but sealed by no block and named by no claim, such
as the leftover of a crashed or interrupted import). A pending patch's node-addressed paths resolve through the
claims that name it, back to a block this repository holds; when they cannot, `"unresolved_node_id"`
carries a `"reason"`. See [Command Surface](../commands.md).

**A rename names every signer.** A patch may carry several AUTHOR signatures (format 7 and later: another
signer's copy of the same patch merges in). A rename reports every one: prose lists them all on its
`asserted by` line, and JSON carries `author_key_ids`, every signer in canonical order (key id bytes).
`author_key_id` is the first signer in that order, so for a patch with one signer the two fields name the
same key.

`--format json` carries the same content as the prose form, as `show-report-v1`. It settles the
format for `show` and nothing else.

Comparing two arbitrary points in history — not just one block or patch — means reconstructing both
and comparing them, a materially more expensive operation `show`'s own cost model does not cover.
That is a separate command: [`prikk diff`](read.md#diff) replays both points (or one point and the worktree)
and shows the difference as unified hunks. `show` still answers "what did *this* block or patch change",
from the patch's own record.

### Claim-to-Source Anchors

| Claim | Source anchors |
|---|---|
| Content comes from the patch payload directly; only node-addressed operations need a replay, once per invocation, against that patch's own state -- its block's starting state folded with the block's own patches up to that patch, or (for a queued patch) the folded baseline truncated at that patch. | [`show.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/show.rs), [`patch_replay.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/patch_replay.rs) |
| An unresolved node-addressed operation is reported, not fatal; every other operation still renders. A bare *sealed* patch id resolves nothing; a queued patch id resolves against its own truncated folded baseline. | [`show.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/show.rs) |
| `EditText` renders its own before/after span; `ReplaceBinary` and binary blobs report id and size only, never content. | [`show.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/show.rs), [`output/show.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/output/show.rs) |
| An absent blob reference degrades that one piece of content to a named "unavailable" state rather than failing the command; every other operation still renders and the command still exits `0`. A blob the object store reports as damaged (hash mismatch, type mismatch, malformed payload, or `SNAPSHOT`-kind) propagates instead — the command fails rather than rendering it unavailable. | [`show.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/show.rs), [`object_store.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/object_store.rs) |
| Exit `0` whichever way the target resolves; a malformed or missing id is a usage error, exit `2`; a well-formed but nonexistent target id, or a referenced object the store reports as damaged, is a failure, exit `1`. | [`main.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/main.rs), [`args.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/args.rs) |
| `RenamePath` cannot be rendered without its asserting AUTHOR key id -- the read type has no construction that omits it, and a patch with no AUTHOR signature fails the command. | [`show.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/show.rs), [`author_signing.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/author/author_signing.rs) |

### Provenance

This guide covers RFC 142's `show` command. Comparing two arbitrary points in history, or a point with the
worktree, is RFC 153's [`prikk diff`](read.md#diff), a separate command with a materially different cost.

- **The author key per patch:** `show` prints `author <key id> (<outcome>), key <64 hex digits>` under each patch (where no key is recorded for the id, the line says so in place of the key; **the text of `sync pending` has no author**: its header, then one patch id per line), and `show --format json`, `status --format json` (each queued patch) and `sync pending --format json` carry `author` (`{outcome, key_id, public_key}`, `null` for a patch with no AUTHOR signature; `public_key` is `null` where no key is recorded). **It is the id the signature names, not a verified author**: `sound` means the signature verifies against the key material recorded for the id, and for a patch that arrived in a delivery that material came with it.

**`show`'s own `state` field, and resolving a pending text edit's path.** Every patch
`show --format json` reports (`show-report-v1`, additive) carries
`"state"`: `"queued"` (found only in this repository's own active WAL), `"sealed"` (named by a
held Block's own `patch_ids` — the same membership `sync pending` subtracts, independent of
whether any ref, local or received, still reaches that Block), `"pending"` (not sealed, but named
by a held recognition claim — the same membership `sync pending` itself reports), or `"unclaimed"`
(held, but sealed by no Block and named by no held claim — a hand-made patch accepted without
ever naming a claim, a crashed or interrupted import's leftover, or, in a repository of format 12, a patch whose every claim `sync unaccept` took back, reads this way; for the last, `"acceptance_note"` is `"taken-back"` and the text says `no longer accepted here: …`, and where the log of work taken back cannot be read it is `"not-known"`). `state` is the
same whichever id names the patch, a block's own bare id included: a patch a rollback or a
`received remove` left unreached by any tip still reads `"sealed"`, because its own Block is still
held — a bare-id read never needed a reachability check at all, and neither does this. `"sealed"`
and `"pending"`/`"unclaimed"` cannot both hold for the same patch; `"queued"` and the other three
cannot either, under ordinary operation, since a queued patch has no written object yet at all.
`"queued"` and `"sealed"` can briefly overlap across the window between sealing a block and
clearing the queue afterward — `show` resolves this by looking for a real object before ever
falling back to the queue, so `"sealed"` wins.

A pending patch's own node-addressed operations (`edit-text`, `replace-binary`, `change-perm`)
resolve a real path when a recognition claim naming it leads back, through as many further held
claims as it takes, to a real parent block this
repository already holds, sealed or received — folding every link's own patches in order onto that
real parent's state, the same way a sealed block's own patches fold onto its parent's. A claim's
own declared parent need not itself be sealed or received: it can instead be the prospective block
*another* held, unsealed claim recognizes, and that claim's own parent carries on from there, and
so on, the identical chain walk `extract --claim` uses. When the chain resolves the path, that
patch's own `"resolved_through_claim_id"` names the claim given on the command line (the chain's
own foot), never an earlier link in its own chain; a tool can look up that claim's own signature
outcome in `sync pending`'s own `sync-pending-v1` listing. A claim whose own MAINTAINER signature
is invalid is skipped outright, never used to choose a path — checked at every link the chain
walks through, not only the one named directly; a link whose own patches do not actually fold
against its own declared parent is skipped the same way, its own fold failure named as the reason
— in neither case does `show` itself refuse. **The path stays unresolved** when every claim naming
the patch fails: some link's declared parent is itself only
pending, part of a chain of claims that is not yet realized; some link names more than one parent,
with no mainline to pick; the chain needs to resolve a block that two or more held claims
recognize, with none or more than one of them signed by an adopted key (a shared-block collision);
or the chain loops back on itself (a cycle). `"unresolved_node_id"` carries a `"reason"` alongside
it in every such case, naming which applies, rather than guessing a path — and when more than one
claim fails for a different reason, the most specific one is reported, in this order: an invalid
signature, a fold failure, a shared-block collision, a cycle, a chain, then a merge (the first two
are about the failing claim's or link's own soundness; the collision and the cycle are specific,
nameable facts about the store's state; the last two name only where the walk stopped, with
nothing more specific to go on). A bare sealed patch id shown directly stays unresolved too, also
naming why: `show` does not search for the block that sealed a patch shown by its own id; `prikk
log` or `prikk tree` finds it. **An `"unclaimed"` patch is classified before any of this is even
attempted**: since no held claim names it, there is nothing to resolve a path
through at all, and its own operations are reported unresolved with that reason directly.

## `diff`

`prikk diff` shows what changed between two states, where a state is a **point** in history (a ref or a
bare block id — see [Reading a Point](read.md#tree)) or **the worktree**. It shows content: every text
change as unified hunks, the way `diff -u` prints them.

```sh
prikk diff                                      # the worktree against the current branch: what `commit` would author
prikk diff --from <ref|block-id>                # the worktree against that point
prikk diff --from <ref|block-id> --to <ref|block-id>   # two points
prikk diff --path src/main.rs --path README.md  # only these paths in the output
prikk diff --format json                        # diff-report-v1
```

There is no fourth shape: a lone `--to` is a usage error (exit `2`), because it names a right side and no left
one. Compare two points with `--from` and `--to`, or a point with the worktree with `--from` alone.

### What each side is

- **A point** is a ref — a received ref (`remotes/…`) too, read and not adopted — or a bare block id. `--from
  heads/main --to <block-id>` and `--from <block-id> --to <block-id>` are both fine, and a ref and the block it
  points at give the same answer.
- **The worktree** is **what `prikk commit` would author**, and the report is built from `commit`'s own rules so
  that it cannot disagree with the commit it predicts. Run `prikk commit` and then `prikk diff`: it is empty
  again.

That has consequences worth knowing:

- **A new file is `added`, with its content.** prikk has no index, and `commit` authors every worktree file
  `.prikkignore` does not exclude, so there is no separate "untracked" list here. **A file that
  [`prikk worktree-status`](record.md#worktree-status) calls *untracked* is an `added` entry in `prikk diff`.**
- **Ignored paths never appear** — as an entry or as anything else — and an ignore rule cannot hide a path that
  is already tracked: a tracked file that a later rule covers still shows its edits
  ([Ignoring Worktree Paths](../../guide/ignore.md)).
- **The left side of a bare `diff` is the current branch's tip with its queued commits folded on top**, because
  that is what `commit` authors against. The `from:` line says so when commits are queued and not yet sealed:
  `from: heads/main (block 7c1e…, plus 2 queued commits not yet sealed)`. In JSON the left side carries
  `queued_patches`. `--from <point>` compares against that point exactly, queue or no queue.
- **A fresh repository** — a current branch that has never been sealed — has the **empty state** on the left:
  every file `commit` would author is `added`, and the exit code is `0`
  (`from: heads/main (not published: the empty state)`) — the current branch is never absent, published
  or not, so naming it explicitly with `--from` refuses no more than leaving `--from` off does.
  **A queued, unsealed commit is where the two forms part ways, by the same rule as the previous bullet:**
  the bare left side folds the queue on top of the empty state (a queued file reads as already there,
  unchanged); `--from heads/main` compares against the empty state *exactly*, queue or no queue, so a
  queued file reads as `added` there instead. `--from` naming any *other* ref that does not exist refuses.
- **It writes nothing.** No lock, no cache, no index, no marker: `prikk diff` reads. It works while another
  process holds the active lock, and while the worktree is provisional (materialized from a snapshot and not yet
  verified) or an interrupted materialization left its marker — states in which `commit` refuses. It does not
  clear either marker. In an interrupted-materialization state, a file the interrupted write never created reads
  as `deleted`, which is what `commit` would have signed; that is the reason `commit` refuses there.

### Statuses

Each differing path has **one** status, in canonical path order (a `renamed` entry stands at its new path). A path that is the same on both sides is not
listed.

| Status | Meaning |
|---|---|
| `added` | On the right only. |
| `deleted` | On the left only. |
| `modified` | A text file whose content differs. |
| `renamed` | A **declared** rename: the same file at a different path (below). |
| `mode` | Same content, different mode (the executable bit). |
| `binary` | A binary file whose content differs — ids and sizes, never bytes. |
| `symlink` | In the schema, **never produced**: replay applies no symlink operation, so a history holding one fails the call, and a worktree symlink is an unsupported path (below). |

```text
diff repository: /path/to/repo/.prikk
from: heads/main (block 7c1e…)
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
@@ -10,7 +10,7 @@
 …three lines of context…
-    let old = 1;
+    let new = 2;
 …three lines of context…
```

#### Hunks, and `patch`

Text changes are unified hunks with **3 lines of context**, headed by the `---`/`+++` lines `patch(1)` reads
(`/dev/null` on the side that has no file). A last line without a newline is marked
`\ No newline at end of file`, exactly as `diff -u` marks it, and a line ending in `\r\n` is a different line from
one ending in `\n`. Applying an entry's hunks to its left content reproduces its right content byte for byte, on
Windows as everywhere; `patch` on Unix applies the printed text.

#### Renames are declared, never guessed

A `renamed` entry exists **only** where history (or a live `prikk mv` on the worktree side) **declares** a
rename. Deleting a file and creating another with the same bytes is a `deleted` and an `added`, never a rename:
nothing here infers one from similar content. A rename is the same *file* at a new path, so:

- a chain of renames `a → b → c` is **one** `renamed` entry from `a` to `c`, whatever the two points are;
- a file deleted and then created again — at its old path or at another — is a **different** file, so it is
  never `renamed`: at a new path it is `deleted` plus `added`, at the same path it is `modified`;
- a rename that also changes the content shows its hunks.

`--path` selects a renamed entry by **either** its old or its new path.

With `--from <a point on another branch>`, the worktree side takes node identity from the **current** branch's
baseline, so a rename is paired only where the two agree: across branches, read a `deleted` plus an `added` as
"these two paths were not paired here", not as "no rename was declared".

#### Binary files

A binary entry shows the size of each side and an **id** — and never a byte. The prose names `prikk cat` for
reading a side, with the **block** each side resolved to rather than the name you gave (a ref may move before you
run the command). The worktree side has no block: it is the file itself. **The left side of a bare `diff` with
queued, unsealed commits has no block either** — it is the sealed tip *plus* that queue, a state no block names —
so no `--ref` line is printed for it; the prose instead says the side "can be read only after `prikk seal`". For
a binary file on the worktree side, the id is the one the file would have once committed. **`content_id` exists
for binary files only**, exactly as it does in [`prikk tree`](read.md#tree): a text file is its own content.

#### Paths `commit` refuses

Some worktree entries `commit` cannot author: a symlink (Unix), a FIFO or socket, a name that is not a safe
repository path, an existing text file whose content is no longer valid UTF-8. `prikk diff` **names** each one,
once, with the refusal `commit` prints for it, and shows no content:

```text
unsupported paths: 1
  link: precondition not met: link: worktree symlink authoring is out of scope
```

A tracked file replaced by a symlink is named here and is **not** also reported `deleted`. The rest of the diff is
still shown. `unsupported_paths` is **always empty between two points**; only the worktree form fills it.

A live `prikk mv` that `commit` would refuse (both paths present, say) refuses the diff too, with `commit`'s own
message and nothing on stdout: there is no honest answer to what a commit that cannot happen would author.

### The cost, and the bound on the line diff

**Two points** cost two anchored replays, as [`checkout --patch-plan`](../commands.md) does. **The
worktree** costs one read of the baseline plus a read of every worktree file, as `worktree-status` does, and
materializes the baseline text of the files that changed only. `--path` filters the output; it does not shrink
the work.

The line diff finds the **shortest** edit script **within a work bound**: 45,000,000 search steps for one file
(a step is one diagonal visited or one line followed inside the search, so the bound counts work, never time, and
is the same on every machine). Almost every diff finishes far inside it. Two large files that share many lines in
very different orders — a file with its lines reversed, say — can reach it; the search then stops and the region
it had not resolved is shown as **deleted and re-added**. The hunks are larger than the shortest, and they still
apply: applying them reproduces the right side byte for byte.

**You are always told.** Every entry in `--format json` has a `minimal` boolean — `true` when its script is the
shortest, `false` when the bound engaged — and the prose puts a `note: not the shortest edit script` line under
that entry's header. The same two inputs give the same output on every run and every machine.

### `--format json`: `diff-report-v1`

```json
{
  "schema_version": "diff-report-v1",
  "from": {"point": "heads/main", "target_block_id": "7c1e…", "queued_patches": 0},
  "to": {"point": "worktree", "target_block_id": "worktree"},
  "entries": [
    {
      "path": "docs/new.md",
      "status": "renamed",
      "from_path": "docs/old.md",
      "from": {"kind": "file", "encoding": "text", "mode": 33188, "size": 812},
      "to": {"kind": "file", "encoding": "text", "mode": 33188, "size": 830},
      "minimal": true,
      "hunks": ["@@ -3 +3 @@\n-old\n+new\n"]
    }
  ],
  "unsupported_paths": [{"path": "link", "refusal": "precondition not met: link: worktree symlink authoring is out of scope"}]
}
```

- **`from` / `to`** — `point` is how the side was named: a ref, a block id, or `worktree`. `target_block_id` is the
  block it resolved to; for the worktree it is the string `"worktree"`; for the current branch of a fresh
  repository (the empty state) it is `null`. `queued_patches` appears only on the implicit left side of a bare
  `diff`: how many unsealed commits were folded on top of that block.
- **`entries`** — canonical path order. `path` is the right side's path (the left's for a deletion); `from_path`
  is present for a rename only. `from` and `to` are the fields a `tree-listing-v1` entry carries (`kind`, `encoding`, `mode`, `size`, and
  `content_id` for binary), emitted by the same code; the path is the entry's own. A side is absent when the path is not there (`added` has no `from`, `deleted` no
  `to`). `content_id` appears for binary sides only. `hunks` is a list of strings, each starting at its `@@`
  line and ending in a newline; empty for a binary, mode-only or content-identical entry. **`minimal` is always
  present.**
- **`unsupported_paths`** — objects with `path` and `refusal`, in path order; empty between two points.
- **No `untracked` list.** A new worktree file is an `added` entry.

`diff-report-v1` settles the format for `diff` and nothing else.

### When `diff` refuses

- **An absent ref, or a block id the repository does not hold** — precondition, exit `1`: `ref heads/x does not
  exist in this repository`, `block <id> is not in this repository`. An id naming a patch, not a block, refuses
  too. The current branch is never absent when it is the worktree's baseline (`--from` alone, or left off); named
  as one side of two points with `--to`, it refuses exactly like any other unpublished ref.
- **A value that is neither a ref name nor a block id, a `--path` that is not a repository-relative path, a lone
  `--to`, a repeated flag** — usage, exit `2`.
- **An operation replay does not support, anywhere in either history** — the whole call fails, and nothing is
  printed.
- **A blob that is missing or no longer recomputes** — fails the whole call as `integrity error`: a comparison
  with a hole in it is not a comparison, so no entry is shown as unavailable (RFC 157 §5a).
- **A live rename declaration `commit` would refuse** — the same message `commit` prints.

### Claim-to-Source Anchors

| Claim | Source anchors |
|---|---|
| The line diff is a shortest edit script within a counted work bound, and marks what it could not finish. | [`line_diff.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/line_diff.rs) |
| Each entry is classified by path first, and a rename pairs only the same declared node. | [`diff.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/diff.rs) |
| The worktree side is read with `commit`'s own baseline, walk, ignore rules, declarations and refusals, and writes nothing. | [`worktree_read.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/commit_boundary/worktree_patch/node_authoring/worktree_read.rs), [`worktree_files.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/commit_boundary/worktree_patch/node_authoring/worktree_files.rs) |
| Each side of an entry is described by the function `tree` uses. | [`point_reading.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/point_reading.rs) |
| The prose and `diff-report-v1` are rendered from one report. | [`diff.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/src/diff.rs) |

**Comparing: `diff`.** `diff` shows what changed between two states. A bare `prikk diff` compares the current
branch's tip (with any queued commits) against the **worktree** — exactly what `commit` would author, so `commit`
then `diff` is empty again; `--from <point>` compares that point against the worktree; `--from` and `--to`
together compare two points, each a ref (a received ref is read, not adopted) or a bare block id. A lone `--to`
is a usage error. Each differing path has one status: `added`, `deleted`, `modified`, `renamed`, `mode` or
`binary`; a new worktree file is `added`, with its content, and ignored paths never appear. Text changes carry
unified hunks with 3 lines of context, and a last line without a newline is marked as `diff -u` marks it. A
rename is reported only when history (or a live `prikk mv`) **declares** one, never inferred from similar
content. A binary file shows ids and sizes and never its bytes; `prikk cat` reads either side. A worktree path
`commit` would refuse is named under `unsupported_paths` with `commit`'s own refusal and no content. The line
diff is shortest within a work bound, above which the entry says `minimal: false` and its hunks, still valid,
are larger. `--path` (repeatable, exact) filters the output, and the work is whole-tree either way. Two states
that are the same give `no differences` and exit `0`; `diff` writes nothing. An unsupported operation, or a
blob that is missing or does not recompute, in either history fails the whole call. `--format json` is
`diff-report-v1`; see [Comparing](read.md#diff).

## `tree`

A **point** is a place in history: a ref (`heads/main`, `tags/v1`, `remotes/heads/main`) or a bare block
id, 64 lowercase hex characters, as `prikk log` prints it. Any block the repository holds is a point,
including an older block on a branch and a block only received history reaches. Reading a point adopts
nothing and trusts nothing (RFC 157).

```sh
prikk tree [path] [--ref <ref|block-id>] [--prefix <p>] [--format json]
```

`tree` lists every file present at the point, in canonical path order (byte order of the path). There
are no directory entries: prikk records paths, not directories, so a directory is just the shared
leading components of the paths under it.

```text
tree repository: /path/to/repo/.prikk
ref: heads/main
target block: 7c1e…
entries: 3
  100755 text 18 run.sh
  100644 binary 240128 src/big.bin
  100644 text 1834 src/main.rs
```

Each line is the file's mode (octal), its encoding, its exact size in bytes, and its path. With a block id
the header reads `block: <id>` instead of `ref: <name>`.

- **Encoding.** `text` or `binary`, by the same classification `checkout --patch-plan --format json
  --content-path` reports. A file is text when it was committed as text.
- **The mode is one number, shown two ways.** The prose prints it octal, as `ls -l` and `git ls-tree` do
  (`100644`, `100755`); the JSON prints the same number in decimal, as `checkout` already reports it
  (`33188`, `33261`). `100644` octal *is* `33188` decimal — the two forms never disagree:

  | file | prose | JSON `mode` |
  |---|---|---|
  | an ordinary file | `100644` | `33188` |
  | an executable | `100755` | `33261` |

  **On Windows, expect `100644` for files committed there.** Windows has no executable bit, so prikk
  cannot observe one: a file first committed on Windows is recorded `100644`, and committing on Windows
  never changes a mode that history already records. That is a platform limit, not lost data. History
  committed on Linux or macOS still carries `100755` for its executables, and `tree` shows every recorded
  mode on every platform, so a Windows reader of that history sees `100755` where it was recorded. See
  [Platform Support](../platform-support.md).
- **Size** is exact: a text file's content is reconstructed by replay, and its length is counted, not
  estimated.
- **`--prefix <p>`** keeps the paths at or under `p`, by whole path components: `--prefix src/` (or `src`)
  lists `src/main.rs` and never `srcx/a.txt` or `src.rs` (the prose header gains a `prefix: <p>` line). The point's state is whole-tree either way, but a file
  is read only when it is listed (below), so a prefix shortens the reads as well as the output.
- **Without `--ref`** it lists the current branch. In a fresh repository whose branch has never been
  sealed, that is an empty listing with exit `0` — and naming that same branch explicitly with `--ref`
  answers exactly the same way, since the current branch is never absent, published or not. An explicit
  `--ref` naming any *other* absent name refuses with `ref <name> does not exist in this repository`.
- **A received ref** (`remotes/…`) lists like any other.
- **Cost.** One replay of the point, anchored at its nearest checkpoint, like `checkout --patch-plan`, and it
  **holds one file at a time**. A file's size is in the record that holds its bytes (a binary file's
  declared size; a text file's is counted), so `tree` reads each file it lists, validates it as every read
  does, measures it and lets it go: peak memory is about the largest listed file, not the whole tree (a
  130-block history with 130 MiB of files: 11 MB; `--prefix` over nothing reads no file).
  It still reads every listed file, so a damaged one among them is found by the listing (below).

### `--format json`: `tree-listing-v1`

```json
{
  "schema_version": "tree-listing-v1",
  "point": "heads/main",
  "target_block_id": "7c1e…",
  "prefix": "src/",
  "entries": [
    {"path": "src/big.bin", "kind": "file", "encoding": "binary", "mode": 33188, "size": 240128, "content_id": "9f02…"},
    {"path": "src/main.rs", "kind": "file", "encoding": "text", "mode": 33188, "size": 1834}
  ]
}
```

- `point` is the point exactly as given; `target_block_id` is the block it resolved to, so a consumer can
  cache by block. For an unpublished current branch it is `null`, with no entries.
- `prefix` is `--prefix` exactly as given, or `null`.
- `kind` is `file`. (`symlink` is in the schema and never produced: replay applies no symlink operation, so a
  history holding one fails the whole call rather than listing part of the tree.)
- `mode` is the full file mode, the same number `checkout` reports (`33188` is `100644`, `33261` is
  `100755`).
- **`content_id` is present only for a binary file**: its stored blob id. A text file never has one, even
  when a checkpoint happens to store its content, so a listing does not change with checkpoint cadence.
  Treat it as a cache hint, not as a way to fetch content.

## `cat`

```sh
prikk cat --path <p> [--ref <ref|block-id>] [--output <file> [--force]] [--max-bytes <N>] [--format json]
```

`cat` writes the file's bytes at the point — text and binary alike — to stdout, or to `--output`. It is the
one command whose job is bytes: `diff` never prints binary content, and `checkout --content-path` reports
text inside a plan.

```sh
prikk cat --path src/main.rs                      # to stdout
prikk cat --path src/big.bin --output ./big.bin   # to a file
prikk cat --path src/main.rs --ref <block-id>     # at an older block
```

- **All or nothing.** The content is resolved in full before one byte is written. A failure anywhere —
  an unsupported operation, damage, a bound — writes nothing at all.
- **`--max-bytes <N>`** refuses content larger than N, naming the size and the bound, and writes nothing,
  not even a partial file. **Read exactly what it promises:**
  - **It bounds what is written — exactly, and all or nothing.** When it refuses, nothing reaches stdout and
    no file is created or replaced.
  - **It does not bound memory.** `cat` reads the one file it prints (and the few files a block after the
    point's checkpoint changes), not the whole tree -- a 2-byte file in a 130 MiB tree reads 1.5 MB, not
    130.5 MB -- but that file is already in memory when the bound is compared, so `--max-bytes` does not lower
    it. A caller bounding hostile input gets a bound on the output, not on the process.
  A memory bound would need the read to stream, and `cat` does not stream.
- **`--output <file>`** refuses an existing file unless you pass `--force` (`bundle export`'s own rule), and
  refuses any path inside `.prikk/`. The write goes to a temporary file beside the destination and is
  renamed into place, so a failed or interrupted write leaves the destination untouched rather than half
  written.
- **`--output` applies the recorded mode**, as `extract` does and through the same function: a file
  prikk recorded as executable (0755) is written executable, any other file as 0644, whether the destination
  is new or replaced with `--force` (the replaced file's old mode is not kept). Only those two modes exist in
  history prikk accepts, and only they are ever applied: a setuid, setgid or sticky bit is never taken from
  content. Where there is no POSIX mode (Windows) nothing is applied and the file is written with the
  platform's default, which is what `extract` does there too. Writing to stdout has no mode.
- **Binary content never reaches a terminal.** With stdout on a terminal, a binary file refuses and names
  `--output`; nothing is written. History from someone else must not be able to drive your terminal by
  being printed. Text goes to a terminal with its control characters made visible (an escape sequence is shown as `\u{1b}`, as `log` shows a message), so a file cannot rewrite your screen; `checkout` writes the file itself. Redirecting or
  piping stdout is not a terminal, and `--output` is a file, so `prikk cat --path src/big.bin > big.bin` writes the bytes.
- **A path that is not a file at that point** — never existed, deleted by then, or a directory prefix like
  `src` — refuses with `path <p> does not exist at <point>`.

### `--format json`: `path-content-v1`

```json
{
  "schema_version": "path-content-v1",
  "point": "heads/main",
  "target_block_id": "7c1e…",
  "path": "src/big.bin", "kind": "file", "encoding": "binary", "mode": 33188, "size": 240128,
  "content_id": "9f02…"
}
```

**No bytes.** The fields are the same as one `tree-listing-v1` entry, computed by the same code, so a
consumer can decide between rendering inline and downloading — and show a size — before fetching anything.

**Reading a point: `cat`.** `cat` writes one file's bytes at a point, text or binary, to stdout or to
`--output`. The content is resolved in full before anything is written, so a refusal writes nothing.
`--max-bytes` bounds what is written — exactly, and all or nothing — but **not memory**, which is the shared
replay's own cost; `--output` refuses an existing file without `--force` and any path inside `.prikk/`,
and is written to a temporary sibling then renamed into place. **Binary content refuses a terminal**, naming
`--output`; text is written. A path that is not a file at the point refuses with `path <p> does not exist at
<point>`. `--format json` is `path-content-v1`: the same fields as one `tree-listing-v1` entry, and no bytes.

### When `tree` and `cat` refuse

- An absent ref (never the current branch, which is never absent, published or not), a block id the
  repository does not hold, or an id naming another kind of object: the point resolver's preconditions,
  exit `1` — see [Commands](../commands.md).
- A `--ref` value that is neither a ref name nor a block id, or a `--prefix` that is not a
  repository-relative path: usage, exit `2`.
- An operation replay does not support, anywhere in the history: the whole call fails, and nothing is
  listed.
- Damage the store reports where the answer needs it: `integrity error`, and nothing is listed or written -- no
  entry is listed as unavailable and no partial listing is printed (RFC 157 §5a).
- **A damaged checkpoint copy of a file is not that, where the history still holds the file.** A checkpoint is a
  shortcut; the history is the record. **A read that needs a damaged copy replays the whole history instead and
  warns** (*the snapshot of Block … failed validation (…); this report replayed the whole history instead -- run
  `prikk verify`*). It fails only where the history cannot supply the file either, as when the damaged blob is
  one the history's own replay reads. A read needs a copy when it prints the file (`cat`), lists it (`tree`), or
  when a block after the checkpoint edits, replaces, renames or deletes it. **A read that never needs the
  damaged file succeeds, without a warning. A checkpoint whose manifest does not validate (a damaged manifest, a blob
  it names that is not stored, a state root that does not recompute) is used by no read: each replays the whole
  history and warns. `prikk verify` finds the damage in every case.

`cat` refuses the same things, plus a path that is not a file at the point, a `--max-bytes` bound the content
exceeds, an existing `--output` without `--force`, an `--output` inside `.prikk/`, and binary content to a
terminal.

#### `cat --format json` refusals: `refusal-v1`

Under `--format json`, every refusal `cat` exits `1` for (never a usage error, exit `2`) writes one
`refusal-v1` document to **stdout**, the document `extract` prints with `"command": "cat"`; stderr's text and
the exit code are unchanged. `refusal` is one of these ten stable ids; `extract` uses all but `path-not-found`,
with the same meaning:

| `refusal` | when |
|---|---|
| `not-a-repository` | no repository at the path |
| `point-not-found` | an absent ref, a block id the repository does not hold, an object that is not a block, or an unpublished current branch (it has no Block to read; `extract` gives the same id for the same condition) |
| `path-not-found` | the point resolves, and the path is not a file there: never existed, deleted by then, or a directory prefix |
| `over-max-bytes` | the content is above `--max-bytes` |
| `destination-exists` | `--output` names an existing file and `--force` was not given |
| `destination-inside-repository` | `--output` is inside `.prikk/` |
| `outside-version-rule` | a path holding a character this version of `prikk` refuses (a control, bidirectional-control, invisible-format, line- or paragraph-separator, or noncharacter code point) that a newer one may have written |
| `unsupported-repository-format` | the `.prikk/FORMAT` marker holds a number this prikk does not read |
| `damaged-repository` | a missing or damaged object, an unresolvable current branch, or a `.prikk/FORMAT` marker that is lost or is not a number (`not-a-repository` is only a directory with no `.prikk`) |
| `io-failure` | a real I/O or resource failure |

The document has six fields, in this order: `schema_version`, `command`, `refusal`, `reason`, `message` and `details`.
`reason` is always `null`. `message` is the text of the error on stderr, and is not promised. `details` is always
written: `null`, except for `over-max-bytes`, where it is `{"size": 2, "max_bytes": 1}`, the size of the content and
the bound. Binary content to a terminal is a text-mode refusal only and has no id: it exists
when bytes would be written, and `--format json` never writes bytes.

## `extract`

**Writing a point into a new folder: `extract`.** `extract [--ref <ref|block-id>] <dir>` writes every file
at a point into a new directory that does not exist yet (without `--ref` and `--claim`, the tip of the current branch), no repository history and no worktree state, the
same shape `git archive | tar -x` produces. `<dir>` must resolve outside this repository's own root
(`.prikk/` included) — compared by identity, never by spelling, so a relative path, a `..` that lands back
inside, a symlinked parent, or a differently-cased or short-name spelling of the root on Windows all refuse
just as a plain path inside the worktree does; a path outside the repository, including a sibling
directory whose name merely starts with the repository's own name, is unaffected. The reason is the same
one `commit --from-worktree` already gives for its own worktree content: a copy left inside the repository
would be picked up as worktree content by the very next commit. Unlike `cat`/`tree`, **it anchors only
where a writer would**:
the same admitted-anchor rule `checkout`'s own worktree writes use, never the weaker rule that lets `cat`
and `tree` display any snapshot that merely decodes correctly. A `remotes/...` ref under a key this
repository has not adopted therefore always replays fully from its own genesis; past 63 blocks with no
admitted snapshot in reach, `extract` refuses by name, giving the distance, `--allow-full-replay` to
read it anyway, and `prikk verify` once so this repository records the history it confirms. Every file whose content has not changed since the admitted anchor streams straight from
its stored blob id, nothing is held resident past the one file's own size, and a path renamed after the
anchor still streams from that same id, at its new path. The target must not already exist; a leftover
`<dir>.prikk-extract-tmp` from an interrupted run refuses by name rather than being reused or deleted; the
whole write is atomic (a temporary sibling, then one no-replace rename), and every file and directory is
synced before it, so a crash never leaves a target with missing or partial content. `provisional: yes|no`
says whether an admitted anchor was actually found and used, or the replay fell back to genesis instead.

**`--plan-only`** reports the point's own file count, total bytes, `largest file: N bytes` and
`provisional`, and writes nothing at all — no target, no temporary sibling. **`--max-bytes N`/`--max-files
N`** refuse the whole point, by name, before the first byte is written — learning the point's own total
size this way costs what it costs (each file not already resident is read once to measure it), the same
cost a real write already pays; the *pre-walk's* own bound (refusing a point whose nearest admitted
snapshot is unreachably far back) is the separate, cheap guard against unbounded history depth, checked
before a single Patch or Blob is read, never relaxed by these flags. **`--format json`** (`extract-report-v1`) carries `extract_repository` (the repository's `.prikk`), `file_count`, `total_bytes`, `largest_file_bytes` (the single
largest entry's own byte length, always present, the same number the text form's `largest file: N bytes`
line gives), `provisional`, `written` (whether this call actually wrote the target), `point` (the ref name or
the block/claim id given, the one fixed key `tree`'s own `tree-listing-v1`/`cat`'s own `path-content-v1`
both use), `point_kind` (`"ref"`, `"block"`, or `"claim"`), `target_block_id`, `claim_parent_block_id`
(always present; `null` unless `point_kind` is `"claim"`, in which case it is the *named* claim's own
declared parent — the block its own patches would be sealed *onto*, not `target_block_id`, which is the
block the claim *recognizes*), `chain`, and `chain_signature` (both described below) — the same
hand-rolled, `schema_version`-named convention those commands already use. **`--claim <claim-id>`**
(mutually exclusive with `--ref`) previews a pending `RecognitionClaim` — the same id `sync seal --claim`
takes — as if its own patches were sealed onto its own declared parent, without sealing anything: useful
to inspect what a claim would produce (its size, or its content) before deciding to accept it.

When the named claim's own declared parent is not itself a real, reachable block, `extract --claim` walks
back through whichever other held claim, if any, recognizes that parent block, and so on, until it reaches
a block that genuinely is reachable from some branch or received history this repository holds — or until
the walk cannot continue at all, which refuses `claim-parent-not-sealed` exactly as a parent this
repository has simply never received does. Every link the walk visits is checked the same way: a claim
naming more than one parent (one built from an ancestor `Merge` block) is refused by name, at any position
in the chain, not only the one given on the command line — there is no field in any claim saying which
parent is mainline, so this is refused rather than guessed. When two or more held claims recognize the
same block the walk needs to resolve, the one signed by a key this repository has adopted is used, and
every other candidate is named in the report rather than silently dropped; with none, or with more than
one, signed that way, the command refuses rather than guessing which is true. A chain that would revisit a
block it has already visited refuses as a cycle. Every link's own MAINTAINER signature is checked: one
that fails to verify against an adopted key, or that carries no MAINTAINER signature at all, refuses the
whole command — the claim named directly on the command line is checked exactly the same way as every
other link; a signature that simply names a key this repository has not adopted is not treated as a
failure and does not by itself refuse. A link whose own patches do not actually apply onto the state
before it refuses by name, distinctly from a damaged repository. `--claim` takes the identical pre-walk
bound as `--ref`/a bare block id, extended to the whole chain: the trusted distance from the real block the
walk finally reaches, plus every additional unsealed claim the walk had to pass through to reach it
together, must not exceed the usual bound, or the command refuses by name — naming both numbers — unless
`--allow-full-replay` is given. `extract`'s own peak memory,
whole command, tracks the largest single file it actually reads (roughly twice that file's own size, not
once — see [Current State](../current-state.md)), not the point's own total content size; this holds the
same way whether the point is named by `--ref`, a bare block id, or `--claim` — `--claim`'s own own
derivation step (`prepare_extract_plan_for_claim`) costs a little more than the ref/block-id path's own
equivalent planning step (about 1.1–1.3x, measured), but that planning cost is small next to the one
shared, dominant cost every path pays: streaming the point's own largest file once. See
[Current State](../current-state.md) for the measured figures. See [Reading a point](read.md#tree).

**`chain` and `chain_signature`: the whole walked chain, for a claim.** `chain` is `[]` for a ref or
bare block id, which name no claim at all; for a claim, it carries every link the walk actually
used, oldest first, the *named* claim always last. Each entry is `{"claim_id", "target_block_id",
"parent_block_ids", "signature", "other_candidates"}` — the identical field names `sync pending`'s
own `claims[]` entries already use for the first four, with `signature` the identical
`{"outcome": "sound"|"unverifiable", "key_id"}` shape too (an `"invalid"` link anywhere in the
chain always refuses the whole command first, so one never appears here). `other_candidates` is
non-empty only on the one link chosen because it was the single adopted-key candidate among two or
more held claims recognizing that same block; each entry there is `{"claim_id", "signature"}` for a
candidate that was named but not used. `chain_signature` is the single weakest `"outcome"` across
every link in `chain` (`"sound"` only if every link is, otherwise `"unverifiable"`; `null` when
`chain` is empty) — a consuming tool does not need to scan the array itself to tell whether the
whole chain traces back to an adopted key. The text form prints the identical information: one
`link N: claim <id> (<outcome>)` line per entry, root to foot, an indented line naming any
`other_candidates`, and an explicit `unverified` line whenever `chain_signature` is
`"unverifiable"`.

**`refusal-v1`: a machine-readable refusal document.** Under `--format json`, *every* refusal `extract`
exits `1` for — never a usage error, exit `2`, which prints no document — writes exactly one JSON document
to **stdout** (never stderr; stderr's own text and the exit code are entirely unchanged by this). This is a
structural guarantee at `extract`'s own command boundary, not merely a property each refusal happens to
have today: a refusal reached by a path this document's own list does not name still gets a document,
classified by a fallback, rather than exiting `1` under `--format json` with nothing on stdout.

```json
{"schema_version": "refusal-v1", "command": "extract", "refusal": "<id>", "reason": "<id>|null", "message": "<the stderr text>", "details": null}
```

`cat --format json` prints the same document with `"command": "cat"` and a subset of these ids plus `path-not-found`
(see [Tree and cat](read.md#tree)). For `extract`, `refusal` is one of these stable, kebab-case ids or one every command shares (below): `over-max-bytes`, `over-max-files`,
`destination-exists`, `destination-inside-repository`, `temporary-sibling-exists`, `point-not-found`,
`claim-not-found`, `not-a-claim`, `claim-has-several-parents`, `claim-parent-not-sealed`,
`claim-signature-invalid`, `claim-does-not-fold`, `claim-chain-shared-block`, `claim-chain-cycle`,
`case-collision`, `no-checkpoint-in-reach`, `not-a-repository`, `outside-version-rule`,
`damaged-repository`, `io-failure`, `unsupported-repository-format`.
`claim-parent-not-sealed` means some link's own declared parent is neither itself reachable from any
branch or received history this repository holds, nor recognized by any other held claim — seal or
receive it first, then extract the claim again; this repository is not damaged.
`claim-signature-invalid` means some link's own MAINTAINER signature failed to verify against a key
this repository has adopted, or the link carries no MAINTAINER signature at all — the claim named
directly on the command line is checked exactly the same way as every other link in the chain the
walk builds from it. `claim-does-not-fold` means some link's own patches do not actually apply onto
the state the chain has built up to that point — that claim is unsound, not this repository. A
link whose own patch names a path outside this version's own rule (today: a decode-table character) is not this
case: it reads `outside-version-rule`, with the same "outside what this version of `prikk` accepts"
sentence `extract --ref` gives for the identical path (see "A path this version of `prikk`
does not accept is not damage", above) — a claim can be perfectly sound and still carry a patch a
newer `prikk` wrote.
`outside-version-rule` itself means the refusal's own cause was a path this version of `prikk`'s own
rule refuses (today: a decode-table character), never corruption — decided from the error's kind, never from its
message text, and given both by `extract --ref`
(a point whose own history replays a patch naming such a path) and by `extract --claim` (a chain
link whose own patch names one) for the identical underlying cause. An empty, absolute, too-long,
or otherwise ill-formed path is a different cause, invalid by prikk's path rule itself rather than by this version's, and reads `damaged-repository`, never this id.
`claim-chain-shared-block` means two or more held claims recognize the same block the walk needed to
resolve, with none, or more than one, signed by a key this repository has adopted — picking one
without that would be a guess. `claim-chain-cycle` means the walk would have revisited a block it
had already visited earlier in the same chain. `reason` is set only for `no-checkpoint-in-reach`,
naming which of three conditions the admitted-anchor search found in reach — **one cause at a
time**: the first blocker the search meets, not necessarily the only one. Fix it and run again; the
next refusal names the next cause, if any. In priority order: `signer-not-adopted` (a recorded
checkpoint whose signer this repository has not adopted — adopt the key), `not-recorded` (a
checkpoint in reach, never recorded by `verify`/`seal` — run `verify`), or `no-checkpoint` (none at
all — `--allow-full-replay`). Every other id carries `reason: null`. `message` is stderr's own text,
without its leading `error: ` prefix — the generic framing applied to every command's own error,
never part of the refusal's own text itself; the JSON document never paraphrases it.

## `checkout`

### Checkout Planning

`prikk checkout --plan-only` is a read-only checkout plan:

```sh
prikk checkout --plan-only [path] [--ref heads/main]
```

The command resolves the current `RefState` to its block and reports whether checkout would need
snapshot materialization or patch application.

`--ref` takes any published ref, not only a branch: a tag ref resolves through its tag object to the
block that object names, so `--ref tags/v1` plans against the tagged block rather than the branch
tip. That applies to `--patch-plan` and its `--content-path` reporting too.

The read-only modes — `--plan-only`, `--snapshot-plan`, `--patch-plan` (with or without
`--content-path`) and `--patch-delete-plan` — also take a **bare block id**, as `log` prints it. Any
block the repository holds resolves, including an older block on a branch, so two blocks on one ref
can be read side by side:

```sh
prikk checkout --patch-plan --format json --content-path a.txt --ref <block-id>
```

A block id replays exactly as a ref naming the same block does, from the same checkpoint. The prose
header then reads `block: <id>` instead of `ref: <name>`. An id the repository does not hold refuses
with `block <id> is not in this repository`; an id naming another kind of object refuses naming its
type, for example `object <id> is a patch, not a block`. The modes that write the worktree refuse a
block id, because the next `commit` authors against a branch and a block id names none.

For snapshot-backed blocks, first validate the snapshot manifest:

```sh
prikk checkout --snapshot-plan [path] [--ref heads/main]
```

Then explicitly materialize validated snapshot files:

```sh
prikk checkout --snapshot-materialize [path] [--ref heads/main]
```

#### A checkout leaves no file of another tree behind

Prikk records the tree the worktree was last written with. A writing checkout that would leave on disk a file of that tree which its
ref does not have **refuses before its first write**, naming the files: the next `commit` would otherwise record them as yours.

```text
error: precondition not met: refusing to materialize: heads/dev does not have 1 file(s) this worktree was last written with, and this checkout would leave them for a later `commit` to record: notes.txt; run `prikk branch switch heads/dev`, which removes them, or run `prikk checkout --patch-materialize-delete --ref heads/dev`, which removes them, or move them aside and run the checkout again (nothing was written)
```

- `prikk branch switch <ref>` is named for an open local branch: it moves to the branch and removes those files.
- `--patch-materialize-delete` is named where it removes every one of them (history deleted each, and each still has the bytes it deleted).
- Moving the files aside always works.

Where only the **commits queued for that ref** hold the files (the checkout writes the sealed tip), it names `prikk seal` and the same
checkout again. A checkout into an empty worktree, over a worktree already at its ref, or one restoring files you deleted is unchanged. Where
the worktree has no record (`prikk doctor` reports that), the current branch is what is being left, as `branch switch` reads it: the files
asked about are its tip's, with its queued commits, and the refusal says so. Where the current-branch pointer does not resolve either,
there is nothing to compare and the checkout is not held to this. A record that says nothing was written here, over a branch with history
(as an older `init` could leave it: see [what older releases left](../release-compatibility.md#what-older-releases-left)),
reads the same way for a checkout of another ref.

#### A refused checkout writes nothing

`--patch-materialize`, `--patch-materialize-delete` and `--snapshot-materialize` check every file they
would write before writing any. An existing file with different content, a directory or other non-file
at a path, or a symlinked parent directory is a conflict, and a conflict refuses the whole checkout. So is a file with the right content
whose executable bit neither the worktree's record nor the current branch holds (*an existing file with a different mode*):

```text
error: precondition not met: refusing to materialize: 2 path(s) in the way: dev-only.txt (an existing file with different content), shared.txt (an existing file with different content); move them aside, or commit them on their own branch, and run the checkout again (nothing was written)
```

Every conflicting path is named, not only the first. Nothing is written, no marker is set, and `commit`
keeps working. `--patch-materialize-delete` likewise refuses, naming each file, when a file it would
delete has changed, in content or in its executable bit. See [troubleshooting](../../guide/troubleshooting.md) for the one case that still leaves a
worktree part-written.

Snapshot materialization writes only validated regular files. Patch replay and materialization are
`--patch-plan`, `--patch-materialize`, and `--patch-materialize-delete`; a history holding an operation
replay does not apply (a symlink) fails them. For the shared path and
worktree safety boundary, see the [path and worktree safety](../path-safety.md) reference.

### Snapshot Checkout Planning

`prikk checkout --snapshot-plan` is the read-only snapshot checkout plan:

```sh
prikk checkout --snapshot-plan [path] [--ref <ref|block-id>]
```

validates the current ref, target block, snapshot blob, and snapshot manifest paths. It does
not write the worktree. A target that is not a checkpoint (a ref's first block, and every 64th block after
it) carries no snapshot, and the plan refuses, naming `checkout --patch-plan`, which replays without one.

The path rules are deliberately conservative. They reject:

- absolute paths
- `.` and `..` components
- empty components
- backslashes and colon characters
- control characters
- Windows reserved names such as `CON`, `NUL`, `COM1`, and `LPT1`
- characters the path rules refuse (controls, noncharacters, ZWJ and ZWNJ, bidirectional controls, other invisible format characters); a non-ASCII name itself is accepted at repository format 8
- duplicate paths and case-insensitive collisions

Use `prikk checkout --snapshot-materialize` to write validated snapshot files, and
[`--patch-plan`](read.md#checkout-planning) to replay without a snapshot. For exact validator rules, see
[path and worktree safety](../path-safety.md).

### Snapshot Materialization

`prikk checkout --snapshot-materialize` writes the worktree from a block's snapshot:

```sh
prikk checkout --snapshot-materialize [path] [--ref REF]
```

The command writes files only from a validated snapshot manifest. It does not apply patch algebra and
does not remove extra files. Before writing anything it checks every file it would write: an existing
file with different content (or with a mode no state this worktree holds records), a non-file at a path, a symlink target or a symlinked
parent directory is a
conflict, and any conflict refuses the whole checkout with every such path named and nothing written (see
[checkout](read.md#a-refused-checkout-writes-nothing)). So snapshot checkout cannot be used to write
outside the repository worktree.

#### A snapshot worktree is provisional until `prikk verify`

A snapshot proves only that its files match the state root its block signs. It does not prove that
replaying the history before that block produces the same files: only replay proves that, and only
`prikk verify` replays the whole repository. So a worktree written from a snapshot is **provisional**.

- **The marker.** Before its first write, `checkout --snapshot-materialize` records the ref and the
  snapshot's block in `.prikk/worktree.provisional`. A crash after that point leaves the marker set.
- **The derivation gate.** While the marker is set, every command that would turn the worktree, or the
  repository's current state, into history refuses as a precondition and names the route:
  `commit`, `mv`, `seal`, `merge`, `sync accept`, `sync seal`, `rollback-draft --append-inverse` and
  `branch switch`. Reading commands, `checkout --patch-*`, `tag create`, `branch create`/`close`,
  `trust` and `bundle` stay available.
- **Clearing it.** Run `prikk verify`. The marker clears when verify finds nothing about objects, the
  WAL, refs or block state. A publication-trust finding alone does not keep it: who signed a block says
  nothing about whether replay reproduces the snapshot. A materialization that runs while `verify` is
  running keeps its marker, and verify says so.
- **When no marker is written.** If this repository has already confirmed the block's state by replay
  **and an adopted maintainer signed the block**, the snapshot's files are exactly what replay gives, so
  `--snapshot-materialize` writes no marker and prints `provisional: no`. Otherwise it prints
  `provisional: yes` and the marker applies. A block is confirmed when `seal`, `merge` or `sync seal`
  sealed it or replayed it as part of its parent history, or when `prikk verify` replay-verified it.
  Receiving a block (`bundle import`, `sync accept`) never confirms it. "Adopted" means a signature by a key
  in `prikk trust maintainer list` that verifies: a block signed by a key this repository has not adopted is
  provisional however the record came to list it. If a *recorded* block's manifest fails validation, or its
  signature does not verify against an adopted key, the command also says so on stderr, naming the block.
- **The record.** Those confirmed block ids live in `.prikk/cache/replay-verified-blocks.v1`. It is a
  cache, never authoritative, and **never enough by itself**: a damaged, truncated or other-version file reads
  as empty, deleting it is always safe, and a line written into it by hand makes no snapshot trusted, because a
  block must also carry a verifying signature by an adopted key. Without it, every snapshot materialization is
  provisional and every worktree write replays from genesis, until `seal` or `verify` records the blocks again.
  `verify` adds every block its own replay confirmed to this record regardless of what else that run found —
  even a run that exits `1` on a publication-trust failure still records what it replayed. So adopting the
  maintainer key afterward is enough on its own: the record already has the block, the adopted-key check beside
  it is re-evaluated fresh every time rather than frozen into what was recorded, and no second `verify` run is
  needed before the checkpoint becomes usable. The record is keyed to the repository's own relative layout, not
  to an absolute path, so moving the repository's directory leaves it intact. A fresh receive or a freshly
  restored repository has simply never had `seal` or `verify` run against it locally, so the file starts empty
  rather than resetting — neither operation clears it.
- **Where it shows.** `prikk status` prints `provisional worktree: materialized from the snapshot of
  <block> on <ref>; not replay-verified — run prikk verify`, `status --format json` carries
  `provisional_worktree`, and `prikk doctor` lists `PRIKK-DOCTOR-PROVISIONAL-WORKTREE`.

#### Reports that start at a snapshot

`checkout --patch-plan` (prose and `--format json`, including `--content-path`),
`checkout --patch-delete-plan` and `bundle preview` only read, so they may start at the nearest valid
snapshot on the ref's history instead of genesis. Their output is byte-identical
either way: the file manifest comes from the snapshot, and everything about history — patch and
operation counts, `coverage`, files history deleted — is still computed over the whole chain. A snapshot
that fails validation is never used: the report replays from genesis, prints the same output, exits `0`,
and adds one line on stderr naming the block and `prikk verify`.

Commands that write the worktree — `checkout --patch-materialize`, `--patch-materialize-delete` and
`branch switch` — start at a snapshot only when its block is in the record above, carries a maintainer
signature by an adopted key that verifies, is at most 63 blocks back from the tip, and the snapshot passes
validation; otherwise they replay the whole history. A received block's snapshot is never a starting
point for a worktree write. The written files are identical either way. `rollback-preview` always
replays the whole history.

The path validator remains conservative: a path with a character the decode table refuses (a control character, a noncharacter, ZWJ and similar invisible or bidirectional characters) is
rejected, and so are paths targeting `.prikk/`; non-ASCII names are accepted at repository format 8. For the exact validator and
write-safety caveats, see [path and worktree safety](../path-safety.md).

### Supported Patch Replay Planning

Read-only patch replay handles a conservative operation subset, including arbitrary-span text edits.

The command is:

```sh
prikk checkout --patch-plan [path] [--ref <ref|block-id>]
```

It walks the single-parent block chain from oldest to newest (past a `Merge` block it follows the
mainline parent: the merge block carries the patches it adopted, so a merged history replays), loads any
snapshot Blob attached to a block, and applies supported Patch operations in block patch order.

Supported operations:

- `CreateFile`
- `DeleteNode`
- `EditText` for deterministic content-anchored arbitrary spans
- `ReplaceBinary` (DC-73)
- `ChangePerm` (DC-73)
- `RenamePath`, authored by `commit` from a `prikk mv` declaration; one patch's consecutive renames
  replay as one batch

These still fail the plan clearly:

- `CreateSymlink` — not a node-model gap: symlink authoring is refused outright
- a chain the walk cannot follow: a block that is not a `Merge` and has several parents, or a `Merge` with no valid mainline parent

This command does not write the worktree. It only proves that the current sealed history can be
replayed into an in-memory snapshot manifest using the operations above.

#### Content at a point (RFC 143)

The replay above already reconstructs every file's bytes internally, then discards them once the
plan is proven. `--format json` exposes those bytes instead, for exactly the paths you name:

```sh
prikk checkout --patch-plan --format json --content-path <repo-relative path> [--ref <ref|block-id>]
```

`--content-path` is repeatable and required for `--format json` to report anything — there is no
whole-tree default. A requested path that never resolved in the replay degrades to `not_found`
(not an error); an unsupported operation anywhere in the walked chain still fails the whole call,
never folds into a partial-but-successful response. A bare `--format json` with no `--content-path`
reports metadata only — an empty `content` and `not_found`, a populated `coverage` — since there is
nothing to scope content to and nothing to guess at.

`patch-plan-content-v1`'s `coverage` field is not a completeness promise: it names which
operation kinds this specific replay actually applied (`create-file`, `delete-node`, `edit-text`,
`replace-binary`, `change-perm`, `rename-path`) and that the walk was `single-parent` — the same
conservative subset [`--patch-plan` supports above](#supported-patch-replay-planning), not a claim that
every operation kind in history is covered. `CreateSymlink` fails the call outright, exactly as it
fails the read-only replay itself.

Binary content is never emitted as bytes: a `BinaryFile` node reports its current blob id and
declared size only. A path that a snapshot seeded but the replayed chain never subsequently touched
has no way to know its own text-vs-binary kind — snapshots carry no kind field — so it reports as
`opaque` (size only) rather than guessing.

This surface lets another tool compare two replayed points with its own comparison semantics;
[`prikk diff`](read.md#diff) is prikk's own comparison. See [`show`](read.md#show) for the sibling case: one block or patch's own recorded content, no replay
needed for path-addressed operations.

### Supported Patch Materialization

`prikk checkout --patch-materialize` writes the supported patch replay result into the worktree:

```sh
prikk checkout --patch-materialize [path] [--ref REF]
```

This command reuses the read-only replay support from `checkout --patch-plan` and writes the
resulting file manifest into the worktree through a conservative, mode-aware materializer. It is a
separate code path from snapshot checkout's materializer (DC-73): the replayed manifest carries mode
bits derived from `CreateFile`/`ChangePerm` history, which the snapshot-blob wire format does not
encode, so the two are deliberately not unified.

Deletion-aware materialization is a separate opt-in command:

```sh
prikk checkout --patch-materialize-delete [path] [--ref REF]
```

The operations it applies are the ones [`--patch-plan` supports](read.md#supported-patch-replay-planning). What it does with them:
a `ChangePerm` writes the mode bit, not only the content; a `RenamePath` (RFC 144 increment 1) writes the node's content at its new path, and a rename in one
patch that swaps two files is applied as one step.

Safety boundaries:

- Existing files with identical bytes and mode are left unchanged.
- Existing files with different bytes are refused.
- Existing files with identical bytes but a different mode have their executable bit corrected in place where the old mode is one the
  worktree's record or the current branch holds for that path. Any other difference in the executable bit is your change and is refused.
  **A writer never widens what you narrowed:** a file whose executable bit is already right is not touched, and one that is
  corrected keeps its other permission bits (`0600` becomes `0700` where the bit is added, and `0640` becomes `0750`; the bit is added only where
  the class can read the file).
- `--patch-materialize` never deletes files.
- `--patch-materialize-delete` deletes only files explicitly removed by replayed `DeleteNode` operations.
- Deletion is refused unless the current worktree bytes still match the old Blob precondition, and the executable bit the deletion's
  precondition names.
- Extra untracked files are never deleted.
- Symlinked parents, symlink targets, non-file targets, and `.prikk/` metadata paths remain refused.
- Neither mode removes a renamed file's *old* path from the worktree: `--patch-materialize` never deletes,
  and `--patch-materialize-delete` removes only files a `DeleteNode` removed.
- Neither mode leaves behind a file of the worktree's recorded tree that the ref does not have, a renamed file's old path included: it
  [refuses before its first write](read.md#a-checkout-leaves-no-file-of-another-tree-behind), naming the files and a way on.
- Replay applies no symlink operation. `commit` refuses a symlink outright, so there is nothing in
  ordinary history for materialization to act on (DC-73).

For moving the worktree to another branch, [`prikk branch switch`](../commands.md) removes the
files the branch does not have; `--patch-materialize` does not. For the shared write-safety boundary and its
race caveats, see [path and worktree safety](../path-safety.md).

#### Deletion: the plan

`prikk checkout --patch-delete-plan` is the deletion plan for the supported patch replay result (the plan, which writes nothing; `--patch-materialize-delete`, above, is what carries it out):

```sh
prikk checkout --patch-delete-plan [path] [--ref <ref|block-id>]
```

`--patch-materialize-delete` is the opt-in materialization mode that removes eligible files:

```sh
prikk checkout --patch-materialize-delete [path] [--ref REF]
```

Deletion is intentionally narrow. Prikk deletes only files that the replayed patch chain removed
with a `DeleteNode` operation. Before removing a worktree file, Prikk checks that the current file
bytes still match the operation's old Blob precondition, and that its executable bit is the one that precondition names. The
plan lists a file that fails either check as `refused:`, counts it under `deletion conflicts`, and exits `1`. Here `a.txt` has other
bytes than the deleted file had, and `run.sh` is not executable where the deleted file was:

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

Safety boundaries:

- Arbitrary untracked files are never deleted.
- Modified deleted files are refused.
- Symlink targets and non-file targets are refused.
- Nothing else is pruned: a file no `DeleteNode` removed stays.
- The replay this plan reads applies text edits, renames and mode changes, as `--patch-materialize` does,
  but only a `DeleteNode` makes a file eligible for deletion: a renamed file's old path is never deleted.
- A history holding an operation replay does not apply (a symlink) fails the plan.

For exact deletion and materialization safety boundaries, see
[path and worktree safety](../path-safety.md).

**What a writing checkout checks under that lock.** Without `--ref`, it reads the current branch after it has the lock, so it writes
the branch that is current when it writes. And it refuses before its first write where it would leave a file of the worktree's recorded tree
(with no record, the current branch's) that its ref does not have: ``refusing to materialize: <ref> does not have <n> file(s) this worktree was last written with, …``, naming the
files, `prikk branch switch <ref>` or `--patch-materialize-delete` where either removes them, and moving them aside
([checkout](read.md#a-checkout-leaves-no-file-of-another-tree-behind)).

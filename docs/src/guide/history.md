# History Inspection

PR-014 added a small read-only history view for early sealed repositories. PR-030 extends that view with rollback block classification.

```sh
prikk log [path] [--limit N] [--ref REF] [--after BLOCK-ID] [--paths] [--format json]
```

The command follows the current `RefState` chain from newest to oldest and validates that each entry resolves to a persisted Block object.

`--ref` takes any published ref, not only a branch. A tag ref resolves through its tag object to the
Block that object names — so `prikk log --ref tags/v1` reports the tagged Block, which need not be
the branch tip. `--ref` does not take a bare block id: a block can have more than one parent, so `log`
has no single next entry to follow, and it refuses (``<id> is a block id; `log` does not show history
ending at a block …``, exit `1`) instead of printing an empty history. A value that is neither a ref
name nor a block id refuses too (`invalid name: … is not a point this command reads`). `prikk show`,
`tree` and `cat` read a block.

For each entry, the CLI reports:

- the target Block ID;
- RefState ID and update sequence;
- Block kind;
- parent and Patch counts;
- rollback block classification;
- rollback-marked Patch count;
- required attestation count;
- **`recognized by <key id> (<outcome>)`, one line per held recognition claim that recognizes the block** (0.60.0; none when no claim does);
- previous RefState ID.

Nothing in that list is a time: signatures and RefUpdates have a `created_at` field, every current writer sets it to 0, and so no block, patch or ref record carries one. The entries are ordered by update sequence, not by date.

**`--format json`** (`log-report-v1`) carries the same facts per block, plus two fields added in 0.57.0,
additive within the version (a consumer written against the older field set reads these documents
unchanged):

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

**`recognized by` (0.60.0): who first sealed a block.** A block that came in through `sync` has a recognition claim in the repository's claim container, signed by the
maintainer who recognized it first. `log` and `show <block>` print one `recognized by <key id> (<outcome>)` line for each held claim that recognizes the block, and
`--format json` has `recognized_by[]` on each block (and on `show`'s document): `{claim_id, signature: {outcome, key_id}}`, the shape `extract`'s `chain[].other_candidates[]`
ships, **always present and empty when no claim recognizes the block**. `outcome` is `sound` (the key is adopted here and the signature verifies), `unverifiable` (the key
is not adopted here: not checked, not a failure) or `invalid` (the signature does not verify against an adopted key, or is absent); the set is open. **One claim on every
honest path; several when the container holds more than one claim for the same block** (the case `extract --claim` refuses by name), which is why the field is an array and
never a single value or `null`. No claim format changed: the container already held them. It costs one Ed25519 verification for each claim of a listed block: **a 2,000-block
listing took 39 to 40 ms with no claim container (the same as before) and 99 to 100 ms with a sound claim for every block** (release build, tmpfs, three samples each); a
listing of 20 blocks over the same 2,000 claims took 8 to 9 ms.

**`--limit` and `truncated` (0.60.0).** `log` lists at most `--limit` blocks (20 by default). `--format json` says whether it stopped short: **`truncated` is
`true` exactly when the ref's history holds more blocks than were listed** (a history of exactly `--limit` blocks is `false`; `--limit 0` on any history with a
block is `true`). The text form prints no such line.

**`--paths` (0.60.0): the paths each block touched, from one replay.** `prikk log --paths` adds to each listed block the operations of its patches, as `kind` and
`paths` and **no content**, the same `kind` and `paths` `prikk show <block>` prints for them (a test holds the two equal on a history with every kind of
operation and a merge). In text, one `operation <patch id>: <kind>: <path>[ -> <path>]` line per operation below the block's other lines; in JSON, `blocks[].operations[]`,
`{patch_id, kind, paths}`. A tool that indexes a history by path asks once, for the whole of it, where it would otherwise ask `show` once per block.

- **What it costs.** One replay for the whole listing, not one per block: the first listed block's starting state is derived once, and each next block starts from
  the state the last one left. **Measured on a release build, on tmpfs, over 2,000 blocks of one-line edits: 52 to 74 ms over eleven runs of `log --limit 2000 --paths --format json` (the quiet ones 52 to 55 ms;
  the machine was busy with another build for the slower ones), against 37 ms for the same listing without `--paths`** (a `show` of one block of that history takes 2 to 9 ms, so a tool that asks per block pays that 2,000 times).
- **A block with no single starting state has no `operations`:** a block with more than one parent and no mainline has no state "before it" to resolve against, `show` refuses it
  too, and its `kind` says why. The key is absent for it, never `null`. Without `--paths`, no block has the key and the output is the output `log` always gave (the JSON gains
  `truncated`).
- **It reads a ref this repository published.** On a received ref (`remotes/…`) it refuses, and names what works there: `prikk show <block>`, per block.

**`--after <block-id>` (0.60.0): only what is new.** `prikk log --after <block-id>` lists the blocks **after** the named one, newest first, up to the ref's tip, and
does not list the named block. A tool that keeps an index and its head asks for the blocks after the head, puts them in front, and keeps the newest as its head. With
`--paths`, the walk starts from the named block's state (its nearest checkpoint), not from the root, so an increment costs what one derivation of that state costs
(14 to 19 ms for 1, 10 or 100 new blocks on the 2,000-block history above) and not the history's length. `truncated` is then about the range after the named block.
A test holds that an index built from the root and one built increment by increment are the same list.

- **A block this repository does not hold, or an object that is not a block** (a patch id, a RefState id; the message says which kind), is refused as `point-not-found`, as in every reader.
- **A block the ref's own listing does not contain** is refused as **`not-an-ancestor`**: a block of another branch, or one that is in the ref's history only as a
  parent of a merge (that is a different answer to "is it in the history", and the message says which). **The message names the way on: `prikk log --ref <ref> --paths`,
  without `--after`, builds the index from the root.** **On a tag ref** (`tags/…`), which names one block and has no range of entries, an ancestor of that block gets the sentence that says so (the id stays `not-an-ancestor`).
- **A received ref** (`remotes/…`) is refused, as it is for `--paths`.
- **Without `--after`, `log` is unchanged.**

A Block is classified as a rollback Block when it references at least one Patch envelope carrying the current development rollback marker and that Patch payload decodes under the supported replay subset.

History inspection does not yet perform full block-DAG traversal, path-aware history queries, rollback authorization checks, or patch algebra.

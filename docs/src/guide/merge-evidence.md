# Merge Evidence

`prikk merge-evidence` prints the read-only merge/conflict evidence for two explicit sides from a
baseline (given, or the newest block both sides reach).

For the current concepts behind operation ordering, commutation, confluence, evidence outcomes,
reason codes, and proof phases, see
[Patch Algebra and Merge Evidence](../reference/patch-algebra.md).

For the planning classification layer over the same explicit-input evidence, see
[Merge Plan](merge-plan.md). Neither command executes a merge — for that, see
[Merge](merge.md), which reuses this same evidence to decide whether to seal.

```sh
prikk merge-evidence \
  [--baseline-block BLOCK] \
  (--left-block BLOCK | --left-ref REF) \
  (--right-block BLOCK | --right-ref REF) \
  [path]
```

The command derives the single-parent candidate sequences from a sealed baseline (given, or the newest block both sides reach) to two
explicit left/right targets, runs the read-only merge/conflict evidence analysis, and prints the
resulting report.

Selector rules:

- `--baseline-block` is optional. Left out, the command uses the newest block both sides reach and says so on the `baseline block:` line (`baseline block: <block-id>, the newest block both branches reach`). It refuses, before anything is written, when the two sides share no block. When they share **more than one newest block** (two merges of the same lines, each way: a criss-cross history), since 0.69.0 it tries each in block id order and uses the first from which the proof goes through, saying so (`baseline block: <block-id>, one of N newest blocks both branches reach: the merge is proven from this one (K tried, in block id order)`); the patches both sides hold since that block are part of the baseline the proof starts from, applied once, and a `shared patches: N, held by both branches since the baseline` line says how many. When the proof goes through from none of the N it refuses as `merge-base-ambiguous` (`refusal-v1`), saying so with the count tried, naming no block, and naming the way on today (`prikk diff`, `prikk extract`); with one newest block a failing proof keeps its own id. Given, it names the sealed baseline block, and nothing is different.
- Each side must choose exactly one selector: `--left-block` or `--left-ref`, and `--right-block`
  or `--right-ref`.
- A `--left-ref`/`--right-ref` value may name a received ref (`remotes/<name>`, DC-85), previewing
  evidence against imported history exactly as it would for a local branch. This is read-only, so a
  preview can name a `remotes/` ref on either side even though `prikk merge` itself never accepts one
  as `--into` — the preview does not claim the plan it shows is executable as-is.
- The optional positional argument is the repository root, as with other commands. It is not a path
  filter.

The command is read-only. It does not execute merges, publish merge commits, write
refs or WAL records, materialize worktree conflicts, or persist proof/witness objects.

## Output

Output is text-only (`--format` is refused as an unknown argument) and intended for human diagnostics.
It is not a durable machine-readable schema; [`merge-plan --format json`](merge-plan.md) is.

```text
merge evidence
baseline block: <block-id>
left selector: ref heads/topic-a
left target block: <block-id>
left operations: 3
right selector: block <block-id>
right target block: <block-id>
right operations: 2
outcome: Conflict
reason: pair_conflict
items: 1 displayed of 1

cross:
  left[0] op_seq=1 ChangePerm
  right[0] op_seq=1 ChangePerm
  outcome: Conflict
  reason: pair_conflict
  phase: classification
note: read-only evidence; no merge commit, ref update, WAL write, or worktree change was performed
```

Reading the output:

- both sides show the submitted selector text and the resolved target block identity;
- left and right operation counts are shown separately;
- the full-report `outcome` and `reason` are shown before item details, and are computed over the
  full candidate sequences;
- `items: N displayed of N` reports the displayed and total item counts (always equal: nothing is
  filtered);
- an operation line names the path of a path-addressed operation (a create, a delete, a rename); a
  node-addressed one (`EditText`, `ChangePerm`, `ReplaceBinary`) prints its kind only;
- cross-side items render as a `cross:` block with separate `left[...]` and `right[...]` operation
  lines, rather than an ambiguous one-line form;
- when a side changes one file more than once (any mix of edits, permission changes and binary
  replacements, optionally ending in a delete, or a new text file followed by edits), the evidence judges
  that run by its net effect from the baseline, and uses it only when replaying it reproduces the side
  exactly. An operation line for such a run names its first operation and adds
  `folded-through=left[N] op_seq=M` for its last; a run whose net effect is a mode change and an edit
  shows both operations with the same range. Indices and counts are always those of the original
  sequence;
- report-level items render as `report:` without a fake operation label;
- outcome and reason-code names are those of the [evidence vocabulary](../reference/patch-algebra.md), exactly;
- a `RenamePath` operand's line also carries `asserted-by=<key-id>` — the patch's AUTHOR signature
  key id. This is structural, not a rendering choice: the underlying read type cannot represent a
  rename without its asserting signer, so a patch whose AUTHOR signature is missing fails the
  command rather than showing a rename with no signer.

Privacy: the output never includes raw text spans, replacement text, blob bytes, absolute host paths,
`.prikk` private paths, signer secrets, key material, or arbitrary object debug dumps. Displayed paths
are repository-relative.

## Exit Status

| Condition | Exit |
|---|---:|
| Valid request and an evidence report was produced, for any outcome | 0 |
| Invalid CLI arguments, missing selectors, or ambiguous selectors | 2 |
| Selector, ancestry, object, or ref failure prevents building the report | 1 |
| Unexpected internal error | 1 |

Process success is independent of the evidence outcome: a produced report exits `0` even when the
outcome is `Conflict`.

## What `merge-evidence` Does Not Do

**[`prikk merge`](merge.md) executes confluent merges**; this command stays read-only. It does not resolve
conflicts, judge more than two sides, filter by path, store its proof or witnesses,
or print JSON. None of these is scheduled.

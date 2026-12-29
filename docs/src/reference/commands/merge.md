# Commands: Merge

## `merge-plan`

`prikk merge-plan` is a read-only planning classification over the [merge evidence](merge.md#merge-evidence)
report. It says what Prikk can prove about the selected explicit inputs; it does not execute or prepare a
merge commit — [`prikk merge`](../../guide/merge.md) does that.

For the current concepts behind evidence outcomes, reason codes, proof phases, and the
`ConfluentSubset` mapping, see
[Patch Algebra and Merge Evidence](../patch-algebra.md).

```sh
prikk merge-plan \
  [--baseline-block BLOCK] \
  (--left-block BLOCK | --left-ref REF) \
  (--right-block BLOCK | --right-ref REF) \
  [--format json] [path]
```

Selector rules:

- `--baseline-block` is optional. Left out, the command uses the newest block both sides reach and says so on the `baseline block:` line (`baseline block: <block-id>, the newest block both branches reach`). It refuses, before anything is written, when the two sides share no block. When they share **more than one newest block** (a criss-cross history), since 0.69.0 it tries each in block id order and uses the first from which the proof goes through, saying so (`baseline block: <block-id>, one of N newest blocks both branches reach: the merge is proven from this one (K tried, in block id order)`), and a `shared patches: N, held by both branches since the baseline` line says how many patches both sides hold since it; from none of them it refuses as `merge-base-ambiguous`. [Merge](../../guide/merge.md) explains the criss-cross rules once, with the way on. Given, it names the sealed baseline block, and nothing is different.
- Each side must choose exactly one selector: `--left-block` or `--left-ref`, and `--right-block`
  or `--right-ref`.
- A ref selector resolves through the current local branch target block, or, for a `remotes/<name>`
  value (DC-85), through the received ref it names — read-only, so either side may preview a received
  ref even though `prikk merge` itself never accepts one as `--into`.
- The optional positional argument is the repository root. It is not a path filter.

The command is read-only. It does not execute merges, publish merge commits, write
objects, refs or WAL records, materialize worktree conflicts, or persist proof/witness/plan objects.

### Output

The text is intended for human planning diagnostics; **`--format json` is the machine-readable form, `merge-plan-v1`** (see the [JSON reference](../json.md#merge-plan-v1), which has its field table and the text-to-JSON mapping). `merge-evidence` has no JSON form and stays text.

The plan of two branches that each changed the same line of one file (each block id is cut to eight characters and `…`):

```text
merge plan
baseline block: cc05a0c4…, the newest block both branches reach
left selector: ref heads/main
left target block: 34f7b262…
left operations: 1
right selector: ref heads/topic
right target block: ded26b64…
right operations: 1
status: BlockedConflict
evidence outcome: Conflict
reason: pair_conflict
action: inspect evidence; conflict resolution is not implemented
items: 1 displayed of 1

cross:
  left[0] op_seq=1 EditText
  right[0] op_seq=1 EditText
  outcome: Conflict
  reason: pair_conflict
  phase: classification
note: read-only plan; no merge commit, ref update, WAL write, object write, or worktree change was performed
```

The item lines are those of [`merge-evidence`](merge.md#output-1), the `evidence-scope:` line of an item with missing or unusable evidence included.

Plan status maps the underlying evidence outcome to a non-executable classification:

| Evidence outcome | Plan status |
|---|---|
| `Confluent` | `ConfluentSubset` |
| `Conflict` | `BlockedConflict` |
| `OrderedDependency` | `BlockedOrderedDependency` |
| `Unsupported` | `BlockedUnsupported` |
| `Deferred` | `BlockedDeferred` |
| `NotConfluent` | `BlockedNotConfluent` |
| `EvidenceFailure` | `BlockedEvidenceFailure` |
| `InvalidCandidate` | `BlockedInvalidCandidate` |

**`--format json`** says the same with closed kebab ids: `status` is `blocked-conflict` where the text says `BlockedConflict`, `outcome` is `conflict` where it says `Conflict`, and `action` is a closed id (`inspect-conflict`) beside `action_message`, **prikk's own sentence** for the next step (the text's `action:` line: show it, do not paraphrase it, and do not branch on its wording). A plan of a ref against itself reads:

```json
{
  "schema_version": "merge-plan-v1",
  "baseline_block_id": "2d94fd66…",
  "left": {"selector": "ref heads/main", "target_block_id": "2d94fd66…", "operation_count": 0},
  "right": {"selector": "ref heads/main", "target_block_id": "2d94fd66…", "operation_count": 0},
  "status": "confluent-subset",
  "outcome": "confluent",
  "reason": "proven_confluent",
  "action": "review-then-merge",
  "action_message": "nothing to merge: the right side holds no patch the left lacks since the baseline, so a merge of it into the left has nothing to adopt",
  "items": [
    {"side": "report", "operation": null, "peer_operation": null, "outcome": "confluent", "reason_code": "proven_confluent", "proof_phase": "final-state-comparison", "evidence_scope": null, "witness_kind": null, "witness_path": null, "witness_node_id": null}
  ]
}
```

A conflict's `cross` item carries both operations (`operation` and `peer_operation`, each `{index, op_seq, kind, path, asserted_by, folded_through}`) and `witness_kind`, the specific reason the pair conflicts, which the text does not print. A refusal is `refusal-v1`, and nothing is written either way.

`ConfluentSubset` means the selected candidates are proven confluent only for the currently supported
operation subset. It is not a whole-merge guarantee and does not mean the merge can be made: that is `prikk merge`.

### Exit Status

| Condition | Exit |
|---|---:|
| Valid request and a merge plan was produced, for any plan status | 0 |
| Invalid CLI arguments, missing selectors, or ambiguous selectors | 2 |
| Selector, ancestry, object, or ref failure prevents identifying the requested inputs | 1 |
| Unexpected internal error | 1 |

Process success is independent of plan status: a produced `BlockedConflict` plan exits `0`.

### What `merge-plan` Does Not Do

It does not resolve conflicts (neither does [`prikk merge`](../../guide/merge.md), which executes confluent merges
only), draft a merge in the active WAL, write conflicts into the worktree, filter by
path, or store its proof, witnesses or plan. None of these is scheduled.

## `merge-evidence`

`prikk merge-evidence` prints the read-only merge/conflict evidence for two explicit sides from a
baseline (given, or the newest block both sides reach).

For the current concepts behind operation ordering, commutation, confluence, evidence outcomes,
reason codes, and proof phases, see
[Patch Algebra and Merge Evidence](../patch-algebra.md).

For the planning classification layer over the same explicit-input evidence, see
[Merge Plan](merge.md#merge-plan). Neither command executes a merge — for that, see
[Merge](../../guide/merge.md), which reuses this same evidence to decide whether to seal.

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

- `--baseline-block` is optional. Left out, the command uses the newest block both sides reach and says so on the `baseline block:` line (`baseline block: <block-id>, the newest block both branches reach`). It refuses, before anything is written, when the two sides share no block. When they share **more than one newest block** (a criss-cross history), since 0.69.0 it tries each in block id order and uses the first from which the proof goes through, saying so (`baseline block: <block-id>, one of N newest blocks both branches reach: the merge is proven from this one (K tried, in block id order)`), and a `shared patches: N, held by both branches since the baseline` line says how many patches both sides hold since it; from none of them it refuses as `merge-base-ambiguous`. [Merge](../../guide/merge.md) explains the criss-cross rules once, with the way on. Given, it names the sealed baseline block, and nothing is different.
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

### Output

Output is text-only (`--format` is refused as an unknown argument) and intended for human diagnostics.
It is not a durable machine-readable schema; [`merge-plan --format json`](merge.md#merge-plan) is.

```text
merge evidence
baseline block: <block-id>, the newest block both branches reach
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
  `folded-through=left[N] op_seq=M` for its last (a run of an edit and a mode change is named by whichever
  came first). Indices and counts are always those of the original
  sequence;
- report-level items render as `report:` without a fake operation label;
- an item whose evidence was missing or unusable, or whose operation is not well formed, ends with
  `evidence-scope: <scope>`, one of `sealed-baseline`, `sealed-candidate` and `unsealed-candidate`; no other item has the line;
- outcome and reason-code names are those of the [evidence vocabulary](../patch-algebra.md), exactly;
- a `RenamePath` operand's line also carries `asserted-by=<key-id>` — the patch's AUTHOR signature
  key id. This is structural, not a rendering choice: the underlying read type cannot represent a
  rename without its asserting signer, so a patch whose AUTHOR signature is missing fails the
  command rather than showing a rename with no signer.

Privacy: the output never includes raw text spans, replacement text, blob bytes, absolute host paths,
`.prikk` private paths, signer secrets, key material, or arbitrary object debug dumps. Displayed paths
are repository-relative.

### Exit Status

| Condition | Exit |
|---|---:|
| Valid request and an evidence report was produced, for any outcome | 0 |
| Invalid CLI arguments, missing selectors, or ambiguous selectors | 2 |
| Selector, ancestry, object, or ref failure prevents building the report | 1 |
| Unexpected internal error | 1 |

Process success is independent of the evidence outcome: a produced report exits `0` even when the
outcome is `Conflict`.

### What `merge-evidence` Does Not Do

**[`prikk merge`](../../guide/merge.md) executes confluent merges**; this command stays read-only. It does not resolve
conflicts, judge more than two sides, filter by path, store its proof or witnesses,
or print JSON. None of these is scheduled.

## `merge`

See [Merging](../../guide/merge.md).

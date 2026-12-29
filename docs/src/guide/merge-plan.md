# Merge Plan

`prikk merge-plan` is a read-only planning classification over the [merge evidence](merge-evidence.md)
report. It says what Prikk can prove about the selected explicit inputs; it does not execute or prepare a
merge commit — [`prikk merge`](merge.md) does that.

For the current concepts behind evidence outcomes, reason codes, proof phases, and the
`ConfluentSubset` mapping, see
[Patch Algebra and Merge Evidence](../reference/patch-algebra.md).

```sh
prikk merge-plan \
  [--baseline-block BLOCK] \
  (--left-block BLOCK | --left-ref REF) \
  (--right-block BLOCK | --right-ref REF) \
  [--format json] [path]
```

Selector rules:

- `--baseline-block` is optional. Left out, the command uses the newest block both sides reach and says so on the `baseline block:` line (`baseline block: <block-id>, the newest block both branches reach`). It refuses, before anything is written, when the two sides share no block. When they share **more than one newest block** (a criss-cross history), since 0.69.0 it tries each in block id order and uses the first from which the proof goes through, saying so (`baseline block: <block-id>, one of N newest blocks both branches reach: the merge is proven from this one (K tried, in block id order)`), and a `shared patches: N, held by both branches since the baseline` line says how many patches both sides hold since it; from none of them it refuses as `merge-base-ambiguous`. [Merge](merge.md) explains the criss-cross rules once, with the way on. Given, it names the sealed baseline block, and nothing is different.
- Each side must choose exactly one selector: `--left-block` or `--left-ref`, and `--right-block`
  or `--right-ref`.
- A ref selector resolves through the current local branch target block, or, for a `remotes/<name>`
  value (DC-85), through the received ref it names — read-only, so either side may preview a received
  ref even though `prikk merge` itself never accepts one as `--into`.
- The optional positional argument is the repository root. It is not a path filter.

The command is read-only. It does not execute merges, publish merge commits, write
objects, refs or WAL records, materialize worktree conflicts, or persist proof/witness/plan objects.

## Output

The text is intended for human planning diagnostics; **`--format json` is the machine-readable form, `merge-plan-v1`** (see the [JSON reference](../reference/json.md#merge-plan-v1), which has its field table and the text-to-JSON mapping). `merge-evidence` has no JSON form and stays text.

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

The item lines are those of [`merge-evidence`](merge-evidence.md#output), the `evidence-scope:` line of an item with missing or unusable evidence included.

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

## Exit Status

| Condition | Exit |
|---|---:|
| Valid request and a merge plan was produced, for any plan status | 0 |
| Invalid CLI arguments, missing selectors, or ambiguous selectors | 2 |
| Selector, ancestry, object, or ref failure prevents identifying the requested inputs | 1 |
| Unexpected internal error | 1 |

Process success is independent of plan status: a produced `BlockedConflict` plan exits `0`.

## What `merge-plan` Does Not Do

It does not resolve conflicts (neither does [`prikk merge`](merge.md), which executes confluent merges
only), draft a merge in the active WAL, write conflicts into the worktree, filter by
path, or store its proof, witnesses or plan. None of these is scheduled.

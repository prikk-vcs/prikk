# Merge Plan

DC-25 (0.17.0) adds `prikk merge-plan`, a read-only planning classification over the
existing [merge evidence](merge-evidence.md) report. It answers what Prikk can say about the selected
explicit inputs today; it does not execute or prepare a merge commit.

For the current concepts behind evidence outcomes, reason codes, proof phases, and the
`ConfluentSubset` mapping, see
[Patch Algebra and Merge Evidence](../reference/patch-algebra.md).

```sh
prikk merge-plan \
  --baseline-block BLOCK \
  (--left-block BLOCK | --left-ref REF) \
  (--right-block BLOCK | --right-ref REF) \
  [--format json] [path]
```

Selector rules:

- `--baseline-block` is required and names the sealed baseline block.
- Each side must choose exactly one selector: `--left-block` or `--left-ref`, and `--right-block`
  or `--right-ref`.
- A ref selector resolves through the current local branch target block, or, for a `remotes/<name>`
  value (DC-85), through the received ref it names — read-only, so either side may preview a received
  ref even though `prikk merge` itself never accepts one as `--into`.
- The optional positional argument is the repository root. It is not a path filter.

The command is read-only. It does not infer merge bases, execute merges, publish merge commits, write
objects, refs or WAL records, materialize worktree conflicts, or persist proof/witness/plan objects.

## Output

The text is intended for human planning diagnostics; **`--format json` (0.60.0) is the machine-readable form, `merge-plan-v1`** (see the [JSON reference](../reference/json.md#merge-plan-v1), which has its field table and the text-to-JSON mapping). `merge-evidence` has no JSON form and stays text.

```text
merge plan
baseline block: <block-id>
left selector: ref heads/topic-a
left target block: <block-id>
left operations: 3
right selector: block <block-id>
right target block: <block-id>
right operations: 2
status: BlockedConflict
evidence outcome: Conflict
reason: pair_conflict
action: inspect evidence; conflict resolution is not implemented
items: 1 displayed of 1

cross:
  left[0] op_seq=1 ChangePerm src/lib.rs
  right[0] op_seq=1 ChangePerm src/lib.rs
  outcome: Conflict
  reason: pair_conflict
  phase: classification

note: read-only plan; no merge commit, ref update, WAL write, object write, or worktree change was performed
```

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
  "action_message": "review the evidence, then run 'prikk merge' to execute",
  "items": [
    {"side": "report", "operation": null, "peer_operation": null, "outcome": "confluent", "reason_code": "proven_confluent", "proof_phase": "final-state-comparison", "evidence_scope": null, "witness_kind": null, "witness_path": null, "witness_node_id": null}
  ]
}
```

A conflict's `cross` item carries both operations (`operation` and `peer_operation`, each `{index, op_seq, kind, path, asserted_by, folded_through}`) and `witness_kind`, the specific reason the pair conflicts, which the text does not print. A refusal is `refusal-v1`, and nothing is written either way.

`ConfluentSubset` means the selected candidates are proven confluent only for the currently supported
operation subset. It is not a whole-merge guarantee and does not mean Prikk can create a merge commit.

## Exit Status

| Condition | Exit |
|---|---:|
| Valid request and a merge plan was produced, for any plan status | 0 |
| Invalid CLI arguments, missing selectors, or ambiguous selectors | 1 |
| Selector, ancestry, object, or ref failure prevents identifying the requested inputs | 1 |
| Unexpected internal error | 1 |

Process success is independent of plan status: a produced `BlockedConflict` plan exits `0`.

## Deferred

- Conflict resolution — [`prikk merge`](merge.md) (DC-74) executes confluent merges, but detection
  only, same as this command;
- automatic merge-base discovery;
- multi-parent blocks and the structural merge record they would provide (DC-75, proposed);
- active-WAL merge drafts and worktree conflict materialization;
- display-path filtering and scoped/path-limited merge analysis;
- persisted proof/witness/merge-plan objects;
- JSON output for `merge-evidence` (`merge-plan` has it);
- public `prikk-replay` API stabilization.

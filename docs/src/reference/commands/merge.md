# Commands: Merge

## `merge-plan`

```sh
prikk merge-plan \
  [--baseline-block ID] \
  (--left-block ID | --left-ref REF) \
  (--right-block ID | --right-ref REF) \
  [--format json] [path]
```

`merge-plan` reads the [merge evidence](#merge-evidence) for two sides and says what prikk can prove about them: a status, an outcome and a next step. It writes nothing; [`prikk merge`](../../guide/merge.md) is the command that makes a merge.

### What `merge-plan` does

It takes two explicit sides, left and right, and a baseline. It reads the evidence for them (the report of [`merge-evidence`](#output-of-merge-evidence)) and maps its outcome to a plan status: `ConfluentSubset`, or one of the `Blocked…` statuses. The mapping, with the action each status prints, is at [Merge Plan Mapping](../patch-algebra.md#merge-plan-mapping). Outcomes, reason codes and proof phases are explained in [Patch Algebra and Merge Evidence](../patch-algebra.md).

`ConfluentSubset` means the selected patches are proven confluent only for the subset of operations the proof supports. It is not a guarantee for the whole merge, and it does not mean the merge can be made: that is for `prikk merge` to decide.

The command is read-only. It makes no merge commit and writes no objects, refs or WAL records. It writes no conflict into the worktree and stores no proof, witness or plan.

Each side is chosen by exactly one selector: a block (`--left-block`, `--right-block`) or a ref (`--left-ref`, `--right-ref`). A ref is a local branch, `heads/<name>`, and stands for the target block of that branch. It may also be a received ref, `remotes/<name>`, which is read the same way, and the `left selector:` or `right selector:` line then reads `received ref remotes/<name>`. Either side may be a received ref, although `prikk merge` accepts one only as `--from`, never as `--into`. The preview does not say the merge can be made as it stands.

Left out, `--baseline-block` makes the command use the newest block both sides reach, and the `baseline block:` line says so: `baseline block: <block-id>, the newest block both branches reach`. Given, the line shows the block id alone and the proof starts from that block.

When the two sides reach more than one newest block (a criss-cross history: two merges of the same lines, each way), the command tries each in block id order and uses the first from which the proof goes through. The line says which: `baseline block: <block-id>, one of N newest blocks both branches reach: the merge is proven from this one (K tried, in block id order)`. When the two sides hold patches in common after the baseline, a second line follows: `shared patches: N, held by both branches since the baseline: they are part of the baseline the proof starts from, and applied once`. [Merging](../../guide/merge.md) explains the criss-cross rules, with the way on. A proof that goes through from none of them is a refusal (below).

Not built: resolving a conflict (`prikk merge` does not resolve one either; it executes only merges proven confluent), drafting a merge in the active WAL, writing a conflict into the worktree, filtering by path, and storing the proof, the witnesses or the plan.

### Options of `merge-plan`

| option | meaning | default |
|---|---|---|
| `--baseline-block ID` | The sealed block the proof starts from. It must be an ancestor of both targets. | The newest block both sides reach |
| `--left-block ID`, `--left-ref REF` | The left side: a block, or a ref (`heads/<name>`, or a received `remotes/<name>`). Exactly one of the two. | None: one is required |
| `--right-block ID`, `--right-ref REF` | The right side, as the left. Exactly one of the two. | None: one is required |
| `--format json` | Print the plan as JSON, `merge-plan-v1`. | Text |
| `path` | The repository root. It is not a path filter. | The current directory |

### What `merge-plan` refuses

A refusal writes nothing. Under `--format json` it is printed as `refusal-v1` ([Refusals and JSON](../commands.md#refusals-and-json)). The exit codes are those of [Exit codes](../commands.md#exit-codes).

| the line says (after `error: `) | exit | way out |
|---|---|---|
| `merge-plan requires --left-block or --left-ref` (and the same for `--right-…`) | `2` | Give each side one selector. |
| `merge-plan left side accepts exactly one selector` (and the same for the right) | `2` | Give `--left-block` or `--left-ref`, not both and not twice. |
| `unknown merge-plan argument: <arg>`, `merge-plan accepts at most one path`, `duplicate --baseline-block flag`, `duplicate --format flag` | `2` | Correct the command line. |
| `merge-plan --format does not support "<value>"`, `merge-plan --format requires a value` | `2` | The only format is `json`. |
| `merge-plan --baseline-block must be a lowercase 64-hex object id (…)` (and the same for `--left-block`, `--right-block`), `merge-plan --left-ref must not be empty` (and the same for `--right-ref`) | `2` | Give the block id as 64 lowercase hex digits, and a ref that is not empty. |
| `invalid name: ref <name> is not a local branch ref; expected heads/<name>`, and `invalid name: ref namespace is reserved: tags/<name>` | `1` | Give `heads/<name>`, or `remotes/<name>` for a received ref. For a tag, give the block it names with `--left-block` or `--right-block`. |
| `precondition not met: ref <name> does not exist in this repository` | `1` | Give a ref that exists (`prikk branch list`). |
| `precondition not met: block <id> is not in this repository`, `precondition not met: object <id> is a patch, not a block` | `1` | Give the id of a block this repository holds. |
| `precondition not met: baseline Block <id> is not an ancestor of target Block <id>` | `1` | Leave `--baseline-block` out, or give a block both sides reach. |
| `precondition not met: … share no Block, so no baseline Block is an ancestor of both` | `1` | The two sides have no history in common, so there is nothing to plan between them. Check that the selectors name the branches you meant. |
| `precondition not met: … have N newest Blocks in common, and the merge is proven from none of them (N tried), so no merge of these two goes through yet`; its `refusal-v1` id is `merge-base-ambiguous` | `1` | The line gives the way on: carry on from one branch and commit by hand what you want from the other. `prikk diff --from <left> --to <right>` shows how the two differ; `prikk extract --ref <right> <new directory>` writes the other side's files out to copy from. |
| `precondition not met:` and *no prikk repository at \<path\>* | `1` | Give the repository root, or run the command inside the repository. |
| `integrity error: patch <id> has no AUTHOR signature` | `1` | A rename is shown with the key that signed its patch (`asserted-by=`). A patch that holds a rename and has no author signature fails the command rather than show a rename with no signer. Run `prikk verify`. |

With one newest block, a proof that does not go through is not a refusal: the plan is `Blocked…` and the exit code is `0`.

### Output of `merge-plan`

The text is for people to read; its lines are not a schema. Each block id below is cut to eight characters and `…`. The plan of two branches that each changed the same line of one file:

```text
merge plan
baseline block: b2409a66…, the newest block both branches reach
left selector: ref heads/main
left target block: 222b6f42…
left operations: 1
right selector: ref heads/topic
right target block: 69339b1d…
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

`status:` is the plan status. `evidence outcome:` and `reason:` are those of the evidence report, and `action:` is prikk's own sentence for the next step. The item lines are those of [`merge-evidence`](#output-of-merge-evidence), with the `evidence-scope:` line of an item whose evidence is missing or unusable.

The exit code is `0` whenever a plan is produced, whatever its status: a `BlockedConflict` plan exits `0`.

`--format json` prints `merge-plan-v1`. Its fields, and the ids it carries where the text has `BlockedConflict` or `Conflict`, are at [`merge-plan-v1`](../json.md#merge-plan-v1) and [The text-to-JSON mapping](../json.md#the-text-to-json-mapping).

## `merge-evidence`

```sh
prikk merge-evidence \
  [--baseline-block ID] \
  (--left-block ID | --left-ref REF) \
  (--right-block ID | --right-ref REF) \
  [path]
```

`merge-evidence` prints the read-only evidence for a merge of two explicit sides: whether the patches each side holds after a baseline are proven confluent, or where they conflict. [`merge-plan`](#merge-plan) classifies the same evidence, and [`prikk merge`](../../guide/merge.md) uses it to decide whether to seal a merge.

### What `merge-evidence` does

It derives the single-parent candidate sequences of patches from a sealed baseline to the two targets, runs the evidence analysis and prints the report. The concepts behind operation ordering, commutation, confluence, outcomes, reason codes and proof phases are in [Patch Algebra and Merge Evidence](../patch-algebra.md).

The command is read-only. It makes no merge commit and writes no refs or WAL records. It writes no conflict into the worktree and stores no proof or witness.

The sides and the baseline are chosen as for [`merge-plan`](#what-merge-plan-does): one selector for each side, a received ref allowed on either side, and the same rules for a baseline that is left out and for a criss-cross history. The path argument is the repository root, not a path filter.

Not built: resolving a conflict, judging more than two sides, filtering by path, storing the proof or the witnesses, and a JSON form.

### Options of `merge-evidence`

| option | meaning | default |
|---|---|---|
| `--baseline-block ID` | The sealed block the proof starts from. It must be an ancestor of both targets. | The newest block both sides reach |
| `--left-block ID`, `--left-ref REF` | The left side: a block, or a ref (`heads/<name>`, or a received `remotes/<name>`). Exactly one of the two. | None: one is required |
| `--right-block ID`, `--right-ref REF` | The right side, as the left. Exactly one of the two. | None: one is required |
| `path` | The repository root. It is not a path filter. | The current directory |

### What `merge-evidence` refuses

The refusals are those of [`merge-plan`](#what-merge-plan-refuses), with `merge-evidence` in the place of `merge-plan` in the first words. It has no `--format`: `unknown merge-evidence argument: --format` (exit `2`), and the way out is to leave the option out. It has no JSON form.

### Output of `merge-evidence`

The output is text, for people to read. The JSON form of the same evidence is [`merge-plan --format json`](#output-of-merge-plan). Block ids are cut as above. The report for the two branches of the plan above, the right side given as a block:

```text
merge evidence
baseline block: b2409a66…, the newest block both branches reach
left selector: ref heads/main
left target block: 222b6f42…
left operations: 1
right selector: block 69339b1d…
right target block: 69339b1d…
right operations: 1
outcome: Conflict
reason: pair_conflict
items: 1 displayed of 1

cross:
  left[0] op_seq=1 EditText
  right[0] op_seq=1 EditText
  outcome: Conflict
  reason: pair_conflict
  phase: classification
note: read-only evidence; no merge commit, ref update, WAL write, or worktree change was performed
```

The exit code is `0` whenever a report is produced, whatever the outcome: a `Conflict` exits `0`.

Reading the output:

- Both sides show the selector as it was given (`ref heads/topic`, `block <id>`, `received ref remotes/<name>`) and the block it resolved to. The operation counts are shown for each side.
- The `outcome` and `reason` of the whole report come before the items, and are computed over the full candidate sequences. Their names are those of the [evidence vocabulary](../patch-algebra.md#evidence-outcomes), exactly.
- `items: N displayed of N` gives the displayed and the total number of items. They are always equal: nothing is filtered.
- An item between two sides is a `cross:` block with a `left[…]` line and a `right[…]` line. An item about the report as a whole is a `report:` block, with no operation line.
- An operation line gives the index, the `op_seq` and the kind. It names the path of a path-addressed operation (a create, a delete, a rename). A node-addressed one (`EditText`, `ChangePerm`, `ReplaceBinary`) prints its kind only.
- When a side changes one file more than once (any mix of edits, permission changes and binary replacements, optionally ending in a delete, or a new text file followed by edits), the evidence judges that run by its net effect from the baseline. It uses the run only when replaying it reproduces the side exactly.
- The operation line of such a run names its first operation and adds `folded-through=left[N] op_seq=M` for its last (a run of an edit and a mode change is named by whichever came first). Indices and counts are always those of the original sequence.
- The line of a `RenamePath` operation also carries `asserted-by=<key-id>`, the key id of the patch's author signature.
- An item whose evidence was missing or unusable, or whose operation is not well formed, ends with `evidence-scope: <scope>`, one of `sealed-baseline`, `sealed-candidate` and `unsealed-candidate`. No other item has the line.

The output never includes raw text spans, replacement text, blob bytes, absolute host paths, `.prikk` private paths, signer secrets or key material. Displayed paths are relative to the repository ([Privacy and Output Limits](../patch-algebra.md#privacy-and-output-limits)).

## `merge`

```sh
prikk merge --allow-no-audit [--baseline-block ID] --into REF --from REF [path]
```

`prikk merge` executes a merge that the same evidence proves confluent; it does not resolve a conflict. Its options, what it records and its refusals are on [Merging](../../guide/merge.md).

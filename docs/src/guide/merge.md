# Merging

`prikk merge` executes a merge. It decides on the same read-only evidence that [`merge-evidence`](../reference/commands/merge.md#merge-evidence) and [`merge-plan`](../reference/commands/merge.md#merge-plan) report; run `merge-plan` first to see what it will say. [Patch Algebra](../reference/patch-algebra.md) explains confluence.

```sh
prikk merge --allow-no-audit \
  [--baseline-block BLOCK] \
  --into REF \
  --from REF \
  [path]
```

| option | meaning | default |
|---|---|---|
| `--into REF` | The branch the merge advances. It must be a local branch that is published, and your maintainer key must be able to seal here. | required |
| `--from REF` | The ref merged in; its patches since the baseline are what get adopted. A local branch, or a received ref `remotes/<name>` (see [Merging from a received ref](#merging-from-a-received-ref)). | required |
| `--baseline-block BLOCK` | The sealed block the proof starts from. | The newest block both branches reach |
| `--allow-no-audit` | Required, as for `seal`: the command signs and publishes new sealed history, and audit plugins are not built. | required |
| `path` | The repository root. | The current directory |

## How the baseline is found

Left out, `--baseline-block` makes `merge` find the newest block both branches reach and print it: `baseline block: <block-id>, the newest block both branches reach`. For a first merge it is the block their histories share; for a later merge of the same branch it is the tip the earlier merge took in. Given, the block is used and printed alone.

**Several newest blocks** (a criss-cross history: two merges of the same lines, each way). The merge is tried from each in block id order, and the first from which the proof goes through is used and named: `baseline block: <block-id>, one of N newest blocks both branches reach: the merge is proven from this one (K tried, in block id order)`.

The patches both branches hold since the baseline are not offered twice. They are part of the baseline the proof starts from, applied once, and a line says how many: `shared patches: N, held by both branches since the baseline: they are part of the baseline the proof starts from, and applied once`. That holds where each branch's state is the baseline plus the branch's own patches; where it does not (a patch that lands in another place on each side), the merge is judged from the block itself.

**A merge proven from none of the N** is refused as `merge-base-ambiguous`; it costs N proofs before it refuses. The refusal names the way on: carry on from one branch and commit by hand what you want from the other. `prikk diff --from <this> --to <other>` shows how the two differ, and `prikk extract --ref <other> <new directory>` writes the other's files out.

## What a merge refuses

A refusal writes nothing: no object, WAL record or ref update, so `--into` stays where it was. Each line below follows `error: `. The exit code is `1` unless it is given.

| the line says | way out |
|---|---|
| `merge requires --allow-no-audit`, `merge requires --into`, `merge requires --from` (exit `2`) | Give the option. |
| `merge --baseline-block must be a lowercase 64-hex object id (…)` (exit `2`) | Give the block id as 64 lowercase hex digits. |
| `invalid name: ref namespace is reserved: remotes/heads/main` (for `--into`), or `… tags/<name>` (for either) | `--into` is a local branch. `--from` is a local branch or a received ref, never a tag. |
| `precondition not met: ref <name> does not exist in this repository` | Give a ref that exists (`prikk branch list`). |
| `invalid name: merge into_ref and from_ref must differ` | Give two refs. |
| `precondition not met: … share no Block, so no baseline Block is an ancestor of both` | The histories have nothing in common; there is nothing to merge. |
| `precondition not met: the active WAL holds unsealed work for heads/main; seal it (…) before merging …` | Seal the queued work, then merge. |
| `precondition not met: merge refused: <from> is not confluent with <into> from baseline <id> (outcome: Conflict, reason: pair_conflict). …` | Not damage: `verify` is as it was. See [What cannot be merged](#what-cannot-be-merged) and [When the two edits conflict](more-than-one-machine.md#when-the-two-edits-conflict). |
| `precondition not met: … have N newest Blocks in common, and the merge is proven from none of them …` | See [How the baseline is found](#how-the-baseline-is-found). |
| `precondition not met: <from> has no patches to adopt since baseline <block-id>`, followed by `(<into> already holds the N patch(es) <from> has since it)` where `--into` holds them | Nothing to do: the merge has nothing to adopt. |
| `invalid signature: adopted Block <id> has no trusted MAINTAINER signature (…)` | See [Merging from a received ref](#merging-from-a-received-ref). |

## What a merge does and does not do

**A merge authors nothing.** The patches of `--from` since the baseline are adopted **verbatim**: the same bytes, the same id and the same author signature as when they were sealed. Only the new block and ref state are signed, with the maintainer key, as `seal` signs them.

The two sides must be **proven confluent** from the baseline, on the evidence `merge-evidence` and `merge-plan` compute; any other [outcome](../reference/patch-algebra.md#evidence-outcomes) refuses it before anything is written.

**A branch that already holds a merge merges again.** A merge block carries the merged-in patches under their own ids, so a side whose history holds a merge reaches each of them twice. The proof counts each once, at the block that sealed it, so a second merge into the same branch is proven like the first and needs nothing more.

## What cannot be merged

**Two sides that edit one text file do not merge, however far apart the edits are.** Line 3 on one side and line 190 on the other is refused (`Deferred`, `same_node_text_transform_deferred`); edits of different files merge. The way on: [When the two edits conflict](more-than-one-machine.md#when-the-two-edits-conflict).

Several changes to one file on one side are judged together by their net effect: any mix of edits, permission changes and binary replacements, optionally ending in a delete, and a new text file followed by edits. A no-op run (a change and its undo) is set aside only when the other side does not touch that file. The merge replays each side's original patches onto the other side's tip, so the proof never claims what that replay could not do. Some ordinary histories still refuse:

- **Renames that meet.** A rename (`prikk mv`) merges like any other change, whether or not either side edits the renamed file: an edit, a permission change or a binary replacement names the file by its identity, not its path. What refuses, as a conflict:
  - **the same rename on both sides**, as the same edit on both sides is;
  - **one file renamed to two different paths**, or **two files renamed onto one path**;
  - **a rename on one side and a delete of that file on the other**.

  What refuses, **not as a conflict** (outcome `NotConfluent`, reason `pair_replay_failed`): **a rename onto a path the other side frees, or a swap or chain split across the two sides.** Each side's rename was made against that side's history, so it cannot rely on a path only the other side vacated.

  A swap of two files made in one commit merges **only when the other side changes nothing**. Beside any change on the other side it is refused as `unsupported_operation`: the proof compares the sides one operation at a time, and half of a swap cannot be replayed alone. The same two renames in separate commits never merge, because between them both files would hold one path.
- **A side containing a symlink** (created or deleted) is refused as `unsupported_operation`: the proof cannot replay a symlink. (`prikk commit` refuses to author a symlink, so a history made by `commit` holds none.)
- **A side that creates a file and then deletes it, or changes its mode**, and **a side that deletes a file and creates another at the same path**, are refused as `sequence_internal_dependency_deferred`. A file created and deleted on one side held its path for part of that side's history, so treating it as nothing could hide a clash with the other side.
- **A side that changes a word and then restores it, while the other side edits the same file**, is refused as `sequence_internal_dependency_deferred`.

None of these is damage: the repository verifies clean, and the refusal is a precondition.

## What gets recorded

A merge block (`kind: Merge` in `prikk log`) names **both parents**, and which of them is the `--into` side. State and replay follow that mainline parent only, as for an ordinary block, and so does `prikk log`: the merged side is no entry of its list, the merge's entry names it (`merged from: <id>`), and `prikk log --ref <id>` lists it. The other parent's chain is verified by the same scan every block gets. [Block lineage](../reference/data-model-lifecycle.md#block-lineage) lists the fields.

It also records **the baseline** the proof started from, given or found. The patches both branches hold since it were applied first, once, and what is left of each side was proven against that. A criss-cross merge records the newest common block it was proven from.

**What `verify` checks again.** The block asserts the two parents, the baseline and the state it leaves. `verify` re-checks the last two: the baseline must be a common ancestor of both parents (any passes; it does not look for the newest), or `verify` reports a `merge-baseline divergence`; and the state must be the one the block's own replay produces from its mainline parent and its patches. It does **not** check that the two sides were independent, that is, that they could be applied in either order with the same result. That is the writer's precondition, which `prikk merge` checks before it writes the block. A later reader learns that the baseline and the state hold, and that the signer judged the sides independent. The adopted patches keep their original author's signature.

`doctor`, `rollback-preview` and `verify` all work against a repository that holds a merge block.

## Merging from a received ref

`--from` accepts `remotes/<name>`, a ref imported by `prikk bundle import --input FILE`, as it accepts a local branch. `--into` never does: a merge only writes the local ref store.

**Adopting content from a received ref requires the maintainer key that sealed it to be trusted here already.** Importing is not trusting: a plain import checks no key, while a block made here by `seal` or `merge` was gated by trust. So `prikk merge` checks every block it would adopt, before `--into` advances. Each must carry a signature from a currently adopted maintainer key, or the merge is refused with `no trusted MAINTAINER signature (…)` naming the block, and writes nothing.

**Do not treat that refusal as an error to clear.** Running `prikk trust maintainer add` for whatever key the bundle happened to carry is the decision the check exists to make you take deliberately: it means trusting every block that key has ever sealed or ever will. Confirm you mean to extend that trust to this origin first.

## Conflicts

`prikk merge` does not resolve a conflict: a resolution is itself a signed patch, a trust question it does not decide ([why](../reference/patch-algebra.md#conflict-resolution-is-refused-by-design)). **A route that ends in one branch, for two machines of one person, is run, with its output, in [When the two edits conflict](more-than-one-machine.md#when-the-two-edits-conflict).**

## What `merge` does not do

It does not merge more than two sides in one command. There is no patch DAG: a patch has no parent-patch field. A merge block names its two parent blocks, which is a different question.

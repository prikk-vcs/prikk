# Patch Algebra

The concepts behind `prikk merge-evidence`, `prikk merge-plan` and `prikk merge`, and the words their reports use. The commands are on [Commands: Merge](commands/merge.md); the task is [Merging](../guide/merge.md). For where this stands among other patch-based systems, see [Patch Theory](patch-theory.md).

- `merge-evidence` and `merge-plan` are read-only: they write nothing. `prikk merge` runs the same proof and then writes.
- Both need two explicit sides and a baseline: the one given, or the newest block both sides reach. They do not infer what a merge is meant to do.
- A confluent result holds only for the operations the proof supports and for the two sequences it was given. `Confluent` and `ConfluentSubset` write nothing: `prikk merge` is the separate command that executes a confluent merge and records a merge block.

## Patch Operations and Ordering

A patch holds ordered operations. The evidence shows `op_seq`, the one-based position of an operation in its patch. A bracketed index such as `left[0]` or `right[0]` is the zero-based position in the left or right sequence of operations the proof derived.

## Pair Classification

The proof classifies each pair of one left and one right operation in one of four ways. These are not printed; the report prints the outcomes below.

| Pair class | Meaning |
|---|---|
| independent | No order and no conflict is seen for the pair, subject to the replay proof. |
| ordered dependency | The pair has a required order, such as a create after a delete, which can be considered in one direction only. |
| conflict | The pair has a concrete witness: a creation at one path by both sides, a live-state mismatch, a mode or blob mismatch, or a delete against a change. |
| unknown | The relation cannot be classified safely: the operation or relation is unsupported, the evidence is insufficient, or the case is deferred. |

The intent a patch carries is advisory. It does not override the replay, lifecycle, precondition, evidence or commutation proof.

## Commutation

A pair commutes only when both hold:

- it is independent; and
- replaying it in both orders gives the same lifecycle state.

An ordered dependency or a conflict does not commute. Missing or malformed required evidence is an evidence failure. An unsupported or deferred relation stays unknown and is never treated as safe.

## Flat Confluence

Confluence is flat and takes explicit input: a sealed baseline state and two sequences of operations, one for each side. The check requires:

- each sequence to replay validly, for the supported operations;
- every cross-pair of left and right to commute;
- replay of left then right, and of right then left, to succeed; and
- the two final lifecycle states to be equal.

It does not choose a baseline (the commands find one when `--baseline-block` is left out), publish a result, write a worktree or record a block. `prikk merge` records a merge block after the same proof.

## Evidence Outcomes

`prikk merge-evidence` prints one of these outcomes:

| Outcome | Meaning |
|---|---|
| `Confluent` | The two sequences are proven confluent. This is scoped evidence, not readiness to execute. |
| `Conflict` | A concrete conflict witness was found. |
| `OrderedDependency` | A relation needs an ordering rule that the merge does not execute. |
| `Unsupported` | The operation or relation is outside the supported operations. |
| `Deferred` | The relation is known and not handled, such as same-node text transforms or a dependency inside a sequence. |
| `NotConfluent` | Replay or the final-state comparison failed after supported analysis. |
| `EvidenceFailure` | Required sealed evidence is missing, malformed, unreadable, of the wrong type or has an invalid identity. |
| `InvalidCandidate` | The candidate input is malformed or insufficient before analysis can give usable evidence. |

`EvidenceFailure` is never reported as `Unsupported` or `Deferred`.

## Reason Codes and Proof Phases

The report prints `reason:` for the whole report and for each item, and `phase:` for each item. A reason code says why an outcome was reached; a phase says which stage of the proof produced the item.

| Reason code | Meaning |
|---|---|
| `proven_confluent` | The pair or sequence passed the confluence proof. |
| `pair_conflict` | A cross-side pair produced a conflict witness. |
| `ordered_dependency` | A cross-side pair requires one order. |
| `unsupported_operation` | The operation or relation is outside the supported operations: a symlink create or delete, the one kind the proof does not replay; or a pair classified independent whose replay does not agree, such as a swap of two files made in one commit, beside any change on the other side ([Merging](../guide/merge.md)). |
| `same_node_text_transform_deferred` | Both sides edit the text of one file, and the merge does not transform text edits. |
| `sequence_internal_dependency_deferred` | A dependency inside one side's sequence blocks the proof: an operation does not replay alone against the baseline, and an earlier operation on its side either orders before it or acts on the same file. |
| `pair_replay_failed` | An operation on one side does not replay against the baseline, and no earlier operation on its side acts on the same file or orders before it. Histories made with `prikk mv` and `commit` reach it: a rename onto a path that an earlier delete or rename on its own side freed, and a swap or chain of renames split across commits. A patch not authored against its side's history (crafted or damaged input) or a fault of the proof reaches it too. |
| `final_state_mismatch` | The final lifecycle states differed after replay of the composed sequences. |
| `missing_required_evidence` | Required sealed evidence was absent. |
| `malformed_required_evidence` | Required sealed evidence was present and malformed. |
| `wrong_type_required_evidence` | Required sealed evidence was of the wrong object kind. |
| `unreadable_required_evidence` | Required sealed evidence could not be read. |
| `invalid_unsealed_candidate` | Optional unsealed candidate evidence was malformed. |
| `insufficient_unsealed_candidate_evidence` | Optional unsealed candidate evidence was insufficient for analysis. |

| Phase | Meaning |
|---|---|
| `classification` | Pair classification or evidence validation produced the item. |
| `replay-both-orders` | Replay of the pair in both orders produced the item. |
| `flatness` | The check that a sequence is flat produced the item. |
| `final-state-comparison` | The comparison of the final lifecycle states produced the item. |

## Conflict Witness Kinds

`reason_code: pair_conflict` names the outcome, not why a pair conflicts. A cross-side item of outcome `Conflict` or `OrderedDependency` also records the kind, path and node identity its witness found. **The text of `merge-evidence` and `merge-plan` does not print them. `merge-plan --format json` does**, in `items[].witness_kind`, `items[].witness_path` and `items[].witness_node_id` (fields: [JSON](json.md#merge-plan-v1)).

`witness_path` is the path the witness recorded, taken from whichever operand has a path of its own or a live path in the baseline. It is `null` when the two operands resolve to two different paths, or when the node has no live entry in the baseline. `witness_node_id` is the shared node, as 64 hex digits, or `null`. For a conflict that stays without a path, it is the one thing that correlates the two sides.

| `witness_kind` | Meaning |
|---|---|
| `same-path-create` | Both sides create a node at the same path. |
| `rename-destination-conflict` | Both sides rename the same node to two different destinations: one node, two paths, where `same-path-create` is two nodes, one path. |
| `node-id-reuse` | A node identity is reused across unrelated creations. |
| `live-state-mismatch` | A side's precondition does not match the state that the other side's operation requires. |
| `kind-mismatch` | The two sides disagree about the node's kind (file, symlink, etc.). |
| `mode-mismatch` | The two sides set different permission modes that do not fit. |
| `blob-mismatch` | The two sides replace binary content with different results that do not fit. |
| `text-span-overlap` | Both sides edit the same text span. |
| `text-anchor-stale` | The anchor of a text edit does not match the state the edit was made against. |
| `delete-mutation-conflict` | One side deletes a node that the other side changes. |
| `unsupported-operation` | The operation kind is outside the supported operations. |
| `malformed-operation` | The operation did not decode into usable facts. |
| `unknown-relation` | The relation of the pair matches no more specific kind. |

These labels are an external interface of `merge-plan --format json`, on the same footing as `reason_code` and the phase names: renaming or removing one, or reusing it for another meaning, breaks a tool that reads the JSON. The set is open, so a label may be added, and a reader carries one it does not know as a string ([what a consumer may rely on](json.md#what-a-consumer-may-rely-on)).

## Conflict Resolution Is Refused By Design

**Automation may not author a conflict resolution.** Automation may verify evidence, but it may not take the place of the person who is accountable for a signature.

A merge that commuted patches, in the manner of Darcs, would transform a patch: its canonical bytes change, its id moves, and the author's signature does not cover the result. Whoever merged would sign content they did not write. **prikk's merge avoids this:** `prikk merge` adopts the other side's patches verbatim, with their original author signatures ([Merging](../guide/merge.md#what-a-merge-does-and-does-not-do)).

A resolution is new content, which is a patch, and a patch must be authored and signed by whoever is accountable for it. An automatic arbitrator would bring back the problem the merge avoids: it is refused by the design, not only unbuilt.

**A resolution already exists and needs nothing more built.** `prikk merge` refuses on any conflict, and a person reconciles the two sides by authoring ordinary patches under their own key, as for every other change. **That holds on the other side's line, not on both.** A patch written over your own edit does not make the two merge: the merge still answers `Conflict`, `pair_conflict`. The person takes one side's branch and authors the other side's work again on top of it. The route is run, with its output, in [When the two edits conflict](../guide/more-than-one-machine.md#when-the-two-edits-conflict).

## Merge Plan Mapping

`prikk merge-plan` keeps the evidence outcome and maps it to a plan status that does not execute. The action is the sentence the program prints.

| Evidence outcome | Plan status | Action |
|---|---|---|
| `Confluent` | `ConfluentSubset` | `review the evidence, then run 'prikk merge' to execute`; where the right side holds nothing that the left lacks: `nothing to merge: the right side holds no patch the left lacks since the baseline, so a merge of it into the left has nothing to adopt` (`prikk merge` then refuses) |
| `Conflict` | `BlockedConflict` | `inspect evidence; conflict resolution is not implemented` |
| `OrderedDependency` | `BlockedOrderedDependency` | `inspect ordering evidence; execution ordering policy is not implemented` |
| `Unsupported` | `BlockedUnsupported` | `inspect unsupported operation evidence` |
| `Deferred` | `BlockedDeferred` | `inspect deferred design evidence` |
| `NotConfluent` | `BlockedNotConfluent` | `inspect replay/final-state mismatch evidence` |
| `EvidenceFailure` | `BlockedEvidenceFailure` | `repair or verify repository evidence before planning` |
| `InvalidCandidate` | `BlockedInvalidCandidate` | `select valid sealed candidates before planning` |

`ConfluentSubset` is narrow: the candidates are proven confluent for the supported operations only. It is not a guarantee for the whole merge, and a plan writes nothing.

## Privacy and Output Limits

The text of `merge-evidence` and `merge-plan` is for people: its lines are not a schema. The machine-readable form is `merge-plan --format json` ([JSON](json.md#merge-plan-v1)); `merge-evidence` has no JSON form.

The output never shows raw replacement text, raw text spans, blob bytes, absolute host paths, `.prikk` private paths, signer secrets, key material, debug dumps of objects or raw operation payloads. A path is shown relative to the repository, when it is known and safe.

## What is not built

`prikk merge` executes a two-sided confluent merge ([Merging](../guide/merge.md)). Not built:

- merge semantics beyond a two-sided confluent merge;
- merge drafts in the active write-ahead log;
- writing a conflict into the worktree, and a conflict-resolution interface;
- stored proof, evidence or plan objects;
- text transforms for two edits of one node;
- analysis limited to a path, and filtering of the items shown;
- public, stable Rust APIs for replay, patch algebra, merge evidence or merge planning.

An automatic conflict resolver is not on this list: it is refused by the design (above) and will not be built. A conflict-resolution interface would serve only the workflow this page describes, where a person authors the patches.

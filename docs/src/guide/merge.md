# Merging

`prikk merge` executes a merge. It decides on the same read-only evidence [merge evidence](../reference/commands/merge.md#merge-evidence)
and [merge plan](../reference/commands/merge.md#merge-plan) report — see those pages, and
[Patch Algebra and Merge Evidence](../reference/patch-algebra.md), for the underlying confluence
concepts.

```sh
prikk merge --allow-no-audit \
  [--baseline-block BLOCK] \
  --into REF \
  --from REF \
  [path]
```

- `--baseline-block` is optional. It names the sealed baseline block confluence is proven against: the newest block both branches reach. Left
  out, `merge` finds that block and prints it (`baseline block: <block-id>, the newest block both branches reach`). For a first merge it is
  the block their histories share; for a later merge of the same branch, the tip the earlier merge took in. `merge` refuses, before it
  writes anything, when the branches share no block.
  **Several newest blocks (a criss-cross history: two merges of the same lines, each way).** Since 0.69.0 the merge is tried from each of them, in block id
  order, and the first from which the proof goes through is used and named (`baseline block: <block-id>, one of N newest blocks both branches reach: the merge
  is proven from this one (K tried, in block id order)`). The patches both branches hold since that block are not offered twice: they are part of the baseline
  the proof starts from, applied once, and `shared patches: N, held by both branches since the baseline` says how many. That holds only where each branch's state is that
  baseline plus the branch's own patches; where it does not (a patch that lands in another place on each side), the merge is judged from the block as before.
  When the merge is proven from **none** of the N, it is refused as `merge-base-ambiguous`, which now says that: the merge is proven from none of the N newest
  blocks, naming **no block** as a way to merge, and the way on today (carry on from one branch and commit by hand what you want from the other: `prikk diff --from <this> --to <other>`
  shows how the two differ, `prikk extract --ref <other> <new directory>` writes its files out) (`refusal-v1` id `merge-base-ambiguous`; with one newest block a failing proof keeps its own id).
  Where the other side holds nothing the first lacks, the merge has nothing to adopt and says so (exit `1`: `<from> has no patches to adopt since baseline <block-id>`, followed by `(<into> already holds the N patch(es) <from> has since it)` where `--into` holds them), as for a single base. **Each newest block tried is one whole proof, so a merge proven from none of N blocks costs N proofs before it refuses.** Given, the block is used as it always was.
- `--into` is the ref the merge advances. It must currently be published and must be the branch
  the caller has maintainer signing authority to seal.
- `--from` is the ref merged in. Its patches since the baseline are what get adopted. It may be a
  local branch, or a received ref (`remotes/<name>`, DC-85) imported by `prikk bundle import` — see
  [Merging from a received ref](#merging-from-a-received-ref) below.
- `--allow-no-audit` is required, matching `seal`'s own flag: this command signs and publishes new
  sealed history, and audit plugins are not implemented.
- The optional positional argument is the repository root.

## What a merge does — and does not do

**A merge authors nothing.** `--from`'s patches since the baseline are adopted **verbatim**: the
exact same canonical bytes, the exact same `ObjectId`, the exact same author signature as when they
were originally sealed. `prikk merge` never decodes, re-derives, or re-signs a patch. Only the new
`Block`, `RefState`, and `RefUpdate` are signed — with the maintainer key, exactly as an ordinary
`seal` signs them.

The two sides must be **proven confluent** from the given baseline — the same evidence
`merge-evidence`/`merge-plan` compute, reused rather than duplicated. Any outcome other than
`Confluent` (`Conflict`, `Deferred`, `NotConfluent`, `Unsupported`, `OrderedDependency`,
`EvidenceFailure`, `InvalidCandidate`) refuses the merge. **Refusal writes nothing**: no object, WAL
record, or ref update of any kind is created until confluence is confirmed, so a refused merge leaves
`--into` exactly where it was.

**A branch that already holds a merge merges again.** A merge block carries the merged-in patches
under their own ids, so a side whose history holds a merge reaches each of those patches twice: in the
block that sealed it and in the merge block. The proof counts each patch once, at the block that sealed
it, so a second merge into the same branch from the same baseline (`b1` into `b0`, then `b2` into `b0`)
is proven like the first. Merging a branch in **again** needs nothing more: the newest block both branches reach is the tip already merged in, and that is the
baseline `merge` finds. Given the older baseline instead (the block the first merge started from), both sides carry the first merge's patch; since 0.69.0 that patch is shared, part of the
baseline the proof starts from and applied once, so the merge goes through and adopts only what the branch lacks (before 0.69.0 it was refused as `pair_conflict`).

**What cannot be merged.** The confluence proof judges each side's changes against the baseline.
Several changes to one file on one side are judged together by their net effect: any mix of edits,
permission changes and binary replacements, optionally ending in a delete, and a new text file followed
by edits. A no-op run (a change and its undo) is set aside only when the other side does not touch that
file; the merge replays each side's original patches onto the other side's tip, so the proof never
claims what that replay could not do. Some ordinary histories still refuse:
- **Renames that meet.** A rename (`prikk mv`) merges like any other change, whether or not either side
  edits the renamed file: an edit, a permission change or a binary replacement names the file by its
  identity, not its path, so it lands on the renamed file. What refuses, as a conflict:
  - **the same rename on both sides** — both sides changing the same thing is a conflict, as it is for
    the same edit on both sides;
  - **one file renamed to two different paths**, or **two files renamed onto one path**;
  - **a rename on one side and a delete of that file on the other**.

  What refuses, but **not as a conflict** (outcome `NotConfluent`, reason `pair_replay_failed`):
  - **a rename onto a path the other side frees, or a swap or chain split across the two sides.** Each
    side's rename was made against that side's history, so one side's rename cannot rely on a path only
    the other side vacated.

  A swap of two files made in one commit merges **only when the other side changes nothing**. Beside any
  change on the other side it is refused as `unsupported_operation`: the proof compares the two sides one
  operation at a time, and half of a swap cannot be replayed alone. The same two renames in separate
  commits never merge, because between them both files would hold one path.
- **A side containing a symlink** (created or deleted) is not merged. The proof cannot replay a
  symlink, so it refuses as `unsupported_operation` rather than guess. (`prikk commit` refuses to author a
  symlink, so a history made by `commit` holds none.)
- **A side that creates a file and then deletes it, or changes its mode**, and **a side that deletes a
  file and creates another at the same path**, refuse as `sequence_internal_dependency_deferred`. A file
  created and deleted on one side held its path for part of that side's history, so treating it as
  nothing could hide a clash with the other side.
- **A side that changes a word and then restores it, while the other side edits the same file**, refuses
  as `sequence_internal_dependency_deferred`.

None of these is damage: the repository verifies clean, and the refusal is a precondition.

## What gets recorded

**Merge blocks are `BlockKind::Merge`, naming both parents (DC-75).** `parent_block_ids` holds
`--into`'s prior tip and `--from`'s adopted tip, sorted per the format's uniqueness invariant. A
separate `mainline_parent_id` field names which one is `--into`'s side, since sorted order carries no
positional meaning. State derivation and replay follow the mainline parent only — the same shape as
an ordinary single-parent block — while the secondary parent's own chain is verified independently by
the ordinary full-object-store scan every other block gets.

**The baseline is recorded, and independently checked.** `merge_baseline_block_id` states the block the proof started from, given or found — **the patches both branches hold since it were applied first, once, and what is left of each side was proven against that** (a criss-cross merge records the newest common block it was proven from, not a block the two branches reached by the same route) — a claim, not
a trust boundary: ordinary `verify` re-checks it by a full-parent reachability walk and reports disagreement if it is not a common
ancestor of both parents. Any common ancestor passes; `verify` does not look for the newest. Authorship is unaffected (the adopted patches still carry their original author's
signature).

**What a merge block asserts, and what `verify` checks again.** The block asserts three things: the two parents (which one is `--into`'s side), the baseline the proof started from, and the state it leaves (the state root, derived from the mainline parent and the patches the block lists). `verify` re-checks the last two: the baseline is a common ancestor of both parents (above), and the state is the one the block's own replay produces from its mainline parent and its patches. It does **not** check that the two sides were independent of each other, that is, that they could be applied in either order with the same result. That is the writer's precondition at merge time: `prikk merge` runs the proof (or refuses, above) before it writes the block, and `verify` does not run it again. A merge block therefore tells a later reader that its baseline and its state hold, and that the signer judged the sides independent; `prikk merge-evidence` prints the same evidence for any two sides and a baseline, if you want to look at it again.

Sealed history records a merge structurally, so a later verifier can re-check it from sealed history alone.

## Merging from a received ref

`--from` accepts `remotes/<name>` — a ref imported by `prikk bundle import --input FILE` (produced on
the other side by `prikk bundle export --ref REF --output FILE`) — exactly as it accepts a local
branch. `--into` never does: it must always be a genuine local branch, since publishing a ref only ever
writes the local ref store.

**Adopting content from a received ref requires the maintainer key that sealed it to already be
trusted here.** Received content arrives via `import_bundle` with no trust check at all — deliberate,
per DC-78 Stage 3: importing is not trusting. A local-to-local merge needs no equivalent check, because
every block reachable from a local ref was itself created through this repository's own `seal`/`merge`
path, each already gated by trust at creation. A received ref's blocks were never gated on the way in,
so `prikk merge` checks them itself, before `--into` advances: every block it would adopt must carry a
signature from a currently-adopted maintainer key, or the merge is refused with `no trusted MAINTAINER
signature (…)` naming the block, and writes nothing.

**If you meet that refusal, do not treat it as an error to clear.** Running `prikk trust maintainer add`
for whatever key the bundle happened to carry is exactly the decision this check exists to make you
take deliberately, not by reflex. Trusting a maintainer key means trusting every block that key has
ever sealed or ever will — confirm you mean to extend that trust to this specific origin before adding
it, the same judgment call `trust maintainer add` already asks of a purely local setup.

## Conflicts

Detection only. A resolution is itself a signed patch — a trust question `prikk merge` does not
decide. `patch_algebra`'s conservative subset (DC-16, DC-18) governs what can be proven confluent at
all; if it is too narrow to merge something that should be mergeable, that is its own finding, not
something this command works around.

**For two machines of one person, a route that ends in one branch is run, with its output, in [When the two edits conflict](more-than-one-machine.md#when-the-two-edits-conflict).**

## Compatibility

`verify`, `doctor`, `rollback-preview`, and the incremental lifecycle cache all work against a repository
containing a merged block — tested, not argued
(`crates/prikk-cli/tests/merge/dc74_merge_execution.rs`).

## What `merge` Does Not Do

- **Merge more than two sides** in one command.
- **Resolve a conflict.** Automatic conflict resolution is refused by the architecture, not left for
  later — see [Conflict Resolution Is Refused By
  Design](../reference/patch-algebra.md#conflict-resolution-is-refused-by-design).

None of these is scheduled. **There is no patch DAG**: a patch has no parent-patch field.
`BlockPayload.parent_block_ids` records block-level parentage, which is a different question.

# Undoing Sealed Work

Sealed history is never rewritten. To undo it, you queue one patch that is the inverse of the branch's whole history, check it, and seal it like any other work. The sealed result is an ordinary block on the same branch, and it takes the branch back to the empty state before its first block. To take back a commit that is still queued, use `uncommit` instead: [Taking back your newest commit](recording.md#taking-back-your-newest-commit).

## Undo a branch, step by step

```sh
prikk rollback-preview
prikk rollback-draft --append-inverse -m "undo everything"
prikk rollback-draft-verify
prikk seal --allow-no-audit
prikk branch switch heads/main
```

1. **Look first.** [`rollback-preview`](../reference/commands/undo.md#rollback-preview) lists each file the rollback would delete, and writes nothing. [`inverse-plan`](../reference/commands/undo.md#inverse-plan) lists the inverse operations.
2. **Queue the draft.** [`rollback-draft`](../reference/commands/undo.md#rollback-draft) signs the inverse with your author key and appends it to the queue. The queue must be empty, so `seal` queued commits first. The command writes no object, publishes no ref and leaves your files alone.
3. **Check the draft.** [`rollback-draft-verify`](../reference/commands/undo.md#rollback-draft-verify) compares it with the inverse derived from the ref as it stands. It writes nothing.
4. **Seal.** `seal` publishes the draft like any queued patch.
5. **Bring your files along.** The seal does not change the worktree; the draft says so. `prikk branch switch <ref>` applies it:

```text
brought the worktree up to date with heads/main
files written: 0
files unchanged: 0
files deleted: 2
```

`--ref` takes a branch for `rollback-draft`. `rollback-preview` and `rollback-draft-verify` also take a tag.

### When it does not go so

- **The queue is not empty.** `rollback-draft` refuses with `precondition not met: rollback-draft requires an empty active WAL`. Seal the queue first.
- **The branch has a rename in its chain.** `unsupported object type: the inverse of a RenamePath is not built`. The way out is at [what `inverse-plan` refuses](../reference/commands/undo.md#what-inverse-plan-refuses).
- **You want a different draft.** Before you seal it, `prikk uncommit <patch-id>` takes the draft out of the queue like any queued commit ([`status --format json`](../reference/commands/record.md#status) lists the id). Then run `rollback-draft` again.
- **`rollback-draft-verify` refuses.** With another commit queued beside the draft it says `precondition not met: rollback-draft-verify requires an active WAL containing only the rollback draft`; with an empty queue, `integrity error: rollback-draft-verify requires exactly one active WAL record`. Every refusal and its way out: [what `rollback-draft-verify` refuses](../reference/commands/undo.md#what-rollback-draft-verify-refuses).

## What a rollback does not have

This is the book's one statement of it; the other pages link here. A rollback has no ref publication or reflog of its own, and no authorization or audit policy. A sealed rollback is an ordinary block on an ordinary ref. Rollback does not run the merge analysis (commutation, confluence, conflict witnesses: [Patch Algebra](../reference/patch-algebra.md)) against later history: the draft is checked against the inverse derived from the ref as it stands, and nothing else. None of it is built.

## Rollback draft verification

`rollback-draft-verify` is the check before you seal. It confirms that the queue holds exactly one record, that the record is a rollback draft with an author signature and a real key id, and that it is exactly the inverse derived from the ref. It checks the draft against the inverse plan only, not the worktree. What it prints and refuses: [`rollback-draft-verify`](../reference/commands/undo.md#rollback-draft-verify).

### Repository verification integration

`prikk verify` counts the drafts in the queue and decodes their patches. That check is weaker than `rollback-draft-verify`, because `verify` has no ref to compare the draft with. After the seal it counts the rollback blocks and their patches:

```text
…
checked rollback blocks: 1
checked sealed rollback patches: 1
checked rollback draft WAL records: 0
```

What `verify` and `doctor` check in general: [integrity and recovery diagnostics](../reference/integrity-recovery.md).

## Sealed rollback history

`prikk log` marks a block that holds a rollback patch, in each entry:

```text
block <id>
  …
  kind: Normal
  rollback-block: true
  parents: 1
  patches: 1
  rollback-patches: 1
  …
```

The mark is the patch's own purpose, recorded when `rollback-draft` makes it. A rollback marker in an author key id is not recognized. Beyond this classification a rollback block has no semantics of its own: [what a rollback does not have](#what-a-rollback-does-not-have).

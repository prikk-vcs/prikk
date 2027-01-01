# Undoing Sealed Work

Sealed history is never rewritten. You undo by new work on top: the files are put back, then `commit` and `seal` record that like any other change. To take back a commit that is still queued, use `uncommit` instead: [Taking back your newest commit](recording.md#taking-back-your-newest-commit).

## Undo one sealed change

Find the change in `prikk log` (newest first). The block just below it is the one before it. Call them `<change>` and `<before>`.

```sh
prikk diff --from <before> --to <change>
```

The diff is what the change did. Put each file back:

- **a file it modified or deleted:** `prikk cat --path <file> --ref <before> --output <file> --force` (where the change removed the file's folder, `mkdir -p` it first);
- **a file it added:** delete the file;
- **a file it renamed:** `prikk mv <new name> <old name>`.

```sh
prikk commit -m "undo <the change>"
prikk seal --allow-no-audit
```

`prikk diff --from <before> --to heads/main` then shows only what later changes did.

**A later change to the same file.** `cat` brings the file back as it was before, so it takes away every later edit too. Edit such a file by hand instead: change back only the lines the diff shows.

## Undo the whole branch, step by step

`rollback-draft` undoes the **whole branch**, not one change: the inverse takes it back to the empty state before its first block.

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
- **You want a different draft.** Before you seal it, `prikk uncommit <patch-id>` takes the draft out of the queue; then run `rollback-draft` again.
- **`rollback-draft-verify` refuses.** Every refusal and its way out: [what `rollback-draft-verify` refuses](../reference/commands/undo.md#what-rollback-draft-verify-refuses).

## What a rollback does not have

A rollback has no ref publication or reflog of its own, and no authorization or audit policy. A sealed rollback is an ordinary block on an ordinary ref. Rollback does not run the merge analysis (commutation, confluence, conflict witnesses: [Patch Algebra](../reference/patch-algebra.md)) against later history: the draft is checked against the inverse derived from the ref as it stands, and nothing else. None of it is built.

## Repository verification integration

`prikk verify` counts the drafts in the queue and decodes their patches; that check is weaker than `rollback-draft-verify`, because `verify` has no ref to compare the draft with. After the seal it counts the rollback blocks (`checked rollback blocks`) and their patches.

What `verify` and `doctor` check in general: [integrity and recovery diagnostics](../reference/integrity-recovery.md).

## Sealed rollback history

`prikk log` marks a block that holds a rollback patch with `rollback-block: true` and `rollback-patches: <n>`. The mark is the patch's own purpose, recorded when `rollback-draft` makes it; a rollback marker in an author key id is not recognized. Beyond this classification a rollback block has no semantics of its own: [what a rollback does not have](#what-a-rollback-does-not-have).

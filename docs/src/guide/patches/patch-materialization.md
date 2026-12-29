# Supported Patch Materialization

`prikk checkout --patch-materialize` writes the supported patch replay result into the worktree:

```sh
prikk checkout --patch-materialize [path] [--ref REF]
```

This command reuses the read-only replay support from `checkout --patch-plan` and writes the
resulting file manifest into the worktree through a conservative, mode-aware materializer. It is a
separate code path from snapshot checkout's materializer (DC-73): the replayed manifest carries mode
bits derived from `CreateFile`/`ChangePerm` history, which the snapshot-blob wire format does not
encode, so the two are deliberately not unified.

Deletion-aware materialization is a separate opt-in command:

```sh
prikk checkout --patch-materialize-delete [path] [--ref REF]
```

The operations it applies are the ones [`--patch-plan` supports](patch-replay.md#supported-patch-replay-planning). What it does with them:
a `ChangePerm` writes the mode bit, not only the content; a `RenamePath` (RFC 144 increment 1) writes the node's content at its new path, and a rename in one
patch that swaps two files is applied as one step.

Safety boundaries:

- Existing files with identical bytes and mode are left unchanged.
- Existing files with different bytes are refused.
- Existing files with identical bytes but a different mode have their executable bit corrected in place where the old mode is one the
  worktree's record or the current branch holds for that path. Any other difference in the executable bit is your change and is refused.
  **A writer never widens what you narrowed:** a file whose executable bit is already right is not touched, and one that is
  corrected keeps its other permission bits (`0600` becomes `0700` where the bit is added, and `0640` becomes `0750`; the bit is added only where
  the class can read the file).
- `--patch-materialize` never deletes files.
- `--patch-materialize-delete` deletes only files explicitly removed by replayed `DeleteNode` operations.
- Deletion is refused unless the current worktree bytes still match the old Blob precondition, and the executable bit the deletion's
  precondition names.
- Extra untracked files are never deleted.
- Symlinked parents, symlink targets, non-file targets, and `.prikk/` metadata paths remain refused.
- Neither mode removes a renamed file's *old* path from the worktree: `--patch-materialize` never deletes,
  and `--patch-materialize-delete` removes only files a `DeleteNode` removed.
- Neither mode leaves behind a file of the worktree's recorded tree that the ref does not have, a renamed file's old path included: it
  [refuses before its first write](../checkout/checkout.md#a-checkout-leaves-no-file-of-another-tree-behind), naming the files and a way on.
- Replay applies no symlink operation. `commit` refuses a symlink outright, so there is nothing in
  ordinary history for materialization to act on (DC-73).

For moving the worktree to another branch, [`prikk branch switch`](../../reference/commands.md) removes the
files the branch does not have; `--patch-materialize` does not. For the shared write-safety boundary and its
race caveats, see [path and worktree safety](../../reference/path-safety.md).

## Deletion: the plan

`prikk checkout --patch-delete-plan` is the deletion plan for the supported patch replay result (the plan, which writes nothing; `--patch-materialize-delete`, above, is what carries it out):

```sh
prikk checkout --patch-delete-plan [path] [--ref <ref|block-id>]
```

`--patch-materialize-delete` is the opt-in materialization mode that removes eligible files:

```sh
prikk checkout --patch-materialize-delete [path] [--ref REF]
```

Deletion is intentionally narrow. Prikk deletes only files that the replayed patch chain removed
with a `DeleteNode` operation. Before removing a worktree file, Prikk checks that the current file
bytes still match the operation's old Blob precondition, and that its executable bit is the one that precondition names. The
plan lists a file that fails either check as `refused:`, counts it under `deletion conflicts`, and exits `1`. Here `a.txt` has other
bytes than the deleted file had, and `run.sh` is not executable where the deleted file was:

```text
patch deletion plan repository: …
ref: heads/main
planned deletions: 3
deletable files: 1
already absent files: 0
deletion conflicts: 2
  delete: b.txt
  refused: a.txt — current file bytes do not match delete precondition blob e1ec5924180fe79538a54d3977c69cf469da96958bef952afa99b0ff7d0bbfbf
  refused: run.sh — current file mode does not match delete precondition mode 100755
note: only explicit patch-deleted files are eligible; extra files are never deleted
error: patch deletion plan has unsafe candidates
```

Safety boundaries:

- Arbitrary untracked files are never deleted.
- Modified deleted files are refused.
- Symlink targets and non-file targets are refused.
- Nothing else is pruned: a file no `DeleteNode` removed stays.
- The replay this plan reads applies text edits, renames and mode changes, as `--patch-materialize` does,
  but only a `DeleteNode` makes a file eligible for deletion: a renamed file's old path is never deleted.
- A history holding an operation replay does not apply (a symlink) fails the plan.

For exact deletion and materialization safety boundaries, see
[path and worktree safety](../../reference/path-safety.md).

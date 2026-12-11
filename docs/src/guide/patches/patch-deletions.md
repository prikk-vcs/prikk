# Supported Patch Deletions

`prikk checkout --patch-delete-plan` is the deletion plan for the supported patch replay result:

```sh
prikk checkout --patch-delete-plan [path] [--ref <ref|block-id>]
```

`--patch-materialize-delete` is the opt-in materialization mode that removes eligible files:

```sh
prikk checkout --patch-materialize-delete [path] [--ref REF]
```

Deletion is intentionally narrow. Prikk deletes only files that the replayed patch chain removed
with a `DeleteFile` operation. Before removing a worktree file, Prikk checks that the current file
bytes still match the operation's old Blob precondition, and that its executable bit is the one that precondition names. The
plan lists a file that fails either as *refused* and exits `1`.

Safety boundaries:

- Arbitrary untracked files are never deleted.
- Modified deleted files are refused.
- Symlink targets and non-file targets are refused.
- Nothing else is pruned: a file no `DeleteFile` removed stays.
- The replay this plan reads applies text edits, renames and mode changes, as `--patch-materialize` does,
  but only a `DeleteFile` makes a file eligible for deletion: a renamed file's old path is never deleted.
- A history holding an operation replay does not apply (a symlink) fails the plan.

For exact deletion and materialization safety boundaries, see
[path and worktree safety](../../reference/path-safety.md).

# Checkout Planning

`prikk checkout --plan-only` is a read-only checkout plan:

```sh
prikk checkout --plan-only [path] [--ref heads/main]
```

The command resolves the current `RefState` to its block and reports whether checkout would need
snapshot materialization or patch application.

`--ref` takes any published ref, not only a branch: a tag ref resolves through its tag object to the
block that object names, so `--ref tags/v1` plans against the tagged block rather than the branch
tip. That applies to `--patch-plan` and its `--content-path` reporting too.

The read-only modes — `--plan-only`, `--snapshot-plan`, `--patch-plan` (with or without
`--content-path`) and `--patch-delete-plan` — also take a **bare block id**, as `log` prints it. Any
block the repository holds resolves, including an older block on a branch, so two blocks on one ref
can be read side by side:

```sh
prikk checkout --patch-plan --format json --content-path a.txt --ref <block-id>
```

A block id replays exactly as a ref naming the same block does, from the same checkpoint. The prose
header then reads `block: <id>` instead of `ref: <name>`. An id the repository does not hold refuses
with `block <id> is not in this repository`; an id naming another kind of object refuses naming its
type, for example `object <id> is a patch, not a block`. The modes that write the worktree refuse a
block id, because the next `commit` authors against a branch and a block id names none.

For snapshot-backed blocks, first validate the snapshot manifest:

```sh
prikk checkout --snapshot-plan [path] [--ref heads/main]
```

Then explicitly materialize validated snapshot files:

```sh
prikk checkout --snapshot-materialize [path] [--ref heads/main]
```

## A checkout leaves no file of another tree behind

Prikk records the tree the worktree was last written with. A writing checkout that would leave on disk a file of that tree which its
ref does not have **refuses before its first write**, naming the files: the next `commit` would otherwise record them as yours.

```text
error: precondition not met: refusing to materialize: heads/dev does not have 1 file(s) this worktree was last written with, and this checkout would leave them for a later `commit` to record: notes.txt; run `prikk branch switch heads/dev`, which removes them, or run `prikk checkout --patch-materialize-delete --ref heads/dev`, which removes them, or move them aside and run the checkout again (nothing was written)
```

- `prikk branch switch <ref>` is named for an open local branch: it moves to the branch and removes those files.
- `--patch-materialize-delete` is named where it removes every one of them (history deleted each, and each still has the bytes it deleted).
- Moving the files aside always works.

Where only the **commits queued for that ref** hold the files (the checkout writes the sealed tip), it names `prikk seal` and the same
checkout again. A checkout into an empty worktree, over a worktree already at its ref, or one restoring files you deleted is unchanged. Where
the worktree has no record (`prikk doctor` reports that), the current branch is what is being left, as `branch switch` reads it: the files
asked about are its tip's, with its queued commits, and the refusal says so. Where the current-branch pointer does not resolve either,
there is nothing to compare and the checkout is not held to this. A record that says nothing was written here, over a branch with history
(as an older `init` could leave it: see [what older releases left](../../reference/release-compatibility.md#what-older-releases-left)),
reads the same way for a checkout of another ref.

## A refused checkout writes nothing

`--patch-materialize`, `--patch-materialize-delete` and `--snapshot-materialize` check every file they
would write before writing any. An existing file with different content, a directory or other non-file
at a path, or a symlinked parent directory is a conflict, and a conflict refuses the whole checkout. So is a file with the right content
whose executable bit neither the worktree's record nor the current branch holds (*an existing file with a different mode*):

```text
error: precondition not met: refusing to materialize: 2 path(s) in the way: dev-only.txt (an existing file with different content), shared.txt (an existing file with different content); move them aside, or commit them on their own branch, and run the checkout again (nothing was written)
```

Every conflicting path is named, not only the first. Nothing is written, no marker is set, and `commit`
keeps working. `--patch-materialize-delete` likewise refuses, naming each file, when a file it would
delete has changed, in content or in its executable bit. See [troubleshooting](../troubleshooting.md) for the one case that still leaves a
worktree part-written.

Snapshot materialization writes only validated regular files. Patch replay and materialization are
`--patch-plan`, `--patch-materialize`, and `--patch-materialize-delete`; a history holding an operation
replay does not apply (a symlink) fails them. For the shared path and
worktree safety boundary, see the [path and worktree safety](../../reference/path-safety.md) reference.

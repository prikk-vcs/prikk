# Rollback Preview

`prikk rollback-preview` is a non-mutating rollback preview for the supported patch-operation subset.

The command is:

```sh
prikk rollback-preview [path] [--ref REF]
```

`--ref` takes any published ref, not only a branch — a tag ref resolves through its tag object to
the Block it names, so `--ref tags/v1` previews the rollback of the tagged Block. See
[inverse planning](../patches/patch-inverse.md), which shares the resolution.

The preview performs two read-only validations:

1. derive the unsigned inverse Patch payload for the supported operation subset;
2. replay the current target state from the supported single-parent block chain.

It then compares the current replayed state with the empty state before the replayed chain: rollback
reaches back to the chain's first block, and a checkpoint snapshot never moves that target. The result is a file-level preview of what rollback would need to create, delete, or
replace.

No repository state is changed. The command does not write objects, append WAL records, publish
refs, or modify the worktree.

The operations it covers, and the ones it refuses (a `RenamePath` anywhere in the chain refuses the preview), are those of
[inverse planning](../patches/patch-inverse.md). To act on the preview, [`rollback-draft`](rollback-draft.md)
appends the inverse to the active WAL. What a rollback does not have (a rollback ref, an authorization or audit
policy, the merge analysis) is stated once, on [that page](rollback-draft.md#what-a-rollback-does-not-have).

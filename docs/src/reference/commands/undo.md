# Commands: Undo sealed work

## `inverse-plan`

`prikk inverse-plan` is read-only inverse planning for the supported patch-operation subset.

```sh
prikk inverse-plan [path] [--ref REF]
```

`--ref` takes any published ref, not only a branch. A tag ref resolves through its tag object to
the Block that object names, so `prikk inverse-plan --ref tags/v1` plans the inverse of the tagged
Block's patch, which need not be the branch tip. The same is true of `prikk rollback-preview` and
`prikk rollback-draft-verify`, which reach the same resolution. `prikk rollback-draft
--append-inverse` still requires a branch ref: it appends to that ref's active WAL, and a tag names
no WAL.

The command walks the same single-parent sealed block chain used by supported patch replay. While
validating and replaying the chain, Prikk derives an unsigned inverse Patch payload in reverse
application order.

It inverts a chain made of these five operation kinds, newest first:

- `CreateFile` → inverse `DeleteNode`
- `DeleteNode` → inverse `CreateFile`
- `EditText` → inverse `EditText`
- `ReplaceBinary` → inverse `ReplaceBinary` (old and new blob swapped)
- `ChangePerm` → inverse `ChangePerm`

A `RenamePath` anywhere in the chain refuses the whole plan (exit `1`), with the sentence *"the inverse
of a RenamePath is not built"*: `prikk mv` authors renames, and their inverse is not built.
[`rollback-preview`](undo.md#rollback-preview) and [`rollback-draft`](../../guide/rollback/rollback-draft.md) read the same plan, so a rename anywhere in the chain refuses them with the same sentence;
replay, by contrast, applies a rename (`checkout --patch-plan` and `--patch-materialize` exit `0` on a chain that holds one). There is no inverse of `CreateSymlink`, and it is not a node-model gap, an authoring one:
symlink authoring is refused outright, so there is nothing in ordinary history for it to act on (DC-73).

Safety boundaries:

- The command is read-only.
- The inverse Patch is not written to the object store.
- The reported inverse Patch ID is only an unsigned deterministic planning hint.
- It has none of [what a rollback does not have](../../guide/rollback/rollback-draft.md#what-a-rollback-does-not-have).

## `rollback-preview`

`prikk rollback-preview` is a non-mutating rollback preview for the supported patch-operation subset.

The command is:

```sh
prikk rollback-preview [path] [--ref REF]
```

`--ref` takes any published ref, not only a branch — a tag ref resolves through its tag object to
the Block it names, so `--ref tags/v1` previews the rollback of the tagged Block. See
[inverse planning](undo.md#inverse-plan), which shares the resolution.

The preview performs two read-only validations:

1. derive the unsigned inverse Patch payload for the supported operation subset;
2. replay the current target state from the supported single-parent block chain.

It then compares the current replayed state with the empty state before the replayed chain: rollback
reaches back to the chain's first block, and a checkpoint snapshot never moves that target. The result is a file-level preview of what rollback would need to create, delete, or
replace.

No repository state is changed. The command does not write objects, append WAL records, publish
refs, or modify the worktree.

The operations it covers, and the ones it refuses (a `RenamePath` anywhere in the chain refuses the preview), are those of
[inverse planning](undo.md#inverse-plan). To act on the preview, [`rollback-draft`](../../guide/rollback/rollback-draft.md)
appends the inverse to the active WAL. What a rollback does not have (a rollback ref, an authorization or audit
policy, the merge analysis) is stated once, on [that page](../../guide/rollback/rollback-draft.md#what-a-rollback-does-not-have).

## `rollback-draft`

See [Rollback Draft](../../guide/rollback/rollback-draft.md).

## `rollback-draft-verify`

See [Rollback draft verification](../../guide/rollback/rollback-draft.md#rollback-draft-verification).

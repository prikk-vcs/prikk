# Supported Patch Inverse Planning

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
[`rollback-preview`](../rollback/rollback-preview.md) and [`rollback-draft`](../rollback/rollback-draft.md) read the same plan, so a rename anywhere in the chain refuses them with the same sentence;
replay, by contrast, applies a rename (`checkout --patch-plan` and `--patch-materialize` exit `0` on a chain that holds one). There is no inverse of `CreateSymlink`, and it is not a node-model gap, an authoring one:
symlink authoring is refused outright, so there is nothing in ordinary history for it to act on (DC-73).

Safety boundaries:

- The command is read-only.
- The inverse Patch is not written to the object store.
- The reported inverse Patch ID is only an unsigned deterministic planning hint.
- It has none of [what a rollback does not have](../rollback/rollback-draft.md#what-a-rollback-does-not-have).

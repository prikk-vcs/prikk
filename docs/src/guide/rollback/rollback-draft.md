# Rollback Draft

`prikk rollback-draft` appends an explicit rollback-draft Patch for the supported patch-operation subset.

The command is:

```sh
prikk rollback-draft --append-inverse [path] [--ref REF] -m "rollback message"
```

The command performs the same supported inverse validation used by `inverse-plan` and
`rollback-preview`, marks the inverse Patch payload as `PatchPurpose::RollbackDraft`, signs it with a
real role-bound Ed25519 AUTHOR signature, then appends the Patch envelope to the active WAL. Key material
uses the same key material as `prikk commit`: the AUTHOR seed from your key directory (or
`PRIKK_AUTHOR_SEED_FILE`), with `PRIKK_AUTHOR_KEY_ID` naming the key id.

Safety rules:

- `--append-inverse` is required.
- `-m <message>` is required and must not be empty.
- the target ref must be published and must resolve to a supported single-parent block chain.
- the supported replay/inverse subset must validate successfully.
- the active WAL must be empty.
- the active WAL must not contain a trailing partial record.

What it mutates:

- appends one AUTHOR-signed rollback-draft Patch envelope to `.prikk/active/default/queue.wal`.

What it does not mutate:

- it does not write object files directly.
- it does not publish refs.
- it does not modify the worktree.
- it does not authorize rollback by policy.

A pre-seal verification command checks the draft against the inverse derived now:

```sh
prikk rollback-draft-verify [path] [--ref REF]
```

After reviewing and verifying the draft, `seal` publishes it like any queued patch:

```sh
prikk seal --allow-no-audit
```

`prikk log` and `prikk verify` classify the sealed Block as a rollback Block when it contains Patch
objects with `PatchPurpose::RollbackDraft`. The inverse covers the whole chain, back to its first block
(what [`rollback-preview`](rollback-preview.md) shows), so the sealed draft takes the ref to the empty state.
The worktree is not changed by the draft or the seal; the draft says so and names `prikk branch switch <ref>`,
which applies it.

Supported inverse operation subset:

- `CreateFile` -> `DeleteFile`
- `DeleteFile` -> `CreateFile`
- deterministic arbitrary-span `EditText` -> `EditText`
- `ReplaceBinary` -> `ReplaceBinary` (old/new blob swapped; DC-73)
- `ChangePerm` -> `ChangePerm` (old/new mode swapped; DC-73)

Not supported:

- `RenamePath` inverse — `commit` authors `RenamePath` from a `prikk mv` declaration, but inverse
  planning for it is not implemented: `inverse-plan`, `rollback-preview` and `rollback-draft` on a ref
  with a rename **anywhere in its chain** refuse with `error: unsupported object type: inverse planning
  for RenamePath awaits a rename authoring path` (DC-73)
- `CreateSymlink` inverse — not a node-model gap, an authoring one: symlink authoring is refused
  outright, so there is nothing in ordinary history for it to act on (DC-73)

There is no rollback-specific ref publication or reflog, no authorization or audit policy for a
rollback, and no commutation, confluence or conflict witnesses. The command's own notes say these
*"remain later PRs"*; nothing on the ROADMAP schedules them.

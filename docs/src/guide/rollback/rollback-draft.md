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

A pre-seal verification command checks the draft against the inverse derived now ([below](#rollback-draft-verification)):

```sh
prikk rollback-draft-verify [path] [--ref REF]
```

After reviewing and verifying the draft, `seal` publishes it like any queued patch:

```sh
prikk seal --allow-no-audit
```

`prikk log` and `prikk verify` classify the sealed Block as a rollback Block when it contains Patch
objects with `PatchPurpose::RollbackDraft`. The inverse covers the whole chain, back to its first block
(what [`rollback-preview`](../../reference/commands/undo.md#rollback-preview) shows), so the sealed draft takes the ref to the empty state.
The worktree is not changed by the draft or the seal; the draft says so and names `prikk branch switch <ref>`,
which applies it.

The inverse operations, and the ones with none (a ref with a `RenamePath` **anywhere in its chain** refuses with `error: unsupported object type: the inverse of a
RenamePath is not built`), are those of [inverse planning](../../reference/commands/undo.md#inverse-plan).

## What a rollback does not have

This is the book's one statement of it; the other pages link here. A rollback has no rollback-specific ref publication or reflog, and no authorization or audit
policy for a rollback. A sealed rollback is an ordinary block on an ordinary ref, and `seal` publishes it like any queued patch. Rollback does not run the merge analysis
(commutation, confluence, conflict witnesses: [Patch Algebra](../../reference/patch-algebra.md)) against later history: the draft is checked against the inverse derived now, and nothing else.
Nothing on the ROADMAP schedules any of it.

## Rollback draft verification

`prikk rollback-draft-verify` is a non-mutating verification step for rollback drafts that are waiting in
the active WAL.

```sh
prikk rollback-draft-verify [path] [--ref REF]
```

The command verifies that:

- the active WAL has no trailing partial record;
- the active WAL contains exactly one record;
- the record is a Patch envelope;
- the Patch payload carries `PatchPurpose::RollbackDraft`;
- the Patch carries an AUTHOR signature and reports its real key id;
- the Patch payload decodes under the currently supported replay subset;
- the Patch payload exactly matches the inverse Patch currently derived from the selected ref.

This makes the rollback draft path easier to audit before `seal --allow-no-audit` publishes the active WAL
into a block. With no record, or more than one, it refuses: `rollback-draft-verify requires exactly one
active WAL record` (exit `1`).

### Repository verification integration

`prikk verify` also counts active WAL records classified as rollback drafts. For those records, verification decodes the Patch payload purpose and the supported replay subset. This check is intentionally weaker than `rollback-draft-verify` because repository-level verification has no selected ref target.

`prikk verify` also counts sealed rollback Blocks and sealed rollback Patch references after a rollback draft has been sealed.
The broader repository verification and doctor diagnostic boundary is described in the
[integrity and recovery diagnostics](../../reference/integrity-recovery.md) reference.

### What it does not check

It checks the draft against the inverse plan only: not the worktree, and none of [what a rollback does not have](#what-a-rollback-does-not-have).

## Sealed rollback history

Prikk classifies rollback Patch objects, read-only, after `seal` puts them into a normal Block.

Rollback identity lives in the Patch payload as `PatchPurpose::RollbackDraft`; it is not encoded in an
AUTHOR key id. When a sealed Block references such a Patch, Prikk verifies that the Patch payload decodes
under the supported replay subset and then classifies the Block as a rollback Block for history and
verification output.

A rollback marker in an AUTHOR key id is not recognized: only `PatchPurpose::RollbackDraft` classifies a
Patch as a rollback.

### CLI

```sh
prikk log [path] [--ref REF]
prikk verify [path]
```

`prikk log` reports, in each history entry, a `rollback-block` line (`true` or `false`) and a `rollback-patches` line (the count), among its other lines:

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

`prikk verify` reports repository-wide counts:

```text
checked rollback blocks: N
checked sealed rollback patches: N
checked rollback draft WAL records: N
```

The sealed counts cover persisted Blocks and Patch objects. The active draft count covers the active WAL before seal.

### Scope

This is classification only: there are no rollback-specific seal semantics ([what a rollback does not have](#what-a-rollback-does-not-have)), and a sealed rollback reaches the worktree
through `prikk branch switch`, like any other change to the branch (above).

# Sealed Rollback History

Prikk classifies rollback Patch objects, read-only, after `seal` puts them into a normal Block.

Rollback identity lives in the Patch payload as `PatchPurpose::RollbackDraft`; it is not encoded in an
AUTHOR key id. When a sealed Block references such a Patch, Prikk verifies that the Patch payload decodes
under the supported replay subset and then classifies the Block as a rollback Block for history and
verification output.

A rollback marker in an AUTHOR key id is not recognized: only `PatchPurpose::RollbackDraft` classifies a
Patch as a rollback.

## CLI

```sh
prikk log [path] [--ref REF]
prikk verify [path]
```

`prikk log` reports, per history entry:

```text
rollback-block: true|false
rollback-patches: N
```

`prikk verify` reports repository-wide counts:

```text
checked rollback blocks: N
checked sealed rollback patches: N
checked rollback draft WAL records: N
```

The sealed counts cover persisted Blocks and Patch objects. The active draft count covers the active WAL before seal.

## Scope

This is classification only. There are no rollback-specific refs, rollback authorization or audit
policy, or rollback-specific seal semantics; a sealed rollback reaches the worktree through
`prikk branch switch`, like any other change to the branch ([Rollback Draft](rollback-draft.md)).

# Non-Goals

This page lists what prikk **refuses for good**: a decision exists, and the answer is *no, not ever*. Automation may not do it, the design deliberately creates nothing that would be needed for it, or the supported surface is scoped to leave it out. What is not built, and not refused, is in [Current State](current-state.md). Each entry below gives the decision in short and points to the page that holds the full statement.

## Automatic conflict resolution

Automation may not author a conflict resolution on a person's behalf. A resolution is itself a signed patch, and signing on someone else's behalf is what the signing model exists to prevent. It is not a gap that a later release closes.

The full statement: [Conflict Resolution Is Refused By Design](patch-algebra.md#conflict-resolution-is-refused-by-design).

## Repository identity

There is no repository identifier, no peer identity and no origin field in any persisted object. This is not because none was built yet: the design never creates anything for a later release to add trust *around*. Identity lives only in signer keys and patch ids. The object code `0x0A`, the code of a removed object type, is retired for good and is never reassigned.

The full statement: [Trust Roots and Roles](trust-threat-model.md#trust-roots-and-roles).

## What is not on this page

These are not refused, because no decision says the answer is permanently no:

- **Network transport.** Today prikk moves no bytes itself, and an artifact travels over a channel you choose ([Current State](current-state.md)).
- **Semantic merge.** There is none.
- **Symlink authoring.** `prikk commit` refuses a symlink (*worktree symlink authoring is out of scope*).

The weaker anchoring of a path on Windows, which has no call that resolves a name against a held directory handle, is a constraint of the platform and not a decision of the project: [Platforms](platform-support.md).

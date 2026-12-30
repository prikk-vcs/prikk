# Non-Goals

This page lists what prikk **refuses for good**: a decision exists, and the answer is *no, not ever*. Automation may not do it, the design deliberately creates nothing that would be needed for it, or the supported surface is scoped to leave it out. What is not built, and not refused, is in [Current State](current-state.md). Each entry below gives the decision in short and points to the page that holds the full statement.

## Automatic conflict resolution

Automation may not author a conflict resolution on a person's behalf. A resolution is itself a signed patch, and signing on someone else's behalf is what the signing model exists to prevent. It is not a gap that a later release closes.

The full statement: [Conflict Resolution Is Refused By Design](patch-algebra.md#conflict-resolution-is-refused-by-design).

## Repository identity

There is no repository identifier, no peer identity and no origin field in any persisted object. This is not because none was built yet: the design never creates anything for a later release to add trust *around*. Identity lives only in signer keys and patch ids. The object code `0x0A`, the code of a removed object type, is retired for good and is never reassigned.

The full statement: [Trust Roots and Roles](trust-threat-model.md#trust-roots-and-roles).

## The library crates are not a supported dependency surface

The seven library crates behind the `prikk` command (`prikk-store`, `prikk-object`, `prikk-crypto`, `prikk-hash`, `prikk-error`, `prikk-ffi` and `prikk-replay`) are implementation detail and not a product of their own: the `prikk` command is the one supported surface. They are published so that `prikk` can be installed from crates.io. This is a scope decision, stated apart from the note of each crate's own README that its API may change without notice before 1.0. A tool that builds on prikk builds on the command line's `--format json` output ([JSON](json.md)).

The decision: the published-crate-posture review. The full statement: each crate's own README, for example [`prikk-store`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/README.md).

## What is not on this page

These are not refused, because no decision says the answer is permanently no:

- **Network transport.** Today prikk moves no bytes itself, and an artifact travels over a channel you choose ([Current State](current-state.md)).
- **Semantic merge.** There is none.
- **Symlink authoring.** `prikk commit` refuses a symlink (*worktree symlink authoring is out of scope*).

The weaker anchoring of a path on Windows, which has no call that resolves a name against a held directory handle, is a constraint of the platform and not a decision of the project: [Platforms](platform-support.md).

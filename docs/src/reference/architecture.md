# Architecture

How prikk is put together: which crate owns what, which way dependencies point, and where the boundaries that matter are enforced. The objects themselves, and how they change over time, are in [Data Model Lifecycle](data-model-lifecycle.md).

## Crate graph

Dependencies point strictly downward. There are no cycles, and each crate depends only on layers beneath it.

```mermaid
graph TD
    CLI["<b>prikk</b><br/>CLI surface"]
    STORE["<b>prikk-store</b><br/>repository, WAL, refs, verify, merge"]
    REPLAY["<b>prikk-replay</b><br/>node lifecycle state"]
    OBJECT["<b>prikk-object</b><br/>canonical encoding, object identity"]
    CRYPTO["<b>prikk-crypto</b><br/>Ed25519"]
    HASH["<b>prikk-hash</b><br/>SHA-256"]
    ERROR["<b>prikk-error</b><br/>error taxonomy"]
    FFI["<b>prikk-ffi</b><br/>Windows and macOS system calls"]

    CLI --> STORE
    CLI --> CRYPTO
    CLI --> OBJECT
    CLI --> HASH
    CLI --> ERROR
    STORE --> REPLAY
    STORE --> CRYPTO
    STORE --> OBJECT
    STORE --> HASH
    STORE --> ERROR
    STORE -.->|"Windows, macOS"| FFI
    REPLAY --> OBJECT
    REPLAY --> HASH
    REPLAY --> ERROR
    CRYPTO --> ERROR
    OBJECT --> HASH
    OBJECT --> ERROR
```

| Crate | Owns | Does **not** own |
|---|---|---|
| `prikk-error` | The error taxonomy every layer returns | Anything else: it has no dependencies |
| `prikk-hash` | SHA-256, over the audited `sha2` crate (a first-party implementation is kept test-only, as a reference) | Object identity rules |
| `prikk-crypto` | Ed25519 signing and verification | Who is trusted, or when to sign |
| `prikk-ffi` | The one crate that writes `unsafe`. On Windows: a file's identity, change time and current path, process liveness, a rename that does not replace, a process's start time and the machine's identity. On macOS: a process's start time and the machine's identity. Nothing on Linux | Any decision; it has no `prikk` dependency |
| `prikk-object` | Canonical encoding, object id derivation, payload shapes and their validation | Storage, I/O, policy |
| `prikk-replay` | Node lifecycle state: what exists, what is tombstoned. It is internal, not a stable external Rust API | Where state is stored |
| `prikk-store` | The repository: object store, WAL, refs, verify, patch algebra, merge, filesystem durability | Command-line parsing and presentation |
| `prikk` | CLI surface, argument parsing, output | Any rule: it delegates every decision downward |

## Dependency boundary, enforced not documented

The check allows these third-party dependencies:

| Crate | Third-party dependencies |
|---|---|
| `prikk-store` | `getrandom`, `rustix` |
| `prikk-crypto` | `ed25519-dalek`, `getrandom` |
| `prikk-hash` | `sha2` |
| `prikk-object` | `unicode-normalization`, `unicase` (Unicode normalization and case folding for repository paths) |
| `prikk-ffi` | `windows-sys` (Windows only), `libc` (macOS only: a process's start time and the machine's identity, for lock liveness) |
| `prikk-error`, `prikk-replay`, `prikk` | none |

This is checked, not a convention. `prikk-release-policy boundary-check` resolves the real package graph from the root manifest and fails the build on any addition, so a new dependency of a product crate is a decision and not an implementation detail.

## The mutation pipeline

Every change to sealed history follows one path. Each stage is separately durable, and the repository is consistent if the process stops between any two of them.

```mermaid
flowchart LR
    WT["Worktree<br/><i>ordinary files</i>"]
    WAL["Active WAL<br/><i>uncommitted patches</i>"]
    OBJ["Object store<br/><i>content-addressed</i>"]
    REF["Ref<br/><i>published tip</i>"]

    WT -- "commit<br/>author signs" --> WAL
    WAL -- "seal<br/>maintainer signs" --> OBJ
    OBJ -- "publish<br/>compare-and-swap" --> REF
```

- **commit** turns worktree differences into a signed patch in the active WAL. The **author** signs.
- **seal** persists the WAL's patches as objects and builds a block over them. The **maintainer** signs the block. Several commits can be queued and sealed together.
- **publish** advances the ref by compare-and-swap against its expected previous state, so a concurrent writer is not silently overwritten.

The two signatures are separate roles by construction: an author cannot seal, and a maintainer who seals another author's work never re-signs that author's patches.

## Repository layout

Under `.prikk/`, the object containers, the ref containers and the trust store are authoritative, and `cache/` is rebuildable derived state that is never a root of trust. Every path is classified in [Repository Layout](repository-layout.md#authority-model). A cache is never a root of trust by requirement: `BlockSummaryCache` uses the canonical codec for reproducibility, and is excluded from block identity.

## Where the platform boundary sits

Read-only commands and mutation both run on Linux, macOS and Windows. Each platform's implementation of the durability contract sits behind one dispatch point, so a platform is one more arm there and not a rewrite of the mutation layer. A repository authored on Linux, mutated on Windows and verified on Linux must produce byte-identical object ids. What differs on Windows (no `openat`, so anchored resolution is a validated path walk with the anchor's identity checked against a retained handle) and the residual gaps are in [Platforms](platform-support.md).

## Where the unsafe-code boundary sits

Every crate in the workspace but one forbids unsafe code through the workspace lint table, and each member inherits it. One crate is named as the exception, never inferred from what a crate happens to do: `prikk-ffi`, which holds every call the operating system needs that safe Rust cannot make. It re-declares the rest of the workspace lints itself, with `undocumented_unsafe_blocks` at `forbid`. Code that prikk depends on runs `unsafe` too (`rustix`'s own FFI on Linux and macOS). The `forbid` governs code that prikk writes.

**The boundary is a gate.** `prikk-release-policy boundary-check` fails the build if a second crate is named exempt, if a non-exempt crate drops workspace lint inheritance, or if the exempt crate opts out of inheritance without re-declaring `undocumented_unsafe_blocks = "forbid"` in its own manifest. That lint is enabled once at the workspace root, because the one crate that may write `unsafe` could otherwise switch off its own `SAFETY:` comment requirement by deleting a line.

**What the gate cannot see** is left to human review: that a foreign function declaration matches the real platform ABI, what a `SAFETY:` comment says, and whether a comment still justifies the code beneath it after an edit. A green `boundary-check` proves none of these.

## Verification is the trust boundary

`prikk verify` re-derives rather than trusts. It recomputes object ids from canonical bytes, re-derives block state roots from lineage, and re-checks that a merge block's recorded baseline is a common ancestor of both parents. It has two limits:

- It confirms **structural and cryptographic** validity. It does not re-derive that a change was the *right* change: that rests on the maintainer's signature, for a merge as for an ordinary commit.
- It checks the AUTHOR signature of every reachable patch against the key material that is recorded. This is trust-on-first-use continuity, not first-contact authenticity: there is no repository-wide AUTHOR trust policy (an allowlist) the way MAINTAINER keys have one. An author key can be retired in one repository of format 12. No other repository learns of it, and an archive does not carry it. prikk has no revocation that reaches other repositories, no rotation and no expiry for author keys; see [Retiring an AUTHOR Key](trust-threat-model.md#retiring-an-author-key-and-work-taken-back).

## Known architectural costs

- **Node lifecycle state grows with the cumulative history**, not with the current tree ([why](data-model-lifecycle.md#lifecycle-a-node)). prikk has no way to forget a node.
- **`commit` cost is not bounded independently of the size of the repository** ([What scale to expect](current-state.md#what-scale-to-expect)).
- **The cost of a merge, scoped to the size of the active block, is argued and not benchmarked.**
- **Windows' anchored path resolution cannot close the window between two path components that `openat` closes on Linux and macOS.** It matters only against a concurrent local attacker ([Platforms](platform-support.md)). The negative controls of the durability guarantees are only partly shown on Windows; [Platforms](platform-support.md) has the table, guarantee by guarantee.
- **A text span in a patch of schema 1 or 2 has an identity that includes its position among identical occurrences**, recomputed against the buffer in front of it. Such a patch rests on an invariant: each `EditText` is authored against the state its predecessors produced. Every authoring path upholds it, so no user-facing path reaches the failure, and a sequence that breaks it is refused as *sequence operations do not compose against a shared baseline*. A patch of schema 3 or later carries a content-unique span identity that does not depend on the invariant. Existing history keeps the old rule.

## What the block design trades, and what it does not

Patch-theoretic systems can fail by **the exponential merge of Darcs's earlier formats**. Their patches are *context-dependent*: reordering two of them means **commuting** one into an equivalent that applies in the other's context, and resolving conflicts means searching those orderings.

**Prikk cannot have that failure mode, by construction.** Its operations are addressed by identity and applied wherever their anchors still stand. Every operation names a stable node id, and `EditText` identifies its span by content anchors, with `presentation_hint_line` excluded from algebraic identity. A patch moves between lineages **without transformation**, which is also why a merge can adopt patches byte for byte with their author signatures intact. There is no commutation search to explode.

The second half is a refusal, not cleverness. The patch algebra proves confluence only for a **conservative subset** it can prove, and returns a typed conflict witness for everything else. **Cost is bounded by refusing hard cases, not by exploring them.** Sealing history into immutable blocks keeps that reasoning inside the active working set, which is capped (`PRIKK_ACTIVE_PATCH_LIMIT`, in the [FAQ](../guide/faq.md)).

**The mechanism that bounds patch cost has a cost of its own.** History is sealed into a chain that carries state roots, and `verify` must re-derive those roots to check them. It derives each block's state **once, forward from its already verified parent, and memoizes**, and not from genesis for each block. So its cost is linear in the number of sealed blocks. A test fails if the number of full index decodes during `verify` grows with the size of the repository.

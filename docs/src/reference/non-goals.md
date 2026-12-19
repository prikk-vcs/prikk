# Non-Goals

This page collects, in one place, every decision this project has made to **permanently refuse**
building something — as distinct from work that is merely **unscheduled**.

**Refused** means a decision exists, and the answer is *no, not ever*: automation is not permitted
to do it, the design deliberately does not create the thing that would be needed, or the project
has scoped its supported surface to exclude it. **Deferred** means the opposite: the thing may be
built, nobody has scheduled it, and it lives in [`ROADMAP.md`](https://github.com/prikk-vcs/prikk/blob/main/ROADMAP.md)
instead — the project's planning authority for everything that is open, not refused.

**This page does not restate its sources.** Each entry below is a pointer to the page that carries
the authoritative decision, plus the citation behind it. If you cannot find a decision behind a
claim of "refused" anywhere in this project, it is not a non-goal — it is an opinion, and it does
not belong here or anywhere else as though it were settled.

## Automatic conflict resolution

Automation may not author a conflict resolution on a person's behalf. A resolution is itself a
signed patch, and signing on someone else's behalf is exactly what this project's signing model
exists to prevent — not a feature gap that a future increment closes.

**Decision:** the signing-authority rule of DC-35 (automation cannot occupy an accountable approval identity), applied at the patch layer by DC-74 (merge execution). DC-35's release-governance design was archived on 2026-09-13 as not applicable to v0, under [RFC 152, how prikk releases](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/152-how-prikk-releases.md), which is the release-authority decision; the rule stated here is a statement about patches, not about releases.
**Full statement:** [Conflict Resolution Is Refused By
Design](patch-algebra.md#conflict-resolution-is-refused-by-design).

## Repository identity

There is no repository identifier, no peer identity, and no origin field anywhere in a persisted
object — not because nobody built one yet, but because the design never creates anything for a
future increment to add trust *around*. Identity lives only in signer keys and patch ids.

**Decision:** the repository-identity settlement (RFC 115's own investigation). The object code
`0x0A`, formerly `ProjectGenesis`, is permanently retired and must never be reassigned.
**Full statement:** [Trust Roots and Roles](trust-threat-model.md#trust-roots-and-roles).

## The library crates are not a supported dependency surface

The seven library crates behind the `prikk` CLI (`prikk-store`, `prikk-object`, `prikk-crypto`,
`prikk-hash`, `prikk-error`, `prikk-ffi`, `prikk-replay`) are implementation detail, not a product
of their own — the `prikk` CLI is the one supported surface. This is a scope decision, stated
independently of the API-stability disclaimer each crate's own README also carries for the period
before `prikk` reaches 1.0.

**Decision:** the published-crate-posture review (2026-08-26).
**Full statement:** each crate's own README, e.g.
[`prikk-store`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/README.md).

## What is not on this page

**Networked transport is deferred, not refused.** RFC 116 states it in deferral terms ("deferred," "in this
increment," "if a protocol is later wanted"), and `ROADMAP.md` now says the same: its Sync theme reads
"deferred by RFC 116's accepted ruling, not settled shut", and its open-work table lists network transport
as deferred, "in its own crate if ever". What is settled is narrower: today prikk moves no bytes itself, and
an artifact travels over a channel you choose ([Current State](current-state.md)). A decision that the
answer is permanently no does not exist, so it is not on this page.

**A handful of other candidates were checked and did not hold up as citable refusals**: semantic
merge (`ROADMAP.md` cites DC-16, but DC-16's own non-goals section scopes what *that RFC* builds,
the same way every RFC scopes itself — it does not rule that semantic merge will never be built);
DC-57's merge-scope bounding (the same self-scoping pattern); the Windows durability gap with no
`openat` equivalent (a platform constraint, not a project decision); and symlink authoring
(Data Model Relationships and Lifecycle says it is out of scope, and `ROADMAP.md` lists it under
"Product gaps by design — unscheduled", since DC-32; neither says it will never be built). None of these carry a
decision stating the answer is permanently no.

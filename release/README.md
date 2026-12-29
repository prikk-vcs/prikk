# Release Policy Data

This directory contains machine-readable contracts and review fixtures for the release policy in
[`docs/src/reference/release-compatibility.md`](../docs/src/reference/release-compatibility.md).
They do not claim that a hosted-service action or signer bootstrap has passed.

Run the tracked policy audit from the repository root:

```console
cargo run --locked -p prikk-release-policy -- check
```

The Rust workspace tool derives the outcome of every
release-evidence fixture, and fails when a computed outcome differs from its `expected` value. (RFC
119 track A parked the signer/challenge suites and track B removed the release-state suite outright
-- see `docs/src/reference/release-compatibility.md`'s Core Caveats.) Its focused Draft 2020-12
evaluator implements every schema
keyword used by the tracked release-evidence schema, fails closed on an unknown keyword, and uses strict
JSON value equality. It asserts canonical UTC `date-time` values rather than treating `format` as
annotation-only. Every policy JSON entry path rejects duplicate object names at any nesting depth before
schema or semantic validation. Raw parser boundary vectors cover valid unique names and duplicate names
at top level, through escaped-equivalent member spelling, at nested level, inside an array object, and in
schema-, evidence-, and fixture-shaped inputs. A malformed-JSON control keeps syntax errors distinct
from duplicate-name errors. Separate semantic checks cover relations JSON Schema cannot express,
including exact signer-proof coverage and append-only snapshot history. Running the command does not
create bytecode in the worktree.

RFC 119 track B removed the Python implementation this tool once migrated from, along with
`differential-check` (the command that compared the two) and `release/observe-policy.py`,
`release/check-policy.py`, and the `release/policy_check/` package it invoked. The Rust command
above is the sole authoritative policy check; `release/oracle/python-observations-v1.json` remains
as a frozen historical baseline it is still cross-checked against, not a live Python re-run.

## The tool's commands, and the files here

`check` is one command of the tool, the workspace crate `prikk-release-policy` (`tools/release-policy`). The others:

| Command | What it does |
|---|---|
| `oracle-check` | Verifies the frozen oracle in `oracle/`: the manifest, the packs, the lengths and digests of the files they name, and the coverage inventory; `--self-test` adds the tool's own controls |
| `boundary-check` | The workspace rules: members, dependencies, the `unsafe` boundary, RFC file naming and lifecycle, the changelog history, the published packages and what each ships |
| `reference-check` | Every place that names the policy command or a publication command, against the two inventories below; the minimum-Rust-version sentences; the table of crash tests in the durability page |
| `size-check` | A production file over the size limit has to be a recorded decision |
| `notices-check`, `notices-generate` | Compare, or rewrite, `THIRD-PARTY-NOTICES` from the resolved dependency graph |
| `produce-release-evidence` | Builds a release-evidence document from observations read from a file |
| `release-notes`, `generate-installer`, `generate-aur` | Used by the release workflow: assemble a release's notes, and write the installer scripts and the two AUR packages' `PKGBUILD` files |
| `ci-status-check` | Used by the release workflow: requires the latest CI run of a commit on `main` to have completed successfully |

What is in this directory besides this file:

- `schemas/` and `fixtures/`: the release-evidence schema and its cases, described under Distribution Evidence below. `fixtures/` also holds the signer cases and `release-state-cases.json`, which `check` does not run (see Signer Transactions and Release State below).
- `oracle/`: the frozen oracle that `check` and `oracle-check` read: `oracle-manifest-v1.json` and its schema, `packs/` (the cases that run), `parked-cases-v1.json` and `parked-packs/` (the cases that do not), `python-observations-v1.json` (the frozen baseline), `reason-map-v1.json` and `coverage-inventory-v1.json`.
- `release-policy-command-inventory-v1.json`: the places that name the policy command, which `reference-check` holds to what the files say.
- `publication-command-inventory-v1.json`: the only argument lists a procedure may use to package a crate and to publish it, one pair for each of the eight published packages.

## Signer Authority

There is no authority file. In v0 one maintainer key signs every release tag, and the tag is verified before it is pushed; the procedure is in [How prikk releases](../docs/src/reference/release-compatibility.md#how-prikk-releases). A list of release keys is made when a second maintainer has a release key, and the transaction rules below are the frozen model of how a change to such a list is checked.

## Signer Transactions

**Parked.** `check` does not run the rules of this section, of *Proof-of-possession challenge v1* or of *Protected-branch equivalent*. The suites that hold them (`signer-authority`, `signer-authority-live`, `signer-challenge`, `signer-governance`) are listed in `oracle/parked-cases-v1.json` with the condition that brings them back. What follows is the frozen model, and the fixtures it names are not run.

Transaction effect is derived from normalized old/new fingerprint sets before checking the declared
type:

| Effect | Set relation | Proof state |
|---|---|---|
| Bootstrap | old empty; new non-empty | `verified` |
| Addition | new adds fingerprints and removes none | `verified` |
| Replacement | new adds and removes fingerprints | `verified` |
| Removal-only | new is a strict subset | `not-applicable` with reason |
| Classification-only | old and new sets equal | `not-applicable` with reason |

Authority proof and later release-tag verification are separate evidence fields because they may refer
to different signers. A transaction introducing multiple fingerprints records a separate proof result
for every introduced primary fingerprint. The positive and forbidden transaction rows are in
[`fixtures/signer-governance-cases.json`](fixtures/signer-governance-cases.json).

A development-stage authority row references one canonical governance evidence document containing the
transaction type, old/new signer sets and authority blobs, proofs, approvals, record, and hold state. It
does not combine a signer transaction with a separate unrelated hold transaction.

### Proof-of-possession challenge v1

The signer creates an OpenPGP detached signature over these exact ASCII bytes, including the final LF:

```text
prikk-release-signer-proof-v1
repository=https://github.com/prikk-vcs/prikk
primary_fingerprint=<40-or-64-uppercase-hex>
role=official-release
authority_revision=<40-or-64-lowercase-git-object-id>
nonce=<64-lowercase-hex>
issued_at=<YYYY-MM-DDTHH:MM:SSZ>
expires_at=<YYYY-MM-DDTHH:MM:SSZ>
```

There are no extra fields, spaces, blank lines, alternate newline encodings, or missing final LF. The
nonce is 32 random bytes represented as lowercase hex and is not secret. `expires_at` must be later than
`issued_at` and no more than 24 hours later. Verification rejects an issue time more than five minutes
in the future and rejects at or after the exclusive expiry instant. `authority_revision` identifies the
immutable candidate authority-change commit under review; the resulting branch commit and review record
map back to it.

The verifier extracts the full primary fingerprint, checks it against `primary_fingerprint`, and records
the exact verifier result. An excluded local review-request file is never challenge authority.
Golden exact-byte, freshness, signer-binding, and malformed-input cases are in
[`fixtures/signer-challenge-cases.json`](fixtures/signer-challenge-cases.json).

### Protected-branch equivalent

If observed protected-branch review controls are unavailable, an architect-reviewed equivalent must
record the immutable authority revision, both accountable natural-person approvals, an observed no-
bypass review path or declared administrator-override incident, and the resulting branch commit. Missing
evidence blocks release.

## Release State

RFC 119 track B removed the release-state audit outright (NEVER, not parked): it was the
three-authority release-lane state machine, superseded 2026-08-24 by a proposal-authorize-execute
procedure that matches how releases are actually cut. No release-state check runs today, and nothing reads `fixtures/release-state-cases.json`, which stays in the tree.

## Distribution Evidence

[`schemas/release-evidence-v1.schema.json`](schemas/release-evidence-v1.schema.json) defines the strict
structure of append-only release evidence snapshots. The schema checks required/unknown fields and
basic value grammar. A predecessor digest covers the exact observed bytes of the immutable prior JSON
asset, including whitespace, key order, and final newline. The parsed snapshot must equal the JSON value
decoded from those same bytes; unrelated bytes cannot certify it. Parsed/re-serialized JSON is not
release identity.
Cross-snapshot sequence, predecessor digest, immutable identity, normalized signer-
set difference, cumulative-attempt, checksum equality, and completion rules are enforced separately by
the policy audit because JSON Schema alone cannot establish them. The positive and negative schema and
sequence corpus is [`fixtures/release-evidence-cases.json`](fixtures/release-evidence-cases.json).

The `release-evidence-*.json` files under `fixtures/` are synthetic base documents for pending, partial,
complete, superseded, and governance-hold corpus rows. Their zero Git ids and 0.18.0 values are
placeholders, not release evidence or a release claim. Active governance may be recorded with no end or
lift. Later snapshots may fill classification, hold end, and lift fields after the minimum interval;
once recorded, those fields are immutable, and an active hold always blocks `complete`.

Tag verification has status-independent coherence rules. `not-observed` carries no detail. `verified`
carries the signer fingerprint, authority path/blob, and verifier result. `failed` carries the authority
path/blob and verifier result, while its signer fingerprint may be absent when extraction was ambiguous.
Once observed, status and recorded details are immutable. Every successor snapshot strictly appends at
least one operation attempt while preserving the complete prior attempt prefix.

No release evidence file exists yet. Absence means distribution is `pending`, never `complete`.

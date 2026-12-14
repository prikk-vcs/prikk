# Release 0.68.0 preparation, as one series: the dev team's part

**LIVE: owner-authorized 2026-12-14.** The owner said *"Yes."* to the architect's question: *shall I start the 0.68.0 release
preparation with the dev team (preparation only, no tag or publishing)?*

**The architect's reading:** this authorizes P0 to P3, ending in a candidate commit prepared locally. The external architect's
candidate review, the tag, crates.io and the letters each need the owner's word again.

**0.68.0's scope, built and accepted.** The theme: *"what a repository keeps, it can check, carry and restore; and a merge finds its own
base"*. The reviews are `.git-exclude/reviewed/0.68.0-series-{1b,1c,1d,1e,1f,2,3,3b}-review-v1.md`, and Series 1a's is in the ROADMAP row.

| part | what |
|---|---|
| Series 1 (security first) | **S1** a received signature's `created_at` is written as 0 (the id `signature-created-at-not-zero` retired); **S2** `archive import` writes only what it checked; **S3/S4** a ref log's `RefUpdate` signature limit, and `archive verify` counts signatures; **S5** one public key, one key id (`maintainer-key-bound-to-another-id`; `also_adopted_as`; `PRIKK-DOCTOR-ENDED-KEY-STILL-ADOPTED`); **1f** the new-key route on every platform |
| Series 2 | **M1** `--baseline-block` is optional; `merge-base-ambiguous` |
| Series 3 and 3b | `trust export` reads once; `remove` of a key that is not adopted says one sentence, and a retired key is refused; errors name their path; the history note names what its cost grows with |

Follow `release-prep-handoff-template.md`. This file fills in its blanks.

| | |
|---|---|
| version | **0.68.0**: a minor (v0 policy: runtime code changes). **No repository-format step, no new command, no new JSON schema** (`trust-list-v1` gains a field; two new `refusal-v1` ids; one retired). **One flag becomes optional.** P1 checks all of these |
| CHANGELOG | **no theme line** (RFC 161 §3: the section opens with `### Security`); the theme goes in the release commit's subject |
| CHANGELOG date | the day P3 lands; re-dated in the last commit if the tag falls later |
| last tag | `0.67.0` on `c0268d4b`. Published x86_64 binary: `~/.pgtmp/rel-0.67.0/x/u-x86_64/prikk` (sha256 `a777ffc0…`). **Name binaries by path, never `prikk` from `PATH`** |
| last accepted code | `dd0bb409` (the architect's release build has sha256 `650c7b39…`; CI is read by the architect) |
| memory ratio | **the release-gate profile**, against 0.67.0's tree, the same day, alternated. M1 adds two ancestry walks to `merge`/`merge-plan`, and S2 changes what `archive import` writes. If P1 finds a replay-shaped reader changed, say so and run the full driver |
| smoke base | `.git-exclude/review-request/smoke-0.67.0.sh` |
| gates | **15** |
| letter points | `.git-exclude/scratch/0.68.0-release-letter-points.md` (the architect's; read it for item 7) |

## How the series runs

- **Order:** P0, P1, P2, P3. **One commit per change;** a fix that P1 or P2 finds is its own commit.
- **One report** at `.git-exclude/review-request/release-0.68.0-prep-series-report.md`, a section per part. No interim report.
- **Stop and report what is done when any of these happens:**
  - template §0: a CI job on `origin/main` is red. **Known and explained:**
    - Windows was red from `c4d9998e` to `98ecd02f` (fixed by 1f, `6a072c23`).
    - The records commit `d745977e`'s `stable` job reached its 22-minute limit after every suite printed `ok`. The same code took 11
      minutes, and the architect reran the job.
    - Read every job by name from `dd0bb409` on;
  - the memory ratio moves outside the same-day pair's spread;
  - **a new `### Security` candidate** (the three in the section are ruled in);
  - a ruling cannot hold;
  - 4 hours pass.
- **The working rule:**
  - R1 scope (`-p CPUQuota=400%`, `nice -n 19`, `CARGO_BUILD_JOBS=4`), and the memory profile owns the machine;
  - `date` at the start and the end;
  - cited output in `.git-exclude/logs/release-0.68.0-prep/`;
  - `df` before the gates, and `prikk-release-policy`'s own tests before the gates;
  - no `rm -rf` on a variable, and kill only by pid;
  - **commit locally, never push.**

## P0: two CHANGELOG lines (15 min)

From the Series 3b review, §4:
1. **`### Output changes`, the line for `remove` and `remove --plan-only` of a retired key:** its "before" gives the plan as *nothing to
   plan: … a retired key is not retired again*. That sentence never shipped. **Against 0.67.0, both said *maintainer key was not trusted:
   K*, exit 0.** Run both on the published 0.67.0 to confirm, then correct the line.
2. **A line for a no-op `remove` over a damaged key container,** on format 8. The architect measured
   (`.git-exclude/logs/0.68.0-series-3b/arch-q2-damaged-keys-{0.67.0,dd0bb409}.txt`):
   - 0.67.0: *maintainer key was not trusted*, exit 0, while `verify` exits 1;
   - now: *integrity error: trust key container has a damaged entry…*, exit 1.

   Put it under `### Fixed` (a success was reported over damage) and `### Output changes`.

## P1: the sweep (75 min)

1. **`--help` against 0.67.0's binary:** name every changed line, per command. Expect `merge`/`merge-plan`/`merge-evidence`'s
   `[--baseline-block ID]`, and on Windows `key generate`'s lines. Expect no new command and no new flag. The `--help` line *"--out writes
   it (mode 0600)"* on Windows is a ROADMAP candidate, not this release.
2. **The CHANGELOG's `## Unreleased` in RFC 161's shape.** It has no `### Upgrading` yet. Write it:
   - **a script that took exit 0 from these now gets exit 1:**
     - `trust maintainer add`, `rotate` and `trust apply` of a key an id already holds;
     - `remove` (and `--plan-only`) of a retired key;
     - a no-op `remove` over a damaged key container;
   - **a delivery 0.67.0 refused** for a non-zero `created_at` **is accepted now.** A 0.67.0 binary still refuses such a repository's
     archives and bundles, so upgrade the receivers too;
   - **`--baseline-block` is optional.** Given, nothing changes;
   - `trust-list-v1`'s new field; the doctor code; the ids, new and retired;
   - the public API, if item 4 finds a break.

   **Read the entries as stories. The final entry describes the final behaviour only.** The ones several rounds rewrote:
   - the new-key route: 1d, 1e, 1f;
   - `remove` of a key that is not adopted: Series 3 W2, then 3b A;
   - the path-naming errors: W2 (2), then 3b B;
   - `trust export`: W1.

   **Every "before" is run on the published 0.67.0, and every "after" on the candidate,** in text and, where the command has the form, in
   `--format json`, for every command the entry names. **An entry whose "before" 0.67.0 does not print describes our own unreleased work,
   and goes** (P0 item 1 is one). A change that a program may read, and that stands only under a `### Changed` or `### Fixed` heading, also
   gets its line in `### Output changes`.
3. **The three `### Security` entries:** state the affected versions of each, measured on published binaries. 0.54.0 to 0.67.0 are under
   `~/.pgtmp/rel-0.NN.0/`; an older one is built from its tag. Do not infer a range from the oldest binary at hand.
4. **The root-export diff from `0.67.0`:** struct-shape changes, and `#[non_exhaustive]` on any new report type. Check a module's visibility
   before calling a path public. Known: `Planned`, `Removal`, the `Option<ObjectId>` baseline, `baseline_computed`, `new_key_route`'s
   functions, and the removed `SIGNATURE_CREATED_AT_NOT_ZERO`. Say whether the public API breaks, by crate.
5. **Docs currency and the quote sweep** (template item 3) on the candidate's release build. Judge every hit that is new since 0.67.0's
   sweep.
6. **`cargo package --list`** per crate; **absence claims** (item 8); **the positioning lists** (item 9). For the last two, check what
   changed after `c0268d4b`, and the CHANGELOG's own claims about the pages.
7. **Promises in letters.** Grep `.git-exclude/upstream/*/send/` for *0.68*.
   - Known: planeter 2026-12-12 §2 and external 085 §3.1 promised *a check in `verify` and `doctor` that names each object* with a
     non-zero `created_at`. **The ruled scope replaced it** (S1). Say so in the report; the letters will explain it.
   - 085 §3.2–§3.4: say where each landed.
   - Name any other promise and whether the candidate keeps it.

## P2: measure and smoke (75 min)

1. **The memory measurement.** Start it first, and run nothing else meanwhile.
2. **`smoke-0.68.0.sh`:** `smoke-0.67.0.sh` plus sections for 0.68.0's surface, runnable against any binary path. Check exit codes and the
   JSON ids, not only the words.
   - **S1:** a bundle and an archive with a non-zero `created_at`: accepted, and stored with `0`; `verify` 0.
   - **S2:** an `archive import` whose file changes after the check writes nothing it did not check. Use the architect's 084 swap shape,
     a short run.
   - **S3/S4:** a `RefUpdate` over the signature limit refused on `archive import --adopt`; `archive verify`'s counts on an object with two
     signers.
   - **S5:**
     - `trust maintainer add` of a key held by another id: refused with `maintainer-key-bound-to-another-id`, in JSON too;
     - a pair made by 0.67.0 is marked by `list` (`also_adopted_as`) and named by `doctor` only in the harmful state.
   - **1f:** the new-key route printed by the last-key refusal runs as printed, to a verified seal.
   - **M1:**
     - two branches from one block merge without the flag;
     - merging a branch in again seals;
     - a criss-cross is refused with `merge-base-ambiguous` and nothing is written.
   - **Series 3/3b:**
     - `trust export` exits 0 on a sound repository;
     - `remove` of a retired key: exit 1, one sentence for plan and verb;
     - a directory at `.prikk/cache/commit-index.v2`: `commit` names the path.

   **Run every section on the candidate's release build**, and say which sections fail on 0.67.0: a new section that passes there tests
   nothing new.

## P3: the candidate (45 min)

1. The CHANGELOG with P0 to P2's corrections.
2. The version bump to 0.68.0 and `Cargo.lock` (template §2: three files, one commit).
3. **On that commit**, the tree untouched:
   - `prikk-release-policy`'s tests;
   - `cargo test --workspace --locked --no-fail-fast`;
   - the 15 gates with `exit $?`;
   - the smoke on the release binary from `cargo build --release --locked -p prikk`, in an empty target directory, with its sha256.

## Not the team's

- Pushing.
- probe51 on the candidate: it applies, because W1 and 3b change what `trust export` and `remove` read, and S2 what `archive import`
  writes.
- The external architect's probe33 v2 `--compare` and the candidate review letter.
- The release-build rehearsal.
- Any letter.
- The tag.
- Verifying the shipped artifact and the site.
- crates.io.

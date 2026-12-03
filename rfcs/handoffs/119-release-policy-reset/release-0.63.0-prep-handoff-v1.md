# Release 0.63.0 preparation, as one series: the dev team's part

**LIVE: owner-authorized 2026-12-03** (*"Your recommendations are accepted."*: Series 3 before the cut, and **the candidate to the
external architect before release**).

**The architect's reading:**
- **This authorizes P1 to P3, ending in a candidate commit prepared locally.**
- **The candidate goes to the external architect** (067 said yes to looking at the anchor). **The tag waits for their answer and for the
  owner's word.** crates.io and the consumer letters need the owner's word too.

**0.63.0's scope is built and accepted:**
- **Series 1 and 2:** format 10, the trust chain's anchor;
- **Series 3 to 3f:**
  - a killed `init` leaves a working repository;
  - every named way out works;
  - no commit records what prikk wrote;
  - only the run that finishes a marker clears it.

The reviews are in `.git-exclude/reviewed/0.63.0-series-*-review-v1.md`.

Follow `release-prep-handoff-template.md`. This file fills in its blanks.

| | |
|---|---|
| version | **0.63.0**: a minor (v0 policy: runtime code changes). **A repository-format step: 10 is new and the default.** P1 says whether the public API breaks, by crate. Known: `RepositoryFormat::V10` (an enum that is not `#[non_exhaustive]`), and `PatchMaterializationReport`'s new field with `#[non_exhaustive]` |
| theme | **"nothing about trust is lost without a word"** (the scope's theme). P1 may propose words that also cover Series 3 |
| CHANGELOG date | **the day of the tag.** Put the day P3 lands; the architect re-dates in the last commit if the tag falls later, which is likely: the tag waits for the external answer |
| last tag | `0.62.0` on `7d638726`. Published x86_64 binary at `~/.pgtmp/rel-0.62.0/x/prikk`. **`~/.cargo/bin/prikk` on `PATH` is 0.62.0: name binaries by path** |
| memory ratio | against **0.62.0's tree, measured the same day, alternated** |
| smoke base | `.git-exclude/review-request/smoke-0.62.0.sh`; P2 adds 0.63.0's sections |
| gates | **15** |
| letter points | `.git-exclude/scratch/0.63.0-release-letter-points.md` |

## How the series runs

- **Parts, in this order:** P1, P2, P3. **One commit per change;** a fix P1 or P2 finds is its own commit.
- **One report** at `.git-exclude/review-request/release-0.63.0-prep-series-report.md`, with a section per part. No interim report.
- **Stop the series and report what is done when:**
  - **template §0:** any CI job on `origin/main` is red (name the run, the job and the commit).
    - **A job cancelled with no runner is not red:** note it and go on; the architect re-runs it.
    - **A job cancelled with steps is red.**
  - the memory ratio moves outside the same-day pair's spread;
  - **a `### Security` candidate** is found (the architect rules);
  - a ruling cannot hold;
  - or 4 hours.
- **The working rule:**
  - R1 scope, with `-p CPUQuota=400%`, `nice -n 19` and `CARGO_BUILD_JOBS=4`;
  - **the memory profile owns the machine while it runs;**
  - `date` at the start and the end;
  - every cited output in `.git-exclude/logs/release-0.63.0-prep/`;
  - `df` the scratch filesystem before the gates;
  - **run `prikk-release-policy`'s own tests before the gates;**
  - no `rm -rf` on a variable; kill only by pid;
  - **commit locally, never push.**

## P1: the sweep (60 min)

0. **CI on `origin/main`, every job by name**, including the runs for `2d3bc836` and the records commit after it.
1. **`--help` against 0.62.0's binary:** every changed line, named per command.
2. **The CHANGELOG's `## Unreleased` in RFC 161's shape** (Security, Upgrading, Output changes, then Fixed, Changed, Added).
   - **Every user-visible commit since `7d638726` has an entry.**
   - **The three Series 3 `### Fixed` entries are read as one story:** no duplicate, no contradiction between what 3, 3b–3f each said
     (3c's corrected `routes` line is one example to check).
   - **`### Output changes`** lists every exit code, sentence, refusal id, doctor code, JSON field and listing-membership change since
     0.62.0. Cross-check it against the letter points, and name anything in one and not the other.
3. **Docs currency:** every changed message quoted where it is shown. In `json.md`, every key new since `0.62.0` has `since` `0.63.0`.
4. **The root-export diff from `0.62.0`, struct-shape changes, and `#[non_exhaustive]` on new report types.** Say whether the public API
   breaks, by crate.
5. **`cargo package --list`** for each crate: nothing new ships but source.
6. **`### Security`:** propose anything reachable by untrusted input since 0.62.0, and the architect rules. **The anchor (Series 2) closes
   a local loss** (a restore or a tool that drops both files), not one reachable by received input, so none is expected. Say if you read
   it otherwise.
7. **Absence claims** (template item 8), and **the positioning lists re-read** (template item 9).
8. **Promises in letters:** grep `.git-exclude/upstream/*/send/` for the format, `init`, `routes`, `doctor` codes and the trust anchor, and
   name any promise a change touches.
   - **Our 2026-12-01 planeter letter says a stage made by `init` is format 9 from 0.61.0 on.** From 0.63.0 plain `init` makes 10. Say how
     the release letter must word it (letter point 2).

## P2: measure and smoke (75 min)

1. **The release-gate memory profile, 0.62.0's tree against the candidate, alternated.** Start it first, and run nothing else meanwhile.
2. **`smoke-0.63.0.sh`:** `smoke-0.62.0.sh` plus sections for 0.63.0's surface, each runnable against any binary path:
   - format 10 by default, and `--repository-format 8|9|10`;
   - `format upgrade` from 9 to 10, and the anchor written;
   - at format 10, an anchor removed is `PRIKK-TRUST-CHAIN-BROKEN`;
   - a pointer emptied, then the advice walked to a working `commit`;
   - a leftover temporary refused by `commit`;
   - a set marker: `status` names one route, and another target's switch refuses.
   **Run it on the candidate's release build**, every section. Sections that need 0.62.0's behaviour use the published binary's path.

## P3: the candidate (45 min)

1. **The CHANGELOG** in RFC 161's shape, with the P1 and P2 corrections.
2. **The version bump to 0.63.0 and `Cargo.lock`** (template §2: three files. A dependency change, if any, lands before it with
   `THIRD-PARTY-NOTICES`).
3. **On that commit:**
   - `prikk-release-policy`'s tests;
   - `cargo test --workspace`;
   - the 15 gates with `exit $?`;
   - the smoke on the release binary built with `cargo build --release --locked -p prikk` (never a `cargo test` binary), with its
     sha256.
   **The commit is prepared locally, not pushed.**

## Not the team's

- pushing;
- **the release-build rehearsal on the exact commit** (template §3, the architect's, before the candidate letter);
- the candidate letter;
- the tag;
- verifying the shipped artifact;
- crates.io;
- the consumer release letters.

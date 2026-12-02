# Release 0.62.0 preparation, as one series — the dev team's part

**LIVE: owner-authorized 2026-12-02** (*"Yes."*, in answer to: the release prep as one series, the follow-up from the Series 1 review
included; the tag and crates.io each still need the owner's word).

**The architect's reading:**
- **This authorizes P0 to P3, ending in a candidate commit prepared locally.**
- **It does not authorize the tag, crates.io or the letters.** Each still needs the owner's word at the cut.
- **No external review is planned for this release:**
  - one flag and one read-only command;
  - measured against the published 0.60.0 by the team and by the architect;
  - no trust rule changed.
  The owner may ask for one.

**0.62.0's scope is built:** Series 1, `rfcs/handoffs/171-who-may-author-who-may-seal/0.62.0-series-1-init-at-a-format-handoff-v1.md`
(review `.git-exclude/reviewed/0.62.0-series-1-review-v1.md`).

Follow `release-prep-handoff-template.md`. This file fills in its blanks.

| | |
|---|---|
| version | **0.62.0**: a minor (v0 policy: it changes runtime code). **No repository-format step.** `init --repository-format 8` makes the previous format. **P1 says whether the public API breaks, by crate.** Known: `RepositoryLayout::init_at_format` (additive) |
| theme | **"a new repository at the format it replaces"** (P1 may propose better words) |
| CHANGELOG date | **the day of the tag.** Put the day P3 lands; the architect re-dates in the last commit if the tag falls later |
| last tag | `0.61.0` on `f62c2a5e`. Published x86_64 binary at `~/.pgtmp/rel-0.61.0/x/prikk` (`6cd6ea7a…`); 0.60.0's at `~/.pgtmp/rel-0.60.0/x/prikk` (`632adade…`) |
| memory ratio | against **0.61.0's tree, measured the same day, alternated** (0.61.0's prep read 1.878 for its candidate against 0.60.0's 1.880 that day) |
| smoke base | `.git-exclude/review-request/smoke-0.62.0.sh` (Series 1's: sections 1 to 97) |
| gates | **15** |
| letter points | `.git-exclude/scratch/0.62.0-release-letter-points.md` (the architect's tracked list) |

## How the series runs

- **Parts, in this order:** P0, P1, P2, P3.
- **One commit per change** (P0 its own commit; a fix P1 or P2 finds its own commit).
- **One report** at `.git-exclude/review-request/release-0.62.0-prep-series-report.md`, with a section per part.
- **If a sitting ends mid-series, continue in the next; write no interim report.**
- **Stop the series and report what is done** when:
  - **template §0:** any CI job on `origin/main` is red (name the run, the job and the commit).
    - **A job cancelled with no runner is not red:** its annotation reads *"The job was not acquired by Runner of type hosted"*, and it has
      no steps. That is GitHub's capacity (0.61.0's macOS waits). Note it, and go on; the architect re-runs it.
    - A job cancelled **with** steps is red;
  - the memory ratio moves outside the same-day pair's spread;
  - **a `### Security` candidate** is found (the architect rules);
  - a ruling cannot hold;
  - or 4 hours.
  Anything else becomes a note in the report, and P3 goes on.
- **The architect reviews the series in one sitting.**

**The working rule,** as 0.61.0's prep:
- every run in an R1 scope, with `-p CPUQuota=400%`, `nice -n 19` and `CARGO_BUILD_JOBS=4`;
- **the memory profile owns the machine while it runs**;
- `date` at the start and the end;
- every cited output in `.git-exclude/logs/release-0.62.0-prep/`;
- build before running anything that reports on a commit;
- `df` the scratch filesystem before the gates;
- no `rm -rf` on a variable;
- kill a process only by its pid;
- **commit locally, never push.**

## P0: one reading of a marker (30 min)

As the Series 1 review's "Follow-up" says. `init_marker_for` (`init_set.rs`) and `format_mismatch`'s `number` (`init_run.rs`) read the
format number as `marker[0] - b'0'`. At the next format step `10\n` reads as 1: `init` would refuse its own current format, and the
refusal would say "format 1".
- **Derive the number from the marker the way `open` does:** `format_marker.rs`'s mapping to `RepositoryFormat`, then `.number()`. One
  reading of a marker.
- **Test:** both agree with `RepositoryFormat::number()` for every marker in `INIT_MARKERS`.
- **Red control:** a marker list holding a two-digit marker (the old reading must fail the test).
- **What any command decides or prints does not change.** Every existing test passes unchanged.

## P1: the sweep (45 min)

0. **CI on `origin/main`, every job by name** (the rule above for a job with no runner).
1. **`--help` against 0.61.0's binary:** every changed line, named per command (`init`, `format`, the top-level summary).
2. **The CHANGELOG `## Unreleased` in RFC 161's shape** (Security, Upgrading, Output changes, then Fixed, Changed, Added). Every
   user-visible commit since `f62c2a5e` has an entry.
   - **`### Output changes`** lists every exit code, sentence, refusal id, JSON schema and field since 0.61.0:
     - `init --repository-format` and its usage errors;
     - `init --format json` and `init-v1`;
     - `format show` and `format-show-v1`;
     - `repository-format-mismatch`;
     - the help lines.
     Cross-check against the letter points, and name anything in one and not the other.
3. **Docs currency:** every changed message, and **`json.md`:** every key new since `0.61.0` has `since` `0.62.0`.
4. **Root-export diff from `0.61.0`, struct-shape changes, and `#[non_exhaustive]` on new report types.** Say whether the public API breaks,
   by crate.
5. **`cargo package --list`** for each crate: nothing new ships but source.
6. **`### Security`:** propose anything reachable by untrusted input since 0.61.0. The architect rules. (None is expected: the change reads a
   local marker.)
7. **Absence claims** (template item 8), and **the positioning lists re-read** (template item 9).
8. **Promises in letters:** grep `.git-exclude/upstream/*/send/` for `init` and the format marker, and name any promise a change touches.
   **Our 2026-12-01 planeter letter says a stage made by `init` is format 9 from 0.61.0 on;** say whether its sentence still holds as
   written (it does, without the flag).

## P2: measure and smoke (60 min)

1. **The release-gate memory profile, 0.61.0's tree against the candidate, alternated.** Start it first, and run nothing else meanwhile.
2. **`smoke-0.62.0.sh` on the candidate's release build,** every section, with `SMOKE_V060`. **The CHANGELOG's "8 is byte for byte what
   0.60.0's `init` makes"** is section 95a; it must pass on the release binary.

## P3: the candidate (45 min)

1. **The CHANGELOG** in RFC 161's shape, with the P1 and P2 corrections.
2. **The version bump to 0.62.0 and `Cargo.lock`** (template §2: three files; a dependency change, if any, lands before it with
   `THIRD-PARTY-NOTICES`).
3. **On that commit:**
   - `cargo test --workspace`;
   - the 15 gates;
   - `test-msrv` on 1.85.0;
   - the smoke on the release binary built with `cargo build --release --locked -p prikk` (never a `cargo test` binary), with its sha256.
   **The commit is prepared locally, not pushed.**

## Not the team's

- pushing;
- **the release-build rehearsal on the exact commit** (template §3, the architect's, before the tag);
- the tag;
- verifying the shipped artifact;
- crates.io;
- the consumer release letters.

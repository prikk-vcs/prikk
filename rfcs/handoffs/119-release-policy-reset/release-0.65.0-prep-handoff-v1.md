# Release 0.65.0 preparation, as one series: the dev team's part

**LIVE: owner-authorized 2026-12-07** (*"Yes. Agreed."*, on the architect's question: *ship 0.65.0 with A only, and open 0.66.0 with a
measured design round for B?*).

**The architect's reading:**
- **This authorizes P1 to P3, ending in a candidate commit prepared locally.**
- **B is not in 0.65.0.** Writers onto history whose signer was removed behave as on 0.64.0. It opens 0.66.0 as a design round, measured
  first (`.git-exclude/scratch/0.65.0-b3-review-v2.md`).
- **probe51 runs on the candidate** (the release changes what writers read under the active lock). Its result goes in the candidate
  letter to the external architect. **The tag waits for their answer, for planeter's answer to the closed-branch question, and for the
  owner's word.** crates.io and the consumer letters need the owner's word too.

**0.65.0's scope, built and accepted** (theme, first half: *"a closed branch stays closed"*):
- **Series 1:**
  - C, the adoption note;
  - D, the anchor row;
  - E, the readers list;
  - F, a symlinked `.prikk` refused in its own words;
  - G, `tag create` on the locking page;
  - H, the dev review of the README.
- **Series 2 part 0:** C2 (the note's withdrawn head), H2 and F2.
- **Series 3, 3b, 3c (A):**
  - `prikk branch reopen`;
  - every writer onto a closed branch refuses before its first write, in one sentence and with `branch-closed`;
  - the publication's invariant;
  - readers keep 0.64.0's words.

The reviews are in `.git-exclude/reviewed/0.65.0-series-*-review-v1.md`.

Follow `release-prep-handoff-template.md`. This file fills in its blanks.

| | |
|---|---|
| version | **0.65.0**: a minor (v0 policy: runtime code changes). **No repository-format step.** P1 says whether the public API breaks, by crate. **Known:** `GatedOperation` gained `BranchReopen` and is not `#[non_exhaustive]`, so an exhaustive `match` downstream breaks (under *Upgrading*). New `pub` items: `ref_extension` (`BRANCH_CLOSED_REFUSAL`, `reopen_clause`, `branch_closed_refusal`, `ensure_ref_may_be_extended`), `refs::ensure_ref_not_closed`, `verify::history_trust` (`ensure_history_trusted`, `HistoryTrustFinding`): say which are `pub` at the crate root, and whether `HistoryTrustFinding` wants `#[non_exhaustive]` |
| theme | **"a closed branch stays closed"**. The scope's full theme had a second half, *nothing is built on history the repository no longer trusts*, which moved to 0.66.0 by the owner's ruling. The CHANGELOG says so in one line |
| CHANGELOG date | **the day of the tag.** Put the day P3 lands; the architect re-dates in the last commit if the tag falls later, which is likely: the tag waits for two answers |
| last tag | `0.64.0` on `dabe4de6`. Published x86_64 binary at `~/.pgtmp/rel-0.64.0/x/prikk`. **`~/.cargo/bin/prikk` on `PATH` may be 0.64.0: name binaries by path** |
| memory ratio | against **0.64.0's tree, measured the same day, alternated** |
| smoke base | `.git-exclude/review-request/smoke-0.64.0.sh`; P2 adds 0.65.0's sections |
| gates | **15** |
| letter points | `.git-exclude/scratch/0.65.0-release-letter-points.md` |

## How the series runs

- **Parts, in this order:** P1, P2, P3. **One commit per change;** a fix P1 or P2 finds is its own commit.
- **One report** at `.git-exclude/review-request/release-0.65.0-prep-series-report.md`, with a section per part. No interim report.
- **Stop the series and report what is done when:**
  - **template §0:** any CI job on `origin/main` is red (name the run, the job and the commit).
    - **A job cancelled with no runner is not red:** note it and go on; the architect re-runs it.
    - **A job cancelled with steps is red.**
    - **`e293083d`'s run is the first Windows and macOS run of A's tests** (17 of 17 green, read by the architect). Read every job of
      the runs after it by name.
  - the memory ratio moves outside the same-day pair's spread;
  - **a `### Security` candidate** is found (the architect rules);
  - a ruling cannot hold;
  - or 4 hours.
- **The working rule:**
  - R1 scope, with `-p CPUQuota=400%`, `nice -n 19` and `CARGO_BUILD_JOBS=4`;
  - **the memory profile owns the machine while it runs;**
  - `date` at the start and the end;
  - every cited output in `.git-exclude/logs/release-0.65.0-prep/`;
  - `df` the scratch filesystem before the gates;
  - **run `prikk-release-policy`'s own tests before the gates;**
  - no `rm -rf` on a variable; kill only by pid;
  - **commit locally, never push.**

## P1: the sweep (60 min)

0. **CI on `origin/main`, every job by name,** for every commit since `e293083d`.
1. **`--help` against 0.64.0's binary:** every changed line, named per command. `branch reopen` is new. `branch close`'s line, and the
   adoption note, changed.
2. **The CHANGELOG's `## Unreleased` in RFC 161's shape** (Security, Upgrading, Output changes, then Fixed, Changed, Added).
   - **Every user-visible commit since `dabe4de6` has an entry.**
   - **Read as stories, not entries.** Three rounds touched the closed-branch surface, and two touched the adoption note. Known places:
     - **the adoption note:** C, then C2 rewrote the one entry;
     - **the closed-branch refusals:** Series 3, then 3b (readers back to 0.64.0's words), then 3c (one printed form, no `--ref`
       invitation for writers). The final entry describes the final behaviour only;
     - **the symlink refusal:** F, then F2 (the *before* words are Linux's).
   - **`### Upgrading`** says that a `seal`, `merge --into` or `sync seal` onto a closed branch, which exits 0 on 0.64.0, now refuses.
     So do `commit` and `rollback-draft --append-inverse` onto it, and `branch create` over a closed name. It states the two limits:
     - binaries ≤ 0.64.0 still reopen a closed branch by sealing onto it, and `ref complete` finishes such an interrupted publication as
       written;
     - writers onto history whose signer was removed are unchanged (0.66.0).
   - **`### Output changes`** lists every exit code, sentence, refusal id (`branch-closed`, typed not printed), doctor code and JSON
     field value changed since 0.64.0. Cross-check it against the letter points, and name anything in one and not the other.
3. **Docs currency:** every changed message quoted where it is shown (`commands.md`, `troubleshooting.md`, `data-model-lifecycle.md`,
   `trust-threat-model.md`, `git-mapping.md`, `json.md`, the locking page). Grep for *recoverable*, *reopen*, *closed* and *object
   trust, not ref authority*.
4. **The root-export diff from `0.64.0`, struct-shape changes, and `#[non_exhaustive]` on new report types.** Say whether the public API
   breaks, by crate (the table above names the known break).
5. **`cargo package --list`** for each crate: nothing new ships but source.
6. **`### Security`:** propose anything reachable by untrusted input since 0.64.0. None is expected: A narrows what a key holder's
   writers do, and F is words. Say so with the reason.
7. **Absence claims** (template item 8), and **the positioning lists re-read** (template item 9). The README changed in this release
   (`cd37bd0e`, H2): read it whole once against the binary.
8. **Promises in letters:** grep `.git-exclude/upstream/*/send/` for *0.65*, *reopen*, *closed*, *refusal's id* and *tag create*. Name
   any promise not kept. inklkunn was promised the refusal's id, which is `branch-closed`, typed not printed.

## P2: measure and smoke (75 min)

1. **The release-gate memory profile, 0.64.0's tree against the candidate, alternated.** Start it first, and run nothing else meanwhile.
2. **`smoke-0.65.0.sh`:** `smoke-0.64.0.sh` plus sections for 0.65.0's surface, each runnable against any binary path:
   - **close, then every writer:** `commit` (default and `--ref`), `seal`, `merge --into`, `rollback-draft --append-inverse`, and
     `branch create` over the name. Each exits 1 with *precondition not met: heads/main is closed; `prikk branch reopen heads/main`
     opens it again*, and no file under `.prikk` changes;
   - **readers on a closed current branch:** `log` and `tree` keep 0.64.0's words, with no *reopen*; `log --ref heads/main` reads;
   - **`branch reopen`:** opens at the same block, then `commit` and `seal` go through; a second reopen says *already open*;
   - **reopen over untrusted history:** a middle block's signer removed refuses with the finding; with the key added back and retired,
     the reopen goes through and `verify` is 0;
   - **`trust maintainer list`** prints the new note;
   - **a `.prikk` symlink** is refused in the new words, and the target is unchanged.

   **Run it on the candidate's release build**, every section. Sections that need 0.64.0's behaviour use the published binary's path.

## P3: the candidate (45 min)

1. **The CHANGELOG** in RFC 161's shape, with the P1 and P2 corrections.
2. **The version bump to 0.65.0 and `Cargo.lock`** (template §2: three files). A dependency change, if any, lands before it with
   `THIRD-PARTY-NOTICES`.
3. **On that commit:**
   - `prikk-release-policy`'s tests;
   - `cargo test --workspace`;
   - the 15 gates with `exit $?`;
   - the smoke on the release binary built with `cargo build --release --locked -p prikk` (never a `cargo test` binary), with its sha256.

   **The commit is prepared locally, not pushed.**

## Not the team's

- pushing;
- **probe51 on the candidate** (the architect's: owner rule 2026-12-06, with 077's refinements);
- **the release-build rehearsal on the exact commit** (template §3, the architect's, before the candidate letter);
- the candidate letter;
- the tag;
- verifying the shipped artifact;
- crates.io;
- the consumer release letters.

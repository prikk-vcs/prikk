# Release 0.64.0 preparation, as one series: the dev team's part

**LIVE: owner-authorized 2026-12-05** (*"Yes. Authorized."*, on the architect's question whether the team may start release prep for
0.64.0).

**The architect's reading:**
- **This authorizes P1 to P3, ending in a candidate commit prepared locally.**
- **The candidate goes to the external architect before the tag,** as the 0.64.0 scope ruled (ROADMAP schedule row). **The tag waits for
  their answer and for the owner's word.** crates.io and the consumer letters need the owner's word too.

**0.64.0's scope is built and accepted** ("what 0.63.0 left, closed"):
- **Series 1, 1b:** the anchor held below format 10, the levelling note, the commit-index cache (ctime and identity), the way out where no
  branch exists;
- **Series 2 to 2d:**
  - the worktree writers' case table;
  - one active lock for every worktree writer;
  - G1 (a checkout refuses where it would leave files the target lacks);
  - every deciding read under the lock;
  - the switch's last two routes;
  - `init`'s lock;
- **Series 2e to 2g:**
  - the switch's `from`;
  - `init` over history;
  - `seal`'s read;
  - G1 over a missing or unborn record;
  - planeter's `archive` lock id;
- **Series 2h, 2i:**
  - a mode change is a change;
  - a mode only where the filesystem keeps one;
  - a writer never widens a mode.

The reviews are in `.git-exclude/reviewed/0.64.0-series-*-review-v1.md` (and `0.64.0-series-2g-stop-ruling-v1.md`).

Follow `release-prep-handoff-template.md`. This file fills in its blanks.

| | |
|---|---|
| version | **0.64.0**: a minor (v0 policy: runtime code changes). **No repository-format step** (the scope ruled none, and none was made). P1 says whether the public API breaks, by crate. Known: `switch_branch` takes a reader in place of `from` (2e K1, under *Upgrading*); the `_under_lock` functions gained a parameter (2f U1(a); added in 2c, so unreleased); `file_mode` and `keeps_modes` are new modules: say what is `pub` |
| theme | **"what 0.63.0 left, closed"** (the scope's theme). P1 may propose words that also cover 2h and 2i (modes) |
| CHANGELOG date | **the day of the tag.** Put the day P3 lands; the architect re-dates in the last commit if the tag falls later, which is likely: the tag waits for the external answer |
| last tag | `0.63.0` on `b019b800`. Published x86_64 binary at `~/.pgtmp/rel-0.63.0/x/prikk`. **`~/.cargo/bin/prikk` on `PATH` is 0.63.0: name binaries by path** |
| memory ratio | against **0.63.0's tree, measured the same day, alternated** |
| smoke base | `.git-exclude/review-request/smoke-0.63.0.sh`; P2 adds 0.64.0's sections |
| gates | **15** |
| letter points | `.git-exclude/scratch/0.64.0-release-letter-points.md` |

## How the series runs

- **Parts, in this order:** P1, P2, P3. **One commit per change;** a fix P1 or P2 finds is its own commit.
- **One report** at `.git-exclude/review-request/release-0.64.0-prep-series-report.md`, with a section per part. No interim report.
- **Stop the series and report what is done when:**
  - **template §0:** any CI job on `origin/main` is red (name the run, the job and the commit).
    - **A job cancelled with no runner is not red:** note it and go on; the architect re-runs it.
    - **A job cancelled with steps is red.**
    - **`b2d734be`'s run (`47520719627`) is the first Windows and macOS run of 2i's B1. Read every job of it by name.**
  - the memory ratio moves outside the same-day pair's spread;
  - **a `### Security` candidate** beyond the one below is found (the architect rules);
  - a ruling cannot hold;
  - or 4 hours.
- **The working rule:**
  - R1 scope, with `-p CPUQuota=400%`, `nice -n 19` and `CARGO_BUILD_JOBS=4`;
  - **the memory profile owns the machine while it runs;**
  - `date` at the start and the end;
  - every cited output in `.git-exclude/logs/release-0.64.0-prep/`;
  - `df` the scratch filesystem before the gates;
  - **run `prikk-release-policy`'s own tests before the gates;**
  - no `rm -rf` on a variable; kill only by pid;
  - **commit locally, never push.**

## P1: the sweep (60 min)

0. **CI on `origin/main`, every job by name,** for `b2d734be` and any records commit after it.
1. **`--help` against 0.63.0's binary:** every changed line, named per command.
2. **The CHANGELOG's `## Unreleased` in RFC 161's shape** (Security, Upgrading, Output changes, then Fixed, Changed, Added).
   - **Every user-visible commit since `b019b800` has an entry.**
   - **Read as stories, not entries.** Many rounds touched one surface. Find duplicates, contradictions, and sentences a later series made
     untrue. Known places:
     - **G1's entry:** 2c, then 2f U1(a) and 2g;
     - **I2's last sentence:** replaced in 2g;
     - **W3 and W4:** 2g narrowed W4 to the self-switch;
     - **2h's mode entries,** then 2i B1 (*where a filesystem cannot keep a `chmod`, a mode is not a change*);
     - **I1's *Fixed* entry** (I0 folded in).
   - **`### Output changes`** lists every exit code, sentence, refusal id, doctor code, JSON field value and listing-membership change since
     0.63.0. Cross-check it against the letter points, and name anything in one and not the other.
3. **Docs currency:** every changed message quoted where it is shown. In `json.md`, every value new since `0.63.0` (2h's `detail` values,
   J1's `lock-conflict` for `archive`) is marked as the page marks such values.
4. **The root-export diff from `0.63.0`, struct-shape changes, and `#[non_exhaustive]` on new report types.** Say whether the public API
   breaks, by crate.
5. **`cargo package --list`** for each crate: nothing new ships but source.
6. **`### Security`:**
   - **2i W1's entry is there** (a switch or checkout widened a file the user restricted; local exposure, 0.54.0 to 0.63.0 measured). Say
     whether RFC 161's *Security* section is the right home for a local exposure, read from RFC 161 and earlier *Security* entries.
     **The architect rules.**
   - **Propose anything else reachable by untrusted input since 0.63.0.** None is expected. J1 changes a refusal id; B1 changes what is
     recorded on FAT and exFAT, and that is local.
7. **Absence claims** (template item 8), and **the positioning lists re-read** (template item 9).
8. **Promises in letters:** grep `.git-exclude/upstream/*/send/` for:
   - `lock-conflict` and `archive` (our planeter reply promised J1 in 0.64.0);
   - `init`, the worktree record, modes, and the stop-on-read probe pairs (external 072 and 074).

   Name any promise a change touches, or one not kept.

## P2: measure and smoke (75 min)

1. **The release-gate memory profile, 0.63.0's tree against the candidate, alternated.** Start it first, and run nothing else meanwhile.
2. **`smoke-0.64.0.sh`:** `smoke-0.63.0.sh` plus sections for 0.64.0's surface, each runnable against any binary path:
   - **a checkout beside a held active lock:** it waits, then refuses with `lock conflict` (`PRIKK_LOCK_WAIT_SECONDS=1`);
   - **G1:** a checkout of another branch over files it lacks refuses and names them; `-delete` and the switch go on;
   - **`init` over history** writes no record, and the switch after it removes the branch's files;
   - **`archive import --format json` over a held lock** gives `lock-conflict`;
   - **`chmod +x` on a tracked file:** `worktree-status` names it, the switch refuses, `commit` records `change-perm`;
   - **a tracked file `0600`** stays `0600` through a switch and a checkout.

   **Run it on the candidate's release build**, every section. Sections that need 0.63.0's behaviour use the published binary's path.
   FAT and exFAT rows are not smoke (they need a mount): cite the architect's
   `.git-exclude/logs/0.64.0-reviews/fsprobe-fat-exfat-a3b6bb70.txt`.

## P3: the candidate (45 min)

1. **The CHANGELOG** in RFC 161's shape, with the P1 and P2 corrections.
2. **The version bump to 0.64.0 and `Cargo.lock`** (template §2: three files). A dependency change, if any, lands before it with
   `THIRD-PARTY-NOTICES`.
3. **On that commit:**
   - `prikk-release-policy`'s tests;
   - `cargo test --workspace`;
   - the 15 gates with `exit $?`;
   - the smoke on the release binary built with `cargo build --release --locked -p prikk` (never a `cargo test` binary), with its sha256.

   **The commit is prepared locally, not pushed.**

## Not the team's

- pushing;
- **the release-build rehearsal on the exact commit** (template §3, the architect's, before the candidate letter);
- the candidate letter;
- the tag;
- verifying the shipped artifact;
- crates.io;
- the consumer release letters.

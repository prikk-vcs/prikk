# Release 0.66.0 preparation, as one series: the dev team's part

**LIVE: owner-authorized 2026-12-09.** The owner said *"Yes. Authorized."* to the architect's question: *shall I prepare the 0.66.0
release cut (release prep shared with the dev team, then the full gates, green CI on every OS and the signed tag on your word)?*

**The architect's reading:**
- **This authorizes P1 to P3**, ending in a candidate commit prepared locally.
- **The tag needs the owner's word again**, after the candidate is reviewed, gated, pushed, green on CI and rehearsed.
- crates.io and the consumer letters each need the owner's word too.
- **probe51 runs on the candidate**: B changes what writers read under the active lock (the history judgement, the cache append,
  `commit`'s chain check). That run is the architect's.

**0.66.0's scope, built and accepted.** The theme: *"nothing is built on history the repository no longer trusts, and a read costs what
it reads"*. Reviews are in `.git-exclude/reviewed/0.66.0-*`.

| part | what |
|---|---|
| Series 1 and its fixes | W1, `mv` on a closed current branch stays as it is; W2, the locking page names `branch reopen`; W3, the linked-`.prikk` record completed (26 forms); W4, a `.prikk` that is a regular file is refused in words; W5, the closed current branch is named in `status`, `log` and `worktree-status`; F2, `serde_json` 1.0.157 (tools only) |
| Series 3 and 3b | W5b, two more messages name the closed current branch; **R**, `cat` reads the one file it prints and `tree` holds one file at a time; **W5c**, every report names the branch you are on, closed or not |
| Series 3 fix 1 | a damaged checkpoint copy falls back as in 0.65.0; the damage words; no writer prints `branch-closed` |
| **4a (P0)** | every whole-history walk reads each block once: reopen, `bundle export`, `verify`'s merge check, `extract --claim`, `sync seal`, `bundle preview`, the bundle write order, `remove`'s plan |
| **4b** | `commit` and `rollback-draft` queue nothing over a damaged trust chain; `remove` names the branches writers will refuse; reopen's ways out by kind; the cut-policy words |
| **4c (B)** | every writer refuses distrusted history (`history-not-trusted`, typed not printed); adopting imports keep it under `remotes/`; the judged-clean cache |
| **4d and Series 4 fix 1** | `verify` notes distrusted records that only closed branches reach, when the close is trusted (exit 0); the plans count those notes; a damaged chain refuses `commit` whatever else is damaged |

Follow `release-prep-handoff-template.md`. This file fills in its blanks.

| | |
|---|---|
| version | **0.66.0**: a minor (v0 policy: runtime code changes). **No repository-format step.** The cache under `.prikk/cache/` is derived; say so. P1 says whether the public API breaks, by crate. **Known:** `prikk_store::verify::{ensure_history_trusted, HistoryTrustFinding}` (0.65.0) moved to the crate root (`history_gate`). That is a break for a library user, so it goes under *Upgrading*. **New `pub` items:** `history_gate`'s (`Behind`, `Building`, `Judged`, `HISTORY_NOT_TRUSTED_REFUSAL`, `ensure_may_build_on`, `history_refusal`, `set_history_notice_printer`), `verify::{ClosedBranchSetAside, ReceivedUnadopted}`, and any other P1 finds. Give `#[non_exhaustive]` on each new report type |
| theme | as above, in one line in the CHANGELOG |
| CHANGELOG date | **the day of the tag.** Put the day P3 lands; the architect re-dates in the last commit if the tag falls later |
| last tag | `0.65.0` on `f2269fa2`. Published x86_64 binary: `~/.pgtmp/rel-0.65.0/x/u-x86_64/prikk` (sha256 `255a25d2…`). **`~/.cargo/bin/prikk` on `PATH` may be an older release: name binaries by path** |
| memory ratio | against **0.65.0's tree, measured the same day, alternated**. **R changed `tree` and `cat`:** if the RFC 133 driver exercises either, run the full driver, not only the release-gate profile (template item 6). Say which you ran and why |
| smoke base | `.git-exclude/review-request/smoke-0.65.0.sh`; P2 adds 0.66.0's sections |
| gates | **15** |
| letter points | `.git-exclude/scratch/0.66.0-release-letter-points.md` |

## How the series runs

- **Parts in this order:** P1, P2, P3. **One commit per change;** a fix that P1 or P2 finds is its own commit.
- **One report** at `.git-exclude/review-request/release-0.66.0-prep-series-report.md`, with a section per part. No interim report.
- **Stop the series and report what is done when any of these happens:**
  - **template §0:** a CI job on `origin/main` is red. Name the run, the job and the commit.
    - A job cancelled with no runner (0 steps) is not red: note it and go on.
    - A job cancelled after it ran steps **is** red.
    - Read every job by name for every commit since `0.65.0`'s `f2269fa2`.
  - the memory ratio moves outside the same-day pair's spread;
  - **a `### Security` candidate** is found (the architect rules on it);
  - a ruling cannot hold;
  - 4 hours pass.
- **The working rule:**
  - R1 scope (`-p CPUQuota=400%`, `nice -n 19`, `CARGO_BUILD_JOBS=4`);
  - **the memory profile owns the machine while it runs;**
  - `date` at the start and the end;
  - every cited output goes in `.git-exclude/logs/release-0.66.0-prep/`;
  - `df` the scratch filesystem before the gates;
  - run `prikk-release-policy`'s own tests before the gates;
  - no `rm -rf` on a variable; kill only by pid;
  - **commit locally, never push.**

## P1: the sweep (75 min)

0. **CI on `origin/main`,** every job by name, for every commit since `f2269fa2`.
1. **`--help` against 0.65.0's binary:** name every changed line, per command. Expect `trust maintainer remove` (its plan lines) and
   nothing new. A flag or command no entry names is a finding.
2. **The CHANGELOG's `## Unreleased` in RFC 161's shape** (Security, Upgrading, Output changes, then Fixed, Changed, Added). **Every
   user-visible commit since `f2269fa2` has an entry.** Read the entries as stories, not one by one: several rounds rewrote the same
   surface, and **the final entry describes the final behaviour only.** The known stories:
   - **the closed current branch:** W5, then W5b, then W5c (the JSON value changed), then F3 (`branch-closed` typed, not printed);
   - **R:** the change, then fix 1's F1 and F2 (the checkpoint fallback, *falls back*, not *refused*);
   - **`commit` over a damaged chain:** 4b Q3, then H3 (a cut policy alone queues; a damaged chain refuses whatever else is damaged);
   - **`verify`'s closed-branch note:** 4d, then H1 (a close counts only when trusted), and H2 (the plans' count);
   - **the 4a cost entries:** one per command, before and after. Check that each figure in an entry is the one its report measured.

   **`### Upgrading`** names:
   - every writer that now refuses distrusted history, with its words and the id (typed, not printed);
   - that adopting imports keep such history under `remotes/`;
   - `verify`'s exit 0 for closed-only records;
   - `commit` and `rollback-draft` refusing over a damaged chain;
   - the cache file and its one-line notice;
   - the library break above.

   **`### Output changes`**: per the template, run the published 0.65.0 and the candidate in `--format json` for every entry whose
   command has a JSON form, and write the id or field before **and** after. At least:
   - `current_branch` and `branches[].current`;
   - `verify-report-v1`'s `closed_branch_set_aside[]`;
   - `doctor`'s `PRIKK-DOCTOR-TRUSTED-HISTORY-CACHE-DAMAGED`;
   - W4's 26 forms.

   Cross-check against the letter points, and name anything that is in one and not the other.
3. **Docs currency.** Every changed message must be quoted correctly where it is shown: `commands.md`, `troubleshooting.md`,
   `tree-and-cat.md`, `current-state.md`, `trust-threat-model.md`, `json.md`, the locking page, the security setup guide. Grep for
   *cannot be resolved*, *refused for every read*, *refuses with `branch-closed`*, *28 microseconds*, *set aside*, *history-not-trusted*.
4. **The root-export diff from `0.65.0`**, struct-shape changes, and `#[non_exhaustive]` on new report types. Say whether the public API
   breaks, by crate.
5. **`cargo package --list`** for each crate: nothing new ships except source.
6. **`### Security`:** propose anything reachable by untrusted input since 0.65.0. **Look at:**
   - 4a's walks that a received bundle could drive: `bundle preview` of a diverged branch, which took 31 s at 10,000 shared blocks
     before;
   - B as a whole, which narrows what a writer builds on.

   Say what you propose and why. The architect rules.
7. **Absence claims** (template item 8), and **the positioning lists re-read** (template item 9).
8. **Promises in letters.** Grep `.git-exclude/upstream/*/send/` for *0.66*, *before the tag*, *current_branch*, *branch-closed*,
   *set aside*, *bundle export*. Name any promise that is not kept. Known promises:
   - stikk 044: W5c before the tag;
   - stikk 045: the docs say what the letter says.

## P2: measure and smoke (75 min)

1. **The memory measurement** (the table above), 0.65.0's tree against the candidate, alternated. **Start it first,** and run nothing else
   meanwhile.
2. **`smoke-0.66.0.sh`:** `smoke-0.65.0.sh` plus sections for 0.66.0's surface. It must run against any binary path, and **check exit
   codes and the JSON ids, not only the words**:
   - **a closed current branch:**
     - `status`, `log` and `worktree-status` (text and JSON) name it with *(closed)* and `"heads/main"`;
     - `branch list --all` stars it with `current: true`;
     - `branch switch heads/<missing>` and `doctor --restore-queue-target` name it closed;
     - `mv` there, then `commit --ref <open>`, records a rename;
   - **a `.prikk` that is a regular file:** refused in words, and the file's bytes unchanged;
   - **R:**
     - `cat` of an intact file beside a damaged one: exit 0, no warning;
     - a damaged checkpoint copy of an edited file: `cat` and `tree` exit 0 with the warning;
     - a damaged file the history also reads: exit 1;
   - **B:**
     - a key that signed on `heads/main` is removed: `seal`, `merge --into` and `--from`, `branch create --from`, `tag create --target`
       refuse with `history-not-trusted`'s words;
     - `branch close` works;
     - add the key back and retire it: the writers go through and the cache notice prints once;
     - a damaged cache file: the write succeeds and `doctor` notes it;
   - **`verify`'s note:**
     - closed by a trusted key: exit 0, with the count and the code in JSON;
     - closed by the removed key: exit 1;
     - closed and tagged: exit 1;
   - **`remove --plan-only`:** the branches line, the `retire` line, the notes count;
   - **`commit` over a cut chain:** exit 1 in `seal`'s sentence. A cut policy alone: it queues;
   - **reopen's ways out**, for a removed key and an unsigned record.

   **Run it on the candidate's release build**, every section. Sections that need 0.65.0's behaviour use the published binary's path.

## P3: the candidate (45 min)

1. **The CHANGELOG** in RFC 161's shape, with the P1 and P2 corrections.
2. **The version bump to 0.66.0 and `Cargo.lock`** (template §2: three files). A dependency change, if there is one, lands before it with
   `THIRD-PARTY-NOTICES`.
3. **On that commit:**
   - `prikk-release-policy`'s tests;
   - `cargo test --workspace --locked --no-fail-fast`;
   - the 15 gates with `exit $?`, the tree untouched during the run;
   - the smoke on the release binary built with `cargo build --release --locked -p prikk` (never a `cargo test` binary), with its
     sha256.

   **The commit is prepared locally and not pushed.**

## Not the team's

- pushing;
- **probe51 on the candidate**, and the external architect's probe33 v2 `--compare` (the architect's);
- **the release-build rehearsal on the exact commit** (template §3);
- any candidate letter;
- the tag;
- verifying the shipped artifact;
- crates.io;
- the consumer release letters.

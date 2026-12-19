# Release 0.69.0 preparation, as one series: the dev team's part

**LIVE: owner-authorized 2026-12-19.** The owner said *"Yes."* to the architect's question: *shall I start the 0.69.0 release
preparation with the dev team (preparation only, no tag or publishing)?*

**The architect's reading:** this authorizes P1 to P3, ending in a candidate commit prepared locally. The external architect's
candidate review, the tag, crates.io and the letters each need the owner's word again.

**0.69.0's scope, built and accepted.** The theme: *"every way out prikk names works, and every state has one"*. The reviews are
`.git-exclude/reviewed/0.69.0-series-{1a,1b,1c,1d,2-part-a,2b,3a,3b,4a,4bc,5a,5b}-review-v1.md`.

| part | what |
|---|---|
| Series 1 (security first) | **T1** a retired key's point only moves earlier (`retire --at`, a new record, tag 5, in **format 11 on demand**); C8's add back refused by every way in; **T2** `remove`'s words come from its own locked derivation; **T3** `setup`'s advice, and every sentence naming `add`, `rotate` or `--baseline-block`, runs as printed |
| Series 2 | **R1** a resumed import that refuses keeps what it handed over; the import journal is version 3 |
| Series 3 | **M1** a criss-cross merges: a patch both sides hold is applied once; `merge-base-ambiguous` narrowed to *proven from none* |
| Series 4 | the CHANGELOG in the Keep a Changelog 1.1.0 shape (forward only); the docs audit |
| Series 5 | **D1** a closed stdout never stops a write; **D2** `archive import --adopt` of a tagged repository; **D3** a lost marker over a move restored as 11; **D4** the binary's wrong sentences; **D5** docs; F1–F3; G1 |

Follow `release-prep-handoff-template.md`. This file fills in its blanks.

| | |
|---|---|
| version | **0.69.0**: a minor (v0 policy: runtime code changes). **A repository-format step: 11, on demand only** (`init` and `setup` stay at 10). **An import-journal version step (3).** No new command. P1 lists every new or retired `refusal-v1` id, doctor code, closed-set value (`move-earlier`) and JSON field |
| CHANGELOG | **the Keep a Changelog shape Series 4 set** (headings in this order: Security, Upgrading, Added, Changed, Deprecated, Removed, Fixed, Output changes); the theme goes in the release commit's subject |
| CHANGELOG date | the day P3 lands; re-dated in the last commit if the tag falls later. **The heading keeps the shape `release-notes` reads: `## 0.69.0 — YYYY-MM-DD`, em-dash** |
| last tag | `0.68.0` on `d48352d0`. Published x86_64 binary: `~/.pgtmp/rel-0.68.0/x/prikk` (sha256 `4d213725…`). **Name binaries by path, never `prikk` from `PATH`** |
| last accepted code | `dff1398b` (the architect's release build has sha256 `7e572913…`; CI 17/17). After it: `932d6ee2` (G1, docs) and `6c637dc1` (ROADMAP) |
| memory ratio | **the release-gate profile**, against 0.68.0's tree, the same day, alternated. T1 changes the trust derivation every writer's history judgement reads, and M1 changes `merge`. If P1 finds a replay-shaped reader changed, say so and run the full driver |
| smoke base | `.git-exclude/review-request/smoke-0.68.0.sh` |
| gates | **15** |
| letter points | `.git-exclude/scratch/0.69.0-release-letter-points.md` (the architect's; read it for P1 item 7) |

## How the series runs

- **Order:** P1, P2, P3. There is no P0: no review left a CHANGELOG line owed. **One commit per change;** a fix that P1 or P2 finds is
  its own commit.
- **One report** at `.git-exclude/review-request/release-0.69.0-prep-series-report.md`, with a section per part. No interim report.
- **Stop and report what is done when any of these happens:**
  - template §0: a CI job on `origin/main` is red. **Known and explained:**
    - `6fd54509`: macOS got no runner on 3 attempts (docs only; the code was green at `a53b46f8`);
    - `b61002fe`: the macOS conformance job's artifact download failed with `ENOTFOUND` and passed on re-run.
    - Read every job by name from `dff1398b` on;
  - the memory ratio moves outside the same-day pair's spread;
  - **a new `### Security` candidate** (the section's two entries are ruled in);
  - a ruling cannot hold;
  - 4 hours pass.
- **The working rule:**
  - R1 scope (`-p CPUQuota=400%`, `nice -n 19`, `CARGO_BUILD_JOBS=4`), and the memory profile owns the machine;
  - `date` at the start and the end;
  - cited output in `.git-exclude/logs/release-0.69.0-prep/`;
  - `df` before the gates, and `prikk-release-policy`'s own tests before the gates;
  - no `rm -rf` on a variable, and kill only by pid;
  - **commit locally, never push.**

## P1: the sweep (75 min)

1. **`--help` against 0.68.0's binary:** name every changed line, per command. Expect `retire --at` (a retired key),
   `format upgrade --to 11`, `extract`'s optional `--ref`/`--claim` (D4) and `trust maintainer list`'s *format 9 or later* (D4). Expect
   no new command.
2. **The CHANGELOG's `## Unreleased`, read as stories, in the Keep a Changelog shape.**
   - **The final entry describes the final behaviour only.** These were rewritten over several rounds:
     - format 11: 1c, 1d, D3, F1;
     - the failed-print sentence: D1, then F3;
     - `merge-base-ambiguous`: 3b;
     - the sentences T3 and D4 corrected: the before is 0.68.0's, never an intermediate one.
   - **Every "before" is run on the published 0.68.0, and every "after" on the candidate,** in text and, where the command has the form,
     in `--format json`, for every command the entry names. **An entry whose "before" 0.68.0 does not print describes our own unreleased
     work, and goes.**
   - A change that a program may read, and that stands only under `### Changed` or `### Fixed`, also gets its line in
     `### Output changes`.
   - **Run `release-notes` on the candidate** (the extraction `release.yml` uses) with the heading dated. Check that it extracts the whole
     section and fails on nothing in the new shape. The new shape has never been through a release.
3. **The two `### Security` entries:** state the affected versions of each, measured on published binaries. 0.54.0 to 0.68.0 are
   under `~/.pgtmp/rel-0.NN.0/`, or are built from the tag as Series 5 did. Do not infer a range from the oldest binary at hand.
4. **The root-export diff from `0.68.0`:** struct-shape changes, and `#[non_exhaustive]` on any new report type. Check a module's
   visibility before calling a path public. Known: `RepositoryFormat::V11`, `TransitionAction::MovePointEarlier`,
   `ChainDefectKind::Newer`, `OthersAfterThePoint`, R1's journal types, F1's `MarkerRestoredThenUpgraded`, and
   `stdout::exit_code_after_printing` (CLI-internal?). Say whether the public API breaks, by crate. `### Upgrading`'s library line must
   match.
5. **Docs currency and the quote sweep** (template item 3) on the candidate's release build. Judge every hit that is new since 0.68.0's
   sweep.
6. **`cargo package --list`** per crate; **absence claims** (item 8); **the positioning lists** (item 9). For the last two, check what
   changed after `d48352d0`, and the CHANGELOG's own claims about the pages. Check the three merged guide pages' redirects (D5) in a
   built book.
7. **Promises in letters.** Grep `.git-exclude/upstream/*/send/` (not `draft/`) for *0.69*. Known: external 087 §5 and 088 §4. The letter
   points say where each landed; confirm each on the candidate. Name any other promise and whether the candidate keeps it.

## P2: measure and smoke (75 min)

1. **The memory measurement.** Start it first, and run nothing else meanwhile.
2. **`smoke-0.69.0.sh`:** `smoke-0.68.0.sh` plus sections for 0.69.0's surface, runnable against any binary path. Check exit codes and
   the JSON ids, not only the words.
   - **Format 11:**
     - `init` makes 10;
     - `format upgrade` stops at 10, and `--to 11` reaches 11;
     - **0.68.0 opens a format-11 repository with *unsupported format version: 11***. That section runs both binaries.
   - **T1:**
     - two adopted keys; retire one at B2, then `--at` B1 (earlier). `verify` names what was signed after the new point;
     - `--at` a later point is refused;
     - the add back of a removed id whose key another id holds is refused by `add`, `rotate --to` and `trust apply`, with its id.
   - **T2/T3:** `remove` of an id that signed nothing does not say *everything it signed stops verifying*. `setup`'s printed advice runs
     as printed.
   - **R1:** a resumed import that refuses keeps the branch it handed over. `doctor --cancel-import` removes the files it wrote.
   - **M1:** a criss-cross merges, and the shared patch is applied once (a state-root or file check). Where none of the newest common
     blocks proves, `merge-base-ambiguous` is refused and nothing is written.
   - **D1:** `sync seal --claims` of five claims into `| head -1`: all sealed, no lock left. `setup` into a closed pipe is whole. Into
     `/dev/full`: exit 1, and the sentence.
   - **D2:** a tagged repository's archive, `--adopt`: *adopted as a local tag*. With another key home it lands as received and is named.
   - **D3/F1:** a lost marker over a move restores 11. Over a format-11 repository with no move, one `--to 11` ends at 11.
   - **D4:** three of the corrected sentences, by exit code and words.

   **Run every section on the candidate's release build**, and say which sections fail on 0.68.0: a new section that passes there tests
   nothing new.

## P3: the candidate (45 min)

1. The CHANGELOG with P1 and P2's corrections.
2. The version bump to 0.69.0 and `Cargo.lock` (template §2: three files, one commit).
3. **On that commit**, the tree untouched:
   - `prikk-release-policy`'s tests;
   - `cargo test --workspace --locked --no-fail-fast`;
   - the 15 gates with `exit $?`;
   - the smoke on the release binary from `cargo build --release --locked -p prikk`, in an empty target directory, with its sha256.

## Not the team's

- Pushing.
- probe51 on the candidate: it applies, because T1 and T2 change what the trust derivation and `remove` read.
- The external architect's probe33 v2 `--compare` and the candidate review letter.
- The release-build rehearsal.
- Any letter.
- The tag.
- Verifying the shipped artifact and the site.
- crates.io.

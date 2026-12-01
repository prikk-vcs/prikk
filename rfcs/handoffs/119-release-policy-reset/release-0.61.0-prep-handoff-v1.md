# Release 0.61.0 preparation, as one series — the dev team's part

**LIVE: owner-authorized 2026-12-01** (*"Authorized."*, in answer to: the follow-ups, the readiness check, measurements and the smoke, then
the release commit; tagging and crates.io each still need the owner's word).

**The architect's reading:**
- **This authorizes P0 to P3, ending in a candidate commit prepared locally.**
- **It does not authorize the tag, crates.io or the letters.** Each still needs the owner's word at the cut.
- **The external review at the cut is focused on trust** (the scope's §3):
  - the one derivation;
  - the chain's crash cases;
  - format 9 and the declared artifact format;
  - `--in-history`;
  - statements and export/import;
  - Series 1's ancestry and key-id fixes.
  The architect drafts it against the candidate, and the owner sends it.

**0.61.0's ruled scope is built:** Series 1 to 5, in `rfcs/handoffs/171-who-may-author-who-may-seal/` (each review in
`.git-exclude/reviewed/0.61.0-series-*-review-v1.md`).

Follow `release-prep-handoff-template.md`. This file fills in its blanks.

| | |
|---|---|
| version | **0.61.0**: a minor (v0 policy). **It is a repository-format step (format 9):** `### Upgrading` says who refuses whom. **P1 says whether the public API breaks, by crate.** Known: `MaintainerTrustPolicy` gains `retired` (a public field); `prikk-error`'s `RefusalKind::Named { id }` (additive on a `#[non_exhaustive]` enum); the new `trust_chain` and `trust_retirement` modules |
| theme | **"how a repository's trust changes"** (the scope's; P1 may propose better words) |
| CHANGELOG date | **the day of the tag.** Put the day P3 lands; the architect re-dates in the last commit if the tag falls later |
| last tag | `0.60.0` on `f469d673`. Published assets at `~/.pgtmp/rel-0.60.0/` (x86_64 binary `632adade…`) |
| memory ratio | against **0.60.0's tree, measured the same day, alternated** (0.60.0's prep read 1.877 for its candidate against 0.59.0's 1.884 that day) |
| smoke base | `.git-exclude/review-request/smoke-0.60.0.sh`; 0.61.0 needs `smoke-0.61.0.sh` (P2) |
| gates | **15** |
| letter points | `.git-exclude/scratch/0.61.0-release-letter-points.md` (the architect's tracked list) |

## How the series runs

- **Parts, in this order:** P0, P1, P2, P3.
- **One commit per change** (each P0 item its own commit; a fix P1 or P2 finds its own commit).
- **One report** at `.git-exclude/review-request/release-0.61.0-prep-series-report.md`, with a section per part.
- **If a sitting ends mid-series, continue in the next; write no interim report.**
- **Stop the series and report what is done** when:
  - **template §0:** any CI job on `origin/main` is red (name the run, the job and the commit). A job cancelled at its time limit is
    re-run once before it counts, as 0.61.0's Series 2 push showed;
  - the memory ratio moves outside the same-day pair's spread;
  - **a `### Security` candidate** is found (the architect rules);
  - a figure the CHANGELOG states does not re-measure within its stated range;
  - **a P0 item cannot be done without changing what a trust rule decides** (P0 is a consolidation, not a change of meaning);
  - a ruling cannot hold;
  - or 6 hours.
  Anything else becomes a note in the report, and P3 goes on.
- **The architect reviews the series in one sitting.** A CHANGELOG finding becomes a follow-up commit on the candidate.

**The working rule,** as 0.60.0's prep:
- every run in an R1 scope, with `-p CPUQuota=400%`, `nice -n 19` and `CARGO_BUILD_JOBS=4`;
- **the memory profile owns the machine while it runs**;
- `date` at the start and the end;
- every cited output in `.git-exclude/logs/release-0.61.0-prep/`;
- build before running anything that reports on a commit;
- alternate every timing, and state the filesystem and whether the machine was idle;
- `df` the scratch filesystem before the gates;
- no `rm -rf` on a variable;
- kill a process only by its pid;
- **commit locally, never push.**

## P0: the three trust-logic follow-ups (90 min)

As written in `.git-exclude/reviewed/0.61.0-series-4-and-5-review-v1.md`, "Follow-ups", each its own commit:
1. **One function for the trust verbs' rules,** called by `add`, `remove`, `retire`, `rotate` and `trust apply`'s action check, with the
   class test and its red control.
2. **One derivation:** the containers are read into one input type, and one epoch-and-fold judges it. The error texts are kept, and the
   Series 2 class test still holds every reader.
3. **`trust import` of a file whose chain carries a forged signed record is refused,** nothing written. The red control is the
   reviewer's (the fold skipping signatures must fail it).

**No P0 item changes what any trust rule decides.** Every existing trust test passes unchanged. If one cannot, stop (above).

## P1: the sweep and the wording (90 min)

0. **CI on `origin/main`, every job by name.**
1. **`--help` against 0.60.0's binary:** every changed line, named per command. The trust verbs (`retire`, `rotate`, `statement`, `apply`,
   `export`, `import`), `--plan-only`, `doctor --remove-stale-temps`, `log --after`'s answers, and `format upgrade`'s sentences.
2. **The CHANGELOG `## Unreleased` in RFC 161's shape** (Security, Upgrading, Output changes, then Fixed, Changed, Added). Every
   user-visible commit since `f469d673` has an entry.
   - **`### Upgrading` opens with format 9:**
     - `init` makes it;
     - an existing repository moves only by `prikk format upgrade`;
     - **0.60.0 and earlier refuse a format-9 repository;**
     - a format-9 repository's bundles and archives declare 8 and import into 0.60.0.
   - **`### Output changes`** lists every exit code, sentence, refusal id, JSON field and schema change since 0.60.0, cross-checked against
     the letter points. Name anything in one and not the other.
   - **Tidy Series 1's layout nit** (blank lines inside one list).
3. **Docs currency** for every changed message, and **`json.md`:** every key new since `0.60.0` has `since` `0.61.0` (from the emitters'
   quoted literals, as before).
4. **Root-export diff from `0.60.0`, struct-shape changes, and `#[non_exhaustive]` on new report types.** Say whether the public API breaks,
   by crate.
5. **`cargo package --list`** for each crate: **the known-answer test data ships inside `prikk-crypto`** (Apache-2.0, credited; expected),
   and no fixture ships elsewhere.
6. **`### Security`:**
   - Propose anything reachable by untrusted input since 0.60.0 (a received bundle, an exchange artifact, a peer's objects, **a statement
     file, a trust-record file**). The architect rules.
   - Say whether the key-id refusals, or the retirement rules, belong there.
7. **Absence claims** (template item 8).
8. **The positioning lists re-read** (template item 9): README's goals, and `current-state.md`'s "Not a good fit yet" and the
   paragraphs under it. **Key lifecycle (retire, rotate) is now built,** so that bullet must change.
9. **Promises in letters:** grep `.git-exclude/upstream/*/send/` for every command whose text or JSON this release changes, and name any
   promise a change touches.
   - Especially the lost-marker sentence (inklkunn quoted the old one), and **the marker-without-newline sentence, which our 2026-12-01
     inklkunn letter promised to quote exactly.**

## P2: measure and smoke (120 min)

1. **The release-gate memory profile, 0.60.0's tree against the candidate, alternated.** Start it first, and run nothing else meanwhile.
2. **Re-confirm, on the candidate's release build, every figure the CHANGELOG states,** by the method that produced it. At least
   `verify`'s added cost with a retirement (Series 3: about 20 ms on 2,000 blocks).
3. **`smoke-0.61.0.sh`,** from 0.60.0's script, with a section for each feature of this release, at least:
   - **format 9:** `init` makes it; `format upgrade` from 8; **the published 0.60.0 binary** (`~/.pgtmp/rel-0.60.0/x/prikk`, its hash
     checked first) refuses a format-9 repository, and imports a bundle and an archive one made;
   - the trust chain: `list`, the trust tip, the `for a statement:` line;
   - `retire` (default point and `--at`) and `rotate`, `--plan-only` for `retire` and `remove`, and `PRIKK-TRUST-SIGNED-AFTER-RETIREMENT`
     with its way out;
   - **a statement made with no repository and applied with no seed,** and refused by a second repository with the same trust tip;
   - **`trust export` into a fresh stage by `trust import`,** with the same trust tip;
   - the two key-id refusals, and a label (`inklkunn-w1-maintainer`) that adopts, signs and verifies;
   - temp remnants (`verify`'s count, `doctor --remove-stale-temps`, `key status`);
   - `log --after`'s two answers;
   - the marker without its newline.
   Run it on the candidate's release build. Run the sections that must also pass on 0.60.0 on 0.60.0 (`passes-on-0.60.0.md`).

## P3: the candidate (60 min)

1. **The CHANGELOG** in RFC 161's shape, with the P1/P2 corrections.
2. **The version bump to 0.61.0 and `Cargo.lock`** (template §2: three files; **a dependency change, if any, lands before it with
   `THIRD-PARTY-NOTICES`**).
3. **On that commit:**
   - `cargo test --workspace`;
   - the 15 gates;
   - `test-msrv` on 1.85.0;
   - the smoke on the release binary built with `cargo build --release --locked -p prikk` (never a `cargo test` binary), with its sha256.
   **The commit is prepared locally, not pushed.**

## Not the team's

- pushing;
- **the release-build rehearsal on the exact commit** (template §3, the architect's, before the tag; it reads the new `system-cc:`,
  `system-ld:` and `binary-comment:` lines);
- the trust-focused external review letter;
- the tag;
- verifying the shipped artifact;
- crates.io;
- the consumer release letters.

**P0 to P3 delivered 2026-12-01** (report `.git-exclude/review-request/release-0.61.0-prep-series-report.md`; review
`.git-exclude/reviewed/release-0.61.0-prep-series-review-v1.md`). **The seven commits `dcf134c5` … `8b753306` are accepted and pushed.**
The candidate `ccf9e3a0` is remade after P4; it is kept on the local branch `release-0.61.0-candidate-1`, and `main` is back at `8b753306`.

## P4: a damaged marker's way out, the last key's id, and the upgrade's exact words (45 min, stop at 90; report `release-0.61.0-prep-P4-report.md`)

As the review's "P4" says, each its own commit:
1. **A present marker that is not a well-formed number is a lost marker**, with its number not known.
   - **`prikk format upgrade` restores it** (the writer lock, `verify` must pass, the current format written, no earlier number claimed).
   - **The sentence names it;** the kind stays `damaged-repository`.
   - **A well-formed number this version does not read is never touched.**
   - Tests and a red control, as the review lists them. The CHANGELOG and troubleshooting.
2. **`trust maintainer remove` of the last key: its own refusal id** (not `damaged-repository`), through the one rules function, named in
   `### Output changes`.
3. **`format upgrade` writes the marker and the replay-verified cache its `verify` writes:** `release-compatibility.md` and the help say
   so.
4. **The release commit again** (three files), the 15 gates, and the smoke on a fresh release build with its sha256 (add P4's cases to
   `smoke-0.61.0.sh`).

**Commit locally, never push.**

**P4 delivered and accepted 2026-12-01** (`825fe6f9` … `2af868e9`, pushed; review `.git-exclude/reviewed/release-0.61.0-prep-P4-review-v1.md`).
The candidate `73c7d57b` is kept on `release-0.61.0-candidate-2`; `main` is back at `2af868e9`.

## P5: two sentences, then the candidate again (15 min, stop at 30; report `release-0.61.0-prep-P5-report.md`)

As the P4 review's "P5" says:
1. **The damaged-marker sentence:** quote the marker's bytes untrimmed and escaped, and say *"which is not a well-formed format marker
   (one of 6, 7, 8 or 9 followed by a newline)"* in place of *"which is not a format number this version reads (it reads formats 6, 7,
   8 and 9)"*. Update the tests, smoke section 91, troubleshooting and the CHANGELOG.
2. **`format upgrade`'s outcome:** *"the format marker was lost or damaged; the number it held is not known, and the repository is now
   format 9"*.
3. **The release commit again** (three files), the 15 gates, and the smoke on a fresh release build with its sha256.

**Commit locally, never push.**

**P5 delivered and accepted 2026-12-01** (`3307099b` … `38a05fed`; review `.git-exclude/reviewed/release-0.61.0-prep-P5-review-v1.md`). **The
candidate `0b05c514` is not tagged:** a first-pass external review (relayed by the owner) found two blocking defects, both reproduced by the
architect (`.git-exclude/reviewed/external-064-first-pass-reading-v1.md`). It is kept on `release-0.61.0-candidate-3`; `main` is back at
`38a05fed`.

## P6: two blocking trust defects, then the candidate again (stop at 3 hours; report `release-0.61.0-prep-P6-report.md`)

Build each fix as the reading's "fix" sections say, each its own commit, each with **a test that reproduces the external finding as
written** and a red control:

1. **`trust import` resumes only an import this file started.**
   - A journal naming the file's hash is written atomically before the first write, and removed after the last.
   - **Without the journal, any trust record is `trust-record-exists`, and nothing is written.**
   - The three crash rows, and the kill sweep over `trust import` again.
   - **Test:** finding 1 as written (a working repository whose record is a prefix of the file's refuses, `.prikk` byte for byte
     unchanged).
   - **Red control:** resume without the journal.
2. **A witness of the chain's length and tip, outside the chain file.**
   - Each chain append is followed by an append to an append-only witness (on the policy side; decide the encoding now: format 9 is
     unreleased).
   - **The derivation requires:**
     - the chain to reach the witness's length;
     - its record there to hash to the witness's tip;
     - and the chain to be at most one ahead.
   - **Anything else is `PRIKK-TRUST-CHAIN-BROKEN`;** writers fail closed, and the way out is the sound-copy sequence.
   - `trust import` writes the witness, `trust export` carries it, and `--repair-tails` covers its torn tail.
   - **The crash rows, and the kill sweep over every trust writer.**
   - **Tests:** finding 2 as written (a retired key, the chain file deleted, then cut at a record boundary: each is `CHAIN-BROKEN`, the key is
     not adopted, `verify` and `doctor` fail).
   - **Red controls:** the derivation ignoring the witness, and accepting a chain two ahead.
   - **The threat model states the limit:** a consistent rewrite of both is RFC 172 §3A's self-attesting case, still undetectable; the
     witness catches loss and truncation.
3. **The CHANGELOG and docs for both,** then **the release commit again** (three files), the 15 gates, the smoke (both findings as
   sections), and a fresh release build with its sha256.

**Stop and ask if the witness cannot be made crash-consistent with the two appends,** or if any P6 change alters what a trust rule decides
beyond refusing these two states.

**Commit locally, never push.**

**P6 delivered and accepted 2026-12-01** (`7843bbd2`, `e499ffc7`, the candidate `78632645`, pushed; review
`.git-exclude/reviewed/release-0.61.0-prep-P6-review-v1.md`). CI 17/17; rehearsal 4/4. **External review 065: nothing blocks the tag**
(`.git-exclude/reviewed/external-065-reading-v1.md`). **One correction of words is required before it.**

## P7: the witness claims say exactly what it catches (docs only; 20 min; report `release-0.61.0-prep-P7-report.md`)

As the reading's "P7" says, **one commit on top of `78632645`** (no new release commit: 0.59.0's P4 precedent; the tag goes on this
commit):
1. **The CHANGELOG's witness entry:**
   - its headline says *the chain file* is caught when lost or cut while its witness survives;
   - *"What it does not catch"* adds **the chain and its witness lost or cut together** (silent, as before), and names the anchor that
     would catch it as a later format step, with no version.
2. **`trust-threat-model.md` line 229:** the same correction.
3. **`trust-threat-model.md`, `trust import`:** *it checks that the file is well-formed and that its chain derives (links and signatures);
   it does not check who made it, so importing it is trusting it whole.*
4. **The 15 gates on that commit,** and the smoke (unchanged: no code moves). Say that no file under `crates/` or `tools/` changed.

**Commit locally, never push.**

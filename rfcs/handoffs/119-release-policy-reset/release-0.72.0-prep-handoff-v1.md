# Release 0.72.0 preparation, as one series: the dev team's part

**Owner-authorized 2026-12-28.** The owner said *"Yes."* to: *May I start the release preparation for 0.72.0 once CI is green on Windows and macOS?* **LIVE.**

It ends in a candidate commit prepared locally. The candidate review, the tag, crates.io and the letters each need their own step after it.

Follow `release-prep-handoff-template.md`. This file fills in its blanks.

| | |
|---|---|
| theme | *what you once took in, you can put out again* |
| version | **0.72.0**, a minor. **A repository-format step, 12, made only by `prikk format upgrade --to 12`.** New: `prikk trust author retire`, `prikk sync unaccept`, `prikk doctor --unaccept-all`, `prikk unlock --pid`. P1 lists every new, renamed or retired `refusal-v1` id, doctor code, closed-set value and JSON field |
| CHANGELOG date | the day P3 lands, re-dated if the tag falls later: `## 0.72.0 — YYYY-MM-DD`. No block moves: the release commit has **three** files |
| last tag | `0.71.0` on `311b0fab`. Published x86_64 binary: `~/.pgtmp/rel-0.71.0/x/prikk` (sha256 `d3a6ad83…`). Name binaries by path |
| dependencies | **none moves.** `curve25519-dalek` 5.1.1 is out: the architect read its changes (a build option we do not use, and tests), and it brings us nothing. The `audit` gate is 0 |
| memory ratio | the release-gate profile against 0.71.0's tree, the same day, alternated. **Series 2 changed what an adopting import keeps in memory:** say what the profile does and does not see of it |
| smoke base | `.git-exclude/review-request/smoke-0.71.0.sh` (186 sections) |
| gates | **15, and `python3 scripts/check-book.py --build docs`** |

## How the series runs

As in 0.70.0's (`release-0.70.0-prep-handoff-v1.md`, *How the series runs*): P1, P2, P3 in order; one commit per change; do not wait for CI; the same working rule. One report, `.git-exclude/review-request/release-0.72.0-prep-series-report.md`. Stop and report when the memory ratio leaves the same-day pair's spread, when you find anything that belongs under `### Security`, when a ruling cannot hold, or after 4 hours.

**On time:** independent parts run beside each other (the sweep's reading while the smoke's sections run), and nothing runs beside the memory profile.

## P1: the sweep

1. **`--help`** against 0.71.0's binary, for every command and subcommand: name every changed line. The top-level help is the same (the architect compared it); say whether a person who looks for *taking work back* or *a lost machine* finds the way from it.
2. **The CHANGELOG.** Its block is written; it was written round by round, so read it as one text for a user.
   - **Every "before" is run on the published 0.71.0, every "after" on the candidate,** in text and in JSON where there is one. An entry whose "before" 0.71.0 does not print goes.
   - **One short bullet per change.** Several bullets are a page long (Series 2's, `archive verify`'s, the tracked file replaced by a folder): keep what a user does or sees, and move the rest to the page they link. No fact is dropped that stands nowhere else.
   - **`### Upgrading`** opens with format 12 and says who is refused: *every program that opens the repository with an older prikk*, not only a person.
   - Series 2 names Linux and macOS, and that nothing changes on Windows.
3. **The list of changed sentences,** by a script, from the two binaries, as for 0.71.0 (`release-0.71.0-prep-changed-sentences.txt`).
4. **The root-export diff** from `0.71.0`; `#[non_exhaustive]` on new report types; by crate, whether the public API breaks (`RepositoryFormat` does).
5. **Docs currency and the quote sweep.** Typed in order, as printed: *Working on More Than One Machine* §4 (a lost machine), *Taking accepted work back* in `sync.md`, *Work taken back, and a retired key* in `backup-restore.md`. **The front page's sample** against the candidate.
6. **`cargo package --list`; absence claims; the positioning lists** (a page that still says an author key cannot be retired, or that accepted work stays for good, is an absence claim). `release-compatibility.md` gets its 0.72.0 rows: what 0.71.0 does with an archive, a bundle and a sync artifact from a repository of format 12, and the reverse, run.
7. **Promises:** `find .git-exclude/upstream -path '*/send/*' -name '*.md' -not -path '*/draft/*' | xargs grep -n "0\.72"`. Confirm each on the candidate. And planeter's four wishes for taking work back (their letter of 2026-12-28, *Question 2*): the patches are named; it refuses for sealed work and for a patch another claim holds; twice is no error; a JSON form with the count. One line each, run.

## P2: measure and smoke

1. The memory measurement first, and nothing beside it.
2. **`smoke-0.72.0.sh`:** the base plus sections for this release, checking exit codes and JSON ids. Say which new sections fail on 0.71.0; one that passes there tests nothing new.
   - **Format 12:** only by `--to 12`; 0.71.0 refuses at open; a lost marker comes back as 12, with nothing retired; a stop between the log and the marker leaves a working repository.
   - **A lost machine:** the laptop's key is retired on the desktop, whose own key goes on signing; the stolen seed under another id reads `retired`; work on a branch stays `sound`; one's own retired key, and the printed steps typed to a commit, in a folder with a space.
   - **Taking back:** one of several is refused, and the printed command works; the content is in no byte of an archive made after; the next delivery of the same branch brings it back, and says so; sealed work is refused.
   - **The log:** damaged inside, missing, torn. Each has its way out, `verify` names it, and nothing that was taken back returns.
   - **A lost content** is named by `archive verify`, exit 1. **`unlock --pid`** clears the locks of one stopped process and refuses a running one. **A tracked file replaced by a folder, a link or a pipe:** `verify` 0.
   - **A long adoption** (Linux and macOS): no time in the smoke; the count of reads, or leave it to the test and say so.

## P3: the candidate

1. The CHANGELOG with P1's and P2's corrections, in its own commit.
2. The release commit: `Release 0.72.0: what you once took in, you can put out again`.
3. On that commit, tree untouched: the gates with their exit codes; the smoke on `cargo build --release --locked -p prikk` from an empty target directory, with its sha256.

## Not the team's

Pushing, the tag, crates.io, any letter; probe33 `--compare` and the candidate review letter; the release-build rehearsal; verifying the shipped assets and the site. **The remainder of the docs modularity row** does not hold this release.

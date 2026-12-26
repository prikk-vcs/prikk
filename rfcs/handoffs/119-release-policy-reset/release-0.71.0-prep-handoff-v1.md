# Release 0.71.0 preparation, as one series: the dev team's part

**Owner-authorized 2026-12-26.** The owner said *"Yes."* to: *May I start the 0.71.0 release preparation with the dev team once this fix round is accepted (preparation only, with no tag and no publishing)?* **LIVE since 2026-12-26:** the fix round is accepted (`.git-exclude/reviewed/0.71.0-round-5-review-v1.md`).

It ends in a candidate commit prepared locally. The candidate review, the tag, crates.io, any advisory and the letters each need the owner's word again.

Follow `release-prep-handoff-template.md`. This file fills in its blanks.

| | |
|---|---|
| theme | *an archive no longer carries what you took back, and two machines that both worked meet again* |
| version | **0.71.0**, a minor. **No repository-format step.** No new command. P1 lists every new, renamed or retired `refusal-v1` id, doctor code, closed-set value and JSON field |
| CHANGELOG date | the day P3 lands, re-dated if the tag falls later: `## 0.71.0 — YYYY-MM-DD`. No block moves this time: the release commit has **three** files |
| last tag | `0.70.0` on `0aa9bc6a`. Published x86_64 binary: `~/.pgtmp/rel-0.70.0/x/prikk` (sha256 `40f28d6f…`). Name binaries by path |
| memory ratio | the release-gate profile against 0.70.0's tree, the same day, alternated. **Series 3 changed how an import writes and what `verify` reads:** if a replay-shaped reader changed, say so and run the full driver |
| smoke base | `.git-exclude/review-request/smoke-0.70.0.sh` |
| gates | **15** |

## How the series runs

As in 0.70.0's (`release-0.70.0-prep-handoff-v1.md`, *How the series runs*): P0 to P3 in order; one commit per change; one report, `.git-exclude/review-request/release-0.71.0-prep-series-report.md`; do not wait for CI; the same working rule. Stop and report when the memory ratio leaves the same-day pair's spread, when you find anything that belongs under `### Security`, when a ruling cannot hold, or after 4 hours.

## P0: two small things first (45 min)

1. **The wider excuse** (the review's *Q*). A block that nothing local reaches is a note when its replay fails for any reason but these three, which stay failures: a wrong shape; a patch that does not decode by `decode_patch_operations_for_admission`; an object it needs that is not held or cannot be read. Controls: a well-formed patch that does not apply, received (note, `reached_by` `received`), after `received remove` (note, `nothing`), and with a local ref at the block (exit 1); a missing blob stays exit 1; **the u4b tests unchanged**; and one new parity row, the patch that does not apply: `verify` and `archive verify` both pass. A plain import of the malformed patch refuses before the first write, by bundle and by archive: say which test holds it, or add one.
2. **The docs build is red on `main`** (`scripts/check-book.py`): `commands.md:797`, `<why>` outside a code span; `troubleshooting.md:926`, a link to a heading that is gone. Look for both kinds in every page changed since `0.70.0`. If `mdbook` is not installed here, say so; the architect reads the docs run after the push.

Each is its own commit. Go on to P1 without waiting for a review.

## P1: the sweep

1. **`--help`** against 0.70.0's binary: name every changed line.
2. **The CHANGELOG, written now.** It holds released changes only, so the whole block is new. The sources are the *output changes* lists of the round reports (`0.71.0-round-1-report.md`, `-round-2-report.md` §2 and §4.x, `-round-2-fix-report.md`, `-series-3-build-report.md`, `-series-3-fix-report.md`).
   - **Every "before" is run on the published 0.70.0, every "after" on the candidate,** in text and, where there is one, in JSON. An entry whose "before" 0.70.0 does not print goes. The final behaviour only: Series 2 and 3 were rewritten over several rounds.
   - **`### Upgrading`,** at least: `archive export` leaves out what nothing reaches (a copy of `.prikk/` still keeps it); a first adoption, `archive import --adopt` and `merge` now refuse history that fails `verify`, and the way that still reads its files; the changed refusal ids, one line for each; `log --after <old tip>` refuses after a branch moved to a merge, and names the way; the library's changes.
   - **The two unsigned-record entries** hold from 0.60.0, not from 0.70.0.
   - **"No import succeeds and leaves `verify` failing"** names its exception: a repository with no adopted maintainer key.
   - **One entry waits for the architect:** `log` and control characters in a received message. Do not describe it in any tracked file. Put the behaviour, and the releases you ran it on, in the report only.
   - Import speed: say what was measured, on what, and how often. No factor without both figures.
3. **The list for inklkunn:** by a script, from the two releases' binaries, every refusal, note and `doctor` finding whose sentence changed. It goes in the report; we promised it.
4. **The root-export diff** from `0.70.0`; `#[non_exhaustive]` on new report types; by crate, whether the public API breaks.
5. **Docs currency and the quote sweep;** the commands of *Following One Branch* and *Backup and Restore*, in order, as printed. **The front page's sample** against the candidate.
6. **`cargo package --list`; absence claims; the positioning lists.** `release-compatibility.md` gets its 0.71.0 rows: what 0.70.0 does with an archive and a bundle from 0.71.0, and the reverse, run.
7. **Promises:** `find .git-exclude/upstream -path '*/send/*' -name '*.md' -not -path '*/draft/*' | xargs grep -n "0\.71"`. Confirm each on the candidate. And one from external 100 §3: an advance stopped between a state's pointer and its log record, with a file changed since. Say what the candidate does.

## P2: measure and smoke

1. The memory measurement first, and nothing beside it.
2. **`smoke-0.71.0.sh`:** the base plus sections for this release, checking exit codes and JSON ids. Say which new sections fail on 0.70.0; one that passes there tests nothing new.
   - **Leave out:** a file committed, sealed nowhere and taken back is not in the archive; accepted work is; the archive restores and `verify` is 0. A lost received index is said.
   - **Meet:** two machines that both worked end on one tip with no new repository; a keyless third follows.
   - **Refusals:** each changed id, the same in `bundle preview`, `bundle import` and `archive import`.
   - **Not replayed:** needs a build that forges, so it is a test, not smoke. Say so in the script.
   - **A lost object index** is named, and `doctor --repair-index` cures it. **A torn last record** stays exit 0.
   - **A stopped import** is finished by the same import, and its worktree temporary is removed by `doctor --remove-stale-temps`; a file of the older shape is listed and kept.

## P3: the candidate

1. The CHANGELOG with P1's and P2's corrections, in its own commit.
2. The release commit: `Release 0.71.0: an archive leaves out what you took back, and two machines meet again`.
3. On that commit, tree untouched: the 15 gates with their exit codes; the smoke on `cargo build --release --locked -p prikk` from an empty target directory, with its sha256.

## Not the team's

Pushing, the tag, crates.io, an advisory, any letter; probe33 `--compare` and the candidate review letter; the release-build rehearsal; verifying the shipped assets and the site. **The remainder of the docs modularity row** (`0.70.0-series-5b-report.md` §4) does not hold this release; the architect re-schedules it.

# Release 0.63.0: a lost marker must not turn the anchor off; then the release commit again

**LIVE, 2026-12-04.** The external architect's reply to 068 grades one finding as blocking 0.63.0, and I confirm it by my own
measurement.
- **Their reply:** `.git-exclude/upstream/external-architect/receive/068-reply-the-0-63-0-candidate-491f616d/README.md` §2.
- **My reading:** `.git-exclude/reviewed/external-068-reply-reading-v1.md`.
- **My log:** `.git-exclude/logs/0.63.0-reviews/068-reply-s2-lost-marker-491f616d.txt`.

**`491f616d` stays the published tip; it is not tagged.** This series lands on top of it, ending in a new release commit.

## The finding

1. A format-10 repository loses `.prikk/FORMAT`.
2. Every command names `prikk format upgrade`, which **writes 9**: *"the repository is now format 9"*.
3. At 9 the anchor is not read. `trust/` restored from an older copy then reads `verify` 0 and `doctor` 0, and **a removed key is adopted
   again**, with the anchor file on disk recording the truth.

The other order (the cut first, then the lost marker) is caught today. This one is not.

**The sentences are also 0.61.0's:** *"writes format 9 (prikk before 0.61.0 does not open format 9)"* and *"there is no downgrade"*
(`lost_marker.rs` about line 109, `format_marker.rs` about line 186, and the upgrade's note).

## How the series runs

- **H1, H2, H3, one commit each, then the release commit.** One sitting, about 2.5 hours.
- **One report:** `.git-exclude/review-request/release-0.63.0-lost-marker-report.md`.
- **Stop when:**
  - a state exists where the anchor is there and writing 10 would be wrong (name it, measured);
  - or 3.5 hours.
- R1 scope (`CPUQuota=400%`, `nice -n 19`, `CARGO_BUILD_JOBS=4`). **A worktree on `/dev/shm` builds with `CARGO_TARGET_DIR` on disk:**
  a tmpfs target is charged to the gate's 8G scope. Commit locally, never push. Name binaries by path.

## H1: the restore writes 10 where the chain's anchor is there (75 min)

**The rule.** The lost-marker and damaged-marker restore (both paths into `format upgrade`) works as follows:
- It **holds an anchor file that is there to the chain first,** as it does now. A cut is refused with `PRIKK-TRUST-CHAIN-BROKEN`'s
  sentence.
- **Then it writes 10 when `.prikk/anchor/trust.container` exists,** whatever its size: `init` at 10 writes it empty.
- **It writes 9 only when there is none.**
- An upgrade killed after the anchor's rename completes to 10 as now.

**The sentences say what is true in 0.63.0:**
- **The lost or damaged marker's refusal** (every command) says what the restore writes: *format 9, or 10 where the chain's anchor
  (`.prikk/anchor/trust.container`) is there*. Drop *"prikk before 0.61.0 does not open format 9"*, or make it true per format.
- **The restore's own lines** say which format it wrote and why. *"The chain's anchor is here, so the repository is format 10"*, or *"no
  anchor is here, so it is format 9"*. **In the second case it says the limit plainly:** a format-10 repository that lost its anchor as
  well reads as 9, and from then on the anchor no longer protects it.
- **Check every sentence that says *no downgrade* or names who opens what, against what the restore now writes.**

**The threat model:**
- the row *"a format-10 repository whose marker is lost"* covers **both orders** (the cut first, or the marker first);
- **one new row:** the marker and the anchor lost together read as format 9, which is silent, as with *a pair lost before the upgrade*.

**Measure, on the release build, each in its own copy** (`setup` at 10, a block, `add K`, `trust/` copied, `remove K`):
- **the marker lost, then `format upgrade`:** `FORMAT` is 10, and the line says why;
- **then `trust/` restored from the older copy:** `PRIKK-TRUST-CHAIN-BROKEN` (`verify` 1, and the list and the writers refuse);
- **the marker damaged** (a byte changed) instead of lost: the same;
- **the marker and the anchor both lost:** 9, with the limit sentence;
- **the anchor file empty** (`init` at 10, no chain): 10;
- **an upgrade from 9 killed after the anchor's rename,** then the restore: 10, as now.

**The external architect's `hand-marker.sh`** (`…/068-reply-…/reproduce/hand-marker.sh`):
- **read it first,** together with what it depends on. It needs probe44's fixture (`probe44*`, run first), and it sources `lib053.sh`.
  I read `hand-marker.sh` (12 lines) and found nothing outside its own directory under `PRIKK_DISK`. Read the other two the same way;
- run it against the release binary, in an R1 scope with a temporary `HOME`;
- **their expectation:** step 3 says 10, and step 4 is `CHAIN-BROKEN`. Put its output in the logs.

**Red control:** write 9 again where the anchor is there. The test goes red.

**Words:**
- **This is an unreleased defect of the anchor,** so it folds into the existing anchor entries (`### Upgrading`, the `format upgrade`
  bullet, and `### Added`), with no *Fixed* entry.
- **The lost-marker sentence's change** goes into the existing Output changes bullet that names the marker sentence.
- Update `troubleshooting.md`'s lost-marker section (*"Run it once more to move the repository on to format 10"* is no longer how it
  works where the anchor is there), and `commands.md`'s `format upgrade` entry.

## H2: a format-9 repository holding an anchor is named (45 min)

**Ruled for 0.63.0:** `verify` and `doctor` say when a format-9 repository holds `.prikk/anchor/trust.container`:
- **a warning, with the exit unchanged;** for `doctor`, a code of its own in `doctor-report-v1`'s open set (name it);
- **it names `prikk format upgrade`.** That completes an upgrade killed after the anchor's rename, and where the marker was rewritten and
  the chain cut, it refuses with the chain's sentence.

**Holding the anchor to the chain at format 9 is 0.64.0** (ROADMAP row, mine).

**Measure:**
- an upgrade killed after the anchor's rename: the warning, then `format upgrade` reaches 10, and the warning is gone;
- the marker rewritten from 10 to 9, then the chain and witness restored from an older copy: the warning, then `format upgrade` refuses
  with `PRIKK-TRUST-CHAIN-BROKEN`'s sentence;
- a format-9 repository with no anchor: no warning.

**Red control:** remove the check. A test goes red.

**Words:** an Output changes bullet (the new doctor code, and the `verify` line), `json.md`'s code list, and `troubleshooting.md`.

## H3: our sweep and `setup`'s key-file ordinals (20 min, words or a test only)

**The external architect's §5:** a `setup` killed between a key's `.key-id` and its seed (their ordinals 249 to 253 and 259 to 262 of 289)
leaves a `.key-id` without a seed. The rerun refuses and names the file to remove: the 0.59.0 rule, *prikk never deletes a key file*.

**Our `real_kill_sweep` `setup` row names one alternative only** (adoption by a record). **Say which holds:**
- **(a) our sweep does not reach those ordinals:** why (key directory, syscall classes), and name the blind spot in the row's doc;
- **(b) it reaches them and passes:** say how.

**Where (a) holds:** add those ordinals to the row as a named alternative. The rerun refuses with the exact sentence, and following it
(the one file removed by hand, then `setup` again) works. **Or** say why that cannot be reached in the harness, and the row's doc names
the exception.

## The release commit, then the checks

1. **The smoke gains section 106:** H1's six states and H2's three, on the release binary. The published 0.62.0's restore of a lost
   marker on a format-9 repository stays 9.
2. **The release commit:** the same three files and message. The CHANGELOG is dated `## 0.63.0 — <the day it lands>`.
3. **On that commit:**
   - `prikk-release-policy`'s tests;
   - **the 15 gates with `exit $?`**, then the timestamp, the commit and `git status --porcelain`;
   - `cargo build --release --locked -p prikk` and its sha256;
   - **the whole smoke on that binary.**

## The report

At its head:
- the commits;
- the gates log's last lines;
- the suite count;
- the sha256;
- the smoke count.

Then H1's states, with `hand-marker.sh`'s output; H2's states, and its doctor code; H3's answer; the red controls; and stops.

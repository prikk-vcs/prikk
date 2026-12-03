# Release 0.63.0 preparation, the fix round: one docs line, the `--ref` clause, and the trust list on a closed branch

**LIVE, 2026-12-04.** The prep series is accepted: `.git-exclude/reviewed/release-0.63.0-prep-review-v1.md`.

**Where things stand:**
- **P1's three commits are pushed** (`6149b898`, `f164c241`, `b44fcd8e`), with my records commit on top.
- **`c0524614` was not pushed.** I moved local `main` back to `origin/main`, so the release commit is made again, after F1 to F3.

**F3 is added to 0.63.0 by the owner, 2026-12-04** (*"Fold into 0.63.0"*), from inklkunn's letter of 2026-12-03
(`.git-exclude/upstream/inklkunn/receive/2026-12-03-the-trust-list-on-a-closed-branch-and-log-after.md`). My measurement, on 0.62.0 and
the candidate: `.git-exclude/logs/0.63.0-reviews/inklkunn-trust-list-closed-branch-0.62.0-and-c0524614.txt`.

## How the series runs

- **F1, F2, F3, one commit each, then the release commit.** One sitting, about 2 hours.
- **One report:** `.git-exclude/review-request/release-0.63.0-prep-fix-report.md`.
- **Stop when:**
  - F3's statement line has a reading this handoff does not settle (see F3);
  - or 3 hours.
- R1 scope (`CPUQuota=400%`, `nice -n 19`, `CARGO_BUILD_JOBS=4`). Commit locally, never push. Name binaries by path.

## F1: troubleshooting's range (10 min)

- In `docs/src/guide/troubleshooting.md:1039`, *(0.60.0 and earlier)* becomes *(0.62.0 and earlier)*. From 0.63.0 the upgrade goes
  to 10, which 0.61.0 and 0.62.0 refuse too.
- In the same commit, remove one of the two blank lines before `## 0.62.0` in `CHANGELOG.md`.
- Docs only, so no CHANGELOG entry.

## F2: *"`--ref` given explicitly still works meanwhile"* is said only by a command that takes `--ref` (45 min)

**What I measured on the candidate**, at format 10 with `heads/main` closed:
- `trust maintainer list` refuses, and its sentence ends with that clause;
- `trust maintainer list --ref heads/main` is a usage error.

**The cause:** 0.62.0 said the clause only in `doctor`'s advice. 0.63.0 put it into the refusal of every command that reads the
default branch, through `WAY_OUT_SWITCH_TO_THE_DEFAULT`, `WAY_OUT_GENERAL` and `way_out_seal_then_switch` (`branch_switch.rs` about
lines 638 to 648).

**This is an unreleased defect of 0.63.0's own sentence,** so it folds into the existing `### Output changes` entry *The way out over an
unusable `.prikk/current-branch`*. No `### Fixed` entry.

**The rule:**
- **a refusal says the clause only when the refusing command takes `--ref`;**
- `doctor` and `verify` say what they said in 0.62.0.

**List the class from the code:** every command whose refusal can carry one of the three sentences, each marked *takes `--ref`* or
*not*. Put the list in the report.

**Measure:** for one command of each kind, walk the sentence to its end. For a command that takes `--ref`, its `--ref` form works on
the closed branch. For one that does not, the clause is gone.

**Red control:** put the clause back for one command without `--ref`. Its row goes red.

## F3: `trust maintainer list` answers whatever the current branch is (45 min)

**What happens now:**
- In a format-9 or format-10 repository whose current branch is closed, `trust maintainer list` (text and JSON) exits 1 with the pointer
  refusal (`refusal-v1` id `refused`).
- **Format 8 answers.** `check`, `add`, `remove` and the `--plan-only` forms answer.
- **The cause:** the list's statement line (`for_a_statement`) reads the current branch's tip.

**Why it matters:** in a key compromise, the key that closed the branch can be the one being retired, and the operator cannot see what
the repository trusts.

**The rule:** the list never refuses for the current branch.
- **Where the current branch cannot give a tip** (closed; a pointer that is empty, unusable, or names a branch that does not exist),
  the list exits 0:
  - **JSON:** `for_a_statement.in_history` is `null`, a value already documented as nullable.
  - **Text:** the `for a statement:` line says it cannot be made here and why, and names the way out, the same sentence the
    refusal named.
  - The keys, the chain and the trust tip print as they do now.
- **Do not print a closed branch's tip as the statement's block.** Whether a statement naming it would apply is not measured, and the list
  must not advise one that might not.
  - **If you find a reading where null is wrong** (for example a state where the old line was right and the new one drops it), **stop
    and report.**

**Measure:** every pointer state named above, at formats 9 and 10, text and JSON. Each exits 0, and keys and chain match an open-branch
run of the same repository. Format 8 is unchanged.

**Red control:** restore the refusal. The test goes red.

**Words:**
- **CHANGELOG `### Fixed`:** *`trust maintainer list` refused in a format-9 or format-10 repository whose current branch was closed or
  unusable, so the adopted set could not be listed* (0.61.0 to 0.62.0).
- **`### Output changes`:** the list exits 0 there, and `for_a_statement.in_history` is `null` there.
- **`json.md`:** the `in_history` row names the new null case, *(0.63.0)*.

## The release commit, then the checks

1. **The smoke gains section 105:**
   - F3 on the release build: at format 10 with `heads/main` closed, `trust maintainer list` and its JSON exit 0, and `in_history` is
     `null`;
   - the published 0.62.0 refuses the same repository at format 9.
   - F2: one row.
2. **The release commit:** the same three files as `c0524614` (`Cargo.toml`, `Cargo.lock`, `CHANGELOG.md` dated
   `## 0.63.0 — 2026-12-04`), with the same message.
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

Then F2's list, F3's state table, the red controls, and stops.

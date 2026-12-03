# Release 0.63.0 preparation, fix round 2: no `--ref` clause where nothing is published, then the release commit

**LIVE, 2026-12-04.** The fix round is accepted, and F1 to F3 are pushed (`21e311c7`, `b3172202`, `1dba4636`).
- The review: `.git-exclude/reviewed/release-0.63.0-prep-fix-review-v1.md`.
- **`27c721fc` was not pushed.** I moved local `main` back to `origin/main`, so the release commit is made again after G1.

## G1: the clause is said only where something is published (45 min, one commit)

**What you found, and I measured:** with the pointer unusable and nothing published (your *unborn-empty* and *queued-elsewhere* states),
`log`, `tree`, `cat`, `extract`, `checkout`, `worktree-status` and the `rollback`/`inverse` commands say *"`--ref` given explicitly
still works meanwhile"*. **`--ref heads/main` (or the queue's ref) then answers *does not exist in this repository*.**

**Ruled: in those states the clause goes, for every reader:**
- refusals, whether or not the command takes `--ref`;
- **`doctor`'s recommendation and `verify`'s warning too.**

**Why reports too:** 3b's *one sentence in `doctor` and in `commit`'s refusal* holds only if both drop it. Your proposed condition in
`current_branch_way_out` is the place.

**Where something is published, F2's rule stands unchanged.**

**Measure, on the release build:**
- the *unborn-empty* and *queued-elsewhere* states: the clause is in no refusal, and not in `doctor` or `verify`;
- the closed-branch state: the clause is said by the commands that take `--ref`, and `log --ref heads/main` answers.

**3b's walk test** compares the sentence without the clause in those states.

**Red control:** put the clause back in the unpublished states. A test goes red.

**Words:** one sentence in the Output changes entry *The way out over an unusable `.prikk/current-branch`*: *it says that `--ref` still
works only where the command takes it and something is published*. No *Fixed* entry.

**Smoke:** section 105 gains one row: the unborn state's refusal holds no clause.

## The release commit, then the checks

1. **The release commit:** the same three files and message as `27c721fc`.
2. **On that commit:**
   - `prikk-release-policy`'s tests;
   - **the 15 gates with `exit $?`**, then the timestamp, the commit and `git status --porcelain`;
   - the release build's sha256;
   - **the whole smoke on that binary.**

R1 scope. Commit locally, never push. **Stop** at a state where dropping the clause loses the only way out a reader is given, or at
2 hours.

## The report

`.git-exclude/review-request/release-0.63.0-prep-fix-2-report.md`. At its head:
- the commits;
- the gates log's last lines;
- the suite count;
- the sha256;
- the smoke count.

Then the measured states, and the red control.

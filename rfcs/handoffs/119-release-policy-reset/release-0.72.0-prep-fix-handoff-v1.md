# Release 0.72.0 preparation: the last round before the cut

Architect, 2026-12-29. **LIVE.** On the candidate `c965ff07`. The review is `.git-exclude/reviewed/release-0.72.0-prep-review-v1.md`; it says why. Four small parts, one commit each where a tracked file changes, on top of what is pushed. No commit is amended.

1. **The four enums** `UnreadableLog`, `WhyNeeded`, `UnacceptRefusal` and `UnacceptOutcome` get `#[non_exhaustive]`, as their sister `AuthorRetirementOutcome` has it. In the CLI, the arm for a value it does not know **refuses with exit 1 and says so**; it never reads as done.
2. **The top-level help.** `trust`: *Trust maintainer keys; list or retire author keys*. `sync`: *Exchange patches as files; take accepted work back*. (The two you proposed pass 80 columns.) The one test that quotes the old line follows (`k1_see_who_wrote_it.rs:510`), and the changed-sentences list is made again. If a word of these is untrue when you run it, say so and change it.
3. **Smoke section 190.** The failed run did not damage the log. `printf '\377'` writes a constant, and the byte held `0xFF` already: one run in 256. **Byte 60 is a byte of a claim id too, so the cure keeps the chance.** Read the byte, change it, write it back, and check that the file differs before going on. Look for the same constant in sections 1 to 189 (`grep -n "377"`), and give those that can meet it the same cure. Correct F8 in the report, and the comment in the script.
4. **The candidate again.** The CHANGELOG heading takes the day of this commit, `## 0.72.0 — YYYY-MM-DD`. Then, tree untouched: the 15 gates, the check of the book, and the smoke on a build from an empty target directory, with its sha256. The memory measurement stands; it is not repeated.

**Not in this round:** `R1_BUILD_JOBS` in `gates.py`. Use the way of your final run (target on disk, the test binaries built first). It has a ROADMAP row.

**Report:** `.git-exclude/review-request/release-0.72.0-prep-fix-report.md`, short.

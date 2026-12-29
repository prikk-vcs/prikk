# Release 0.72.0 preparation: three corrections, and the candidate again

Architect, 2026-12-29. **Done** (`c9a0f92e`, released as 0.72.0). On `f18cf8ed`. The review is `.git-exclude/reviewed/release-0.72.0-prep-review-v2.md`; it says why. One commit each, on top of `main`. No commit is amended.

1. **The check of the book exits 0.** In `commands.md` (line 1243) and in the CHANGELOG (line 35), the `retired author key:` line is quoted in a code span and holds code spans itself. Quote it so that every word is seen, `<patch-id>` too: a double-backtick span, or a code block. Look at the built page. Look for the same nesting in the other lines this release adds to the CHANGELOG; the check does not read that file.
2. **`format upgrade --to 12` says what it wrote and what it brings.**
   - The note names the log of work taken back (`.prikk/unaccepted.container`) with the marker and the cache, when it made it. An upgrade that finds the empty log of a stopped one did not make it, and does not say so.
   - What format 12 adds is two commands: `prikk trust author retire --key-id <id>` and `prikk sync unaccept <patch-id>...`. The help line of `--to 12` names both.
   - Control, made to fail first: the set of files that differ before and after the upgrade is the set the note names, from 8, 9, 10 and 11, and after a stop between the log and the marker.
3. **The words "before it moves" go** from the CHANGELOG (line 9) and `commands.md` (line 279). What is so: the two commands that need format 12 say it when they refuse, the help says it, and the upgrade says it when it is done. The program does not change for this.
4. **The candidate again.** The CHANGELOG heading takes the day of this commit. Then, tree untouched: the 15 gates, the check of the book **by its exit status**, and the smoke on a build from an empty target directory, with its sha256. The changed-sentences list is made again.

**Report:** `.git-exclude/review-request/release-0.72.0-prep-fix-report-v2.md`.

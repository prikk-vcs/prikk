# Release 0.66.0: remake the candidate without the theme line (fix 1)

**LIVE, 2026-12-09.** Review: `.git-exclude/reviewed/release-0.66.0-prep-p2-p3-review-v1.md`. **P2 and P3 are accepted except F1.**
Report: append `## Candidate fix 1` to `.git-exclude/review-request/release-0.66.0-prep-series-report.md`. About 30 minutes.

**F1, my error in the prep handoff.** RFC 161 §3 says a dated section opens with `### Security`, `### Upgrading` and
`### Output changes`. The bold theme line under `## Unreleased`, and then under `## 0.66.0 — 2026-12-09`, comes before them.
**Remove it and the blank line after it.** The theme stays in the release commit's subject.

1. **Make the candidate again on `origin/main`** (my records commit on `226b8fad`).
   - `54a05609` and `afcee726` were never pushed. Do not push them, and do not build on them.
   - **Commit A:** `54a05609`'s change without the theme line, with the same subject minus *"and theme line"*.
   - **Commit B:** the release commit as `afcee726` (the three files, the same subject).
   - Check that `git diff afcee726 B -- CHANGELOG.md Cargo.toml Cargo.lock` is the theme line and its blank line only. They are
     kept reachable as the local branch `candidate-afcee726`: delete it once B is reported.
2. **On B, with the tree untouched:**
   - `prikk-release-policy`'s tests;
   - `python3 scripts/gates.py`, with `exit $?`;
   - `cargo build --release --locked -p prikk`, and its sha256.
3. **The binary must be byte-equal to `0a5bbbd9…`,** since `CHANGELOG.md` is not compiled in.
   - If it is, the smoke and the memory results carry over. Say so; do not re-run them.
   - If it is not, stop and report.
4. **Report** B's id, the gate log path and its time against the commit's, the sha256, and that diff.

**Not the team's:** as in the prep handoff (pushing, probe51, probe33, the rehearsal, the letter, the tag).

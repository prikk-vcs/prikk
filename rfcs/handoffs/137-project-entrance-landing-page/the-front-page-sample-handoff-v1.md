# The front page's sample is what prikk prints — handoff v1

Architect, 2026-12-24. **LIVE.** Small: two commits. Base: `main` after the tag `0.70.0`.

## Why

`docs/landing/index.html:675-676` shows, under *Real output, not a mockup*, two notes that `prikk commit` does not print: that the message is
not stored (false since 0.32.0) and that patch algebra is a later increment (the line went in 0.67.0; `prikk merge` executes proven-confluent
merges). A new external reader took both for the state of 0.68.0. No check reads this page.

## Commit 1: the page, and the test that holds it

1. Replace the sample with the output of the release build, from a fresh `prikk setup` repository holding one new file `hello.txt`. Show the
   three commands the page already names in *Commit. Seal. Verify.*, or `commit` and `log`: your choice, the shorter that shows the message in history.
   Lines may be left out only where the page says so visibly (`…`). Ids may be shortened, with `...`.
2. Read every other sentence on the page against the 0.70.0 binary. List each in the report with *true* or the change.
3. A test runs the sample's commands and compares each shown line with the real output, ids and paths masked. It reads the page itself, not a copy.
   **Control:** put one of the two old notes back; the test must fail and name the line. Report the output.

**Change nothing under `docs/src` in this commit.** The site may be published from it before 0.71.0, and the book there must stay 0.70.0's.

## Commit 2: the crate documentation

`crates/prikk-store/src/lib.rs:5-17`, `crates/prikk-cli/src/main.rs:15`, `crates/prikk-store/src/patch_inverse.rs:6`: say what is so now.
`grep` the crates' `//!` headers for *later increment* and *separate increment*, and judge each hit. Comments only.

## Report

`.git-exclude/review-request/the-front-page-sample-report.md`: the two shas, the gates' exit codes, item 2's list, the control's output.

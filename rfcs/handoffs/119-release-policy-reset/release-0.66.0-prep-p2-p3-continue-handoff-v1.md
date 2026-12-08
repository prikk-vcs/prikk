# Release 0.66.0 prep: continue with P2 and P3, with the Security rulings

**LIVE, 2026-12-09.**
- **It continues** `release-0.66.0-prep-handoff-v1.md`, which stopped after P1 on its own rule. P1 was accepted and pushed (`2d7b0af0`).
- **Rulings:** `.git-exclude/reviewed/release-0.66.0-prep-p1-review-v1.md`.
- **Report:** append §P2 and §P3 to `.git-exclude/review-request/release-0.66.0-prep-series-report.md`, and say at its top that it now
  covers all three parts.

## The rulings, for P3's CHANGELOG

- **R1:** `### Security`, your text as proposed (the adopting imports).
- **R2:** `### Security`, one bullet: `bundle preview`'s quadratic time on a received bundle.
  - Say that it is **time only**, on a command that writes nothing, with the figures.
  - Measure the affected range on the oldest and newest published binaries you have (at least 0.54.0 and 0.65.0), on the shape that
    shares nothing.
  - Give the earlier range as read from the code, and say so.
  - Action: upgrade; no advisory.
- **R3:** both `### Changed — breaking once` headings stay.
- **R4:** no library break. The CHANGELOG stands as you wrote it.

## P2 and P3

**As in the prep handoff,** with your reading of P2: **the full RFC 133 driver**, because it exercises `tree`, measured against
0.65.0's tree the same day, alternated. The architect runs nothing on this machine while the measurement runs.
- If the machine is not quiet when you start, note the load and the processes you did not start.
- If the load stays high, say so and wait. Do not measure on a loaded machine.

**P3's CHANGELOG date:** the day P3 lands. The architect re-dates it if the tag falls later, which is likely: the tag waits for the
external architect's answer to a candidate letter, and then for the owner's word.

**The stop rules and the working rule are the prep handoff's.**

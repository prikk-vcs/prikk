# Release 0.70.0 preparation: every import judges a new patch's author signature (handoff)

**LIVE, 2026-12-24. It holds the tag.** No tag, nothing published, no push. Report: `.git-exclude/review-request/release-0.70.0-prep-fix-6-report.md`. One part, about 60 minutes. The review with the measurements: `.git-exclude/reviewed/release-0.70.0-prep-fix-5-review-v1.md`.

## The rule

**Every `bundle import` and `bundle preview`, with or without `--adopt`, judges the author signatures of every patch that is new here, against the keys this repository holds and the keys the bundle carries. One that does not verify refuses the delivery before the first write.** Today two ways lead past it:

1. **A first delivery.** No key is held yet, and the carried one is not used. One flipped bit gives `verify` 1, and where the bit is in the carried key, the undamaged file is refused afterwards as a key rotation (`reply-100-kit/arch-first-delivery.sh`).
2. **`--adopt` where nothing advances:** diverged branches, or a sender's key that is not adopted (`reply-100-kit/arch-diverged-bad-author.sh`).

## Rulings

- **One check in one place,** for all of them. Where an advance would also have refused with `delivered-history-fails-verify`, the earlier refusal may win: change that test's expected words. The advance's own check stays, for patches already held.
- An id bound to two keys keeps its own sentence, as now. A signature with no key anywhere is still no failure.
- **This amends DC-53 D7** (*import records material; `verify` decides*): recorded in `design-stage-2-v1.md` §4 with this handoff. No trust is given by it. `dc53_stage2_vector8_…` becomes: refused, nothing written, no key recorded.
- The sentence says *patch … whose author signature does not verify*. That is also true where the key is what was damaged.
- Archives are not changed (0.71.0, ROADMAP).
- **Stop and report** if an honest bundle is refused, or if another of our tests rests on the old rule in a way that is not this one.

## Controls

- The kept bit-flip test gets two more receivers: one that holds nothing, and one whose branch has diverged.
- **Every byte, on the final build:** `probe67` both ways; your first-delivery sweep, three ways; the diverged receiver with `--adopt`. All: no exit 0 with `verify` 1.
- The undamaged file imports after each refused one, first delivery included.
- **Cost:** an import of at least 1,000 new patches before and after, each run alone, three times.
- The honest matrix again.

## Small

- `s5-plain-bad-author.pbndl`: flip a byte **of the signature**. A second fixture for a damaged carried key. Smoke: both, first delivery and diverged.
- CHANGELOG: widen the entry on the damaged author signature (every import; the key case; 0.69.0 measured). The added sentence in the stopped-import entry ends *as the switch's own test does not*, which does not read: say it plainly.

The candidate: 15 gates, the release build's sha256, the whole smoke, the book check. The CHANGELOG date stays.

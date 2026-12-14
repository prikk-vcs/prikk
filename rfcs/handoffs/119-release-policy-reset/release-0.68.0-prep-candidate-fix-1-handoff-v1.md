# Release 0.68.0: a retired key is not adopted again, with no exception (candidate fix 1)

**LIVE, 2026-12-15.** Authorized by the owner 2026-12-15 (*"Yes."* to fixing C7 before the tag, in the same commit series as the CHANGELOG
re-date). About 90 minutes. **One trust condition, its words, and three CHANGELOG sentences.** Report: append `## Candidate fix 1` to
`.git-exclude/review-request/release-0.68.0-prep-series-report.md`.

**Sources:**
- external reply 087 (`.git-exclude/upstream/external-architect/receive/087-reply-the-0-68-0-candidate-8e521a1b/README.md`, §2.2, §3.1, §3.2);
- my reading (`.git-exclude/reviewed/external-087-reply-reading-v1.md`);
- my runs (`.git-exclude/logs/release-0.68.0-prep/arch-087-hand-one-id.txt`, `arch-087-hand-resumed-cut.txt`);
- the ROADMAP rows of `80c9e2ea`.

Their kit is in the reply's `reproduce/`. `hand-one-id.sh` needs only ordinary commands. `hand-resumed-cut.sh` and `probe60.py` need sctrace
v5.3: build it from `reproduce/sctrace/sctrace.c` (`cc -O2`); its only change from v5.2 is `SCTRACE_RUN_AT_READ`.

## F1: the condition (087 §2.2, C7)

**Measured on `8e521a1b`:**
- One public key is held as `K` and as `k-second`, a pair made by 0.67.0.
- `retire K` and `remove k-second`, in either order: the key is stopped and `doctor` is silent.
- Then `trust maintainer add --key-id k-second --public-key <the key>` exits 0. So does a `trust apply` of that add, signed by A.
- The key, retired as `K`, then seals as `k-second`, and `verify` exits 0.

**Cause:** `check_key_not_held_by_another_id` (`crates/prikk-store/src/trust/rules.rs`, about line 658) returns `Ok` first when the id being
added already holds this key. That return comes before it looks at the other ids that hold the key.

**What to do:**
1. **When another id holds the same public key *retired*, refuse the add, even for an id that holds the key itself.** Use the sentence and
   the `refusal-v1` id the retired case already has (`maintainer-key-bound-to-another-id`), naming the retired id.
   - **Leave as they are:** re-adding the holder when no other id holds the key retired, and the adopted-pair case (C8, 0.69.0).
2. **Every caller, not only `add`.** List each path that reaches the function or reaches the early return's question:
   - `trust maintainer add`;
   - `trust apply` of an add;
   - `rotate --to` an id that already holds the key;
   - `check_key_not_held` on formats 6 to 8;
   - anything else you find.

   For each, say whether C7 reaches it on formats 8, 9 and 10, and measure it.
3. **`remove`'s result line and its `--plan-only`:** when the removed id's key is held retired by another id, do not offer `trust maintainer
   add … restores it`. Say what is true: what it signed stops verifying, and it is not added back, because its key was retired as `<id>`. Do
   the same for any other sentence that offers that add (grep for the offer).
4. **Tests,** with ordinary commands where you can: C7 in both orders, by the verb and by a statement, plus each further caller from point 2
   that reaches it. Two controls:
   - **for the condition:** make the new check never refuse, and name the tests that fail;
   - **for the words:** check the removal sentence the same way.

   Add a smoke section whose checks fail on the `8e521a1b` build.
5. **Rerun on your build:** `hand-one-id.sh` (all sections) and `hand-two-ids.sh`. C7 must refuse at the `add` and at the `trust apply`; every
   other row must be as on `8e521a1b`, except the words you changed.

## F2: the CHANGELOG and the pages for F1

- The *Security* entry for two ids (*Re-adding the holder itself with its own key is still allowed*) gets its condition: *unless another id
  holds that key retired*.
- Check the *Output changes* and *Upgrading* bullets that state the rule, and any page that does (`trust-threat-model.md`, `commands.md`,
  `troubleshooting.md`, `json.md`; grep *one key id* and *adopted again*). Make them say the rule once, with no exception left.
- **Not a *Fixed* entry:** the rule is new in 0.68.0. 0.67.0 accepted C7's `add` too, and the existing line for it already covers this.

## F3: two sentences about `archive import` (087 §3.1, §3.2)

1. **§3.1, a kill inside the cut-back.** Measure it with `probe60.py --only B`, or one case by hand. The S2 entry's *the same import again …
   ends it* then gets its first step: after a kill inside the cut, `verify` exits 1, and the first retry exits 1 with an integrity error and
   finishes the cut; the next retry imports.
2. **§3.2, the retried import's cut-back** (0.69.0 for the fix; the limit is stated now). Measure it with `hand-resumed-cut.sh` on your
   build. One sentence in the S2 entry:
   - when a retried import refuses after an earlier run had published the branch, the cut removes that branch, and its files stay in the
     worktree;
   - the same import of the honest file again adopts it;
   - `doctor --cancel-import` from that state leaves the same.

   No promise of 0.69.0 in the CHANGELOG; the ROADMAP schedules.

## The commits and their checks

- Commit F1 to F3 as you see fit. **As the last commit, re-date** the CHANGELOG heading to the day this lands.
- On the last commit, with the tree untouched:
  - `prikk-release-policy`'s tests;
  - the 15 gates, with `exit $?`;
  - the quote sweep (no new hit);
  - a release build in an empty target directory, with its sha256 reported;
  - **the full smoke on that build** (the binary changed). The memory measurement is not rerun: the change is one trust condition and its
    words, with no allocation path. Say so in the report.
- Commit locally on `origin/main` (now `80c9e2ea`); never push.

**Not the team's:** pushing, CI, the rehearsal, any letter, the tag.

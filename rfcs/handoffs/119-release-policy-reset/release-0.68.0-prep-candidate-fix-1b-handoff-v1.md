# Release 0.68.0: the retired-key clause only where an id is in hand (candidate fix 1b)

**LIVE, 2026-12-15.** Within the owner's authorization of fix 1 (2026-12-15). About 45 minutes, most of it checks. Review:
`.git-exclude/reviewed/release-0.68.0-prep-candidate-fix-1-review-v1.md` (§2, Q3). Report: append `## Candidate fix 1b` to
`.git-exclude/review-request/release-0.68.0-prep-series-report.md`.

Fix 1 (`784951ba`) is accepted. **Your Q1 reading is confirmed** (an `add` of an adopted id stays *nothing to do*), and the rotation route is
accepted. One change: you asked about the clause *a key that was retired under another id is not added back* in advice that names no id.
**Remove it there.**

1. **Drop the clause from the three runtime places that name no id:**
   - `crates/prikk-store/src/way_out.rs` (about line 255, the `verify`/`doctor` way out);
   - `crates/prikk-store/src/history_gate/judge.rs` (about line 183, a write's refusal on a chain repository);
   - `crates/prikk-cli/src/commands.rs` (about line 468, `remove`'s help line).

   Each goes back to its `4f59aff1` text. Where the state is real, the `add` that the advice leads to refuses and names the retired id.
2. **Keep the clause where it is:**
   - `remove`'s result line and `--plan-only` line;
   - the bound-id refusal;
   - the pages (`security-setup.md`, `troubleshooting.md`, `integrity-recovery.md`);
   - `backup-restore.md` (`8c0a1cad`).
3. **Tests:** the two assertions in `s1g_a_retired_key_is_not_adopted_again.rs` (about lines 414 and 425) now assert the clause is *absent*
   from those outputs. Grep the smoke's section 151 and every other test for the clause.
4. **CHANGELOG:** in the *Output changes* bullet, remove the sentence *The ways out for an untrusted signer … add …*. Check that no other entry
   repeats it.
5. **Rewrite nothing:** add the change as one commit on top of `784951ba`. The heading already says 2026-12-15. If this lands on a later
   day, re-date it in a last commit.

This handoff is **untracked** on purpose. Committing it now would sit on top of your four unpushed commits. Leave it out of your commits; I
commit it when I push.

## Checks on the last commit, tree untouched

- `prikk-release-policy`'s tests.
- The 15 gates, with `exit $?`.
- The quote sweep: the same hits as `784951ba` (fewer by the clause is fine).
- A release build in an empty target directory, with its sha256.
- The full smoke on it.
- `hand-one-id.sh`: as on `784951ba`, except the words of point 1.

Commit locally on `4f59aff1`'s line (your four commits stay); never push.

**Not the team's:** pushing, CI, the rehearsal, any letter, the tag.

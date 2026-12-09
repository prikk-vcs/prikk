# Release 0.66.0: candidate fix 2: `tag create` must not wait for the active lock (D1)

**LIVE, 2026-12-09. The tag is blocked on this.**

**Ruling and evidence:** the addendum of `.git-exclude/reviewed/release-0.66.0-prep-candidate-fix-1-review-v1.md` (probe51 `--held`
on `0575f778`: `tag create` beside a running writer waits up to the lock bound, prints *"… giving up after N s"*, and then exits 0).

**Report:** append `## Candidate fix 2` to `.git-exclude/review-request/release-0.66.0-prep-series-report.md`. About 60–90 minutes.

**On `origin/main` (`0575f778`). One commit per change, local, never pushed.**

1. **The fix:** `Judged::published_unlocked` (`crates/prikk-store/src/history_gate.rs`) takes the active lock **only if it is free:
   one try, no wait, no announcement**.
   - Add a no-wait acquire, named for what it does, that goes through the same lock-file creation and lock-order registration as
     `ActiveLock::acquire`. Do not set `PRIKK_LOCK_WAIT_SECONDS`.
   - The import-journal check stays: a journal present means no keep.
   - Read every other caller of the wait path, and say whether any other **best-effort** step waits. Fix none, only name them.
2. **A test that can fail.** A second process holds the active lock while it appears to be running.
   - Run `tag create`, and also `sync adopt-tag` if a fixture is at hand: it must end in under 1 s, exit 0, with nothing on stderr,
     and the tag must exist.
   - Revert the fix and show it failing (at least the bound, and the *waiting for* line).
   - Add the same case as a smoke section in `smoke-0.66.0.sh`.
3. **The locking page** (`docs/src/reference/concurrency-locking.md`, around lines 150–154). Keep *"takes none of this"* for waiting
   and refusing, and add one sentence: after publishing, `tag create` and `sync adopt-tag` take the active lock only if it is free,
   without waiting, to keep their history judgement.
   - **Measure** how long they hold it on the release build, at 10 objects and at 10,000 blocks (my fixtures under
     `~/.pgtmp/s2/fx/`, copy them, never write them).
   - Say what a writer beside it sees in that moment: a short wait by default; a refusal with `PRIKK_LOCK_WAIT_SECONDS=0`.
4. **No CHANGELOG entry** (never released). Grep the 0.66.0 section for anything the fix makes untrue.
5. **On the final commit, with the tree untouched:**
   - `prikk-release-policy`'s tests and the 15 gates, with `exit $?`;
   - `cargo build --release --locked -p prikk` and its sha256;
   - **the whole smoke** on that binary.

   The memory results carry over: say why in one line.

**Stop and report** if the fix needs more than `published_unlocked` and a new acquire, or if any other best-effort step turns out to
wait.

**Not the team's:** pushing, probe51 (I rerun `--held` and the `tag create` rows), the rehearsal, the letter, the tag.

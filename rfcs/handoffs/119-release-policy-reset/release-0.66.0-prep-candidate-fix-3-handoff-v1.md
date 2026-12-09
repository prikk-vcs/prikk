# Release 0.66.0: candidate fix 3: the history cache key and the policy judged with come from one derivation (F1), the doctor row (D2), the date

**LIVE, 2026-12-10. The tag is blocked on F1.**

**Ruling and evidence:** `.git-exclude/reviewed/external-082-reply-reading-v1.md`. The external architect's reply 082 §2, reproduced by
the architect on `8afb08f1`.

**Report:** append `## Candidate fix 3` to `.git-exclude/review-request/release-0.66.0-prep-series-report.md`. About 90 to 120 minutes.

**On `origin/main`.** One commit per change, local, never pushed. My ROADMAP commit `9dbfa17e` sits on top of `8afb08f1`, local and
unpushed; build on it. It is records only.

## F1: one derivation for the key and the policy

**The defect:**
- `judge_all` (`crates/prikk-store/src/history_gate.rs:124`) takes the cache key from one `derive_trust_set`.
- The verifier loads the policy it judges with later, through `load_maintainer_trust_policy`, which is a second derivation.
- `tag create` and `sync adopt-tag` hold no active lock, so a trust change can land between the two. On format 8 the key of a set
  comes back after "add K, remove K", and the cache then grants. Reproduced: `.git-exclude/logs/release-0.66.0-prep/arch-082-hand-cache8.txt`.

**The fix:**
1. `judge_all` derives the trust set **once**. The cache key (`trust_tip`) and the policy are both taken from that one
   `DerivedTrust`. Build the policy the way `load_maintainer_trust_policy` does (`retired::policy_of`, its errors included), so a
   policy that cannot be built fails as it does today.
2. The verifier the history gate uses is **given** that policy and loads no other. Read every place the history gate's verifier
   loads a policy (`counts`, `verify_with`, and any other), and make each use the given one.
   - `verify`'s own verifier is not in scope: it keeps nothing.
3. **Read every other reader of the cache key** (`Judged`, `cache::Kept`, `published*`). Say whether any derives the key again. The
   keep uses the key it was given, which is right once (1) holds.

**A test that can fail:**
- A trust change lands between the start of a judgement and its keep (a test-only seam, or any deterministic way you find).
- Then on format 8, "add K, judge, remove K" must leave a later judgement refusing.
- **Revert the fix and show it red.**
- Also the property itself: what is kept under a key was judged under the policy of that same key.

**Stop and report** if the policy cannot be built from one `DerivedTrust` without changing `trust.rs`'s public behaviour, or if the
verifier's lazy load is shared with `verify` in a way the change would alter.

## D2: the doctor row says what is true

`docs/src/reference/integrity-recovery.md:226` (`PRIKK-DOCTOR-TRUSTED-HISTORY-CACHE-DAMAGED`) says *"rebuilt on the next write … there
is nothing to do"*. That is untrue: a record damaged inside keeps the note through later writes and `--rebuild-caches`.
- **Write what is true:**
  - it stops nothing and grants nothing, and `verify` does not read it;
  - the note stays until the file is removed;
  - removing `.prikk/cache/trusted-history.v1` is safe: the next write judges the history once and keeps it again.
- **Measure it** on the release build: flip a byte inside a record, write, `doctor` notes it; remove the file, write, `doctor` is
  silent.
- **Grep** `json.md`, the CHANGELOG's 0.66.0 section and the troubleshooting pages for the same claim.
- Changing the behaviour is 0.67.0's.

## The date

The CHANGELOG heading becomes `## 0.66.0 — 2026-12-10`, the last commit of the round. The architect re-dates again only if the tag falls
later.

## On the final commit, with the tree untouched

- `prikk-release-policy`'s tests and the 15 gates, with `exit $?`;
- the release build and its sha256;
- **the whole smoke.** Add a section for F1 if a shell can drive it deterministically; if not, say why, and name the Rust test.

**The memory results carry over:** say why in one line.

**Not the team's:** pushing, probe51, the external architect's probe55 and `hand-cache8.sh` (the architect runs them), the rehearsal,
any letter, the tag.

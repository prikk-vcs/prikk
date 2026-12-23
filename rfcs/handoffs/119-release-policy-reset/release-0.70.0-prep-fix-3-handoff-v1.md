# Release 0.70.0 preparation: an advance whose content does not replay (handoff)

**LIVE, 2026-12-23.** Found by the architect writing the candidate's review letter. **It holds the tag.** No tag, nothing published, no push. Report: `.git-exclude/review-request/release-0.70.0-prep-fix-3-report.md`. About 90 minutes.

## 1. What is wrong

RFC 154 §4 condition 3 and §9: *a block that fails replay is refused, with nothing published and no worktree written*. The design report (§ controls) gave that control to `judge_delivered`, which judges **signatures** and replays nothing. **I accepted the mapping; the miss is mine as well.**

Run on `800cfddd` (`.git-exclude/review-request/bad-root-kit/arch-bad-root.sh`; the sender is a copy whose `seal` signs a wrong state root, one line in `block_state.rs`, built in my worktree). The signer is adopted by the receiver:

| `bundle import --adopt`, an advance | result |
|---|---|
| preview | *would land … advanced by 1 state*, *conflict: none, applies cleanly* |
| import, current branch | **exit 0**, *advanced by 1 state*, `b.txt` written, one line: *the imported history did not replay cleanly at block …; run `prikk verify`* |
| `verify` afterwards | **1**, *state root does not match authoritative replay* |
| import, another branch current | the same, `b.txt` not written |

The branch was sound and is not any more. A forge with no key has no command that takes it back. It needs a faulty or hostile maintainer whose key is adopted, which is the person this rule was written for.

## 2. Ruling

**An advance is refused before the first write when a block it brings does not replay to the root it signs.** Exit 1, nothing stored, nothing published, no file written, whatever branch is current.

- **The walk exists:** `confirmed_history::record_adopted_history` runs `confirm_lineage` after the publication. Run it **before the first write**, over the delivery and the repository together, as `judge_delivered` reads them, and keep its result for the record, so the lineage is still walked **once**.
- **A `refusal-v1` id of its own:** `delivered-history-does-not-replay` (the set is open). One sentence: which block, that its content is not what its signer signed, that nothing was written, and that the sender runs `prikk verify` there. No way round it is named.
- **`bundle preview --adopt`** says *would refuse* with that id, and does not say *applies cleanly* beside it.
- **Both ways to publish:** the sender's records, and the receiver's own key.

**What stays as it is, on purpose:**
- **A first adoption, and `archive import --adopt`:** they say the line and go on (0.58.0). They are how a backup comes back, and a refusal there could keep somebody from their only copy.
- **An advance over a branch whose own history already fails to replay:** as today. This refusal is about what the delivery brings; it must not close a way that is open now.
- **The rerun of a stopped first adoption** meets this rule only for the states it still brings. The branch then stays at its last sound state.
- **A plain import.** It moves no branch.

**Stop and report** if the walk cannot run over the unstored delivery without a second walk, or if the measured cost in §3 grows.

## 3. Tests and measurement

- The tip bad; a middle block bad with sound ones after it; current branch and not; each way to publish. Each: exit 1, the id, the store byte for byte as it was, the worktree untouched, `verify` 0.
- The controls that must still pass: a first adoption of the same delivery says the line, exit 0; an advance over a branch that already fails.
- **Move the walk back after the publication: the first group fails.**
- The kill sweeps of the last two rounds, green.
- **Cost, before and after, once each at 1,000 states** (an advance by one, and by 100): time and peak memory. The walk is the same walk, so no change is expected.

## 4. Words, and the candidate

- CHANGELOG: inside the *Changed* entry of the advance, one sentence. It is not a *Fixed* entry: 0.69.0 did not advance branches.
- `shared-branch.md` (its table of refusals), `commands.md`, `json.md` (the id).
- RFC 154: no edit. Add the row to its controls list in the design record only if you keep one.
- Smoke: one section, with a delivery made once and kept as a fixture (`smoke-0.70.0-fixtures/`, its sha256 in `SHA256SUMS`).
- 15 gates, the release build's sha256, the whole smoke, the book check.

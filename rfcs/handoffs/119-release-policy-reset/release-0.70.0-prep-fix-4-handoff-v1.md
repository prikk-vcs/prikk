# Release 0.70.0 preparation: an advance brings only what `verify` accepts (handoff)

**LIVE, 2026-12-23. It holds the tag.** No tag, nothing published, no push. Report: `.git-exclude/review-request/release-0.70.0-prep-fix-4-report.md`. Two parts of 60 to 90 minutes; stop between them if you need to.

## 1. What is wrong

RFC 154 §4 condition 3: *every block it reaches passes the checks `verify` applies, and replay derives the state it names*. Round 3 did the second half, for the mainline. My handoff asked for no more; it should have.

On `b2ecbd54`, the signer adopted by the receiver, each of these is adopted with exit 0, the preview says *applies cleanly*, and `verify` is 1 afterwards:

1. a block with a wrong root on the side a merge took in (`arch-bad-side.txt`);
2. a patch whose author signature does not verify;
3. a checkpoint that does not describe its block;
4. a merge naming a baseline that is not a common ancestor (2 to 4: `arch-bad-other.txt`).

Kit: `.git-exclude/review-request/bad-root-kit/`. The senders are `~/.pgtmp/s66-1/prikk-b2ecbd54-hostile` and `-hostile2` (the variables are in the scripts). For your tests, widen the `test-support` hook.

## 2. Ruling

**An advance is refused before the first write when `verify` would report a failure in something it brings.** The class is closed, not these four.

- **What it brings:** every block reachable from the new tip **through all parents** and not reachable from the branch's own tip, with their patches and checkpoints, and the RefStates and RefUpdates it publishes. **Reachability decides, not whether an object is already stored:** a plain import may have stored it before.
- **With `verify`'s own functions, not copies.** Where one is private to `verify`, share it. Author signatures are judged with the recorded keys and the delivery's together, as the exchange's accept path does.
- **One walk.** A block that the mainline and a side share is replayed once. `verify_blocks_topological` already has that shape; how you use it is yours. The verified-blocks record speaks of roots only, so it may save the replay and never the other checks.
- **A failure in the branch's own history** does not refuse, as in round 3; nor does a new block that cannot be judged only because of one.
- **One id, renamed: `delivered-history-fails-verify`.** `delivered-history-does-not-replay` was never released, and it would be wrong for a signature. The sentence names the object, gives `verify`'s own reason, says nothing was written, and that the sender runs `prikk verify` there.
- **`bundle preview --adopt`** says the same, as now.

**Unchanged:** first adoption, `archive import --adopt`, a plain import. **What `verify` only warns of does not refuse** (an author key not recorded, for example).

**Stop and report** if a check cannot run over the unstored delivery, or if §4's cost grows by more than a tenth.

## 3. Part 1: the table, then the code

**First the table, in the report:** every check that `verify` makes on a Block, Patch, Blob, RefState and RefUpdate and that can end in exit 1; which code makes it for an advance (the decoder, an existing import refusal, `judge_delivered`, or the new one); and the test that breaks exactly it. *Impossible to deliver* is an answer when it says what refuses it. **A row without a test or that reason is not done.** Do not take a function's name for what it does; that is how this was missed.

## 4. Part 2: tests, cost, words, candidate

- Each of the four, and each further row of the table: exit 1, the id, the store byte for byte as it was, the worktree untouched, `verify` 0, the preview. One of them also with the receiver's own key, one with another branch current, one after a plain import of the same file.
- Controls: a sound delivery **with a merge in it** advances; a first adoption of a bad one says its line; an advance over a branch that already fails; an author key nobody recorded.
- **Perturb each check on its own: its test fails.** For the first, follow the mainline only.
- **Property:** for every delivery in these tests, an advance that exits 0 leaves `verify` at 0 where it was 0.
- The kill sweeps. The cost again at 1,000 states (by 1, by 100), and once with 100 merged side branches: before and after.
- CHANGELOG (the sentence of round 3, widened; the id), `shared-branch.md`, `commands.md`, `json.md`. Smoke 174: the new id, and one line each for the four. Leave the CHANGELOG date; it is set when the tag is.
- 15 gates, the release build's sha256, the whole smoke, the book check.

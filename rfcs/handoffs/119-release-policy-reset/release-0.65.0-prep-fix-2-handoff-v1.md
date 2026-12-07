# Release 0.65.0 preparation, fix round 2: F1 withdrawn, F3 names the block, then the release commit

**LIVE, 2026-12-07.** Review of the stopped round: `.git-exclude/reviewed/release-0.65.0-prep-fix-review-v1.md`.
- **F2 is accepted** (`461cbeca`, now `9b65787e` after the rebase).
- **F1 (`42bd7ab2`) is withdrawn** and already dropped.
- **F3 is re-ruled:** the refusal computes the block.

## How the round runs

- **G1, then G2, then the release commit.** One sitting, about 75 minutes.
- **One report:** `.git-exclude/review-request/release-0.65.0-prep-fix-2-report.md`.
- **Stop when:** a ruling does not fit the code, or at 2 hours.
- R1 scope. Commit locally, never push. Name binaries by path.

## G1: `GatedOperation` stays exhaustive (10 min)

- **F1 is already dropped:** I rebased it out locally (`git rebase --onto 330905cc 42bd7ab2 main`). F2 is now `9b65787e`, pushed with this
  handoff. `GatedOperation` has no `#[non_exhaustive]` on `origin/main`.
- **One commit:** *Upgrading*'s library bullet says that `GatedOperation` gains `BranchReopen` and **stays exhaustive, by the rule
  stated in 0.57.0** (*a new variant is a compile error where it must be handled*), so an exhaustive `match` on it needs the new arm.

## G2: F3, the refusal names the block (50 min)

**Start from `f3-draft.patch`**: the two cases, the docs, the existing test's two-case assertions, and the route test. Then change what
it points to.

1. **`ensure_history_trusted`** (`verify/history_trust.rs`): the finding gains the newest block on the branch's mainline whose whole
   history this repository trusts.
   - Walk from the tip block, following its one parent, or `mainline_parent_id` at a merge.
   - Stop at the first block whose ancestors, itself included, hold no block the walk judged untrusted.
   - `None` if the walk reaches the root without one.
   - Use the per-block verdicts the walk already makes. No new read.
   - `HistoryTrustFinding` is `#[non_exhaustive]`, so the new field is not a break.
2. **The refusal's ways out** (your words; the content is ruled):
   - **removed by mistake, or its holder left:** add it back (`prikk trust maintainer add`) and `prikk trust maintainer retire` it, which
     keeps what it signed and refuses what it signs next; then `prikk branch reopen heads/x` again;
   - **compromised:** leave `heads/x` closed and start a new branch from `<block>`, *the newest block of heads/x whose whole history this
     repository trusts*: `prikk branch create heads/<new> --from <block>`;
   - **when there is no such block:** say that no block of `heads/x` is free of that work, and leave it closed. Name no command.
3. **Docs:** `troubleshooting.md`, `commands.md` and the CHANGELOG's *Added* entry describe the printed block. No `log --ref` pointer
   anywhere.
4. **Tests:**
   - **the middle-signer fixture:** the printed block is exactly the block before the removed key's. Walk the route with the id parsed
     from the refusal: `branch create --from`, `branch switch`, `commit` and `seal` all exit 0, and `heads/x` is untouched;
   - **a merge fixture:** the untrusted block is on a merged side branch, and the printed block is the mainline block before the merge;
   - **a root-untrusted fixture:** the refusal has no block, and names no command;
   - **red controls:** (i) make the walk return the tip always; the middle-signer test goes red. (ii) Restore the old single way out;
     the two-case assertions go red. Report both.
5. **Smoke section 117:** the new words, and the route walked with the printed block.

## The release commit again

- **Commit:** `Cargo.toml`, `Cargo.lock` and `CHANGELOG.md` (the heading, dated the day this round lands), with the same message as
  `3933531b`.
- **On that commit:**
  - `prikk-release-policy`'s tests;
  - `cargo test --workspace`;
  - the 15 gates, with `exit $?`;
  - the release build and its sha256;
  - the whole smoke on that binary.

## The report

- **At its head:** the commits, the gates' last lines, the suite sum, the sha256 and the smoke count.
- **Then:**
  - the refusal as printed on the release binary in all three cases (a block, a merge, none);
  - the route's commands and exits;
  - both red controls.

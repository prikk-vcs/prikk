# Release 0.64.0 preparation, the fix round: the two costs in `### Upgrading`, then the release commit again

**LIVE, 2026-12-05.** The prep series is accepted: `.git-exclude/reviewed/release-0.64.0-prep-review-v1.md`.

**Where things stand:**
- **P1's and P3's CHANGELOG and docs commits are pushed** (`672c49da`, `9689076e`, `7dfc69fd`), with my records commit on top.
- **`86028575` was not pushed.** I moved local `main` back to `origin/main`, so the release commit is made again, after F1.

**Ruled in the review (nothing to do for these):**
- **`### Security` keeps both bullets** (W1's widened `0600`, and G0's commit beside a patch checkout).
- **The theme words** are accepted.
- **The date** stays as you wrote it; I re-date in a last commit if the tag falls later.

## How the round runs

- **F1 (one commit), then the release commit (the three files, as `86028575`).** One sitting, about 30 minutes.
- **One report:** `.git-exclude/review-request/release-0.64.0-prep-fix-report.md`.
- **Stop when:** a number below does not hold where you check it, or at 1 hour.
- R1 scope (`CPUQuota=400%`, `nice -n 19`, `CARGO_BUILD_JOBS=4`). Commit locally, never push. Name binaries by path.

## F1: `### Upgrading` says the two costs 0.64.0 adds (15 min)

Two bullets after the `branch switch` cost bullet. Your house wording is fine; **keep the numbers and where they come from.**

1. **G1's cost (my 2e ruling C, `.git-exclude/reviewed/0.64.0-series-2e-review-v1.md` §G2, from your 2e rows):**
   - A writing checkout of another branch now also reads the tree of the branch it leaves, to refuse where it would leave that branch's
     files behind (see *Output changes*).
   - **At most about 0.2 s more at 1,206 files, 0.1 s at 288.** That is where the branch left is 63 blocks past its nearest checkpoint, the
     farthest it can be. On a checkpoint it costs nothing more.
   - Check the bound sentence against `checkout.rs`'s checkpoint interval before you write it.
2. **`commit`'s memory (your P2 measurement and bisect):**
   - **About 260 bytes more per tracked file** (about +16 MiB at 64,000 files, +12.5%, against 0.63.0's tree).
   - Its cache now records each file's change time and identity, so an edit that keeps size and modification time is no longer left out
     (see *Fixed*).
   - **It grows with the file count as before:** the ratio of 64,000 to 32,000 files is unmoved.

No other entry changes.

## The release commit again

- **Commit:** `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md` (the heading), the same message as `86028575`.
- **On that commit:**
  - `prikk-release-policy`'s tests;
  - the 15 gates, with `exit $?`;
  - the release build (`cargo build --release --locked -p prikk`) and its sha256.
- **Smoke:** if the sha256 equals `86028575`'s (`b2dd2564…`), say so and do not run it again. Otherwise run it again on the new binary.

## The report

**At its head:**
- the commits;
- the gates' last lines;
- the suite sum;
- the sha256, against `b2dd2564…`.

**Then:** F1's two bullets as written, and where each number was checked.

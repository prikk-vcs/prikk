# Release 0.65.0 preparation, the fix round: three items, then the release commit again

**LIVE, 2026-12-07.** The prep series is accepted: `.git-exclude/reviewed/release-0.65.0-prep-review-v1.md`.

**Where things stand:**
- **P1's three commits are pushed** (`1c4554ae`, `4c781e52`, `2ef08e52`).
- **`3933531b` was not pushed.** I moved local `main` back to `origin/main`, so the release commit is made again, after F1 to F3.

## How the round runs

- **F1, F2, F3 (one commit each), then the release commit** (the three files, as `3933531b`). One sitting, about 45 minutes.
- **One report:** `.git-exclude/review-request/release-0.65.0-prep-fix-report.md`.
- **Stop when:** a ruling below does not fit the code, or at 90 minutes.
- R1 scope (`CPUQuota=400%`, `nice -n 19`, `CARGO_BUILD_JOBS=4`). Commit locally, never push. Name binaries by path.

## F1: `GatedOperation` is `#[non_exhaustive]` (10 min)

- Add the attribute (`crates/prikk-store/src/trust.rs`).
- Nothing outside `prikk-store` matches on it today. If the compiler finds a match, add a wildcard arm and say where.
- *Upgrading*'s library bullet says that the enum gains `BranchReopen` **and is now `#[non_exhaustive]`**: a `match` on it outside the
  crate needs a wildcard arm, and later gated operations will not break it.

## F2: the CHANGELOG quotes the closed-branch line as printed (5 min)

Under *Output changes*, the closed-branch entry's *After* quotes the whole line: *error: precondition not met: heads/<name> is closed;
`prikk branch reopen heads/<name>` opens it again*. This is the form the symlink entry beside it uses.

## F3: reopen's refusal never advises re-trusting a compromised key (30 min)

**Today** (`crates/prikk-cli/src/branch.rs`, `run_reopen`): *Ways out: add the key back (`prikk trust maintainer add`); or, with it back,
`prikk trust maintainer retire` it instead of removing it, which keeps what it signed; or leave heads/x closed*. For a key that was
compromised, adding it back and retiring it re-trusts everything it signed, possibly including the attacker's work.

**The ways out name the two cases apart** (your words; the content is ruled):
- **if the key was removed by mistake, or its holder simply left:** add it back (`prikk trust maintainer add`) and `prikk trust
  maintainer retire` it, which keeps what it signed and refuses what it signs next; then `prikk branch reopen heads/x` again;
- **if the key was compromised:** leave `heads/x` closed, and start a new branch from a block before its work (`prikk branch create
  heads/<new> --from <block>`; `prikk log --ref heads/x` shows the blocks).

**Also:**
- **`troubleshooting.md`:** the reopen entry gives the same two cases. Its *"After either, run `prikk branch reopen` again"* goes, since
  it includes "leave it closed".
- **`commands.md`:** check every place that quotes the ways out.
- **Tests:** the existing middle-signer test asserts both cases' words. A new test walks the compromise route to the end: `branch create
  heads/<new> --from` the block before the removed key's block, `branch switch` to it, `commit` and `seal` there exit 0, and the closed
  branch is untouched.
- **Smoke section 117** asserts the new words and walks the same compromise route.

## The release commit again

- **Commit:** `Cargo.toml`, `Cargo.lock` and `CHANGELOG.md` (the heading, dated the day this round lands), with the same message as
  `3933531b`.
- **On that commit:**
  - `prikk-release-policy`'s tests;
  - `cargo test --workspace`;
  - the 15 gates, with `exit $?`;
  - the release build (`cargo build --release --locked -p prikk`) and its sha256;
  - the whole smoke on that binary (the sha256 changes, since F3 changes a message).

## The report

- **At its head:** the commits, the gates' last lines, the suite sum, the sha256 and the smoke count.
- **Then:**
  - F3's refusal as printed on the release binary, in both cases;
  - the compromise route's commands and exits;
  - the red control: restore the old ways out, and the new test goes red.

# Release 0.60.0 preparation, as one series — the dev team's part

**LIVE: owner-authorized 2026-11-30** (asked: *"May I hand the dev team one series: the four J-3/J-4 follow-ups …, then the 0.60.0 readiness
sweep and the release commit? Tagging and crates.io would still each need your own word."*; answered: *"Authorize the prep"*).

**The architect's reading:**
- **This authorizes P0 to P3, ending in a candidate commit prepared locally.**
- **It does not authorize the tag, crates.io or the letters.** Each still needs the owner's word at the cut.
- **The external review at the cut** covers what the scope ruled: S's equality, T's order, LW, the seam's one document per run, the exit
  rule, D's classification and `log --after`'s ancestry check. The architect drafts it against the candidate, and the owner sends it.

**0.60.0's ruled scope is complete:**
- step 0 (LW, T, S, RB): `rfcs/handoffs/147-refusal-visibility/0.60.0-step-0-handoff-v1.md`;
- J-1 to J-4, and RFC 172 §2, D and E: `rfcs/handoffs/173-the-json-tier/`.

Follow `release-prep-handoff-template.md`. This file fills in its blanks.

| | |
|---|---|
| version | **0.60.0**: a minor (v0 policy: runtime changes). **P1 says whether the public API also breaks, by crate.** Known breaks: `PrikkError::LockConflict` is a struct variant; `PathReadError.size` and `RefHistory.truncated` are public fields. Additions to check: `Refusal`, `RefusalKind`, `PrikkError::lock_conflict`, the `PrikkError::Io` kind doc; `WayOut::kind_id`/`repair`, `WayOutRepair`, `RepairAction`, `is_machine_repair`; `RepositoryVerification`'s new fields and `ReceivedUnadopted`; `LocalRefName`, `block_is_in_ref_history`; `MergePlanRow`, `MERGE_PLAN_ROWS`, `merge_outcome_id`, `merge_operation_kind_id`; the `doctor` advice types |
| theme | **"what a consumer may rely on"** (the scope's; P1 may propose better words) |
| CHANGELOG date | **the day of the tag** (the owner's rule). Put the day P3 lands; the architect re-dates in the last commit if the tag falls later |
| last tag | `0.59.0` on `fd4a8f88`. Published assets at `~/.pgtmp/rel-0.59.0/` |
| memory ratio | against **0.59.0's release-gate profile, 1.944** (`release-0.59.0-prep-P2-review-v1`), measured the same day, alternated |
| smoke base | `.git-exclude/review-request/smoke-0.59.0.sh`; 0.60.0 needs `smoke-0.60.0.sh` (P2) |
| gates | **15** |
| letter points | `.git-exclude/scratch/0.60.0-release-letter-points.md` (the architect's tracked list) |

## How the series runs (owner, 2026-11-29: fewer, larger hand-overs)

- **Parts, in this order:** P0, P1, P2, P3.
- **One commit per change** (P0's four items may be one commit; a fix P1 or P2 finds is its own commit). **One report** at
  `.git-exclude/review-request/release-0.60.0-prep-series-report.md`, with a section per part.
- **If a sitting ends mid-series, continue in the next; write no interim report.**
- **Stop the series and report what is done** when:
  - **template §0:** any CI job on `origin/main` is red (name the run, the job and the commit);
  - **the memory ratio moves** outside the same-day pair's spread;
  - **a `### Security` candidate** is found (the architect rules);
  - **a figure the CHANGELOG states does not re-measure** within its stated range;
  - a ruling cannot hold;
  - or 6 hours.
  Anything else becomes a note in the report, and P3 goes on.
- **The architect reviews the series in one sitting.** A CHANGELOG finding becomes a follow-up commit on the candidate, not a re-run.

**The working rule (as 0.59.0's prep, with the heat rule):**
- every run in an R1 scope, with `-p CPUQuota=400%`, `nice -n 19` and `CARGO_BUILD_JOBS=4`;
- **the memory profile owns the machine while it runs** (template item 6): no build or gate beside it;
- `date` at the start and the end;
- keep every output the report cites, in `.git-exclude/logs/release-0.60.0-prep/`;
- build before running anything that reports on a commit;
- alternate every timing, and state the filesystem and whether the machine was idle;
- `df` the scratch filesystem before the gates;
- no `rm -rf` on a variable;
- kill a process only by its pid;
- **commit locally, never push.**

## P0: the J-3/J-4 series review's four follow-ups (30 min)

As written in `.git-exclude/reviewed/0.60.0-J-3-J-4-series-review-v1.md`, "Follow-ups":
1. **`sync pending`'s text is the shipped shape again,** with a pinning test and its control. This is RFC 172 §9, Amendment 2.
2. **The CHANGELOG's id sentence gains the `bundle import` exception,** and the page's schema count.
3. **`unlock`'s colon spellings** are listed under "Shipped spellings".
4. **Review the architect's test commit** (the J-2c block count, `crates/prikk-cli/tests/extract_and_read/j2c_log_paths.rs`). Say
   whether it is right.

## P1: the sweep and the wording (90 min)

0. **CI on `origin/main`, every job by name.** The last run, and the last code commit's.
1. **`--help` against 0.59.0's binary:** every changed line, named per command. The new `--format json` on `sync accept`, `doctor`,
   `unlock`, `merge-plan` and `bundle verify`; `log --paths`/`--after`; `key generate --role`.
2. **CHANGELOG `## Unreleased` in RFC 161's shape** (Security, Upgrading, Output changes, then Fixed, Changed, Added). Every user-visible
   commit since `fd4a8f88` has an entry.
   - **`### Output changes` lists every exit code, stderr line, refusal id, JSON field and schema change since 0.59.0.** That includes:
     - the two exit-code moves to 2;
     - `verify`'s exit 0 over received-unadopted history;
     - `ref complete --plan-only`'s exit 0;
     - the build-info `ref:` line.
   - **Cross-check it against the letter points.** Name anything in one and not the other.
3. **Docs currency** for every changed message (template item 3), and **`json.md`**:
   - **every JSON key new since `0.59.0` has `since` `0.60.0`** (the J-1d2 review's release check). List the keys from the emitters'
     quoted literals, as that review did;
   - the "Not yet in JSON" paragraph is true.
4. **Root-export diff from `0.59.0`, struct-shape changes, and `#[non_exhaustive]` on new report types.** Say whether the public API breaks,
   by crate, and check `### Upgrading` against the version row.
5. **`cargo package --list -p prikk`:** no test fixture ships.
6. **`### Security`:** propose anything reachable by untrusted input since 0.59.0 (a received bundle, an exchange artifact, a peer's
   objects). D changes how a peer's history is classified; say whether that belongs there. **The architect rules.**
7. **Absence claims** (template item 8).
8. **Promises in letters:** grep `.git-exclude/upstream/*/send/` for every command whose text or JSON this release changes, and name any
   promise a change touches (the J-3/J-4 review's lesson).

## P2: measure and smoke (120 min)

1. **The release-gate memory profile against 1.944.** Start it first, and run nothing else meanwhile.
2. **Re-confirm, on the candidate's release build, every figure the CHANGELOG states,** by the method that produced it:
   - `show`'s costs (S);
   - the lock-wait times (LW);
   - `log --paths`, `log --after` and `recognized_by` (J-2c, J-2d);
   - and any other number in `## Unreleased`.
3. **`smoke-0.60.0.sh`,** from 0.59.0's script, with a section for each feature of this release, at least:
   - one `refusal-v1` per command family, and a usage error with an empty stdout (exit 2);
   - each new JSON form;
   - `verify` over received-unadopted history (exit 0) and over the same block on a local branch (exit 1);
   - `log --paths`, `--after` and its two refusals;
   - `show`'s `author` and `recognized_by`;
   - `setup`'s reuse sentence;
   - `ref complete --plan-only` with no seed (exit 0);
   - two concurrent `init`s (the loser's sentence, then a rerun that finishes).
   Run it on the release build of the candidate. Run the sections that must also pass on 0.59.0 on 0.59.0 (`passes-on-0.59.0.md`).

## P3: the candidate (60 min)

1. **The CHANGELOG** in RFC 161's shape, with the P1/P2 corrections.
2. **The version bump to 0.60.0 and `Cargo.lock`** (template §2: `Cargo.toml` workspace version and the internal pins, `Cargo.lock`,
   `CHANGELOG.md` heading `## 0.60.0 — <date>`).
3. **On that commit:**
   - `cargo test --workspace`;
   - the 15 gates;
   - `test-msrv` on 1.85.0;
   - the smoke on the release binary built with **`cargo build --release --locked -p prikk`** (never a `cargo test` binary), with that
     binary's sha256.
   **The commit is prepared locally, not pushed.**

## Not the team's

- pushing;
- **the release-build rehearsal on the exact commit** (template §3, the architect's, before the tag);
- the external-review letter;
- the tag;
- verifying the shipped artifact;
- crates.io;
- **the consumer release letters** (the owner sends them after the release; each claim is measured on the release binary first).

**P0 to P3 delivered 2026-11-30** (report `.git-exclude/review-request/release-0.60.0-prep-series-report.md`; review
`.git-exclude/reviewed/release-0.60.0-prep-series-review-v1.md`). **The eight commits `f97e7ba2` … `93a1d68c` are accepted and pushed.**
The candidate `5a7f5d08` is remade after P4; it is kept on the local branch `release-0.60.0-candidate-1`, and `main` is back at `93a1d68c`.

## P4: the advisory and one signature, then the candidate again (30 min, stop at 60; report `release-0.60.0-prep-P4-report.md`)

As the review's "P4" says:
1. **`curve25519-dalek` 5.0.0 → 5.1.0** (`RUSTSEC-2026-0620`) as its own commit, with the `### Security` bullet and the upstream's change
   summary.
2. **`DoctorIssue::error`/`warning`/`info` take `impl Into<String>` again** (0.59.0's signature); the typed advice goes through a
   `pub(crate)` constructor. Its own commit.
3. **The release commit again** (three files), then the 15 gates with `audit` green, and the smoke on a fresh release build with its
   sha256.

**Commit locally, never push.**

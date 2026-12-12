# Release 0.67.0 preparation, as one series: the dev team's part

**LIVE: owner-authorized 2026-12-12.** The owner said *"Yes. Authorized."* to the architect's question: *shall I start the 0.67.0 release
preparation with the dev team (preparation only, no tag or publishing)?*

**The architect's reading:** this authorizes P0 to P3, ending in a candidate commit prepared locally. The tag, crates.io and the letters
each need the owner's word again.

**0.67.0's scope, built and accepted.** The theme: *"a sound repository is never called damaged, and the documentation says what the
binary does, once"*. Reviews are `.git-exclude/reviewed/0.67.0-series-{1,2,3}-review-v1.md`.

| part | what |
|---|---|
| Series 1 and its fixes | N1, a chain defect is what two reads agree on; N2, `remove`/`retire` linear in refs; C1, `doctor --rebuild-caches` removes a damaged history cache; T1, `tag create --target heads/<name>` judges the branch's states; F8 and W, ways out that work; A1/A2, a command that does not write reads a closed current branch; M2, a second merge is no longer refused |
| Series 2 and its fixes | the documentation audit; the site is published when a release is tagged |
| Series 3 and its fixes | the binary's own words; a received signature's `created_at`; the ref log an archive carries is checked; four new `refusal-v1` ids; an I/O error keeps its kind on Windows |

Follow `release-prep-handoff-template.md`. This file fills in its blanks.

| | |
|---|---|
| version | **0.67.0**: a minor (v0 policy: runtime code changes). **No repository-format step, no new command or flag, no new JSON schema.** P1 checks all four |
| CHANGELOG | **no theme line** (RFC 161 §3: the section opens with `### Security`); the theme goes in the release commit's subject |
| CHANGELOG date | the day P3 lands; re-dated in the last commit if the tag falls later |
| last tag | `0.66.0` on `fd64e1e5`. Published x86_64 binary: `~/.pgtmp/rel-0.66.0/x/u-x86_64/prikk` (sha256 `3f1bc998…`). **Name binaries by path, never `prikk` from `PATH`** |
| last accepted code | `b19bb10e` (architect's release build sha256 `d0eeb2ae…`; CI 17/17, run 48907825314) |
| memory ratio | **the release-gate profile**, against 0.66.0's tree, same day, alternated. Nothing in 0.67.0 changes a replay-shaped reader (`patch_replay` changed one refusal's words). If P1 finds otherwise, say so and run the full driver |
| smoke base | `.git-exclude/review-request/smoke-0.66.0.sh` |
| gates | **15** |
| letter points | `.git-exclude/scratch/0.67.0-release-letter-points.md` |

## How the series runs

- **Order:** P0, P1, P2, P3. **One commit per change;** a fix that P1 or P2 finds is its own commit.
- **One report** at `.git-exclude/review-request/release-0.67.0-prep-series-report.md`, a section per part. No interim report.
- **Stop and report what is done when any of these happens:**
  - template §0: a CI job on `origin/main` is red. **Known and explained:** `ed8ef471`, `fdd7a828`, `228309c0` and `6cfda04e` are red on the
    Windows mutation suite, on one test (`init_of_a_directory_that_is_not_there_names_it_and_the_way_in_works`), and `cc07af74` to `c3623556`
    on another; fixed by `1c55f6a4` and `4a5aba7e`. Read every job by name from `b19bb10e` on;
  - the memory ratio moves outside the same-day pair's spread;
  - **a new `### Security` candidate** (the two in the section are ruled in);
  - a ruling cannot hold;
  - 4 hours pass.
- **The working rule:** R1 scope (`-p CPUQuota=400%`, `nice -n 19`, `CARGO_BUILD_JOBS=4`); the memory profile owns the machine; `date` at the
  start and the end; cited output in `.git-exclude/logs/release-0.67.0-prep/`; `df` before the gates; `prikk-release-policy`'s own tests
  before the gates; no `rm -rf` on a variable; kill only by pid; **commit locally, never push.**

## P0: F2-1, one entry that is not true (10 min)

**My error, in the fix 2 handoff.** I said `concurrent-init` could not appear on Windows. A name `init` creates goes through
`create_new_file_required`, which returns the raw `std::io::Error`, and its kind was kept all along, as your own deviation note implies.

1. Remove `CHANGELOG.md`'s whole entry *"### Fixed — on Windows, the loser of two `init`s at once got a plain `i/o error`"*. No
   replacement: what W1 changes for a user is the missing-path sentence, which is new in this release.
2. In `fsutil/anchored/windows/tests.rs`, the comment over `io_error_keeps_the_kind_of_the_error_it_wraps`: *could never see `NotFound` or
   `AlreadyExists` on Windows* → *could never see `NotFound` from an open on Windows*.

## P1: the sweep (75 min)

1. **`--help` against 0.66.0's binary:** name every changed line, per command. Expect the `doctor`, `config list` and `ref complete` lines of
   H1, Series 3's `--repair-tails` and `--rebuild-caches` lines, and no new command or flag.
2. **The CHANGELOG's `## Unreleased` in RFC 161's shape.** It has no `### Upgrading` yet. Write it:
   - a command that does not write to the branch reads a closed current branch: exit `1` → `0` (a script that took the refusal for
     *"the branch is closed"* reads `status` or `branch list --all`);
   - `tag create --target heads/<name>` refuses where `branch create --from` does;
   - a received object whose signature carries a non-zero `created_at` is refused (every prikk writes `0`);
   - an archive whose ref log holds a bad signature is refused, and `signatures.checked` now counts the ref log;
   - four ids where `refused` was printed;
   - anything else a user must know or do, and the public API if item 4 finds a break.

   **Read the entries as stories. The final entry describes the final behaviour only.** The ones several rounds rewrote:
   - the history cache: C1, F2, G4;
   - the closed current branch: A1, F1, G2, G3;
   - the merge advice: Series 3 A, then R3;
   - the removed citations: H1, and any entry that still quotes a citation as current.

   **Every "before" is run on the published 0.66.0, and every "after" on the candidate,** in text and, where the command has the form, in
   `--format json`, for every command the entry names. **An entry whose "before" 0.66.0 does not print describes our own unreleased work, and
   goes** (F2-1 is one). A change that a program may read and that stands only under a `### Changed` or `### Fixed` heading also gets its
   line in `### Output changes`: at least the four ids, and `archive verify`'s `signatures.checked`.
3. **The two `### Security` entries:** state the affected versions of each, measured on published binaries. 0.54.0 to 0.66.0 are
   under `~/.pgtmp/rel-0.NN.0/`; an older one is built from its tag. Do not infer a range from the oldest binary at hand.
4. **The root-export diff from `0.66.0`**, struct-shape changes, `#[non_exhaustive]` on any new report type. Check a module's visibility before
   calling a path public. Known new names: `create_local_tag_from`, `maintainer_trust_listing`, `key_id_argument_problem` and the id
   constants. `plan_caches_rebuild` and `rebuild_caches` moved module but are still root-exported. Say whether the public API breaks, by crate.
5. **Docs currency and the quote sweep** (template item 3) on the candidate's release build. `b19bb10e` gives 95 quoted, 18 hits, all judged in
   Series 3. **Judge only a hit that is not among those 18.**
6. **`cargo package --list`** per crate; **absence claims** (item 8); **the positioning lists** (item 9). Series 2 re-read every page, so for the
   last two, check what changed after `871eabbc`, and the CHANGELOG's own claims about the pages.
7. **Promises in letters.** Grep `.git-exclude/upstream/*/send/` for *0.67*. Known: N1 and N2 (stikk 046 §5, inklkunn §4, planeter §5), A1's table
   (stikk 047, inklkunn *before 0.67.0*). **Check that A1's tables still hold on the candidate:** they were measured on `4a5aba7e`. Name any row
   that moved.

## P2: measure and smoke (75 min)

1. **The memory measurement.** Start it first, and run nothing else meanwhile.
2. **`smoke-0.67.0.sh`:** `smoke-0.66.0.sh` plus sections for 0.67.0's surface, runnable against any binary path. Check exit codes and the JSON
   ids, not only the words:
   - **N1:** a reader loop (`verify`, `log --ref`, `trust maintainer list`) beside at least 100 trust changes: 0 false `PRIKK-TRUST-CHAIN-BROKEN`;
     a chain that is cut is still reported. The control is 0.66.0's binary, which must print it at least once;
   - **N2:** `remove --plan-only` at 1,000 and 2,000 tags: the second under three times the first;
   - **C1:** a damaged history cache: `--plan-only` names it, the run removes it, the next write judges once; a directory at that path is
     refused and kept;
   - **T1:** a removed key moved `heads/x`: `tag create --target heads/x` and `branch create --from heads/x` both refuse; a tag of the block id
     by itself is judged by the block;
   - **A1/A2:** each reader with no `--ref` on a closed current branch answers as with `--ref`; the three writers refuse; `bundle preview
     --adopt` says what `bundle import --adopt` does;
   - **M2:** `b1` into `b0`, then `b2` into `b0` from the same baseline: both seal, `verify` exits 0;
   - **the received object:** a bundle and an archive with a non-zero `created_at`, and an archive with one bit flipped in a ref-log signature:
     refused with its id, the receiving store unchanged byte for byte; an archive made by 0.66.0 verifies and adopts;
   - **the ways out as printed:** the merge command copied from the received-ref refusal seals; each tail repair it names ends in `verify` 0;
   - **`init` of a missing path**, and each of the four ids in JSON.

   **Run every section on the candidate's release build**, and say which sections fail on 0.66.0: a new section that passes there tests nothing new.

## P3: the candidate (45 min)

1. The CHANGELOG with P0 to P2's corrections.
2. The version bump to 0.67.0 and `Cargo.lock` (template §2: three files, one commit).
3. **On that commit**, the tree untouched:
   - `prikk-release-policy`'s tests;
   - `cargo test --workspace --locked --no-fail-fast`;
   - the 15 gates with `exit $?`;
   - the smoke on the release binary from `cargo build --release --locked -p prikk`, in an empty target directory, with its sha256.

## Not the team's

Pushing; **probe51 on the candidate** (it applies: N1 and A1 change what a writer reads before and under the lock) and the external architect's
probe33 v2 `--compare`; the release-build rehearsal; any letter; the tag; verifying the shipped artifact and the site; crates.io.

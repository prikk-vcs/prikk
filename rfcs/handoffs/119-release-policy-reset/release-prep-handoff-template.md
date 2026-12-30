# Release preparation — the dev team's part (template, copied per release)

**Owner's rule, 2026-09-12, after the 0.40.0 cut:** *the dev team helps release preparation, at least
partially.* The architect had done the whole 0.40.0 prep alone — readiness sweep, bump, lock, CHANGELOG
date, gates — and was told so. From 0.41.0 on, once the owner authorizes a cut, the architect issues this
handoff filled in, and the team delivers the prep commit for review like any other round.

## Split

| step | who |
|---|---|
| authorize the cut; set the version and the date | owner → architect |
| **readiness sweep** (below) and its report | **dev team** |
| **the release commit**, prepared locally on `main`, not pushed | **dev team** |
| review the sweep and the commit; gates on the exact commit | architect |
| push; wait for CI green; **the release-build rehearsal (§3)**; signed tag; push tag; Release workflow | architect |
| verify the shipped asset (checksum, build-info, `--version`, smoke of every shipped feature) | architect, with the team's smoke script from the sweep |
| the Docs workflow's run on the tag is green, and the site shows the release's pages (it publishes on the tag since 0.67.0) | architect |
| crates.io publication — needs the owner's own word, every release | owner → architect |

## 0. Before the sweep: CI is green (dev team, first thing)

**Added 2026-09-16, after 0.43.0's prep found the Windows mutation suite had been red for twelve
consecutive runs — two days — while eleven architect pushes went by unnoticed.** The local gate set runs
cross-target *clippy*, which compiles other platforms and never runs their tests; `ci.yml` is the only
place the macOS and Windows suites execute.

Before anything else, check that the latest `ci.yml` run on `main` is green — every job, not the overall
badge (`gh run list --workflow ci.yml --limit 5`, then `gh run view <id>` for the job list). **If any job
is red, stop and report it instead of sweeping**: a release does not cut while its own CI is red on a
supported platform. Name the first red run and the commit that introduced it; `gh run list` and a bisect
over the runs give both in minutes.

## 1. Readiness sweep (dev team)

1. **`--help` versus the release's surface.** Every flag added since the last tag appears in its own
   synopsis; every synopsis *description* is still true (0.40.0 shipped `setup … and print the exports`
   after RFC 148 made that false for the default path). Diff `commands.rs` against the CHANGELOG's
   `Unreleased` entries.
2. **CHANGELOG `## Unreleased` completeness and shape (RFC 161 §3, from 0.48.0).**
   - Every user-visible commit since the last tag has an entry under the right heading (`### Added — …`,
     `### Changed — …`, `### Fixed — …`). Internal-only commits have none.
   - The section **opens** with these blocks, in this order, each only when it has an entry:
     - **`### Security`**: one bullet per fix reachable by untrusted input (a received bundle, an exchange
       artifact, a peer's objects), whether or not an advisory exists, each with its advisory id if published,
       the affected versions and what a user should do;
     - **`### Upgrading`**: one line per thing a user or script must know or do after upgrading, including every
       breaking change's one-line migration;
     - **`### Output changes`**: one line per change to what the CLI prints that a program may read (JSON fields and
       values, exit codes, message text, listing membership), with the command, the before and the after. The
       consumer letters are drafted from this block. **For every entry whose command has a `--format json` form, run
       the published previous release and the candidate in JSON, and write the `refusal-v1` id or field from before
       as well as after, for every command the entry names** (0.65.0 named the new id only, and claimed it for every
       command when `cat` and `extract` kept theirs; found after the tag). The architect also runs the external
       architect's probe33 v2 `--compare` on the candidate against the previous release (0.66.0 scope, §3); a row it
       lists that no entry names is a missing entry.
   - A breaking change's heading is spelled exactly `### Changed — breaking once: <what>`. No other `###` heading
     kinds are used.
3. **Docs currency**: every message the release changes is quoted correctly in `troubleshooting.md`,
   `commands.md`, and the guide pages that show it.
   - **The quote sweep** (added 2026-12-11, 0.67.0 scope ruling 5): run the script below on the candidate's release build, and judge
     **every** hit in the report by running its command. A hit is a quoted *error:/warning:/note:* sentence with a literal piece the
     binary does not contain; a placeholder the script cannot read is a hit to judge, not a failure. Not a gate.

     ```python
     # usage: python3 -I docs-quote-sweep.py <prikk binary> docs/src README.md
     import re, subprocess, sys, glob
     bins = subprocess.run(["strings", "-n", "8", sys.argv[1]], capture_output=True, text=True, errors="replace", check=True).stdout
     files = sorted(glob.glob(sys.argv[2] + "/**/*.md", recursive=True)) + [sys.argv[3]]
     kinds = r'^(?:(?:error|warning|note|precondition not met|integrity error|invalid name|i/o error|object type mismatch|maintainer signing is required|author signing is required): )+'
     tot = miss = 0; rows = []
     for f in files:
         for n, l in enumerate(open(f, errors="replace"), 1):
             for m in re.finditer(r'[*`]((?:error|warning|note): [^*`]{25,})[*`]', l):
                 q = re.sub(kinds, '', m.group(1))
                 parts = [p.strip(' .,;') for p in re.split(r'<[^>]*>|…|\.\.\.|\b[0-9a-f]{8,}\b|\bheads/\S+|\btags/\S+|\d+', q)]
                 parts = [p for p in parts if len(p) >= 18]
                 if not parts: continue
                 tot += 1
                 bad = [p for p in parts if p[:30] not in bins]
                 if bad: miss += 1; rows.append(f"{f}:{n}: {bad[0][:100]}")
     print(f"quoted sentences checked: {tot}; with a literal piece (>=18 chars) not in the binary: {miss}")
     for r in rows: print(r)
     ```
4. **Root-export name diff** from the last tag (`LC_ALL=C sort` + `comm`), plus `git diff <tag>..HEAD |
   grep '^+ *pub [a-z_]*:'` for struct-shape changes, plus `#[non_exhaustive]` on any new report type.
5. **`cargo package --list -p prikk`**: file count, and that no unintended file ships.
6. **Memory ratio (RFC 133 §6a).** Run the release-gate profile, not the full sweep — the prep step
   needs exactly one number, the incremental-commit peak-RSS ratio between the two largest N, and the
   profile gives it at a fraction of the full driver's points:

   ```text
   cargo test -p prikk --release --locked --test rfc133_node_count_memory -- --ignored --nocapture rfc133_node_count_memory_release_gate
   ```

   Put the ratio in the report; a ratio that moved since the last release stops the cut until explained.
   It writes its report to
   `.git-exclude/measurements/rfc133/node-count-memory-measurement-release-gate-<revision>-<started-at>.md`
   (the trailing Unix-epoch timestamp so a second run cannot silently overwrite the first's evidence) and
   prints the path; it writes nothing under `rfcs/`, and the previous release's figure is the latest such
   file for the release-gate report name.

   **Start it first**, before the rest of this sweep. Items 1-5, 7 and 8 above are reading and grepping,
   not building — do them while the profile runs. **Do not start a build or another gate run alongside
   it**: the peak-RSS figures come from fresh child processes and survive load, but `/tmp` is a shared,
   size-capped tmpfs that a concurrent build or gate run can fill out from under it. **The measurement
   owns the machine while it runs — including gates, from the architect's own side, not only builds.**

   **Wall-clock cost, measured, not promised:** on the 0.48.0 candidate the trimmed profile took **19.9 s**
   (2026-09-29): RFC 102, 159 and 162 removed the quadratic baseline commit and seal (N = 64,000: commit 61.1 → 3.8 s,
   seal 199 → 2.7 s). A drop that size is the product, never load. On 0.47.0 it took **672–770 s (11–13 minutes) per
   run**, measured on 2026-09-26 at a 1-minute load of 1.0–2.2, over four runs: two on 0.47.0's release
   commit with the instrument overlaid, two on HEAD. The profile's in-source budget is 1,200 s, and its
   watcher stops it at 2,400 s with a partial report. The pre-trim profile took 6,008 s at 0.47.0's prep.
   Since the measurement-budget round (`74e7c4ac`), each N's baseline is built once and copied
   **preserving timestamps**, so the commit index sees the same files it would see after a fresh build.
   No worktree diff runs before the measured commit.

   **Compare like for like.** The previous release's figure is its figure **under this profile**. For
   0.48.0 that is **0.47.0's 1.916×** (runs 1.922 and 1.910), measured on 2026-09-26 in
   `measurement-budget-review-v1`. It is **never** the pre-trim profile's 1.910×. For scale, 0.47.0's two
   runs of this same profile differ by 0.6 %. A move inside that is not evidence of a change, and a move
   outside it stops the cut until explained. A round that changed what a commit reads or allocates
   (0.48.0: the object append no longer reads its whole container) is the explanation to **check** against
   the new figures, not to assume.

   **This profile is not a substitute for the full sweep everywhere.** A round that adds or changes a
   replay-shaped reader (a `tree` row, a `diff` row, anything the incremental or genesis series exercises
   structurally) runs the **full driver** instead —
   `cargo test -p prikk --release --locked --test rfc133_node_count_memory -- --ignored --nocapture
   rfc133_node_count_memory` — because that round measures the **shape** across all seven points and both
   series, and shape needs every point. Use the release-gate profile only for this step's ordinary ratio
   check. Nothing about the release commit's own gate set (item 2, below) is conditional on which memory
   path ran: it always gets the full 12 gates, plus cross-target clippy when its diff touches
   `cfg(target_os)`-gated code, whatever the sweep found.
7. **A smoke script** exercising every shipped feature on a fresh fixture with a clean environment,
   runnable against any `prikk` binary path — the architect runs it against the published asset.
8. **Absence claims** (owner's rule 2026-09-13, after `git-mapping.md` called four shipped features
   missing): for every `### Added` entry since the last tag, grep `docs/src`, `README.md` and
   `SECURITY.md` for a sentence that says that feature is missing, not yet available or not implemented,
   and fix it. Minutes, not hours; the pages' mechanical checks cover the rest.

9. **The positioning lists, re-read whole against the release's binary** (added 2026-11-30, after the owner found README's *"future
   hosted workflows"* and `current-state.md`'s *"hosted forge workflows, or remotes"* stale): README's "Project Goals", and
   `current-state.md`'s "Not a good fit yet" and the paragraphs under it. Item 8 greps for sentences that call a feature missing; these lists
   go stale without naming one.
10. **The dependencies, by an event and not by a calendar** (added 2026-12-30, owner: the weekly CI job was removed). On the candidate:
    - `cargo audit` **with a freshly fetched database** (no `--no-fetch`; the standing gate's own `--no-fetch` is only as current as the last fetch), and its output in the report;
    - the [deps.rs](https://deps.rs/repo/github/prikk-vcs/prikk) page of the repository, which says what is outdated in the source;
    - the eight deps.rs badges of the README's *Crates* table, which say the same of what is published.

    **What a finding does.** A vulnerability that prikk's own use reaches **stops the release**: report it at once. Everything else (an advisory that prikk's use does not reach, an unmaintained crate, an outdated dependency) is written in the report with what was observed, **for the architect to decide**. An outdated dependency is reported and never raised on your own.
Report: `.git-exclude/review-request/release-<version>-prep-report-v1.md`, with anything found and fixed
(as its own commit, reviewed normally) separated from what remains.

## 2. The release commit (dev team)

Exactly three files: `Cargo.toml` (workspace `version` and the seven internal pins), `Cargo.lock`
(`cargo update --workspace --offline`; member versions only — paste the diff stat), `CHANGELOG.md`
(`## Unreleased` → `## <version> — <date the architect gives>`, em-dash). One-line message
`Release <version>: <theme>`. Full gate set on that commit; state it.

**A dependency change lands before the release commit, in its own commit, with `THIRD-PARTY-NOTICES`** (`cargo run -p prikk-release-policy --
notices-generate`; the `notices-check` gate fails without it). Added 2026-11-30, after 0.60.0's P4.

## 3. The release-build rehearsal (architect, after the push, before the tag)

**Added 2026-11-28 (0.60.0 RB2).** The Release workflow runs on a tag, a tag is never moved, and the Linux jobs fail the whole release unless
their second build (`scripts/second_build_check.py`) is byte-equal. **No version number may be spent finding that out.** `release-build.yml` is the
build, packaging and second-build check that `release.yml` calls, and it can be dispatched on any ref **without publishing anything**:

```text
gh workflow run release-build.yml --ref main
gh run list --workflow release-build.yml --limit 1
gh run watch <run id>
```

All four `build (<target>)` jobs must be green. Then download the two Linux artifacts (`gh run download <run id> --name prikk-x86_64-unknown-linux-gnu`
and `--name prikk-aarch64-unknown-linux-gnu`) and read, in **each** `.build-info.txt`:

- **`runner-image: <ImageOS> <ImageVersion>`**, not blank (a blank line means the runner exports no image variables, and the Release page would say the
  build-info does not name the image);
- **`second-build: equal sha256=…`** (the job fails without it, so a green job has it; read it anyway: it is what the Release page's appendix quotes);
- **`ref: branch main`** (a dispatch says what it is; a cut says `ref: tag <version>`), and the `cc`/`ld` version lines.

A dispatch run is the cut's build minus three things, and nothing else: it does not check the CI status gate (read CI for the commit yourself, §0), its
build-info names a branch rather than a tag, and nothing publishes it. If any Linux job is red or its line is missing, **stop: the cut waits**, and the
finding goes to the dev team as a round. A rehearsal on the exact commit that will be tagged is the evidence; one on an earlier commit is not.

## 4. Not the team's

Pushing, tagging, and publishing — never.

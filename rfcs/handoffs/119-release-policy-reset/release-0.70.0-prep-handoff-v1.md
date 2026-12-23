# Release 0.70.0 preparation, as one series: the dev team's part

**LIVE: owner-authorized 2026-12-23.** The owner said *"Yes."* to the architect's question: *shall I start the 0.70.0 release preparation with the dev team (preparation only, with no tag and no publishing)?*

**The architect's reading:** this authorizes P1 to P3, ending in a candidate commit prepared locally. The external architect's candidate review, the tag, crates.io, a GitHub advisory and the letters each need the owner's word again.

**0.70.0's scope, built and accepted.** The theme: *"work across machines and remotes"*. The reviews are `.git-exclude/reviewed/0.70.0-*-review-v1.md`.

| part | what |
|---|---|
| Series 1 | **K1**: the AUTHOR public key beside its id; `prikk trust author list`; `unreadable` for a damaged author-key store; ways out over damaged trust and author containers; the guide *Working on More Than One Machine* |
| Series 2 | **R1**: `bundle export --with-ref-log`; `bundle import --adopt` advances an existing branch; the guide *Following One Branch From a Shared Place* |
| Series 4 | standard error never stops a write; the first-run restore with a retired key; a tag or branch already here; a nested `.prikk`; the import journal (Windows, and one cut short); the forgery under a retired key's id (**Security**) |
| Series 5 and after | housekeeping; the patch-theory page; after both machines worked; five files retired |

Follow `release-prep-handoff-template.md`. This file fills in its blanks.

| | |
|---|---|
| version | **0.70.0**: a minor (v0 policy: runtime code changes). **No repository-format step** (`init` makes 10; 11 stays on demand). **A bundle manifest addition**: scope tag 1, only with `--with-ref-log`. One new command, `trust author list`; one new schema, `trust-author-list-v1`. P1 lists every new or retired `refusal-v1` id, doctor code, closed-set value and JSON field |
| CHANGELOG date | the day P3 lands; re-dated in the last commit if the tag falls later. `## 0.70.0 — YYYY-MM-DD`, em-dash |
| CHANGELOG split | **the release commit also moves 0.60 to 0.69 into `changelog/0.60-0.69.md`** (owner-accepted 2026-12-20; the history gate fails otherwise). So P3's commit has **four** files, not the template's three |
| last tag | `0.69.0` on `1affcc39`. Published x86_64 binary: `~/.pgtmp/rel-0.69.0/x/prikk` (sha256 `57b6a4e4…`). **Name binaries by path, never `prikk` from `PATH`** |
| last accepted code | `6771b224`; after it `bc846da9` and `f0ec1482` change no binary (the architect's release build of each has sha256 `3630b79b…`) |
| memory ratio | **the release-gate profile**, against 0.69.0's tree, the same day, alternated. If P1 finds a replay-shaped reader changed, say so and run the full driver |
| smoke base | `.git-exclude/review-request/smoke-0.69.0.sh` |
| gates | **15** |

## How the series runs

- **Order:** P1, P2, P3. **One commit per change;** a fix that P1 or P2 finds is its own commit.
- **One report** at `.git-exclude/review-request/release-0.70.0-prep-series-report.md`, with a section per part. No interim report.
- **Do not wait for CI.** On 2026-12-23 GitHub had few macOS machines: a job *cancelled* with 0 steps never ran, and is not red. `cfe1bf12` and `712aebc1` passed on every OS. A job that ran and failed is red: stop.
- **Stop and report what is done when any of these happens:**
  - the memory ratio moves outside the same-day pair's spread;
  - **a new `### Security` candidate** (the section's one entry is ruled in);
  - a ruling cannot hold;
  - 4 hours pass.
- **The working rule:**
  - R1 scope (`-p CPUQuota=400%`, `nice -n 19`, `CARGO_BUILD_JOBS=4`), and the memory profile owns the machine;
  - **every probe sets its own `HOME` and `XDG_CONFIG_HOME` before its first command**, and turns commit signing off in any `git` it makes;
  - cited output in `.git-exclude/logs/release-0.70.0-prep/`; `date` at the start and the end; `df` before the gates;
  - no `rm -rf` on a variable, and kill only by pid;
  - **commit locally, never push.**

## P1: the sweep (75 min)

1. **`--help` against 0.69.0's binary:** name every changed line, per command. I found `trust` (summary and `author list`), `bundle export --with-ref-log` and `doctor --cancel-import`; I compared `bundle`, `trust`, `archive` and `doctor` only.
2. **The CHANGELOG's `## Unreleased`, read as stories.**
   - **The final entry describes the final behaviour only.** Rewritten over several rounds: `bundle import --adopt` (parts 1 to 5 and their fixes), `object_count`, the import journal (4b, 4b-fix, 5a, 5b-fix), *already here*.
   - **Every "before" is run on the published 0.69.0 and every "after" on the candidate,** in text and, where the command has the form, in `--format json`. **An entry whose "before" 0.69.0 does not print describes our own unreleased work, and goes.** Two such claims reached the CHANGELOG this week.
   - **`### Upgrading` holds one line, for library users. It is not complete.** At least:
     - prikk 0.28.0 to 0.69.0 refuse a `--with-ref-log` bundle (*unknown scope tag 1*) and write nothing; without the flag nothing changes;
     - `bundle import --adopt` now moves an existing branch, where it never did. A plain import still moves none;
     - `worktree-status` goes from exit 1 to 0 where the only difference is a nested repository;
     - whatever a 0.69.0 import interrupted before the upgrade needs: run both directions, and say what happened.
   - A change that a program may read, and that stands only under *Changed* or *Fixed*, also gets its line in *Output changes*. Stray blank lines between entries go.
   - **Run `release-notes` on the candidate** with the heading dated and the old block moved out.
3. **The `### Security` entry:** the range 0.61.0 to 0.69.0 was built and run. Check that *What to do* runs as printed on a repository that took the forgery in with 0.69.0.
4. **The root-export diff from `0.69.0`:** struct-shape changes, and `#[non_exhaustive]` on any new report type. Say by crate whether the public API breaks; *Upgrading*'s library line must match.
5. **Docs currency and the quote sweep** (template item 3) on the candidate's release build; judge every hit that is new since 0.69.0's sweep. Run the commands of the two new guide pages, in order, as printed.
6. **`cargo package --list`** per crate; **absence claims** (item 8: *a branch is never moved by an import*, *no author key is shown*); **the positioning lists** (item 9), with the theme in mind: a page that calls prikk local only.
7. **Promises in letters:** `find .git-exclude/upstream -path '*/send/*' -name '*.md' -not -path '*/draft/*' | xargs grep -n "0\.70"`. Known: stikk 050 §6 and §7, 051 (`json.md`'s row and its test; a plain import moves nothing); planeter 2026-12-20 §1, §3, §5; inklkunn 2026-12-20 §2, §3; external 091 §2. Confirm each on the candidate, and name any other.

## P2: measure and smoke (75 min)

1. **The memory measurement.** Start it first, and run nothing else meanwhile.
2. **`smoke-0.70.0.sh`:** `smoke-0.69.0.sh` plus sections for 0.70.0's surface, runnable against any binary path, checking exit codes and JSON ids, not only words.
   - **K1:** `trust author list` text and JSON; `author.public_key` equal to the author's `prikk key public --role author`; `null` where none is recorded; `unreadable` over a damaged container.
   - **R1, the six controls:** a keyless receiver follows with `--with-ref-log`; a keyed one signs its own; never a mix in one import; an unadopted key, a diverged branch, unsealed work and a dirty worktree each leave the branch where it was; a killed import is finished by the same import.
   - **What an older prikk does:** 0.69.0 with a `--with-ref-log` bundle (`verify`, `preview`, `import`) and with a plain one from the candidate. Both binaries run.
   - **A plain import moves nothing** (stikk's card, planeter's `fetch`).
   - **Security:** the forgery under a retired key's id, by `archive import` with and without `--adopt`, `bundle import` and `bundle preview`: exit 1, nothing written.
   - **Standard error** closed and into `/dev/full` for `sync seal` of five claims: all sealed, no lock left.
   - **Restore** with a retired key adopts on the first run. **A tag and a branch already here** write nothing. **A nested `.prikk`** is skipped and named.
   - **The import journal cut short:** `doctor --cancel-import` clears it, and the repository verifies.
   - **After both machines worked:** the refusal followed as printed ends in equal files; the route for a conflict ends in one tip.

   **Run every section on the candidate's release build**, and say which sections fail on 0.69.0: a new section that passes there tests nothing new.

## P3: the candidate (45 min)

1. The CHANGELOG with P1 and P2's corrections, in its own commit.
2. **The release commit:** the version bump, `Cargo.lock`, the dated heading and the moved block. `Release 0.70.0: work across machines and remotes`. Show that nothing but the move changed in 0.60 to 0.69: the moved text, byte for byte.
3. **On that commit**, the tree untouched:
   - the 15 gates with `exit $?` (they include the workspace and policy tests);
   - the smoke on the release binary from `cargo build --release --locked -p prikk`, in an empty target directory, with its sha256.

## Not the team's

- Pushing, the tag, crates.io, the GitHub advisory, any letter.
- probe51 and the external architect's probe33 v2 `--compare` on the candidate, and the candidate review letter.
- The release-build rehearsal; verifying the shipped artifact and the site.

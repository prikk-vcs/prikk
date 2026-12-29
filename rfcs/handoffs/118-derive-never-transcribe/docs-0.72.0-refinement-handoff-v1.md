# The documentation, refined and rearranged, before 0.73.0

Architect, 2026-12-29. **DONE** (rounds A, B and C accepted, the last on 2026-12-30). Owner, 2026-12-29: audit the documentation before 0.73.0; restructuring in part or whole is allowed.

**Read first:** your audit (`.git-exclude/review-request/docs-audit-report-v1.md` and its area files) and my decisions (`.git-exclude/reviewed/docs-audit-review-v1.md`). Your audit is accepted as the work list.

**No command changes in this work.** The pages must describe the published 0.72.0 when it ends, so they can be published for it. What is wrong in the program is in the ROADMAP, not here. **0.73.0 step 1 waits.**

**Three rounds, in this order, one report each:** A makes it true. B moves it. C makes it short. Do not mix them: a sentence that moves and changes in one commit cannot be checked.

## The rules, for every page

1. **A page describes this release.** No *since*, *before 0.70.0*, *now*, *no longer*. What old releases did is in the CHANGELOG, and what they left in a repository is in *What older releases left*. **Kept:** the *since* column of `json.md`, which is part of the contract, and *format 12 only*, which is a fact about the repository.
2. **No internal names in `guide/`, `reference/` and `index.md`:** RFC and DC numbers, stages, series, handoffs, reviews, source paths, test names, roles, dates of rulings, names of consumer projects outside *Related projects*. A page may end with one line, `Design: RFC 155`, with the link, where a reader gains from it. `contributing/`, `release/` and `specs/` may name them.
3. **The *Claim-to-Source Anchors* and *Provenance* sections go.** Nothing checks them, and your audit found them stale. The two comment markers a test reads stay.
4. **No count without a test.** *Thirteen files* becomes the list, or *every file listed here*. A list that says it is complete is held by a test, or does not say it.
5. **One fact, one home.** Other pages link to it.
6. **No plans.** A page says what is not built. It never says scheduled, unscheduled or planned. One sentence in *Current State* links the ROADMAP.
7. **Program output is copied from a run of the published 0.72.0.** A line left out is shown by `…`.
8. **Words.** Plain and short. In prose: author, maintainer, patch, block, in lower case; capitals only where the program prints them or for a type name in code font. **The default format** is 10, what `init` makes. **The newest format** is 12. Not *current* for either, except the JSON field of that name. `uncommit` *takes a commit back out of the queue*; `sync unaccept` *takes accepted work back*.
9. **Shape.** A paragraph or a table cell holds one matter, and at most 150 words.
10. **Figures.** Timings and memory are in *What scale to expect*, with the release they were measured on. Elsewhere only where a reader needs one to choose.

## Round A. True

Every finding of category wrong, stale, misleading, inconsistent, missing and unclear, corrected in place, by the decisions. Work from the program and not from my sentence: **where a decision does not fit what you see, stop on that item and report it.**

- Also fix what my review adds (its §3).
- The crates' READMEs and `description` lines of `prikk-ffi` are in this round. They reach crates.io with the next release.
- Released CHANGELOG entries stay as published.
- `json.md` is a contract. Give me a list of its changed rows, old and new. No row, name or *since* changes unless the program shows the page was wrong.

**Report A:** one line for each finding id: fixed, already true, or stopped and why.

## Round B. Moved

**No sentence changes in this round**, except headings, links and the words that join a moved piece.

**`commands.md` becomes an index and nine pages**, by the groups `prikk --help` prints:

| page | commands |
|---|---|
| `reference/commands.md` | the full list of invocations, as today; then what is true for every command: help, exit codes, waiting for a lock, what a ref or a point may be, key ids, JSON and refusals, a closed output, and one table of the plain error classes (meaning, exit code, first step; ROADMAP's old TASK-16) |
| `reference/commands/start.md` | `setup` `init` `key` `config` |
| `reference/commands/record.md` | `status` `worktree-status` `commit` `uncommit` `mv` `seal`, and the worktree's record |
| `reference/commands/read.md` | `log` `show` `diff` `tree` `cat` `extract` `checkout` |
| `reference/commands/branches.md` | `branch` `tag` `ref` |
| `reference/commands/share.md` | `bundle` `archive` `sync` `received`, and the size bounds |
| `reference/commands/trust.md` | `trust` |
| `reference/commands/merge.md` | `merge-plan` `merge-evidence` `merge` |
| `reference/commands/undo.md` | `inverse-plan` `rollback-preview` `rollback-draft` `rollback-draft-verify` |
| `reference/commands/repair.md` | `verify` `doctor` `unlock` `compact` `format` |

Each command has its own `##`, in the order of the help, and under it the same parts where they apply: what it does, options, what it refuses, output.

**The guide keeps pages about a task. A page about one command moves to that command.**

| today | goes to |
|---|---|
| `status`, `worktree-status` | `record` |
| `history`, `show`, `diff`, `tree-and-cat`, the three `checkout/` pages, `patch-replay`, `patch-materialization` | `read` |
| `merge-evidence`, `merge-plan` | `merge` |
| `patch-inverse`, `rollback-preview` | `undo` |
| `worktree-patch`, `text-edits`, `declared-move` | one guide page, *Recording Your Work* |
| `rollback-draft` | the guide page *Undoing Sealed Work* |

**The table of contents:**

- *Start:* Install · First Run · Tutorial · FAQ · Troubleshooting
- *Working:* Recording Your Work · Ignoring Files · Merging · Undoing Sealed Work · Backup and Restore
- *Working with others:* Sync · More Than One Machine · Following a Shared Branch · Proposing Work · Security and Signing
- *Commands:* the index and its nine pages
- *Output and formats:* JSON · Archive Format · Release and Compatibility
- *How prikk works:* Architecture · Data Model · Its Lifecycle · Repository Layout · Patch Algebra · Patch Theory
- *What it guarantees:* Trust and Threats · Durability · Integrity · Locking · Paths · Platforms
- *What it does not do:* Current State · Non-Goals · From Git to prikk
- *Contributing:* Development · Crash Tests

A label in the table of contents equals the page's title. **Crash Tests** takes the assurance table out of *Durability*; `reference-check` reads it at the new path. MSRV and patch-release policy get their own headings.

**`index.md` is written new**, short: what prikk is, that it is an early implementation, and where to go for each reader: new here; working with others; building a tool on it (JSON); checking its security (Trust and Threats, `SECURITY.md`); contributing (`CONTRIBUTING.md`). This closes the ROADMAP's old TASK-15.

**Controls for B:**
- **Nothing lost.** A script takes every sentence and table row of the old pages and finds it in the new ones. What it does not find is listed with a reason. Give me the script; I run it.
- **No address breaks.** Every old page has a redirect. Every link to `prikk.org/docs` or `docs/src` in the program's strings, CHANGELOG, `changelog/`, README and `SECURITY.md` ends at a page and an id that exist. **`reference/concurrency-locking.html#what-the-three-liveness-words-mean` is printed by published binaries: it stays where it is.** mdBook redirects a single heading too, also on a page that stays (`"/reference/commands.html#old" = "commands/read.html#new"`; I ran it on 0.5.4), so a moved heading keeps its old address. `commands.html#exit-codes`, which our 0.69.0 notes link, leads nowhere today: the new index has that heading.
- Tests and gates that name a page follow it. None is weakened or removed.

## Round C. Short

Page by page, rules 1 to 10. Three parts, one report each, so a review stays small: **C1** the command pages; **C2** the guide and README; **C3** the other reference pages.

- **With each part, a list of what was removed:** the claim, and one of *history*, *said at <page>*, *internal*, *not true*. A behaviour, a refusal, a limit or a way out is never removed as *too detailed*: it moves to its home.
- `troubleshooting.md` stays one page: people search it for the words they saw. Its entries get shorter, and a heading names no format number (`unsupported format version: <n>`).
- `json.md`: the repeated `author` cell and the other repeated cells become one description and links. Rows go in path order.

**What keeps it so** (in C1, so that C2 and C3 are written under it):
- `scripts/check-book.py --build` also fails on rule 2's names, on *scheduled* and *ROADMAP* (rule 6), and on a paragraph or cell over 150 words. The exceptions are a list in the script, each with a reason.
- The inventory test compares options too, not only command names: `unlock --pid` was missing for a release and nothing noticed.
- The files `--repair-tails` covers, the `doctor` repairs, and the refusal ids with `details`: each list has one home, and a test compares it with the program.
- `boundary-check`: every RFC file has exactly one row in `rfcs/README.md`, under its own folder. Three were missing, and finished ones stood under *Proposed*; I have put them right.

**Each control must be seen to fail once.**

## At every round

The 15 gates; the book built; no file under `crates/*/src` changed except paths in tests and gates, comments, READMEs and `description`. Reports: `.git-exclude/review-request/docs-0.72.0-refinement-round-{a,b,c1,c2,c3}.md`. Commit as you go; I review and push.

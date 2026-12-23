# Release 0.70.0 preparation: one fix round before the tag (handoff)

**LIVE, 2026-12-23.** The preparation is accepted and pushed (`464e107c..b54c572e`). This round answers its four questions and corrects what the review found. **Preparation only: no tag, nothing published, no push.** Report: `.git-exclude/review-request/release-0.70.0-prep-fix-report.md`. About 60 to 90 minutes.

## 1. The same `bundle import --adopt` again writes the files (your question 4)

**It is a defect.** `docs/src/guide/shared-branch.md` says *"When the current branch was being advanced, the files are written by that rerun too"*. They are not. Measured on `b54c572e`, five states to advance, the import killed after a mutating syscall (every third from 100, and 147 and 149), its locks cleared, then the same import again:

| killed at | the same import again |
|---|---|
| 100 to 145 | writes every file |
| 147 | *advanced by 0 states, published with the sender's records*, *finished the interrupted publication*: **1 of 6 files, exit 0** |
| 148 to 169 | *nothing to adopt*: **the files stay missing, exit 0** |

`archive import --adopt`, killed the same way at every sixth syscall from 40, ends with every file at every point. So two commands with one promise do two things.

**Ruling: the rerun finishes the files.** Cause: `bundle/adopt.rs` prepares the worktree only `if is_current && !advance.is_empty()`, and `NothingToAdopt` returns before it.

- When the adopted branch is the current branch, the worktree's own record says a materialization of it was interrupted, and the branch holds the bundle's tip (or is ahead of it), the import finishes the files **by the function the advance uses**, with its rules: a clean worktree apart from what the interruption explains, nothing in the way.
- **Where a file was changed by the user, nothing is written.** The sentence is the one the next delivery already prints (*the worktree is not clean against heads/main: … restore or move aside any of these that you changed, then run `prikk branch switch heads/main` …*). Exit 0 and the branch as it was.
- **With no interrupted record, nothing changes:** *nothing to adopt* writes nothing, and a dirty worktree is not its business.
- Text: the existing *materialized into the worktree: …* line. JSON: the existing `materialized_*` fields; no new field.
- **Case 147's first line** says *advanced by 0 states*. Say what happened: *heads/main: finished the interrupted publication, with the sender's records*. JSON unchanged.

- **The keyed route too:** at the cuts where the import is refused with *`prikk ref complete heads/main` finishes it, then run the import again*, doing exactly that must end with every file.

**Tests:** a sweep over the kill points of an adopting advance (or the failpoints that stand for them), each ending in every file, `verify` 0, for a keyless receiver with `--with-ref-log` and for a keyed one with a plain bundle, each for a first adoption and for an advance; a changed file kept; *nothing to adopt* over a dirty worktree with no interrupted record writes nothing. Delete the new call: the sweep must fail.
**Stop and report** if this needs more than the import's own files and the shared materialization.

## 2. `bundle preview --adopt` of a delivery the branch already holds (question 3)

Ruling: say what the import says. It prints *class: already-at-tip*, then *bundle import of this delivery would classify as: no-local-history*, then *would land: heads/main (not adopted)*. That is two answers to one question, and the CHANGELOG says the second line is printed only *when the delivery would land as received*.

- Where nothing would be adopted: *bundle import --adopt of this delivery: heads/main: nothing to adopt*, and the reason under it. No *would classify as* line and no *ref state chain* under it.
- If the import would finish files (1), the preview says so in one clause. JSON unchanged.

## 3. `#[non_exhaustive]` (question 2)

- **`BundleExportReport` and `BundleVerifyReport`: yes.** RFC 147's rule: no public function takes them and nothing outside the crate makes them. This release breaks them already.
- **`PublishedWith` and `BundleScope`: no.** Our own CLI matches on both. An exhaustive `match` makes the compiler name every place that must say something about a new kind; a `_` arm would print a wrong sentence instead.
- **`AdoptionRequest` and `BundleAdoption`: no.** The caller makes them.

Correct the *Upgrading* library line to match.

## 4. `init --repository-format 8` and `9` (question 1)

**Keep it, and add an *Upgrading* line.** We told a consumer in writing that a stage made with `--repository-format 8` is *byte for byte what 0.60.0's `init` makes*. It now holds one empty file more. I ran what 0.69.0's `setup` refusal advises, and it works (`key generate`, `trust maintainer add`), so there is a way on; and the file is what makes the import journal durable on Windows.

The line says: one empty file more; an older prikk opens it and works in it; only an older prikk's `setup` over it is refused; run `setup` with this version, or `init` with the older one.

## 5. CHANGELOG words

- *Fixed*, the retired-key plain bundle: remove the bracket *(a bundle made with `--with-ref-log` had the same defect in this release's own code … not in any release)*. A user never had it.
- *Fixed*, the left-over `trust import` journal: remove *This release's own sentences … said the same and say the same now.*
- *Output changes*, `bundle preview --adopt`: remove *(H1)*, and add 2.
- *Output changes*, `show`'s author line: add that **the public key is now the last 64-digit value `show` prints for a patch, so a script that takes the last one as a patch id gets the key; read `show --format json`.** An outside test kit does exactly this and broke on it.
- *Fixed*, a new entry: **a `bundle import --adopt` that was stopped could not be finished by the same import** (published 0.69.0, run by me: a first adoption of 7 states with the receiver's own key, killed after every fourth mutating syscall). From the first published state on, the same import again said *received remotes/heads/main*, *not adopted: a local branch heads/main already exists …*, exit 0: the branch stayed at the state it had reached, with no files. Run it yourself before you write it (from which release on is open: say *0.69.0, not run on earlier releases*, or run them).

## 6. README

Lines 146 to 151: *"a plain import moves no branch of its own"* reads oddly, and the paragraph's wrapping is broken. Two plain sentences: a plain import moves no branch; `bundle import --adopt` advances one when the delivery extends it and an adopted key signed every new state.

## 7. The candidate again

- `docs/src/guide/shared-branch.md`, `commands.md`, `json.md`: whatever 1 and 2 make untrue. The guide's sentence becomes true; its *if only the files are missing* clause goes.
- Smoke: section 173 asserts every file after the rerun, at every delay; section 163 or 165, the preview. The whole smoke on the new release binary.
- 15 gates on the last commit, the release build's sha256, the book check.
- The memory pair is **not** run again: nothing that replays history changes.
- Commits: 1, 2, 3, then the words (4 to 6). No second release commit; the heading keeps today's date until the day of the tag.

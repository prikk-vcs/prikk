# Release 0.70.0 preparation: one arm of the fix (handoff)

**LIVE, 2026-12-23.** The fix round is accepted; this is one arm of it. No tag, nothing published, no push. Report: `.git-exclude/review-request/release-0.70.0-prep-fix-2-report.md`. About 30 minutes, most of it gates.

## 1. A changed file must not stop the publication from being finished

`plan_adoption`, only the interrupted publication left (`advance.is_empty()`, `finish_first` set), and `refuse_current_branch_obstacles` fails. The new arm returns `NothingToAdopt`, so neither the files nor **the publication** is finished. Run on your binary `8f0e6e3d…`, a keyless receiver, killed at that cut (146 in my fixture), then `a.txt` changed:

| step | result |
|---|---|
| `verify` | 1 (*pointer leads log*) |
| the same import again | *heads/main: nothing to adopt*, exit 0. `verify` still 1 |
| what it says: put the file back, `branch switch heads/main` | files written. **`verify` still 1** |
| the same import once more, which nothing in that sentence names | *finished the interrupted publication*, `verify` 0 |

`b54c572e` finished the publication here. *Nothing to adopt* is also untrue: there was a record to write.

**Ruling: finish the publication, leave the files.** The record touches no file, so a changed file is no reason to hold it back.

- In that arm: `finish_files` stays `None`, the plan goes on, and the note gains *; its files were not written: …*, the same words as the other arm.
- Result: *finished the interrupted publication, with the sender's records*, exit 0, `verify` 0, the user's bytes kept, the marker still set. Following the sentence then writes the files and ends at `verify` 0.

**Test:** extend `…keeps_a_changed_file…`: at **every** cut that leaves the marker set, with a file changed, the same import again ends at `verify` 0; then the sentence is followed as printed (put the file back, `branch switch`), and every file is there with `verify` 0. Restore the old arm: it must fail at the finish-only cut.

## 2. Two sentences

- CHANGELOG, *Fixed*, the stopped import. The numbers run together (*in 32 of the 70 it did that: in 12 … and in 20 … and in 11 of those …*). Shorter: *In 32 of the 70 the branch was left part-way or its files were missing.* The sweep in brackets goes; it is in your report.
- `shared-branch.md`, *If you changed one of those files since, nothing is written*: *none of the files is written* (the publication is finished). The same in `commands.md` and the CHANGELOG.

## 3. The candidate

One commit for 1, one for 2. 15 gates on the last one, the release build's sha256, the whole smoke on it, the book check.

## Your four points

1. The clause in the reason text: good as it is.
2. The marker rule: right. Another branch's marker is not this import's to finish.
3. The branch strictly ahead: I ran it. Files written, `verify` 0. No sweep needed.
4. `ref complete` on 0.69.0: not needed.

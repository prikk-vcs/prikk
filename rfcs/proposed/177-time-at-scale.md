# RFC 177: Time at scale: a merge costs what it changes

**Status.** **PROPOSED 2026-12-28 by the architect, at the owner's request.** The build is 0.75.0 (theme accepted by the owner, 2026-12-28; moved from 0.74.0 on 2026-12-29).
**This is a concept in concrete form, not a frozen specification** (owner, 2026-12-28: *"I do not intend to freeze the specifications of 0.73 and 0.74 with this change"*). It is measured again when 0.74.0 is out, and what
`remote` teaches comes in then.

**The principle:** a command's time follows what you changed, not how large the project is. No answer changes to make it faster.

## 1. In short

The everyday commands are fast. **One is not: `merge`, and it does not need a long history to be slow.** In a project of 2,000 files, merging two branches that each changed 250 files takes **15 seconds**. 
This RFC cures that first.

## 2. What was measured (2026-12-28, published 0.71.0, on a RAM disk, one run each, several at the same time, so read them as sizes and not as exact times; `.git-exclude/logs/0.74.0-design/`)

**What a person waits for each day,** in milliseconds:

| files, commits | `worktree-status` | `commit` | `seal` | `branch switch` | `log --limit 20` | `verify` |
|---|---|---|---|---|---|---|
| 100, 200 | 3 | 3 | 5 | 8 | 2 | 55 |
| 100, 1,200 | 13 | 14 | 24 | 47 | 7 | 349 |
| 2,000, 200 | 15 | 16 | 19 | 38 | 4 | 369 |
| 10,000, 40 | 68 | 83 | 279 | 231 | 11 | 572 |

**What the merge proof takes** (`merge-plan`; `merge` is the same and a little more):

| project | each side changed | time |
|---|---|---|
| small; both sides edit the same 40 files of their own, 1,000 commits each | 40 files | **0.34 s** (`merge`) |
| each commit adds a file | 125, 250, 500, 1,000 files | 0.22, 0.84, 3.4, 13.7 s |
| 2,000 files | 60, 125, 250 files | 0.90, 3.7, **15.4 s** |
| 0, 500, 1,000, 2,000 files | 125 files | 0.22, 1.25, 2.15, 3.7 s |

**So the time follows *files changed here* × *files changed there* × *files in the project*.** The number of commits hardly matters. The old figure of this theme (5,000 + 5,000 commits, 325 s) had one new file in each commit,
which is why it read as a cost of long histories.

**Memory of the first `merge` after an upgrade,** when the caches are cold: 22, 57 and 193 MiB at 250, 500 and 1,000 added files on each side: nearly four times for the last doubling. With warm caches it was 14 MiB (2026-12-19).

## 3. The cause (read in the source, and it fits the counts)

`check_confluence` (`patch_algebra/commutation.rs`) proves every pair, one operation of the left and one of the right. For **each pair**, `prove_pair_replay` replays both orders, and each replay
**copies the state of the whole project** and compares the whole again at the end. Contents are read from the store anew: 507,034 reads for 250 + 250 files, about eight for each pair.

## 4. The rule for every cure

- **The same answer for every input:** the same plan, the same refusal with the same id and witness, the same block. The proof stays a proof.
- **The present code is kept in the tests as the judge** of the new one, over random histories and every merge fixture we have.
- **Nothing new on disk, no format step, no setting.** A user learns nothing.

## 5. The cures, in order

1. **Each content is read once in one merge.** The smallest change. It takes the system time away.
2. **A pair is replayed over what the pair touches,** and not over a copy of the project: the nodes, their folders and the paths the two operations name. The same replay and the same comparison, on the part that can differ.
   **What must be shown:** that nothing outside that part can change the result. Folders, renames and case-insensitive names are where that can be wrong.
3. **Only if 1 and 2 are not enough: pairs that share nothing are not replayed at all.** The number of pairs still grows with the product of both sides. This one rests on an argument, *two operations
   that share no node and no path always commute*, and the argument is written down and tested before the code. The whole-sequence replay at the end stays in any case.
4. **The memory of a merge with cold caches** follows the history, and not its square.

**The aim, to be confirmed by the design round:** 250 + 250 changed files in a project of 2,000 under 1 second; 1,000 + 1,000 under 3 seconds; peak memory with cold caches under twice the warm one.

## 6. Then, by what is measured at that time

| Candidate | Known today |
|---|---|
| the disk waits of a first pull | about three for each state; 33 s for 2,400 commits on an encrypted disk. First in line, if 0.74.0 does not take it |
| `commit` and `seal` read the object index three and four times | 14 and 24 ms at 1,200 commits; grows with the history |
| Windows reads the object index once for each state it adopts | the cure of 0.72.0 needs a file identity there |
| a history with several newest common blocks takes a proof for each | cured in part by 1 and 2 |
| merges the proof could prove and still defers | an answer that changes; its own design, not a matter of time |
| `diff` of two points holds both; `sync tags` reads the history for each tag; one walk for all retirement points | each needs a measurement first |

**None of these is promised.** What a user does not feel stays on the ROADMAP.

## 7. The controls: each must be able to fail

| Claim | The control |
|---|---|
| no answer changed | old and new code, side by side, over random histories with creates, edits, deletes, renames, mode changes and folders; and over each refusal |
| the cost follows the change | a test counts replays, copies and reads, not time: twice the project, the same count for the same change |
| the pair's part is enough | a pair whose conflict lies only in a parent folder, in a rename's target, or in letter case: found, and red when the part is made too small |
| memory | cold caches at N and 2N |
| nothing else got slower | the first table again, on tmpfs and on a disk, against the release before |

## 8. Not in it

A new command, option or cache file; a background program; any change to what merges or how a conflict is decided; bringing in Git history (RFC 113), which the owner considers later.

## 9. Open

- **What real projects look like.** All of this is made by scripts. Before the scope is proposed, one project that lives in prikk every day should be measured.
- **Whether 1 and 2 are small enough to come earlier.** They need nothing of `remote`, and the time is felt today.

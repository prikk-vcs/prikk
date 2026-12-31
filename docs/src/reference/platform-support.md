# Platforms

What holds on Linux, macOS and Windows, which commands write, and which CI jobs check each platform. Windows' path anchoring is weaker than the other two in one stated way ([Paths on Windows](#paths-on-windows)).

## The boundary

**Repository mutation runs on Linux, macOS and Windows.** Each has a reviewed implementation of what a write needs: opening every path component without following a link, atomic replacement, and durable writes ([Durability](durability-recovery.md#required-filesystem-boundaries)). No other platform has one. There every write is refused at run time with *error: i/o error: repository mutation requires Linux, macOS, or Windows root-scoped filesystem capabilities*, not a build failure or a silent no-op. Writing there is not built.

The commands that only read build and run everywhere. A few write a derived cache, best effort, and none fails when that write fails ([The command set](#the-command-set) names them). Where writes are refused, they run and keep no cache.

| | Linux | macOS | Windows |
|---|---|---|---|
| Open a path to write | each component with no-follow, relative to a directory handle | as Linux | a walk of the path string; a reparse point is refused at each component |
| Open a path to read | each parent component relative to a directory handle, the last with no-follow | as Linux | the parent opened as for a write; the last component opened without following a reparse point |
| Make a file durable | `fsync` | `F_FULLFSYNC` | `FlushFileBuffers` |
| Make a directory entry durable | syncs the directory | syncs the directory | nothing: a documented no-op |
| Ask whether a lock holder's process exists | `kill(pid, 0)` | as Linux | `OpenProcess` and `WaitForSingleObject` |
| Executable bit | observed, where the filesystem keeps it | as Linux | none |

**On a platform other than these three, a read has no anchoring.** A read resolves the whole path in one operating-system call and follows a symlink at any component, the last one too. The stat and the entry-kind check on the last component do not follow it.

**Asking whether a lock holder is running.** `prikk unlock` asks the operating system whether the pid exists. A process the caller may not query counts as existing (`EPERM` on Linux and macOS, access denied on Windows). On Windows, `OpenProcess` failing with an invalid parameter and a handle that is already signaled both mean the process is gone. Pid 0 is the Windows System Idle Process, never a legitimate lock holder: it is rejected before the call, so a lock body with `pid=0` reads as unknown on Windows, as it does on Linux and macOS.

What each platform records about a holder, and the words the check answers with, are in [Locking](concurrency-locking.md#what-the-three-liveness-words-mean). A real check makes the answer better informed; it does not make clearing a lock safe.

## Paths on Windows

Linux and macOS open each path component with `openat(dirfd, name, O_NOFOLLOW)`, so the handle of a component is bound to the object that was checked and the next open is scoped to that handle. **Windows has no equivalent.** No Win32 call takes a directory handle as the root for opening a child by name, so the walk is always a re-walked path string.

Windows opens each component with `FILE_FLAG_OPEN_REPARSE_POINT` and checks the reparse-point attribute, which refuses a symlink or junction already in place. **It does not close the window between checking one component and opening the next.** A concurrent local process that swaps in a reparse point inside that window is not provably defeated on Windows; it is on Linux and macOS. A reparse point planted earlier is caught on every platform. This page is the statement of that gap.

**Anchor replacement.** Renaming a repository's root (or `.prikk`) aside and creating a new directory at its path would send reads and writes, objects and refs included, into the new directory. prikk prevents this between operations. It keeps the handle of each directory it was bound to. A retained handle follows its object across a rename. Each walk asks the handle for its current path, confirms by identity (volume serial number and file index) that the object found there is the one that was bound, and walks on from it. What remains:

- **Replacement between two operations is prevented while a repository is open.** For `.prikk`, the retained handle follows a rename that succeeds, and the command continues against the retained directory. For the worktree root, NTFS refuses the rename outright, because prikk holds a nested handle on `.prikk` inside it.
- **Replacement racing one operation is still possible.** A replacement installed between the identity check and the open that follows it is not excluded. The window is one check-then-open pair, not "any time before the next operation". It is narrowed, not closed, because Windows has no `openat`. A test holds this window open, installs a replacement at the anchor's path and requires a refusal with a message that begins *Windows anchor replaced*. It runs on Windows CI, and with the identity comparison disabled it is the one test that fails.
- **The components between the anchor and the file** are the first window above, unchanged.

**While a command holds a repository open on Windows, no process can rename or move the repository's directory or any directory that contains it, prikk included.** NTFS refuses to rename a directory with an open handle anywhere inside it, and a command keeps one on `.prikk`. The hold lasts one invocation: prikk has no daemon.

**The 64-bit file index is not unique on every filesystem.** Microsoft documents it as not guaranteed unique on ReFS, which Windows 11's Dev Drive uses. This does not weaken the fix. Where the walk goes is decided by the retained handle's current path, which does not use the file index. The identity only confirms that the object found there is the one bound. A collision would have to land on the object the walk reached on its own, so it would not redirect it. The 128-bit file id (`FILE_ID_INFO`) is not used.

## Durability on Windows

Every write operation has a row. "Held" means the operation is durable when it returns.

| Operation | On Windows |
|---|---|
| Append to an existing file, also reporting the offset, or head and body together | **Held.** The offset is the length read from the handle that was opened and validated. Windows has no vectored append: head and body are joined and appended as one write. |
| Append without a sync, then sync the file | **Held once the sync is made.** The caller owes the sync before anything names the record. An append of a cache file syncs at once on Windows. |
| Overwrite in place; truncate; truncate to empty | **Held.** An overwrite writes an existing regular file and syncs it on the same handle. It renames nothing. |
| Create a file exclusively; create a directory | **Held for the content or the directory. The new name is not durably confirmed.** See [Names created on Windows](#names-created-on-windows). |
| Create a lock file or remove a file, without a directory sync | As creating exclusively and removing a file: Windows never synced a directory for either. |
| Remove a file | **Held**, on the condition that every open in the Windows backend requests `FILE_SHARE_DELETE`. That is enforced in one place, not per call site. |
| Remove an empty directory | As removing a file. A directory that holds anything is an error, and a symbolic link is not removed as a directory. |
| Replace a file atomically | **Weaker.** A rename over the destination, with no durability asserted for the rename itself: `MOVEFILE_WRITE_THROUGH`'s same-volume guarantee could not be determined from primary sources. It is used for files written whole and for worktree files; [Durability](durability-recovery.md#wal-replay-and-tail-handling) lists them. State that cannot be rebuilt is written in place, so it does not depend on this row. |
| Set permission bits | **A documented no-op.** NTFS has no execute bit. On Windows a recorded mode is never derived from the filesystem, so a round trip on Linux restores a node's recorded mode whatever this does on Windows. |
| Make a directory entry durable | **A documented no-op.** The documentation of `FlushFileBuffers` covers file, device, pipe and volume handles and says nothing of a directory handle, so there is no contract to implement. A crash between the operation and the entry becoming durable leaves the worktree marker dirty, but only for a crash before the marker is cleared. A power loss after a completed operation is residual (a) below. |

### Names created on Windows

Windows cannot make a new directory entry durable, so a created file or directory keeps its content and may lose its name in a power loss.

**At `init` this is tolerated.** An interrupted `init` has nothing to lose: no history exists yet and `FORMAT` is written last, so an incomplete `init` is detectable and a second run completes it. That argument rests on the order of the writes, not on a durability primitive, so it holds on Windows.

**After `init` the argument does not apply, and a name is created in these cases.** A lock file (its loss after a power loss is a state an error exit already leaves). The recovery log, the commit witness and the archive import's journal, in a repository an older prikk made without them (residuals (b), (c) and (d)). The directories `branch switch` creates, and the `import/` directory of such a repository with its journal. In none of them is the new name durably confirmed on Windows.

### The Windows residuals

**(a) Worktree files after a completed `branch switch` or `checkout`.** A power loss shortly after one can bring back old contents of rewritten files, bring back deleted files or lose created files. Nothing in the repository is damaged. Worktree files keep their atomic replace, because writing a user's file in place would change what hard links and running programs see.

`prikk worktree-status` lists what differs. The way out, in this order: move each file it lists as modified out of the worktree (the moved copy is yours); leave a file it lists as missing; delete a file it lists as untracked that you had deleted on the branch; then run `prikk checkout --patch-materialize --ref <the current branch>`, which writes the branch's files into the paths that are free.

**(b) A repair's first save in a repository an older prikk made without a recovery log** ([Release and Compatibility](release-compatibility.md#what-older-releases-left)). The recovery log is a new name there. A power loss in the same boot as its creation can keep the repair's truncate and lose the log's first appearance, so the bytes that repair removed are not kept. A repository that `init` makes has the log from the start, and a later save appends to an existing name, which is durable.

**(c) The commit witness's first creation in a repository an older prikk made without one.** A lost creation falls back to the classification a session written by an older binary gets.

**(d) The archive import's journal, in a repository an older prikk made without it.** `init` creates `.prikk/import/journal` empty, and an import writes into that file and never creates or removes it, so a repository `init` made has no such residual. In an older repository the first write command creates the file, empty and exclusively; an import is that command when it comes first. A power loss shortly after can bring the repository back without the journal while the objects the import appended to existing containers are kept.

The repository then reads as *no import in progress*, with objects that no ref names. `prikk verify` exits `0`, because such objects are not damage. `prikk doctor --cancel-import <id>` refuses with *no archive import journal is present -- nothing to cancel* and exit `1`, so the return of the containers to their length before the import is lost, and nothing else is. No resume is offered and none is needed: `prikk archive import <archive>` again, with or without `--adopt`, is a fresh import, and an object it carries that is already stored is not written again.

A journal that is not empty and does not read is another case, with its own entry: [Troubleshooting](../guide/troubleshooting.md#error-lock-conflict-the-archive-import-journal-prikkimportjournal-id-id-does-not-read-it-is-why-).

## The command set

Each row is classified from the command's help text and its code. Each read-only row was run on Linux with `.prikk/cache` emptied and wrote nothing under `.prikk/`, except the commands in the second row. A command whose name suggests reading is not evidence; neither is one that suggests "plan" or "preview".

| Class | Commands |
|---|---|
| **Read-only** | `key public`, `key status`, `log`, `status`, `tree`, `show`, `branch` and `branch list`, `tag` and `tag list`, `config get`, `config list`, `format show`, `trust maintainer list`, `trust maintainer check`, `trust author list`, `checkout --plan-only`, `checkout --snapshot-plan`, `checkout --patch-plan`, `checkout --patch-delete-plan`, `merge-evidence`, `merge-plan`, `inverse-plan`, `rollback-preview`, `rollback-draft-verify`, `doctor --recovery-list`, `bundle preview`, `bundle verify`, `archive verify`, `sync compare`, `sync pending`, `sync tags`, `unlock` with no argument (lists the held locks) |
| **Read-only, with a derived cache written best effort** | `verify` and `doctor` with no repair flag write `.prikk/cache/replay-verified-blocks.v1`. `diff` of the current branch against the worktree (no `--from`, no `--to`) writes it too when the worktree differs; with nothing changed it wrote nothing. `worktree-status` writes `.prikk/cache/lifecycle-state.v1`. |
| **Read-only for the repository; write only what you name** | `cat --output <file>`, `extract <directory>` (nothing with `--plan-only`), `bundle export --output`, `archive export <file>`, `sync summary`, `sync have`, `sync build` (each with `--output`), `trust export <file>`, `trust statement` (opens no repository; writes `--out`), `key generate` (writes a seed only with `--out`; needs no repository) |
| **Mutation** | `setup`, `init`, `commit`, `seal`, `mv` (moves the file and declares the rename), `merge`, `rollback-draft` (appends to the active WAL), `checkout --snapshot-materialize`, `checkout --patch-materialize`, `checkout --patch-materialize-delete`, `branch create`, `branch close`, `branch reopen`, `branch switch`, `tag create`, `config set`, `config unset`, `bundle import`, `archive import`, `received adopt`, `format upgrade`, `trust maintainer add`, `trust maintainer rotate`, `trust import`, `trust apply`, `sync accept`, `sync seal`, `sync adopt-tag`, `sync unaccept`, `unlock --lock <path>`, `unlock --pid <pid>` |
| **Mutation, except with `--plan-only` (writes nothing)** | `received remove`, `uncommit`, `ref complete`, `compact`, `trust maintainer remove`, `trust maintainer retire`, `trust author retire`, and the `doctor` repair flags where `--plan-only` is accepted ([Commands: Check and repair](commands/repair.md#the-repairs-doctor-can-make)) |
| **Refused** | `doctor --repair-main-ref` is recognized and always refused; it writes nothing |

## Non-Linux CI conformance

The CI workflow runs on every push and pull request. Its jobs for macOS and Windows use GitHub's `macos-latest` and `windows-latest` runners.

| Job | Runs on | What it checks |
|---|---|---|
| `non-linux-build` | macOS, Windows | `cargo clippy` with warnings denied, and a build of the whole workspace |
| `non-linux-verify` | macOS, Windows | builds prikk and runs `prikk log`, `status`, `verify`, `doctor`, `branch list`, `tag list`, `checkout --plan-only` and `worktree-status --ref heads/docs` against a repository authored on Linux |
| macOS mutation test suite | macOS | `cargo test --workspace --locked --no-fail-fast` |
| Windows mutation test suite | Windows | the same |
| `windows-mutate`, `linux-mutate-reference`, `verify-cross-platform-history` | Windows, then Linux | see below |

The mutation suites run every test that compiles on the platform, not every test of the workspace. A few tests are gated more narrowly, each for a reason, so each platform's count is smaller than Linux's. The gates are these.

- **Linux only: names that are not valid UTF-8.** APFS rejects such a name, and Windows names are UTF-16. The tests are of the WAL path, the lock path, the worktree patch's refusal and the lock listing.
- **Linux and macOS only: FIFOs and POSIX mode bits.** The conformance tests that place a FIFO in a tree, and the one that reads POSIX mode bits back, need POSIX. Windows' no-op for permission bits has its own test.
- **Not Windows: injecting a failure at a directory sync.** Windows has no directory sync to fail. The tests that do it run on macOS.
- **Unix only: creating a symlink.** macOS allows it, and Windows allows it with a privilege.
- **Linux only: tests that need a 1 GiB sparse file, a FIFO or a socket.** These are the incoming-size-bound tests and the declaration tests that name a FIFO or a socket entry.
- **Linux only, marked ignored, run by hand: the measurement tests.** They are in no gate.

The project has no other check of the macOS and Windows backends than these jobs. A green run shows prikk's own failure handling there. It cannot show that the operating system persisted anything, because a CI runner cannot be power-cycled.

**One property no single job can show** is that a repository authored on Linux, mutated on Windows and verified on Linux gives the same block ids and a clean `prikk verify`. `windows-mutate` and `linux-mutate-reference` apply the same edit to a copy of the Linux fixture, with the same signing seeds. `verify-cross-platform-history` runs `prikk verify` on the Windows-mutated repository on Linux and compares the block ids `prikk log` prints with the Linux reference. It checks an edit of an existing file. It does not check the creation of a node: a new node's id is random on every platform.

### What the Windows tests demonstrate

For each durability guarantee: is there a Windows test that was watched to fail when the guarantee was removed?

| Guarantee | Shown on Windows | Why |
|---|---|---|
| Paths resolve from the root, and no component is followed | **Yes** | A directory symlink and a junction are refused by the reparse-point check and, as a backstop, by the check that the entry is a directory, which `std` reports as false for any reparse point. The test requires the error to name the reparse point. |
| Content is replaced atomically | **Yes** | The shared exclusive-creation assertion Linux and macOS use, and a Windows test of replacing existing content. |
| A write is durable when it returns | **Yes** | A test injects a failure at the sync of a truncate and shows the failure is retryable and idempotent. With the failure swallowed it fails. |
| A file is created exclusively | **Yes** | The same shared assertion as Linux and macOS: creating at an occupied path is refused. |
| An existing entry is checked to be a regular file | **No.** No Windows analogue exists. | The Linux and macOS test places a FIFO in the tree. Windows named pipes live in `\\.\pipe\`, which cannot be placed in a directory tree. Reserved device names (`CON`, `NUL`) are refused earlier, when a path is parsed. |
| Opens never block | **No**, for the same reason | |
| Two processes may create the same directory at once | **Yes** | Several threads, held at a barrier, reach the create call together, so at least one meets an existing directory. With the tolerance for it removed, the test fails. |
| A recorded mode is isolated from the filesystem's mode bits | **Yes, as a documented no-op** | NTFS has no execute bit, and on Linux `fchmod` masks the non-permission bits whatever this code does, so a further negative control is not possible. The shared assertion reads POSIX bits and was never given a Windows form. |

## What is not covered here

- **Other platforms have no prebuilt binary.** Prebuilt archives cover Linux `x86_64` and `aarch64`, macOS `aarch64` (`aarch64-apple-darwin`) and Windows `x86_64` (`x86_64-pc-windows-msvc`). Elsewhere, build from source ([Install](../guide/install.md#build-from-source)).
- **`macos-latest` is Apple Silicon** (`aarch64-apple-darwin`) by GitHub's statement, which this repository does not check. `windows-latest` is `x86_64`. Intel macOS and arm64 Windows are not CI-gated, and arm64 Windows is not tested at all. Nothing in the Windows backend depends on the architecture, so this is a gap in the breadth of CI, not a known difference in behavior.
- **A filesystem that cannot keep an executable bit.** FAT and exFAT take a `chmod` and forget it, and show every file with the mode the mount was given (FAT usually `0644`, exFAT `0755`). A command that reads a worktree file's mode asks once, of the filesystem under the worktree, and by what it does, not by its name.
- **How prikk asks.** On Linux it makes an anonymous file (`O_TMPFILE`: no name, nothing written to the directory, so a read-only mount can be asked) and sets it to `0700` and to `0600`. Where that cannot be made, it reads the mode of its own `.prikk/FORMAT`, which it created `0600`. Nothing is stored, so a copy of the repository to another filesystem is asked again.
- **Where the bit is not kept, a mode is unobserved, as on Windows.** `commit` records no permission change and a new file as `100644`. An existing file's recorded mode is carried forward. No reader counts a mode difference and no writer sets one. A real edit is still seen.
- **Read, not measured:** WSL's drives, `ntfs-3g`, macOS FAT and exFAT (the second step only) and network mounts. FAT mounted with `fmask=0177` reads every file as `0600`, as a file prikk made does, so it is told apart only where the anonymous file can be made.
- **The executable bit on Windows, or any platform with no observable POSIX mode.** Authoring never derives a node's recorded mode from such a filesystem. An existing node's recorded mode is carried forward untouched, and a new file is created non-executable, because there is no recorded mode to inherit and no signal to use. An executable file's first creation cannot be authored from such a worktree. That is a missing capability, not data loss: a recorded executable bit is never dropped from sealed history by this difference.
- **Checking out a file whose bytes already match, on such a platform.** The file is recognized as unchanged by its bytes alone and counted under `unchanged files:`, as on Linux. A file that disappears between its bytes being read and its mode being read is a different case and refuses the checkout on every platform.

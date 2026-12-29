# Platform Support

This page is the authoritative current-state reference for which platforms Prikk runs on and,
concretely, which commands are read-only versus repository mutation. It exists because that
boundary had never been enumerated anywhere — DC-71 traced it once, here, so it does not have to be
re-derived from source on demand and cannot drift silently again (a CI job builds every listed
non-Linux target on every change; see [Non-Linux CI conformance](#non-linux-ci-conformance) below).

## The boundary

**Repository *mutation* requires Linux, macOS, or Windows.** `crates/prikk-store`'s anchored
filesystem primitives use no-follow, nonblocking and atomic-rename capabilities (the no-clobber install of an
object file was retired in DC-98: objects are appended to containers) ([durability and crash recovery](./durability-recovery.md)) with a reviewed implementation on each of
those three platforms — `LinuxDurability`, `MacosDurability` (DC-81/DC-82; G3 uses
`fcntl_fullfsync` in place of `fsync`, measured ~180x slower on the GitHub macOS runner), and `WindowsDurability` (DC-87 Stage 2) — and no reviewed equivalent on any other
platform (the ROADMAP's "BSD mutation (FreeBSD, OpenBSD)" is unscheduled;
[DC-37](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-37-REQUIRED-FILESYSTEM-DURABILITY.md),
superseded for Linux/macOS/Windows by DC-87).
Every mutation function's *signature* compiles on every platform; only its *body* has a real
implementor on Linux, macOS, and Windows, and a caller on any other platform receives a clean runtime
error rather than a build failure or a silent no-op.

**What Windows actually guarantees and does not, for path resolution (G1).** This is stated here
rather than left to be discovered, because it is a real difference and not a coverage gap. Anchored
resolution on Linux and macOS opens each path component with `openat(dirfd, name, O_NOFOLLOW)`, so the
handle for a component is bound to the object that was checked — the next open is scoped to that
handle, not to a re-walked path string. **Windows has no equivalent**: no Win32 primitive takes a
directory handle as a resolution root for opening a child by name, so the walk itself is always a
re-walked path string on Windows, by construction.

Windows' actual implementation (`crates/prikk-store/src/foundation/fsutil/anchored/windows.rs`) refuses a reparse
point at each component as it is opened (`FILE_FLAG_OPEN_REPARSE_POINT` plus a post-open attribute
check), which defeats a symlink or junction that is already in place. **It does not close the window
between checking a component and opening the next one.** So a concurrent local process that
substitutes a reparse point mid-walk, timed into that window, is not provably defeated on Windows,
while it is on Linux and macOS. A passive, already-planted reparse point is caught on every platform.
**This mid-walk window is unchanged by anything below** — DC-96 verifies the anchor a walk starts
from, not each intermediate component of the walk itself.

Prikk does not claim otherwise. This gap was accepted, once, on the condition that it be stated rather
than elided ([DC-87's prerequisite ruling](https://github.com/prikk-vcs/prikk/blob/main/rfcs/handoffs/DC-87-windows-mutation/prerequisite-ruling-v1.md), §4.1) — this section is that statement.

**Anchor replacement (DC-96 Windows Anchor Identity).** DC-87 Stage 2's own CI job demonstrated a
second, wider gap: renaming a repository's root (or `.prikk` specifically) aside and creating a fresh
directory at that path redirected both reads and writes — including objects, refs, and the WAL, not
only the worktree — into the impostor, silently, with prikk reporting success. This was not the G1
mid-walk race above; it needed no reparse point at all, and the disclosure as it stood would have led a
reader to conclude it was already defended. It was not.

**Fixed, as prevention, not merely detection.** An earlier version of this fix stored only a path
string plus an identity value and refused on mismatch — detection, and wrong: it could satisfy only
half of each acceptance test, since the tests require operations to keep working correctly against
the *retained* directory after a replacement, not merely refuse
([DC-96](https://github.com/prikk-vcs/prikk/blob/main/rfcs/accepted/DC-96-WINDOWS-ANCHOR-IDENTITY.md), its *Corrected 2026-08-16* paragraph). **`WindowsAuthority`
(`crates/prikk-store/src/foundation/fsutil/anchored/windows_authority.rs`) instead retains the directory handle
it was bound to.** Windows has no `openat`-equivalent to resolve a child by name against that handle,
but a retained handle still follows its object across a rename — `GetFinalPathNameByHandle` returns
its *current* path. Every walk re-derives that current path from the retained handle first, confirms
via identity (`GetFileInformationByHandle`'s `(volume serial number, file index)` pair) that the
object found there is still the one that was bound, and only then walks forward from it. Both Win32
calls go through `prikk-ffi` — `crates/prikk-ffi`, the one workspace crate permitted `unsafe` per
DC-90. These residual properties are stated precisely rather than left to be inferred:

- **Anchor replacement *between* operations: prevented while a repository is open, in two different
  ways.** For `.prikk` (`repository_mutation`), the retained handle follows a rename that does
  succeed, and the command continues correctly against the retained directory rather than merely refusing (the CI job
  demonstrated the rename). For the worktree root (`worktree_mutation`), the outcome is
  stronger still: **NTFS refuses the rename outright**, because `RepositoryLayout` retains a nested
  handle on `.prikk` inside it — see the next paragraph for what this means operationally.
- **Anchor replacement racing a *single* operation** — swapped between the post-open identity check
  and the open that immediately follows it — **is still possible.** The window is narrowed from "any
  time before the next operation" to one check-then-open pair; it is not closed, because Windows still
  offers no `openat`-equivalent to close it by construction the way Linux and macOS do. DC-99 Stage 2
  found the confirmation step guarding this window unexercised by any test: a negative control
  neutralized `WindowsAuthority::verified_anchor_path`'s identity comparison and the full suite stayed
  green, 936/936, identical to the unmodified branch — neither DC-96 acceptance test constructs the
  narrow race this comparison exists for. **RFC 106 built the failpoint barrier this needed
  (`TestBarrier::AnchorVerification`, mirroring DC-98's `wait_at_directory_create`) and constructed
  the race directly**: a test holds the window open, installs a replacement at the anchor's own path,
  and confirms the operation is refused with the specific "Windows anchor replaced" diagnostic —
  passing on real Windows CI (run `32002318009`). Repeating DC-99's negative control against this new
  test reproduced the same failure shape deliberately: with the comparison neutralized, that one test
  failed and was the only failure in the suite (run `32002319494`). **The comparison has a
  control that depends on it.**
- **Intermediate path components are unchanged** — this is exactly the G1 mid-walk window above, and
  DC-96 does not touch it.

**One more property, user-facing rather than adversarial: while a prikk command holds a repository
open on Windows, that repository's directory — and any directory containing it — cannot be renamed or
moved by any process, prikk included.** NTFS refuses to rename a directory that contains an open
handle anywhere within it, unconditionally, and prikk retains one on `.prikk` for the duration of a
command (`RepositoryLayout::init`/`open`, `crates/prikk-store/src/foundation/fsutil/anchored/
windows_authority.rs`). This is not a bug report waiting to happen; it is the mechanism above,
observed from the other side. It is bounded to a single command's execution — `prikk` has no daemon —
so the window is as long as one invocation takes, not a whole working session.

**The 64-bit file index is not reliable on every filesystem — identity is the secondary check, not
the sole mechanism, which is why this does not weaken the fix.** Per Microsoft's own documentation
for `BY_HANDLE_FILE_INFORMATION` (`nFileIndexHigh`/`nFileIndexLow`): *"The ReFS file system... includes
128-bit file identifiers... The 64-bit identifier [`nFileIndexHigh`/`nFileIndexLow`] is not guaranteed
to be unique on ReFS"* — ReFS callers needing a reliable id are directed to `GetFileInformationByHandleEx`
with `FileIdInfo` instead. Windows 11's Dev Drive, Microsoft's own recommended location for source
repositories, is ReFS. This matters less than it would have under the detection-only design: the
primary mechanism here is the retained handle following the renamed object via
`GetFinalPathNameByHandle`, which does not depend on the file index at all; identity is only the
confirmation that what was found at the re-derived path is the same object, not what determines where
the walk goes. A coincidental file-index collision on ReFS would need to land on the object the walk
already, independently, arrived at correctly — not redirect it. `FILE_ID_INFO` is not used here; a
stronger per-filesystem guarantee would be its own design question.

### The `DurabilityContract` methods on Windows

Every method of the `DurabilityContract` trait has a row below.

| Method | Windows guarantee |
|---|---|
| `durable_append` | **Held.** Content durability on an existing name is what Windows provides. |
| `durable_append_reporting_offset` | **Held**, as `durable_append`: the same open, validated the same way. The offset is the length read from that handle (`windows.rs`, `durable_append_reporting_offset`). |
| `durable_overwrite` | **Held.** An in-place write to an existing regular file, synced on the same handle (`windows.rs`, `durable_overwrite`); it renames nothing, so the `atomic_replace` row does not apply (RFC 168 §3.3). |
| `durable_truncate` / `durable_truncate_to_empty` | **Held.** |
| `create_exclusive` | **Held for the content; the new name is not durably confirmed.** At `init` that is the exemption below. It is reached after `init` too (see below the table). |
| `ensure_directory` | **Held for the directory; the new name is not durably confirmed**, as `create_exclusive`. |
| `remove_if_present` | **Held**, conditional on every open in the Windows backend requesting `FILE_SHARE_DELETE` — enforced in one place ([`open_no_follow`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/foundation/fsutil/anchored/windows.rs)), not per call site. |
| `atomic_replace` | **Weaker.** `std::fs::rename` over the destination, with no durability lever asserted for the rename itself (`MOVEFILE_WRITE_THROUGH`'s same-volume guarantee was investigated to three independent primary sources and found genuinely undeterminable). Its remaining callers are the four rebuildable caches and the worktree file writes. Repository state that cannot be rebuilt is written in place, not renamed (RFC 168 §3.3), so it does not depend on this row. |
| `set_permission_bits` | **Vacuous — a documented no-op.** NTFS has no POSIX execute bit; prikk's own recorded mode is never derived from the filesystem, so a round-trip checkout on Linux restores the node's recorded mode faithfully regardless of what this method does on Windows. |
| `remove_empty_directory_if_present` | **As `remove_if_present`:** `remove_dir`, so a directory that holds anything is an error and a symbolic link is not removed as a directory (`windows.rs`). |
| `durable_append_pair_reporting_offset` | **Held**, as `durable_append`. Windows has no vectored append: the default concatenates head and body and appends them as one write (`contract.rs`). |
| `append_without_sync` | **Held, and stronger than asked.** Windows has no override, so the default `durable_append` runs and syncs a file that a cache append would leave unsynced elsewhere. |
| `append_pair_reporting_offset_without_sync` | **Held once its wait is made.** The same open and validation as `durable_append`, the offset read from that handle, head and body concatenated and appended as one write, and nothing synced: the caller owes `sync_appended_file` before anything names the record. |
| `sync_appended_file` | **Held.** It opens the existing regular file again and syncs it: when it returns, every byte appended to that file before the call is durable. |
| `create_exclusive_without_directory_sync` / `remove_if_present_without_sync` | **As `create_exclusive` / `remove_if_present`.** For a lock file; Windows never synced a directory for either, so the default is already what they ask (`contract.rs`). |
| `durable_directory_entry` | **Vacuous — a documented no-op.** `FlushFileBuffers`'s own documentation covers file, communications-device, named-pipe, and volume handles and says nothing about a directory handle — there is no contract to implement against. The argument that a crash between this call and the entry becoming durable leaves the worktree marker dirty holds only for a crash before the marker clear. A power loss after a completed operation is residual (a) below, not covered by the marker. |

**Windows residuals of RFC 168 (accepted by the owner), each by name.**

- **(a) Worktree files after a completed switch or checkout.** On Windows, a power loss shortly after a completed `branch switch` or `checkout` can bring back old contents of rewritten files, bring back deleted files, or lose created files. Nothing in the repository is damaged. Worktree files keep their atomic replace (RFC 168 §3.4): writing a user's file in place would change what hard links and running programs see. `prikk worktree-status` lists what differs. The way out, in this order: move each file it lists as modified out of the worktree (the moved copy is yours); leave a file it lists as missing; delete a file it lists as untracked that you had deleted on the branch; then run `prikk checkout --patch-materialize --ref <the current branch>`, which writes the branch's files into the paths now free.
- **(b) A repair's first save in a repository an older prikk made without a recovery log** ([what older releases left](release-compatibility.md#what-older-releases-left)). The recovery log is a new name there. On Windows, a power loss in the same boot as its creation can keep the repair's truncate and lose the log's first appearance, so the bytes that repair removed are not kept. A repository the current `init` makes has the log from the start, and a later save appends to an existing name, which is durable.
- **(c) The commit witness's first creation in a repository an older prikk made without one.** A lost creation falls back to RFC 166 rule 3, the classification a session written by an older binary gets.
- **(d) The archive import's journal, in a repository an older prikk made without it** (0.70.0; the same class as (b) and (c); the owner accepted it on 2026-12-22, for a repository an older prikk made and until the first write command has created the file). `init` creates `.prikk/import/journal` empty, and the import writes into that file and never removes or creates it, so **a repository 0.70.0 makes does not have this residual**, and no import after a repository's first depends on a new name (until 0.70.0 every import removed the empty journal the last one left and created another, so the exposure was every import's). In a repository an older prikk made without the file, the first write command creates it, empty, exclusively, as (b) does for the recovery log (`ensure_write_state`; an import is that command when it is the first), and the residual lasts until then. It is a new name, so on Windows a power loss shortly after it was created can bring the repository back **without the journal** while the objects the import appended to existing containers are kept. A lost creation then falls back to the classification the repository would have had if the journal had never been made: *no import is in progress*, with objects in the containers that no ref names. **For a resume:** none is offered, and none is needed; `prikk archive import <archive> --adopt` again (or without `--adopt`) is a fresh import, each object it carries that is already stored is not written again, and it ends as an import does. **For `prikk doctor --cancel-import`:** it refuses (*no archive import journal is present -- nothing to cancel*), so the return of the containers to their length before the import is lost; nothing else is, and `prikk verify` is `0` (objects no ref names are not damage). Run on Linux with the journal removed from a killed import by `tests/archive_and_bundle/s4b_a_lost_import_journal_creation.rs`.

  **A journal that was cut short** (0.70.0; a full disk or a quota cut the write short, measured on Linux with a file-size limit; a damaged file reads the same): a journal write that fails is put back to empty before the error is returned, so a full disk leaves no import begun. A journal that is **not empty and does not read** (too short, a checksum that does not match, another magic) refuses every writer and every import in one sentence that names `prikk doctor --cancel-import <id>`, the id being the first 16 hex characters of the SHA-256 of its bytes. That command saves the journal's bytes to the recovery log, empties the journal and removes nothing else, because nothing can say what the import wrote; `prikk verify` and `prikk doctor` then name what is left (where the import had published a ref's pointer ahead of its log, `verify` names `prikk ref complete`, which needs a maintainer key adopted here, and a repository without one needs a `--with-ref-log` bundle that carries the record), and the same import runs again. A journal of a newer version is not this: it refuses, naming that prikk.

**`promote` and `publish_immutable` retired (DC-98 Stage 1).** Both rows above are gone, not merely
weakened. `promote` (no named guarantee of its own, orphaned by RFC 102 Stage 4's ref-pointer
rewire) and `publish_immutable` (G5, race-safe no-clobber publication) both had zero production
callers left; the ruling that had kept `publish_immutable` ([RFC 102's design](https://github.com/prikk-vcs/prikk/blob/main/rfcs/handoffs/102-container-based-durability/design-v1.md), §12.3) named its own
discharge condition — Stages 4-5 shipping and showing no loose-file use remained — which DC-98's
RFC confirmed. Every method of `DurabilityContract` is covered by the table above.

**The `init`-time exemption.** `create_exclusive` and `ensure_directory` create names, and Windows
cannot make a new directory entry durable. Both are reached at `init`. This is tolerated
because an interrupted `init` has nothing to lose — no user history exists yet, and `FORMAT` is written
last — so an incomplete `init` is detectable and a re-run completes it idempotently. That argument
depends on ordering, not on a durability primitive, so it holds on Windows unchanged.

**Both are also reached after `init`**, where that argument does not apply, for example by the creation of a lock file (a name whose loss after a power
loss is a state an error exit already leaves), of the recovery log, of the commit witness and of the archive import's journal in a repository
made before they existed (residuals (b), (c) and (d) above), and the directories `branch switch` creates (and the `import/` directory of a repository an older prikk made, with its journal). The new name is not durably
confirmed on Windows in any of them (`create_new_file_required`, `create_lock_file_required` and `ensure_directory_required` callers in
`crates/prikk-store/src`).

**DC-76's negative controls, per guarantee, on Windows (DC-97; G5 retired in DC-98).** Stage 2
shipped with none of DC-76's original nine demonstrated there; DC-97 classified each individually
rather than leaving one blanket statement, since the honest answer differs guarantee by guarantee.
G5 (race-safe no-clobber publication) is not one of them: it was
retired in DC-98 along with `publish_immutable`, its only method, once both had zero production
callers left. Eight guarantees remain:

| Guarantee | Windows control | Why |
|---|---|---|
| G1 (root-anchored, no-follow) | **Yes** — `windows::tests::a_reparse_point_substituted_for_a_directory_component_is_refused` | Substantiated by a negative control watched to fail, not merely reasoned about: the test's original bare `is_err()` did not distinguish which of `validate_directory_not_reparse_point`'s two checks fired, so it passed even with the first check (`is_reparse_point`) disabled — a directory symlink's no-follow handle independently reports `is_dir=false`, so the second check (`!metadata.is_dir()`) caught it too. A follow-up probe found the same is true for a junction (mount-point reparse point): its no-follow attributes do carry `FILE_ATTRIBUTE_REPARSE_POINT`, but `is_dir()` still reports `false`, because `std`'s `FileType::is_dir` excludes reparse points by construction on Windows for any reparse tag. So check 2 is not incidental coverage of one reparse-point shape, it is a `std`-semantic backstop for all of them — and check 1 is not dead code either: it is insurance against that `std` semantic ever changing, since if `is_dir()` ever stopped excluding reparse points, check 1 would become the sole defense. The assertion was tightened to require the error name the reparse point specifically (check 1's own message), not merely occur for any reason; watched to pass against real production code and fail with `is_reparse_point` stubbed out, both observed on CI, not assumed |
| G2 (atomic content replacement) | **Yes** — `conformance::create_exclusive_refuses_an_already_occupied_path`'s sibling shape, `atomic_replace_overwrites_existing_content` | Same shared-assertion shape Linux/macOS use for the exclusive-creation case; the replace case is `windows::tests`' own test |
| G3 (durable-after-return) | **Yes** — `windows::tests::durable_truncate_sync_failure_is_retryable_and_idempotent` | DC-98 wired the failpoint injection mechanism into `windows.rs` (nine boundaries, `DurabilityContract` methods carrying one to two calls each) — this control specifically injects at `durable_truncate`'s sync boundary, satisfying the RFC's own named minimum bar. Watched to pass against real production code and fail with `required_file_sync` swallowed, both observed on CI (run `31983187612`), not assumed |
| G4 (exclusive creation) | **Yes** — `conformance::create_exclusive_refuses_an_already_occupied_path`, `&WindowsDurability` | Same shared assertion body Linux/macOS use — no Windows-specific test needed, the file's own architecture already covers a new platform |
| G6 (regular-file validation) | **No — no Windows analogue exists**, not merely unbuilt | Linux/macOS evidence uses a FIFO, an ordinary-path filesystem object with no Windows equivalent reachable the same way: Windows named pipes live in a separate `\\.\pipe\` namespace, not placeable inside an anchored directory tree. Windows' own reserved-device-name special files (`CON`, `NUL`, …) are already refused one layer up, at `RepoPath::parse`, before ever reaching this guarantee's own code path |
| G7 (non-blocking opens) | **No**, same reason as G6 | |
| G8 (concurrent-safe directory creation) | **Yes** — `windows::tests::concurrent_required_directory_creation_is_idempotent` | `windows::tests::ensure_directory_is_idempotent_under_a_concurrent_creator_shape` (still present) only calls the same operation twice sequentially in one thread — idempotency, not a proven race. This is the real control: eight threads barrier-synchronized (`set_directory_create_barrier_for_test`, the same mechanism Linux/macOS's own G8 control uses) to reach `ensure_directory_component_no_follow`'s create syscall together, so at least one is guaranteed to observe `AlreadyExists`. The guarantee under test is that arm's tolerance, not the barrier itself — confirmed by removing the tolerance arm and watching the concurrent test fail while the barrier stayed in place (CI run `31985261745`), isolating the property from the synchronization scaffolding that makes it observable |
| G9 (mode-bit isolation) | **Yes, as a documented no-op** — `windows::tests::set_permission_bits_is_a_documented_noop` | Two independent reasons this is not negatively controllable further, not one: NTFS has no execute bit to mask (Windows), and `fchmod` already masks non-permission bits at the kernel level regardless of what this code does (Linux) — `conformance.rs`'s own shared assertion function reads back POSIX mode bits and so was never given a Windows wrapper; the no-op's own, differently-shaped test is the right coverage instead |

Reported rather than silently left implicit, per DC-76's own precedent (two of its original nine also
could not be cleanly demonstrated on the platforms it shipped on, and were reported rather than
dropped).

**On a platform other than Linux, macOS and Windows, the read path has no anchoring at all.** There, where mutation is refused (`PathOnlyReader`,
`crates/prikk-store/src/foundation/fsutil/anchored/read.rs`), a read resolves a whole path in one operating-system call, so a symlink at an
intermediate component is followed — there is no component-by-component walk. `read_file_if_exists` and `read_file_range_if_exists` also follow a symlink at the
*final* component, where the stat and the entry-kind check use `symlink_metadata`. No prebuilt binary is for such a platform (see below). On
Windows the reads are `WindowsReader`'s: the parent opened as for a write, the final component opened without following a reparse point.

**`prikk unlock`'s liveness check has a real primitive on all three platforms (DC-99 Stage
1), and asks about the holder, not just the pid** — the same shape as
`set_permission_bits`/`durable_directory_entry` above, outside the `DurabilityContract` table because
it lives in a different module (`crates/prikk-store/src/lock_holder.rs`, listed by `unlock.rs`). Linux
and macOS ask whether the pid exists with `kill(pid, 0)` via `rustix::process::test_kill_process`;
Windows uses `OpenProcess`/`WaitForSingleObject` (`prikk_ffi::process_liveness`) — `OpenProcess`
failing with `ERROR_INVALID_PARAMETER` and a successfully-opened handle's `WaitForSingleObject`
reporting it signaled both mean the process is gone; `ERROR_ACCESS_DENIED` on open means it exists but
this caller cannot query it further, the same reasoning Linux/macOS's `EPERM` branch applies. The
start time that makes "the same process" checkable comes from `/proc/<pid>/stat` on Linux (a plain
file read; the boot id, PID and time namespaces and `/etc/machine-id` likewise), `proc_pidinfo` on macOS
(`prikk_ffi::process_start_time`, `libc`; machine identity from `gethostuuid`, `prikk_ffi::machine_uuid`) and
`GetProcessTimes` on Windows (`prikk_ffi::process_start_time`; machine identity from the registry's
`MachineGuid`, `prikk_ffi::machine_guid`, `windows-sys` feature `Win32_System_Registry`). What each platform records, and the three words the check answers
with, are defined once in [Concurrency and locking](./concurrency-locking.md#what-the-three-liveness-words-mean).
The advisory contract is unchanged: a real primitive makes the answer better informed, it does not
make clearing safe. One platform-specific guard: PID 0 names the Windows System Idle Process, a real
but never lock-file-legitimate PID, and is rejected before the OS call so a malformed `pid=0` lock
body produces `Unknown` on Windows the same way `rustix::process::Pid::from_raw(0)` makes it
produce `Unknown` on Linux/macOS.

**Read-only commands build and run everywhere.** Three of them write a derived cache, best effort: `verify` and plain
`doctor` write `.prikk/cache/replay-verified-blocks.v1`, and `worktree-status` writes `.prikk/cache/lifecycle-state.v1`, each
through `write_file_atomically`, and none fails when that write fails (`verified_blocks::write_record` keeps only whether it
worked; the lifecycle cache's `persist` discards the result). Where mutation is not supported, every write returns
*repository mutation requires Linux, macOS, or Windows root-scoped filesystem capabilities*, so there these three run and keep
no cache. Measured on Linux with `.prikk/cache` emptied before each run: those three wrote their cache, and `key status`, `log`,
`status`, `diff`, `cat`, `tree`, `show`, `doctor --recovery-list`, `checkout --plan-only`, `--patch-plan` and
`--patch-delete-plan`, `merge-evidence`, `merge-plan`, `inverse-plan`, `rollback-preview`, `branch list`, `tag list`, `format
show`, `trust maintainer list`, `sync pending`, `unlock` and `config get` wrote nothing under `.prikk/`. The mutation set in
`crates/prikk-store/src/foundation/fsutil` is (`ensure_root`,
`write_file_atomically`, `write_worktree_file_atomically`, `append_file_required`, `append_cache_file`,
`append_file_reporting_offset_required`, `append_file_pair_reporting_offset_required`, `append_file_pair_reporting_offset_unsynced`, `sync_appended_file_required`, `overwrite_in_place_required`,
`rewrite_in_place_or_create_required`, `truncate_existing_file_required`, `truncate_file_empty_required`,
`set_regular_file_mode_required`, `create_new_file_required`, `create_lock_file_required`,
`remove_file_required`/`remove_file_if_present_required`/`remove_worktree_file_required`/`remove_lock_file_best_effort`,
`remove_empty_directory_if_present_required`, `ensure_directory_required`, `sync_directory_required`; `promote_file_required` and
`publish_immutable_file` were retired in DC-98); a command's name suggesting it reads is not evidence.

## The command set

This table is derived from each command's help text and module documentation; which rows were traced is said under it. No
test checks it.

| Command | Boundary |
|---|---|
| `key generate` | Writes a new seed file only with `--out`; needs no repository |
| `key public` / `key status` | Read-only (`key status` signs nothing) |
| `setup` | **Mutation** (`init`, key files, trust) |
| `verify` | Read-only, except the replay-verified cache, written best effort (above) |
| `log` | Read-only |
| `status` | Read-only |
| `diff` | Read-only (writes nothing) |
| `cat` | Read-only; writes only the file named by `--output` |
| `extract` | Read-only for the repository; writes only the new directory it is given, and nothing with `--plan-only` |
| `tree` | Read-only |
| `show` | Read-only |
| `doctor` (no repair flags) | Read-only, except the replay-verified cache, written best effort (above) |
| `doctor --recovery-list` | Read-only |
| `doctor --repair-wal-tail`, `--repair-index`, `--repair-pointer-index-tail`, `--repair-tails`, `--rebuild-pointer-index`, `--rebuild-caches`, `--remove-stale-temps`, `--remove-ref-candidates`, `--unaccept-all`, `--discard-damaged-commits`, `--restore-queue-target`, `--recovery-restore`, `--recovery-clear`, `--cancel-import` | **Mutation**, except with `--plan-only` (every one but `--repair-wal-tail`, `--repair-index` and `--repair-pointer-index-tail` takes it), which writes nothing |
| `doctor --repair-main-ref` | Recognized and always refused; writes nothing |
| `checkout --plan-only` | Read-only |
| `checkout --snapshot-plan` | Read-only |
| `checkout --snapshot-materialize` | **Mutation** (writes the worktree) |
| `checkout --patch-plan` | Read-only |
| `checkout --patch-materialize` | **Mutation** (writes the worktree) |
| `checkout --patch-delete-plan` | Read-only |
| `checkout --patch-materialize-delete` | **Mutation** (writes and deletes worktree files) |
| `merge-evidence` | Read-only |
| `merge-plan` | Read-only |
| `merge` | **Mutation** (seals the merge) |
| `inverse-plan` | Read-only |
| `rollback-preview` | Read-only |
| `rollback-draft` | **Mutation** (appends to the active WAL) |
| `rollback-draft-verify` | Read-only |
| `worktree-status` | Read-only, except the lifecycle-state cache, written best effort (above) |
| `branch` / `branch list` | Read-only |
| `branch create` / `branch close` / `branch reopen` / `branch switch` | **Mutation** (`switch` writes the worktree) |
| `tag` / `tag list` | Read-only |
| `tag create` | **Mutation** |
| `mv` | **Mutation** (moves the file and declares the rename) |
| `config get` / `config list` | Read-only |
| `config set` / `config unset` | **Mutation** (writes the repository's config file) |
| `bundle preview` / `bundle verify` | Read-only (writes nothing) |
| `bundle export` | Read-only for the repository; writes only the file named by `--output` |
| `bundle import` | **Mutation** |
| `archive verify` | Read-only |
| `archive export` | Read-only for the repository; writes only the file it is given |
| `archive import` | **Mutation** |
| `received remove` | **Mutation**, except with `--plan-only` (writes nothing) |
| `uncommit` | **Mutation**, except with `--plan-only` (writes nothing) |
| `format show` | Read-only |
| `trust maintainer add` / `remove` / `retire` / `rotate` | **Mutation**, except `remove` and `retire` with `--plan-only` (writes nothing) |
| `trust maintainer list` / `check` | Read-only |
| `trust author list` | Read-only |
| `trust author retire` | **Mutation**, except with `--plan-only` (writes nothing) |
| `trust statement` | Opens no repository; writes only the file named by `--out` |
| `trust export` | Read-only for the repository; writes only the file it is given |
| `trust import` / `trust apply` | **Mutation** |
| `sync summary` / `sync have` / `sync build` | Read-only for the repository; writes only the file named by `--output` |
| `sync compare` / `sync pending` / `sync tags` | Read-only |
| `sync accept` / `sync seal` / `sync adopt-tag` / `sync unaccept` | **Mutation** |
| `unlock` (no arguments) | Read-only; lists held locks |
| `unlock --lock <path>` | **Mutation** (clears one lock) |
| `unlock --pid <pid>` | **Mutation** (clears every lock one stopped process left) |
| `ref complete` | **Mutation**, except with `--plan-only` (writes nothing) |
| `format upgrade` | **Mutation** (rewrites the repository format in place) |
| `compact` | **Mutation**, except with `--plan-only` (writes nothing) |
| `init` | **Mutation** (creates `.prikk/`) |
| `commit` | **Mutation** |
| `seal` | **Mutation** |

The rows the next sentence does not name were traced 2026-08-04 (DC-71) by following each command's implementation to
whichever of the mutation functions above it does or does not reach, including transitively —
`rollback-draft`, for instance, calls no mutation primitive directly in its own file, but reaches one
through `Wal::append_patch`; that trace did not count the best-effort cache writes above. The rows classified 2026-10-07 (the `doctor` repair rows, `key`, `setup`, `diff`,
`cat`, `tree`, `show`, `merge`, `mv`, `config`, `bundle`, `branch switch`, `trust maintainer`, `sync`,
`unlock`, `ref complete`, `format upgrade`, `compact`) are classified from each command's help text in
`crates/prikk-cli/src/commands.rs` and its module doc, and were not traced through call graphs. The rows for `archive`, `received remove`, `uncommit`, `format show`, `branch reopen`, `extract`, `sync unaccept`, `trust` beyond `maintainer add`/`remove`, and the
more `doctor` flags are classified the same way; each read-only row was also run on Linux with `.prikk/cache` emptied, and wrote nothing under `.prikk/`.
A name suggesting "plan" or "preview" is a hint, not proof.

## Non-Linux CI conformance

`.github/workflows/ci.yml`'s `non-linux-build` and `non-linux-verify` jobs run on GitHub's native
`windows-latest` and `macos-latest` runners on every push and pull request, so a regression in this
boundary — the exact defect DC-71 fixed, which shipped undetected because nothing built a non-Linux
target — fails CI immediately rather than being found by a user or the next trial build.
`non-linux-verify` additionally runs the full read-only command set, including `worktree-status`
(RFC 122), against a fixture repository authored on Linux, so this is a demonstrated property, not
merely a successful compile.

**The macOS mutation test suite and Windows mutation test suite CI jobs** (DC-81, DC-87 Stage 2) run
the suite that compiles there natively on `macos-latest` and `windows-latest` — not every test in the
workspace: a few are gated more narrowly than the platform, each for a named reason, so each platform's own
count is smaller than `stable`'s. The gates that remain, by name:

- **Linux only, by necessity: invalid-UTF-8 names.** A directory or file name containing a byte that is not valid
  UTF-8 cannot be created on macOS (APFS rejects it, `EILSEQ`), and Windows names are UTF-16, so the byte sequence
  cannot be constructed there. Tests: `wal/tests.rs` (`wal_for_layout_produces_byte_exact_paths_for_a_non_utf8_session_name`),
  `lock/tests.rs` (`active_lock_acquires_a_byte_exact_path_for_a_non_utf8_session_name`), and
  `commit_boundary/worktree_patch/tests.rs` (`non_utf8_worktree_path_fails_closed`), and `unlock/tests.rs`
  (`list_held_locks_reports_a_lock_under_a_non_utf8_session_name`).
- **The `fsutil/tests/conformance.rs` suite is not Linux-only.** DC-81 (macOS) and
  DC-97 (Windows) already ported it: of the four conformance assertions, three (`create_exclusive_refuses_an_
  already_occupied_path`, `durable_directory_entry_accepts_the_named_files_own_path`, and the pre-existing
  guarantees G1/G2/G5/G8) run on all three platforms, and the macOS/Windows mutation CI jobs already run the full
  workspace suite (`cargo test --workspace --locked --no-fail-fast`), not a narrowed one. **G9 is the one genuine exception**
  (`set_permission_bits_masks_file_type_bits_out_of_a_recorded_mode`, Linux and macOS only): it reads back POSIX
  mode bits (`PermissionsExt::mode`), which do not exist on Windows, so it cannot be reused unchanged there —
  Windows' own no-op shape is covered separately (`windows::tests::set_permission_bits_is_a_documented_noop`),
  documented in `conformance.rs`'s own coverage-map comment. G6/G7 (`append_and_truncate_reject_fifo_without_
  blocking`, `read_rejects_fifo_content_despite_the_os_permitting_the_open`) are Linux-and-macOS by necessity too
  (FIFOs are POSIX-specified, DC-81), already covered by the directory-sync bullet's own reasoning below.
- **Not windows (macOS and Linux), by necessity: a directory-sync injection point.** A directory fsync is a
  failpoint only where a directory can be synced (Linux, macOS), and Windows has no such operation. The tests that
  inject one are gated `not(windows)` (or, for the `caller_tests` module as a whole, the equivalent
  `any(target_os = "linux", target_os = "macos")`) and run on macOS: among them the lock, active-metadata and
  patch-checkout retry tests. An append never creates a name, so it syncs only the file (RFC 102 §3) — the WAL,
  trust and refs tests inject their `RequiredFileSync` point elsewhere on the same call path, not on an append.
- **Unix (macOS and Linux), by necessity: symlink creation.** `a_symlinked_witness_path_refuses_the_same_way_every_other_session_file_does`
  creates a symlink, which macOS allows and Windows allows only with a privilege.
- **The snapshot test that removes a file between stat and read**
  (`snapshot/tests.rs`'s `a_file_removed_mid_entry_is_refused_not_reported_unchanged`, using `worktree::
  before_stat_for_test`). Named from source: both the seam and the test are a plain thread-local closure and
  `std::fs::remove_file` — nothing unix-only, unlike the seam above it in the same file
  (`between_plan_and_write_for_test`, genuinely gated to match `patch_checkout`'s own Linux-only tests, DC-71),
  and it runs on all three platforms.
- **Linux only, as written: individual tests gated `cfg(target_os = "linux")` inside suites that run elsewhere.**
  In `crates/prikk-cli/tests/verify_and_doctor/rfc158_incoming_bound.rs` the `control1_*` tests (bundle import,
  preview and verify; sync compare, build and accept; each on a sparse 1 GiB file), the `control3_*` tests (a FIFO) and the helpers they use are gated. In
  `crates/prikk-cli/tests/rfc147_declaration_resolution.rs` these are gated: `a_rename_reports_a_mode_change`,
  `worktree_status_returns_with_a_fifo_at_the_destination`, the FIFO and socket fixture helpers, and the FIFO and socket rows of the table of entry kinds.
  Neither file records the reason for the gate at the gate itself.
- **Linux only, and `#[ignore]`d: measurement units, run by hand.** `crates/prikk-cli/tests/append_length_io.rs`
  (file-level `#![cfg(target_os = "linux")]`; its two `#[ignore]` units, M1 and M2, are measurements) and the G2
  table in `crates/prikk-cli/tests/hostile_lengths.rs` (`hostile_lengths_g2_table`, `#[ignore]`).
  They run only with `--ignored`, so they are not part of the platform gates above.

Neither developer nor architect can run either platform locally as part of this project's own environment, so the
CI job existing and being green *is* the verification for each backend, not a supplement to one done elsewhere.

**`windows-mutate` → `linux-mutate-reference` → `verify-cross-platform-history`** (DC-87 Stage 2
criterion 7) close the one property none of the jobs above can: that repository *authored on Linux,
mutated on Windows, and verified on Linux* produces identical object ids and a clean `verify`. The
Linux-built fixture is mutated identically on both platforms with the same deterministic signing seeds
`fixture` already uses; the Windows-mutated repository is then handed to a Linux job, which runs
`prikk verify` against it directly and diffs its recorded object ids against the independently-computed
Linux reference. Every other job in this workflow is one platform verifying itself — this is the only
one where a different platform checks Windows' output.

## What is not covered here

- **Other platforms have no prebuilt binary.** Prebuilt archives cover four targets: Linux `x86_64` and
  `aarch64`, macOS `aarch64` (`aarch64-apple-darwin`), and Windows `x86_64` (`x86_64-pc-windows-msvc`)
  (`.github/workflows/release-build.yml`, the `build` job's matrix). Anywhere else, build from source (`cargo build`/`cargo install`);
  see [install](../guide/install.md#build-from-source).
- **DC-76's negative controls are only partly demonstrated on Windows, for the eight guarantees
  that remain (G5 retired in DC-98)** — see "The `DurabilityContract` methods on Windows"
  above for the per-guarantee table and reasons. G1, G2, G3, G4, G8, and G9 are demonstrated; only
  G6 and G7 are not, and both for the same reason — no Windows analogue exists to demonstrate at
  all (Windows named pipes live in a separate `\\.\pipe\` namespace, not reachable the way a FIFO
  is on Linux/macOS), unrelated to the failpoint injection mechanism DC-98 wired for the other six.
- **`macos-latest` is Apple Silicon (`aarch64-apple-darwin`), not x86_64** — GitHub's default since
  the macOS 14 runner image (GitHub's statement, not checked from this repository; `ci.yml` and `release-build.yml` say `macos-latest`). `windows-latest` is x86_64. Neither the x86_64 macOS nor the arm64
  Windows variant is separately CI-gated, and Windows arm64 is untested entirely; nothing in the
  Windows backend is architecture-specific (it is `#[cfg(target_os = ...)]`, not
  target-triple-specific), so this is a coverage gap in CI breadth, not a known or suspected
  difference in behavior.
- **A filesystem that cannot keep an executable bit:** FAT and exFAT take a `chmod` and forget it, and show every file with the mode the
  mount was given (FAT usually `0644`, exFAT `0755`). prikk asks once per command, of the filesystem under the repository's root and by what it
  does and not by its name, whether a bit set is a bit read back: on Linux by setting an anonymous file (`O_TMPFILE`: no name, nothing written to
  the directory, so a read-only mount can be asked) to `0700` and to `0600`; where that cannot be made, by the mode its own `.prikk/FORMAT`
  (created `0600`) reads back as. Nothing is stored, so a copy of the repository to another filesystem is asked again. Where the bit is not kept, **a
  mode is unobserved, exactly as on Windows (the next entry)**: `commit` records no permission change and a new file `100644`, an existing file's
  recorded mode is carried forward, no reader counts a mode difference, and no writer sets one. A real edit is still seen. **Read, not
  measured:** WSL's drives, `ntfs-3g`, macOS FAT and exFAT (the second step only), network mounts; FAT mounted with `fmask=0177` reads every file
  `0600`, as a file prikk made does, so it is told apart only where the anonymous file can be made.
- **File mode / executable-bit authoring on Windows, or any platform with no observable POSIX mode**
  (DC-87 §3.3/§4.3): worktree authoring never derives a node's recorded mode from such a platform's
  filesystem — an existing node's already-recorded mode is always carried forward untouched, and a
  brand-new file is created non-executable by default, since there is no existing recorded mode to
  inherit and no observed signal to use. `set_permission_bits` is correspondingly a documented no-op
  on Windows (see the guarantee table above) — this is a missing capability (an executable file's
  initial creation cannot be authored from such a worktree), not data loss — a previously-recorded
  executable bit is never silently dropped from sealed history by this platform difference.
- **Re-checking out a file whose bytes already match, on such a platform**: the file is recognized as
  unchanged **by its bytes alone**, since there is no observable mode to compare them against, and
  `checkout --snapshot-materialize` / `--patch-materialize` count it under `unchanged files:` exactly as
  they do on Linux. A file that *disappears* between its bytes being read and its mode being read
  is a different case and still refuses the checkout, on every platform.

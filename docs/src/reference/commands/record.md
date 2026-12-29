# Commands: Record your work

## `status`

```sh
prikk status [--format json]
```

Unlike most other commands, `status` takes no path or `--ref` argument (either is refused as an unknown
argument, exit `2`): it always reports on the
repository rooted at the current working directory, using its default active-session WAL.

For each invocation, the CLI reports:

- the repository's `.prikk` directory path;
- the number of active (unsealed) WAL records, and any trailing partial bytes from an interrupted
  append;
- `heads/main`'s current `RefState` ID, specifically — not whichever ref the active queue is targeting,
  which is reported separately (`heads/main RefState: <not published>` where `heads/main` has none);
- `current branch: <branch>`, the branch every `--ref` default resolves to (`(closed)` follows a closed one;
  ``<unresolved; run `prikk doctor`>`` where the pointer names no branch that exists);
- the queued-patch count: `queued patches: 0` for an empty queue, `queued patches: <n> targeting <ref>`
  otherwise;
- under a non-empty queue, its commits, oldest first, at most ten: the first eight characters of the patch id,
  the first line of the message and the number of operations, for example `  8e28b742 two  (1 operation)`.
  A longer queue ends with ``  and <n> more: `prikk status --format json` lists all of them``. A control character
  in a message is shown escaped (`\u{1b}`);
- when the worktree was written by `checkout --snapshot-materialize` and `prikk verify` has not replayed
  the repository since, `provisional worktree: materialized from the snapshot of <block> on <ref>; not
  replay-verified — run prikk verify` (`provisional_worktree` in `--format json`, `null` otherwise; see
  [snapshot materialization](read.md#snapshot-materialization));
- when a checkout or `branch switch` stopped part-way (a crash, or a file changed during it),
  `interrupted materialization: a checkout or branch switch stopped part-way; move aside any file it
  named, then run <command>`, where `<command>` is the one that finishes the stopped run, the same one
  `commit` names (`interrupted_materialization` in `--format json`, holding it as `routes`, `null`
  otherwise; see [troubleshooting](../../guide/troubleshooting.md)). Only where the marker names no target (its
  target line is missing or torn) are two named, on the current branch: `checkout --patch-materialize`
  and `branch switch`, and only the switch where the branch has no published history;

- in `--format json`, `queue.already_sealed`: `null` for an ordinary queue; `{"block_id": "<id>", "route": "prikk seal
  --allow-no-audit"}` when a `seal` published its Block and was stopped before it cleaned the queue. The field means
  exactly this: **the queue is the patches of `block_id`, which the ref already points at** (the state `verify` calls
  `PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING`, decided by the same predicate), so `queue.patches` lists what that Block
  sealed, not new work, and `route` is the command that finishes the cleanup (see
  [troubleshooting](../../guide/troubleshooting.md#prikk-verify-ref-active-cleanup-pending));
- a warning once the queued-patch count reaches the recommended threshold or the configured hard
  limit (`PRIKK_ACTIVE_PATCH_WARN`/`PRIKK_ACTIVE_PATCH_LIMIT`; see NFR-PERF-02), the same thresholds
  [`prikk commit`](../../guide/recording.md#recording-your-work) enforces on the write path.
- when the next `commit` or `seal` would refuse, `warning: the next commit or seal will refuse: <reason>`,
  where the reason is the one that write would give;
- otherwise, when a queued commit was written durably but never confirmed (a previous command was
  interrupted after its own write, or an older prikk wrote it), `note: a queued commit was already written
  but not confirmed`; the two cases cannot be told apart (`run_status` in `crates/prikk-cli/src/main.rs`).

`--format json` is `status-report-v1`; its fields are in the [JSON reference](../json.md#status-report-v1).
At the top level it holds `active_wal_records`, `trailing_partial_wal_bytes`, `heads_main_ref_state`,
`current_branch`, `provisional_worktree`, `interrupted_materialization` and `queue`. `queue` holds `count`,
`target_ref`, `target_ref_status` (`missing-metadata` or `malformed-metadata` where the text says
`<missing metadata>` or `<malformed metadata>`), `threshold_status` (`none`, `warn` or `hard-limit`),
`warn_threshold`, `hard_limit`, `already_sealed` and `patches`. `patches` lists **every** queued commit, not ten.
Each has `patch_id`, `message`, `author` (`outcome`, `key_id` and `public_key`) and `operations`.

`status` does not run [`verify`](../integrity-recovery.md)'s integrity checks, and does not
report the worktree's own divergence from the replay baseline — that is
[`worktree-status`](record.md#worktree-status).

## `worktree-status`

`prikk worktree-status` reports read-only worktree status against the same replay-derived baseline
`prikk commit` would author against (RFC 122): the sealed
node-addressed lineage for the selected ref, with any already-queued (unsealed) patches folded on
top. It answers "what would the next commit author?", not merely "what differs from the last seal."

```sh
prikk worktree-status [path] [--ref REF] [--format json]
```

It reports missing, modified, untracked, and unsupported paths, the refused paths and declarations and the skipped
nested repositories below, and whether the worktree is behind its branch. It exits 1 when the worktree differs from the
baseline (`error: worktree has changes against the baseline`). It does not write the worktree.
A patch is authored by `prikk commit`, not by this command. To see the **content** of what
`commit` would author, use [`prikk diff`](read.md#diff): a file this command calls *untracked* is an `added`
entry there.

### A mode change is a change

`commit` records one thing about a file's permissions: whether it is executable. A tracked file whose executable bit differs from the
baseline is `modified`:

```
  modified build.sh — tracked file mode differs from the baseline (now executable)
```

The detail reads *(no longer executable)* the other way, and *tracked file bytes and mode differ from the baseline* where both changed.
Other permission bits are not recorded, so `chmod 600` or a `umask` of `002` leaves a file clean. `branch switch`, the checkouts and the
commands that move the current branch judge by the same rule and name `(mode)` when they refuse. Where the platform has no executable bit
(Windows), or the filesystem cannot keep one (FAT and exFAT: a `chmod` there is forgotten and every file reads as the mount
was given), there is no mode to differ, and `commit` records none.

### A nested repository is skipped, and named (0.70.0)

A `.prikk` below the worktree root (`sub/.prikk/`) is another repository's own directory. `prikk commit` never reads it, at any depth, and `worktree-status` does not either:
its files are not listed as untracked (0.69.0 listed them, so the two disagreed), and the worktree is clean when that is the only difference. It is **named**, so that a clean answer is not a silent one:

```
worktree: clean against baseline
skipped paths: 1
  skipped sub/.prikk — a nested repository's own `.prikk`: it is not part of this repository, and commit never reads it
```

The two lines are printed only when there is one. In `--format json` the same is `skipped`, always written (`[]` with none), one `{"path", "kind": "nested-repository", "detail"}` per entry, sorted by path.
**A `.prikkignore` rule that covers the directory (`sub/.prikk`, or `sub/`) silences the line**, in the text, in `skipped` and in `commit`'s sentence; the directory is still never read. A rule for another path does not. A file **beside** the nested directory (`sub/a.txt`) is an ordinary file and is listed as before; `commit`'s *no node-addressed changes* names the same paths.

### The worktree is behind its branch

`ref:` is the ref the report is about (`--ref`, or the current branch), and `current branch:` is the branch the worktree
is on. When a command has moved that ref since the files were written, a file the ref gained is not a deletion of yours.
The text says so once, and does not list each such file as `missing`:

```
worktree: behind heads/main (it changed since this worktree was last written from it); run `prikk branch switch <the current branch>` (`prikk status` names the current branch) to catch up
```

Where it can, the line says what the ref did since: it `added <n> file(s) that are not here yet, which is not a deletion of yours`
or `deleted <m> file(s) that are still here`, naming them. Where only the queue differs, it says `its queue holds <n> commit(s)
this worktree was not written with` and names `prikk seal --allow-no-audit --ref <ref>`, then `prikk branch switch <ref>`.
The branch switch then brings the files up to date.

In `--format json`, `behind_ref` is the ref the worktree is behind, `null` otherwise, and `changes` is not reduced:
the `missing` entries stay in it. `current_branch` is the branch the worktree is on, `null` where the pointer names no branch
that exists. `queued_elsewhere` is the other ref that holds queued commits, `null` otherwise. In text it is a note:
`the active WAL has queued (unsealed) patches for <ref>, not <ref>`. That work is not shown in the report, and an untracked
file may be exactly that work, so do not delete a file on this report alone (see [`prikk status`](record.md#status)).

### What the next commit would refuse

Answering "what would the next commit author?" includes the paths it would *not* author. Every
change entry carries an **authoring** verdict alongside its change kind, and a refused entry carries
the reason `prikk commit` would print for it:

```
modified files: 1
unsupported paths: 0
refused paths: 1
worktree: changed against baseline
  modified a.txt — tracked path is not a regular file [refused: precondition not met: a.txt: worktree symlink authoring is out of scope]
```

Three things about that line are deliberate:

- **`refused` is not a change kind.** The entry is `modified` *and* refused. The refusal is a
  bracketed suffix, so the first word of an entry line is always the change kind.
- **`refused paths` is not `unsupported paths`.** An unsupported path is an unrepresentable *name*;
  a refused path is a representable name whose worktree *entry* cannot be authored. The example
  above is one without being the other, which is why the two counters sit side by side.
- **The reason is `commit`'s own.** Both commands ask one shared classifier, so the string here is
  the string `prikk commit` prints, not a paraphrase of it.

In `--format json` the same facts are a top-level `refused_count` and, on each change,
`"authoring": "authored" | "refused"` with `"refusal": null` or the reason string.

A **dangling** symlink — one whose target does not exist — is refused here too. Presence is checked
without following the link, so the path reports as `modified` and refused rather than as `missing`,
which is what `prikk commit` sees. A path that is genuinely absent is still `missing`,
with no refusal.

**An unrepresentable name is refused too.** A file whose name no repository path can hold — a
backslash in it, or bytes that are not UTF-8 — stays an `unsupported-path` entry, and carries the
refusal `prikk commit` gives that name. In `--format json`, **`path` is repo-relative for every kind
except `unsupported-path`, where it is the file's OS name relative to the worktree root, rendered
lossily** (an invalid byte becomes `U+FFFD`): no repository path exists for it, and the absolute path
on this machine does not belong in a repository-scoped report.

**Every live declaration says what the commit will do with it.** A `prikk mv` declaration is not a
property of any single path's entry, so it is reported on its own line, with the resolution the next
`prikk commit` will reach:

```text
live rename declarations: 1
  notes.md -> docs/notes.md [refused: notes.md -> docs/notes.md: the source is present in the worktree again, so the declared move is not what the worktree holds. Run `prikk mv docs/notes.md notes.md` to drop the declaration, or `prikk mv notes.md docs/notes.md` to make the move again]
refused declarations: 1
```

The resolution is one of `rename` (authored as a rename, and the line says whether content or mode
also changed), `deletion` (the destination is gone, **or a directory stands there** — either way it is
no longer a file, so the source is authored as a deletion), `deletion-ignored` (`.prikkignore` excludes
the destination — decided from the rules, whatever kind of entry is there), `never-tracked` (the
source was never a node, so the declaration is dropped), or `refused` (the whole commit is refused,
with that message). A `rename` line also says `(content also changes)` or `(mode also changes)` when
the destination differs from the source node's baseline, because `commit` authors those beside the
rename.

In `--format json` each declaration carries `resolution`, `refusal`, `content_changed` and
`mode_changed`, and the top level
carries `refused_declaration_count`.

**`content_changed` and `mode_changed` are booleans only when the destination is a regular file.** They
are `null` when the resolution is not a rename, **and when the destination is a symlink, a FIFO or a
socket**: such a destination is never opened — reading a FIFO would wait forever — so there is no
difference to report, and `prikk commit` refuses over that path anyway (`worktree symlink authoring is
out of scope`, or `worktree entry is not a regular file`). A symlink is not followed to compare its
target.

**`refused_count` and `refused_declaration_count` are separate on purpose, and `clean` can be true
while a declaration is refused.** A worktree whose declared move was undone with a shell `mv` matches
its baseline byte for byte — nothing is missing, modified or untracked — and `prikk commit` still
refuses, because the declaration contradicts what the worktree holds. So read the commit's prospects
as "`refused paths: 0` **and** `refused declarations: 0`"; either one alone is only half the answer.
The resolution comes from the same classifier `prikk commit` obeys, so the two commands cannot
disagree about a declaration — see [Declared Moves](../../guide/recording.md#declared-move-and-rename-authoring).

The scanner is intentionally conservative:

- `.prikk/` metadata is ignored;
- existing path-safety validation is reused;
- non-ASCII names are supported at repository format 8 and later if they are in NFC; a name that is not NFC, or that contains a character the path rules refuse (ZWJ, a bidirectional control, a noncharacter), is listed with `authoring: refused` and the reason (see [path and worktree safety](../path-safety.md));
- no writes are performed **in the worktree**. Under `.prikk/`, the baseline derivation this command shares
  with `prikk commit` refreshes the rebuildable cache (`cache/lifecycle-state.v1`), which is best-effort and never
  authoritative. [`prikk diff`](read.md#diff) uses the same derivation with that refresh switched off, and writes
  nothing at all.

For the exact repository path validator rules, see
[path and worktree safety](../path-safety.md). A path matched by a `.prikkignore` rule at
the repository root never appears in the untracked list at all — see
[Ignoring Worktree Paths](../../guide/ignore.md).

### Claim-to-Source Anchors

| Claim | Source anchors |
|---|---|
| `worktree-status` compares the worktree against the replay-derived baseline `commit` shares — the sealed lineage with any already-queued patches folded on top — not a stored snapshot Blob. | [`worktree_status.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/worktree_status.rs), [`patch_replay.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/patch_replay.rs) |
| It writes nothing in the worktree, may refresh the rebuildable baseline cache under `.prikk/cache/`, and reports missing, modified, untracked, and unsupported-path changes. | [`worktree_status.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/worktree_status.rs) |
| Each entry's `authoring` verdict and `refusal` reason come from the same classifier `prikk commit` refuses with, so the two commands cannot disagree about a path. | [`node_authoring.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/commit_boundary/worktree_patch/node_authoring.rs), [`worktree_status.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/worktree_status.rs) |
| A contradicted rename declaration is refused by `commit` and is reported as a refused *declaration*, not a refused path — and can sit in a `clean` worktree. | [`rfc147_authoring_refusal_field.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/tests/argument_and_error_handling/rfc147_authoring_refusal_field.rs), [`rfc147_declaration_resolution.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/tests/rfc147_declaration_resolution.rs) |
| Each declaration's `resolution` is what `commit` then does, and a refusal's text is commit's own message; every `prikk mv` a refusal names is run in the state that produced it. | [`declaration_resolution.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-store/src/declaration_resolution.rs), [`rfc147_declaration_resolution.rs`](https://github.com/prikk-vcs/prikk/blob/main/crates/prikk-cli/tests/rfc147_declaration_resolution.rs) |

### Provenance

This guide covers RFC 122's rewire onto the replay baseline, RFC 147 §2e's per-entry authoring
verdict, and RFC 147 §2f's per-declaration resolution. It does not change repository state, signing, trust, or the bundle/sync formats.

## `commit`

**`commit` skips reading a file only where its size, modification time, change time and identity are those it recorded.** The change
time (`ctime`; on Windows `ChangeTime`) is set by the file system at every write and metadata change, and the calls that restore a file's
timestamps do not set it; the identity is the volume and the file (device and inode). So a file rewritten with the same length and the same
modification time, as extracting an archive with fixed timestamps again, `cp -p` and `rsync -t` do, is read and its edit committed. A `chmod`, a `touch` or a copy of the whole repository costs one more read of the files concerned and records nothing
they did not change. **Where this still cannot tell:** a file system that keeps no change time of its own (FAT and exFAT may not), and, on
Windows, a program that sets `ChangeTime` itself. The cache is `.prikk/cache/commit-index.v2`; the first `commit` after upgrading reads every
tracked file once and removes the old `commit-index.v1` ([an older prikk on the same repository](../release-compatibility.md#two-releases-reading-one-repository) rebuilds its own).

**`commit` does not record an entry for a file written inside the file system's current timestamp tick.**
An entry is left out when the file's mtime or change time is not older than the file system's own clock at the moment
`commit` took its lock (the creation stamp of the lock file, so the comparison holds on a coarse-clock
file system too). The next `commit` reads that file once; nothing else changes. This closes the
cache-validity specification's first residual-risk class (a rewrite in the same tick as the recorded
times).

**Non-ASCII repository paths.** `commit` records a non-ASCII name in a repository of format 8 or later **if the name is in Unicode
normalization form C (NFC)**, and never rewrites a name for you. A name in another form is refused, naming the name and its NFC
spelling, both with the non-ASCII characters written `\u{..}` because the two look identical (rename the file to the NFC
spelling, then commit again); an NFC and an NFD spelling of one name side by side are refused naming both. A name containing a
character of the decode table (a control, a noncharacter, ZWJ or ZWNJ, a bidirectional control, another invisible format
character) is refused in **every** format, naming the character; no upgrade is suggested for it, because an upgrade would not
help. `COM¹ COM² COM³ LPT¹ LPT² LPT³` are Windows device names and refused like `COM1`. A format-6 or format-7 repository
refuses any non-ASCII name and suggests `prikk format upgrade`. `worktree-status` reports each decision: for a file not in the
baseline, a non-ASCII NFC name at format 8 or later is `"kind": "untracked"` with `"authoring": "authored"`; a non-NFC name at format 8 or later, and
any non-ASCII name at format 6 or 7, is `"untracked"` with `"authoring": "refused"` and the reason in `"refusal"`; a name with a
decode-table character is `"unsupported-path"` with `"authoring": "refused"`. Importers (`bundle import`, `bundle preview`,
`archive import`, `sync accept`) refuse an artifact that **carries** a non-ASCII path when the receiving repository is format 6
or 7, whatever format the artifact declares, naming the path and `prikk format upgrade` and writing nothing; under
`--format json` that is `"refusal": "repository-format-too-old"`. Reading history never asks for NFC: both spellings of one
visible name are valid stored history. See [Path and Worktree Safety](../path-safety.md).

## `uncommit`

**`uncommit <patch-id>` takes back your newest unsealed commit.** It is the inverse of `commit` for work that has not been
sealed, and nothing is wrong when you run it: it is not a repair, and it shares no verb with `doctor --discard-damaged-commits`.
- **What it does.** The patch leaves the active WAL and is kept in the recovery log; the files in your worktree are not changed,
  so the next `commit` includes them; sealed history is never touched (for that, `rollback-draft`).
- **Newest only, and only from a healthy queue.** The id is required. A patch with others queued after it is refused, naming
  them (take those back first, newest first; committing a change again gives it a new patch id only where the patch is new: a file created again is a node minted again, and
  another message is another patch. An edit of the same file with the same message is the same patch and has the same id, because from schema 2 a patch id
  covers the operations, the purpose and the message, and not the patch before it). A sealed patch, a block, any other object and an unknown id are each refused by what the id is. A damaged or
  lost-commit queue (the rows of RFC 166) refuses with that row's own sentence and its own `doctor` verb.
- **The next `commit` authors the same operations.** The plan lists the patch's operations and, for each, whether the worktree
  still holds the change (so the next `commit` authors it again) or not (so it does not). A rename is put back into the rename
  declarations, so the next `commit` authors a rename again (keeping the file's identity) and not a delete and a create. A rename
  declared since that overlaps one of the patch's refuses, before anything is written. `commit` does not author a symlink, so a
  patch from another producer that holds one is told so.
- **The write, in order.** The active lock `commit` takes; the plan re-derived under it (`--plan-only` takes the same lock and
  writes nothing, and prints what a run prints); the renames merged back; the WAL cut at the patch's frame (the bytes saved to
  the recovery log first); the commit witness rewritten over what stays; when nothing stays, `ref-name` cleared, as `seal` clears
  it (so the session reads as an empty queue); the worktree's record last, and only when it equals the queue as it stood. Each
  recovery entry is saved just before the write it undoes.
- **The content stays.** The patch stays in the recovery log and the blobs it wrote stay in the object store (`prikk verify` lists what nothing else reaches as unreached); **no command removes them.** `prikk archive export` leaves them out of a copy (an archive imported into a new repository is the way to a store without them: [backup and restore](../../guide/backup-restore.md#what-an-archive-leaves-out-and-how-to-get-a-store-without-a-taken-back-commit); for an object over 256 MiB, which `archive export` refuses, the way is `bundle export --ref <branch>` and then `bundle import --adopt` in a new repository). If a commit held a password, change the password.
- **A re-run finishes it.** If a run was interrupted, typing `prikk uncommit <patch-id>` again finishes it and says so (``commit <id> is already out of the queue; finishing an interrupted `prikk uncommit` (recovery run <run>)``). The state is recognised from the WAL, the witness and the
  worktree's record, never from the recovery log, which only names the run. Between the WAL cut and the witness rewrite,
  `verify` and `doctor` read the queue as RFC 166's lost-commit row and say that running `uncommit` again finishes it. When the
  recovery log holds an `uncommit` run that cut the patch out, the re-run names it; when it holds none, the same state is what a
  lost acknowledged commit looks like, and the re-run says both (``commit <id> is already out of the queue (an interrupted `prikk uncommit`, or an acknowledged commit that was lost); taking it out of the record``) and takes it out of the record. The log chooses the wording, never the action. A re-run after completion says the
  patch is not queued and names the run.
- **The undo.** `prikk doctor --recovery-restore <run>` puts the WAL, the witness, `ref-name`, the worktree's record and the
  rename declarations back byte for byte. It refuses once anything has changed since (a commit that landed, say) and says
  which file moved. The restore's closing sentence follows the kind of run its entries recorded: after undoing an `uncommit` it
  says the commit is queued again, and only after undoing a damage repair does it say the damage is back. The recovery-log restore includes the worktree's record and the rename declarations.
- **Unblocking `sync seal --claim`.** A queued commit blocks it (`sealing from an accepted claim requires an empty active WAL`), so
  taking the commit back clears that refusal. The files stay in the worktree, and `sync seal` onto the current branch refuses
  only a file where an incoming file goes, naming it (`<n> file(s) are in the way of <ref>'s files: <path> …`, nothing written): move that
  one aside before sealing the claim. A file at another path, or one with the bytes the claim writes there, is not in the way.
- **A binary file's blob stays.** The blob a commit wrote stays in the object store; committing the same file again reuses it,
  and one that nothing else reaches is counted in `verify` and `doctor` (one `unreached content:` line, not a warning, `verify`
  exit 0), and nothing reclaims it (the ROADMAP's "Large objects" row lists no reclamation, unscheduled). It is never a warning of its own and never says a trust was not checked: nothing
  was published under a blob.
- **Output.** Text only, with the other repairs' exit codes: 0 done, 1 refused, 2 usage. No `--format json`: the JSON tier of
  the whole CLI is decided once, not command by command.

## `mv`

See [Declared Move and Rename Authoring](../../guide/recording.md#declared-move-and-rename-authoring).

## `seal`

See [Worktree Patch Authoring](../../guide/recording.md#recording-your-work).

## The worktree's record

**The interrupted marker: only the run that finishes it clears it.** A command that writes the worktree marks it first and clears the
mark when it is done; while a mark is left, `commit` refuses and names the one command that finishes the stopped run, as `status` and `doctor`
do. Until that run is finished, `branch switch` and both forms of `checkout --patch-materialize`, `checkout --snapshot-materialize`, and
`merge`, `branch create --from`, `sync seal` and `archive`/`bundle import --adopt` into the current branch **refuse before writing anything**
when they would write another ref: ``precondition not met: a switch of <ref> stopped part-way; run `prikk branch switch <ref>` to finish it
first, then run this command again`` (or *a checkout of …*, naming `prikk checkout --patch-materialize --ref <ref>`, or `--patch-materialize-delete`
where that was the stopped run). Over a stopped **switch** or **`--patch-materialize-delete`**,
`checkout --patch-materialize` and `--snapshot-materialize` refuse even for the same ref: they remove no file. **The ref of a stopped run is
also neither closed nor moved by a command that would not finish it:** `branch close` of it, `rollback-draft --append-inverse` onto it, and
`merge` or `sync seal` onto it from a worktree on another branch refuse in the same sentence. **Into the current branch,** where the stopped
run is that branch's own, `merge`, `branch create --from`, `sync seal` and the `--adopt` imports **finish it**: they write the new tip in
full, remove what it lacks and clear the marker, and refuse, naming the stopped run's command, where you changed the worktree. `seal` and
`ref complete` are not refused.

**One lock for every command that writes the worktree.** `checkout --patch-materialize`,
`checkout --patch-materialize-delete`, `checkout --snapshot-materialize`, `mv` and `branch close` take
the active lock, as `commit`, `seal`, `merge` and `branch switch` do, before the first thing they read to
act on. Beside another writer they wait up to 5 seconds (`PRIKK_LOCK_WAIT_SECONDS`), then refuse with
``lock conflict: active lock already exists``; `mv` adds ``nothing was moved or declared``. A patch
checkout refuses while an `archive import` is unfinished, as every other writer does.
**A killed run of any of them leaves `active.lock`**, and every writer says so until
`prikk unlock --lock <path> --yes` (`prikk unlock` lists the lock and says whether its process still
appears to be running; `prikk unlock --pid <pid>` clears every lock one stopped process left, and takes only `--yes`). After that: a stopped checkout is finished by the command `status` names; a
stopped `mv` is finished by running the same `mv` again, which declares a move already made; a stopped
`branch close` is run again, or, where `doctor` names it, finished by `prikk ref complete heads/<name>`
(after the ref's and the containers' locks, which `prikk unlock` lists, are cleared too).

**The worktree's recorded baseline.** `setup`/`init`, `branch switch`, both
`checkout --patch-materialize`/`--snapshot-materialize` writers, `commit` and `seal` each record
what this worktree was last made to match: a ref's sealed tip block (or none, for an unborn ref)
plus a content identity over whichever of the active WAL's queued patches are folded on top, in
their own order — not a bare count, so a `doctor` repair that removes one specific queued patch is
told apart from an identical commit retried after a crash. `seal` advances the record only when the
worktree already matched the fold it sealed; a fold the worktree was never written to match (the one
`rollback-draft --append-inverse` queues) leaves the record where it was. This is worktree-local
operational state, like the unclean-shutdown marker beside it — never part of any versioned object,
and `verify` does not look at it. **A record that is absent or ignored** (empty, unreadable, or naming a
Block this repository does not hold) leaves `commit`'s guard off until something rewrites it. `prikk
branch switch <the current branch>` rewrites it when the worktree is clean against the branch — no
tracked file modified, missing or unsupported, and no live rename declaration; untracked files do not
count — and prints `recorded the worktree's baseline for <ref>` beside its usual `already on <ref>`; it
changes no file. When the worktree is not clean it writes nothing. `doctor` warns
(`PRIKK-DOCTOR-WORKTREE-RECORD-IGNORED`, exit 0) naming that command **only when it would restore the
record**, by the same predicate the command uses; a worktree that is not clean gets no notice, because
`commit`'s own refusals already cover that state and a warning with nothing to type is noise. A record
whose line is still readable (zero or random bytes after it, its final newline missing) is not ignored
and is not reported.
- **`commit` (and `commit --ref <x>`) refuses to author over a path that is stale against this
  worktree's own record — content, mode, kind, presence, or the node it belongs to — unless the
  worktree already holds the live state for it, and this holds in exactly the same way whichever
  ref the record itself names.** The refusal comes before anything is authored and names every such
  path: ``precondition not met: refusing to commit: <ref> is now at <state>, and this worktree was
  last written from <state>; …; run `prikk branch switch <ref>` to bring the worktree up to date,
  then commit again``. (When only the branch's queue differs from the record, the live side
  counts its queue — `<ref> is now at <state> with <n> queued patch(es) folded on top` — the sentence
  begins `<ref>'s queue holds <n> commit(s) this worktree was not written with`, and the first way out is
  `prikk seal --allow-no-audit --ref <ref>`, then the switch.) Every command the refusal names, run as written, is followed by the same
  `commit` going through (or by a refusal of its own that says why). When the commit is onto the
  current branch, the way out is `prikk branch switch <the record's own ref>`, with the ref the
  record actually names substituted literally (the record is an accurate description of what the
  worktree physically holds), and also the self-switch, `prikk branch switch <the current branch>`,
  when the ref being committed onto is itself published. When the commit is onto any other ref
  (`commit --ref <x>`, `<x>` not the current branch), the only command named is `prikk branch switch
  <x>`, with `<x>` substituted literally: switching to the record's ref or to the current branch
  would change nothing there, and the same commit would refuse again. A refused `commit` leaves
  `.prikk` unchanged except for its cache, as `worktree-status` itself does. A path missing from the worktree that the
  record never explains reads "not in this worktree, and never were" (the deletion-shaped case: a
  command moved the ref without writing the worktree, or `commit --ref <other>` ran from a worktree
  recorded against a different branch). A path the worktree still physically holds, but whose
  content, mode, or node disagrees between the record and the ref's current state, reads as the
  worktree holding content that does not match the ref's current state — authoring it now would
  either revert whatever moved the ref underneath this worktree, or record a conflict (the worktree
  holding a third state) as an ordinary edit. Either way the commit refuses rather than guess.
  Staleness is judged per path, in states, never by comparing ref names: committing onto a ref other
  than the one the record names is ordinary and unrefused on every path where the record and that
  ref's live state agree (shared, undiverged history), and a path where they disagree refuses
  exactly the same way whichever ref the record names, including an edit that would otherwise
  silently revert a sibling branch's own diverged change. A path that is not stale, or one the
  worktree already matches the live state for, authors as usual, including a genuine deletion, edit,
  mode change, or rename of content this worktree really did hold.
- **The commands that move the current branch bring a clean worktree along, or refuse before they
  write anything:** `merge --into <the current branch>`, `branch create --from <ref>` when the new
  branch is the unborn current branch, `sync seal <ref> --claim`/`--claims <file>` onto the current
  branch, and `archive import --adopt` of a ref destined for the current branch. Each follows one
  rule:
  1. The worktree must be clean against its own record. A dirty worktree refuses the command, naming
     the paths `worktree-status` would: ``precondition not met: the worktree is not clean against
     <ref>: <path> (modified); commit it, or restore those files, before <action>
     (`prikk worktree-status` lists them)``.
  2. A file already on disk at a path the new tip's files occupy, untracked so the clean check does
     not refuse it, is in the way: `precondition not met: <n> file(s) are in the way of <ref>'s
     files: <path> (<why>); move them aside before <action> (nothing was written)`. This check is
     part of the command's own read-only refusals, so a refused command writes no object and leaves
     `.prikk` unchanged except for its own cache (`verify` reports no unreached object afterward).
     Moving the path aside and running the command again is all a caller needs to do.
  3. Past those refusals the command marks the worktree dirty, publishes exactly as it always did,
     and writes the new tip's files into the worktree through the same verified path `branch switch`
     uses, then records the new baseline. It prints `materialized into the worktree: files written:
     <n>, unchanged: <n>, deleted: <n>`, and `--format json` on `archive import` carries the same
     counts as `materialized_into_worktree`, `materialized_written_files`,
     `materialized_unchanged_files` and `materialized_deleted_files`. The next ordinary `commit`
     finds nothing stale. If a file appears in the way after the publish (created by a process
     outside prikk), the error says the ref was published, names the path, and says to move it
     aside and run `prikk branch switch <the current branch>`, which finishes the write.

  Each command then adds only what is specific to it:
  - **`merge --into`** derives the merge Block's own state before it writes anything, so the
    in-the-way check judges the files the merge will actually commit, including a file whose latest
    content exists only as a text edit.
  - **`branch create --from`** checks the unborn current branch's own (empty) baseline and the
    `--from` target's files.
  - **`sync seal`** treats a single `--claim` as a batch of one. The clean check and the in-the-way
    check run once, before the first claim seals, against the state after the claims that will
    actually seal (folded claim by claim in sealing order, stopping at the first claim that does not
    fold). The worktree is materialized once, after the last claim, from the ref's real final tip.
    Sealing in order and stopping at the first failure, with no rollback, is unchanged: when a later
    claim fails after an earlier one has published, the earlier seal stays, the tip it produced is
    still written into the worktree, and then the batch's error is reported; if that write itself
    fails, the error also names `branch switch <the current branch>`. A batch that publishes nothing
    (every claim refused outright or already sealed) writes nothing into the worktree and prints no
    `materialized` line. Sealing onto a ref that is not the current branch, or a `--claims <file>`
    that names no claims, takes none of these steps.
  - **`archive import --adopt`** runs both checks before the import journal exists, so nothing from
    the archive has been admitted when either refuses. The in-the-way check reads the archive's own
    Patch and Blob sections in place, and adds about 9% to the import's total time at
    10,000–20,000 objects (release build, in-memory filesystem, `archive import --adopt` of one
    genesis generation). The
    clean check runs again, together with a second in-the-way check, immediately before the
    publish that moves the current branch — on a fresh import and a resumed one alike — as the
    backstop for a file created by a process outside prikk in between; the backstop refuses
    after the archive's objects are admitted and the journal written, so its message says they are and that running the same
    import again resumes it; the import then cuts itself back and adds that nothing was kept and there is nothing to resume. The cut is the one `doctor --cancel-import` makes, files included: where an earlier run of this import had published and written, the cut also unpublishes the branch and removes the files that run wrote (unchanged since), and says so; where a written file was changed, it does not cut, and names `--cancel-import`. A cut removes files, not directories: a directory the import may have created for them is left, and the cancel's last line names each one (*left N empty director(ies) the import may have created*). A resume that ends removes the stale temporary files in `.prikk` that the run it resumed left from a write it was killed in the middle of (their writer judged gone, the same judgement as `doctor --remove-stale-temps`), and says how many on stderr. Resuming an import that left a landing's branch at a prefix of its own chain (it publishes one update at a time) takes the branch as its own, when the journal records it as absent before the import, and publishes the rest; a ref at any other state is refused as foreign. A run that starts beside a `doctor --cancel-import` of the same journal reads the journal again under its locks and refuses if it changed. Resuming an import that crashed between a landing's publish and its
    write into the worktree reports that landing as `adopted`, noting it was completed by an
    earlier, interrupted run (`completed_by_interrupted_run: true` in `--format json`), writes no
    `remotes/` pointer for it, and finishes the write into the worktree itself, so no `branch
    switch` is left to run by hand. That report is made only for a genuine resume of this import's
    own journal, and only when the ref was absent when the import's plan was first computed: a ref
    that already holds the same tip because some other, earlier import adopted it reports the
    ordinary `remotes/` fall-through, exactly as an uninterrupted run would. A journal written by
    an older binary, from an import still in progress across the upgrade, carries no plan-time
    record and resumes with that ordinary fall-through. A landing not destined for the current
    branch, or one `--adopt` cannot land as a real local ref (it falls through to `remotes/`), takes
    none of these steps.
  - **`rollback-draft --append-inverse`** moves only the active WAL's queued fold, never a sealed
    block or the worktree, and says so: ``note: the worktree is unchanged by this draft; run `prikk
    seal`, then `prikk branch switch <ref>`, to apply the inverse``.
- **A switch away from a closed current branch** removes that branch's files, as a switch away from an open one does. Where the
  worktree changed against it, the refusal says so, and names `prikk cat --path <path> --ref <the closed branch or the recorded block> --output
  <path> --force` to restore a file (nothing commits onto a closed branch without `--ref`): keep a copy, restore, switch, put the change back.
- **A change of a file's executable bit is a change.** The worktree is not clean over one (`<path> (mode)`), an untracked file with
  the bytes to be written and the other bit is in the way, and nothing is removed whose bit differs: the rule is `commit`'s, and other
  permission bits are not looked at.
- **`branch switch <the current branch>` is a no-op only when the record is current.** When the
  record shows the worktree behind that branch's live *sealed* tip, naming the current branch
  materializes the branch's current files and clears the staleness, the same write-then-publish
  choreography switching to a different branch uses. Both directions of a switch (leaving a
  branch, and this same-branch resync) judge "clean", and which files the old baseline held, against
  the worktree's recorded state whenever a record exists and disagrees with the branch's live one —
  **whichever ref the record itself names**, not only when it names the branch being left or
  switched to — and fall back to the live tip itself only when no record exists, or the record
  already agrees with it. That is what lets a switch away from a stale branch, and the same-branch
  resync, both succeed after a `commit --ref <other>` left the record naming a different ref than
  the current-branch pointer. Switching to a *different* branch materializes only that branch's
  sealed tip, never its queued fold.
  - **Over a current-branch pointer that does not resolve**, the files being left are the worktree record's: the switch removes or
    replaces the unchanged ones, refuses a changed one as *in the way*, and says whose they were. With no record it removes nothing.
  - **One record a switch that leaves its branch does not use:** an **unborn** record (no Block, nothing queued) naming the current
    branch, where that branch has history, as an older `init` wrote it ([what older releases left](../release-compatibility.md#what-older-releases-left)). The branch itself is then what is being left, as with
    no record; a checkout of another ref reads it the same way, and the switch to the current branch reads the record.
  - **A switch never changes, on disk, a path the target's own queue holds.** When the
    active queue is the target's and holds a path the switch would overwrite, create, delete or give
    a new mode — a queued new file, edit, deletion or rename, which the sealed files the switch writes
    do not contain — the switch refuses before any write, ``precondition not met: refusing to switch
    to <ref>: its queue holds <n> commit(s) that change <paths>, which the switch would overwrite or
    delete on disk (nothing was written); `prikk seal --allow-no-audit --ref <ref>` publishes them and
    keeps your files, or `prikk uncommit <id>` takes the newest commit back and leaves your files``
    (five paths, then `and <n> more`). A queue that holds no path the switch changes, or that belongs
    to another branch (refusal 2, unchanged), is not this refusal. While a switch or checkout is marked
    interrupted `uncommit` refuses too, so the sentence names `seal` alone.
  - **The same rule holds for every command that writes the worktree.** `merge --into <the current branch>`, `archive
    import --adopt`, `bundle import --adopt` and `branch create <the current branch> --from …` refuse, before the first write and
    before publishing, when an active queue **of any branch** — theirs is not the one being moved, which they already refuse —
    holds a path they would change on disk, ``precondition not met: refusing: <owner>'s queue holds <n> commit(s) that change
    <paths>, which merging <a> into <b> would overwrite or delete on disk (nothing was written); `prikk seal --allow-no-audit
    --ref <owner>` publishes them to <owner>, where they stay; this command then writes <branch> without them, or `prikk uncommit <id>` takes the newest commit back and leaves your files``
    (`adopting <ref>`, `creating <ref>` for the others). `bundle preview --adopt` reports it as `adoption-refused`.
  - **The self-switch also resyncs when the current branch has never been published** (no `RefState`
    exists for it yet) and the record reads behind it — the `worktree-patch.md` walkthrough's shape:
    `commit --ref heads/topic` on a genuinely unborn ref, then `seal`. It materializes the branch's
    own empty (never-published) state, judges "clean" against the record the same way every other
    behind-reading switch does, and records that — for this one shape only; every other target
    refuses without a published `RefState`, and the open-or-closed check is unaffected.
  - **A moved, queued, unsealed fold** — as `rollback-draft --append-inverse` moves it without
    touching the sealed branch or the worktree — is detected the same way, but a bare same-branch
    resync never writes it into the worktree directly: that would bypass the verified replay every
    other switch uses. The self-switch over a non-empty, behind-reading queue refuses instead,
    naming `seal` then `branch switch <the current branch>` again; because `seal` leaves the record
    where it was for a fold the worktree never matched, that second switch resyncs through the
    ordinary verified path.
- **`worktree-status` reports `behind <ref>`** instead of listing every file a moved ref added as
  `missing`, specifically when the record shows this worktree behind the ref it is reporting on —
  its sealed block, its queued fold, or both — (not when a file was genuinely deleted, which still
  reports as `missing`). The text form prints ``worktree: behind <ref> (since this worktree was last
  written from it, <ref> added <n> file(s) that are not here yet, which is not a deletion of yours, and
  deleted <m> file(s) that are still here: <paths>); run `prikk branch switch <the current branch>` … to
  catch up``, naming only the part that holds (a ref that changed files without adding or deleting one
  reads ``it changed since this worktree was last written from it``) — and, when only the ref's queue differs (the sealed block is
  the one the record names) and it adds at least one file the worktree lacks, ``worktree: behind <ref> (its queue holds <n> commit(s) this worktree
  was not written with, adding <m> file(s) not here yet; not a deletion); run `prikk seal
  --allow-no-audit --ref <ref>`, then `prikk branch switch <ref>`, to catch up``. `--format json` carries this as a `"behind_ref"`
  field beside `"queued_elsewhere"`, `null` when the worktree is current or no record exists; its
  `changes` list is unchanged.
- **`merge --into`, `archive import --adopt` and `branch create --from` refuse to move a ref the
  active WAL already holds queued, unsealed work for.** Each checks before any write and refuses,
  ``precondition not met: the active WAL holds unsealed work for <ref>; seal it (`prikk seal
  --allow-no-audit --ref <ref>`) before <action>``; a queue that targets a *different* ref, or no
  queue at all, is unaffected. `sync seal --claim` and `rollback-draft --append-inverse` refuse on
  *any* non-empty active WAL regardless of which ref owns it, a strictly stronger condition that
  already covers this case for both.

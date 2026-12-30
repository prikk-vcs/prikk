# Commands: Record your work

## `status`

```sh
prikk status [--format json]
```

`status` reports on the repository in the current directory: the commits queued for sealing, the `heads/main` ref state and the current branch. It writes nothing.

### What `status` does

`status` always reports on the repository rooted at the current directory, and on its default active-session WAL (the queue of commits not yet sealed). Unlike most commands it takes no path and no `--ref`.

`heads/main`'s ref state is reported by name, and not the ref the queue is targeting. The queue's own target is on the `queued patches` line.

`status` does not run [`verify`](../integrity-recovery.md)'s integrity checks. It does not report the worktree's own divergence from the replay baseline either: that is [`worktree-status`](record.md#worktree-status).

Once the queued-patch count reaches the recommended threshold (`PRIKK_ACTIVE_PATCH_WARN`) or the hard limit (`PRIKK_ACTIVE_PATCH_LIMIT`), `status` prints a warning. They are the thresholds [`prikk commit`](../../guide/recording.md#recording-your-work) enforces on the write path. The defaults, and what a malformed value does, are at [How many commits can I queue before sealing?](../../guide/faq.md#how-many-commits-can-i-queue-before-sealing).

When the next `commit` or `seal` would refuse, `status` says so first, with the reason that write would give.

### Options of `status`

| option | meaning | default |
|---|---|---|
| `--format json` | print `status-report-v1` instead of text; `json` is the only value | text |

### What `status` refuses

| What it prints | Exit | Way out |
|---|---|---|
| `unknown status argument: <arg>`, for a path, `--ref` or any other argument | `2` | `status` takes only `--format json`. Run it in the repository's root directory. |
| `status --format does not support "<value>"`, `status --format requires a value`, `duplicate --format flag` | `2` | Give `--format json` once. |
| `precondition not met:` and *no prikk repository at \<directory\>* | `1` | Run `status` in the directory that holds `.prikk`; a subdirectory is not enough. |
| `PRIKK_ACTIVE_PATCH_WARN (<n>) must not exceed PRIKK_ACTIVE_PATCH_LIMIT (<m>)`, or a value that is not a positive integer | `1` | Give a positive integer, and keep the warn value at or below the limit. Only a non-empty queue reads them, and the text form has printed the queue by then. |

With `--format json`, the last two refusals are also printed as `refusal-v1` ([Refusals and JSON](../commands.md#refusals-and-json)). A usage error (exit `2`) is plain text.

### Output of `status`

```
…
active WAL records: 13
trailing partial WAL bytes: 0
heads/main RefState: <not published>
current branch: heads/main
queued patches: 13 targeting heads/main
  d866ac9c one  (1 operation)
  53bf7db0 msg 2  (1 operation)
  …
  059291da msg 10  (1 operation)
  and 3 more: `prikk status --format json` lists all of them
```

The text prints these lines in this order. A line appears only where its row says so.

| Line | Meaning |
|---|---|
| The first line (`…` in the sample above) | The path of the repository's `.prikk` directory. |
| `active WAL records: <n>` | The active (unsealed) records of the write-ahead log. |
| `trailing partial WAL bytes: <n>` | The bytes of an interrupted append after the last whole record. |
| `heads/main RefState: <id>` | The current ref state of `heads/main`; `<not published>` where it has none. |
| `current branch: <branch>` | The branch every `--ref` default resolves to. `(closed)` follows a closed one. ``<unresolved; run `prikk doctor`>`` takes its place where the pointer names no branch that exists. |
| `provisional worktree: materialized from the snapshot of <block> on <ref>; not replay-verified — run prikk verify` | The worktree was written by `checkout --snapshot-materialize` and `prikk verify` has not replayed the repository after that. See [snapshot materialization](read.md#snapshot-materialization). |
| `interrupted materialization: a checkout or branch switch stopped part-way; move aside any file it named, then run <command>` | A checkout or `branch switch` stopped part-way (a crash, or a file changed during it). `<command>` is the one that finishes the stopped run, the one `commit` names. See [troubleshooting](../../guide/troubleshooting.md). |
| `queued patches: 0`, or `queued patches: <n> targeting <ref>` | The queue. `<ref>` is `<missing metadata>` or `<malformed metadata>` where the queue's own record of its ref is absent or unreadable. |
| `  8e28b742 two  (1 operation)` | One queued commit, oldest first, at most ten: the first eight characters of the patch id, the first line of the message and the number of operations. A control character in a message is shown escaped (`\u{1b}`). |
| ``  and <n> more: `prikk status --format json` lists all of them`` | Ends a queue of more than ten. |
| `warning: active patches (<n>) at or above the recommended threshold (<t>); …`, or `… the configured hard limit (<l>); …` | The queue has reached a threshold. |
| `warning: the next commit or seal will refuse: <reason>` | The next `commit` or `seal` would refuse, and the reason is the one that write would give: a damaged last commit, a damaged record anywhere in the queue (the reason ends *`prikk verify` names the way out*), or an incomplete end (it names `prikk doctor --repair-wal-tail`). The exit code stays `0`. |
| `note: a queued commit was already written but not confirmed` | Where there is no refusal warning: a queued commit was written durably and never confirmed. A command may have stopped after its own write, or an older prikk wrote it; the note cannot tell the two apart. |

Only where the marker of an interrupted materialization names no target (its target line is missing or torn) are two commands named, on the current branch: `checkout --patch-materialize` and `branch switch`. Where the branch has no published history, only the switch is named.

`--format json` is `status-report-v1`; its fields are at [the JSON reference](../json.md#status-report-v1). It lists every queued commit in `queue.patches`, not ten. Where the text says `<missing metadata>` or `<malformed metadata>`, `queue.target_ref` is `null` and `queue.target_ref_status` is `missing-metadata` or `malformed-metadata`. The last two rows of the table have no JSON field.

`queue.next_commit_refusal` is the same reason as a string, and `null` where nothing refuses (also for an empty queue).

`queue.already_sealed` is `{"block_id": "<id>", "route": "prikk seal --allow-no-audit"}` when a `seal` published its block and stopped before it cleaned the queue, and `null` otherwise. It means that the queue is the patches of `block_id`, which the ref already points at. So `queue.patches` lists what that block sealed, not new work, and `route` finishes the cleanup. `verify` calls the state `PRIKK-VERIFY-REF-ACTIVE-CLEANUP-PENDING`; see [troubleshooting](../../guide/troubleshooting.md#prikk-verify-ref-active-cleanup-pending).

## `worktree-status`

```sh
prikk worktree-status [path] [--ref REF] [--format json]
```

`worktree-status` answers "what would the next commit author?" and "what would it refuse?" It writes nothing in the worktree.

### What `worktree-status` does

It compares the worktree with the baseline `prikk commit` would author against: the sealed node-addressed lineage of the selected ref, with the queued (unsealed) commits folded on top. So it answers "what would the next commit author?", not merely "what differs from the last seal?"

It reports missing, modified, untracked and unsupported paths, the refused paths and declarations, the skipped nested repositories, and whether the worktree is behind its branch. A patch is authored by `prikk commit`, not by this command. To see the content of what `commit` would author, use [`prikk diff`](read.md#diff): a file this command calls *untracked* is an `added` entry there.

The scan is conservative:

- `.prikk/` metadata is ignored.
- The path-safety checks are reused ([path and worktree safety](../path-safety.md)). A name that is not NFC, or that has a character the path rules refuse (a zero-width joiner, a bidirectional control, a noncharacter), is listed with `authoring: refused` and the reason. Non-ASCII names are supported at repository format 8 and later.
- A path matched by a `.prikkignore` rule at the repository root never appears in the untracked list ([Ignoring Files](../../guide/ignore.md)).
- Nothing is written in the worktree. Under `.prikk/`, the baseline derivation this command shares with `prikk commit` refreshes the rebuildable cache (`cache/lifecycle-state.v1`), which is best-effort and never authoritative. [`prikk diff`](read.md#diff) uses the same derivation with that refresh switched off, and writes nothing at all.

#### A mode change is a change

`commit` records one thing about a file's permissions: whether it is executable. A tracked file whose executable bit differs from the baseline is `modified`:

```
  modified build.sh — tracked file mode differs from the baseline (now executable)
```

The detail ends *(no longer executable)* the other way. It reads *tracked file bytes and mode differ from the baseline (…)* where both changed.

Other permission bits are not recorded, so `chmod 600` or a `umask` of `002` leaves a file clean. `branch switch`, the checkouts and the commands that move the current branch judge by the same rule, and name `(mode)` when they refuse.

Where the platform has no executable bit (Windows), or the filesystem cannot keep one (FAT and exFAT: a `chmod` there is forgotten), there is no mode to differ, and `commit` records none.

#### A nested repository is skipped, and named

A `.prikk` below the worktree root (`sub/.prikk/`) is another repository's own directory. `prikk commit` never reads it, at any depth, and `worktree-status` does not either: its files are not listed as untracked, and the worktree is clean when that is the only difference. It is named, so that a clean answer is not a silent one:

```
worktree: clean against baseline
skipped paths: 1
  skipped sub/.prikk — a nested repository's own `.prikk`: it is not part of this repository, and commit never reads it
```

The two lines are printed only when there is one. In `--format json` the same is `skipped`, always written ([fields](../json.md#worktree-status-report-v1)).

A `.prikkignore` rule that covers the directory (`sub/.prikk`, or `sub/`) silences the line, in the text, in `skipped` and in `commit`'s sentence. The directory is still never read. A rule for another path does not silence it.

A file beside the nested directory (`sub/a.txt`) is an ordinary file and is listed. `commit`'s *no node-addressed changes* names the same paths.

#### The worktree is behind its branch

`ref:` is the ref the report is about (`--ref`, or the current branch), and `current branch:` is the branch the worktree is on. When a command has moved that ref after the files were written, a file the ref gained is not a deletion of yours. The text says so once, and does not list each such file as `missing`:

```
worktree: behind heads/main (it changed since this worktree was last written from it); run `prikk branch switch <the current branch>` (`prikk status` names the current branch) to catch up
```

Where it can, the line says what the ref did after that. This is a branch that deleted a file this worktree still holds:

```
worktree: behind heads/main (since this worktree was last written from it, heads/main deleted 1 file(s) that are still here: extra.txt); run `prikk branch switch <the current branch>` (`prikk status` names the current branch) to catch up
```

A branch that added files says `added <n> file(s) that are not here yet, which is not a deletion of yours`. Where the ref's sealed tip is unchanged and only its queue differs, and the queue adds files this worktree lacks, the line says `its queue holds <n> commit(s) this worktree was not written with`, and names `prikk seal --allow-no-audit --ref <ref>`, then `prikk branch switch <ref>`. The branch switch then brings the files up to date.

In `--format json`, `behind_ref` is the ref the worktree is behind. `changes` is not reduced: the `missing` entries stay in it.

### Options of `worktree-status`

| option | meaning | default |
|---|---|---|
| `path` | The repository's root directory. | The current directory. |
| `--ref REF` | The local branch (`heads/<name>`) to compare the worktree with. | The current branch. |
| `--format json` | Print `worktree-status-report-v1` instead of text; `json` is the only value. | Text. |

### What `worktree-status` refuses

| What it prints | Exit | Way out |
|---|---|---|
| `unknown worktree-status argument: <arg>`, `worktree-status accepts at most one path`, `duplicate --ref flag`, `duplicate --format flag` | `2` | Give one path, and each flag once. |
| `worktree-status --ref must not be empty`, or `worktree-status --ref "<x>" is neither a ref name (heads/…, tags/… or remotes/…) nor a block id (64 lowercase hex characters)` | `2` | Give `heads/<name>`. |
| `worktree-status --format does not support "<value>"`, `worktree-status --format requires a value` | `2` | `json` is the only value. |
| `precondition not met:` and *no prikk repository at \<path\>* | `1` | Give the repository's root as `path`, or run the command in it. |
| `precondition not met: ref <ref> does not exist in this repository` | `1` | Give an existing local branch. The current branch of a repository that has sealed nothing is answered, named or not. |
| `invalid name: ref <x> is not a local branch ref; expected heads/<name>` for a block id; `invalid name: ref namespace is reserved: <ref>` for a tag or a received ref | `1` | `--ref` takes a local branch only. |
| `precondition not met: .prikk/current-branch names <ref>, which does not exist; …` | `1` | Without `--ref`, the default is the current branch. Give `--ref heads/<name>`, or run `prikk branch switch heads/<name>` to a branch that exists. |
| `worktree has changes against the baseline` | `1` | Not a refusal of the command: the report above it lists the changes. |

With `--format json`, a refusal that is not a usage error is also printed as `refusal-v1`; a missing ref or a point that is not a local branch has the id `point-not-found` ([Refusals and JSON](../commands.md#refusals-and-json)).

### Output of `worktree-status`

```
…
ref: heads/main
current branch: heads/main
tracked files: 2
unchanged files: 1
missing files: 1
modified files: 0
untracked files: 1
unsupported paths: 0
refused paths: 0
worktree: changed against baseline
  missing build.sh — tracked file is absent from the worktree
  untracked n.txt — worktree file is not in the baseline
live rename declarations: 0
note: use `prikk commit -m <message>` to author node-addressed worktree changes; text nodes use deterministic arbitrary-span EditText
```

A clean worktree prints `worktree: clean against baseline` and exits `0`. A worktree that differs from the baseline prints the report, then `error: worktree has changes against the baseline` on standard error, and exits `1`. The first word of an entry line is its change kind: `missing`, `modified`, `untracked` or `unsupported-path`.

`--format json` is `worktree-status-report-v1` ([fields](../json.md#worktree-status-report-v1)). It is the same report, and the exit code does not depend on the format.

Where the active WAL holds queued commits for another ref, the text ends with a note: `the active WAL has queued (unsealed) patches for <ref>, not <ref>` (`queued_elsewhere` in JSON). That work is not shown in the report, and an untracked file may be exactly that work. Do not delete a file on this report alone; see [`prikk status`](record.md#status).

#### What the next commit would refuse

Answering "what would the next commit author?" includes the paths it would not author. Every change entry carries an authoring verdict beside its change kind, and a refused entry carries the reason `prikk commit` would print for it:

```
…
modified files: 1
…
unsupported paths: 0
refused paths: 1
worktree: changed against baseline
  modified a.txt — tracked path is not a regular file [refused: precondition not met: a.txt: worktree symlink authoring is out of scope]
```

Three things about that line are deliberate:

- `refused` is not a change kind. The entry is `modified` and refused. The refusal is a bracketed suffix, so the first word of an entry line is always the change kind.
- `refused paths` is not `unsupported paths`. An unsupported path is an unrepresentable name; a refused path is a representable name whose worktree entry cannot be authored. The example above is one without being the other, which is why the two counters sit side by side.
- The reason is `commit`'s own. Both commands ask one shared classifier, so the string here is the string `prikk commit` prints.

In `--format json` the same facts are `refused_count` and, on each change, `authoring` and `refusal` ([fields](../json.md#worktree-status-report-v1)).

A dangling symlink (one whose target does not exist) is refused too. Presence is checked without following the link, so the path reports as `modified` and refused rather than as `missing`, which is what `prikk commit` sees. A path that is absent is still `missing`, with no refusal.

An unrepresentable name is refused too. A file whose name no repository path can hold (a backslash in it, or bytes that are not UTF-8) stays an `unsupported-path` entry, and carries the refusal `prikk commit` gives that name. In `--format json`, `path` is repo-relative for every kind except `unsupported-path`. For that kind it is the file's OS name relative to the worktree root, rendered lossily (an invalid byte becomes `U+FFFD`): no repository path exists for it, and the absolute path on this machine does not belong in a repository-scoped report.

Every live declaration says what the commit will do with it. A `prikk mv` declaration is not a property of any single path's entry, so it is reported on its own line, with the resolution the next `prikk commit` will reach:

```text
…
live rename declarations: 1
  notes.md -> docs/notes.md [refused: notes.md -> docs/notes.md: the source is present in the worktree again, so the declared move is not what the worktree holds. Run `prikk mv docs/notes.md notes.md` to drop the declaration, or `prikk mv notes.md docs/notes.md` to make the move again]
refused declarations: 1
…
```

The resolution is one of these:

| Resolution | What the next commit does |
|---|---|
| `rename` | It authors a rename. The line says `(content also changes)`, `(mode also changes)` or `(content and mode also change)` where the destination differs from the source node's baseline, because `commit` authors those beside the rename. |
| `deletion` | It authors the source as a deletion. The destination is gone, or a directory stands there: either way it is not a file. |
| `deletion-ignored` | It authors the source as a deletion. `.prikkignore` excludes the destination; this is decided from the rules, whatever kind of entry is there. |
| `never-tracked` | It drops the declaration: the source was never a node. |
| `refused` | It refuses the whole commit, with that message. |

In `--format json` each declaration carries `resolution`, `refusal`, `content_changed` and `mode_changed`, and the top level carries `refused_declaration_count` ([fields](../json.md#worktree-status-report-v1)).

`content_changed` and `mode_changed` are booleans only when the destination is a regular file. They are `null` when the resolution is not a rename, and when the destination is a symlink, a FIFO or a socket. Such a destination is never opened (reading a FIFO would wait forever), and a symlink is not followed to compare its target. `prikk commit` refuses over that path anyway (`worktree symlink authoring is out of scope`, or `worktree entry is not a regular file`).

`refused_count` and `refused_declaration_count` are separate on purpose, and `clean` can be true while a declaration is refused. A worktree whose declared move was undone with a shell `mv` matches its baseline byte for byte, and the command exits `0`. `prikk commit` still refuses, because the declaration contradicts what the worktree holds. So read the commit's prospects as "`refused paths: 0` and `refused declarations: 0`"; either one alone is only half the answer. The resolution comes from the same classifier `prikk commit` obeys, so the two commands cannot disagree about a declaration. See [Declared Moves](../../guide/recording.md#declared-move-and-rename-authoring).

## `commit`

```sh
prikk commit [--from-worktree] [--text-edits] [--ref REF] -m|--message <message>
```

`commit` records what changed in your worktree as one patch, signed with your author key, and queues it in the active WAL. [`seal`](#seal) publishes the queue.

### What `commit` does

`commit` authors what [`worktree-status`](#worktree-status) lists against its baseline. [Recording Your Work](../../guide/recording.md#operation-mapping) says how each change becomes an operation, and [`mv`](#mv) declares a move.

#### Which files `commit` reads again

`commit` keeps a cache, `.prikk/cache/commit-index.v2`. It skips reading a file only where the file's size, modification time, change time and identity are those it recorded. The change time (`ctime`; `ChangeTime` on Windows) is set by the file system at every write and metadata change, and the calls that restore a file's timestamps do not set it. The identity is the volume and the file (device and inode).

So a file rewritten with the same length and the same modification time is read, and its edit committed: extracting an archive with fixed timestamps again, `cp -p` and `rsync -t` do that. A `chmod`, a `touch` or a copy of the whole repository costs one more read of the files concerned and records nothing they did not change.

**Where this still cannot tell:** a file system that keeps no change time of its own (FAT and exFAT may not), and, on Windows, a program that sets `ChangeTime` itself. The edit is then left out of the commit. [The commit-index entry in the troubleshooting guide](../../guide/troubleshooting.md#prikk-doctor-commit-index-divergence) says how `verify` and `doctor` report it and how to rebuild the cache.

A file written inside the file system's current timestamp tick gets no entry in the cache. An entry is left out when the file's modification time or change time is not older than the file system's own clock at the moment `commit` took its lock. That clock is the creation stamp of the lock file, so the comparison holds on a coarse-clock file system too. The next `commit` reads that file once; nothing else changes.

#### Names that are not ASCII

`commit` records a non-ASCII name in a repository of format 8 or later if the name is in Unicode normalization form C (NFC), and never rewrites a name for you. A name it refuses is under [What `commit` refuses](#what-commit-refuses). [Paths](../path-safety.md#unicode-paths-by-platform-and-command) lists each case by platform and command. Reading history never asks for NFC: both spellings of one visible name are valid stored history.

`worktree-status` reports each decision, for a file that is not in the baseline:

| the name | `kind` | `authoring` |
|---|---|---|
| non-ASCII, in NFC, in format 8 or later | `untracked` | `authored` |
| not in NFC (format 8 or later), or any non-ASCII name in format 6 or 7 | `untracked` | `refused`, the reason in `refusal` |
| holds a character of the decode table | `unsupported-path` | `refused` |

An importer (`bundle import`, `bundle preview`, `archive import`, `sync accept`) refuses an artifact that carries a non-ASCII path when the receiving repository is format 6 or 7, whatever format the artifact declares, naming `prikk format upgrade` and writing nothing. `archive import` and `sync accept` name the path; `bundle import` and `bundle preview` name the format the bundle declares. [`bundle`](share.md#bundle) lists its refusal id for the first three. See [Paths](../path-safety.md).

### Options of `commit`

| option | meaning | default |
|---|---|---|
| `-m`, `--message <message>` | The message of the patch. It must not be empty. | required |
| `--ref REF` | The ref the patch is authored for, as `heads/<name>`. A ref with no history yet is published by the first `seal`. | the current branch |
| `--text-edits` | Accepted and changes nothing: the kind of the existing node decides. | none |
| `--from-worktree` | Accepted and changes nothing: authoring from the worktree is the only behavior. | none |

### What `commit` refuses

Each refusal exits `1`, except a usage error, which exits `2`. Nothing is queued.

| first words | way out |
|---|---|
| `commit requires -m <message>`, `commit message must not be empty`, `commit --ref must not be empty`, `unknown commit argument: <arg>`, a flag given twice (exit `2`) | Give the message and a known option. `commit` has no `--format json`. |
| `author signing is required: no seed at <path>` | The sentence names the way: `prikk setup`, `prikk key generate`, or `PRIKK_AUTHOR_SEED_FILE`. |
| `author key <id> was retired in this repository` | See [Retiring an author key](../trust-threat-model.md#retiring-an-author-key-and-work-taken-back). |
| `precondition not met: worktree has no node-addressed changes to commit` | [Troubleshooting](../../guide/troubleshooting.md#error-precondition-not-met-worktree-has-no-node-addressed-changes-to-commit). |
| `precondition not met: <name>: this name is not in Unicode normalization form C (NFC)` | The sentence gives the NFC spelling, both written with `\u{..}` because the two look identical. Rename the file to it, then commit again. |
| an NFC and an NFD spelling of one name side by side | The refusal names both. Rename one. |
| `invalid name:` with the character named, for example `U+200D` (a control, a noncharacter, ZWJ or ZWNJ, a bidirectional control, another invisible format character) | It names the character, in every format. Rename the file. No upgrade is suggested, because an upgrade would not help. |
| `COM¹ COM² COM³ LPT¹ LPT² LPT³` | Windows device names, refused like `COM1`. Rename the file. |
| a non-ASCII name in a format-6 or format-7 repository | The sentence names `prikk format upgrade`. |
| a symlink, or another entry that is not a regular file | [What the next commit would refuse](#what-the-next-commit-would-refuse). |
| `precondition not met: refusing to commit: <ref> is now at …` | The path is stale against the worktree's record: [A stale path refuses `commit`](#a-stale-path-refuses-commit). |
| `precondition not met: a switch of <ref> stopped part-way` (or *a checkout of …*) | [The interrupted marker](#the-interrupted-marker). |
| `lock conflict: active lock already exists` | [One lock for every command that writes the worktree](#one-lock-for-every-command-that-writes-the-worktree). |
| ``precondition not met: active WAL has <n> queued patches, at or above the configured limit (<m>); run `prikk seal` before committing again`` | `seal`. The limit is `PRIKK_ACTIVE_PATCH_LIMIT`: [How many commits can I queue before sealing?](../../guide/faq.md#how-many-commits-can-i-queue-before-sealing) |
| `precondition not met: active WAL is owned by <ref>; requested ref <ref>` | The queue belongs to one ref. The sentence names `uncommit <id>` and `seal --allow-no-audit --ref <owner>`. |
| `precondition not met: <ref> is closed` | `prikk branch reopen <ref>`, or work on another branch. |
| ``integrity error: active WAL has <n> trailing partial bytes; run `prikk doctor --repair-wal-tail` before committing``, and ``integrity error: a queued commit you were told had succeeded (sequence <n>) is no longer present at all`` | The sentence names the repair. [Doctor Issue Catalog](../integrity-recovery.md#doctor-issue-catalog) lists the reports. |

### Output of `commit`

`commit` prints text only. The first line, the patch id and the counts are always there, then one line per operation:

```text
recorded worktree patch in active WAL
baseline ref: heads/main
patch id: 43ab4d65c21578429e1c3054786d369337aa2f5a0f71068132c000585f596522
WAL sequence: 1
operations: 2
referenced blobs: 2
text edits: 0
  create-file a.txt
  create-file b.txt
```

A declared move that did not become the rename it asserted gets a `  declaration <old> -> <new>: …` line, and a move made without `mv` gets a `hint:` line after the operations: [What a commit does with a live declaration](../../guide/recording.md#what-a-commit-does-with-a-live-declaration) shows both.

A file whose object is over the per-object bound (256 MiB: the file's bytes and 69 of header) gets one `note:` after everything else, with the exit code unchanged and nothing refused: it names each file and its size, and gives the way out. [A file too large to share](../../guide/recording.md#a-file-too-large-to-share) shows it, and says what the note leaves out.

## `uncommit`

```sh
prikk uncommit <patch-id> [--plan-only]
```

`uncommit` takes your newest queued commit back out of the queue. It is the inverse of `commit` for work that has not been sealed. Nothing is wrong when you run it: it is not a repair, and it shares no verb with `doctor --discard-damaged-commits`. Sealed history is never touched; for that, see [`rollback-draft`](undo.md#rollback-draft).

### What `uncommit` does

The patch leaves the active WAL and is kept in the recovery log. The files in your worktree are not changed, so the next `commit` includes them.

#### Which commit can be taken back

Only the newest queued commit, and only from a healthy queue. A patch with others queued after it is refused, naming them: take those back first, newest first. A sealed patch, a block, any other object and an unknown id are each refused by what the id is. A rollback draft that is queued and not sealed is a queued commit: `uncommit` takes it back like any other, and you can run [`rollback-draft`](undo.md#rollback-draft) again.

Committing a change again gives it a new patch id only where the patch is new. A file created again is a node minted again, and another message is another patch. An edit of the same file with the same message is the same patch and has the same id: a patch id covers the operations, the purpose and the message, not the patch before it.

#### What the plan says

The plan lists the patch's operations and, for each, whether the worktree still holds the change (so the next `commit` authors it again) or not (so it does not). `--plan-only` takes the same lock as a run, writes nothing and prints what a run prints.

A rename is put back into the rename declarations, so the next `commit` authors a rename again, keeping the file's identity, and not a delete and a create. A rename declared after the commit that overlaps one of the patch's refuses, before anything is written. `commit` does not author a symlink, so a patch from another producer that holds one is told so.

#### The write, in order

1. The active lock `commit` takes.
2. The plan, derived again under the lock.
3. The renames, merged back.
4. The WAL, cut at the patch's frame; the bytes are saved to the recovery log first.
5. The commit witness, rewritten over what stays. When nothing stays, `ref-name` is cleared, as `seal` clears it, so the session reads as an empty queue.
6. The worktree's record, last, and only when it equals the queue as it stood.

Each recovery entry is saved just before the write it undoes.

#### What stays

The patch stays in the recovery log and the blobs it wrote stay in the object store. Committing the same file again reuses a blob. **No command removes them.** `prikk verify` and `doctor` count a blob that nothing else reaches as one `unreached content:` line: it is not a warning, `verify` exits `0`, and it never says a trust was not checked, because nothing was published under a blob.

`prikk archive export` leaves them out of a copy, and an archive imported into a new repository is the way to a store without them ([backup and restore](../../guide/backup-restore.md#what-an-archive-leaves-out-and-how-to-get-a-store-without-a-taken-back-commit)). An object over 256 MiB that nothing reaches is left out of the archive like any other. If a commit held a password, change the password.

#### An interrupted run

If a run was interrupted, typing `prikk uncommit <patch-id>` again finishes it and says so: ``commit <id> is already out of the queue; finishing an interrupted `prikk uncommit` (recovery run <run>)``. The state is recognised from the WAL, the witness and the worktree's record, never from the recovery log, which only names the run.

Between the WAL cut and the witness rewrite, `verify` and `doctor` read the queue as one that lost an acknowledged commit ([`PRIKK-DOCTOR-COMMIT-WITNESS-ACKNOWLEDGED-LOSS`](../integrity-recovery.md#doctor-issue-catalog)) and say that running `uncommit` again finishes it.

When the recovery log holds an `uncommit` run that cut the patch out, the re-run names it. When it holds none, the same state is what a lost acknowledged commit looks like, and the re-run says both: ``commit <id> is already out of the queue (an interrupted `prikk uncommit`, or an acknowledged commit that was lost); taking it out of the record``. It then takes the commit out of the record. The log chooses the wording, never the action.

A re-run after completion says the patch is not queued and names the run.

#### The undo

`prikk doctor --recovery-restore <run>` puts the WAL, the witness, `ref-name`, the worktree's record and the rename declarations back byte for byte. It refuses once anything has changed after the run (a commit that landed, say) and says which file moved. Its closing sentence follows the kind of run it undid: after an `uncommit` it says the commit is queued again, and only after undoing a damage repair does it say the damage is back.

#### Beside `sync seal --claim`

A queued commit blocks it (`sealing from an accepted claim requires an empty active WAL`), so taking the commit back clears that refusal. The files stay in the worktree, and `sync seal` onto the current branch refuses only a file where an incoming file goes, naming it (`<n> file(s) are in the way of <ref>'s files: <path> …`, nothing written): move that one aside before sealing the claim. A file at another path, or one with the bytes the claim writes there, is not in the way.

### Options of `uncommit`

| option | meaning | default |
|---|---|---|
| `<patch-id>` | The id (64 hexadecimal characters) of your newest queued commit. `prikk status --format json` lists the queued commits. | required |
| `--plan-only` | Print the plan and write nothing. | off |

### What `uncommit` refuses

Each refusal exits `1`, except a usage error, which exits `2`. Nothing is changed.

| first words | way out |
|---|---|
| `uncommit requires <patch-id>`, `uncommit: "<x>" is not a patch id`, an unknown or repeated argument (exit `2`) | Give the id of a queued commit. |
| `precondition not met: <id> is not the newest queued commit: <n> patch is queued after it` | Take those back first, newest first. |
| `<id> is a patch sealed into a block, not a queued commit` | `prikk rollback-draft`. |
| `<id> is a block, not a queued commit` (also *a ref-state*, and the other kinds of object); `<id> is not queued, and no object in this repository has that id` | `prikk status --format json` lists the queued commits. |
| `<id> is not queued: `prikk uncommit` already took it out (recovery run <run>; …)` | The run is done. `prikk doctor --recovery-restore <run> --plan-only` says whether it can be put back. |
| `precondition not met: the queue is not in a state this command acts on: the commit record or the end of the queue is damaged` | `prikk doctor --repair-tails --plan-only`. A queue that `verify` reports as damaged, or as having lost an acknowledged commit, refuses with that report's own sentence and its own `doctor` verb. |
| `worktree materialization was interrupted, so the worktree is not verified against its baseline` | The sentence names the command that finishes the stopped run. |
| a publication that is not complete | The sentence names `prikk seal --allow-no-audit` or `prikk ref complete`. |
| `lock conflict: active lock already exists` | [One lock for every command that writes the worktree](#one-lock-for-every-command-that-writes-the-worktree). |

### Output of `uncommit`

`uncommit` prints text only, with the exit codes of the other repairs: `0` done, `1` refused, `2` usage. It has no `--format json`.

```text
commit 071430cc357b38ef90fd843cfc9cc5834bb680ccd5e5febe8e41fd0529b12c2b (sequence 2 on heads/main)
message: two
  create-file c.txt -- the worktree still has it; the next `prikk commit` authors it again
it leaves the queue and is kept in the recovery log (358 bytes); 1 queued commit remains
your files in the worktree are not changed
what the commit wrote stays in this repository (the patch in the recovery log, 1 blob(s) in the object store): committing the same file again reuses it, `prikk verify` lists what nothing else reaches as unreached, and no command removes it. `prikk archive export` leaves it out of a copy; a password that was committed should be changed
the worktree's record is brought up to date with the queue
commit taken back; undo with `prikk doctor --recovery-restore 2f904324f47a9cbb` (it refuses once anything has changed since)
```

With `--plan-only` the last line is `plan only -- nothing written`. Where the queue is left empty, a line says its owner is cleared, as `seal` clears it.

## `mv`

```sh
prikk mv <old> <new>
```

`mv` moves a file and declares the rename, so the next `commit` authors a rename and keeps the file's identity. Where `<old>` is already moved on disk, it records the declaration alone. The four worktree states, the lock and the refusals are at [Declared Move and Rename Authoring](../../guide/recording.md#declared-move-and-rename-authoring).

## `seal`

```sh
prikk seal --allow-no-audit [--ref REF]
```

`seal` publishes the queued commits as one block, signed with your maintainer key, and moves the branch to it. The queue is then empty.

### What `seal` does

`seal` takes the active lock, then publishes the queue to the ref it belongs to. A branch with no history yet gets its first block from `seal`. [Seal Publication Flow](../durability-recovery.md#seal-publication-flow) lists the steps in order and what a crash leaves.

If an earlier `seal` stopped after it published and before it cleaned the queue, the queue holds the patches of the block the ref already names. Running `seal` again finishes the publication and the cleanup and seals nothing twice.

After the publication `seal` writes the worktree's record to name the new block, when the record matched the queue that was sealed ([The recorded baseline](#the-recorded-baseline)).

After a command that writes a branch was stopped, run `prikk verify` before anything else; the way out depends on what it names: see [the entry](../../guide/troubleshooting.md#after-a-command-that-writes-a-branch-was-stopped).

### Options of `seal`

| option | meaning | default |
|---|---|---|
| `--allow-no-audit` | Required. prikk has no audit plugins, so the flag says that you seal without one. | none |
| `--ref REF` | The ref to publish to, as `heads/<name>`. A queue seals only onto the ref it belongs to. | the current branch, read under the lock |

### What `seal` refuses

Each refusal exits `1`, except a usage error, which exits `2`. Every refusal below comes before the first write.

| first words | way out |
|---|---|
| `seal scaffold requires --allow-no-audit`, `unknown seal argument: <arg>`, `duplicate --ref flag` (exit `2`) | Give `--allow-no-audit` and a known option. `seal` has no `--format json`. |
| `invalid name: ref <x> is not a local branch ref; expected heads/<name>` | Name a branch as `heads/<name>`. |
| `maintainer signing is required: no seed at <path>` | The sentence names the way: `prikk key generate --out <path>`, `prikk setup`, or `PRIKK_MAINTAINER_SEED_FILE`. |
| `maintainer signer key id <id> is not trusted by policy` | The sentence names `prikk trust maintainer add --key-id <id> --public-key <hex>`, or a key this repository has adopted. |
| `active WAL has no patch records to seal` | `commit` first. |
| `active WAL is owned by <ref>; requested seal ref is <ref>` | The sentence names `prikk seal --allow-no-audit --ref <owner>`, which seals that queue onto its own ref. |
| `precondition not met: <ref> is closed` | `prikk branch reopen <ref>`. |
| `active WAL has <n> trailing partial bytes; run verify/doctor before seal`, `active WAL has a damaged record; run verify/doctor before seal`, acknowledged damage the commit witness names | `verify` and `doctor` name the repair: [Doctor Issue Catalog](../integrity-recovery.md#doctor-issue-catalog). |
| another ref's publication is incomplete | The sentence names the command that finishes it, `prikk ref complete` where it is a genuine lead. |
| a block that would build on history this repository does not trust | The sentence names the way out: [Trust and Threats](../trust-threat-model.md). |
| `lock conflict: active lock already exists` | [One lock for every command that writes the worktree](#one-lock-for-every-command-that-writes-the-worktree). |

### Output of `seal`

`seal` prints text only:

```text
sealed active WAL into block
patches: 1
block id: 6e7f279edf2ae042f6d678787483cb6320ac9d772c0f5492f335ee2cb2d7f3d3
heads/main RefState: 1aa14c4f832a540cc3c9a2c1232dcee6850ccae6a66a4f513c80e8d479801a18
```

## The worktree's record

The worktree's record is what this worktree was last made to match. It is worktree-local operational state, like the interrupted marker beside it: never part of a versioned object, and `verify` does not look at it. The commands below judge the worktree against it.

### The interrupted marker

A command that writes the worktree marks it first and clears the mark when it is done. Only the run that finishes a stopped one clears the mark. While a mark is left, `commit` refuses and names the one command that finishes the stopped run, as `status` and `doctor` do.

Until that run is finished, these refuse before writing anything when they would write another ref: `branch switch`, both forms of `checkout --patch-materialize`, `checkout --snapshot-materialize`, `merge`, `branch create --from`, `sync seal`, and `archive import --adopt` and `bundle import --adopt` into the current branch. The refusal is ``precondition not met: a switch of <ref> stopped part-way; run `prikk branch switch <ref>` to finish it first, then run this command again``. For a stopped checkout it reads *a checkout of …* and names `prikk checkout --patch-materialize --ref <ref>`, or `--patch-materialize-delete` where that was the stopped run.

Over a stopped switch or a stopped `--patch-materialize-delete`, `checkout --patch-materialize` and `--snapshot-materialize` refuse even for the same ref: they remove no file.

A command that would not finish the run neither closes nor moves the stopped run's ref. `branch close` of it, `rollback-draft --append-inverse` onto it, and `merge` or `sync seal` onto it from a worktree on another branch refuse in the same sentence.

Into the current branch, where the stopped run is that branch's own, `merge`, `branch create --from`, `sync seal` and the `--adopt` imports finish it. They write the new tip in full, remove what it lacks and clear the marker, and refuse, naming the stopped run's command, where you changed the worktree. `seal` and `ref complete` are not refused.

Four cases differ from this.

- **It names a tag** (`tags/<name>`): only a marker that 0.63.0 to 0.72.0 left, after a `checkout` of a tag set it and then refused (0.73.0 refuses a tag before it writes anything). It counts as a marker that names no target, which is the next case: the commands named are the current branch's. The way out is in [the entry on an interrupted worktree materialization](../../guide/troubleshooting.md#error-precondition-not-met-worktree-materialization-was-interrupted-so-the-worktree-is-not-verified-against-its-baseline-and-nothing-can-be-committed-run-command-to-finish-it-).
- **It names no target** (a crash tore the line). The two commands the refusal names are the current branch's: `prikk checkout --patch-materialize --ref <the current branch>` and `prikk branch switch <the current branch>`. Either writes the branch's files again and clears the marker, and a switch to another branch is not refused.
- **An older prikk left it** after a stopped `checkout --patch-materialize-delete`: it names the non-delete checkout. Where that checkout refuses naming files it would leave, run the `prikk branch switch <ref>` it names.
- **The current branch has no published history** (a stopped first `merge`, `branch create --from`, `sync seal` or `--adopt` import onto it, or an `archive import --adopt` that an older prikk cancelled). `commit`, `status` and `doctor` name `prikk branch switch <the current branch>`. That switch says `an interrupted command published nothing for <ref>, and nothing is left to write to the worktree; the marker is cleared.` and writes no file. Run the stopped command again.

### One lock for every command that writes the worktree

Every command that writes the worktree takes the active lock before it reads what it will write ([the list is at Locking](../concurrency-locking.md#active-session-locking)). A second one waits as [Waiting for a lock](../commands.md#waiting-for-a-lock) says, then refuses with ``lock conflict: active lock already exists``. `mv` adds ``nothing was moved or declared``. A patch checkout also refuses while an `archive import` is unfinished, as every other writer does.

A killed run of any of them leaves `active.lock`, and every writer says so until the lock is cleared ([Stale Locks and Manual Cleanup](../concurrency-locking.md#stale-locks-and-manual-cleanup); `prikk unlock` lists the locks). After that:

- a stopped checkout is finished by the command `status` names;
- a stopped `mv` is finished by running the same `mv` again, which declares a move already made;
- a stopped `branch close` is run again, or, where `doctor` names it, finished by `prikk ref complete heads/<name>`, after the ref's and the containers' locks, which `prikk unlock` lists, are cleared too.

### The recorded baseline

`setup` and `init`, `branch switch`, both `checkout --patch-materialize` and `--snapshot-materialize` writers, `commit` and `seal` each record what this worktree was last made to match. That is a ref's sealed tip block (or none, for an unborn ref) plus a content identity over whichever of the active WAL's queued patches are folded on top, in their own order. It is not a bare count, so a `doctor` repair that removes one specific queued patch is told apart from an identical commit retried after a crash.

`seal` advances the record only when the worktree already matched the fold it sealed. A fold the worktree was never written to match, the one `rollback-draft --append-inverse` queues, leaves the record where it was.

#### A record that is absent or ignored

A record that is empty, unreadable or names a block this repository does not hold leaves `commit`'s guard off until something rewrites it. A record whose line is still readable (zero or random bytes after it, its final newline missing) is not ignored and is not reported.

`prikk branch switch <the current branch>` rewrites it when the worktree is clean against the branch: no tracked file modified, missing or unsupported, and no live rename declaration. Untracked files do not count. It prints `recorded the worktree's baseline for <ref>` beside its usual `already on <ref>`, and changes no file. When the worktree is not clean it writes nothing.

`doctor` warns (`PRIKK-DOCTOR-WORKTREE-RECORD-IGNORED`, exit `0`) naming that command only when it would restore the record, by the same predicate the command uses. A worktree that is not clean gets no notice, because `commit`'s own refusals already cover that state and a warning with nothing to type is noise.

### A stale path refuses `commit`

`commit` (and `commit --ref <x>`) refuses to author over a path that is stale against this worktree's own record, unless the worktree already holds the live state for it. Stale means a change of content, mode, kind, presence, or the node the path belongs to. This holds in the same way whichever ref the record itself names.

The refusal comes before anything is authored and names every such path: ``precondition not met: refusing to commit: <ref> is now at <state>, and this worktree was last written from <state>; …; run `prikk branch switch <ref>` to bring the worktree up to date, then commit again``. Every command the refusal names, run as written, is followed by the same `commit` going through, or by a refusal of its own that says why. A refused `commit` leaves `.prikk` unchanged except for its cache, as `worktree-status` itself does.

When only the branch's queue differs from the record, the live side counts its queue: `<ref> is now at <state> with <n> queued patch(es) folded on top`. The sentence then begins `<ref>'s queue holds <n> commit(s) this worktree was not written with`, and the first way out is `prikk seal --allow-no-audit --ref <ref>`, then the switch.

Which command the refusal names depends on the ref:

- **Onto the current branch:** `prikk branch switch <the record's own ref>`, with the ref the record names substituted literally (the record is an accurate description of what the worktree physically holds). Where the ref being committed onto is itself published, it names also the self-switch, `prikk branch switch <the current branch>`.
- **Onto any other ref** (`commit --ref <x>`, `<x>` not the current branch): only `prikk branch switch <x>`, with `<x>` substituted literally. Switching to the record's ref or to the current branch would change nothing there, and the same commit would refuse again.

A path missing from the worktree that the record never explains reads "not in this worktree, and never were". That is the deletion-shaped case: a command moved the ref without writing the worktree, or `commit --ref <other>` ran from a worktree recorded against a different branch.

A path the worktree still holds, whose content, mode or node disagrees between the record and the ref's current state, reads as the worktree holding content that does not match the ref's current state. Authoring it would either revert whatever moved the ref underneath this worktree, or record a conflict (the worktree holding a third state) as an ordinary edit. Either way the commit refuses rather than guess.

Staleness is judged per path, in states, never by comparing ref names. Committing onto a ref other than the one the record names is ordinary and unrefused on every path where the record and that ref's live state agree (shared, undiverged history). A path where they disagree refuses the same way whichever ref the record names, including an edit that would otherwise silently revert a sibling branch's own diverged change. A path that is not stale, or one the worktree already matches the live state for, authors as usual: a genuine deletion, edit, mode change or rename of content this worktree really did hold.

### Commands that move the current branch

These bring a clean worktree along, or refuse before they write anything: `merge --into <the current branch>`, `branch create --from <ref>` when the new branch is the unborn current branch, `sync seal <ref> --claim` or `--claims <file>` onto the current branch, and `archive import --adopt` and `bundle import --adopt` of a ref destined for the current branch. Each follows one rule:

1. The worktree must be clean against its own record. A dirty worktree refuses the command, naming the paths `worktree-status` would: ``precondition not met: the worktree is not clean against <ref>: <path> (modified); commit it, or restore those files, before <action> (`prikk worktree-status` lists them)``.
2. A file already on disk at a path the new tip's files occupy, untracked so the clean check does not refuse it, is in the way: ``precondition not met: <n> file(s) are in the way of <ref>'s files: <path> (<why>); move them aside before <action> (nothing was written)``. This check is one of the command's own read-only refusals, so a refused command writes no object and leaves `.prikk` unchanged except for its own cache (`verify` reports no unreached object afterward). Moving the path aside and running the command again is all a caller needs to do.
3. Past those refusals the command marks the worktree dirty, publishes, and writes the new tip's files into the worktree through the same verified path `branch switch` uses. Then it records the new baseline and prints `materialized into the worktree: files written: <n>, unchanged: <n>, deleted: <n>`. The next ordinary `commit` finds nothing stale.

If a file appears in the way after the publish (created by a process outside prikk), the error says the ref was published, names the path, and says to move it aside and run `prikk branch switch <the current branch>`, which finishes the write.

`archive import --format json` carries the counts as `materialized_into_worktree`, `materialized_written_files`, `materialized_unchanged_files` and `materialized_deleted_files` ([fields](../json.md#prepo-import-report-v1)).

Each command then adds only what is specific to it.

#### `merge --into`

It derives the merge block's own state before it writes anything, so the in-the-way check judges the files the merge will actually commit, including a file whose latest content exists only as a text edit.

#### `branch create --from`

It checks the unborn current branch's own (empty) baseline and the `--from` target's files.

#### `sync seal`

A single `--claim` is a batch of one. The clean check and the in-the-way check run once, before the first claim seals, against the state after the claims that will actually seal, folded claim by claim in sealing order and stopping at the first claim that does not fold. The worktree is materialized once, after the last claim, from the ref's real final tip.

Claims seal in order and stop at the first failure, with no rollback. When a later claim fails after an earlier one has published, the earlier seal stays, the tip it produced is still written into the worktree, and then the batch's error is reported. If that write itself fails, the error also names `branch switch <the current branch>`.

A batch that publishes nothing (every claim refused outright or already sealed) writes nothing into the worktree and prints no `materialized` line. Sealing onto a ref that is not the current branch, or a `--claims <file>` that names no claims, takes none of these steps.

#### `archive import --adopt`

It runs both checks before the import journal exists, so nothing from the archive has been admitted when either refuses. The in-the-way check reads the archive's own patch and blob sections in place, and adds about 9% to the import's total time at 10,000 to 20,000 objects (release build, in-memory file system, `archive import --adopt` of one genesis generation).

The clean check runs again, together with a second in-the-way check, immediately before the publish that moves the current branch, on a fresh import and a resumed one alike. It is the backstop for a file created by a process outside prikk in between. It refuses after the archive's objects are admitted and the journal written, so its message says they are, and that running the same import again resumes it. The import then cuts itself back and adds that nothing was kept and there is nothing to resume.

The cut is the one `doctor --cancel-import` makes, files included. Where an earlier run of this import had published and written, the cut also unpublishes the branch and removes the files that run wrote (where they are unchanged), and says so. Where a written file was changed, it does not cut, and names `--cancel-import`. A cut removes files, not directories: a directory the import may have created for them is left, and the cancel's last line names each one (*left N empty director(ies) the import may have created*).

A resume that ends removes the stale temporary files in `.prikk` that the run it resumed left from a write it was killed in the middle of (their writer judged gone, the same judgement as `doctor --remove-stale-temps`), and says how many on stderr.

Resuming an import that left a landing's branch at a prefix of its own chain (it publishes one update at a time) takes the branch as its own, when the journal records it as absent before the import, and publishes the rest. A ref at any other state is refused as foreign. A run that starts beside a `doctor --cancel-import` of the same journal reads the journal again under its locks and refuses if it changed.

Resuming an import that crashed between a landing's publish and its write into the worktree reports that landing as `adopted`, noting it was completed by an earlier, interrupted run (`completed_by_interrupted_run: true` in `--format json`). It writes no `remotes/` pointer for it, and finishes the write into the worktree itself, so no `branch switch` is left to run by hand.

That report is made only for a genuine resume of this import's own journal, and only when the ref was absent when the import's plan was first computed. A ref that already holds the same tip because some other, earlier import adopted it reports the ordinary `remotes/` fall-through, as an uninterrupted run would. A landing not destined for the current branch, or one `--adopt` cannot land as a real local ref (it falls through to `remotes/`), takes none of these steps.

#### `rollback-draft --append-inverse`

It moves only the active WAL's queued fold, never a sealed block or the worktree, and says so: ``note: the worktree is unchanged by this draft; run `prikk seal`, then `prikk branch switch <ref>`, to apply the inverse``.

### Switching branches

**A switch away from a closed current branch** removes that branch's files, as a switch away from an open one does. Where the worktree changed against it, the refusal says so, and names `prikk cat --path <path> --ref <the closed branch or the recorded block> --output <path> --force` to restore a file (nothing commits onto a closed branch without `--ref`). Keep a copy, restore, switch, put the change back.

**A change of a file's executable bit is a change.** The worktree is not clean over one (`<path> (mode)`), an untracked file with the bytes to be written and the other bit is in the way, and nothing is removed whose bit differs. The rule is `commit`'s, and other permission bits are not looked at.

#### `branch switch <the current branch>`

It is a no-op only when the record is current. When the record shows the worktree behind that branch's live *sealed* tip, naming the current branch materializes the branch's current files and clears the staleness, with the same write-then-publish order as switching to a different branch. Switching to a different branch materializes only that branch's sealed tip, never its queued fold.

Both directions of a switch (leaving a branch, and this same-branch resync) judge "clean", and which files the old baseline held, against the worktree's recorded state whenever a record exists and disagrees with the branch's live one, whichever ref the record itself names. They fall back to the live tip only when no record exists, or the record already agrees with it. That is what lets a switch away from a stale branch, and the same-branch resync, both succeed after a `commit --ref <other>` left the record naming a different ref than the current-branch pointer.

#### Over a current-branch pointer that does not resolve

The files being left are the worktree record's. The switch removes or replaces the unchanged ones, refuses a changed one as *in the way*, and says whose they were. With no record it removes nothing.

#### A record a switch that leaves its branch does not use

An **unborn** record (no block, nothing queued) naming the current branch, where that branch has history, as an older `init` wrote it ([what older releases left](../release-compatibility.md#what-older-releases-left)). The branch itself is then what is being left, as with no record. A checkout of another ref reads it the same way, and the switch to the current branch reads the record.

#### A switch never changes a path the target's own queue holds

When the active queue is the target's and holds a path the switch would overwrite, create, delete or give a new mode, the switch refuses before any write. Such a path is a queued new file, edit, deletion or rename, which the sealed files the switch writes do not contain.

The refusal is ``precondition not met: refusing to switch to <ref>: its queue holds <n> commit(s) that change <paths>, which the switch would overwrite or delete on disk (nothing was written); `prikk seal --allow-no-audit --ref <ref>` publishes them and keeps your files, or `prikk uncommit <id>` takes the newest commit back and leaves your files`` (five paths, then `and <n> more`). A queue that holds no path the switch changes, or that belongs to another branch (the switch then refuses with *the active WAL holds unsealed work for \<ref\>; seal it …*), is not this refusal. While a switch or checkout is marked interrupted `uncommit` refuses too, so the sentence names `seal` alone.

The same rule holds for every command that writes the worktree. `merge --into <the current branch>`, `archive import --adopt`, `bundle import --adopt` and `branch create <the current branch> --from …` refuse, before the first write and before publishing, when an active queue of any branch holds a path they would change on disk. The queue of the branch being moved is already refused. The sentence is ``precondition not met: refusing: <owner>'s queue holds <n> commit(s) that change <paths>, which merging <a> into <b> would overwrite or delete on disk (nothing was written); `prikk seal --allow-no-audit --ref <owner>` publishes them to <owner>, where they stay; this command then writes <branch> without them, or `prikk uncommit <id>` takes the newest commit back and leaves your files``, with `adopting <ref>` or `creating <ref>` for the others. `bundle preview --adopt` reports it as `adoption-refused`.

#### The self-switch on a branch that has never been published

It also resyncs when the current branch has never been published (no ref state exists for it yet) and the record reads behind it. The shape is `commit --ref heads/topic` on a genuinely unborn ref, then `seal`. The switch materializes the branch's own empty (never-published) state, judges "clean" against the record the same way every other behind-reading switch does, and records that. This holds for this one shape only: every other target refuses without a published ref state, and the open-or-closed check is unaffected.

#### A moved, queued, unsealed fold

As `rollback-draft --append-inverse` moves it without touching the sealed branch or the worktree, it is detected the same way, but a bare same-branch resync never writes it into the worktree directly: that would bypass the verified replay every other switch uses. The self-switch over a non-empty, behind-reading queue refuses instead, naming `seal` then `branch switch <the current branch>` again. Because `seal` leaves the record where it was for a fold the worktree never matched, that second switch resyncs through the ordinary verified path.

### What `worktree-status` reports when the worktree is behind

`worktree-status` reports `behind <ref>` instead of listing every file a moved ref added as `missing`: [The worktree is behind its branch](#the-worktree-is-behind-its-branch) has the lines and the JSON. It does so when the record shows this worktree behind the ref it is reporting on: its sealed block, its queued fold, or both. A file that was genuinely deleted still reports as `missing`.

The text names only the part that holds. A ref that changed files without adding or deleting one reads *it changed since this worktree was last written from it*. Where only the ref's queue differs (the sealed block is the one the record names) and it adds at least one file the worktree lacks, the line is ``worktree: behind <ref> (its queue holds <n> commit(s) this worktree was not written with, adding <m> file(s) not here yet; not a deletion); run `prikk seal --allow-no-audit --ref <ref>`, then `prikk branch switch <ref>`, to catch up``.

`--format json` carries it as `"behind_ref"` beside `"queued_elsewhere"`, `null` when the worktree is current or no record exists. Its `changes` list is not reduced.

### Queued work and the commands that move a ref

`merge --into`, `archive import --adopt` and `branch create --from` refuse to move a ref the active WAL already holds queued, unsealed work for. Each checks before any write and refuses with ``precondition not met: the active WAL holds unsealed work for <ref>; seal it (`prikk seal --allow-no-audit --ref <ref>`) before <action>``. A queue that targets a different ref, or no queue at all, is not affected.

`sync seal --claim` and `rollback-draft --append-inverse` refuse on any non-empty active WAL, whichever ref owns it. That condition is stronger, and it already covers this case for both.

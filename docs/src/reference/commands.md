# Commands

This page lists every invocation prikk accepts, and what holds for every command: help, exit codes, waiting for a lock, refs and points, key ids, refusals and JSON, a closed output and the plain error classes. Each command's own options, refusals and output are on the page for its group:
[Start](commands/start.md), [Record your work](commands/record.md), [Read history and files](commands/read.md), [Branches and tags](commands/branches.md), [Share with others](commands/share.md), [Trust](commands/trust.md), [Merge](commands/merge.md), [Undo sealed work](commands/undo.md) and [Check and repair](commands/repair.md).
Worked examples are in the [tutorial](../guide/tutorial.md), and [From Git to prikk](git-mapping.md) says where the words differ from Git's.

## Help

Every command accepts `--help` for its own usage, and `prikk help <command>` is the same thing (one code path: the same text and exit code):

```text
prikk <command> --help
prikk help <command>
```

`prikk`, `prikk --help`, `prikk -h` and `prikk help` print the top-level help: the commands in groups (start; record your work; read history and files; branches and tags; share with others; trust; merge; undo sealed work; check and repair), one line each, in 80 columns.
Each command's full synopses are in its own help. `prikk help <unknown>` is the unknown-command error (exit `2`). The list below stays a flat inventory of invocations.

## All invocations

```text
prikk init [path] [--repository-format 8|9|10] [--format json]
prikk key generate [--out <path>] [--role author|maintainer]
prikk key public [--seed-file <path>] [--role author|maintainer]
prikk key status [path] [--role author|maintainer] [--format json]
prikk setup [repo-path] [--author-seed-out <path>] [--maintainer-seed-out <path>]
prikk trust maintainer add --key-id ID --public-key HEX [--format json]
prikk trust maintainer remove --key-id ID [--plan-only]
prikk trust maintainer retire --key-id ID [--reason TEXT] [--at REF=BLOCK ...] [--plan-only]
prikk trust maintainer rotate --from ID --to ID --public-key HEX [--at REF=BLOCK ...]
prikk trust statement add|remove|retire|rotate|move-earlier ... --trust-tip HASH --in-history BLOCK --out FILE
prikk trust apply FILE [--format json]
prikk trust export FILE
prikk trust import FILE [--format json]
prikk trust maintainer list [--format json]
prikk trust maintainer check --key-id ID [--format json]
prikk trust author list [--format json]
prikk trust author retire --key-id ID [--reason TEXT] [--plan-only]
prikk commit [--from-worktree] [--text-edits] [--ref REF] -m|--message <message>
prikk uncommit <patch-id> [--plan-only]
prikk mv <old> <new>
prikk seal --allow-no-audit [--ref REF]
prikk status [--format json]
prikk log [path] [--limit N] [--ref REF] [--after BLOCK] [--paths] [--format json]
prikk checkout --plan-only [path] [--ref <ref|block-id>]
prikk checkout --snapshot-plan [path] [--ref <ref|block-id>]
prikk checkout --snapshot-materialize [path] [--ref REF]
prikk checkout --patch-plan [path] [--ref <ref|block-id>]
prikk checkout --patch-plan --format json --content-path <path> [--ref <ref|block-id>]
prikk checkout --patch-materialize [path] [--ref REF]
prikk checkout --patch-delete-plan [path] [--ref <ref|block-id>]
prikk checkout --patch-materialize-delete [path] [--ref REF]
prikk show <block-id|patch-id> [--format json]
prikk tree [path] [--ref <ref|block-id>] [--prefix <p>] [--format json]
prikk cat --path <p> [--ref <ref|block-id>] [--output <file> [--force]] [--max-bytes N] [--format json]
prikk extract [--ref <ref|block-id>|--claim <claim-id>] <dir> [--allow-full-replay] [--plan-only] [--max-bytes N] [--max-files N] [--format json]
prikk diff [path] [--from <ref|block-id>] [--to <ref|block-id>] [--path <p>]... [--format json]
prikk merge-evidence [--baseline-block ID] (--left-block ID|--left-ref REF) (--right-block ID|--right-ref REF) [path]
prikk merge-plan [--baseline-block ID] (--left-block ID|--left-ref REF) (--right-block ID|--right-ref REF) [--format json] [path]
prikk merge --allow-no-audit [--baseline-block ID] --into REF --from REF [path]
prikk inverse-plan [path] [--ref REF]
prikk rollback-preview [path] [--ref REF]
prikk rollback-draft --append-inverse [path] [--ref REF] -m|--message <message>
prikk rollback-draft-verify [path] [--ref REF]

prikk branch [list] [--all] [--format json]
prikk branch create heads/<name> [--from REF|BLOCK-ID]
prikk branch close heads/<name>
prikk branch reopen heads/<name>
prikk branch switch heads/<name>
prikk tag [list] [--format json]
prikk tag create tags/<name> --target <ref|block> [-m|--message <message>]
prikk config get <key>
prikk config set <key> <value>
prikk config unset <key>
prikk config list
prikk bundle export --ref REF --output <file> [--force] [--with-ref-log]
prikk bundle import --input <file> [--adopt] [--max-object-bytes N] [--allow-non-fast-forward] [--format json]
prikk bundle preview --input <file> [--ref REF] [--adopt] [--max-object-bytes N] [--allow-non-fast-forward] [--format json]
prikk bundle verify --input <file> [--max-object-bytes N] [--format json]
prikk archive export <file> [--format json]
prikk archive verify <file> [--format json]
prikk archive import <file> [--adopt] [--allow-non-fast-forward] [--format json]
prikk sync summary --output <file>
prikk sync compare --summary <file>
prikk sync have <ref> --output <file>
prikk sync build <ref> --have <file> --output <file> [--force]
prikk sync accept <file> [--max-object-bytes N] [--claims-out <file>] [--force] [--format json]
prikk sync pending [--format json]
prikk sync unaccept <patch-id>... [--format json]
prikk sync seal <ref> --claim <id>
prikk sync seal <ref> --claims <file>
prikk sync tags
prikk sync adopt-tag <name>
prikk worktree-status [path] [--ref REF] [--format json]
prikk verify [path] [--stop-on-first-error] [--format json]
prikk doctor [path] [--format json]
prikk doctor [path] --repair-wal-tail
prikk doctor [path] --repair-index
prikk doctor [path] --repair-pointer-index-tail
prikk doctor [path] --repair-tails [--plan-only]
prikk doctor [path] --unaccept-all [--plan-only]
prikk doctor [path] --repair-main-ref
prikk doctor [path] --rebuild-pointer-index [--plan-only]
prikk doctor [path] --rebuild-caches [--plan-only]
prikk doctor [path] --remove-ref-candidates [--plan-only]
prikk doctor [path] --remove-stale-temps [--plan-only] [--force]
prikk doctor [path] --discard-damaged-commits [--plan-only]
prikk doctor [path] --restore-queue-target --ref <ref> [--not-current-branch] [--plan-only]
prikk doctor [path] --recovery-list
prikk doctor [path] --recovery-restore <run id> [--plan-only]
prikk doctor [path] --recovery-clear [--plan-only]
prikk doctor [path] --cancel-import <id> [--plan-only]
prikk ref complete <ref> [--plan-only]
prikk format upgrade [path] [--to 11|12]
prikk format show [path] [--format json]
prikk unlock [--format json]
prikk unlock --pid <pid> [--yes]
prikk unlock --lock <path> [--yes] [--force]
prikk compact --pointer-index|--received-index|--trust-policy|--all [--plan-only]
prikk compact --trust-policy|--received-index --keep-slot a|b [--plan-only]
prikk received remove <remotes/…> [--plan-only]
prikk --version
```

## Exit codes

| code | meaning |
|---|---|
| `0` | The operation succeeded and did what was asked. |
| `1` | Operational failure: verification findings, an integrity failure, a refusal, a dirty worktree. |
| `2` | Usage error: an unknown argument, a missing required flag, a duplicate flag. |

Graded verification results are in `prikk verify --format json`, not in the exit code. What the JSON forms promise about exit codes is in [JSON output](json.md#exit-codes). The first words of the line on stderr say what kind of failure it was: see [Error classes](#error-classes).

## Waiting for a lock

A command that writes waits up to 5 seconds for a lock whose holder appears to be running, or for a ref publication in flight, and says on stderr after the first second what it waits for. A holder that does not appear to be running, or cannot be judged, is refused at once. `verify`, `status`, `worktree-status`, `doctor`, `unlock` and `compact` never wait.

`PRIKK_LOCK_WAIT_SECONDS` sets the bound in whole seconds: `0` refuses at once, and 300 is the longest. A value that is not a whole number from 0 to 300 never makes prikk wait: the refusal comes at once and ends `(not waited: PRIKK_LOCK_WAIT_SECONDS must be a whole number of seconds from 0 to 300, got "<value>")`. A refusal after a wait ends `(waited 5 s: pid N still appears to be running)`. The rest is in [Locking](concurrency-locking.md#waiting-for-a-holder-that-is-running).

## Refs and points

A point is a ref or a bare block id (64 lowercase hex characters), resolved by one resolver. `checkout`'s read-only modes (`--plan-only`, `--snapshot-plan`, `--patch-plan` with or without `--content-path`, `--patch-delete-plan`) take `--ref` as a point.

- A block the repository holds resolves whether or not any ref reaches it: an older block on a branch, or a block only received history holds. Reading it adopts nothing.
- The modes that write the worktree (`--snapshot-materialize`, `--patch-materialize`, `--patch-materialize-delete`) refuse a block id: writing the worktree needs a branch, because the next `commit` authors against one.
- The prose header reads `block: <id>` for a block id and `ref: <name>` otherwise; `--plan-only` prints `ref-state: <none>` for a block id. `patch-plan-content-v1`'s `ref` holds the value as given, which may be a block id.

**The exit rule for a point.** It holds in every command that reads at a point (`log`, `worktree-status`, `diff --from/--to`, `tree`, `cat`, `extract`, `checkout`).

- A `--ref` or `--from`/`--to` value that is neither a ref name (`heads/…`, `tags/…`, `remotes/…`) nor 64 lowercase hex is a usage error: exit `2`, nothing on stdout.
- A well-formed point that names nothing this command can read at is exit `1`, and `refusal-v1` `point-not-found` under `--format json`. That is an absent ref, a block id the repository does not hold (`block <id> is not in this repository`), a block id of another kind (`object <id> is a patch, not a block`, naming the type it is) and a block id where the command needs a branch (`log`, `worktree-status`). The message says which.

**`log --ref` and a bare block id.** A block id that does resolve refuses, because `log` shows the publication chain of a ref, not a block's own ancestry: ``<id> is a block id; `log` does not show history ending at a block -- a block can have more than one parent, so there is no single next entry to walk; expected a ref name (heads/…, tags/… or remotes/…)`` (exit `1`; `point-not-found` under `--format json`). `log --ref` never answers a block id with an empty history.

The usage error reads `<command> --ref "<value>" is neither a ref name (heads/…, tags/… or remotes/…) nor a block id (64 lowercase hex characters)`, with the command's own name (and `--from` or `--to` for `diff`). A block id that names nothing refuses as `precondition not met: block <id> is not in this repository`.

## Key ids

- `setup` (when it creates a seed) and `key generate --out` write the new key's id, `ed25519-<first 16 hex of the public key>`, beside the seed, as `<role>.key-id` in the key directory or `<seed path>.key-id`.
- Every signer, `setup` and `key status` resolve the id the same way: `PRIKK_<ROLE>_KEY_ID`, else that file, else the legacy role word.
- `setup` adopts the maintainer key under the resolved id and prints it.
- `key status` reports `key_id_source` as `environment`, `key-file` or `default`, and a key-id file that does not hold its seed's id as `reason: key-id-file-mismatch`, which refuses signing.

## Refusals and JSON

### A ref that does not exist

A command that reads an existing ref's state refuses an absent name before anything else with `precondition not met: ref <name> does not exist in this repository` (exit `1`), and adds a sentence when `remotes/<name>` exists. That includes `log` and `worktree-status` given `--ref`, every `checkout` mode, `inverse-plan`, `rollback-preview`, `rollback-draft`, `rollback-draft-verify`, `merge-evidence`, `merge-plan`, `merge --into` and `--from`, `bundle export`, `branch create --from`, `tag create --target`, `branch close` and `branch switch`, which keeps its own route sentence.

Not refused: `sync have`, `sync build` and `bundle preview` answer an absent ref as a state ("none of it"), and `commit --ref`, `seal --ref` and `branch create` create the ref. In a fresh repository, `log` and `worktree-status` without `--ref` still report the unpublished current branch.

### A received ref

A received ref given to a command that cannot use one (`checkout`, `inverse-plan`, `rollback-preview`, `bundle export`, `branch create --from`, `tag create --target`) refuses with `precondition not met: <name> is a received ref`. The message names the commands that read received refs (`log`, `tree`, `cat`, `diff`, `extract`, `merge-evidence`, `merge-plan`, `bundle preview`). For a received branch it also names the way to work on it: `merge --allow-no-audit --into <branch> --from <received>` when the local branch of that name exists, else the `--adopt` imports ([troubleshooting](../guide/troubleshooting.md)).

### A block id for a new branch

`branch create --from <block id>` makes a branch at a block that a local branch or tag reaches: the block is in the ancestry of a `heads/*` tip or of a tag's block. A received ref's history does not count. The block id goes through the point resolver that `cat`, `tree` and `extract` use: an id the store does not hold refuses with `block <id> is not in this repository`, and an id of another kind with `object <id> is a patch, not a block` (naming that kind).

A block held only through a received ref, or reached by no ref at all (after `received remove`, say), refuses by name, exit `1`, before anything is written. Publishing a local branch there would take in history without the trust checks that `archive import --adopt` makes. The refusal names the received ref or refs that hold the block and the way forward: `prikk archive import <the archive that carried it> --adopt` or `prikk bundle import --input <the bundle that carried it> --adopt`, after which the same command succeeds.

The received index records no arrival route, so the refusal names both importers, and `prikk sync seal <ref> --claim <id>` for a block sealed here. An adopted branch needs a name free here: where a local branch of that name exists, the delivery stays under `remotes/`. The RefState written is the one a ref route writes (`update_seq: 1`, no previous RefState, no attestations, open). When the new branch is the unborn current branch, a file in the way of the block's files refuses before the publish, as it does for a ref.

### A closed branch

`prikk branch reopen heads/<name>` opens it again with the same target and prints *reopened branch heads/\<name\> at block \<id\>; nothing in its history changed*. It publishes a new open ref state (the next `update_seq`, the closed one as its previous) under the ref's lock, writes no worktree and queues nothing.

`branch reopen` refuses a branch that is already open (`branch heads/<name> is already open; there is nothing to reopen`), one that does not exist, and one whose history carries work of a signer the repository has removed. The check covers a block anywhere in the history, not only the tip. A signer that was retired is accepted. The refusal counts the findings and names the first with its ways out, told apart by what happened to the key:

- A key removed by mistake, or whose holder left, is added back (unless it was retired under another id) and retired; then the reopen is run again.
- A compromised key is never added back. `heads/<name>` stays closed, and the message names the newest block of the branch whose whole history the repository trusts, to make a new branch from (`prikk branch create heads/<new> --from <block>`). Where no block is free of that work, it says so and names no command.

Until it is reopened, every command that would extend the branch refuses before its first write with ``heads/<name> is closed; `prikk branch reopen heads/<name>` opens it again`` (exit `1`; `branch-closed` is that refusal's `refusal-v1` id, which no writer prints, because none has a `--format json` form). The commands are listed in [Lifecycle: a ref](data-model-lifecycle.md#lifecycle-a-ref), with those that do not extend the branch and so are not refused.

- A closed current branch refuses a writer that defaults to it with that sentence, then the way to work on another branch. Only `commit`, `seal` and `rollback-draft --append-inverse` refuse a closed current branch they default to.
- A command that does not write to the branch reads it: `log`, `worktree-status`, `tree`, `cat`, `diff`, `extract`, every `checkout` mode, `inverse-plan`, `rollback-preview`, `rollback-draft-verify` and `bundle preview` answer without `--ref` exactly what they answer with `--ref heads/<name>`. So do `branch create` without `--from` (as `--from heads/<name>`) and `doctor --rebuild-caches`, which write a new branch and derived caches, not to this one.
- Every report names the branch `.prikk/current-branch` names, open or closed. `status`, `log` and `worktree-status` print *current branch: heads/main (closed)* and give `"current_branch": "heads/main"` in `--format json`; `branch list --all` stars the row and gives it `"current": true` beside `"closed": true`. Exit `0`. A pointer naming a ref that does not exist keeps the *unresolved* line, `null` and no star. Reporting the branch is not defaulting to it.
- `mv` still works on a closed current branch: it moves the file and declares the rename, and extends no branch. The next commit takes the rename and must name an open branch, `prikk commit --ref heads/<open>` then `prikk seal --ref heads/<open>` (a plain `commit` refuses with the sentence above). `branch switch` refuses, naming the rename declaration, until `prikk mv <new> <old>` takes it back.

Closing is not a lock against a key holder: a holder of a trusted signing key can publish whatever the key may publish, including a reopen. An older prikk opens a closed branch by sealing onto it ([what older releases left](release-compatibility.md#what-older-releases-left)).

### A path with no repository

A path with no repository refuses as a precondition naming that path (*no prikk repository at \<path\>*), decided when the repository is opened, in every command that opens one. Two more cases are refused in the same place, each with its own sentence:

- A `.prikk` that is a symbolic link: *.prikk is a symbolic link (to \<target\>); prikk does not follow one for its repository directory: use the directory itself (run prikk where it is, or move it here)*.
- A `.prikk` that is not a directory at all: *.prikk is not a directory (it is a regular file); prikk keeps a repository in a directory named .prikk: move the file out of the way to use prikk here*, naming the kind (*a regular file*, *a FIFO*, …). The file is never read or changed, and the advice is to move it, never to delete it.

### A path this version does not accept

A path this version of `prikk` does not accept is not damage. Every reader (`verify`, `doctor`, `show`, `tree`, `extract`, and `commit` when it replays existing history to derive state) and every importer's admission check (`bundle import`, `bundle verify`, `bundle preview`, `archive import`, `archive verify`) tells a path that fails this version's own path rule (a character in [the decode table](path-safety.md#the-decode-table)) from genuine corruption. The message names the path, says that it is outside what this version of `prikk` accepts and that a newer version may have written it, and does not say when the rule might change. It never says "malformed" or "does not decode".

`doctor`'s recommendation for this case says that no repair is needed and to read the repository with a newer version of `prikk` ([Doctor Issue Catalog](integrity-recovery.md#doctor-issue-catalog)). A worktree file with such a name, reached while authoring a commit (including from `diff`'s and `status`'s own worktree scans), is told differently: this version does not accept that character (`U+200D (invisible format character)`, say) in a repository path, and the message names the file. Every one of these commands refuses.

Under `--format json`, `bundle import` and `archive import` print a `refusal-v1` document for this cause (`"refusal": "outside-version-rule"`, the id `extract --format json` gives too).

### JSON

The contract for every JSON document, field by field, is [JSON output](json.md).

Under `--format json`, a refusal (exit `1`; never a usage error, exit `2`, which prints nothing on stdout) of a command with a JSON form writes exactly one `refusal-v1` document to stdout, with the command's name in `command` (`trust-maintainer-add`, `archive-verify`, `bundle-preview`, …). The text on stderr, which `message` repeats, and the exit code are what they are without `--format json`. The shape is the same for every command: `schema_version`, `command`, `refusal`, `reason`, `message` and `details`.

The document is printed from one place and only when nothing else was written to stdout. A report that exits `1` (`verify` with findings, `worktree-status` on a dirty tree, `trust maintainer check` of an id that is not adopted) is never followed by a second document. An id is decided from the error's kind, never from its message. The ids and what each means are at [Refusals: `refusal-v1`](json.md#refusals-refusal-v1), and `refused` is the fallback for a refusal that has no id of its own.

`details` is the last field and is always written: an object for an id that defines one (always an object, never `null`), `null` for every other id, so a reader that ignores it reads the same document it would read without it. It is built from values the command held when it refused, never from the sentence. The objects, per id, are at [`details`, per id](json.md#details-per-id).

## A closed output

A closed or failing standard output stops the printing, never the work. When the reader of `prikk`'s output goes away (`| head -1`, a pager quit early), the rest of the output is dropped and the command goes on to its end. A command that has taken a lock or begun a write finishes it, releases its locks, and leaves with its own exit code: `prikk sync seal … | head -1` seals every claim, and a reader closed early is still `0` with nothing on stderr.

When the output fails (a full disk behind a redirect, say), the work is finished in the same way, and the command then says `error: failed printing to stdout: …; the command itself ran to its end, and what it does to the repository was done` and exits `1`. A command that already exits non-zero keeps its own code, and then ends at *the command itself ran to its end*, which says nothing of what it did.

A closed or failing standard error is the same: `2>/dev/full`, `2>&-` and `2>&1 | head -c0` stop the printing of the notices and the error line and nothing else. Every line `prikk` writes to standard error goes through one writer, which drops what it cannot deliver. A command that has taken a lock or begun a write finishes it, releases its locks, and leaves with its own exit code, so `prikk sync seal … --claims c.txt 2>/dev/full` seals every claim and the next `commit` works.

When standard output and standard error both fail, the outcome is the exit code and nothing is printed. On Windows the closed pipe is the condition that applies (`/dev/full` and `2>&-` are shell conditions of Unix).

## Error classes

A command that fails prints `error: ` and one line on standard error. The first words of that line say what kind of failure it is, and the table below is ordered by them. The exit code is `1` when the command refused or failed and `2` when the command line itself was wrong; there is no other code (see [Exit codes](#exit-codes)). A command run with `--format json` can also print the refusal as JSON ([Refusals and JSON](#refusals-and-json)).

| What the line starts with | Meaning | Exit code | First step |
|---|---|---|---|
| `precondition not met:` | The state of the repository, the worktree or your arguments does not allow what you asked for, and the rest of the line says which. For example the line says that there is no repository at a path, `ref <name> does not exist in this repository` or `heads/<name> does not exist`. | `1` | Change what the line names and run the command again. Search the [troubleshooting page](../guide/troubleshooting.md) for the words after the colon. |
| `lock conflict:` | Another prikk command is writing this repository, or a command that died left its lock file behind. | `1` | Run `prikk unlock` to list the locks. If the holder is still running, wait and run the command again. If it is gone, clear the lock as that page says: [Locks and crashes](../guide/troubleshooting.md#locks-and-crashes). |
| `integrity error:` | What prikk stored does not match what it should: a damaged file under `.prikk`, a missing or unreadable format marker, a damaged record in the queue. | `1` | Run `prikk verify`, then `prikk doctor`, and read the `way out` line each prints. Do not delete files in `.prikk` by hand. See [History and integrity](../guide/troubleshooting.md#history-and-integrity). |
| `malformed persisted data:` | A bundle, an archive or a stored file is cut short, changed, or not a prikk file. The line says where it stopped making sense. | `1` | For a file you were given, get a fresh copy and check it with `prikk bundle verify --input <file>` or `prikk archive verify <file>`. For a repository, run `prikk verify`. See [Check a backup later](../guide/backup-restore.md#check-a-backup-later-without-restoring-it). |
| `unsupported format version:` | The repository's format marker, or a stored record, holds a number this prikk does not read. A later version of prikk may have written it. This is not damage. | `1` | Use the prikk that made the repository, or a newer one. prikk changes nothing in the repository when it refuses. See [this entry](../guide/troubleshooting.md#error-unsupported-format-version-n). |
| `ambiguous generation log:` | The small file that says which of a container's two copies is current is lost, and the two copies fit two different histories. Nothing is corrupt, but prikk cannot choose. | `1` | Run the command the line names (its `--plan-only` form first, which shows both copies), then choose. See [this entry](../guide/troubleshooting.md#error-ambiguous-generation-log-containers-generation-log-is-lost-and-its-two-slots-fit-two-different-histories-). |
| `i/o error:` | The operating system refused or failed a read or a write. The line ends with its reason, such as `Permission denied (os error 13)` or `No such file or directory (os error 2)`. | `1` | Fix what the reason says (a permission, a missing path, free space) and run the command again. See [this entry](../guide/troubleshooting.md#error-io-error-path-permission-denied-os-error-13). |
| `invalid name:` | A file path or a ref name is not allowed: a backslash, a forbidden character, two paths that are one name on a case-insensitive file system, or a ref that is not `heads/<name>`. | `1` | Rename the file, or give a ref in the form the line shows. See [this entry](../guide/troubleshooting.md#error-invalid-name-backslashes-are-not-allowed-in-repository-paths). |
| `unsupported object type:` | prikk has no way to do this to this kind of change. For example, `inverse-plan` and `rollback-preview` cannot undo a rename. | `1` | Make the opposite change yourself (move the file back) and commit it. |
| `invalid signature:` | A signature in a bundle, an archive or a record is not well formed, for example an unknown algorithm or a malformed key id. | `1` | Get a fresh copy of the file from its sender and check it with `prikk bundle verify --input <file>` or `prikk archive verify <file>`. |
| `canonical encoding error:`, `object type mismatch:` | An object breaks a format rule, or is not the kind of object the command needs. These two lines are not met in ordinary use. | `1` | Run `prikk verify` and follow the `way out` line of any finding it prints. |
| `an object declares`, `an object in this input declares`, `<what> declares <n> <things>, over the bound of <m>` | An object, or a count of entries, in a bundle, an archive or the store is larger than the limit. | `1` | On import, raise `--max-object-bytes` only if you trust the source. On export, see [An object over the bound](../guide/backup-restore.md#what-an-archive-leaves-out-and-how-to-get-a-store-without-a-taken-back-commit). |
| `bundle declares repository format <n>`, `archive declares repository format <n>` | The file was made for a repository format this prikk does not know. A different version of prikk wrote it. This is not damage. | `1` | Use a prikk that reads that format, or ask the sender for a file made in a format you have. See [this entry](../guide/troubleshooting.md#error--declares-repository-format-n-which-this-build-does-not-know-how-to-read--so-this-is-not-damage----). |
| `author signing is required:`, `maintainer signing is required:` | The command signs, and prikk found no key file for that role. | `1` | Run the command the line gives (`prikk key generate --out <path>`), or `prikk setup` in a new project directory. See [Setup and keys](../guide/troubleshooting.md#error-author-signing-is-required-no-seed-at-path-create-one-with-). |
| `repository verification found …`, `repository verification did not complete every stage`, `doctor found repository health errors` | The last line of `prikk verify` or `prikk doctor` when it reported a finding. The findings are printed above it. | `1` | Read the findings above this line. Each prints a `way out` line; follow it. Every code is in the [Doctor Issue Catalog](../reference/integrity-recovery.md#doctor-issue-catalog). |
| `failed printing to stdout:` | prikk could not write its output (a full disk, for example). The command itself ran to its end, and the line says so. See [A closed output](#a-closed-output). | `1`, or the command's own code if it had already failed | Free the space, or send the output to a file that can hold it, and read the line: it says whether the command did its work. Run `prikk status` to see the result. |
| No class word: `unknown command:`, `unknown <command> argument:`, `<flag> requires a value`, `<command> requires …`, `… must be …` | The command line is wrong: an unknown command or flag, a missing value or flag, or a value of the wrong shape. Nothing was run. | `2` | Run `prikk help <command>` and compare. The line names the command, flag or value. |
| No class word: `failed to open …`, `no held lock at …`, `worktree has changes against the baseline`, `active WAL has no patch records to seal` | The command refused with a sentence of its own. | `1` | Read the sentence: it names the file, flag or state to change. |
